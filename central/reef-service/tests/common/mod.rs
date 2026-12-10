//! The store suite's fixtures: a store over the twin, over shoal, or over a three-node shoal
//! cluster, and a project and plan in it
//!
//! Every case is written once, generic over the backend, and `tests/store.rs` runs each against
//! each. Shoal's cases run one at a time, each over a fresh data directory of its own, and a
//! cluster's over a fresh cluster of its own (`cluster`). Each store
//! sits over a [`Faulty`] backend, so a case can kill a write midway, then reopen the store over
//! what it left. Each case's project is registered for a fresh git repo of its own.

#![allow(dead_code)]

pub mod api_cases;
pub mod attachment_cases;
pub mod author_cases;
pub mod cases;
pub mod cluster;
pub mod code_cases;
pub mod comment_cases;
pub mod decision_cases;
pub mod faulty;
pub mod forge;
pub mod git;
pub mod history_cases;
pub mod http;
pub mod knowledge_cases;
pub mod loop_cases;
pub mod move_cases;
pub mod note_cases;
pub mod page_cases;
pub mod promotion_cases;
pub mod queue_cases;
pub mod remove_cases;
pub mod service_cases;
pub mod sign_in_cases;
pub mod summary_cases;
pub mod test_run_cases;
pub mod test_run_store_cases;
pub mod tls;
pub mod user_cases;
pub mod work_cases;

use reef_model::{Description, NodeSpec, PlanName};
use reef_service::{AddedProject, Backend, Conf, MemoryBackend, NodeWrite, Service, Store};
use std::future::Future;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use faulty::{Faults, Faulty};

/// Held by each shoal case, so only one runs its pool or its cluster at a time
#[cfg(feature = "embedded")]
pub static SERIAL: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

/// A backend a store can be reopened over, keeping its rows, as a restarted process would
pub trait Reopen: Backend + Sized {
    /// Closes this backend and opens it again over the same rows
    ///
    /// # Arguments
    ///
    /// * `conf` - The config it was opened with
    fn reopen(self, conf: &Conf) -> impl Future<Output = anyhow::Result<Self>>;
}

impl Reopen for MemoryBackend {
    /// The same rows, under a store with none of the last one's locks
    ///
    /// # Arguments
    ///
    /// * `conf` - Unused: the twin has no config
    async fn reopen(self, _conf: &Conf) -> anyhow::Result<MemoryBackend> {
        Ok(self)
    }
}

#[cfg(feature = "embedded")]
impl Reopen for reef_service::ShoalBackend {
    /// Stops the pool, waiting for every shard, and starts a new one over its directory
    ///
    /// # Arguments
    ///
    /// * `conf` - The config the pool was started with
    async fn reopen(self, conf: &Conf) -> anyhow::Result<reef_service::ShoalBackend> {
        // the data directory is locked until the last pool has stopped
        self.close().await?;
        reef_service::ShoalBackend::open(conf).await
    }
}

/// A store, the faults its backend can be armed with, and the project and plan a case works in
pub struct Fx<B> {
    /// The store under test
    pub store: Store<Faulty<B>>,
    /// The faults its backend fails or waits on
    pub faults: Arc<Faults>,
    /// The plan the case works in, listed before the case starts
    pub plan: PlanName,
    /// The repo of the plan's project, `reef`, registered before the case starts
    pub repo: PathBuf,
    /// A directory of the case's own, under cargo's target dir, which holds the repo
    pub dir: PathBuf,
    /// The config the store was opened with
    conf: Conf,
    /// The cluster the store is over, if it is over one, whose members stop with it
    pub cluster: Option<cluster::Cluster>,
}

/// A service over a store, the faults its backend can be armed with, and the project and plan a
/// case works in
pub struct Sx<B> {
    /// The service under test
    pub service: Service<Faulty<B>>,
    /// The faults its backend fails or waits on
    pub faults: Arc<Faults>,
    /// The plan the case works in, listed before the case starts
    pub plan: PlanName,
    /// The repo of the plan's project, `reef`, whose working tree holds the plan's docs
    pub repo: PathBuf,
    /// A directory of the case's own, under cargo's target dir, which holds the repo
    pub dir: PathBuf,
    /// The config the store was opened with
    conf: Conf,
    /// The cluster the store is over, if it is over one, whose members stop with it
    pub cluster: Option<cluster::Cluster>,
}

/// A fresh directory for one case, under cargo's target dir rather than a tmpfs `/tmp`
///
/// # Arguments
///
/// * `kind` - What the directory is for, such as `repos`
/// * `name` - The case's name, and its backend's
fn fresh(kind: &str, name: &str) -> anyhow::Result<PathBuf> {
    // wipe what an earlier run left
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(kind).join(name);
    if dir.exists() {
        std::fs::remove_dir_all(&dir)?;
    }
    std::fs::create_dir_all(&dir)?;
    Ok(dir)
}

