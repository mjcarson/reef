//! reef's client of shoal: a pool started in this process, or an external node or cluster
//!
//! The client is the same either way. Only start-up differs: in-process starts a pool first and
//! connects to the address it bound, while external connects to the addresses it was given,
//! signing in and over TLS if reef's config says to. Every read is served at `Quorum`: on a
//! cluster that is a barrier from the group's leader, so a read through any member sees every
//! write acknowledged before it, and a standalone node serves every level at `One`.

use reef_model::PlanName;
use shoal::client::{PutOptions, ReadLevel, SendOptions, ShoalBuilder};
use shoal::shared::auth::Credentials;
use shoal::shared::objects::Attributes;
use shoal::shared::protocol::object::ObjectOutcome;
use shoal::shared::queries::{ConditionRefusal, ConditionalInsert, ConditionalWrite, SortRange};
use shoal::shared::tls::TlsClientOptions;
use shoal::{Errors, FromShoal, Shoal};
use std::ops::Bound;
use std::path::Path;
use std::time::Duration;
use tracing::instrument;

use crate::backend::{Backend, Expect, Pointers, Refusal, RevisionKey, RowKey, Written};
use crate::conf::Conf;
use crate::schema::{
    ActivityRow, ActivityRowDelete, ActivityRowGet, AttachmentRow, AttachmentRowDelete,
    AttachmentRowFilter, AttachmentRowGet, Attachments, CodeBlobKey, CodeBlobRow,
    CodeBlobRowDelete, CodeBlobRowGet, CodeBranchRow, CodeBranchRowDelete, CodeBranchRowGet,
    CodeCommitEdgesKey, CodeCommitEdgesRow, CodeCommitEdgesRowDelete, CodeCommitEdgesRowGet,
    CodeCommitKey, CodeCommitRow, CodeCommitRowDelete, CodeCommitRowGet, CodeCoverageKey,
    CodeCoverageRow, CodeCoverageRowDelete, CodeCoverageRowGet, CodeEdgesKey, CodeEdgesRow,
    CodeEdgesRowDelete, CodeEdgesRowGet, CodeReachKey, CodeReachRow, CodeReachRowDelete,
    CodeReachRowGet, CommentRow, CommentRowDelete, CommentRowFilter, CommentRowGet, DecisionRow,
    DecisionRowDelete, DecisionRowFilter, DecisionRowGet, EditRow, EditRowDelete, EditRowGet,
    EveryonePreferencesRow, EveryonePreferencesRowDelete, EveryonePreferencesRowFilter,
    EveryonePreferencesRowGet, LOOPS, LoopRow, LoopRowDelete, LoopRowFilter, LoopRowGet, Models,
    NodeKey, NodeRow, NodeRowDelete, NodeRowFilter, NodeRowGet, NoteRow, NoteRowDelete,
    NoteRowFilter, NoteRowGet, PROJECTS, PageKey, PageRow, PageRowDelete, PageRowFilter,
    PageRowGet, PlanBranchRow, PlanBranchRowDelete, PlanBranchRowFilter, PlanBranchRowGet,
    PlanDocsRow, PlanDocsRowDelete, PlanDocsRowFilter, PlanDocsRowGet, PlanRow, PlanRowDelete,
    PlanRowFilter, PlanRowGet, PlanRowUpdate, ProjectRow, ProjectRowDelete, ProjectRowGet,
    PromotionRow, PromotionRowDelete, PromotionRowFilter, PromotionRowGet, QueueRow,
    QueueRowDelete, QueueRowFilter, QueueRowGet, REMOTES, ReefClient, ReefQueryKinds, RemoteRow,
    RemoteRowDelete, RemoteRowFilter, RemoteRowGet, RevisionFileRow, RevisionFileRowDelete,
    RevisionFileRowGet, RevisionRow, RevisionRowDelete, RevisionRowFilter, RevisionRowGet, TOKENS,
    TestCommandRow, TestCommandRowDelete, TestCommandRowGet, TestResultRow, TestResultRowDelete,
    TestResultRowGet, TestRunRow, TestRunRowDelete, TestRunRowGet, TieRow, TieRowDelete, TieRowGet,
    TokenRow, TokenRowDelete, TokenRowFilter, TokenRowGet, USERS, UserRow, UserRowDelete,
    UserRowFilter, UserRowGet, VectorRow, VectorRowDelete, VectorRowGet, WorkRow, WorkRowDelete,
    WorkRowFilter, WorkRowGet, test_leaf_range,
};

#[cfg(feature = "embedded")]
use crate::checks::{self, Keys, Problem, Refused};
#[cfg(feature = "embedded")]
use crate::pool::Pool;

/// How many times to try connecting to a server that just started
const CONNECT_TRIES: usize = 40;

/// How long to wait between those tries
const CONNECT_PAUSE: Duration = Duration::from_millis(25);

/// How reef reaches shoal
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// A pool this process started, which only an `embedded` build can do
    InProcess,
    /// A node some other process runs, such as `reef-shoal`
    External,
}

impl Mode {
    /// The name this mode is reported by
    pub fn name(self) -> &'static str {
        match self {
            Mode::InProcess => "in-process",
            Mode::External => "external",
        }
    }
}

/// A client of shoal, however shoal was reached
pub struct ShoalBackend {
    /// A client for the pool or the node
    client: Shoal<ReefClient>,
    /// How this reaches shoal
    mode: Mode,
    /// The pool this process started, kept up for as long as this lives
    #[cfg(feature = "embedded")]
    pool: Option<Pool>,
}

impl ShoalBackend {
    /// Reaches shoal: the external node or cluster reef's config names, else a pool in this
    /// process
    ///
    /// # Arguments
    ///
    /// * `conf` - reef's config
    #[instrument(name = "ShoalBackend::open", skip_all, err(Debug))]
    pub async fn open(conf: &Conf) -> anyhow::Result<ShoalBackend> {
        // a key that can't be used as written is refused before anything is reached
        conf.check_shoal()?;
        // an address configured means someone else runs shoal, reached boxed, so the connection
        // and the cluster's check don't deepen every caller's future past the compiler's limit
        if conf.shoal.is_external() {
            Box::pin(Self::external(conf)).await
        } else {
            Self::in_process(conf).await
        }
    }

    /// Connects to an external node, or to a cluster's members, refusing a cluster that isn't
    /// initialized yet
    ///
    /// # Arguments
    ///
    /// * `conf` - reef's config, whose `[shoal]` keys name the nodes and how to reach them
    #[instrument(name = "ShoalBackend::external", skip_all, err(Debug))]
    pub async fn external(conf: &Conf) -> anyhow::Result<ShoalBackend> {
        // connect to the addresses configured, signing in and over TLS if they say to
        let client = connect_to(conf).await?;
        // a cluster takes no row until it is initialized, which is said now rather than at the
        // first write
        let members = crate::cluster::refuse_uninitialized(&client, conf).await?;
        tracing::info!(
            addresses = ?conf.shoal.address,
            members,
            "shoal: connected to an external node"
        );
        Ok(ShoalBackend {
            client,
            mode: Mode::External,
            #[cfg(feature = "embedded")]
            pool: None,
        })
    }

    /// Starts a pool in this process and connects to it
    ///
    /// # Arguments
    ///
    /// * `conf` - reef's config, which names the pool's data directory, cores and budget
    #[cfg(feature = "embedded")]
    #[instrument(name = "ShoalBackend::in_process", skip_all, err(Debug))]
    pub async fn in_process(conf: &Conf) -> anyhow::Result<ShoalBackend> {
        // check the pool's config before anything is made, naming the fix for each problem
        let dir = conf.data_dir()?;
        let problems = checks::check(
            &crate::pool::shoal_conf(&conf.shoal, &dir)?,
            Keys::Reef(conf),
        );
        let (fatal, warnings): (Vec<Problem>, Vec<Problem>) =
            problems.into_iter().partition(|problem| problem.fatal);
        for warning in warnings {
            tracing::warn!(what = %warning.what, fix = %warning.fix, "shoal: a config problem");
        }
        if !fatal.is_empty() {
            return Err(Refused(fatal).into());
        }
        // make the directory, and resolve it through any symlinks
        std::fs::create_dir_all(&dir)
            .map_err(|error| anyhow::anyhow!("creating {}: {error}", dir.display()))?;
        let dir = dir.canonicalize()?;
        let shoal_conf = crate::pool::shoal_conf(&conf.shoal, &dir)?;
        // start the pool on a thread of its own
        let started = std::time::Instant::now();
        let pool = Pool::start(shoal_conf).await?;
        tracing::info!(
            ready_s = started.elapsed().as_secs_f64(),
            addr = %pool.addr,
            dir = %dir.display(),
            "shoal: in-process pool is ready"
        );
        // connect to it over loopback, as to an external node
        let addr = pool.addr.to_string();
        let client = connect(|| builder().endpoint(&addr), &addr).await?;
        Ok(ShoalBackend {
            client,
            mode: Mode::InProcess,
            pool: Some(pool),
        })
    }

    /// Refuses to start in-process in a build without shoal's engine
    ///
    /// # Arguments
    ///
    /// * `conf` - reef's config, named in the message so it says what to set
    #[cfg(not(feature = "embedded"))]
    pub async fn in_process(conf: &Conf) -> anyhow::Result<ShoalBackend> {
        // only `embedded` links shoal's engine, so this build can only reach a node
        anyhow::bail!(
            "this build of reef has no in-process shoal: set {} to the address of an external \
             node (`reef-shoal` serves one), or build reef-service with the `embedded` feature",
            conf.key("shoal.address")
        )
    }

    /// How this reaches shoal
    pub fn mode(&self) -> Mode {
        self.mode
    }

    /// The client every read and write goes through
    pub fn client(&self) -> &Shoal<ReefClient> {
        &self.client
    }

    /// Closes the client, then stops the in-process pool if there is one
    ///
    /// Stopping a pool takes up to 3 s. An external node is left running.
    #[instrument(name = "ShoalBackend::close", skip_all, err(Debug))]
    pub async fn close(self) -> anyhow::Result<()> {
        // nothing more goes to shoal through this client
        drop(self.client);
        // then stop the pool this process started, if it started one
        #[cfg(feature = "embedded")]
        if let Some(pool) = self.pool {
            pool.close().await?;
        }
        Ok(())
    }
}

impl ShoalBackend {
    /// Sends one get and deserializes each row it found
    ///
    /// The get goes as a bundle of one, whose answer is read unjudged: a get that found nothing
    /// is then an answer with no rows, never shoal's known issue 55 (`QueryDidNotSucceed`).
    ///
    /// # Arguments
    ///
    /// * `query` - The get to send
    async fn read<Q, T>(&self, query: Q) -> anyhow::Result<Vec<T>>
    where
        Q: Into<ReefQueryKinds>,
        T: FromShoal<ReefClient> + rkyv::Archive,
        T::Archived: rkyv::Deserialize<T, rkyv::api::high::HighDeserializer<rkyv::rancor::Error>>,
    {
        // send a bundle of this one get, so its answer is read unjudged
        let mut bundle = self.client.query();
        bundle.add_mut(query);
        let mut stream = self.client.send(bundle).await?;
        let response = stream
            .next()
            .await?
            .ok_or_else(|| anyhow::anyhow!("a get went unanswered"))?;
        // a get the server could not run is a failure, but one that found nothing is not
        if let Some(error) = response.error() {
            anyhow::bail!("a get failed: {}", error.msg());
        }
        let Some(rows) = response.access::<T>()? else {
            return Ok(Vec::new());
        };
        // deserialize each row out of the archive
        rows.iter()
            .map(|row| Ok(rkyv::deserialize::<T, rkyv::rancor::Error>(row)?))
            .collect()
    }
}

