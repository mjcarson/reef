//! The store's in-memory twin: reef's rows kept the way shoal keeps them, with no shoal
//!
//! It builds on stable and starts at once, so the service's tests can run without a pool. It
//! answers every read and conditional write as shoal does, which the shared suite checks by
//! running each case against both.

use reef_model::PlanName;
use std::collections::BTreeMap;
use std::ops::Bound;
use std::sync::{Arc, Mutex, MutexGuard};

use crate::backend::{Backend, Expect, Pointers, Refusal, RevisionKey, RowKey, Written};
use crate::schema::{
    ActivityRow, AttachmentRow, CodeBlobKey, CodeBlobRow, CodeBranchRow, CodeCommitEdgesKey,
    CodeCommitEdgesRow, CodeCommitKey, CodeCommitRow, CodeCoverageKey, CodeCoverageRow,
    CodeEdgesKey, CodeEdgesRow, CodeReachKey, CodeReachRow, CommentRow, DecisionRow, EditRow,
    EveryonePreferencesRow, LoopRow, NodeKey, NodeRow, NoteRow, PageKey, PageRow, PlanBranchRow,
    PlanDocsRow, PlanRow, ProjectRow, PromotionRow, QueueRow, RemoteRow, RevisionFileRow,
    RevisionRow, TestCommandRow, TestResultRow, TestRunRow, TieRow, TokenRow, UserRow, VectorRow,
    WorkRow,
};
use crate::schema::{LOOPS, PROJECTS, REMOTES, TOKENS, USERS, test_leaf_range};

/// A node's partition of revisions: its project and its `plan/id`
type NodePartition = (String, String);

/// A revision's partition of files: its project, its node's `plan/id` and its number
type RevisionFilesKey = (String, String, u64);

/// A plan's partition of comments: its project and its name
type PlanPartition = (String, String);

/// A subject's partition of edits: its project and the subject
type SubjectPartition = (String, String);

/// Every table's partitions, each sorted by its rows' sort keys
#[derive(Debug, Default)]
struct Tables {
    /// Every project, by the partition it is listed in and then by name
    projects: BTreeMap<String, BTreeMap<String, ProjectRow>>,
    /// Each project's plans, by plan name
    plans: BTreeMap<String, BTreeMap<String, PlanRow>>,
    /// Each revision's nodes, by id
    nodes: BTreeMap<RevisionKey, BTreeMap<String, NodeRow>>,
    /// Each project's queue, by rank
    queues: BTreeMap<String, BTreeMap<String, QueueRow>>,
    /// Each revision's pages, by path
    pages: BTreeMap<RevisionKey, BTreeMap<String, PageRow>>,
    /// Each project's work records, by node
    work: BTreeMap<String, BTreeMap<String, WorkRow>>,
    /// Each node's revisions, by padded number
    revisions: BTreeMap<NodePartition, BTreeMap<String, RevisionRow>>,
    /// Each revision's files, by path
    revision_files: BTreeMap<RevisionFilesKey, BTreeMap<String, RevisionFileRow>>,
    /// Each plan's comments, by padded number
    comments: BTreeMap<PlanPartition, BTreeMap<String, CommentRow>>,
    /// Every loop, by the partition it is kept in and then by pane
    loops: BTreeMap<String, BTreeMap<String, LoopRow>>,
    /// Each node's decisions, by padded number
    decisions: BTreeMap<NodePartition, BTreeMap<String, DecisionRow>>,
    /// Every user, by the partition it is kept in and then by name
    users: BTreeMap<String, BTreeMap<String, UserRow>>,
    /// Every token, by the partition it is kept in and then by hash
    tokens: BTreeMap<String, BTreeMap<String, TokenRow>>,
    /// Every project's git remote, by the partition it is kept in and then by project
    remotes: BTreeMap<String, BTreeMap<String, RemoteRow>>,
    /// Each subject's edits, by their keys, which count down so the newest sorts first
    edits: BTreeMap<SubjectPartition, BTreeMap<String, EditRow>>,
    /// Each project's plans' branches, by plan name
    plan_branches: BTreeMap<String, BTreeMap<String, PlanBranchRow>>,
    /// Each plan's activity, by their keys, which count down so the newest sorts first
    activity: BTreeMap<PlanPartition, BTreeMap<String, ActivityRow>>,
    /// Each project's plans' docs, by plan name
    plan_docs: BTreeMap<String, BTreeMap<String, PlanDocsRow>>,
    /// Each node's attachments, by name
    attachments: BTreeMap<NodePartition, BTreeMap<String, AttachmentRow>>,
    /// The attachments' bucket: each object's bytes, by path
    objects: BTreeMap<String, Vec<u8>>,
    /// The models' bucket: each object's bytes, by path (C178)
    model_objects: BTreeMap<String, Vec<u8>>,
    /// Each node's runs that ended, by run id
    test_runs: BTreeMap<NodePartition, BTreeMap<String, TestRunRow>>,
    /// Each project's last finished run of each command, by the command as JSON
    test_commands: BTreeMap<String, BTreeMap<String, TestCommandRow>>,
    /// Each node's tests' last results, by their keys
    test_results: BTreeMap<NodePartition, BTreeMap<String, TestResultRow>>,
    /// Each project's preferences for everyone working it or its plans, by plan name
    everyone_preferences: BTreeMap<String, BTreeMap<String, EveryonePreferencesRow>>,
    /// Each plan's notes, by name
    notes: BTreeMap<PlanPartition, BTreeMap<String, NoteRow>>,
    /// Each plan's items as its promotion keeps them, and each project's register entries, by key
    promotions: BTreeMap<PlanPartition, BTreeMap<String, PromotionRow>>,
    /// Each document's vectors, by link, in its scope's shard (C178)
    vectors: BTreeMap<VectorPartition, BTreeMap<String, VectorRow>>,
    /// Each project's code blobs, by key, in its shard (C186)
    code_blobs: BTreeMap<CodePartition, BTreeMap<String, CodeBlobRow>>,
    /// Each project's code commits, by id, in its shard (C186)
    code_commits: BTreeMap<CodePartition, BTreeMap<String, CodeCommitRow>>,
    /// Each project's branches' newest ingested commits, by branch (C186)
    code_branches: BTreeMap<String, BTreeMap<String, CodeBranchRow>>,
    /// Each plan's sections' ties, and each project's own pages' under `""`, by key (C187)
    ties: BTreeMap<PlanPartition, BTreeMap<String, TieRow>>,
    /// Each project's edge sets, by key, in its shard (C192)
    code_edges: BTreeMap<CodePartition, BTreeMap<String, CodeEdgesRow>>,
    /// Each project's commits' edges, by id, in its shard (C192)
    code_commit_edges: BTreeMap<CodePartition, BTreeMap<String, CodeCommitEdgesRow>>,
    /// Each project's branches' newest commits' tests' reach, by key (C195)
    code_reach: BTreeMap<String, BTreeMap<String, CodeReachRow>>,
    /// Each project's coverage maps, by key (C196)
    code_coverage: BTreeMap<String, BTreeMap<String, CodeCoverageRow>>,
}

/// A code row's partition: its project and its shard
type CodePartition = (String, u64);

/// A vector row's partition: its project, its scope and its shard
type VectorPartition = (String, String, u64);

/// Removes a row from a table by its partition and sort key, and the partition with it once
/// it is empty, as one never written
///
/// # Arguments
///
/// * `table` - The table's partitions
/// * `partition` - The row's partition
/// * `sort` - The row's sort key
fn remove_from<P: Ord + Clone, R>(
    table: &mut BTreeMap<P, BTreeMap<String, R>>,
    partition: &P,
    sort: &str,
) {
    // a row not stored deletes nothing
    let Some(rows) = table.get_mut(partition) else {
        return;
    };
    rows.remove(sort);
    if rows.is_empty() {
        table.remove(partition);
    }
}

/// reef's rows in memory, shared by every clone of this
///
/// A clone reads and writes the same rows, so a new store over a clone is a restart that kept
/// the data.
#[derive(Debug, Clone, Default)]
pub struct MemoryBackend {
    /// The rows, behind one lock
    tables: Arc<Mutex<Tables>>,
}

impl MemoryBackend {
    /// An empty twin
    pub fn new() -> MemoryBackend {
        MemoryBackend::default()
    }

    /// Locks the rows
    fn tables(&self) -> MutexGuard<'_, Tables> {
        // a panic while holding the lock leaves the rows as a test left them, which is fine
        self.tables
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Stores a node row in a partition other than its own, as a hash collision would
    ///
    /// Shoal hashes partition keys to a `u64`, and two keys that hash the same share a
    /// partition, silently. This puts a row where a collision would, so a test can show the
    /// store catches it.
    ///
    /// # Arguments
    ///
    /// * `partition` - The revision whose partition the row lands in
    /// * `row` - The row, keyed by its own fields as any other
    pub fn plant(&self, partition: &RevisionKey, row: NodeRow) {
        // under the partition named, at the row's own sort key
        self.tables()
            .nodes
            .entry(partition.clone())
            .or_default()
            .insert(row.id.clone(), row);
    }

    /// Stores an edit row in a subject's partition other than its own, as a hash collision would
    ///
    /// # Arguments
    ///
    /// * `project` - The project of the partition the row lands in
    /// * `subject` - The subject of the partition the row lands in
    /// * `row` - The row, keyed by its own sort key as any other
    pub fn plant_edit(&self, project: &str, subject: &str, row: EditRow) {
        // under the partition named, at the row's own sort key
        self.tables()
            .edits
            .entry((project.to_string(), subject.to_string()))
            .or_default()
            .insert(row.key.clone(), row);
    }

    /// Stores an activity row in a plan's partition other than its own, as a hash collision would
    ///
    /// # Arguments
    ///
    /// * `plan` - The plan whose partition the row lands in
    /// * `row` - The row, keyed by its own sort key as any other
    pub fn plant_activity(&self, plan: &PlanName, row: ActivityRow) {
        // under the partition named, at the row's own sort key
        self.tables()
            .activity
            .entry((plan.project.clone(), plan.plan.clone()))
            .or_default()
            .insert(row.key.clone(), row);
    }

