//! Projects, the repos their plans describe, and the plans they hold
//!
//! A project names a repo, located at its main worktree's root, so a linked worktree is its main
//! repo. A project registered by its git URL instead is a remote one: the service keeps a clone
//! of the branch it was registered by, and of each branch a plan of it follows, and reads each
//! plan's docs at the commit it last fetched of that plan's branch. A plan is listed in its
//! project with an empty current revision, so a put always has somewhere to go.

use reef_model::{Diagnostic, NodeName, PlanName};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;

use crate::loops::Pane;
use crate::session::SessionState;
use crate::test_run::RunState;
use crate::user::Author;

/// When a project or a plan was registered, and by whom, as its history keeps it
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Registered {
    /// When, in milliseconds since the epoch
    pub at: u64,
    /// Who registered it
    #[serde(default, skip_serializing_if = "Author::is_unknown")]
    pub author: Author,
}

/// When a plan was last written, and by whom: its newest write to its nodes or pages, else its
/// listing, for a plan none of whose writes was kept (C119)
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Updated {
    /// When, in milliseconds since the epoch
    pub at: u64,
    /// Who wrote it
    #[serde(default, skip_serializing_if = "Author::is_unknown")]
    pub author: Author,
}

impl From<Registered> for Updated {
    /// A plan's listing, as its last update until a write of it is kept
    ///
    /// # Arguments
    ///
    /// * `registered` - When the plan was listed, and by whom
    fn from(registered: Registered) -> Self {
        Updated {
            at: registered.at,
            author: registered.author,
        }
    }
}

/// A project: a name, and the repo its plans describe
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Project {
    /// The project's name
    pub name: String,
    /// The root of its repo's main worktree, or the directory it names outside git, or for a
    /// remote project the service's clone of it, each as the service's host sees it
    pub repo: PathBuf,
    /// The git remote it was registered by, if it was, and the commit its docs are read at
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub remote: Option<Remote>,
    /// When it was registered and by whom, where its history says, and a listing reads it
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub registered: Option<Registered>,
}

impl Project {
    /// The repo as a person would name it: a remote project's URL, else its path on the
    /// service's host
    pub fn shown_repo(&self) -> String {
        match &self.remote {
            Some(remote) => remote.url.clone(),
            None => self.repo.display().to_string(),
        }
    }
}

/// The git remote a project was registered by, and what the service last fetched of it
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Remote {
    /// The URL the service fetches from
    pub url: String,
    /// The branch it was registered by, whose docs a plan that follows no branch of its own reads
    pub branch: String,
    /// The commit the branch was at when it was last fetched, which its docs are read at
    pub commit: String,
    /// When it was last fetched, in milliseconds since the Unix epoch
    pub fetched_at: u64,
    /// Each other branch a plan follows, where it was when it was last fetched
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub branches: BTreeMap<String, Tip>,
    /// The personal access token the service fetches it with, if one was set (C159), with
    /// who set it and when but never the token itself
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub token: Option<TokenShown>,
}

/// A remote project's personal access token as the service shows it: who it is sent as, and
/// who set it when, but never the token (C159)
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TokenShown {
    /// The username git sends with it
    pub user: String,
    /// When it was set, in milliseconds since the Unix epoch
    pub set_at: u64,
    /// Who set it
    #[serde(default, skip_serializing_if = "Author::is_unknown")]
    pub set_by: Author,
}

impl Remote {
    /// The fetched commit's first seven hex digits, as git abbreviates it
    pub fn short(&self) -> &str {
        short(&self.commit)
    }

    /// The commit a branch was at when it was last fetched, if it was fetched
    ///
    /// # Arguments
    ///
    /// * `branch` - The branch, or `None` for the one the project was registered by
    ///
    /// # Examples
    ///
    /// ```
    /// use reef_api::{Remote, Tip};
    ///
    /// let mut remote = Remote {
    ///     url: "https://example.com/reef.git".to_string(),
    ///     branch: "main".to_string(),
    ///     commit: "a".repeat(40),
    ///     fetched_at: 5,
    ///     branches: Default::default(),
    ///     token: None,
    /// };
    /// remote.branches.insert("dev".to_string(), Tip { commit: "b".repeat(40), fetched_at: 6 });
    /// assert_eq!(remote.commit_of(None), Some("a".repeat(40).as_str()));
    /// assert_eq!(remote.commit_of(Some("main")), Some("a".repeat(40).as_str()));
    /// assert_eq!(remote.commit_of(Some("dev")), Some("b".repeat(40).as_str()));
    /// assert_eq!(remote.commit_of(Some("gone")), None);
    /// ```
    pub fn commit_of(&self, branch: Option<&str>) -> Option<&str> {
        match branch {
            // the branch it was registered by is kept beside the URL
            None => Some(self.commit.as_str()),
            Some(branch) if branch == self.branch => Some(self.commit.as_str()),
            // and each other branch in the map
            Some(branch) => self.branches.get(branch).map(|tip| tip.commit.as_str()),
        }
    }
}