/// Reads a conditional write's answer: written, refused by its condition, or failed
///
/// # Arguments
///
/// * `sent` - The answer to the write
fn written<T>(sent: Result<T, Errors>) -> anyhow::Result<Written> {
    match sent {
        // written
        Ok(_) => Ok(Written::Applied),
        // its condition did not hold, which is an answer rather than a failure
        Err(Errors::Refused { reason, .. }) => Ok(Written::Refused(match reason {
            ConditionRefusal::RowExists => Refusal::Exists,
            ConditionRefusal::RowMissing => Refusal::Missing,
            ConditionRefusal::RowMismatch => Refusal::Moved,
            // reef's rows place no stripes, and its attachments' pool keeps every object inline,
            // so a refusal of a stripe's placement is a failure
            ConditionRefusal::Placement => {
                anyhow::bail!("a row write was refused for a stripe's placement")
            }
            // nor does it declare an order on its tables, so an order index's refusal is too
            ConditionRefusal::KeyCollision | ConditionRefusal::OrderEntry => {
                anyhow::bail!("a row write was refused by an order index: {reason:?}")
            }
        })),
        // anything else is a failure
        Err(error) => Err(error.into()),
    }
}

impl Backend for ShoalBackend {
    /// Lists the project rows stored in the one partition every project is listed in
    #[instrument(name = "ShoalBackend::projects", skip_all, err(Debug))]
    async fn projects(&self) -> anyhow::Result<Vec<ProjectRow>> {
        // every project sits in the one listing partition
        let get = ProjectRowGet::new(vec![PROJECTS.to_string()]);
        self.read::<_, ProjectRow>(get).await
    }

    /// Writes a project's row only if none is stored under its key
    ///
    /// # Arguments
    ///
    /// * `row` - The project's row
    #[instrument(name = "ShoalBackend::insert_project", skip_all, err(Debug))]
    async fn insert_project(&self, row: ProjectRow) -> anyhow::Result<Written> {
        // `if_absent` refuses it where a row is stored
        written(self.client.send_one(row.if_absent()).await)
    }

    /// Lists the plan rows stored in a project's partition, in name order
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    #[instrument(name = "ShoalBackend::plans", skip_all, err(Debug))]
    async fn plans(&self, project: &str) -> anyhow::Result<Vec<PlanRow>> {
        // a project's plans sit in that project's partition
        let get = PlanRowGet::new(vec![project.to_string()]);
        self.read::<_, PlanRow>(get).await
    }

    /// Gets the row stored under a plan's key, if one is
    ///
    /// # Arguments
    ///
    /// * `plan` - The plan's full name
    #[instrument(name = "ShoalBackend::plan", skip_all, err(Debug))]
    async fn plan(&self, plan: &PlanName) -> anyhow::Result<Option<PlanRow>> {
        // the one row named by the plan's name, in its project's partition
        let get = PlanRowGet::new(vec![plan.project.clone()]).sort_keys(vec![plan.plan.clone()]);
        Ok(self.read::<_, PlanRow>(get).await?.into_iter().next())
    }

    /// Writes a plan's row only if none is stored under its key
    ///
    /// # Arguments
    ///
    /// * `row` - The plan's row
    #[instrument(name = "ShoalBackend::insert_plan", skip_all, err(Debug))]
    async fn insert_plan(&self, row: PlanRow) -> anyhow::Result<Written> {
        // `if_absent` refuses it where a row is stored
        written(self.client.send_one(row.if_absent()).await)
    }

    /// Reads the node rows stored in a revision's partition, in id order, or the one under an id
    ///
    /// # Arguments
    ///
    /// * `key` - The revision's key
    /// * `id` - The one node to read, or `None` for all of them
    #[instrument(name = "ShoalBackend::nodes", skip_all, err(Debug))]
    async fn nodes(&self, key: &RevisionKey, id: Option<&str>) -> anyhow::Result<Vec<NodeRow>> {
        // the revision's partition, whole or one row of it
        let partition = (key.project.clone(), key.plan.clone(), key.revision);
        let mut get = NodeRowGet::new(vec![partition]);
        if let Some(id) = id {
            get = get.sort_keys(vec![id.to_string()]);
        }
        self.read::<_, NodeRow>(get).await
    }

    /// Writes one node row, if the condition holds of the row stored under its key
    ///
    /// # Arguments
    ///
    /// * `row` - The row to write
    /// * `expect` - What must be stored under its key for it to be written
    #[instrument(name = "ShoalBackend::write_node", skip_all, err(Debug))]
    async fn write_node(&self, row: NodeRow, expect: Expect) -> anyhow::Result<Written> {
        // each write is sent alone and its answer checked, never drained from a stream
        let sent = match expect {
            Expect::Absent => self.client.send_one(row.if_absent()).await,
            Expect::Version(read) => {
                // only over the version read
                let filter = NodeRowFilter {
                    version: Some(vec![read]),
                    ..NodeRowFilter::default()
                };
                self.client.send_one(row.if_matches(filter)).await
            }
        };
        written(sent)
    }

    /// Changes a plan's pointers, if its row is still at the version read
    ///
    /// # Arguments
    ///
    /// * `plan` - The plan's full name
    /// * `read` - The version the row was read at
    /// * `pointers` - The revisions that change
    #[instrument(name = "ShoalBackend::update_plan", skip_all, err(Debug))]
    async fn update_plan(
        &self,
        plan: &PlanName,
        read: u64,
        pointers: Pointers,
    ) -> anyhow::Result<Written> {
        // write only the fields that change, and the next version
        let update = PlanRowUpdate {
            partition_key: plan.project.clone(),
            sort_key: plan.plan.clone(),
            current: pointers.current,
            pending: pointers.pending,
            retired: pointers.retired,
            pages_current: pointers.pages_current,
            pages_retired: pointers.pages_retired,
            version: Some(read + 1),
        };
        // and only if no one changed the row since it was read
        let filter = PlanRowFilter {
            version: Some(vec![read]),
        };
        written(self.client.send_one(update.if_matches(filter)).await)
    }

    /// Lists the keys and versions stored in a revision's partition, without their specs
    ///
    /// # Arguments
    ///
    /// * `key` - The revision's key
    #[instrument(name = "ShoalBackend::node_keys", skip_all, err(Debug))]
    async fn node_keys(&self, key: &RevisionKey) -> anyhow::Result<Vec<NodeKey>> {
        // the whole partition, projected to its keys
        let partition = (key.project.clone(), key.plan.clone(), key.revision);
        let get = NodeRowGet::new(vec![partition]).projection::<NodeKey>();
        self.read::<_, NodeKey>(get).await
    }

    /// Writes node rows over whatever is stored under their keys, every answer checked
    ///
    /// # Arguments
    ///
    /// * `rows` - The rows to write
    #[instrument(name = "ShoalBackend::write_nodes", skip_all, err(Debug))]
    async fn write_nodes(&self, rows: Vec<NodeRow>) -> anyhow::Result<()> {
        // nothing to send is nothing to check
        if rows.is_empty() {
            return Ok(());
        }
        // one bundle, whose every answer `exec` checks, which draining its stream would not
        let mut bundle = self.client.query();
        for row in rows {
            bundle.add_mut(row);
        }
        self.client
            .exec(bundle)
            .await
            .map_err(|error| anyhow::anyhow!("writing node rows failed: {error:?}"))?;
        Ok(())
    }

    /// Deletes nodes from a revision's partition, every answer checked
    ///
    /// Shoal answers a delete of a row that isn't stored as `QueryDidNotSucceed`: it worked and
    /// found nothing. That deletes nothing, so it is no failure here.
    ///
    /// # Arguments
    ///
    /// * `key` - The revision's key
    /// * `ids` - The ids of the nodes to delete
    #[instrument(name = "ShoalBackend::delete_nodes", skip_all, err(Debug))]
    async fn delete_nodes(&self, key: &RevisionKey, ids: Vec<String>) -> anyhow::Result<()> {
        // nothing to send is nothing to check
        if ids.is_empty() {
            return Ok(());
        }
        // one bundle of deletes, shoal having no way to delete a partition
        let mut bundle = self.client.query();
        for id in ids {
            bundle.add_mut(NodeRowDelete::new(
                key.project.clone(),
                key.plan.clone(),
                key.revision,
                id,
            ));
        }
        match self.client.exec(bundle).await {
            Ok(_) => Ok(()),
            // a delete that found nothing to delete worked, as shoal's own docs read it, which
            // makes a prune that is tried again harmless
            Err(Errors::QueryDidNotSucceed { .. }) => Ok(()),
            Err(Errors::BulkErrors(errors))
                if errors
                    .iter()
                    .all(|error| matches!(error, Errors::QueryDidNotSucceed { .. })) =>
            {
                Ok(())
            }
            Err(error) => anyhow::bail!("deleting node rows failed: {error:?}"),
        }
    }

    /// Reads the page rows stored in a revision's partition, in path order, or the one at a path
    ///
    /// # Arguments
    ///
    /// * `key` - The revision's key
    /// * `path` - The one page to read, or `None` for all of them
    #[instrument(name = "ShoalBackend::pages", skip_all, err(Debug))]
    async fn pages(&self, key: &RevisionKey, path: Option<&str>) -> anyhow::Result<Vec<PageRow>> {
        // the revision's partition, whole or one row of it
        let partition = (key.project.clone(), key.plan.clone(), key.revision);
        let mut get = PageRowGet::new(vec![partition]);
        if let Some(path) = path {
            get = get.sort_keys(vec![path.to_string()]);
        }
        self.read::<_, PageRow>(get).await
    }

    /// Writes one page row, if the condition holds of the row stored under its key
    ///
    /// # Arguments
    ///
    /// * `row` - The row to write
    /// * `expect` - What must be stored under its key for it to be written
    #[instrument(name = "ShoalBackend::write_page", skip_all, err(Debug))]
    async fn write_page(&self, row: PageRow, expect: Expect) -> anyhow::Result<Written> {
        // each write is sent alone and its answer checked, never drained from a stream
        let sent = match expect {
            Expect::Absent => self.client.send_one(row.if_absent()).await,
            Expect::Version(read) => {
                // only over the version read
                let filter = PageRowFilter {
                    version: Some(vec![read]),
                };
                self.client.send_one(row.if_matches(filter)).await
            }
        };
        written(sent)
    }

    /// Lists the paths and versions stored in a revision's partition of pages, without their text
    ///
    /// # Arguments
    ///
    /// * `key` - The revision's key
    #[instrument(name = "ShoalBackend::page_keys", skip_all, err(Debug))]
    async fn page_keys(&self, key: &RevisionKey) -> anyhow::Result<Vec<PageKey>> {
        // the whole partition, projected to its keys
        let partition = (key.project.clone(), key.plan.clone(), key.revision);
        let get = PageRowGet::new(vec![partition]).projection::<PageKey>();
        self.read::<_, PageKey>(get).await
    }