    /// Stores a page row in a partition other than its own, as a hash collision would
    ///
    /// # Arguments
    ///
    /// * `partition` - The revision whose partition the row lands in
    /// * `row` - The row, keyed by its own path as any other
    pub fn plant_page(&self, partition: &RevisionKey, row: PageRow) {
        // under the partition named, at the row's own sort key
        self.tables()
            .pages
            .entry(partition.clone())
            .or_default()
            .insert(row.path.clone(), row);
    }

    /// Stores a queue row in a project's partition other than its own, as a hash collision would
    ///
    /// # Arguments
    ///
    /// * `partition` - The project whose partition the row lands in
    /// * `row` - The row, keyed by its own rank as any other
    pub fn plant_queue(&self, partition: &str, row: QueueRow) {
        // under the partition named, at the row's own sort key
        self.tables()
            .queues
            .entry(partition.to_string())
            .or_default()
            .insert(row.rank.clone(), row);
    }

    /// Stores a work row in a project's partition other than its own, as a hash collision would
    ///
    /// # Arguments
    ///
    /// * `partition` - The project whose partition the row lands in
    /// * `row` - The row, keyed by its own node as any other
    pub fn plant_work(&self, partition: &str, row: WorkRow) {
        // under the partition named, at the row's own sort key
        self.tables()
            .work
            .entry(partition.to_string())
            .or_default()
            .insert(row.node.clone(), row);
    }

    /// Stores a revision row in a node's partition other than its own, as a hash collision would
    ///
    /// # Arguments
    ///
    /// * `project` - The project of the node whose partition the row lands in
    /// * `node` - That node's `plan/id`
    /// * `row` - The row, keyed by its own number as any other
    pub fn plant_revision(&self, project: &str, node: &str, row: RevisionRow) {
        // under the partition named, at the row's own sort key
        self.tables()
            .revisions
            .entry((project.to_string(), node.to_string()))
            .or_default()
            .insert(row.revision.clone(), row);
    }

    /// Stores a revision file row in a revision's partition other than its own, as a hash
    /// collision would
    ///
    /// # Arguments
    ///
    /// * `project` - The project of the node whose revision's partition the row lands in
    /// * `node` - That node's `plan/id`
    /// * `revision` - That revision's number
    /// * `row` - The row, keyed by its own path as any other
    pub fn plant_revision_file(
        &self,
        project: &str,
        node: &str,
        revision: u64,
        row: RevisionFileRow,
    ) {
        // under the partition named, at the row's own sort key
        self.tables()
            .revision_files
            .entry((project.to_string(), node.to_string(), revision))
            .or_default()
            .insert(row.path.clone(), row);
    }

    /// Stores a comment row in a plan's partition other than its own, as a hash collision would
    ///
    /// # Arguments
    ///
    /// * `project` - The project of the plan whose partition the row lands in
    /// * `plan` - That plan's name
    /// * `row` - The row, keyed by its own number as any other
    pub fn plant_comment(&self, project: &str, plan: &str, row: CommentRow) {
        // under the partition named, at the row's own sort key
        self.tables()
            .comments
            .entry((project.to_string(), plan.to_string()))
            .or_default()
            .insert(row.number.clone(), row);
    }
}

/// Checks a write's condition against what is stored under its key
///
/// # Arguments
///
/// * `stored` - The version of the row stored under the key, if one is
/// * `expect` - What the write expects
fn holds(stored: Option<u64>, expect: Expect) -> Result<(), Refusal> {
    match (stored, expect) {
        // nothing stored, as expected
        (None, Expect::Absent) => Ok(()),
        // something stored where nothing was expected
        (Some(_), Expect::Absent) => Err(Refusal::Exists),
        // nothing stored where a row was expected
        (None, Expect::Version(_)) => Err(Refusal::Missing),
        // a row at the version expected, or at another
        (Some(version), Expect::Version(read)) if version == read => Ok(()),
        (Some(_), Expect::Version(_)) => Err(Refusal::Moved),
    }
}

impl Backend for MemoryBackend {
    /// Lists the project rows stored in the one partition every project is listed in
    async fn projects(&self) -> anyhow::Result<Vec<ProjectRow>> {
        // the listing partition, in name order
        Ok(self
            .tables()
            .projects
            .get(PROJECTS)
            .into_iter()
            .flat_map(|partition| partition.values().cloned())
            .collect())
    }

    /// Writes a project's row only if none is stored under its key
    ///
    /// # Arguments
    ///
    /// * `row` - The project's row
    async fn insert_project(&self, row: ProjectRow) -> anyhow::Result<Written> {
        let mut tables = self.tables();
        let partition = tables.projects.entry(row.list.clone()).or_default();
        // refused if a row is stored under its key, as `if_absent` is
        if partition.contains_key(&row.name) {
            return Ok(Written::Refused(Refusal::Exists));
        }
        partition.insert(row.name.clone(), row);
        Ok(Written::Applied)
    }

    /// Lists the plan rows stored in a project's partition, in name order
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    async fn plans(&self, project: &str) -> anyhow::Result<Vec<PlanRow>> {
        // the project's partition, in name order
        Ok(self
            .tables()
            .plans
            .get(project)
            .into_iter()
            .flat_map(|partition| partition.values().cloned())
            .collect())
    }

    /// Gets the row stored under a plan's key, if one is
    ///
    /// # Arguments
    ///
    /// * `plan` - The plan's full name
    async fn plan(&self, plan: &PlanName) -> anyhow::Result<Option<PlanRow>> {
        // the row at the plan's name in its project's partition
        Ok(self
            .tables()
            .plans
            .get(&plan.project)
            .and_then(|partition| partition.get(&plan.plan))
            .cloned())
    }

    /// Writes a plan's row only if none is stored under its key
    ///
    /// # Arguments
    ///
    /// * `row` - The plan's row
    async fn insert_plan(&self, row: PlanRow) -> anyhow::Result<Written> {
        let mut tables = self.tables();
        let partition = tables.plans.entry(row.project.clone()).or_default();
        // refused if a row is stored under its key, as `if_absent` is
        if partition.contains_key(&row.name) {
            return Ok(Written::Refused(Refusal::Exists));
        }
        partition.insert(row.name.clone(), row);
        Ok(Written::Applied)
    }

    /// Reads the node rows stored in a revision's partition, in id order, or the one under an id
    ///
    /// # Arguments
    ///
    /// * `key` - The revision's key
    /// * `id` - The one node to read, or `None` for all of them
    async fn nodes(&self, key: &RevisionKey, id: Option<&str>) -> anyhow::Result<Vec<NodeRow>> {
        let tables = self.tables();
        // a partition that holds nothing reads as no rows
        let Some(partition) = tables.nodes.get(key) else {
            return Ok(Vec::new());
        };
        // the one row asked for, or every row in sort key order
        Ok(match id {
            Some(id) => partition.get(id).cloned().into_iter().collect(),
            None => partition.values().cloned().collect(),
        })
    }

    /// Writes one node row, if the condition holds of the row stored under its key
    ///
    /// # Arguments
    ///
    /// * `row` - The row to write
    /// * `expect` - What must be stored under its key for it to be written
    async fn write_node(&self, row: NodeRow, expect: Expect) -> anyhow::Result<Written> {
        let mut tables = self.tables();
        // the row's own partition, as its keys hash
        let key = RevisionKey {
            project: row.project.clone(),
            plan: row.plan.clone(),
            revision: row.revision,
        };
        let partition = tables.nodes.entry(key).or_default();
        // judge the condition against the row stored under its sort key
        let stored = partition.get(&row.id).map(|stored| stored.version);
        if let Err(refusal) = holds(stored, expect) {
            return Ok(Written::Refused(refusal));
        }
        partition.insert(row.id.clone(), row);
        Ok(Written::Applied)
    }

    /// Changes a plan's pointers, if its row is still at the version read
    ///
    /// # Arguments
    ///
    /// * `plan` - The plan's full name
    /// * `read` - The version the row was read at
    /// * `pointers` - The revisions that change
    async fn update_plan(
        &self,
        plan: &PlanName,
        read: u64,
        pointers: Pointers,
    ) -> anyhow::Result<Written> {
        let mut tables = self.tables();
        let row = tables
            .plans
            .get_mut(&plan.project)
            .and_then(|partition| partition.get_mut(&plan.plan));
        // judge the condition against the row stored under the plan's key
        if let Err(refusal) = holds(row.as_ref().map(|row| row.version), Expect::Version(read)) {
            return Ok(Written::Refused(refusal));
        }
        let row = row.expect("a row holding the condition is stored");
        // change only what the update names, and move the version on
        if let Some(current) = pointers.current {
            row.current = current;
        }
        if let Some(pending) = pointers.pending {
            row.pending = pending;
        }
        if let Some(retired) = pointers.retired {
            row.retired = retired;
        }
        if let Some(pages_current) = pointers.pages_current {
            row.pages_current = pages_current;
        }
        if let Some(pages_retired) = pointers.pages_retired {
            row.pages_retired = pages_retired;
        }
        row.version = read + 1;
        Ok(Written::Applied)
    }

    /// Lists the keys and versions stored in a revision's partition, without their specs
    ///
    /// # Arguments
    ///
    /// * `key` - The revision's key
    async fn node_keys(&self, key: &RevisionKey) -> anyhow::Result<Vec<NodeKey>> {
        // every row in the partition, projected as shoal projects it
        let tables = self.tables();
        Ok(tables
            .nodes
            .get(key)
            .into_iter()
            .flat_map(|partition| partition.values())
            .map(|row| NodeKey {
                project: row.project.clone(),
                plan: row.plan.clone(),
                revision: row.revision,
                id: row.id.clone(),
                version: row.version,
            })
            .collect())
    }