/// A commit's first seven hex digits, as git abbreviates it
///
/// # Arguments
///
/// * `commit` - The commit's id, in hex
pub fn short(commit: &str) -> &str {
    // a commit is hex, so any byte is a char boundary
    &commit[..commit.len().min(7)]
}

/// Where a branch was when the service last fetched it
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Tip {
    /// The commit it was at
    pub commit: String,
    /// When it was fetched there, in milliseconds since the Unix epoch
    pub fetched_at: u64,
}

/// What came of registering a project
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
// one answer to one registration, never held in bulk, so boxing its project buys nothing
#[allow(clippy::large_enum_variant)]
pub enum AddedProject {
    /// It was registered, its repo located
    Added(Project),
    /// A project of that name is registered
    NameTaken,
    /// Another project is registered for that repo
    RepoTaken {
        /// The project registered for it
        project: String,
    },
}

/// What a project's removal took with it (C79)
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RemovedProject {
    /// The project's name
    pub project: String,
    /// The names of the plans it had, which went with it
    pub plans: Vec<String>,
    /// How many nodes its plans had
    pub nodes: usize,
    /// The URL a remote project was registered by, or `None` for one registered by a directory
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub remote: Option<String>,
    /// The clone of a remote project's that was deleted, as the service's host sees it, or
    /// `None` where it had none or none was deleted
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub clone: Option<PathBuf>,
}

impl RemovedProject {
    /// What went, as a reader is told: its plans and nodes, and its clone if one went
    ///
    /// # Examples
    ///
    /// ```
    /// use reef_api::RemovedProject;
    ///
    /// let removed = RemovedProject {
    ///     project: "shop".to_string(),
    ///     plans: vec!["app".to_string(), "docs".to_string()],
    ///     nodes: 1,
    ///     remote: Some("https://example.com/shop.git".to_string()),
    ///     clone: Some("/srv/reef/clones/shop.1.git".into()),
    /// };
    /// assert_eq!(removed.describe(), "2 plans (app, docs), 1 node, and its clone");
    /// ```
    pub fn describe(&self) -> String {
        // its plans by name and its nodes, then its clone
        let (plans, nodes) = plans_and_nodes(&self.plans, self.nodes);
        match &self.clone {
            Some(_) => format!("{plans}, {nodes}, and its clone"),
            None => format!("{plans} and {nodes}"),
        }
    }
}

/// A removed project's plans, by name, and how many nodes they had, each as a reader is told
///
/// # Arguments
///
/// * `plans` - The names of the plans it had
/// * `nodes` - How many nodes they had
pub(crate) fn plans_and_nodes(plans: &[String], nodes: usize) -> (String, String) {
    // none, one by name, or how many with their names
    let plans = match plans {
        [] => "no plans".to_string(),
        [plan] => format!("1 plan ({plan})"),
        plans => format!("{} plans ({})", plans.len(), plans.join(", ")),
    };
    let nodes = match nodes {
        1 => "1 node".to_string(),
        count => format!("{count} nodes"),
    };
    (plans, nodes)
}

/// What came of removing a project
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ProjectRemoved {
    /// It was removed, with everything it kept
    Removed(RemovedProject),
    /// No project has that name
    NoSuchProject,
}

/// What a plan's removal took with it (C164)
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RemovedPlan {
    /// The plan's full name
    pub plan: PlanName,
    /// How many nodes it had
    pub nodes: usize,
}

impl RemovedPlan {
    /// What went, as a reader is told: how many nodes it had
    ///
    /// # Examples
    ///
    /// ```
    /// use reef_api::RemovedPlan;
    /// use reef_model::PlanName;
    ///
    /// let removed = RemovedPlan {
    ///     plan: PlanName::new("shop", "demo").unwrap(),
    ///     nodes: 3,
    /// };
    /// assert_eq!(removed.describe(), "3 nodes");
    /// ```
    pub fn describe(&self) -> String {
        // its nodes, as a project's removal counts its plans' nodes
        let (_, nodes) = plans_and_nodes(&[], self.nodes);
        nodes
    }
}

/// What came of removing a plan (C164)
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum PlanRemoved {
    /// It was removed, with everything it kept
    Removed(RemovedPlan),
    /// A loop over every plan of its project holds one of its nodes, its own or a member's, so
    /// nothing was removed
    Held {
        /// The pane the loop is kept by
        pane: Pane,
        /// The plan's node it holds
        node: NodeName,
    },
    /// Its project lists no plan of that name
    NoSuchPlan,
}

/// One of a project's plans, as its listing names it
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlanInfo {
    /// The plan's full name
    pub name: PlanName,
    /// The revision readers load
    pub revision: u64,
    /// When it was listed and by whom, where its history says, and a listing reads it
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub registered: Option<Registered>,
    /// The branch it follows, whose docs it reads, or `None` for its project's own: the branch
    /// a remote project was registered by, or a local project's working tree
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub branch: Option<String>,
    /// The branches it followed before, the latest last
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub was: Vec<String>,
    /// The docs it names, a folder or a summary from the root of its docs, or `None` for none,
    /// so its book is its root node, then its pages (C122)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub docs: Option<String>,
}