    /// Writes page rows over whatever is stored under their keys, every answer checked
    ///
    /// # Arguments
    ///
    /// * `rows` - The rows to write
    #[instrument(name = "ShoalBackend::write_pages", skip_all, err(Debug))]
    async fn write_pages(&self, rows: Vec<PageRow>) -> anyhow::Result<()> {
        // nothing to send is nothing to check
        if rows.is_empty() {
            return Ok(());
        }
        // one bundle, whose every answer `exec` checks, which draining its stream would not
        let mut bundle = self.client.query();
        for row in rows {
            bundle.add_mut(row);
        }
        self.client
            .exec(bundle)
            .await
            .map_err(|error| anyhow::anyhow!("writing page rows failed: {error:?}"))?;
        Ok(())
    }

    /// Deletes pages from a revision's partition, every answer checked
    ///
    /// A delete of a row that isn't stored is answered as `QueryDidNotSucceed`, as a node's is,
    /// and is no failure here.
    ///
    /// # Arguments
    ///
    /// * `key` - The revision's key
    /// * `paths` - The paths of the pages to delete
    #[instrument(name = "ShoalBackend::delete_pages", skip_all, err(Debug))]
    async fn delete_pages(&self, key: &RevisionKey, paths: Vec<String>) -> anyhow::Result<()> {
        // nothing to send is nothing to check
        if paths.is_empty() {
            return Ok(());
        }
        // one bundle of deletes, shoal having no way to delete a partition
        let mut bundle = self.client.query();
        for path in paths {
            bundle.add_mut(PageRowDelete::new(
                key.project.clone(),
                key.plan.clone(),
                key.revision,
                path,
            ));
        }
        match self.client.exec(bundle).await {
            Ok(_) => Ok(()),
            // a delete that found nothing to delete worked, which makes a prune tried again
            // harmless
            Err(Errors::QueryDidNotSucceed { .. }) => Ok(()),
            Err(Errors::BulkErrors(errors))
                if errors
                    .iter()
                    .all(|error| matches!(error, Errors::QueryDidNotSucceed { .. })) =>
            {
                Ok(())
            }
            Err(error) => anyhow::bail!("deleting page rows failed: {error:?}"),
        }
    }

    /// Lists the queue rows stored in a project's partition, in rank order
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    #[instrument(name = "ShoalBackend::queue", skip_all, err(Debug))]
    async fn queue(&self, project: &str) -> anyhow::Result<Vec<QueueRow>> {
        // a project's queue sits in that project's partition
        let get = QueueRowGet::new(vec![project.to_string()]);
        self.read::<_, QueueRow>(get).await
    }

    /// Writes a queue row only if none is stored under its rank
    ///
    /// # Arguments
    ///
    /// * `row` - The row to write
    #[instrument(name = "ShoalBackend::insert_queue", skip_all, err(Debug))]
    async fn insert_queue(&self, row: QueueRow) -> anyhow::Result<Written> {
        // `if_absent` refuses it where a row is stored
        written(self.client.send_one(row.if_absent()).await)
    }

    /// Deletes a queue row, only if the row stored under its rank is still this one
    ///
    /// # Arguments
    ///
    /// * `row` - The row to delete, as it was read
    #[instrument(name = "ShoalBackend::delete_queue", skip_all, err(Debug))]
    async fn delete_queue(&self, row: &QueueRow) -> anyhow::Result<Written> {
        // the row under its rank, only if it still names the node and write it was read with
        let delete = QueueRowDelete::new(row.project.clone(), row.rank.clone());
        let filter = QueueRowFilter {
            plan: Some(vec![row.plan.clone()]),
            id: Some(vec![row.id.clone()]),
            seq: Some(vec![row.seq]),
        };
        written(self.client.send_one(delete.if_matches(filter)).await)
    }

    /// Reads the work rows stored in a project's partition, in node order, or the one of a node
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    /// * `node` - The one node's name within its project, or `None` for all of them
    #[instrument(name = "ShoalBackend::work", skip_all, err(Debug))]
    async fn work(&self, project: &str, node: Option<&str>) -> anyhow::Result<Vec<WorkRow>> {
        // a project's work records sit in that project's partition
        let mut get = WorkRowGet::new(vec![project.to_string()]);
        if let Some(node) = node {
            get = get.sort_keys(vec![node.to_string()]);
        }
        self.read::<_, WorkRow>(get).await
    }

    /// Writes one work row, if the condition holds of the row stored under its key
    ///
    /// # Arguments
    ///
    /// * `row` - The row to write
    /// * `expect` - What must be stored under its key for it to be written
    #[instrument(name = "ShoalBackend::write_work", skip_all, err(Debug))]
    async fn write_work(&self, row: WorkRow, expect: Expect) -> anyhow::Result<Written> {
        // each write is sent alone and its answer checked, never drained from a stream
        let sent = match expect {
            Expect::Absent => self.client.send_one(row.if_absent()).await,
            Expect::Version(read) => {
                // only over the version read
                let filter = WorkRowFilter {
                    version: Some(vec![read]),
                };
                self.client.send_one(row.if_matches(filter)).await
            }
        };
        written(sent)
    }

    /// Reads the revision rows stored in a node's partition, oldest first, or the one of a number
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    /// * `node` - The node's name within its project, `plan/id`
    /// * `revision` - The one revision's sort key, or `None` for all of them
    #[instrument(name = "ShoalBackend::revisions", skip_all, err(Debug))]
    async fn revisions(
        &self,
        project: &str,
        node: &str,
        revision: Option<&str>,
    ) -> anyhow::Result<Vec<RevisionRow>> {
        // a node's revisions sit in the node's partition
        let mut get = RevisionRowGet::new(vec![(project.to_string(), node.to_string())]);
        if let Some(revision) = revision {
            get = get.sort_keys(vec![revision.to_string()]);
        }
        self.read::<_, RevisionRow>(get).await
    }

    /// Writes one revision row, if the condition holds of the row stored under its key
    ///
    /// # Arguments
    ///
    /// * `row` - The row to write
    /// * `expect` - What must be stored under its key for it to be written
    #[instrument(name = "ShoalBackend::write_revision", skip_all, err(Debug))]
    async fn write_revision(&self, row: RevisionRow, expect: Expect) -> anyhow::Result<Written> {
        // each write is sent alone and its answer checked, never drained from a stream
        let sent = match expect {
            Expect::Absent => self.client.send_one(row.if_absent()).await,
            Expect::Version(read) => {
                // only over the version read
                let filter = RevisionRowFilter {
                    version: Some(vec![read]),
                };
                self.client.send_one(row.if_matches(filter)).await
            }
        };
        written(sent)
    }

    /// Reads the file rows stored in a revision's partition, in path order, or the one at a path
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    /// * `node` - The node's name within its project, `plan/id`
    /// * `revision` - The revision's number
    /// * `path` - The one file's path, or `None` for all of them
    #[instrument(name = "ShoalBackend::revision_files", skip_all, err(Debug))]
    async fn revision_files(
        &self,
        project: &str,
        node: &str,
        revision: u64,
        path: Option<&str>,
    ) -> anyhow::Result<Vec<RevisionFileRow>> {
        // a revision's files sit in the revision's partition
        let partition = (project.to_string(), node.to_string(), revision);
        let mut get = RevisionFileRowGet::new(vec![partition]);
        if let Some(path) = path {
            get = get.sort_keys(vec![path.to_string()]);
        }
        self.read::<_, RevisionFileRow>(get).await
    }

    /// Writes revision file rows over whatever is stored under their keys, every answer checked
    ///
    /// # Arguments
    ///
    /// * `rows` - The rows to write
    #[instrument(name = "ShoalBackend::write_revision_files", skip_all, err(Debug))]
    async fn write_revision_files(&self, rows: Vec<RevisionFileRow>) -> anyhow::Result<()> {
        // nothing to send is nothing to check
        if rows.is_empty() {
            return Ok(());
        }
        // one bundle, whose every answer `exec` checks, which draining its stream would not
        let mut bundle = self.client.query();
        for row in rows {
            bundle.add_mut(row);
        }
        self.client
            .exec(bundle)
            .await
            .map_err(|error| anyhow::anyhow!("writing revision file rows failed: {error:?}"))?;
        Ok(())
    }

    /// Reads the comment rows stored in a plan's partition, in number order, or the one of a
    /// number
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    /// * `plan` - The plan's name within its project
    /// * `number` - The one comment's sort key, or `None` for all of them
    #[instrument(name = "ShoalBackend::comments", skip_all, err(Debug))]
    async fn comments(
        &self,
        project: &str,
        plan: &str,
        number: Option<&str>,
    ) -> anyhow::Result<Vec<CommentRow>> {
        // a plan's comments sit in the plan's partition
        let mut get = CommentRowGet::new(vec![(project.to_string(), plan.to_string())]);
        if let Some(number) = number {
            get = get.sort_keys(vec![number.to_string()]);
        }
        self.read::<_, CommentRow>(get).await
    }

    /// Writes one comment row, if the condition holds of the row stored under its key
    ///
    /// # Arguments
    ///
    /// * `row` - The row to write
    /// * `expect` - What must be stored under its key for it to be written
    #[instrument(name = "ShoalBackend::write_comment", skip_all, err(Debug))]
    async fn write_comment(&self, row: CommentRow, expect: Expect) -> anyhow::Result<Written> {
        // each write is sent alone and its answer checked, never drained from a stream
        let sent = match expect {
            Expect::Absent => self.client.send_one(row.if_absent()).await,
            Expect::Version(read) => {
                // only over the version read
                let filter = CommentRowFilter {
                    version: Some(vec![read]),
                };
                self.client.send_one(row.if_matches(filter)).await
            }
        };
        written(sent)
    }

    /// Reads every loop row, in pane order, or the one of a pane
    ///
    /// # Arguments
    ///
    /// * `pane` - The one pane's key, or `None` for every loop
    #[instrument(name = "ShoalBackend::loops", skip_all, err(Debug))]
    async fn loops(&self, pane: Option<&str>) -> anyhow::Result<Vec<LoopRow>> {
        // every loop sits in the one listing partition
        let mut get = LoopRowGet::new(vec![LOOPS.to_string()]);
        if let Some(pane) = pane {
            get = get.sort_keys(vec![pane.to_string()]);
        }
        self.read::<_, LoopRow>(get).await
    }

    /// Writes one loop row, if the condition holds of the row stored under its key
    ///
    /// # Arguments
    ///
    /// * `row` - The row to write
    /// * `expect` - What must be stored under its key for it to be written
    #[instrument(name = "ShoalBackend::write_loop", skip_all, err(Debug))]
    async fn write_loop(&self, row: LoopRow, expect: Expect) -> anyhow::Result<Written> {
        // each write is sent alone and its answer checked, never drained from a stream
        let sent = match expect {
            Expect::Absent => self.client.send_one(row.if_absent()).await,
            Expect::Version(read) => {
                // only over the version read
                let filter = LoopRowFilter {
                    version: Some(vec![read]),
                };
                self.client.send_one(row.if_matches(filter)).await
            }
        };
        written(sent)
    }