impl Fx<MemoryBackend> {
    /// A store over a fresh twin, with the case's project registered and its plan listed
    ///
    /// # Arguments
    ///
    /// * `case` - The case's name, which names its directory
    pub async fn memory(case: &str) -> anyhow::Result<Fx<MemoryBackend>> {
        let dir = fresh("repos", &format!("memory-{case}"))?;
        Fx::listed(MemoryBackend::new(), Conf::default(), dir).await
    }
}

#[cfg(feature = "embedded")]
impl Fx<reef_service::ShoalBackend> {
    /// A store over a fresh in-process pool, with the case's project registered and plan listed
    ///
    /// The pool's data sits under cargo's target dir, never a tmpfs `/tmp`. Dropping the
    /// fixture stops the pool in the background, which takes up to 3 s, so the next case need
    /// not wait for it.
    ///
    /// # Arguments
    ///
    /// * `case` - The case's name, which names its directories
    pub async fn shoal(case: &str) -> anyhow::Result<Fx<reef_service::ShoalBackend>> {
        // a fresh data directory for this case alone, with one shard over it
        let mut conf = Conf::default();
        conf.shoal.data = Some(fresh("store", case)?);
        conf.shoal.cores = 1;
        let backend = reef_service::ShoalBackend::open(&conf).await?;
        Fx::listed(backend, conf, fresh("repos", &format!("shoal-{case}"))?).await
    }

    /// A store over a fresh three-node cluster, initialized, with the case's project registered
    /// and its plan listed (C52)
    ///
    /// Every member's data sits under cargo's target dir. Reopening the store connects to the
    /// cluster again while its members stay up, as a restarted reef-serve would, and dropping the
    /// fixture kills them.
    ///
    /// # Arguments
    ///
    /// * `case` - The case's name, which names its directories
    pub async fn cluster(case: &str) -> anyhow::Result<Fx<reef_service::ShoalBackend>> {
        // a fresh cluster for this case alone, initialized as `reef-serve initialize` does it
        let cluster = cluster::Cluster::start(&fresh("cluster", case)?).await?;
        // and a store over every member, signed in as reef's user
        let backend = reef_service::ShoalBackend::open(&cluster.conf).await?;
        let conf = cluster.conf.clone();
        let mut fx = Fx::listed(backend, conf, fresh("repos", &format!("cluster-{case}"))?).await?;
        fx.cluster = Some(cluster);
        Ok(fx)
    }
}

impl<B: Backend> Fx<B> {
    /// Registers the case's project and lists its plan, in a store over a backend
    ///
    /// # Arguments
    ///
    /// * `backend` - The backend under the store
    /// * `conf` - The config it was opened with
    /// * `dir` - The case's own directory, to make the project's repo in
    async fn listed(backend: B, conf: Conf, dir: PathBuf) -> anyhow::Result<Fx<B>> {
        // nothing armed yet
        let faults = Arc::new(Faults::default());
        let store = Store::new(Faulty::new(backend, faults.clone()));
        // a project for a repo of the case's own
        let repo = git::repo(&dir.join("reef"))?;
        let added = store.add_project("reef", &repo, &reef_api::NOBODY).await?;
        anyhow::ensure!(
            matches!(added, AddedProject::Added(_)),
            "registering reef: {added:?}"
        );
        // and a plan of it
        let plan = PlanName::new("reef", "central")?;
        anyhow::ensure!(
            store.add_plan(&plan, &reef_api::NOBODY).await?,
            "a fresh store already listed the plan"
        );
        Ok(Fx {
            store,
            faults,
            plan,
            repo,
            dir,
            conf,
            cluster: None,
        })
    }
}

impl<B: Backend> Fx<B> {
    /// A service over this fixture's store, its project and plan kept, cloning remote projects
    /// into the case's own directory
    pub fn serve(self) -> Sx<B> {
        Sx {
            service: Service::new(self.store)
                .cloning_into(Some(self.dir.join("clones")))
                .sealing_with(Some(token_key(&self.dir))),
            faults: self.faults,
            plan: self.plan,
            repo: self.repo,
            dir: self.dir,
            conf: self.conf,
            cluster: self.cluster,
        }
    }
}

/// The key a case's service seals remote projects' tokens under, kept in the case's own
/// directory, so a reopened service has the same one (C159)
///
/// # Arguments
///
/// * `dir` - The case's directory
pub fn token_key(dir: &Path) -> Arc<reef_service::seal::TokenKey> {
    // made once, then read back by every service over the case's store
    let key = reef_service::seal::TokenKey::load_or_make(&dir.join("token.key"))
        .expect("a case's token key can be made in its own directory");
    Arc::new(key)
}

/// Now, in milliseconds since the epoch, as the service stamps what it keeps
pub fn now_ms() -> u64 {
    let since = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .expect("the clock is past the epoch");
    u64::try_from(since.as_millis()).expect("the time fits in 64 bits")
}