/// One of a project's plans summed up, as the plan explorer shows it (C120)
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlanSummary {
    /// The plan as its listing names it, with who listed it
    pub plan: PlanInfo,
    /// The commit its docs are read at: its remote branch where it was last fetched, or `None`
    /// for a local project's, or a branch not fetched yet
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub commit: Option<String>,
    /// Its nodes by status, its groups left out
    #[serde(default)]
    pub nodes: NodeCounts,
    /// When it was last written and by whom, or `None` if neither a write nor its listing is kept
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub updated: Option<Updated>,
    /// The ids of its nodes done now that went done in the last 24 hours, in the plan's order
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub done_today: Vec<String>,
    /// Each of its nodes in progress, and who started its work
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub in_progress: Vec<Working>,
    /// Each live session on it
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sessions: Vec<LiveSession>,
    /// Each of its test runs building or running
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub runs: Vec<LiveRun>,
    /// Its state of work: testing, else sessions, else none
    pub state: PlanState,
    /// Whether work goes on in it now: a node in progress, a live session or a run
    pub active: bool,
}

impl PlanSummary {
    /// Sums up a plan, its state and whether it is active told from its work
    ///
    /// # Arguments
    ///
    /// * `plan` - The plan as its listing names it
    /// * `commit` - The commit its docs are read at, if it is fetched
    /// * `nodes` - Its nodes by status
    /// * `updated` - When it was last written and by whom
    /// * `done_today` - Its nodes done now that went done in the last 24 hours
    /// * `in_progress` - Its nodes in progress, and who started each
    /// * `sessions` - Its live sessions
    /// * `runs` - Its test runs building or running
    ///
    /// # Examples
    ///
    /// ```
    /// use reef_api::{NodeCounts, PlanInfo, PlanState, PlanSummary};
    /// use reef_model::PlanName;
    ///
    /// let plan = PlanInfo {
    ///     name: PlanName::new("reef", "central").unwrap(),
    ///     revision: 1,
    ///     registered: None,
    ///     branch: None,
    ///     was: Vec::new(),
    ///     docs: None,
    /// };
    /// let quiet = PlanSummary::new(plan, None, NodeCounts::default(), None, vec![], vec![], vec![], vec![]);
    /// assert_eq!(quiet.state, PlanState::NoSessions);
    /// assert!(!quiet.active);
    /// ```
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        plan: PlanInfo,
        commit: Option<String>,
        nodes: NodeCounts,
        updated: Option<Updated>,
        done_today: Vec<String>,
        in_progress: Vec<Working>,
        sessions: Vec<LiveSession>,
        runs: Vec<LiveRun>,
    ) -> Self {
        // testing wins over sessions, and either, or a node in progress, is work going on
        let state = PlanState::of(!runs.is_empty(), !sessions.is_empty());
        let active = !in_progress.is_empty() || !sessions.is_empty() || !runs.is_empty();
        PlanSummary {
            plan,
            commit,
            nodes,
            updated,
            done_today,
            in_progress,
            sessions,
            runs,
            state,
            active,
        }
    }
}

/// How many of a plan's nodes stand at each status, its groups left out, since a group's status
/// is what its members add up to
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct NodeCounts {
    /// Not started
    #[serde(default)]
    pub todo: usize,
    /// Being worked on
    #[serde(default)]
    pub in_progress: usize,
    /// Finished
    #[serde(default)]
    pub done: usize,
    /// Stuck
    #[serde(default)]
    pub blocked: usize,
}

impl NodeCounts {
    /// How many nodes it counts
    pub fn total(&self) -> usize {
        self.todo + self.in_progress + self.done + self.blocked
    }
}

/// A node in progress, and who started its work
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Working {
    /// The node's id
    pub node: String,
    /// Who started its work record, unknown for a node set in progress with none started
    #[serde(default, skip_serializing_if = "Author::is_unknown")]
    pub started_by: Author,
    /// When its work record started, in milliseconds since the epoch, if it has one
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub started_at: Option<u64>,
}

/// A live session on a plan: who attached it and its loop's node
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LiveSession {
    /// The session's id
    pub id: String,
    /// Who attached it
    #[serde(default, skip_serializing_if = "Author::is_unknown")]
    pub attached_by: Author,
    /// The node its loop holds, if it holds one
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub node: Option<String>,
    /// Where it stands
    pub state: SessionState,
}

/// A test run on a plan, building or running
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LiveRun {
    /// The run's id
    pub id: String,
    /// The node its checkout is on, if one
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub node: Option<String>,
    /// Where it stands
    pub state: RunState,
    /// Who started it
    #[serde(default, skip_serializing_if = "Author::is_unknown")]
    pub started_by: Author,
}

/// A plan's state of work, one of three
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum PlanState {
    /// A test run on it builds or runs
    Testing,
    /// A session on it is live, and no run is
    Sessions,
    /// Neither
    NoSessions,
}