    /// Writes node rows over whatever is stored under their keys
    ///
    /// # Arguments
    ///
    /// * `rows` - The rows to write
    async fn write_nodes(&self, rows: Vec<NodeRow>) -> anyhow::Result<()> {
        let mut tables = self.tables();
        // each into its own partition, as its keys hash
        for row in rows {
            let key = RevisionKey {
                project: row.project.clone(),
                plan: row.plan.clone(),
                revision: row.revision,
            };
            tables
                .nodes
                .entry(key)
                .or_default()
                .insert(row.id.clone(), row);
        }
        Ok(())
    }

    /// Deletes nodes from a revision's partition
    ///
    /// A delete of a row that isn't stored deletes nothing, as shoal's does.
    ///
    /// # Arguments
    ///
    /// * `key` - The revision's key
    /// * `ids` - The ids of the nodes to delete
    async fn delete_nodes(&self, key: &RevisionKey, ids: Vec<String>) -> anyhow::Result<()> {
        let mut tables = self.tables();
        if let Some(partition) = tables.nodes.get_mut(key) {
            // each row by its sort key
            for id in ids {
                partition.remove(&id);
            }
            // and a partition left empty is gone, as it never existed
            if partition.is_empty() {
                tables.nodes.remove(key);
            }
        }
        Ok(())
    }

    /// Reads the page rows stored in a revision's partition, in path order, or the one at a path
    ///
    /// # Arguments
    ///
    /// * `key` - The revision's key
    /// * `path` - The one page to read, or `None` for all of them
    async fn pages(&self, key: &RevisionKey, path: Option<&str>) -> anyhow::Result<Vec<PageRow>> {
        let tables = self.tables();
        // a partition that holds nothing reads as no rows
        let Some(partition) = tables.pages.get(key) else {
            return Ok(Vec::new());
        };
        // the one row asked for, or every row in sort key order
        Ok(match path {
            Some(path) => partition.get(path).cloned().into_iter().collect(),
            None => partition.values().cloned().collect(),
        })
    }

    /// Writes one page row, if the condition holds of the row stored under its key
    ///
    /// # Arguments
    ///
    /// * `row` - The row to write
    /// * `expect` - What must be stored under its key for it to be written
    async fn write_page(&self, row: PageRow, expect: Expect) -> anyhow::Result<Written> {
        let mut tables = self.tables();
        // the row's own partition, as its keys hash
        let key = RevisionKey {
            project: row.project.clone(),
            plan: row.plan.clone(),
            revision: row.revision,
        };
        let partition = tables.pages.entry(key).or_default();
        // judge the condition against the row stored under its sort key
        let stored = partition.get(&row.path).map(|stored| stored.version);
        if let Err(refusal) = holds(stored, expect) {
            return Ok(Written::Refused(refusal));
        }
        partition.insert(row.path.clone(), row);
        Ok(Written::Applied)
    }

    /// Lists the paths and versions stored in a revision's partition of pages, without their text
    ///
    /// # Arguments
    ///
    /// * `key` - The revision's key
    async fn page_keys(&self, key: &RevisionKey) -> anyhow::Result<Vec<PageKey>> {
        // every row in the partition, projected as shoal projects it
        let tables = self.tables();
        Ok(tables
            .pages
            .get(key)
            .into_iter()
            .flat_map(|partition| partition.values())
            .map(|row| PageKey {
                project: row.project.clone(),
                plan: row.plan.clone(),
                revision: row.revision,
                path: row.path.clone(),
                version: row.version,
            })
            .collect())
    }

    /// Writes page rows over whatever is stored under their keys
    ///
    /// # Arguments
    ///
    /// * `rows` - The rows to write
    async fn write_pages(&self, rows: Vec<PageRow>) -> anyhow::Result<()> {
        let mut tables = self.tables();
        // each into its own partition, as its keys hash
        for row in rows {
            let key = RevisionKey {
                project: row.project.clone(),
                plan: row.plan.clone(),
                revision: row.revision,
            };
            tables
                .pages
                .entry(key)
                .or_default()
                .insert(row.path.clone(), row);
        }
        Ok(())
    }

    /// Deletes pages from a revision's partition
    ///
    /// A delete of a row that isn't stored deletes nothing, as shoal's does.
    ///
    /// # Arguments
    ///
    /// * `key` - The revision's key
    /// * `paths` - The paths of the pages to delete
    async fn delete_pages(&self, key: &RevisionKey, paths: Vec<String>) -> anyhow::Result<()> {
        let mut tables = self.tables();
        if let Some(partition) = tables.pages.get_mut(key) {
            // each row by its sort key
            for path in paths {
                partition.remove(&path);
            }
            // and a partition left empty is gone, as it never existed
            if partition.is_empty() {
                tables.pages.remove(key);
            }
        }
        Ok(())
    }

    /// Lists the queue rows stored in a project's partition, in rank order
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    async fn queue(&self, project: &str) -> anyhow::Result<Vec<QueueRow>> {
        // the project's partition, in rank order
        Ok(self
            .tables()
            .queues
            .get(project)
            .into_iter()
            .flat_map(|partition| partition.values().cloned())
            .collect())
    }

    /// Writes a queue row only if none is stored under its rank
    ///
    /// # Arguments
    ///
    /// * `row` - The row to write
    async fn insert_queue(&self, row: QueueRow) -> anyhow::Result<Written> {
        let mut tables = self.tables();
        let partition = tables.queues.entry(row.project.clone()).or_default();
        // refused if a row is stored under its rank, as `if_absent` is
        if partition.contains_key(&row.rank) {
            return Ok(Written::Refused(Refusal::Exists));
        }
        partition.insert(row.rank.clone(), row);
        Ok(Written::Applied)
    }

    /// Deletes a queue row, only if the row stored under its rank is still this one
    ///
    /// # Arguments
    ///
    /// * `row` - The row to delete, as it was read
    async fn delete_queue(&self, row: &QueueRow) -> anyhow::Result<Written> {
        let mut tables = self.tables();
        let Some(partition) = tables.queues.get_mut(&row.project) else {
            return Ok(Written::Refused(Refusal::Missing));
        };
        // judged as `if_matches` judges it: a row must be stored, and pass the filter
        match partition.get(&row.rank) {
            None => return Ok(Written::Refused(Refusal::Missing)),
            Some(stored)
                if (&stored.plan, &stored.id, stored.seq) != (&row.plan, &row.id, row.seq) =>
            {
                return Ok(Written::Refused(Refusal::Moved));
            }
            Some(_) => {}
        }
        partition.remove(&row.rank);
        // and a partition left empty is gone, as it never existed
        if partition.is_empty() {
            tables.queues.remove(&row.project);
        }
        Ok(Written::Applied)
    }

    /// Reads the work rows stored in a project's partition, in node order, or the one of a node
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    /// * `node` - The one node's name within its project, or `None` for all of them
    async fn work(&self, project: &str, node: Option<&str>) -> anyhow::Result<Vec<WorkRow>> {
        let tables = self.tables();
        // the project's partition, whole or the one row of it
        let Some(partition) = tables.work.get(project) else {
            return Ok(Vec::new());
        };
        Ok(match node {
            Some(node) => partition.get(node).cloned().into_iter().collect(),
            None => partition.values().cloned().collect(),
        })
    }

    /// Writes one work row, if the condition holds of the row stored under its key
    ///
    /// # Arguments
    ///
    /// * `row` - The row to write
    /// * `expect` - What must be stored under its key for it to be written
    async fn write_work(&self, row: WorkRow, expect: Expect) -> anyhow::Result<Written> {
        let mut tables = self.tables();
        // the row's own partition, as its key hashes
        let partition = tables.work.entry(row.project.clone()).or_default();
        // judge the condition against the row stored under its sort key
        let stored = partition.get(&row.node).map(|stored| stored.version);
        if let Err(refusal) = holds(stored, expect) {
            return Ok(Written::Refused(refusal));
        }
        partition.insert(row.node.clone(), row);
        Ok(Written::Applied)
    }

    /// Reads the revision rows stored in a node's partition, oldest first, or the one of a number
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    /// * `node` - The node's name within its project, `plan/id`
    /// * `revision` - The one revision's sort key, or `None` for all of them
    async fn revisions(
        &self,
        project: &str,
        node: &str,
        revision: Option<&str>,
    ) -> anyhow::Result<Vec<RevisionRow>> {
        let tables = self.tables();
        // the node's partition, whole or the one row of it
        let key = (project.to_string(), node.to_string());
        let Some(partition) = tables.revisions.get(&key) else {
            return Ok(Vec::new());
        };
        Ok(match revision {
            Some(revision) => partition.get(revision).cloned().into_iter().collect(),
            None => partition.values().cloned().collect(),
        })
    }

    /// Writes one revision row, if the condition holds of the row stored under its key
    ///
    /// # Arguments
    ///
    /// * `row` - The row to write
    /// * `expect` - What must be stored under its key for it to be written
    async fn write_revision(&self, row: RevisionRow, expect: Expect) -> anyhow::Result<Written> {
        let mut tables = self.tables();
        // the row's own partition, as its keys hash
        let key = (row.project.clone(), row.node.clone());
        let partition = tables.revisions.entry(key).or_default();
        // judge the condition against the row stored under its sort key
        let stored = partition.get(&row.revision).map(|stored| stored.version);
        if let Err(refusal) = holds(stored, expect) {
            return Ok(Written::Refused(refusal));
        }
        partition.insert(row.revision.clone(), row);
        Ok(Written::Applied)
    }

    /// Reads the file rows stored in a revision's partition, in path order, or the one at a path
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    /// * `node` - The node's name within its project, `plan/id`
    /// * `revision` - The revision's number
    /// * `path` - The one file's path, or `None` for all of them
    async fn revision_files(
        &self,
        project: &str,
        node: &str,
        revision: u64,
        path: Option<&str>,
    ) -> anyhow::Result<Vec<RevisionFileRow>> {
        let tables = self.tables();
        // the revision's partition, whole or the one row of it
        let key = (project.to_string(), node.to_string(), revision);
        let Some(partition) = tables.revision_files.get(&key) else {
            return Ok(Vec::new());
        };
        Ok(match path {
            Some(path) => partition.get(path).cloned().into_iter().collect(),
            None => partition.values().cloned().collect(),
        })
    }