/// Adds a service's first user, an admin, from its own host, as only an admin registers what is
/// on the service's host
///
/// # Arguments
///
/// * `service` - The service to add them to
pub async fn an_admin<B: Backend>(service: &Service<B>) -> anyhow::Result<reef_api::User> {
    // the first user, asked for from the service's own host
    let new = reef_api::NewUser {
        name: "ada".to_string(),
        password: "correct horse battery".to_string(),
        admin: true,
    };
    let local = reef_service::Asker {
        local: true,
        ..Default::default()
    };
    match service.add_user(new, local).await? {
        reef_api::UserAdded::Added(user) => Ok(user),
        reef_api::UserAdded::NameTaken => anyhow::bail!("`ada` was taken in a fresh service"),
    }
}

impl<B: Reopen> Sx<B> {
    /// Restarts the service over the rows its store left, as a restarted process would, with
    /// nothing it held in memory
    pub async fn reopen(self) -> anyhow::Result<Sx<B>> {
        // the store's backend alone survives, without the last service's memory or faults
        let backend = self.service.into_store().into_backend().into_inner();
        let backend = backend.reopen(&self.conf).await?;
        let faults = Arc::new(Faults::default());
        let store = Store::new(Faulty::new(backend, faults.clone()));
        Ok(Sx {
            service: Service::new(store)
                .cloning_into(Some(self.dir.join("clones")))
                .sealing_with(Some(token_key(&self.dir))),
            faults,
            plan: self.plan,
            repo: self.repo,
            dir: self.dir,
            conf: self.conf,
            cluster: self.cluster,
        })
    }
}

impl<B: Reopen> Fx<B> {
    /// Reopens the store over the rows it left, as a restarted process would
    pub async fn reopen(self) -> anyhow::Result<Fx<B>> {
        // the backend alone survives, without the last store's locks or faults
        let backend = self.store.into_backend().into_inner();
        let backend = backend.reopen(&self.conf).await?;
        let faults = Arc::new(Faults::default());
        Ok(Fx {
            store: Store::new(Faulty::new(backend, faults.clone())),
            faults,
            plan: self.plan,
            repo: self.repo,
            dir: self.dir,
            conf: self.conf,
            cluster: self.cluster,
        })
    }
}

/// A node with a spec worth reading back: a title, a status, a group and needs
///
/// # Arguments
///
/// * `id` - The node's id
/// * `order` - Where it falls in the order its plan was written in
pub fn node(id: &str, order: u64) -> NodeWrite {
    NodeWrite {
        spec: NodeSpec {
            id: id.to_string(),
            title: Some(format!("{id} A node")),
            status: Some(reef_model::Status::InProgress),
            group: Some("M2".to_string()),
            needs: vec!["C6".to_string()],
            ..NodeSpec::default()
        },
        body: format!("# {id}\n\nIts body.\n"),
        order,
    }
}

/// The ids a plan lists, in written order
///
/// # Arguments
///
/// * `fx` - The store and its plan
pub async fn ids<B: Backend>(fx: &Fx<B>) -> anyhow::Result<Vec<String>> {
    let listing = fx.store.list(&fx.plan).await?;
    Ok(listing.nodes.into_iter().map(|node| node.spec.id).collect())
}

/// A piece of work that says why it is needed and what it does, with nothing it needs
///
/// # Arguments
///
/// * `id` - The node's id
/// * `order` - Where it falls in the order its plan was written in
pub fn work(id: &str, order: u64) -> NodeWrite {
    NodeWrite {
        spec: NodeSpec {
            id: id.to_string(),
            title: Some(format!("{id} Some work")),
            description: Some(Description {
                why: Some(format!("Without {id}, something is missing.")),
                what: Some(format!("With {id}, it is there.")),
                details: None,
            }),
            ..NodeSpec::default()
        },
        body: format!("# {id}\n\nIts body.\n"),
        order,
    }
}

/// A group, which says neither why nor what, since a group's members do
///
/// # Arguments
///
/// * `id` - The group's id
/// * `order` - Where it falls in the order its plan was written in
pub fn group(id: &str, order: u64) -> NodeWrite {
    NodeWrite {
        spec: NodeSpec {
            id: id.to_string(),
            title: Some(format!("{id} A group")),
            ..NodeSpec::default()
        },
        body: String::new(),
        order,
    }
}

/// A piece of work in a group
///
/// # Arguments
///
/// * `id` - The node's id
/// * `group` - The group it belongs to
/// * `order` - Where it falls in the order its plan was written in
pub fn member(id: &str, group: &str, order: u64) -> NodeWrite {
    let mut node = work(id, order);
    node.spec.group = Some(group.to_string());
    node
}

/// Writes a doc into a repo's working tree, making its directories
///
/// # Arguments
///
/// * `repo` - The repo's root
/// * `path` - The doc's path from the root
/// * `text` - The doc's markdown
pub fn doc(repo: &Path, path: &str, text: &str) -> anyhow::Result<()> {
    // its directories first, then the doc itself
    let file = repo.join(path);
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(file, text)?;
    Ok(())
}

/// A design doc with a why, a what and design choices under one of its headings
pub const DESIGN: &str = "# Design\n\n## Rows\n\n### Context\n\nRows are slow.\n\n### What it does\n\nRows go out together.\n\n### Design choices\n\n- **One write.** Atomic.\n";