impl PlanState {
    /// The state a plan reads: testing while a run builds or runs, else sessions while one is
    /// live, else none
    ///
    /// # Arguments
    ///
    /// * `testing` - Whether a run on it builds or runs
    /// * `sessions` - Whether a session on it is live
    ///
    /// # Examples
    ///
    /// ```
    /// use reef_api::PlanState;
    ///
    /// assert_eq!(PlanState::of(true, true), PlanState::Testing);
    /// assert_eq!(PlanState::of(false, true), PlanState::Sessions);
    /// assert_eq!(PlanState::of(false, false), PlanState::NoSessions);
    /// ```
    pub fn of(testing: bool, sessions: bool) -> PlanState {
        match (testing, sessions) {
            (true, _) => PlanState::Testing,
            (false, true) => PlanState::Sessions,
            (false, false) => PlanState::NoSessions,
        }
    }

    /// The state as a person reads it
    pub fn describe(self) -> &'static str {
        match self {
            PlanState::Testing => "testing",
            PlanState::Sessions => "sessions",
            PlanState::NoSessions => "no sessions",
        }
    }
}

/// A request to register a project, for a repo on the service's host or by its git URL
///
/// It names one of `repo` and `remote`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NewProject {
    /// The project's name
    pub name: String,
    /// A directory in the repo its plans describe, as the service's host sees it
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub repo: Option<PathBuf>,
    /// The git remote its plans describe, which the service clones and fetches
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub remote: Option<NewRemote>,
}

impl NewProject {
    /// A request to register a project for the repo that holds a directory
    ///
    /// # Arguments
    ///
    /// * `name` - The project's name
    /// * `repo` - A directory in its repo, as the service's host sees it
    pub fn dir<N: Into<String>, P: Into<PathBuf>>(name: N, repo: P) -> NewProject {
        NewProject {
            name: name.into(),
            repo: Some(repo.into()),
            remote: None,
        }
    }

    /// A request to register a project by its git URL
    ///
    /// # Arguments
    ///
    /// * `name` - The project's name
    /// * `url` - The URL the service clones and fetches
    /// * `branch` - The branch whose docs it reads, or `None` for the remote's default
    pub fn remote<N: Into<String>, U: Into<String>>(
        name: N,
        url: U,
        branch: Option<String>,
    ) -> NewProject {
        NewProject {
            name: name.into(),
            repo: None,
            remote: Some(NewRemote {
                url: url.into(),
                branch,
                token: None,
            }),
        }
    }

    /// The same request, its remote fetched with a personal access token (C159)
    ///
    /// A request for a repo on the service's host has no remote to fetch, so it is left as it
    /// is.
    ///
    /// # Arguments
    ///
    /// * `token` - The token, and the username to send it as
    ///
    /// # Examples
    ///
    /// ```
    /// use reef_api::{NewProject, NewToken};
    ///
    /// let new = NewProject::remote("shop", "https://example.com/shop.git", None)
    ///     .token(NewToken::new("glpat-secret", None));
    /// assert!(new.remote.unwrap().token.is_some());
    /// ```
    pub fn token(mut self, token: NewToken) -> NewProject {
        // only a remote is fetched with one
        if let Some(remote) = &mut self.remote {
            remote.token = Some(token);
        }
        self
    }
}

/// The git remote a new project is registered by
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NewRemote {
    /// The URL the service clones and fetches, which carries no password
    pub url: String,
    /// The branch whose docs it reads, or `None` for the remote's default
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub branch: Option<String>,
    /// The personal access token to fetch it with, if it is private (C159)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub token: Option<NewToken>,
}

/// A personal access token for a remote project, and the username git sends it as (C159)
///
/// Its `Debug` leaves the token out, so a request logged by its fields never shows it.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NewToken {
    /// The token, as its forge issued it
    pub token: String,
    /// The username to send it as, or `None` for the default, which GitHub and GitLab accept
    /// with a personal access token; a GitLab deploy token needs its own
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub user: Option<String>,
}

impl NewToken {
    /// A token to send as a username, or as the default one
    ///
    /// # Arguments
    ///
    /// * `token` - The token, as its forge issued it
    /// * `user` - The username to send it as, or `None` for the default
    pub fn new<T: Into<String>>(token: T, user: Option<String>) -> NewToken {
        NewToken {
            token: token.into(),
            user,
        }
    }
}

impl std::fmt::Debug for NewToken {
    /// Shows the request with its token left out
    ///
    /// # Arguments
    ///
    /// * `f` - The formatter to write to
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("NewToken")
            .field("token", &"…")
            .field("user", &self.user)
            .finish()
    }
}

/// What came of setting or removing a remote project's personal access token (C159)
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum TokenSet {
    /// The token reached the repo and is kept, so every fetch from now on sends it
    Set {
        /// Whether it replaced a token set before
        replaced: bool,
    },
    /// The token was removed, so the service fetches the repo as its own account again
    Removed {
        /// Whether the project had one to remove
        was_set: bool,
    },
    /// It is a local project, which is never fetched, so it has no token
    Local,
}

/// What came of fetching a project's remote
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Fetched {
    /// The branch it was registered by moved, and its docs are now read at the new commit
    Moved {
        /// The commit its docs were read at before
        from: String,
        /// The commit they are read at now
        to: String,
        /// What came of fetching each other branch a plan follows
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        branches: Vec<BranchFetched>,
    },
    /// The branch it was registered by is where it was
    Unchanged {
        /// The commit its docs are read at
        commit: String,
        /// What came of fetching each other branch a plan follows
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        branches: Vec<BranchFetched>,
    },
    /// It is a local project, whose docs are its working tree as it stands, so nothing is fetched
    Local,
}