    /// Writes revision file rows over whatever is stored under their keys
    ///
    /// # Arguments
    ///
    /// * `rows` - The rows to write
    async fn write_revision_files(&self, rows: Vec<RevisionFileRow>) -> anyhow::Result<()> {
        let mut tables = self.tables();
        // each row in its own partition, over whatever is stored under its path
        for row in rows {
            let key = (row.project.clone(), row.node.clone(), row.revision);
            tables
                .revision_files
                .entry(key)
                .or_default()
                .insert(row.path.clone(), row);
        }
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
    async fn comments(
        &self,
        project: &str,
        plan: &str,
        number: Option<&str>,
    ) -> anyhow::Result<Vec<CommentRow>> {
        let tables = self.tables();
        // the plan's partition, whole or the one row of it
        let key = (project.to_string(), plan.to_string());
        let Some(partition) = tables.comments.get(&key) else {
            return Ok(Vec::new());
        };
        Ok(match number {
            Some(number) => partition.get(number).cloned().into_iter().collect(),
            None => partition.values().cloned().collect(),
        })
    }

    /// Writes one comment row, if the condition holds of the row stored under its key
    ///
    /// # Arguments
    ///
    /// * `row` - The row to write
    /// * `expect` - What must be stored under its key for it to be written
    async fn write_comment(&self, row: CommentRow, expect: Expect) -> anyhow::Result<Written> {
        let mut tables = self.tables();
        // the row's own partition, as its keys hash
        let key = (row.project.clone(), row.plan.clone());
        let partition = tables.comments.entry(key).or_default();
        // judge the condition against the row stored under its sort key
        let stored = partition.get(&row.number).map(|stored| stored.version);
        if let Err(refusal) = holds(stored, expect) {
            return Ok(Written::Refused(refusal));
        }
        partition.insert(row.number.clone(), row);
        Ok(Written::Applied)
    }

    /// Reads every loop row, in pane order, or the one of a pane
    ///
    /// # Arguments
    ///
    /// * `pane` - The one pane's key, or `None` for every loop
    async fn loops(&self, pane: Option<&str>) -> anyhow::Result<Vec<LoopRow>> {
        let tables = self.tables();
        // the listing partition, whole or the one row of it
        let Some(partition) = tables.loops.get(LOOPS) else {
            return Ok(Vec::new());
        };
        Ok(match pane {
            Some(pane) => partition.get(pane).cloned().into_iter().collect(),
            None => partition.values().cloned().collect(),
        })
    }

    /// Writes one loop row, if the condition holds of the row stored under its key
    ///
    /// # Arguments
    ///
    /// * `row` - The row to write
    /// * `expect` - What must be stored under its key for it to be written
    async fn write_loop(&self, row: LoopRow, expect: Expect) -> anyhow::Result<Written> {
        let mut tables = self.tables();
        // the row's own partition, as its key hashes
        let partition = tables.loops.entry(row.list.clone()).or_default();
        // judge the condition against the row stored under its sort key
        let stored = partition.get(&row.pane).map(|stored| stored.version);
        if let Err(refusal) = holds(stored, expect) {
            return Ok(Written::Refused(refusal));
        }
        partition.insert(row.pane.clone(), row);
        Ok(Written::Applied)
    }

    /// Deletes one loop row, if it is still at the version it was read at
    ///
    /// # Arguments
    ///
    /// * `row` - The row to delete, as it was read
    async fn delete_loop(&self, row: &LoopRow) -> anyhow::Result<Written> {
        let mut tables = self.tables();
        let Some(partition) = tables.loops.get_mut(&row.list) else {
            return Ok(Written::Refused(Refusal::Missing));
        };
        // judged as `if_matches` judges it: a row must be stored, and at the version read
        match partition.get(&row.pane) {
            None => return Ok(Written::Refused(Refusal::Missing)),
            Some(stored) if stored.version != row.version => {
                return Ok(Written::Refused(Refusal::Moved));
            }
            Some(_) => {}
        }
        partition.remove(&row.pane);
        // and a partition left empty is gone, as it never existed
        if partition.is_empty() {
            tables.loops.remove(&row.list);
        }
        Ok(Written::Applied)
    }

    /// Reads a node's decision rows, in number order
    ///
    /// # Arguments
    ///
    /// * `project` - The project the node's plan belongs to
    /// * `node` - The node's name within its project, `plan/id`
    async fn decisions(&self, project: &str, node: &str) -> anyhow::Result<Vec<DecisionRow>> {
        let tables = self.tables();
        // the node's partition, whole
        let key = (project.to_string(), node.to_string());
        Ok(tables
            .decisions
            .get(&key)
            .map(|partition| partition.values().cloned().collect())
            .unwrap_or_default())
    }

    /// Writes one decision row, if the condition holds of the row stored under its key
    ///
    /// # Arguments
    ///
    /// * `row` - The row to write
    /// * `expect` - What must be stored under its key for it to be written
    async fn write_decision(&self, row: DecisionRow, expect: Expect) -> anyhow::Result<Written> {
        let mut tables = self.tables();
        // the row's own partition, as its keys hash
        let key = (row.project.clone(), row.node.clone());
        let partition = tables.decisions.entry(key).or_default();
        // judge the condition against the row stored under its sort key
        let stored = partition.get(&row.number).map(|stored| stored.version);
        if let Err(refusal) = holds(stored, expect) {
            return Ok(Written::Refused(refusal));
        }
        partition.insert(row.number.clone(), row);
        Ok(Written::Applied)
    }

    /// Reads every user row, in name order, or the one of a name
    ///
    /// # Arguments
    ///
    /// * `name` - The one user's name, or `None` for every user
    async fn users(&self, name: Option<&str>) -> anyhow::Result<Vec<UserRow>> {
        let tables = self.tables();
        // the listing partition, whole or the one row of it
        let Some(partition) = tables.users.get(USERS) else {
            return Ok(Vec::new());
        };
        Ok(match name {
            Some(name) => partition.get(name).cloned().into_iter().collect(),
            None => partition.values().cloned().collect(),
        })
    }

    /// Writes one user row, if the condition holds of the row stored under its key
    ///
    /// # Arguments
    ///
    /// * `row` - The row to write
    /// * `expect` - What must be stored under its key for it to be written
    async fn write_user(&self, row: UserRow, expect: Expect) -> anyhow::Result<Written> {
        let mut tables = self.tables();
        // the row's own partition, as its key hashes
        let partition = tables.users.entry(row.list.clone()).or_default();
        // judge the condition against the row stored under its sort key
        let stored = partition.get(&row.name).map(|stored| stored.version);
        if let Err(refusal) = holds(stored, expect) {
            return Ok(Written::Refused(refusal));
        }
        partition.insert(row.name.clone(), row);
        Ok(Written::Applied)
    }

    /// Deletes one user row, if it is still at the version it was read at
    ///
    /// # Arguments
    ///
    /// * `row` - The row to delete, as it was read
    async fn delete_user(&self, row: &UserRow) -> anyhow::Result<Written> {
        let mut tables = self.tables();
        let Some(partition) = tables.users.get_mut(&row.list) else {
            return Ok(Written::Refused(Refusal::Missing));
        };
        // judged as `if_matches` judges it: a row must be stored, and at the version read
        match partition.get(&row.name) {
            None => return Ok(Written::Refused(Refusal::Missing)),
            Some(stored) if stored.version != row.version => {
                return Ok(Written::Refused(Refusal::Moved));
            }
            Some(_) => {}
        }
        partition.remove(&row.name);
        // and a partition left empty is gone, as it never existed
        if partition.is_empty() {
            tables.users.remove(&row.list);
        }
        Ok(Written::Applied)
    }

    /// Reads every token row, in hash order
    async fn tokens(&self) -> anyhow::Result<Vec<TokenRow>> {
        let tables = self.tables();
        // the one listing partition, whole
        Ok(tables
            .tokens
            .get(TOKENS)
            .map(|partition| partition.values().cloned().collect())
            .unwrap_or_default())
    }

    /// Reads the token row kept under a token's hash, if one is
    ///
    /// # Arguments
    ///
    /// * `hash` - The token's SHA-256, as 64 lowercase hex digits
    async fn token(&self, hash: &str) -> anyhow::Result<Option<TokenRow>> {
        let tables = self.tables();
        // the one row of the listing partition
        Ok(tables
            .tokens
            .get(TOKENS)
            .and_then(|partition| partition.get(hash))
            .cloned())
    }

    /// Writes one token row, if the condition holds of the row stored under its key
    ///
    /// # Arguments
    ///
    /// * `row` - The row to write
    /// * `expect` - What must be stored under its key for it to be written
    async fn write_token(&self, row: TokenRow, expect: Expect) -> anyhow::Result<Written> {
        let mut tables = self.tables();
        // the row's own partition, as its key hashes
        let partition = tables.tokens.entry(row.list.clone()).or_default();
        // judge the condition against the row stored under its sort key
        let stored = partition.get(&row.hash).map(|stored| stored.version);
        if let Err(refusal) = holds(stored, expect) {
            return Ok(Written::Refused(refusal));
        }
        partition.insert(row.hash.clone(), row);
        Ok(Written::Applied)
    }

    /// Deletes one token row, if it is still at the version it was read at
    ///
    /// # Arguments
    ///
    /// * `row` - The row to delete, as it was read
    async fn delete_token(&self, row: &TokenRow) -> anyhow::Result<Written> {
        let mut tables = self.tables();
        let Some(partition) = tables.tokens.get_mut(&row.list) else {
            return Ok(Written::Refused(Refusal::Missing));
        };
        // judged as `if_matches` judges it: a row must be stored, and at the version read
        match partition.get(&row.hash) {
            None => return Ok(Written::Refused(Refusal::Missing)),
            Some(stored) if stored.version != row.version => {
                return Ok(Written::Refused(Refusal::Moved));
            }
            Some(_) => {}
        }
        partition.remove(&row.hash);
        // and a partition left empty is gone, as it never existed
        if partition.is_empty() {
            tables.tokens.remove(&row.list);
        }
        Ok(Written::Applied)
    }

    /// Reads every remote row, in project order
    async fn remotes(&self) -> anyhow::Result<Vec<RemoteRow>> {
        let tables = self.tables();
        // the one listing partition, whole
        Ok(tables
            .remotes
            .get(REMOTES)
            .map(|partition| partition.values().cloned().collect())
            .unwrap_or_default())
    }

    /// Writes one remote row, if the condition holds of the row stored under its key
    ///
    /// # Arguments
    ///
    /// * `row` - The row to write
    /// * `expect` - What must be stored under its key for it to be written
    async fn write_remote(&self, row: RemoteRow, expect: Expect) -> anyhow::Result<Written> {
        let mut tables = self.tables();
        // the row's own partition, as its key hashes
        let partition = tables.remotes.entry(row.list.clone()).or_default();
        // judge the condition against the row stored under its sort key
        let stored = partition.get(&row.project).map(|stored| stored.version);
        if let Err(refusal) = holds(stored, expect) {
            return Ok(Written::Refused(refusal));
        }
        partition.insert(row.project.clone(), row);
        Ok(Written::Applied)
    }

    /// Deletes rows by their full keys, a row not stored deleting nothing
    ///
    /// # Arguments
    ///
    /// * `rows` - The keys of the rows to delete
    async fn delete_rows(&self, rows: Vec<RowKey>) -> anyhow::Result<()> {
        let mut tables = self.tables();
        for row in rows {
            match row {
                RowKey::Work { project, node } => {
                    remove_from(&mut tables.work, &project, &node);
                }
                RowKey::Revision {
                    project,
                    node,
                    revision,
                } => {
                    remove_from(&mut tables.revisions, &(project, node), &revision);
                }
                RowKey::RevisionFile {
                    project,
                    node,
                    revision,
                    path,
                } => {
                    remove_from(
                        &mut tables.revision_files,
                        &(project, node, revision),
                        &path,
                    );
                }
                RowKey::Comment {
                    project,
                    plan,
                    number,
                } => {
                    remove_from(&mut tables.comments, &(project, plan), &number);
                }
                RowKey::Decision {
                    project,
                    node,
                    number,
                } => {
                    remove_from(&mut tables.decisions, &(project, node), &number);
                }
                RowKey::Attachment {
                    project,
                    node,
                    name,
                } => {
                    remove_from(&mut tables.attachments, &(project, node), &name);
                }
                RowKey::TestRun { project, node, run } => {
                    remove_from(&mut tables.test_runs, &(project, node), &run);
                }
                RowKey::TestCommand { project, command } => {
                    remove_from(&mut tables.test_commands, &project, &command);
                }
                RowKey::TestResult { project, node, key } => {
                    remove_from(&mut tables.test_results, &(project, node), &key);
                }
                RowKey::Edit {
                    project,
                    subject,
                    key,
                } => {
                    remove_from(&mut tables.edits, &(project, subject), &key);
                }
                RowKey::Activity { project, plan, key } => {
                    remove_from(&mut tables.activity, &(project, plan), &key);
                }
                RowKey::PlanBranch { project, plan } => {
                    remove_from(&mut tables.plan_branches, &project, &plan);
                }
                RowKey::PlanDocs { project, plan } => {
                    remove_from(&mut tables.plan_docs, &project, &plan);
                }
                RowKey::EveryonePreferences { project, plan } => {
                    remove_from(&mut tables.everyone_preferences, &project, &plan);
                }
                RowKey::Note {
                    project,
                    plan,
                    name,
                } => {
                    remove_from(&mut tables.notes, &(project, plan), &name);
                }
                RowKey::Promotion { project, plan, key } => {
                    remove_from(&mut tables.promotions, &(project, plan), &key);
                }
                RowKey::Vector {
                    project,
                    scope,
                    shard,
                    link,
                } => {
                    remove_from(&mut tables.vectors, &(project, scope, shard), &link);
                }
                RowKey::CodeBlob {
                    project,
                    shard,
                    key,
                } => {
                    remove_from(&mut tables.code_blobs, &(project, shard), &key);
                }
                RowKey::CodeCommit {
                    project,
                    shard,
                    sha,
                } => {
                    remove_from(&mut tables.code_commits, &(project, shard), &sha);
                }
                RowKey::CodeBranch { project, branch } => {
                    remove_from(&mut tables.code_branches, &project, &branch);
                }
                RowKey::CodeEdges {
                    project,
                    shard,
                    key,
                } => {
                    remove_from(&mut tables.code_edges, &(project, shard), &key);
                }
                RowKey::CodeCommitEdges {
                    project,
                    shard,
                    sha,
                } => {
                    remove_from(&mut tables.code_commit_edges, &(project, shard), &sha);
                }
                RowKey::CodeReach { project, key } => {
                    remove_from(&mut tables.code_reach, &project, &key);
                }
                RowKey::CodeCoverage { project, key } => {
                    remove_from(&mut tables.code_coverage, &project, &key);
                }
                RowKey::Tie { project, plan, key } => {
                    remove_from(&mut tables.ties, &(project, plan), &key);
                }
                RowKey::Plan { project, name } => {
                    remove_from(&mut tables.plans, &project, &name);
                }
                RowKey::Remote { project } => {
                    remove_from(&mut tables.remotes, &REMOTES.to_string(), &project);
                }
                RowKey::Project { name } => {
                    remove_from(&mut tables.projects, &PROJECTS.to_string(), &name);
                }
            }
        }
        Ok(())
    }

    /// Reads the branch rows of a project's plans, in plan order
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    async fn plan_branches(&self, project: &str) -> anyhow::Result<Vec<PlanBranchRow>> {
        let tables = self.tables();
        // the project's own partition, whole
        Ok(tables
            .plan_branches
            .get(project)
            .map(|partition| partition.values().cloned().collect())
            .unwrap_or_default())
    }

    /// Writes one plan's branch row, if the condition holds of the row stored under its key
    ///
    /// # Arguments
    ///
    /// * `row` - The row to write
    /// * `expect` - What must be stored under its key for it to be written
    async fn write_plan_branch(
        &self,
        row: PlanBranchRow,
        expect: Expect,
    ) -> anyhow::Result<Written> {
        let mut tables = self.tables();
        // the row's own partition, as its key hashes
        let partition = tables.plan_branches.entry(row.project.clone()).or_default();
        // judge the condition against the row stored under its sort key
        let stored = partition.get(&row.plan).map(|stored| stored.version);
        if let Err(refusal) = holds(stored, expect) {
            return Ok(Written::Refused(refusal));
        }
        partition.insert(row.plan.clone(), row);
        Ok(Written::Applied)
    }

    /// Reads the docs rows of a project's plans, in plan order
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    async fn plan_docs(&self, project: &str) -> anyhow::Result<Vec<PlanDocsRow>> {
        // lock the tables for the read
        let tables = self.tables();
        // read every row in the project's own partition, or none if it has no partition yet
        Ok(tables
            .plan_docs
            .get(project)
            .map(|partition| partition.values().cloned().collect())
            .unwrap_or_default())
    }

    /// Writes one plan's docs row, if the condition holds of the row stored under its key
    ///
    /// # Arguments
    ///
    /// * `row` - The row to write
    /// * `expect` - What must be stored under its key for it to be written
    async fn write_plan_docs(&self, row: PlanDocsRow, expect: Expect) -> anyhow::Result<Written> {
        // lock the tables for the write
        let mut tables = self.tables();
        // find the row's own partition by its project, making it if this is its first row
        let partition = tables.plan_docs.entry(row.project.clone()).or_default();
        // check the condition against the version stored under the row's plan, refusing the
        // write if it doesn't hold
        let stored = partition.get(&row.plan).map(|stored| stored.version);
        if let Err(refusal) = holds(stored, expect) {
            return Ok(Written::Refused(refusal));
        }
        // store the row under its plan, over any row there
        partition.insert(row.plan.clone(), row);
        Ok(Written::Applied)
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
    async fn edits(
        &self,
        project: &str,
        subject: &str,
        older: Option<&str>,
        limit: usize,
    ) -> anyhow::Result<Vec<EditRow>> {
        let tables = self.tables();
        // the subject's partition in sort order, which is newest first
        let key = (project.to_string(), subject.to_string());
        let Some(partition) = tables.edits.get(&key) else {
            return Ok(Vec::new());
        };
        // past the cursor if one is named, as shoal's range after it is, cut at the limit
        let start = match older {
            Some(older) => Bound::Excluded(older.to_string()),
            None => Bound::Unbounded,
        };
        Ok(partition
            .range((start, Bound::Unbounded))
            .map(|(_, row)| row.clone())
            .take(limit)
            .collect())
    }

    /// Reads the edit rows one write kept under its key, in each of the subjects named that kept
    /// one
    ///
    /// # Arguments
    ///
    /// * `project` - The project every subject belongs to
    /// * `key` - The write's key, which each of its edit rows shares
    /// * `subjects` - The subjects whose rows to read
    async fn edits_at(
        &self,
        project: &str,
        key: &str,
        subjects: Vec<String>,
    ) -> anyhow::Result<Vec<EditRow>> {
        let tables = self.tables();
        // each subject's row under the key, if its partition holds one
        Ok(subjects
            .into_iter()
            .filter_map(|subject| {
                tables
                    .edits
                    .get(&(project.to_string(), subject))
                    .and_then(|partition| partition.get(key))
                    .cloned()
            })
            .collect())
    }

    /// Writes edit rows, and the plan-wide activity rows beside them, over whatever is stored
    /// under their keys
    ///
    /// # Arguments
    ///
    /// * `rows` - The edit rows to write
    /// * `activity` - The activity rows to write with them
    async fn write_edits(
        &self,
        rows: Vec<EditRow>,
        activity: Vec<ActivityRow>,
    ) -> anyhow::Result<()> {
        let mut tables = self.tables();
        // each into its own partition, as its keys hash
        for row in rows {
            let key = (row.project.clone(), row.subject.clone());
            tables
                .edits
                .entry(key)
                .or_default()
                .insert(row.key.clone(), row);
        }
        // and each plan's entry into the plan's
        for row in activity {
            let key = (row.project.clone(), row.plan.clone());
            tables
                .activity
                .entry(key)
                .or_default()
                .insert(row.key.clone(), row);
        }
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
    async fn activity(
        &self,
        plan: &PlanName,
        older: Option<&str>,
        limit: usize,
    ) -> anyhow::Result<Vec<ActivityRow>> {
        let tables = self.tables();
        // the plan's partition in sort order, which is newest first
        let key = (plan.project.clone(), plan.plan.clone());
        let Some(partition) = tables.activity.get(&key) else {
            return Ok(Vec::new());
        };
        // past the cursor if one is named, as shoal's range after it is, cut at the limit
        let start = match older {
            Some(older) => Bound::Excluded(older.to_string()),
            None => Bound::Unbounded,
        };
        Ok(partition
            .range((start, Bound::Unbounded))
            .map(|(_, row)| row.clone())
            .take(limit)
            .collect())
    }

    /// Writes one activity row only if none is stored under its key
    ///
    /// # Arguments
    ///
    /// * `row` - The activity row to write
    async fn insert_activity(&self, row: ActivityRow) -> anyhow::Result<Written> {
        let mut tables = self.tables();
        // the plan's own partition, as its keys hash
        let key = (row.project.clone(), row.plan.clone());
        let partition = tables.activity.entry(key).or_default();
        // refused if a row is stored under its key, as `if_absent` is
        if partition.contains_key(&row.key) {
            return Ok(Written::Refused(Refusal::Exists));
        }
        partition.insert(row.key.clone(), row);
        Ok(Written::Applied)
    }

    /// Reads the attachment rows stored in a node's partition, in name order, or the one of a
    /// name
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    /// * `node` - The node's name within its project, `plan/id`
    /// * `name` - The one attachment's name, or `None` for all of them
    async fn attachments(
        &self,
        project: &str,
        node: &str,
        name: Option<&str>,
    ) -> anyhow::Result<Vec<AttachmentRow>> {
        let tables = self.tables();
        // the node's partition, whole or the one row of it
        let key = (project.to_string(), node.to_string());
        let Some(partition) = tables.attachments.get(&key) else {
            return Ok(Vec::new());
        };
        Ok(match name {
            Some(name) => partition.get(name).cloned().into_iter().collect(),
            None => partition.values().cloned().collect(),
        })
    }

    /// Writes one attachment row, if the condition holds of the row stored under its key
    ///
    /// # Arguments
    ///
    /// * `row` - The row to write
    /// * `expect` - What must be stored under its key for it to be written
    async fn write_attachment(
        &self,
        row: AttachmentRow,
        expect: Expect,
    ) -> anyhow::Result<Written> {
        let mut tables = self.tables();
        // the row's own partition, as its keys hash
        let key = (row.project.clone(), row.node.clone());
        let partition = tables.attachments.entry(key).or_default();
        // judge the condition against the row stored under its sort key
        let stored = partition.get(&row.name).map(|stored| stored.version);
        if let Err(refusal) = holds(stored, expect) {
            return Ok(Written::Refused(refusal));
        }
        partition.insert(row.name.clone(), row);
        Ok(Written::Applied)
    }

    /// Deletes one attachment row, if it is still at the version it was read at
    ///
    /// # Arguments
    ///
    /// * `row` - The row to delete, as it was read
    async fn delete_attachment(&self, row: &AttachmentRow) -> anyhow::Result<Written> {
        let mut tables = self.tables();
        let key = (row.project.clone(), row.node.clone());
        let Some(partition) = tables.attachments.get_mut(&key) else {
            return Ok(Written::Refused(Refusal::Missing));
        };
        // judged as `if_matches` judges it: a row must be stored, and at the version read
        match partition.get(&row.name) {
            None => return Ok(Written::Refused(Refusal::Missing)),
            Some(stored) if stored.version != row.version => {
                return Ok(Written::Refused(Refusal::Moved));
            }
            Some(_) => {}
        }
        partition.remove(&row.name);
        // and a partition left empty is gone, as it never existed
        if partition.is_empty() {
            tables.attachments.remove(&key);
        }
        Ok(Written::Applied)
    }

    /// Writes an object's bytes whole at a path in the attachments' bucket, over any kept there
    ///
    /// # Arguments
    ///
    /// * `path` - The object's path
    /// * `bytes` - Its bytes
    /// * `_content_type` - The media type it says it is, which the twin keeps nowhere
    async fn put_object(
        &self,
        path: &str,
        bytes: &[u8],
        _content_type: &str,
    ) -> anyhow::Result<()> {
        // a put is whole, so it replaces whatever was kept at the path
        self.tables()
            .objects
            .insert(path.to_string(), bytes.to_vec());
        Ok(())
    }

    /// Reads an object's bytes from the attachments' bucket, or `None` if none is kept at its
    /// path
    ///
    /// # Arguments
    ///
    /// * `path` - The object's path
    async fn get_object(&self, path: &str) -> anyhow::Result<Option<Vec<u8>>> {
        Ok(self.tables().objects.get(path).cloned())
    }

    /// Deletes an object from the attachments' bucket, saying whether one was kept at its path
    ///
    /// # Arguments
    ///
    /// * `path` - The object's path
    async fn delete_object(&self, path: &str) -> anyhow::Result<bool> {
        Ok(self.tables().objects.remove(path).is_some())
    }

    /// Reads a node's test run rows, in run id order
    ///
    /// # Arguments
    ///
    /// * `project` - The project the node's plan belongs to
    /// * `node` - The node's name within its project, `plan/id`
    async fn test_runs(&self, project: &str, node: &str) -> anyhow::Result<Vec<TestRunRow>> {
        let tables = self.tables();
        // the node's partition, whole
        let key = (project.to_string(), node.to_string());
        Ok(tables
            .test_runs
            .get(&key)
            .map(|partition| partition.values().cloned().collect())
            .unwrap_or_default())
    }

    /// Writes one test run row over whatever is stored under its key
    ///
    /// # Arguments
    ///
    /// * `row` - The row to write
    async fn write_test_run(&self, row: TestRunRow) -> anyhow::Result<()> {
        let mut tables = self.tables();
        // into its own partition, as its keys hash
        let key = (row.project.clone(), row.node.clone());
        tables
            .test_runs
            .entry(key)
            .or_default()
            .insert(row.run.clone(), row);
        Ok(())
    }

    /// Reads a project's command rows, in command order
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    async fn test_commands(&self, project: &str) -> anyhow::Result<Vec<TestCommandRow>> {
        let tables = self.tables();
        // the project's partition, whole
        Ok(tables
            .test_commands
            .get(project)
            .map(|partition| partition.values().cloned().collect())
            .unwrap_or_default())
    }

    /// Writes one command row over whatever is stored under its key
    ///
    /// # Arguments
    ///
    /// * `row` - The row to write
    async fn write_test_command(&self, row: TestCommandRow) -> anyhow::Result<()> {
        let mut tables = self.tables();
        // into its project's partition
        tables
            .test_commands
            .entry(row.project.clone())
            .or_default()
            .insert(row.command.clone(), row);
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
    async fn test_results(
        &self,
        project: &str,
        node: &str,
        leaf: Option<&str>,
    ) -> anyhow::Result<Vec<TestResultRow>> {
        let tables = self.tables();
        // the node's partition, or the range of it a segment's results sit in
        let key = (project.to_string(), node.to_string());
        let Some(partition) = tables.test_results.get(&key) else {
            return Ok(Vec::new());
        };
        let rows = match leaf {
            Some(leaf) => {
                let (start, end) = test_leaf_range(leaf);
                partition
                    .range((Bound::Included(start), Bound::Excluded(end)))
                    .map(|(_, row)| row.clone())
                    .collect()
            }
            None => partition.values().cloned().collect(),
        };
        Ok(rows)
    }

    /// Writes test result rows over whatever is stored under their keys
    ///
    /// # Arguments
    ///
    /// * `rows` - The rows to write
    async fn write_test_results(&self, rows: Vec<TestResultRow>) -> anyhow::Result<()> {
        let mut tables = self.tables();
        // each into its own partition, as its keys hash
        for row in rows {
            let key = (row.project.clone(), row.node.clone());
            tables
                .test_results
                .entry(key)
                .or_default()
                .insert(row.key.clone(), row);
        }
        Ok(())
    }

    /// Reads the rows of the preferences set for everyone working a project or its plans, in
    /// plan order
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    async fn everyone_preferences(
        &self,
        project: &str,
    ) -> anyhow::Result<Vec<EveryonePreferencesRow>> {
        // lock the tables for the read
        let tables = self.tables();
        // read every row in the project's own partition, or none if it has no partition yet
        Ok(tables
            .everyone_preferences
            .get(project)
            .map(|partition| partition.values().cloned().collect())
            .unwrap_or_default())
    }

    /// Writes one row of the preferences set for everyone, if the condition holds of the row
    /// stored under its key
    ///
    /// # Arguments
    ///
    /// * `row` - The row to write
    /// * `expect` - What must be stored under its key for it to be written
    async fn write_everyone_preferences(
        &self,
        row: EveryonePreferencesRow,
        expect: Expect,
    ) -> anyhow::Result<Written> {
        // lock the tables for the write
        let mut tables = self.tables();
        // find the row's own partition by its project, making it if this is its first row
        let partition = tables
            .everyone_preferences
            .entry(row.project.clone())
            .or_default();
        // check the condition against the version stored under the row's plan, refusing the
        // write if it doesn't hold
        let stored = partition.get(&row.plan).map(|stored| stored.version);
        if let Err(refusal) = holds(stored, expect) {
            return Ok(Written::Refused(refusal));
        }
        // store the row under its plan, over any row there
        partition.insert(row.plan.clone(), row);
        Ok(Written::Applied)
    }

    /// Reads the note rows stored in a plan's partition, in name order, or the one of a name
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    /// * `plan` - The plan's name within its project
    /// * `name` - The one note's name, or `None` for all of them
    async fn notes(
        &self,
        project: &str,
        plan: &str,
        name: Option<&str>,
    ) -> anyhow::Result<Vec<NoteRow>> {
        // lock the tables for the read
        let tables = self.tables();
        // the plan's partition, whole or the one row of it
        let key = (project.to_string(), plan.to_string());
        let Some(partition) = tables.notes.get(&key) else {
            return Ok(Vec::new());
        };
        Ok(match name {
            Some(name) => partition.get(name).cloned().into_iter().collect(),
            None => partition.values().cloned().collect(),
        })
    }

    /// Writes one note row, if the condition holds of the row stored under its key
    ///
    /// # Arguments
    ///
    /// * `row` - The row to write
    /// * `expect` - What must be stored under its key for it to be written
    async fn write_note(&self, row: NoteRow, expect: Expect) -> anyhow::Result<Written> {
        // lock the tables for the write
        let mut tables = self.tables();
        // the row's own partition, as its keys hash
        let key = (row.project.clone(), row.plan.clone());
        let partition = tables.notes.entry(key).or_default();
        // judge the condition against the row stored under its name
        let stored = partition.get(&row.name).map(|stored| stored.version);
        if let Err(refusal) = holds(stored, expect) {
            return Ok(Written::Refused(refusal));
        }
        partition.insert(row.name.clone(), row);
        Ok(Written::Applied)
    }

    /// Deletes one note row, if it is still at the version it was read at
    ///
    /// # Arguments
    ///
    /// * `row` - The row to delete, as it was read
    async fn delete_note(&self, row: &NoteRow) -> anyhow::Result<Written> {
        // lock the tables for the delete
        let mut tables = self.tables();
        let key = (row.project.clone(), row.plan.clone());
        let Some(partition) = tables.notes.get_mut(&key) else {
            return Ok(Written::Refused(Refusal::Missing));
        };
        // judged as `if_matches` judges it: a row must be stored, and at the version read
        match partition.get(&row.name) {
            None => return Ok(Written::Refused(Refusal::Missing)),
            Some(stored) if stored.version != row.version => {
                return Ok(Written::Refused(Refusal::Moved));
            }
            Some(_) => {}
        }
        partition.remove(&row.name);
        // and a partition left empty is gone, as it never existed
        if partition.is_empty() {
            tables.notes.remove(&key);
        }
        Ok(Written::Applied)
    }

    /// Reads the promotion rows stored in a plan's partition, or a project's register entries,
    /// in key order, or the one of a key
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    /// * `plan` - The plan's name within its project, or the empty plan's
    /// * `key` - The one row's key, or `None` for all of them
    async fn promotions(
        &self,
        project: &str,
        plan: &str,
        key: Option<&str>,
    ) -> anyhow::Result<Vec<PromotionRow>> {
        // lock the tables for the read
        let tables = self.tables();
        // the partition, whole or the one row of it
        let partition_key = (project.to_string(), plan.to_string());
        let Some(partition) = tables.promotions.get(&partition_key) else {
            return Ok(Vec::new());
        };
        Ok(match key {
            Some(key) => partition.get(key).cloned().into_iter().collect(),
            None => partition.values().cloned().collect(),
        })
    }

    /// Writes one promotion row, if the condition holds of the row stored under its key
    ///
    /// # Arguments
    ///
    /// * `row` - The row to write
    /// * `expect` - What must be stored under its key for it to be written
    async fn write_promotion(&self, row: PromotionRow, expect: Expect) -> anyhow::Result<Written> {
        // lock the tables for the write
        let mut tables = self.tables();
        // the row's own partition, as its keys hash
        let partition_key = (row.project.clone(), row.plan.clone());
        let partition = tables.promotions.entry(partition_key).or_default();
        // judge the condition against the row stored under its key
        let stored = partition.get(&row.key).map(|stored| stored.version);
        if let Err(refusal) = holds(stored, expect) {
            return Ok(Written::Refused(refusal));
        }
        partition.insert(row.key.clone(), row);
        Ok(Written::Applied)
    }

    /// Deletes one promotion row, if it is still at the version it was read at
    ///
    /// # Arguments
    ///
    /// * `row` - The row to delete, as it was read
    async fn delete_promotion(&self, row: &PromotionRow) -> anyhow::Result<Written> {
        // lock the tables for the delete
        let mut tables = self.tables();
        let partition_key = (row.project.clone(), row.plan.clone());
        let Some(partition) = tables.promotions.get_mut(&partition_key) else {
            return Ok(Written::Refused(Refusal::Missing));
        };
        // judged as `if_matches` judges it: a row must be stored, and at the version read
        match partition.get(&row.key) {
            None => return Ok(Written::Refused(Refusal::Missing)),
            Some(stored) if stored.version != row.version => {
                return Ok(Written::Refused(Refusal::Moved));
            }
            Some(_) => {}
        }
        partition.remove(&row.key);
        // and a partition left empty is gone, as it never existed
        if partition.is_empty() {
            tables.promotions.remove(&partition_key);
        }
        Ok(Written::Applied)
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
    async fn vectors(
        &self,
        project: &str,
        scope: &str,
        shard: u64,
        link: Option<&str>,
    ) -> anyhow::Result<Vec<VectorRow>> {
        // lock the tables for the read
        let tables = self.tables();
        // the shard's partition, whole or the one row of it
        let partition_key = (project.to_string(), scope.to_string(), shard);
        let Some(partition) = tables.vectors.get(&partition_key) else {
            return Ok(Vec::new());
        };
        Ok(match link {
            Some(link) => partition.get(link).cloned().into_iter().collect(),
            None => partition.values().cloned().collect(),
        })
    }

    /// Writes vector rows over whatever is stored under their keys
    ///
    /// # Arguments
    ///
    /// * `rows` - The rows to write
    async fn write_vectors(&self, rows: Vec<VectorRow>) -> anyhow::Result<()> {
        let mut tables = self.tables();
        // each into its own partition, as its keys hash
        for row in rows {
            let key = (row.project.clone(), row.scope.clone(), row.shard);
            tables
                .vectors
                .entry(key)
                .or_default()
                .insert(row.link.clone(), row);
        }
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
    async fn code_blob_keys(
        &self,
        project: &str,
        shards: Vec<u64>,
        keys: Option<Vec<String>>,
    ) -> anyhow::Result<Vec<CodeBlobKey>> {
        // lock the tables for the read
        let tables = self.tables();
        let mut found = Vec::new();
        // each shard's rows, those named if any are, as their keys alone
        for shard in shards {
            let Some(partition) = tables.code_blobs.get(&(project.to_string(), shard)) else {
                continue;
            };
            let named = |key: &String| keys.as_ref().is_none_or(|keys| keys.contains(key));
            found.extend(
                partition
                    .values()
                    .filter(|row| named(&row.key))
                    .map(|row| CodeBlobKey {
                        project: row.project.clone(),
                        shard: row.shard,
                        key: row.key.clone(),
                    }),
            );
        }
        Ok(found)
    }

    /// Reads the code blob rows of keys in one of a project's shards, those stored
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    /// * `shard` - The shard the keys are in
    /// * `keys` - The keys
    async fn code_blobs(
        &self,
        project: &str,
        shard: u64,
        keys: Vec<String>,
    ) -> anyhow::Result<Vec<CodeBlobRow>> {
        // lock the tables for the read
        let tables = self.tables();
        let Some(partition) = tables.code_blobs.get(&(project.to_string(), shard)) else {
            return Ok(Vec::new());
        };
        Ok(keys
            .iter()
            .filter_map(|key| partition.get(key).cloned())
            .collect())
    }

    /// Writes code blob rows over whatever is stored under their keys
    ///
    /// # Arguments
    ///
    /// * `rows` - The rows to write
    async fn write_code_blobs(&self, rows: Vec<CodeBlobRow>) -> anyhow::Result<()> {
        let mut tables = self.tables();
        // each into its own shard's partition
        for row in rows {
            let partition = (row.project.clone(), row.shard);
            tables
                .code_blobs
                .entry(partition)
                .or_default()
                .insert(row.key.clone(), row);
        }
        Ok(())
    }

    /// Reads the keys of every commit stored in one of a project's shards
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    /// * `shard` - The shard to read
    async fn code_commit_keys(
        &self,
        project: &str,
        shard: u64,
    ) -> anyhow::Result<Vec<CodeCommitKey>> {
        // lock the tables for the read
        let tables = self.tables();
        let Some(partition) = tables.code_commits.get(&(project.to_string(), shard)) else {
            return Ok(Vec::new());
        };
        Ok(partition
            .values()
            .map(|row| CodeCommitKey {
                project: row.project.clone(),
                shard: row.shard,
                sha: row.sha.clone(),
            })
            .collect())
    }

    /// Reads one commit of a project's code, if it is stored
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    /// * `shard` - The shard it is in
    /// * `sha` - The commit's id
    async fn code_commit(
        &self,
        project: &str,
        shard: u64,
        sha: &str,
    ) -> anyhow::Result<Option<CodeCommitRow>> {
        // lock the tables for the read
        let tables = self.tables();
        Ok(tables
            .code_commits
            .get(&(project.to_string(), shard))
            .and_then(|partition| partition.get(sha))
            .cloned())
    }

    /// Writes one commit of a project's code over whatever is stored under its key
    ///
    /// # Arguments
    ///
    /// * `row` - The row to write
    async fn write_code_commit(&self, row: CodeCommitRow) -> anyhow::Result<()> {
        let mut tables = self.tables();
        let partition = (row.project.clone(), row.shard);
        tables
            .code_commits
            .entry(partition)
            .or_default()
            .insert(row.sha.clone(), row);
        Ok(())
    }

    /// Reads the rows of a project's branches' newest ingested commits, or the one of a branch
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    /// * `branch` - The one branch to read, or `None` for every one
    async fn code_branches(
        &self,
        project: &str,
        branch: Option<&str>,
    ) -> anyhow::Result<Vec<CodeBranchRow>> {
        // lock the tables for the read
        let tables = self.tables();
        let Some(partition) = tables.code_branches.get(project) else {
            return Ok(Vec::new());
        };
        Ok(match branch {
            Some(branch) => partition.get(branch).cloned().into_iter().collect(),
            None => partition.values().cloned().collect(),
        })
    }

    /// Writes one branch's newest ingested commit over whatever is stored under its key
    ///
    /// # Arguments
    ///
    /// * `row` - The row to write
    async fn write_code_branch(&self, row: CodeBranchRow) -> anyhow::Result<()> {
        let mut tables = self.tables();
        tables
            .code_branches
            .entry(row.project.clone())
            .or_default()
            .insert(row.branch.clone(), row);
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
    async fn code_edge_keys(
        &self,
        project: &str,
        shards: Vec<u64>,
        keys: Option<Vec<String>>,
    ) -> anyhow::Result<Vec<CodeEdgesKey>> {
        // lock the tables for the read
        let tables = self.tables();
        let mut found = Vec::new();
        // each shard's rows, those named if any are, as their keys alone
        for shard in shards {
            let Some(partition) = tables.code_edges.get(&(project.to_string(), shard)) else {
                continue;
            };
            let named = |key: &String| keys.as_ref().is_none_or(|keys| keys.contains(key));
            found.extend(partition.values().filter(|row| named(&row.key)).map(|row| {
                CodeEdgesKey {
                    project: row.project.clone(),
                    shard: row.shard,
                    key: row.key.clone(),
                }
            }));
        }
        Ok(found)
    }

    /// Reads the edge set rows of keys in one of a project's shards, those stored
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    /// * `shard` - The shard the keys are in
    /// * `keys` - The keys
    async fn code_edge_sets(
        &self,
        project: &str,
        shard: u64,
        keys: Vec<String>,
    ) -> anyhow::Result<Vec<CodeEdgesRow>> {
        // lock the tables for the read
        let tables = self.tables();
        let Some(partition) = tables.code_edges.get(&(project.to_string(), shard)) else {
            return Ok(Vec::new());
        };
        Ok(keys
            .iter()
            .filter_map(|key| partition.get(key).cloned())
            .collect())
    }

    /// Writes edge set rows over whatever is stored under their keys
    ///
    /// # Arguments
    ///
    /// * `rows` - The rows to write
    async fn write_code_edge_sets(&self, rows: Vec<CodeEdgesRow>) -> anyhow::Result<()> {
        let mut tables = self.tables();
        // each into its own shard's partition
        for row in rows {
            let partition = (row.project.clone(), row.shard);
            tables
                .code_edges
                .entry(partition)
                .or_default()
                .insert(row.key.clone(), row);
        }
        Ok(())
    }

    /// Reads the keys of every commit's edges stored in one of a project's shards
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    /// * `shard` - The shard to read
    async fn code_commit_edge_keys(
        &self,
        project: &str,
        shard: u64,
    ) -> anyhow::Result<Vec<CodeCommitEdgesKey>> {
        // lock the tables for the read
        let tables = self.tables();
        let Some(partition) = tables.code_commit_edges.get(&(project.to_string(), shard)) else {
            return Ok(Vec::new());
        };
        Ok(partition
            .values()
            .map(|row| CodeCommitEdgesKey {
                project: row.project.clone(),
                shard: row.shard,
                sha: row.sha.clone(),
            })
            .collect())
    }

    /// Reads one commit's edges of a project's code, if they are stored
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    /// * `shard` - The shard they are in
    /// * `sha` - The commit's id
    async fn code_commit_edges(
        &self,
        project: &str,
        shard: u64,
        sha: &str,
    ) -> anyhow::Result<Option<CodeCommitEdgesRow>> {
        // lock the tables for the read
        let tables = self.tables();
        Ok(tables
            .code_commit_edges
            .get(&(project.to_string(), shard))
            .and_then(|partition| partition.get(sha))
            .cloned())
    }

    /// Writes one commit's edges of a project's code over whatever is stored under its key
    ///
    /// # Arguments
    ///
    /// * `row` - The row to write
    async fn write_code_commit_edges(&self, row: CodeCommitEdgesRow) -> anyhow::Result<()> {
        let mut tables = self.tables();
        let partition = (row.project.clone(), row.shard);
        tables
            .code_commit_edges
            .entry(partition)
            .or_default()
            .insert(row.sha.clone(), row);
        Ok(())
    }

    /// Reads the keys of every reach row a project keeps
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    async fn code_reach_keys(&self, project: &str) -> anyhow::Result<Vec<CodeReachKey>> {
        // lock the tables for the read
        let tables = self.tables();
        let Some(partition) = tables.code_reach.get(project) else {
            return Ok(Vec::new());
        };
        Ok(partition
            .values()
            .map(|row| CodeReachKey {
                project: row.project.clone(),
                key: row.key.clone(),
            })
            .collect())
    }

    /// Reads the reach rows of a project in a range of keys, in key order
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    /// * `range` - The range of keys, from the first to before the last
    async fn code_reach(
        &self,
        project: &str,
        range: (String, String),
    ) -> anyhow::Result<Vec<CodeReachRow>> {
        // lock the tables for the read
        let tables = self.tables();
        let Some(partition) = tables.code_reach.get(project) else {
            return Ok(Vec::new());
        };
        let (start, end) = range;
        Ok(partition
            .range((Bound::Included(start), Bound::Excluded(end)))
            .map(|(_, row)| row.clone())
            .collect())
    }

    /// Writes reach rows over whatever is stored under their keys
    ///
    /// # Arguments
    ///
    /// * `rows` - The rows to write
    async fn write_code_reach(&self, rows: Vec<CodeReachRow>) -> anyhow::Result<()> {
        let mut tables = self.tables();
        // each into its project's partition
        for row in rows {
            tables
                .code_reach
                .entry(row.project.clone())
                .or_default()
                .insert(row.key.clone(), row);
        }
        Ok(())
    }

    /// Reads the keys of every coverage row a project keeps
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    async fn code_coverage_keys(&self, project: &str) -> anyhow::Result<Vec<CodeCoverageKey>> {
        // lock the tables for the read
        let tables = self.tables();
        let Some(partition) = tables.code_coverage.get(project) else {
            return Ok(Vec::new());
        };
        Ok(partition
            .values()
            .map(|row| CodeCoverageKey {
                project: row.project.clone(),
                key: row.key.clone(),
            })
            .collect())
    }

    /// Reads the coverage rows of a project in a range of keys, in key order
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    /// * `range` - The range of keys, from the first to before the last
    async fn code_coverage(
        &self,
        project: &str,
        range: (String, String),
    ) -> anyhow::Result<Vec<CodeCoverageRow>> {
        // lock the tables for the read
        let tables = self.tables();
        let Some(partition) = tables.code_coverage.get(project) else {
            return Ok(Vec::new());
        };
        let (start, end) = range;
        Ok(partition
            .range((Bound::Included(start), Bound::Excluded(end)))
            .map(|(_, row)| row.clone())
            .collect())
    }

    /// Writes coverage rows over whatever is stored under their keys
    ///
    /// # Arguments
    ///
    /// * `rows` - The rows to write
    async fn write_code_coverage(&self, rows: Vec<CodeCoverageRow>) -> anyhow::Result<()> {
        let mut tables = self.tables();
        // each into its project's partition
        for row in rows {
            tables
                .code_coverage
                .entry(row.project.clone())
                .or_default()
                .insert(row.key.clone(), row);
        }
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
    async fn ties(
        &self,
        project: &str,
        plan: &str,
        range: Option<(String, String)>,
    ) -> anyhow::Result<Vec<TieRow>> {
        let tables = self.tables();
        // the plan's partition, or the range of it one page's sections sit in
        let key = (project.to_string(), plan.to_string());
        let Some(partition) = tables.ties.get(&key) else {
            return Ok(Vec::new());
        };
        Ok(match range {
            Some((start, end)) => partition
                .range((Bound::Included(start), Bound::Excluded(end)))
                .map(|(_, row)| row.clone())
                .collect(),
            None => partition.values().cloned().collect(),
        })
    }

    /// Writes rows of sections' ties over whatever is stored under their keys
    ///
    /// # Arguments
    ///
    /// * `rows` - The rows to write
    async fn write_ties(&self, rows: Vec<TieRow>) -> anyhow::Result<()> {
        let mut tables = self.tables();
        // each into its own partition, as its keys hash
        for row in rows {
            let key = (row.project.clone(), row.plan.clone());
            tables
                .ties
                .entry(key)
                .or_default()
                .insert(row.key.clone(), row);
        }
        Ok(())
    }
    /// Writes an object's bytes whole at a path in the models' bucket, over any kept there
    ///
    /// # Arguments
    ///
    /// * `path` - The object's path
    /// * `bytes` - Its bytes
    /// * `_content_type` - Unused: the twin keeps bytes alone
    async fn put_model_object(
        &self,
        path: &str,
        bytes: &[u8],
        _content_type: &str,
    ) -> anyhow::Result<()> {
        self.tables()
            .model_objects
            .insert(path.to_string(), bytes.to_vec());
        Ok(())
    }

    /// Reads an object's bytes from the models' bucket, or `None` if none is kept at its path
    ///
    /// # Arguments
    ///
    /// * `path` - The object's path
    async fn get_model_object(&self, path: &str) -> anyhow::Result<Option<Vec<u8>>> {
        Ok(self.tables().model_objects.get(path).cloned())
    }
}