    /// Deletes one loop row, if it is still at the version it was read at
    ///
    /// # Arguments
    ///
    /// * `row` - The row to delete, as it was read
    #[instrument(name = "ShoalBackend::delete_loop", skip_all, err(Debug))]
    async fn delete_loop(&self, row: &LoopRow) -> anyhow::Result<Written> {
        // the row under its pane, only if no write moved it on since the read
        let delete = LoopRowDelete::new(row.list.clone(), row.pane.clone());
        let filter = LoopRowFilter {
            version: Some(vec![row.version]),
        };
        written(self.client.send_one(delete.if_matches(filter)).await)
    }

    /// Reads a node's decision rows, in number order
    ///
    /// # Arguments
    ///
    /// * `project` - The project the node's plan belongs to
    /// * `node` - The node's name within its project, `plan/id`
    #[instrument(name = "ShoalBackend::decisions", skip_all, err(Debug))]
    async fn decisions(&self, project: &str, node: &str) -> anyhow::Result<Vec<DecisionRow>> {
        // a node's decisions sit in the node's partition
        let get = DecisionRowGet::new(vec![(project.to_string(), node.to_string())]);
        self.read::<_, DecisionRow>(get).await
    }

    /// Writes one decision row, if the condition holds of the row stored under its key
    ///
    /// # Arguments
    ///
    /// * `row` - The row to write
    /// * `expect` - What must be stored under its key for it to be written
    #[instrument(name = "ShoalBackend::write_decision", skip_all, err(Debug))]
    async fn write_decision(&self, row: DecisionRow, expect: Expect) -> anyhow::Result<Written> {
        // each write is sent alone and its answer checked, never drained from a stream
        let sent = match expect {
            Expect::Absent => self.client.send_one(row.if_absent()).await,
            Expect::Version(read) => {
                // only over the version read
                let filter = DecisionRowFilter {
                    version: Some(vec![read]),
                };
                self.client.send_one(row.if_matches(filter)).await
            }
        };
        written(sent)
    }

    /// Reads every user row, in name order, or the one of a name
    ///
    /// # Arguments
    ///
    /// * `name` - The one user's name, or `None` for every user
    #[instrument(name = "ShoalBackend::users", skip_all, err(Debug))]
    async fn users(&self, name: Option<&str>) -> anyhow::Result<Vec<UserRow>> {
        // every user sits in the one listing partition
        let mut get = UserRowGet::new(vec![USERS.to_string()]);
        if let Some(name) = name {
            get = get.sort_keys(vec![name.to_string()]);
        }
        self.read::<_, UserRow>(get).await
    }

    /// Writes one user row, if the condition holds of the row stored under its key
    ///
    /// # Arguments
    ///
    /// * `row` - The row to write
    /// * `expect` - What must be stored under its key for it to be written
    #[instrument(name = "ShoalBackend::write_user", skip_all, err(Debug))]
    async fn write_user(&self, row: UserRow, expect: Expect) -> anyhow::Result<Written> {
        // each write is sent alone and its answer checked, never drained from a stream
        let sent = match expect {
            Expect::Absent => self.client.send_one(row.if_absent()).await,
            Expect::Version(read) => {
                // only over the version read
                let filter = UserRowFilter {
                    version: Some(vec![read]),
                };
                self.client.send_one(row.if_matches(filter)).await
            }
        };
        written(sent)
    }

    /// Deletes one user row, if it is still at the version it was read at
    ///
    /// # Arguments
    ///
    /// * `row` - The row to delete, as it was read
    #[instrument(name = "ShoalBackend::delete_user", skip_all, err(Debug))]
    async fn delete_user(&self, row: &UserRow) -> anyhow::Result<Written> {
        // the row under its name, only if no write moved it on since the read
        let delete = UserRowDelete::new(row.list.clone(), row.name.clone());
        let filter = UserRowFilter {
            version: Some(vec![row.version]),
        };
        written(self.client.send_one(delete.if_matches(filter)).await)
    }

    /// Reads every token row, in hash order
    #[instrument(name = "ShoalBackend::tokens", skip_all, err(Debug))]
    async fn tokens(&self) -> anyhow::Result<Vec<TokenRow>> {
        // every token sits in the one listing partition
        let get = TokenRowGet::new(vec![TOKENS.to_string()]);
        self.read::<_, TokenRow>(get).await
    }

    /// Reads the token row kept under a token's hash, if one is
    ///
    /// # Arguments
    ///
    /// * `hash` - The token's SHA-256, as 64 lowercase hex digits
    #[instrument(name = "ShoalBackend::token", skip_all, err(Debug))]
    async fn token(&self, hash: &str) -> anyhow::Result<Option<TokenRow>> {
        // every token sits in the one listing partition, under its hash
        let get = TokenRowGet::new(vec![TOKENS.to_string()]).sort_keys(vec![hash.to_string()]);
        let rows = self.read::<_, TokenRow>(get).await?;
        Ok(rows.into_iter().next())
    }

    /// Writes one token row, if the condition holds of the row stored under its key
    ///
    /// # Arguments
    ///
    /// * `row` - The row to write
    /// * `expect` - What must be stored under its key for it to be written
    #[instrument(name = "ShoalBackend::write_token", skip_all, err(Debug))]
    async fn write_token(&self, row: TokenRow, expect: Expect) -> anyhow::Result<Written> {
        // each write is sent alone and its answer checked, never drained from a stream
        let sent = match expect {
            Expect::Absent => self.client.send_one(row.if_absent()).await,
            Expect::Version(read) => {
                // only over the version read
                let filter = TokenRowFilter {
                    version: Some(vec![read]),
                };
                self.client.send_one(row.if_matches(filter)).await
            }
        };
        written(sent)
    }

    /// Deletes one token row, if it is still at the version it was read at
    ///
    /// # Arguments
    ///
    /// * `row` - The row to delete, as it was read
    #[instrument(name = "ShoalBackend::delete_token", skip_all, err(Debug))]
    async fn delete_token(&self, row: &TokenRow) -> anyhow::Result<Written> {
        // the row under its hash, only if no write moved it on since the read
        let delete = TokenRowDelete::new(row.list.clone(), row.hash.clone());
        let filter = TokenRowFilter {
            version: Some(vec![row.version]),
        };
        written(self.client.send_one(delete.if_matches(filter)).await)
    }

    /// Reads every remote row, in project order
    #[instrument(name = "ShoalBackend::remotes", skip_all, err(Debug))]
    async fn remotes(&self) -> anyhow::Result<Vec<RemoteRow>> {
        // every remote sits in the one listing partition
        let get = RemoteRowGet::new(vec![REMOTES.to_string()]);
        self.read::<_, RemoteRow>(get).await
    }

    /// Writes one remote row, if the condition holds of the row stored under its key
    ///
    /// # Arguments
    ///
    /// * `row` - The row to write
    /// * `expect` - What must be stored under its key for it to be written
    #[instrument(name = "ShoalBackend::write_remote", skip_all, err(Debug))]
    async fn write_remote(&self, row: RemoteRow, expect: Expect) -> anyhow::Result<Written> {
        // each write is sent alone and its answer checked, never drained from a stream
        let sent = match expect {
            Expect::Absent => self.client.send_one(row.if_absent()).await,
            Expect::Version(read) => {
                // only over the version read
                let filter = RemoteRowFilter {
                    version: Some(vec![read]),
                };
                self.client.send_one(row.if_matches(filter)).await
            }
        };
        written(sent)
    }

    /// Deletes rows by their full keys, in one bundle, a row not stored deleting nothing
    ///
    /// # Arguments
    ///
    /// * `rows` - The keys of the rows to delete
    #[instrument(name = "ShoalBackend::delete_rows", skip_all, err(Debug))]
    async fn delete_rows(&self, rows: Vec<RowKey>) -> anyhow::Result<()> {
        // nothing to send is nothing to check
        if rows.is_empty() {
            return Ok(());
        }
        // one bundle of deletes, each by its row's full key
        let mut bundle = self.client.query();
        for row in rows {
            match row {
                RowKey::Work { project, node } => {
                    bundle.add_mut(WorkRowDelete::new(project, node));
                }
                RowKey::Revision {
                    project,
                    node,
                    revision,
                } => {
                    bundle.add_mut(RevisionRowDelete::new(project, node, revision));
                }
                RowKey::RevisionFile {
                    project,
                    node,
                    revision,
                    path,
                } => {
                    bundle.add_mut(RevisionFileRowDelete::new(project, node, revision, path));
                }
                RowKey::Comment {
                    project,
                    plan,
                    number,
                } => {
                    bundle.add_mut(CommentRowDelete::new(project, plan, number));
                }
                RowKey::Decision {
                    project,
                    node,
                    number,
                } => {
                    bundle.add_mut(DecisionRowDelete::new(project, node, number));
                }
                RowKey::Attachment {
                    project,
                    node,
                    name,
                } => {
                    bundle.add_mut(AttachmentRowDelete::new(project, node, name));
                }
                RowKey::TestRun { project, node, run } => {
                    bundle.add_mut(TestRunRowDelete::new(project, node, run));
                }
                RowKey::TestCommand { project, command } => {
                    bundle.add_mut(TestCommandRowDelete::new(project, command));
                }
                RowKey::TestResult { project, node, key } => {
                    bundle.add_mut(TestResultRowDelete::new(project, node, key));
                }
                RowKey::Edit {
                    project,
                    subject,
                    key,
                } => {
                    bundle.add_mut(EditRowDelete::new(project, subject, key));
                }
                RowKey::Activity { project, plan, key } => {
                    bundle.add_mut(ActivityRowDelete::new(project, plan, key));
                }
                RowKey::PlanBranch { project, plan } => {
                    bundle.add_mut(PlanBranchRowDelete::new(project, plan));
                }
                RowKey::PlanDocs { project, plan } => {
                    bundle.add_mut(PlanDocsRowDelete::new(project, plan));
                }
                RowKey::EveryonePreferences { project, plan } => {
                    bundle.add_mut(EveryonePreferencesRowDelete::new(project, plan));
                }
                RowKey::Note {
                    project,
                    plan,
                    name,
                } => {
                    bundle.add_mut(NoteRowDelete::new(project, plan, name));
                }
                RowKey::Promotion { project, plan, key } => {
                    bundle.add_mut(PromotionRowDelete::new(project, plan, key));
                }
                RowKey::Vector {
                    project,
                    scope,
                    shard,
                    link,
                } => {
                    bundle.add_mut(VectorRowDelete::new(project, scope, shard, link));
                }
                RowKey::CodeBlob {
                    project,
                    shard,
                    key,
                } => {
                    bundle.add_mut(CodeBlobRowDelete::new(project, shard, key));
                }
                RowKey::CodeCommit {
                    project,
                    shard,
                    sha,
                } => {
                    bundle.add_mut(CodeCommitRowDelete::new(project, shard, sha));
                }
                RowKey::CodeBranch { project, branch } => {
                    bundle.add_mut(CodeBranchRowDelete::new(project, branch));
                }
                RowKey::CodeEdges {
                    project,
                    shard,
                    key,
                } => {
                    bundle.add_mut(CodeEdgesRowDelete::new(project, shard, key));
                }
                RowKey::CodeCommitEdges {
                    project,
                    shard,
                    sha,
                } => {
                    bundle.add_mut(CodeCommitEdgesRowDelete::new(project, shard, sha));
                }
                RowKey::CodeReach { project, key } => {
                    bundle.add_mut(CodeReachRowDelete::new(project, key));
                }
                RowKey::CodeCoverage { project, key } => {
                    bundle.add_mut(CodeCoverageRowDelete::new(project, key));
                }
                RowKey::Tie { project, plan, key } => {
                    bundle.add_mut(TieRowDelete::new(project, plan, key));
                }
                RowKey::Plan { project, name } => {
                    bundle.add_mut(PlanRowDelete::new(project, name));
                }
                RowKey::Remote { project } => {
                    bundle.add_mut(RemoteRowDelete::new(REMOTES.to_string(), project));
                }
                RowKey::Project { name } => {
                    bundle.add_mut(ProjectRowDelete::new(PROJECTS.to_string(), name));
                }
            }
        }
        match self.client.exec(bundle).await {
            Ok(_) => Ok(()),
            // a delete that found nothing to delete worked, so a delete tried again is harmless
            Err(Errors::QueryDidNotSucceed { .. }) => Ok(()),
            Err(Errors::BulkErrors(errors))
                if errors
                    .iter()
                    .all(|error| matches!(error, Errors::QueryDidNotSucceed { .. })) =>
            {
                Ok(())
            }
            Err(error) => Err(anyhow::anyhow!("deleting rows failed: {error:?}")),
        }
    }