impl Fetched {
    /// What came of fetching each branch past the one the project was registered by
    pub fn branches(&self) -> &[BranchFetched] {
        match self {
            Fetched::Moved { branches, .. } | Fetched::Unchanged { branches, .. } => branches,
            Fetched::Local => &[],
        }
    }
}

/// What came of making or removing a remote project's push secret, which its forge's push
/// webhook signs each delivery with (C78)
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum PushSecret {
    /// A new secret was made, and every delivery is checked against it from now on
    Made {
        /// The secret, which is shown this once
        secret: String,
        /// The path of the project's push webhook, under the service's address
        path: String,
        /// Whether it replaced a secret made before, which no delivery signs with any more
        replaced: bool,
    },
    /// The secret was removed, so every delivery is refused
    Removed {
        /// Whether the project had one to remove
        was_set: bool,
    },
    /// It is a local project, which is never fetched, so it has no push webhook
    Local,
}

/// What came of fetching one branch a plan follows, past the one its project was registered by
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "fetched", rename_all = "kebab-case")]
pub enum BranchFetched {
    /// It moved, or was fetched for the first time, and its plans' docs are read at its new commit
    Moved {
        /// The branch
        branch: String,
        /// The commit it was at before, or `None` for a branch fetched for the first time
        #[serde(default, skip_serializing_if = "Option::is_none")]
        from: Option<String>,
        /// The commit it is at now
        to: String,
    },
    /// It is where it was
    Unchanged {
        /// The branch
        branch: String,
        /// The commit it is at
        commit: String,
    },
    /// It couldn't be fetched, such as one deleted from the remote, so its plans read their docs
    /// where it was last fetched
    Failed {
        /// The branch
        branch: String,
        /// Why
        error: String,
    },
}

/// A request to list a plan in a project
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NewPlan {
    /// The plan's name within its project
    pub name: String,
}

impl NewPlan {
    /// A request to list a plan
    ///
    /// # Arguments
    ///
    /// * `name` - The plan's name within its project
    pub fn new<N: Into<String>>(name: N) -> NewPlan {
        NewPlan { name: name.into() }
    }
}

/// A request to set the branch a plan follows, or to drop it so the plan follows its project's
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlanBranch {
    /// The branch to follow, without `refs/heads/`, or `None` for the project's own
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub branch: Option<String>,
}

/// What came of setting the branch a plan follows
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Branched {
    /// The plan follows the branch now, its docs read there
    Applied {
        /// The plan as its listing names it now
        plan: PlanInfo,
        /// Whether that changed what it followed; a plan set to the branch it follows already
        /// is left as it is
        changed: bool,
        /// What a change onto the project's own branch promoted and listed, or `None` for any
        /// other change (C174)
        #[serde(default, skip_serializing_if = "Option::is_none")]
        promotion: Option<crate::Promotion>,
    },
    /// The repo has no such branch, or the remote couldn't be fetched for it, so nothing changed
    NoBranch {
        /// The branch asked for
        branch: String,
        /// Why it can't be followed
        reason: String,
    },
    /// The plan's docs at the branch would add problems, so nothing changed
    Refused(Vec<Diagnostic>),
}

/// A request to name a plan's docs, or to clear them so its book is its root node, then its
/// pages (C122)
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlanDocs {
    /// The folder or summary to read, from the root of the plan's docs: a path ending `.md` is
    /// a summary and any other a folder. `None` names none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub docs: Option<String>,
}

/// What came of naming a plan's docs
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum DocsNamed {
    /// The plan reads its docs there now
    Applied {
        /// The plan as its listing names it now
        plan: PlanInfo,
        /// Whether that changed what it names; a plan set to the docs it names already is left
        /// as it is
        changed: bool,
    },
    /// The docs aren't there, or reading them would add problems, so nothing changed
    Refused(Vec<Diagnostic>),
}

/// What came of listing a plan
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct AddedPlan {
    /// Whether it was added; a plan already listed is left as it is
    pub added: bool,
}

#[cfg(test)]
mod tests {
    use super::{
        AddedProject, BranchFetched, Branched, DocsNamed, Fetched, LiveRun, LiveSession,
        NewProject, NewToken, NodeCounts, PlanBranch, PlanDocs, PlanInfo, PlanState, PlanSummary,
        Project, PushSecret, Remote, Tip, TokenSet, TokenShown, Updated, Working,
    };
    use crate::session::SessionState;
    use crate::test_run::RunState;
    use crate::user::Author;
    use reef_model::Diagnostic;
    use reef_model::PlanName;
    use serde_json::json;

    /// Each answer to a registration is pinned, since clients match on it
    #[test]
    fn added_project_is_externally_tagged_in_kebab_case() {
        // a project registered names where its repo was found
        let added = AddedProject::Added(Project {
            registered: None,
            name: "reef".to_string(),
            repo: "/src/reef".into(),
            remote: None,
        });
        assert_eq!(
            serde_json::to_value(&added).unwrap(),
            json!({"added": {"name": "reef", "repo": "/src/reef"}})
        );
        // a taken name is a bare tag, and a taken repo names its project
        assert_eq!(
            serde_json::to_value(AddedProject::NameTaken).unwrap(),
            json!("name-taken")
        );
        let taken = AddedProject::RepoTaken {
            project: "other".to_string(),
        };
        assert_eq!(
            serde_json::to_value(&taken).unwrap(),
            json!({"repo-taken": {"project": "other"}})
        );
    }

    /// A plan's full name is one string, as everywhere else reef names a plan
    #[test]
    fn plan_info_names_its_plan_in_full() {
        // a plan and the revision readers load
        let info = PlanInfo {
            registered: None,
            name: PlanName::new("reef", "central").unwrap(),
            revision: 3,
            branch: None,
            was: Vec::new(),
            docs: None,
        };
        let value = serde_json::to_value(&info).unwrap();
        assert_eq!(value, json!({"name": "reef/central", "revision": 3}));
        // and it reads back as itself
        assert_eq!(serde_json::from_value::<PlanInfo>(value).unwrap(), info);
        // a plan that follows a branch names it
        let follows = PlanInfo {
            branch: Some("dev".to_string()),
            ..info
        };
        let value = serde_json::to_value(&follows).unwrap();
        assert_eq!(
            value,
            json!({"name": "reef/central", "revision": 3, "branch": "dev"})
        );
        assert_eq!(serde_json::from_value::<PlanInfo>(value).unwrap(), follows);
    }

    /// A request to set a plan's branch names it, or leaves it out to follow the project's, and
    /// each answer is pinned, since clients match on it
    #[test]
    fn plan_branch_names_its_branch_or_none() {
        // a branch named, and none
        let set = PlanBranch {
            branch: Some("dev".to_string()),
        };
        assert_eq!(
            serde_json::to_value(&set).unwrap(),
            json!({"branch": "dev"})
        );
        let clear = PlanBranch { branch: None };
        assert_eq!(serde_json::to_value(&clear).unwrap(), json!({}));
        assert_eq!(
            serde_json::from_value::<PlanBranch>(json!({})).unwrap(),
            clear
        );
        // a branch the repo hasn't names it and why
        let missing = Branched::NoBranch {
            branch: "gone".to_string(),
            reason: "no such branch".to_string(),
        };
        assert_eq!(
            serde_json::to_value(&missing).unwrap(),
            json!({"no-branch": {"branch": "gone", "reason": "no such branch"}})
        );
    }

    /// A request to name a plan's docs names them, or leaves them out to clear them, and each
    /// answer is pinned, since clients match on it
    #[test]
    fn plan_docs_names_its_docs_or_none() {
        // check a folder to name serializes as its path
        let set = PlanDocs {
            docs: Some("docs/".to_string()),
        };
        assert_eq!(
            serde_json::to_value(&set).unwrap(),
            json!({"docs": "docs/"})
        );
        // check clearing the docs leaves `docs` out and reads back as itself
        let clear = PlanDocs { docs: None };
        assert_eq!(serde_json::to_value(&clear).unwrap(), json!({}));
        assert_eq!(
            serde_json::from_value::<PlanDocs>(json!({})).unwrap(),
            clear
        );
        // check a plan's listing names the docs it reads once they are applied
        let plan = PlanInfo {
            name: PlanName::new("reef", "central").unwrap(),
            revision: 1,
            registered: None,
            branch: None,
            was: Vec::new(),
            docs: Some("docs".to_string()),
        };
        let applied = DocsNamed::Applied {
            plan,
            changed: true,
        };
        assert_eq!(
            serde_json::to_value(&applied).unwrap(),
            json!({"applied": {"plan": {"name": "reef/central", "revision": 1, "docs": "docs"}, "changed": true}})
        );
        // check a refusal lists check's problems and reads back as itself
        let refused = DocsNamed::Refused(vec![Diagnostic {
            source: "reef/central".to_string(),
            line: None,
            message: "the plan's docs: `gone` isn't there".to_string(),
        }]);
        let value = serde_json::to_value(&refused).unwrap();
        assert_eq!(
            value["refused"][0]["message"],
            json!("the plan's docs: `gone` isn't there")
        );
        assert_eq!(serde_json::from_value::<DocsNamed>(value).unwrap(), refused);
    }