    /// Reads the branch rows of a project's plans, in plan order
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    #[instrument(name = "ShoalBackend::plan_branches", skip_all, err(Debug))]
    async fn plan_branches(&self, project: &str) -> anyhow::Result<Vec<PlanBranchRow>> {
        // a project's plans' branches sit in that project's partition
        let get = PlanBranchRowGet::new(vec![project.to_string()]);
        self.read::<_, PlanBranchRow>(get).await
    }

    /// Writes one plan's branch row, if the condition holds of the row stored under its key
    ///
    /// # Arguments
    ///
    /// * `row` - The row to write
    /// * `expect` - What must be stored under its key for it to be written
    #[instrument(name = "ShoalBackend::write_plan_branch", skip_all, err(Debug))]
    async fn write_plan_branch(
        &self,
        row: PlanBranchRow,
        expect: Expect,
    ) -> anyhow::Result<Written> {
        // each write is sent alone and its answer checked, never drained from a stream
        let sent = match expect {
            Expect::Absent => self.client.send_one(row.if_absent()).await,
            Expect::Version(read) => {
                // only over the version read
                let filter = PlanBranchRowFilter {
                    version: Some(vec![read]),
                };
                self.client.send_one(row.if_matches(filter)).await
            }
        };
        written(sent)
    }

    /// Reads the docs rows of a project's plans, in plan order
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    #[instrument(name = "ShoalBackend::plan_docs", skip_all, err(Debug))]
    async fn plan_docs(&self, project: &str) -> anyhow::Result<Vec<PlanDocsRow>> {
        // read every docs row in the project's partition, where all of its plans' docs sit
        let get = PlanDocsRowGet::new(vec![project.to_string()]);
        self.read::<_, PlanDocsRow>(get).await
    }

    /// Writes one plan's docs row, if the condition holds of the row stored under its key
    ///
    /// # Arguments
    ///
    /// * `row` - The row to write
    /// * `expect` - What must be stored under its key for it to be written
    #[instrument(name = "ShoalBackend::write_plan_docs", skip_all, err(Debug))]
    async fn write_plan_docs(&self, row: PlanDocsRow, expect: Expect) -> anyhow::Result<Written> {
        // send the write alone so its answer is checked, rather than draining it from a stream
        let sent = match expect {
            // write the row only where no row is yet
            Expect::Absent => self.client.send_one(row.if_absent()).await,
            Expect::Version(read) => {
                // write the row only over the version read
                let filter = PlanDocsRowFilter {
                    version: Some(vec![read]),
                };
                self.client.send_one(row.if_matches(filter)).await
            }
        };
        written(sent)
    }

    /// Reads a subject's edit rows, newest first, after a key if one is named, at most a number
    /// of them
    ///
    /// # Arguments
    ///
    /// * `project` - The project the subject belongs to
    /// * `subject` - What was edited
    /// * `older` - The key to read the rows after, not including it, or `None` for the newest
    /// * `limit` - The most rows to read
    #[instrument(name = "ShoalBackend::edits", skip_all, err(Debug))]
    async fn edits(
        &self,
        project: &str,
        subject: &str,
        older: Option<&str>,
        limit: usize,
    ) -> anyhow::Result<Vec<EditRow>> {
        // a subject's edits sit in its partition, newest first, so the limit stops at the oldest
        // wanted
        let mut get =
            EditRowGet::new(vec![(project.to_string(), subject.to_string())]).limit(limit);
        // a cursor starts the walk past the last row of the page before
        if let Some(older) = older {
            get = get.sort_range(SortRange::after(older.to_string()));
        }
        self.read::<_, EditRow>(get).await
    }

    /// Reads the edit rows one write kept under its key, in each of the subjects named that kept
    /// one
    ///
    /// # Arguments
    ///
    /// * `project` - The project every subject belongs to
    /// * `key` - The write's key, which each of its edit rows shares
    /// * `subjects` - The subjects whose rows to read
    #[instrument(name = "ShoalBackend::edits_at", skip_all, err(Debug))]
    async fn edits_at(
        &self,
        project: &str,
        key: &str,
        subjects: Vec<String>,
    ) -> anyhow::Result<Vec<EditRow>> {
        // no subject is nothing to ask for
        if subjects.is_empty() {
            return Ok(Vec::new());
        }
        // one get over every subject's partition, naming the write's one key in each
        let partitions = subjects
            .into_iter()
            .map(|subject| (project.to_string(), subject))
            .collect();
        let get = EditRowGet::new(partitions).sort_keys(vec![key.to_string()]);
        self.read::<_, EditRow>(get).await
    }

    /// Writes edit rows, and the plan-wide activity rows beside them, over whatever is stored
    /// under their keys, in one bundle, every answer checked
    ///
    /// # Arguments
    ///
    /// * `rows` - The edit rows to write
    /// * `activity` - The activity rows to write with them
    #[instrument(name = "ShoalBackend::write_edits", skip_all, err(Debug))]
    async fn write_edits(
        &self,
        rows: Vec<EditRow>,
        activity: Vec<ActivityRow>,
    ) -> anyhow::Result<()> {
        // nothing to send is nothing to check
        if rows.is_empty() && activity.is_empty() {
            return Ok(());
        }
        // one bundle of both tables' rows, whose every answer `exec` checks, which draining its
        // stream would not
        let mut bundle = self.client.query();
        for row in rows {
            bundle.add_mut(row);
        }
        for row in activity {
            bundle.add_mut(row);
        }
        self.client
            .exec(bundle)
            .await
            .map_err(|error| anyhow::anyhow!("writing edit rows failed: {error:?}"))?;
        Ok(())
    }

    /// Reads a plan's activity rows, newest first, after a key if one is named, at most a number
    /// of them
    ///
    /// # Arguments
    ///
    /// * `plan` - The plan's full name
    /// * `older` - The key to read the rows after, not including it, or `None` for the newest
    /// * `limit` - The most rows to read
    #[instrument(name = "ShoalBackend::activity", skip_all, err(Debug))]
    async fn activity(
        &self,
        plan: &PlanName,
        older: Option<&str>,
        limit: usize,
    ) -> anyhow::Result<Vec<ActivityRow>> {
        // a plan's activity sits in its partition, newest first, so the limit stops at the oldest
        // wanted
        let partition = (plan.project.clone(), plan.plan.clone());
        let mut get = ActivityRowGet::new(vec![partition]).limit(limit);
        // a cursor starts the walk past the last row of the page before
        if let Some(older) = older {
            get = get.sort_range(SortRange::after(older.to_string()));
        }
        self.read::<_, ActivityRow>(get).await
    }

    /// Writes one activity row only if none is stored under its key
    ///
    /// # Arguments
    ///
    /// * `row` - The activity row to write
    #[instrument(name = "ShoalBackend::insert_activity", skip_all, err(Debug))]
    async fn insert_activity(&self, row: ActivityRow) -> anyhow::Result<Written> {
        // `if_absent` refuses it where a row is stored
        written(self.client.send_one(row.if_absent()).await)
    }

    /// Reads the attachment rows stored in a node's partition, in name order, or the one of a
    /// name
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    /// * `node` - The node's name within its project, `plan/id`
    /// * `name` - The one attachment's name, or `None` for all of them
    #[instrument(name = "ShoalBackend::attachments", skip_all, err(Debug))]
    async fn attachments(
        &self,
        project: &str,
        node: &str,
        name: Option<&str>,
    ) -> anyhow::Result<Vec<AttachmentRow>> {
        // a node's attachments sit in the node's partition
        let mut get = AttachmentRowGet::new(vec![(project.to_string(), node.to_string())]);
        if let Some(name) = name {
            get = get.sort_keys(vec![name.to_string()]);
        }
        self.read::<_, AttachmentRow>(get).await
    }

    /// Writes one attachment row, if the condition holds of the row stored under its key
    ///
    /// # Arguments
    ///
    /// * `row` - The row to write
    /// * `expect` - What must be stored under its key for it to be written
    #[instrument(name = "ShoalBackend::write_attachment", skip_all, err(Debug))]
    async fn write_attachment(
        &self,
        row: AttachmentRow,
        expect: Expect,
    ) -> anyhow::Result<Written> {
        // each write is sent alone and its answer checked, never drained from a stream
        let sent = match expect {
            Expect::Absent => self.client.send_one(row.if_absent()).await,
            Expect::Version(read) => {
                // only over the version read
                let filter = AttachmentRowFilter {
                    version: Some(vec![read]),
                };
                self.client.send_one(row.if_matches(filter)).await
            }
        };
        written(sent)
    }

    /// Deletes one attachment row, if it is still at the version it was read at
    ///
    /// # Arguments
    ///
    /// * `row` - The row to delete, as it was read
    #[instrument(name = "ShoalBackend::delete_attachment", skip_all, err(Debug))]
    async fn delete_attachment(&self, row: &AttachmentRow) -> anyhow::Result<Written> {
        // the row under its name, only if no write moved it on since the read
        let delete =
            AttachmentRowDelete::new(row.project.clone(), row.node.clone(), row.name.clone());
        let filter = AttachmentRowFilter {
            version: Some(vec![row.version]),
        };
        written(self.client.send_one(delete.if_matches(filter)).await)
    }

    /// Writes an object's bytes whole at a path in the attachments' bucket, over any kept there
    ///
    /// # Arguments
    ///
    /// * `path` - The object's path
    /// * `bytes` - Its bytes
    /// * `content_type` - The media type it says it is
    #[instrument(name = "ShoalBackend::put_object", skip(self, bytes), err(Debug))]
    async fn put_object(&self, path: &str, bytes: &[u8], content_type: &str) -> anyhow::Result<()> {
        // the object says what it is, as a stat of it reads back
        let attributes = Attributes {
            content_type: content_type.to_string(),
            ..Attributes::default()
        };
        let options = PutOptions::default().attributes(attributes);
        // written whole, under an identity the handle's retries reuse
        self.client
            .bucket::<Attachments>()
            .put_with(path, bytes, &options)
            .await?;
        Ok(())
    }

    /// Reads an object's bytes from the attachments' bucket, or `None` if none is kept at its
    /// path
    ///
    /// # Arguments
    ///
    /// * `path` - The object's path
    #[instrument(name = "ShoalBackend::get_object", skip(self), err(Debug))]
    async fn get_object(&self, path: &str) -> anyhow::Result<Option<Vec<u8>>> {
        match self.client.bucket::<Attachments>().get(path).await {
            // read whole, range by range
            Ok((_, bytes)) => Ok(Some(bytes)),
            // nothing kept there is an answer, not a failure
            Err(Errors::Object {
                outcome: ObjectOutcome::NotFound,
                ..
            }) => Ok(None),
            Err(error) => Err(error.into()),
        }
    }

    /// Deletes an object from the attachments' bucket, saying whether one was kept at its path
    ///
    /// # Arguments
    ///
    /// * `path` - The object's path
    #[instrument(name = "ShoalBackend::delete_object", skip(self), err(Debug))]
    async fn delete_object(&self, path: &str) -> anyhow::Result<bool> {
        Ok(self.client.bucket::<Attachments>().delete(path).await?)
    }

    /// Reads a node's test run rows, in run id order
    ///
    /// # Arguments
    ///
    /// * `project` - The project the node's plan belongs to
    /// * `node` - The node's name within its project, `plan/id`
    #[instrument(name = "ShoalBackend::test_runs", skip_all, err(Debug))]
    async fn test_runs(&self, project: &str, node: &str) -> anyhow::Result<Vec<TestRunRow>> {
        // a node's runs sit in the node's partition
        let get = TestRunRowGet::new(vec![(project.to_string(), node.to_string())]);
        self.read::<_, TestRunRow>(get).await
    }

    /// Writes one test run row over whatever is stored under its key
    ///
    /// # Arguments
    ///
    /// * `row` - The row to write
    #[instrument(name = "ShoalBackend::write_test_run", skip_all, err(Debug))]
    async fn write_test_run(&self, row: TestRunRow) -> anyhow::Result<()> {
        // a bundle of the one row, whose answer `exec` checks
        let mut bundle = self.client.query();
        bundle.add_mut(row);
        self.client
            .exec(bundle)
            .await
            .map_err(|error| anyhow::anyhow!("writing a test run's row failed: {error:?}"))?;
        Ok(())
    }

    /// Reads a project's command rows, in command order
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    #[instrument(name = "ShoalBackend::test_commands", skip_all, err(Debug))]
    async fn test_commands(&self, project: &str) -> anyhow::Result<Vec<TestCommandRow>> {
        // a project's commands sit in the project's partition
        let get = TestCommandRowGet::new(vec![project.to_string()]);
        self.read::<_, TestCommandRow>(get).await
    }

    /// Writes one command row over whatever is stored under its key
    ///
    /// # Arguments
    ///
    /// * `row` - The row to write
    #[instrument(name = "ShoalBackend::write_test_command", skip_all, err(Debug))]
    async fn write_test_command(&self, row: TestCommandRow) -> anyhow::Result<()> {
        // a bundle of the one row, whose answer `exec` checks
        let mut bundle = self.client.query();
        bundle.add_mut(row);
        self.client
            .exec(bundle)
            .await
            .map_err(|error| anyhow::anyhow!("writing a command's last run failed: {error:?}"))?;
        Ok(())
    }

    /// Reads a node's test result rows in key order, those of one last path segment alone if
    /// it is named
    ///
    /// # Arguments
    ///
    /// * `project` - The project the node's plan belongs to
    /// * `node` - The node's name within its project, `plan/id`
    /// * `leaf` - The tests' last path segment, or `None` for every result
    #[instrument(name = "ShoalBackend::test_results", skip_all, err(Debug))]
    async fn test_results(
        &self,
        project: &str,
        node: &str,
        leaf: Option<&str>,
    ) -> anyhow::Result<Vec<TestResultRow>> {
        // a node's results sit in the node's partition, a segment's in one range of it
        let mut get = TestResultRowGet::new(vec![(project.to_string(), node.to_string())]);
        if let Some(leaf) = leaf {
            let (start, end) = test_leaf_range(leaf);
            get = get.sort_range(SortRange::new(Bound::Included(start), Bound::Excluded(end)));
        }
        self.read::<_, TestResultRow>(get).await
    }

    /// Writes test result rows over whatever is stored under their keys, in one bundle, every
    /// answer checked
    ///
    /// # Arguments
    ///
    /// * `rows` - The rows to write
    #[instrument(name = "ShoalBackend::write_test_results", skip_all, err(Debug))]
    async fn write_test_results(&self, rows: Vec<TestResultRow>) -> anyhow::Result<()> {
        // nothing to send is nothing to check
        if rows.is_empty() {
            return Ok(());
        }
        // one bundle of them all, whose every answer `exec` checks
        let mut bundle = self.client.query();
        for row in rows {
            bundle.add_mut(row);
        }
        self.client
            .exec(bundle)
            .await
            .map_err(|error| anyhow::anyhow!("writing test results failed: {error:?}"))?;
        Ok(())
    }

    /// Reads the rows of the preferences set for everyone working a project or its plans, in
    /// plan order
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    #[instrument(name = "ShoalBackend::everyone_preferences", skip_all, err(Debug))]
    async fn everyone_preferences(
        &self,
        project: &str,
    ) -> anyhow::Result<Vec<EveryonePreferencesRow>> {
        // read every row in the project's partition, where its every plan's and each plan's sit
        let get = EveryonePreferencesRowGet::new(vec![project.to_string()]);
        self.read::<_, EveryonePreferencesRow>(get).await
    }