    /// A remote project names its URL, branch and commit, and a local one's JSON is as it was
    #[test]
    fn a_remote_project_names_its_url_branch_and_commit() {
        // a project registered by its URL, and the commit its docs are read at
        let project = Project {
            registered: None,
            name: "reef".to_string(),
            repo: "/data/clones/reef.1.git".into(),
            remote: Some(Remote {
                url: "https://example.com/reef.git".to_string(),
                branch: "main".to_string(),
                commit: "0123456789abcdef0123456789abcdef01234567".to_string(),
                fetched_at: 5,
                branches: Default::default(),
                token: None,
            }),
        };
        let value = serde_json::to_value(&project).unwrap();
        assert_eq!(value["remote"]["url"], "https://example.com/reef.git");
        assert_eq!(value["remote"]["branch"], "main");
        // a remote with no other branch leaves the key out, so it reads as it was written before
        assert!(value["remote"].get("branches").is_none());
        assert_eq!(serde_json::from_value::<Project>(value).unwrap(), project);
        assert_eq!(project.remote.as_ref().unwrap().short(), "0123456");
        assert_eq!(project.shown_repo(), "https://example.com/reef.git");
        // a local project leaves the key out, and one written before remotes reads back as local
        let local = json!({"name": "reef", "repo": "/src/reef"});
        let read: Project = serde_json::from_value(local.clone()).unwrap();
        assert_eq!(read.remote, None);
        assert_eq!(read.shown_repo(), "/src/reef");
        assert_eq!(serde_json::to_value(&read).unwrap(), local);
        // a request names one of a directory and a remote, leaving the other out
        let dir = serde_json::to_value(NewProject::dir("reef", "/src/reef")).unwrap();
        assert_eq!(dir, json!({"name": "reef", "repo": "/src/reef"}));
        let remote = NewProject::remote("reef", "https://example.com/reef.git", None);
        assert_eq!(
            serde_json::to_value(&remote).unwrap(),
            json!({"name": "reef", "remote": {"url": "https://example.com/reef.git"}})
        );
    }

    /// Each answer to a fetch is pinned, since clients match on it
    #[test]
    fn fetched_is_externally_tagged_in_kebab_case() {
        // a branch that moved names both commits
        let moved = Fetched::Moved {
            from: "a".to_string(),
            to: "b".to_string(),
            branches: Vec::new(),
        };
        assert_eq!(
            serde_json::to_value(&moved).unwrap(),
            json!({"moved": {"from": "a", "to": "b"}})
        );
        // one that didn't names where it is, and a local project is a bare tag
        let unchanged = Fetched::Unchanged {
            commit: "a".to_string(),
            branches: Vec::new(),
        };
        assert_eq!(
            serde_json::to_value(&unchanged).unwrap(),
            json!({"unchanged": {"commit": "a"}})
        );
        // each other branch a plan follows says what came of its own fetch
        let others = Fetched::Unchanged {
            commit: "a".to_string(),
            branches: vec![
                BranchFetched::Moved {
                    branch: "dev".to_string(),
                    from: None,
                    to: "c".to_string(),
                },
                BranchFetched::Failed {
                    branch: "gone".to_string(),
                    error: "no such ref".to_string(),
                },
            ],
        };
        let value = serde_json::to_value(&others).unwrap();
        assert_eq!(
            value,
            json!({"unchanged": {"commit": "a", "branches": [
                {"fetched": "moved", "branch": "dev", "to": "c"},
                {"fetched": "failed", "branch": "gone", "error": "no such ref"},
            ]}})
        );
        assert_eq!(serde_json::from_value::<Fetched>(value).unwrap(), others);
        assert_eq!(others.branches().len(), 2);
        // and a tip is a commit and when it was fetched
        let tip = Tip {
            commit: "c".to_string(),
            fetched_at: 9,
        };
        assert_eq!(
            serde_json::to_value(&tip).unwrap(),
            json!({"commit": "c", "fetched_at": 9})
        );
        assert_eq!(
            serde_json::to_value(Fetched::Local).unwrap(),
            json!("local")
        );
    }

    /// Each answer about a push secret is pinned, since the CLI matches on it
    #[test]
    fn push_secret_is_externally_tagged_in_kebab_case() {
        // a secret made says it, its webhook's path and whether one was replaced
        let made = PushSecret::Made {
            secret: "s".to_string(),
            path: "/api/v1/projects/reef/push".to_string(),
            replaced: true,
        };
        let value = serde_json::to_value(&made).unwrap();
        assert_eq!(
            value,
            json!({"made": {"secret": "s", "path": "/api/v1/projects/reef/push", "replaced": true}})
        );
        assert_eq!(serde_json::from_value::<PushSecret>(value).unwrap(), made);
        // one removed says whether there was one, and a local project is a bare tag
        assert_eq!(
            serde_json::to_value(PushSecret::Removed { was_set: false }).unwrap(),
            json!({"removed": {"was_set": false}})
        );
        assert_eq!(
            serde_json::to_value(PushSecret::Local).unwrap(),
            json!("local")
        );
    }