    /// Writes one row of the preferences set for everyone, if the condition holds of the row
    /// stored under its key
    ///
    /// # Arguments
    ///
    /// * `row` - The row to write
    /// * `expect` - What must be stored under its key for it to be written
    #[instrument(
        name = "ShoalBackend::write_everyone_preferences",
        skip_all,
        err(Debug)
    )]
    async fn write_everyone_preferences(
        &self,
        row: EveryonePreferencesRow,
        expect: Expect,
    ) -> anyhow::Result<Written> {
        // send the write alone so its answer is checked, rather than draining it from a stream
        let sent = match expect {
            // write the row only where no row is yet
            Expect::Absent => self.client.send_one(row.if_absent()).await,
            Expect::Version(read) => {
                // write the row only over the version read
                let filter = EveryonePreferencesRowFilter {
                    version: Some(vec![read]),
                };
                self.client.send_one(row.if_matches(filter)).await
            }
        };
        written(sent)
    }

    /// Reads the note rows stored in a plan's partition, in name order, or the one of a name
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    /// * `plan` - The plan's name within its project
    /// * `name` - The one note's name, or `None` for all of them
    #[instrument(name = "ShoalBackend::notes", skip_all, err(Debug))]
    async fn notes(
        &self,
        project: &str,
        plan: &str,
        name: Option<&str>,
    ) -> anyhow::Result<Vec<NoteRow>> {
        // a plan's notes sit in the plan's partition
        let mut get = NoteRowGet::new(vec![(project.to_string(), plan.to_string())]);
        if let Some(name) = name {
            get = get.sort_keys(vec![name.to_string()]);
        }
        self.read::<_, NoteRow>(get).await
    }

    /// Writes one note row, if the condition holds of the row stored under its key
    ///
    /// # Arguments
    ///
    /// * `row` - The row to write
    /// * `expect` - What must be stored under its key for it to be written
    #[instrument(name = "ShoalBackend::write_note", skip_all, err(Debug))]
    async fn write_note(&self, row: NoteRow, expect: Expect) -> anyhow::Result<Written> {
        // each write is sent alone and its answer checked, never drained from a stream
        let sent = match expect {
            Expect::Absent => self.client.send_one(row.if_absent()).await,
            Expect::Version(read) => {
                // only over the version read
                let filter = NoteRowFilter {
                    version: Some(vec![read]),
                };
                self.client.send_one(row.if_matches(filter)).await
            }
        };
        written(sent)
    }

    /// Deletes one note row, if it is still at the version it was read at
    ///
    /// # Arguments
    ///
    /// * `row` - The row to delete, as it was read
    #[instrument(name = "ShoalBackend::delete_note", skip_all, err(Debug))]
    async fn delete_note(&self, row: &NoteRow) -> anyhow::Result<Written> {
        // the row under its name, only if no write moved it on since the read
        let delete = NoteRowDelete::new(row.project.clone(), row.plan.clone(), row.name.clone());
        let filter = NoteRowFilter {
            version: Some(vec![row.version]),
        };
        written(self.client.send_one(delete.if_matches(filter)).await)
    }

    /// Reads the promotion rows stored in a plan's partition, or a project's register entries,
    /// in key order, or the one of a key
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    /// * `plan` - The plan's name within its project, or the empty plan's
    /// * `key` - The one row's key, or `None` for all of them
    #[instrument(name = "ShoalBackend::promotions", skip_all, err(Debug))]
    async fn promotions(
        &self,
        project: &str,
        plan: &str,
        key: Option<&str>,
    ) -> anyhow::Result<Vec<PromotionRow>> {
        // a plan's items, or a project's entries, sit in their partition
        let mut get = PromotionRowGet::new(vec![(project.to_string(), plan.to_string())]);
        if let Some(key) = key {
            get = get.sort_keys(vec![key.to_string()]);
        }
        self.read::<_, PromotionRow>(get).await
    }

    /// Writes one promotion row, if the condition holds of the row stored under its key
    ///
    /// # Arguments
    ///
    /// * `row` - The row to write
    /// * `expect` - What must be stored under its key for it to be written
    #[instrument(name = "ShoalBackend::write_promotion", skip_all, err(Debug))]
    async fn write_promotion(&self, row: PromotionRow, expect: Expect) -> anyhow::Result<Written> {
        // each write is sent alone and its answer checked, never drained from a stream
        let sent = match expect {
            Expect::Absent => self.client.send_one(row.if_absent()).await,
            Expect::Version(read) => {
                // only over the version read
                let filter = PromotionRowFilter {
                    version: Some(vec![read]),
                };
                self.client.send_one(row.if_matches(filter)).await
            }
        };
        written(sent)
    }

    /// Deletes one promotion row, if it is still at the version it was read at
    ///
    /// # Arguments
    ///
    /// * `row` - The row to delete, as it was read
    #[instrument(name = "ShoalBackend::delete_promotion", skip_all, err(Debug))]
    async fn delete_promotion(&self, row: &PromotionRow) -> anyhow::Result<Written> {
        // the row under its key, only if no write moved it on since the read
        let delete =
            PromotionRowDelete::new(row.project.clone(), row.plan.clone(), row.key.clone());
        let filter = PromotionRowFilter {
            version: Some(vec![row.version]),
        };
        written(self.client.send_one(delete.if_matches(filter)).await)
    }

    /// Reads the vector rows stored in one shard of a scope's partitions, in link order, or the
    /// one of a link
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name, or `""` for a user's own
    /// * `scope` - The plan's name, `""` for the project's own, or the user's name
    /// * `shard` - Which of the scope's partitions to read
    /// * `link` - The one row's link, or `None` for all of them
    #[instrument(name = "ShoalBackend::vectors", skip_all, err(Debug))]
    async fn vectors(
        &self,
        project: &str,
        scope: &str,
        shard: u64,
        link: Option<&str>,
    ) -> anyhow::Result<Vec<VectorRow>> {
        // a shard's rows sit in its own partition of the scope's
        let mut get = VectorRowGet::new(vec![(project.to_string(), scope.to_string(), shard)]);
        if let Some(link) = link {
            get = get.sort_keys(vec![link.to_string()]);
        }
        self.read::<_, VectorRow>(get).await
    }

    /// Writes vector rows over whatever is stored under their keys, in one bundle, every answer
    /// checked
    ///
    /// # Arguments
    ///
    /// * `rows` - The rows to write
    #[instrument(name = "ShoalBackend::write_vectors", skip_all, err(Debug))]
    async fn write_vectors(&self, rows: Vec<VectorRow>) -> anyhow::Result<()> {
        // nothing to send is nothing to check
        if rows.is_empty() {
            return Ok(());
        }
        // one bundle of them all, whose every answer `exec` checks
        let mut bundle = self.client.query();
        for row in rows {
            bundle.add_mut(row);
        }
        self.client
            .exec(bundle)
            .await
            .map_err(|error| anyhow::anyhow!("writing vectors failed: {error:?}"))?;
        Ok(())
    }

    /// Reads the keys of a project's code blobs stored in some of its shards, those among the
    /// keys named if any are
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    /// * `shards` - The shards to read
    /// * `keys` - The keys to read, or `None` for every one
    #[instrument(name = "ShoalBackend::code_blob_keys", skip_all, err(Debug))]
    async fn code_blob_keys(
        &self,
        project: &str,
        shards: Vec<u64>,
        keys: Option<Vec<String>>,
    ) -> anyhow::Result<Vec<CodeBlobKey>> {
        // no shard is nothing to ask for
        if shards.is_empty() {
            return Ok(Vec::new());
        }
        // one get over every shard's partition, naming the keys in each, projected to the keys
        let partitions = shards
            .into_iter()
            .map(|shard| (project.to_string(), shard))
            .collect();
        let mut get = CodeBlobRowGet::new(partitions);
        if let Some(keys) = keys {
            get = get.sort_keys(keys);
        }
        self.read::<_, CodeBlobKey>(get.projection::<CodeBlobKey>())
            .await
    }

    /// Reads the code blob rows of keys in one of a project's shards, those stored
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    /// * `shard` - The shard the keys are in
    /// * `keys` - The keys
    #[instrument(name = "ShoalBackend::code_blobs", skip_all, err(Debug))]
    async fn code_blobs(
        &self,
        project: &str,
        shard: u64,
        keys: Vec<String>,
    ) -> anyhow::Result<Vec<CodeBlobRow>> {
        // no key is nothing to ask for
        if keys.is_empty() {
            return Ok(Vec::new());
        }
        let get = CodeBlobRowGet::new(vec![(project.to_string(), shard)]).sort_keys(keys);
        self.read::<_, CodeBlobRow>(get).await
    }

    /// Writes code blob rows over whatever is stored under their keys, in one bundle, every
    /// answer checked
    ///
    /// # Arguments
    ///
    /// * `rows` - The rows to write
    #[instrument(name = "ShoalBackend::write_code_blobs", skip_all, err(Debug))]
    async fn write_code_blobs(&self, rows: Vec<CodeBlobRow>) -> anyhow::Result<()> {
        // nothing to send is nothing to check
        if rows.is_empty() {
            return Ok(());
        }
        // one bundle of them all, whose every answer `exec` checks
        let mut bundle = self.client.query();
        for row in rows {
            bundle.add_mut(row);
        }
        self.client
            .exec(bundle)
            .await
            .map_err(|error| anyhow::anyhow!("writing code blobs failed: {error:?}"))?;
        Ok(())
    }

    /// Reads the keys of every commit stored in one of a project's shards
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    /// * `shard` - The shard to read
    #[instrument(name = "ShoalBackend::code_commit_keys", skip_all, err(Debug))]
    async fn code_commit_keys(
        &self,
        project: &str,
        shard: u64,
    ) -> anyhow::Result<Vec<CodeCommitKey>> {
        // the whole partition, projected to its keys
        let get =
            CodeCommitRowGet::new(vec![(project.to_string(), shard)]).projection::<CodeCommitKey>();
        self.read::<_, CodeCommitKey>(get).await
    }

    /// Reads one commit of a project's code, if it is stored
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    /// * `shard` - The shard it is in
    /// * `sha` - The commit's id
    #[instrument(name = "ShoalBackend::code_commit", skip_all, err(Debug))]
    async fn code_commit(
        &self,
        project: &str,
        shard: u64,
        sha: &str,
    ) -> anyhow::Result<Option<CodeCommitRow>> {
        let get = CodeCommitRowGet::new(vec![(project.to_string(), shard)])
            .sort_keys(vec![sha.to_string()]);
        Ok(self.read::<_, CodeCommitRow>(get).await?.into_iter().next())
    }

    /// Writes one commit of a project's code over whatever is stored under its key
    ///
    /// # Arguments
    ///
    /// * `row` - The row to write
    #[instrument(name = "ShoalBackend::write_code_commit", skip_all, err(Debug))]
    async fn write_code_commit(&self, row: CodeCommitRow) -> anyhow::Result<()> {
        // sent alone, its answer checked
        let mut bundle = self.client.query();
        bundle.add_mut(row);
        self.client
            .exec(bundle)
            .await
            .map_err(|error| anyhow::anyhow!("writing a code commit failed: {error:?}"))?;
        Ok(())
    }

    /// Reads the rows of a project's branches' newest ingested commits, or the one of a branch
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    /// * `branch` - The one branch to read, or `None` for every one
    #[instrument(name = "ShoalBackend::code_branches", skip_all, err(Debug))]
    async fn code_branches(
        &self,
        project: &str,
        branch: Option<&str>,
    ) -> anyhow::Result<Vec<CodeBranchRow>> {
        // the project's partition, whole or the one row of it
        let mut get = CodeBranchRowGet::new(vec![project.to_string()]);
        if let Some(branch) = branch {
            get = get.sort_keys(vec![branch.to_string()]);
        }
        self.read::<_, CodeBranchRow>(get).await
    }

    /// Writes one branch's newest ingested commit over whatever is stored under its key
    ///
    /// # Arguments
    ///
    /// * `row` - The row to write
    #[instrument(name = "ShoalBackend::write_code_branch", skip_all, err(Debug))]
    async fn write_code_branch(&self, row: CodeBranchRow) -> anyhow::Result<()> {
        // sent alone, its answer checked
        let mut bundle = self.client.query();
        bundle.add_mut(row);
        self.client
            .exec(bundle)
            .await
            .map_err(|error| anyhow::anyhow!("writing a code branch failed: {error:?}"))?;
        Ok(())
    }

    /// Reads the keys of a project's edge sets stored in some of its shards, those among the
    /// keys named if any are
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    /// * `shards` - The shards to read
    /// * `keys` - The keys to read, or `None` for every one
    #[instrument(name = "ShoalBackend::code_edge_keys", skip_all, err(Debug))]
    async fn code_edge_keys(
        &self,
        project: &str,
        shards: Vec<u64>,
        keys: Option<Vec<String>>,
    ) -> anyhow::Result<Vec<CodeEdgesKey>> {
        // no shard is nothing to ask for
        if shards.is_empty() {
            return Ok(Vec::new());
        }
        // one get over every shard's partition, naming the keys in each, projected to the keys
        let partitions = shards
            .into_iter()
            .map(|shard| (project.to_string(), shard))
            .collect();
        let mut get = CodeEdgesRowGet::new(partitions);
        if let Some(keys) = keys {
            get = get.sort_keys(keys);
        }
        self.read::<_, CodeEdgesKey>(get.projection::<CodeEdgesKey>())
            .await
    }

    /// Reads the edge set rows of keys in one of a project's shards, those stored
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    /// * `shard` - The shard the keys are in
    /// * `keys` - The keys
    #[instrument(name = "ShoalBackend::code_edge_sets", skip_all, err(Debug))]
    async fn code_edge_sets(
        &self,
        project: &str,
        shard: u64,
        keys: Vec<String>,
    ) -> anyhow::Result<Vec<CodeEdgesRow>> {
        // no key is nothing to ask for
        if keys.is_empty() {
            return Ok(Vec::new());
        }
        let get = CodeEdgesRowGet::new(vec![(project.to_string(), shard)]).sort_keys(keys);
        self.read::<_, CodeEdgesRow>(get).await
    }

    /// Writes edge set rows over whatever is stored under their keys, in one bundle, every
    /// answer checked
    ///
    /// # Arguments
    ///
    /// * `rows` - The rows to write
    #[instrument(name = "ShoalBackend::write_code_edge_sets", skip_all, err(Debug))]
    async fn write_code_edge_sets(&self, rows: Vec<CodeEdgesRow>) -> anyhow::Result<()> {
        // nothing to send is nothing to check
        if rows.is_empty() {
            return Ok(());
        }
        // one bundle of them all, whose every answer `exec` checks
        let mut bundle = self.client.query();
        for row in rows {
            bundle.add_mut(row);
        }
        self.client
            .exec(bundle)
            .await
            .map_err(|error| anyhow::anyhow!("writing edge sets failed: {error:?}"))?;
        Ok(())
    }

    /// Reads the keys of every commit's edges stored in one of a project's shards
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    /// * `shard` - The shard to read
    #[instrument(name = "ShoalBackend::code_commit_edge_keys", skip_all, err(Debug))]
    async fn code_commit_edge_keys(
        &self,
        project: &str,
        shard: u64,
    ) -> anyhow::Result<Vec<CodeCommitEdgesKey>> {
        // the whole partition, projected to its keys
        let get = CodeCommitEdgesRowGet::new(vec![(project.to_string(), shard)])
            .projection::<CodeCommitEdgesKey>();
        self.read::<_, CodeCommitEdgesKey>(get).await
    }

    /// Reads one commit's edges of a project's code, if they are stored
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    /// * `shard` - The shard they are in
    /// * `sha` - The commit's id
    #[instrument(name = "ShoalBackend::code_commit_edges", skip_all, err(Debug))]
    async fn code_commit_edges(
        &self,
        project: &str,
        shard: u64,
        sha: &str,
    ) -> anyhow::Result<Option<CodeCommitEdgesRow>> {
        let get = CodeCommitEdgesRowGet::new(vec![(project.to_string(), shard)])
            .sort_keys(vec![sha.to_string()]);
        Ok(self
            .read::<_, CodeCommitEdgesRow>(get)
            .await?
            .into_iter()
            .next())
    }

    /// Writes one commit's edges of a project's code over whatever is stored under its key
    ///
    /// # Arguments
    ///
    /// * `row` - The row to write
    #[instrument(name = "ShoalBackend::write_code_commit_edges", skip_all, err(Debug))]
    async fn write_code_commit_edges(&self, row: CodeCommitEdgesRow) -> anyhow::Result<()> {
        // sent alone, its answer checked
        let mut bundle = self.client.query();
        bundle.add_mut(row);
        self.client
            .exec(bundle)
            .await
            .map_err(|error| anyhow::anyhow!("writing a commit's edges failed: {error:?}"))?;
        Ok(())
    }

    /// Reads the keys of every reach row a project keeps
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    #[instrument(name = "ShoalBackend::code_reach_keys", skip_all, err(Debug))]
    async fn code_reach_keys(&self, project: &str) -> anyhow::Result<Vec<CodeReachKey>> {
        // the whole partition, projected to its keys
        let get = CodeReachRowGet::new(vec![project.to_string()]).projection::<CodeReachKey>();
        self.read::<_, CodeReachKey>(get).await
    }

    /// Reads the reach rows of a project in a range of keys, in key order
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    /// * `range` - The range of keys, from the first to before the last
    #[instrument(name = "ShoalBackend::code_reach", skip_all, err(Debug))]
    async fn code_reach(
        &self,
        project: &str,
        range: (String, String),
    ) -> anyhow::Result<Vec<CodeReachRow>> {
        // the range of the project's partition one commit's rows sit in
        let (start, end) = range;
        let get = CodeReachRowGet::new(vec![project.to_string()])
            .sort_range(SortRange::new(Bound::Included(start), Bound::Excluded(end)));
        self.read::<_, CodeReachRow>(get).await
    }

    /// Writes reach rows over whatever is stored under their keys, in one bundle, every answer
    /// checked
    ///
    /// # Arguments
    ///
    /// * `rows` - The rows to write
    #[instrument(name = "ShoalBackend::write_code_reach", skip_all, err(Debug))]
    async fn write_code_reach(&self, rows: Vec<CodeReachRow>) -> anyhow::Result<()> {
        // nothing to send is nothing to check
        if rows.is_empty() {
            return Ok(());
        }
        // one bundle of them all, whose every answer `exec` checks
        let mut bundle = self.client.query();
        for row in rows {
            bundle.add_mut(row);
        }
        self.client
            .exec(bundle)
            .await
            .map_err(|error| anyhow::anyhow!("writing reach failed: {error:?}"))?;
        Ok(())
    }

    /// Reads the keys of every coverage row a project keeps
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    #[instrument(name = "ShoalBackend::code_coverage_keys", skip_all, err(Debug))]
    async fn code_coverage_keys(&self, project: &str) -> anyhow::Result<Vec<CodeCoverageKey>> {
        // the whole partition, projected to its keys
        let get =
            CodeCoverageRowGet::new(vec![project.to_string()]).projection::<CodeCoverageKey>();
        self.read::<_, CodeCoverageKey>(get).await
    }

    /// Reads the coverage rows of a project in a range of keys, in key order
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    /// * `range` - The range of keys, from the first to before the last
    #[instrument(name = "ShoalBackend::code_coverage", skip_all, err(Debug))]
    async fn code_coverage(
        &self,
        project: &str,
        range: (String, String),
    ) -> anyhow::Result<Vec<CodeCoverageRow>> {
        // the range of the project's partition one commit's rows sit in
        let (start, end) = range;
        let get = CodeCoverageRowGet::new(vec![project.to_string()])
            .sort_range(SortRange::new(Bound::Included(start), Bound::Excluded(end)));
        self.read::<_, CodeCoverageRow>(get).await
    }

    /// Writes coverage rows over whatever is stored under their keys, in one bundle, every
    /// answer checked
    ///
    /// # Arguments
    ///
    /// * `rows` - The rows to write
    #[instrument(name = "ShoalBackend::write_code_coverage", skip_all, err(Debug))]
    async fn write_code_coverage(&self, rows: Vec<CodeCoverageRow>) -> anyhow::Result<()> {
        // nothing to send is nothing to check
        if rows.is_empty() {
            return Ok(());
        }
        // one bundle of them all, whose every answer `exec` checks
        let mut bundle = self.client.query();
        for row in rows {
            bundle.add_mut(row);
        }
        self.client
            .exec(bundle)
            .await
            .map_err(|error| anyhow::anyhow!("writing coverage failed: {error:?}"))?;
        Ok(())
    }

    /// Reads the rows of a plan's sections' ties, or a project's own pages', or those of one
    /// page's or doc's sections
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    /// * `plan` - The plan's name, or `""` for the project's own pages
    /// * `range` - The range of keys one page's or doc's sections sit in, or `None` for every row
    #[instrument(name = "ShoalBackend::ties", skip_all, err(Debug))]
    async fn ties(
        &self,
        project: &str,
        plan: &str,
        range: Option<(String, String)>,
    ) -> anyhow::Result<Vec<TieRow>> {
        // the plan's partition, whole or the range of it one page's sections sit in
        let mut get = TieRowGet::new(vec![(project.to_string(), plan.to_string())]);
        if let Some((start, end)) = range {
            get = get.sort_range(SortRange::new(Bound::Included(start), Bound::Excluded(end)));
        }
        self.read::<_, TieRow>(get).await
    }

    /// Writes rows of sections' ties over whatever is stored under their keys, in one bundle,
    /// every answer checked
    ///
    /// # Arguments
    ///
    /// * `rows` - The rows to write
    #[instrument(name = "ShoalBackend::write_ties", skip_all, err(Debug))]
    async fn write_ties(&self, rows: Vec<TieRow>) -> anyhow::Result<()> {
        // nothing to send is nothing to check
        if rows.is_empty() {
            return Ok(());
        }
        // one bundle of them all, whose every answer `exec` checks
        let mut bundle = self.client.query();
        for row in rows {
            bundle.add_mut(row);
        }
        self.client
            .exec(bundle)
            .await
            .map_err(|error| anyhow::anyhow!("writing ties failed: {error:?}"))?;
        Ok(())
    }

    /// Writes an object's bytes whole at a path in the models' bucket, over any kept there
    ///
    /// # Arguments
    ///
    /// * `path` - The object's path
    /// * `bytes` - Its bytes
    /// * `content_type` - The media type it says it is
    #[instrument(name = "ShoalBackend::put_model_object", skip(self, bytes), err(Debug))]
    async fn put_model_object(
        &self,
        path: &str,
        bytes: &[u8],
        content_type: &str,
    ) -> anyhow::Result<()> {
        // the object says what it is, as a stat of it reads back
        let attributes = Attributes {
            content_type: content_type.to_string(),
            ..Attributes::default()
        };
        let options = PutOptions::default().attributes(attributes);
        // written whole, under an identity the handle's retries reuse
        self.client
            .bucket::<Models>()
            .put_with(path, bytes, &options)
            .await?;
        Ok(())
    }

    /// Reads an object's bytes from the models' bucket, or `None` if none is kept at its path
    ///
    /// # Arguments
    ///
    /// * `path` - The object's path
    #[instrument(name = "ShoalBackend::get_model_object", skip(self), err(Debug))]
    async fn get_model_object(&self, path: &str) -> anyhow::Result<Option<Vec<u8>>> {
        match self.client.bucket::<Models>().get(path).await {
            // read whole, range by range
            Ok((_, bytes)) => Ok(Some(bytes)),
            // nothing kept there is an answer, not a failure
            Err(Errors::Object {
                outcome: ObjectOutcome::NotFound,
                ..
            }) => Ok(None),
            Err(error) => Err(error.into()),
        }
    }
}

/// A builder for reef's client of shoal, which serves every read at `Quorum`
///
/// On a cluster a `Quorum` read is a barrier from its group's leader, so a read through any
/// member sees every write acknowledged before it began, as reef's read-then-conditional-write
/// needs. A standalone node serves every level at `One`, so a pool pays nothing for it.
fn builder() -> ShoalBuilder<ReefClient> {
    // every bundle's reads unless the bundle says otherwise, and none does
    ShoalBuilder::new().read_options(SendOptions::new().read(ReadLevel::Quorum))
}

/// Connects to the node or the cluster's members reef's config names, signing in and over TLS
/// if it says to
///
/// # Arguments
///
/// * `conf` - reef's config, whose `[shoal]` keys name the nodes and how to reach them
#[instrument(name = "client::connect_to", skip_all, err(Debug))]
pub(crate) async fn connect_to(conf: &Conf) -> anyhow::Result<Shoal<ReefClient>> {
    let shoal = &conf.shoal;
    // the user's password, read from its file now, so the config holds none
    let credentials = match (&shoal.user, &shoal.password_file) {
        (Some(user), Some(file)) => Credentials::scram(user, read_password(file, conf)?),
        _ => Credentials::None,
    };
    // TLS if an authority is named, asking for the name configured, else the address's host
    let tls = shoal.ca.as_ref().map(|ca| {
        let tls = TlsClientOptions::new(ca);
        match &shoal.server_name {
            Some(name) => tls.server_name(name),
            None => tls,
        }
    });
    // every address, tried in order, so a member that is down is passed over
    let said = shoal.address.join(", ");
    connect(
        || {
            let mut built = builder()
                .endpoints(&shoal.address)
                .credentials(credentials.clone());
            if let Some(tls) = &tls {
                built = built.tls(tls.clone());
            }
            built
        },
        &said,
    )
    .await
}

/// Reads the password of the user reef signs in to shoal as from its file
///
/// The file's first line is the password, without the newline an editor ends it with.
///
/// # Arguments
///
/// * `file` - The file `shoal.password_file` names
/// * `conf` - reef's config, to name the key in a message
fn read_password(file: &Path, conf: &Conf) -> anyhow::Result<String> {
    // the file, which only reef's user should be able to read
    let text = std::fs::read_to_string(file).map_err(|error| {
        anyhow::anyhow!(
            "reading {}, which {} names: {error}",
            file.display(),
            conf.key("shoal.password_file")
        )
    })?;
    // its first line, without the line's end
    let password = text.lines().next().unwrap_or_default();
    if password.is_empty() {
        anyhow::bail!(
            "{}, which {} names, holds no password: write the user's password on its first line",
            file.display(),
            conf.key("shoal.password_file")
        );
    }
    Ok(password.to_string())
}

/// Connects to shoal, retrying while a just-started server finishes binding
///
/// # Arguments
///
/// * `build` - Makes the builder each try connects with
/// * `said` - The addresses tried, for the message if every try fails
#[instrument(name = "client::connect", skip_all, err(Debug))]
async fn connect<F>(build: F, said: &str) -> anyhow::Result<Shoal<ReefClient>>
where
    F: Fn() -> ShoalBuilder<ReefClient>,
{
    // a loaded machine can refuse the very first connection, so try a few times
    let mut last = None;
    for _ in 0..CONNECT_TRIES {
        match build().build().await {
            Ok(client) => return Ok(client),
            Err(error) => last = Some(error),
        }
        tokio::time::sleep(CONNECT_PAUSE).await;
    }
    Err(anyhow::anyhow!(
        "could not connect to shoal at {said}: {:?}",
        last.expect("the loop ran at least once")
    ))
}