    /// Each answer about a token is pinned, a request's token never shows in its `Debug`, and
    /// a remote shows who set its token but never the token (C159)
    #[test]
    fn a_token_is_externally_tagged_and_never_shown() {
        // a token set says whether it replaced one
        let set = TokenSet::Set { replaced: true };
        let value = serde_json::to_value(&set).unwrap();
        assert_eq!(value, json!({"set": {"replaced": true}}));
        assert_eq!(serde_json::from_value::<TokenSet>(value).unwrap(), set);
        // one removed says whether there was one, and a local project is a bare tag
        assert_eq!(
            serde_json::to_value(TokenSet::Removed { was_set: true }).unwrap(),
            json!({"removed": {"was_set": true}})
        );
        assert_eq!(
            serde_json::to_value(TokenSet::Local).unwrap(),
            json!("local")
        );
        // a request carries its token on the wire, and its user only when one is named
        let new = NewProject::remote("shop", "https://example.com/shop.git", None)
            .token(NewToken::new("glpat-hunter2", None));
        assert_eq!(
            serde_json::to_value(&new).unwrap(),
            json!({"name": "shop", "remote": {
                "url": "https://example.com/shop.git",
                "token": {"token": "glpat-hunter2"},
            }})
        );
        // but never in its Debug, however deep
        let shown = format!("{new:?}");
        assert!(!shown.contains("hunter2"), "{shown}");
        assert!(shown.contains("NewToken"), "{shown}");
        // a project on the host has no remote for a token to go with
        let dir = NewProject::dir("shop", "/src/shop").token(NewToken::new("t", None));
        assert_eq!(dir.remote, None);
        // a remote shows who set its token, and reads back without one as it was written before
        let ada = Author {
            user: Some("ada".to_string()),
            since: Some(3),
            ..Author::default()
        };
        let remote = Remote {
            url: "https://example.com/shop.git".to_string(),
            branch: "main".to_string(),
            commit: "a".repeat(40),
            fetched_at: 5,
            branches: Default::default(),
            token: Some(TokenShown {
                user: "x-access-token".to_string(),
                set_at: 7,
                set_by: ada,
            }),
        };
        let mut value = serde_json::to_value(&remote).unwrap();
        assert_eq!(value["token"]["user"], "x-access-token");
        assert_eq!(value["token"]["set_at"], 7);
        assert_eq!(value["token"]["set_by"]["user"], "ada");
        assert_eq!(
            serde_json::from_value::<Remote>(value.clone()).unwrap(),
            remote
        );
        value.as_object_mut().unwrap().remove("token");
        assert_eq!(serde_json::from_value::<Remote>(value).unwrap().token, None);
    }

    /// A plan's summary is pinned, its state and whether it is active told from its work
    #[test]
    fn a_plan_summary_tells_its_state_from_its_work() {
        // a plan and who wrote it
        let plan = PlanInfo {
            registered: None,
            name: PlanName::new("reef", "central").unwrap(),
            revision: 3,
            branch: None,
            was: Vec::new(),
            docs: None,
        };
        let ada = Author {
            user: Some("ada".to_string()),
            since: Some(1),
            ..Author::default()
        };
        let counts = NodeCounts {
            todo: 2,
            in_progress: 1,
            done: 4,
            blocked: 0,
        };
        // with only a node in progress it is active, with no sessions
        let working = vec![Working {
            node: "C2".to_string(),
            started_by: ada.clone(),
            started_at: Some(5),
        }];
        let updated = Some(Updated {
            at: 9,
            author: ada.clone(),
        });
        let quiet = PlanSummary::new(
            plan.clone(),
            None,
            counts,
            updated.clone(),
            vec!["C1".to_string()],
            working.clone(),
            Vec::new(),
            Vec::new(),
        );
        assert_eq!((quiet.state, quiet.active), (PlanState::NoSessions, true));
        assert_eq!(quiet.nodes.total(), 7);
        assert_eq!(
            serde_json::to_value(&quiet).unwrap(),
            json!({
                "plan": {"name": "reef/central", "revision": 3},
                "nodes": {"todo": 2, "in_progress": 1, "done": 4, "blocked": 0},
                "updated": {"at": 9, "author": {"user": "ada", "since": 1}},
                "done_today": ["C1"],
                "in_progress": [{"node": "C2", "started_by": {"user": "ada", "since": 1}, "started_at": 5}],
                "state": "no-sessions",
                "active": true,
            })
        );
        // a live session makes it sessions, and a run beside it testing
        let session = LiveSession {
            id: "s1".to_string(),
            attached_by: ada.clone(),
            node: Some("C2".to_string()),
            state: SessionState::Working,
        };
        let run = LiveRun {
            id: "r1".to_string(),
            node: None,
            state: RunState::Running,
            started_by: ada,
        };
        let sessions = PlanSummary::new(
            plan.clone(),
            None,
            counts,
            None,
            Vec::new(),
            Vec::new(),
            vec![session.clone()],
            Vec::new(),
        );
        assert_eq!(
            (sessions.state, sessions.active),
            (PlanState::Sessions, true)
        );
        let testing = PlanSummary::new(
            plan.clone(),
            Some("a".repeat(40)),
            counts,
            None,
            Vec::new(),
            Vec::new(),
            vec![session],
            vec![run],
        );
        assert_eq!((testing.state, testing.active), (PlanState::Testing, true));
        // and it reads back as itself
        let value = serde_json::to_value(&testing).unwrap();
        assert_eq!(value["state"], json!("testing"));
        assert_eq!(
            serde_json::from_value::<PlanSummary>(value).unwrap(),
            testing
        );
        // with none of those it is idle
        let idle = PlanSummary::new(
            plan,
            None,
            NodeCounts::default(),
            updated,
            Vec::new(),
            Vec::new(),
            Vec::new(),
            Vec::new(),
        );
        assert_eq!((idle.state, idle.active), (PlanState::NoSessions, false));
    }
}
