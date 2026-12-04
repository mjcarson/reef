//! What a store needs of the rows under it: reads by key, and writes that hold a condition
//!
//! A [`Store`](crate::Store) keeps the logic: the locks, versions, revisions and full-key checks.
//! A backend only reads and writes rows the way shoal does, so the store's logic runs the same
//! over shoal and over [`MemoryBackend`](crate::MemoryBackend), its in-memory twin, which builds
//! on stable. One test suite runs against both, so shoal is the twin's oracle.

use reef_model::PlanName;
use std::future::Future;

use crate::schema::{
    ActivityRow, AttachmentRow, CodeBlobKey, CodeBlobRow, CodeBranchRow, CodeCommitEdgesKey,
    CodeCommitEdgesRow, CodeCommitKey, CodeCommitRow, CodeCoverageKey, CodeCoverageRow,
    CodeEdgesKey, CodeEdgesRow, CodeReachKey, CodeReachRow, CommentRow, DecisionRow, EditRow,
    EveryonePreferencesRow, LoopRow, NodeKey, NodeRow, NoteRow, PageKey, PageRow, PlanBranchRow,
    PlanDocsRow, PlanRow, ProjectRow, PromotionRow, QueueRow, RemoteRow, RevisionFileRow,
    RevisionRow, TestCommandRow, TestResultRow, TestRunRow, TieRow, TokenRow, UserRow, VectorRow,
    WorkRow,
};

/// Why a conditional write was refused, kept in `reef-api` since a stale put's answer names it
pub use reef_api::Refusal;

/// What came of a conditional write
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Written {
    /// It was written
    Applied,
    /// Its condition did not hold, so nothing was written
    Refused(Refusal),
}

/// The condition a write holds
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Expect {
    /// No row is stored under its key
    Absent,
    /// A row is stored under its key, at this version
    Version(u64),
}

/// The full key of a row to delete: one of a node's own, which a node moved to another plan
/// leaves behind, one a store lets go of past what it keeps, or any of a removed project's (C79)
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RowKey {
    /// A node's work record
    Work {
        /// The project
        project: String,
        /// The node's name within its project, `plan/id`
        node: String,
    },
    /// One of a node's captured revisions
    Revision {
        /// The project
        project: String,
        /// The node's name within its project, `plan/id`
        node: String,
        /// The revision's number, padded as the row's sort key is
        revision: String,
    },
    /// One file of a node's captured revision
    RevisionFile {
        /// The project
        project: String,
        /// The node's name within its project, `plan/id`
        node: String,
        /// The revision's number
        revision: u64,
        /// The file's path
        path: String,
    },
    /// One comment of a plan's
    Comment {
        /// The project
        project: String,
        /// The plan's name within its project
        plan: String,
        /// The comment's number, padded as the row's sort key is
        number: String,
    },
    /// One of a node's decisions
    Decision {
        /// The project
        project: String,
        /// The node's name within its project, `plan/id`
        node: String,
        /// The decision's number, padded as the row's sort key is
        number: String,
    },
    /// One of a node's attachments, its row alone: the object it names is left where it is
    Attachment {
        /// The project
        project: String,
        /// The node's name within its project, `plan/id`
        node: String,
        /// The attachment's name
        name: String,
    },
    /// One of a node's test runs that ended
    TestRun {
        /// The project
        project: String,
        /// The node's name within its project, `plan/id`
        node: String,
        /// The run's id
        run: String,
    },
    /// A project's last finished run of a command
    TestCommand {
        /// The project
        project: String,
        /// The command as a JSON array, as the row's sort key is
        command: String,
    },
    /// One of a node's tests' last results
    TestResult {
        /// The project
        project: String,
        /// The node's name within its project, `plan/id`
        node: String,
        /// The result's sort key
        key: String,
    },
    /// One edit kept in a subject's history
    Edit {
        /// The project
        project: String,
        /// What was edited, such as `node/<plan>/<id>` or `queue`
        subject: String,
        /// The edit's sort key
        key: String,
    },
    /// One entry of a plan's activity
    Activity {
        /// The project
        project: String,
        /// The plan's name within its project
        plan: String,
        /// The entry's sort key
        key: String,
    },
    /// The branch a plan follows
    PlanBranch {
        /// The project
        project: String,
        /// The plan's name within its project
        plan: String,
    },
    /// The preferences set for everyone working a project's every plan, or one plan of it
    EveryonePreferences {
        /// The project
        project: String,
        /// The plan's name within its project, or [`EVERY_PLAN`](crate::schema::EVERY_PLAN)
        plan: String,
    },
    /// One of a plan's notes (C167)
    Note {
        /// The project
        project: String,
        /// The plan's name within its project
        plan: String,
        /// The note's name
        name: String,
    },
    /// One of a plan's items as its promotion keeps it, or one of a project's register entries
    /// (C174)
    Promotion {
        /// The project
        project: String,
        /// The plan's name within its project, or [`EVERY_PLAN`](crate::schema::EVERY_PLAN)
        plan: String,
        /// The item's link, or the entry's `<plan>/<ID>`
        key: String,
    },
    /// One document's vectors (C178)
    Vector {
        /// The project, or `""` for a user's own
        project: String,
        /// The plan's name, `""` for the project's own, or the user's name
        scope: String,
        /// Which of the scope's partitions it is in
        shard: u64,
        /// The document's link
        link: String,
    },
    /// One blob of a project's code, at one walker's version (C186)
    CodeBlob {
        /// The project
        project: String,
        /// Which of the project's partitions it is in
        shard: u64,
        /// `<blob>/<version>`
        key: String,
    },
    /// One commit of a project's code (C186)
    CodeCommit {
        /// The project
        project: String,
        /// Which of the project's partitions it is in
        shard: u64,
        /// The commit's id
        sha: String,
    },
    /// The newest commit ingested on one of a project's branches (C186)
    CodeBranch {
        /// The project
        project: String,
        /// The branch
        branch: String,
    },
    /// One edge set of a project's code, at one resolver's version (C192)
    CodeEdges {
        /// The project
        project: String,
        /// Which of the project's partitions it is in
        shard: u64,
        /// `<id>/<version>`
        key: String,
    },
    /// One commit's edges of a project's code (C192)
    CodeCommitEdges {
        /// The project
        project: String,
        /// Which of the project's partitions it is in
        shard: u64,
        /// The commit's id
        sha: String,
    },
    /// One row of a commit's tests' reach: the commit's own or one test fn's (C195)
    CodeReach {
        /// The project
        project: String,
        /// `<sha>` or `<sha>\n<file>\n<name>`
        key: String,
    },
    /// One row of a commit's coverage map: the commit's own or one test's (C196)
    CodeCoverage {
        /// The project
        project: String,
        /// `<sha>` or `<sha>\n<binary>\n<test>`
        key: String,
    },
    /// One section's ties, of a plan's page or repo doc or a project's own page (C187)
    Tie {
        /// The project
        project: String,
        /// The plan, or `""` for a project's own page
        plan: String,
        /// `<home>\n<path>\n<anchor>`
        key: String,
    },
    /// The docs a plan names
    PlanDocs {
        /// The project
        project: String,
        /// The plan's name within its project
        plan: String,
    },
    /// A plan's listing, the row that names its revisions
    Plan {
        /// The project
        project: String,
        /// The plan's name within its project
        name: String,
    },
    /// The git remote a project was registered by, in the one partition every remote shares
    Remote {
        /// The project's name
        project: String,
    },
    /// A project's listing, in the one partition every project shares
    Project {
        /// The project's name
        name: String,
    },
}

/// The revisions a plan's row names that change in one write; `None` leaves one as it is
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Pointers {
    /// The revision readers load
    pub current: Option<u64>,
    /// A revision being written and not yet current, or 0
    pub pending: Option<u64>,
    /// A revision replaced and not yet pruned, or 0
    pub retired: Option<u64>,
    /// The revision of the plan's pages readers load
    pub pages_current: Option<u64>,
    /// A revision of pages replaced and not yet pruned, or 0
    pub pages_retired: Option<u64>,
}

/// The key of one revision of a plan: the partition its nodes sit in, and the one its pages do
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct RevisionKey {
    /// The project the plan belongs to
    pub project: String,
    /// The plan's name within its project
    pub plan: String,
    /// The revision
    pub revision: u64,
}

impl RevisionKey {
    /// The key of one revision of a plan
    ///
    /// # Arguments
    ///
    /// * `plan` - The plan's full name
    /// * `revision` - The revision
    pub fn new(plan: &PlanName, revision: u64) -> RevisionKey {
        RevisionKey {
            project: plan.project.clone(),
            plan: plan.plan.clone(),
            revision,
        }
    }

    /// Whether a node row is part of this revision
    ///
    /// # Arguments
    ///
    /// * `row` - The row to check
    pub fn holds(&self, row: &NodeRow) -> bool {
        row.project == self.project && row.plan == self.plan && row.revision == self.revision
    }

    /// Whether a node's key is part of this revision
    ///
    /// # Arguments
    ///
    /// * `key` - The key to check
    pub fn holds_key(&self, key: &NodeKey) -> bool {
        key.project == self.project && key.plan == self.plan && key.revision == self.revision
    }

    /// Whether a page row is part of this revision
    ///
    /// # Arguments
    ///
    /// * `row` - The row to check
    pub fn holds_page(&self, row: &PageRow) -> bool {
        row.project == self.project && row.plan == self.plan && row.revision == self.revision
    }

    /// Whether a page's key is part of this revision
    ///
    /// # Arguments
    ///
    /// * `key` - The key to check
    pub fn holds_page_key(&self, key: &PageKey) -> bool {
        key.project == self.project && key.plan == self.plan && key.revision == self.revision
    }
}

/// Reads and writes reef's rows the way shoal does
///
/// Reads return what is stored under a key's partition, unchecked: a partition key whose hash
/// collides with another's can hold the other's rows, so the store checks every row against
/// the full key it asked for. A read of a partition that holds nothing is empty, never an error.
pub trait Backend: Send + Sync {
    /// Lists the project rows stored in the one partition every project is listed in
    fn projects(&self) -> impl Future<Output = anyhow::Result<Vec<ProjectRow>>> + Send;

    /// Writes a project's row only if none is stored under its key
    ///
    /// # Arguments
    ///
    /// * `row` - The project's row
    fn insert_project(
        &self,
        row: ProjectRow,
    ) -> impl Future<Output = anyhow::Result<Written>> + Send;

    /// Lists the plan rows stored in a project's partition, in name order
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    fn plans(&self, project: &str) -> impl Future<Output = anyhow::Result<Vec<PlanRow>>> + Send;

    /// Gets the row stored under a plan's key, if one is
    ///
    /// # Arguments
    ///
    /// * `plan` - The plan's full name
    fn plan(&self, plan: &PlanName)
    -> impl Future<Output = anyhow::Result<Option<PlanRow>>> + Send;

    /// Writes a plan's row only if none is stored under its key
    ///
    /// # Arguments
    ///
    /// * `row` - The plan's row
    fn insert_plan(&self, row: PlanRow) -> impl Future<Output = anyhow::Result<Written>> + Send;

    /// Reads the node rows stored in a revision's partition, in id order, or the one under an id
    ///
    /// # Arguments
    ///
    /// * `key` - The revision's key
    /// * `id` - The one node to read, or `None` for all of them
    fn nodes(
        &self,
        key: &RevisionKey,
        id: Option<&str>,
    ) -> impl Future<Output = anyhow::Result<Vec<NodeRow>>> + Send;

    /// Writes one node row, if the condition holds of the row stored under its key
    ///
    /// # Arguments
    ///
    /// * `row` - The row to write
    /// * `expect` - What must be stored under its key for it to be written
    fn write_node(
        &self,
        row: NodeRow,
        expect: Expect,
    ) -> impl Future<Output = anyhow::Result<Written>> + Send;

    /// Changes a plan's pointers, if its row is still at the version read
    ///
    /// The row moves on to version `read + 1`.
    ///
    /// # Arguments
    ///
    /// * `plan` - The plan's full name
    /// * `read` - The version the row was read at
    /// * `pointers` - The revisions that change
    fn update_plan(
        &self,
        plan: &PlanName,
        read: u64,
        pointers: Pointers,
    ) -> impl Future<Output = anyhow::Result<Written>> + Send;

    /// Lists the keys and versions stored in a revision's partition, without their specs
    ///
    /// # Arguments
    ///
    /// * `key` - The revision's key
    fn node_keys(
        &self,
        key: &RevisionKey,
    ) -> impl Future<Output = anyhow::Result<Vec<NodeKey>>> + Send;

    /// Writes node rows over whatever is stored under their keys, every answer checked
    ///
    /// The writes are not atomic: one that fails partway leaves the rows before it written.
    ///
    /// # Arguments
    ///
    /// * `rows` - The rows to write
    fn write_nodes(&self, rows: Vec<NodeRow>) -> impl Future<Output = anyhow::Result<()>> + Send;

    /// Deletes nodes from a revision's partition, every answer checked
    ///
    /// A delete of a row that isn't stored deletes nothing and is no failure, so a prune that is
    /// tried again is harmless.
    ///
    /// # Arguments
    ///
    /// * `key` - The revision's key
    /// * `ids` - The ids of the nodes to delete
    fn delete_nodes(
        &self,
        key: &RevisionKey,
        ids: Vec<String>,
    ) -> impl Future<Output = anyhow::Result<()>> + Send;

    /// Reads the page rows stored in a revision's partition, in path order, or the one at a path
    ///
    /// # Arguments
    ///
    /// * `key` - The revision's key
    /// * `path` - The one page to read, or `None` for all of them
    fn pages(
        &self,
        key: &RevisionKey,
        path: Option<&str>,
    ) -> impl Future<Output = anyhow::Result<Vec<PageRow>>> + Send;

    /// Writes one page row, if the condition holds of the row stored under its key
    ///
    /// # Arguments
    ///
    /// * `row` - The row to write
    /// * `expect` - What must be stored under its key for it to be written
    fn write_page(
        &self,
        row: PageRow,
        expect: Expect,
    ) -> impl Future<Output = anyhow::Result<Written>> + Send;

    /// Lists the paths and versions stored in a revision's partition of pages, without their text
    ///
    /// # Arguments
    ///
    /// * `key` - The revision's key
    fn page_keys(
        &self,
        key: &RevisionKey,
    ) -> impl Future<Output = anyhow::Result<Vec<PageKey>>> + Send;

    /// Writes page rows over whatever is stored under their keys, every answer checked
    ///
    /// The writes are not atomic: one that fails partway leaves the rows before it written.
    ///
    /// # Arguments
    ///
    /// * `rows` - The rows to write
    fn write_pages(&self, rows: Vec<PageRow>) -> impl Future<Output = anyhow::Result<()>> + Send;

    /// Deletes pages from a revision's partition, every answer checked
    ///
    /// A delete of a row that isn't stored deletes nothing and is no failure, so a prune that is
    /// tried again is harmless.
    ///
    /// # Arguments
    ///
    /// * `key` - The revision's key
    /// * `paths` - The paths of the pages to delete
    fn delete_pages(
        &self,
        key: &RevisionKey,
        paths: Vec<String>,
    ) -> impl Future<Output = anyhow::Result<()>> + Send;

    /// Lists the queue rows stored in a project's partition, in rank order
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    fn queue(&self, project: &str) -> impl Future<Output = anyhow::Result<Vec<QueueRow>>> + Send;

    /// Writes a queue row only if none is stored under its rank
    ///
    /// # Arguments
    ///
    /// * `row` - The row to write
    fn insert_queue(&self, row: QueueRow) -> impl Future<Output = anyhow::Result<Written>> + Send;

    /// Deletes a queue row, only if the row stored under its rank is still this one
    ///
    /// A row that isn't stored is refused as missing, and another row under its rank as moved.
    ///
    /// # Arguments
    ///
    /// * `row` - The row to delete, as it was read
    fn delete_queue(&self, row: &QueueRow) -> impl Future<Output = anyhow::Result<Written>> + Send;

    /// Reads the work rows stored in a project's partition, in node order, or the one of a node
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    /// * `node` - The one node's name within its project, `plan/id`, or `None` for all of them
    fn work(
        &self,
        project: &str,
        node: Option<&str>,
    ) -> impl Future<Output = anyhow::Result<Vec<WorkRow>>> + Send;

    /// Writes one work row, if the condition holds of the row stored under its key
    ///
    /// # Arguments
    ///
    /// * `row` - The row to write
    /// * `expect` - What must be stored under its key for it to be written
    fn write_work(
        &self,
        row: WorkRow,
        expect: Expect,
    ) -> impl Future<Output = anyhow::Result<Written>> + Send;

    /// Reads the revision rows stored in a node's partition, oldest first, or the one of a number
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    /// * `node` - The node's name within its project, `plan/id`
    /// * `revision` - The one revision's sort key, its number padded, or `None` for all of them
    fn revisions(
        &self,
        project: &str,
        node: &str,
        revision: Option<&str>,
    ) -> impl Future<Output = anyhow::Result<Vec<RevisionRow>>> + Send;

    /// Writes one revision row, if the condition holds of the row stored under its key
    ///
    /// # Arguments
    ///
    /// * `row` - The row to write
    /// * `expect` - What must be stored under its key for it to be written
    fn write_revision(
        &self,
        row: RevisionRow,
        expect: Expect,
    ) -> impl Future<Output = anyhow::Result<Written>> + Send;

    /// Reads the file rows stored in a revision's partition, in path order, or the one at a path
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    /// * `node` - The node's name within its project, `plan/id`
    /// * `revision` - The revision's number
    /// * `path` - The one file's path, or `None` for all of them
    fn revision_files(
        &self,
        project: &str,
        node: &str,
        revision: u64,
        path: Option<&str>,
    ) -> impl Future<Output = anyhow::Result<Vec<RevisionFileRow>>> + Send;

    /// Writes revision file rows over whatever is stored under their keys, every answer checked
    ///
    /// # Arguments
    ///
    /// * `rows` - The rows to write, one bundle's worth
    fn write_revision_files(
        &self,
        rows: Vec<RevisionFileRow>,
    ) -> impl Future<Output = anyhow::Result<()>> + Send;

    /// Reads the comment rows stored in a plan's partition, in number order, or the one of a
    /// number
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    /// * `plan` - The plan's name within its project
    /// * `number` - The one comment's sort key, its number padded, or `None` for all of them
    fn comments(
        &self,
        project: &str,
        plan: &str,
        number: Option<&str>,
    ) -> impl Future<Output = anyhow::Result<Vec<CommentRow>>> + Send;

    /// Writes one comment row, if the condition holds of the row stored under its key
    ///
    /// # Arguments
    ///
    /// * `row` - The row to write
    /// * `expect` - What must be stored under its key for it to be written
    fn write_comment(
        &self,
        row: CommentRow,
        expect: Expect,
    ) -> impl Future<Output = anyhow::Result<Written>> + Send;

    /// Reads every loop row, in pane order, or the one of a pane
    ///
    /// # Arguments
    ///
    /// * `pane` - The one pane's key, or `None` for every loop
    fn loops(
        &self,
        pane: Option<&str>,
    ) -> impl Future<Output = anyhow::Result<Vec<LoopRow>>> + Send;

    /// Writes one loop row, if the condition holds of the row stored under its key
    ///
    /// # Arguments
    ///
    /// * `row` - The row to write
    /// * `expect` - What must be stored under its key for it to be written
    fn write_loop(
        &self,
        row: LoopRow,
        expect: Expect,
    ) -> impl Future<Output = anyhow::Result<Written>> + Send;

    /// Deletes one loop row, if it is still at the version it was read at
    ///
    /// # Arguments
    ///
    /// * `row` - The row to delete, as it was read
    fn delete_loop(&self, row: &LoopRow) -> impl Future<Output = anyhow::Result<Written>> + Send;

    /// Reads a node's decision rows, in number order
    ///
    /// # Arguments
    ///
    /// * `project` - The project the node's plan belongs to
    /// * `node` - The node's name within its project, `plan/id`
    fn decisions(
        &self,
        project: &str,
        node: &str,
    ) -> impl Future<Output = anyhow::Result<Vec<DecisionRow>>> + Send;

    /// Writes one decision row, if the condition holds of the row stored under its key
    ///
    /// # Arguments
    ///
    /// * `row` - The row to write
    /// * `expect` - What must be stored under its key for it to be written
    fn write_decision(
        &self,
        row: DecisionRow,
        expect: Expect,
    ) -> impl Future<Output = anyhow::Result<Written>> + Send;

    /// Reads every user row, in name order, or the one of a name
    ///
    /// # Arguments
    ///
    /// * `name` - The one user's name, or `None` for every user
    fn users(
        &self,
        name: Option<&str>,
    ) -> impl Future<Output = anyhow::Result<Vec<UserRow>>> + Send;

    /// Writes one user row, if the condition holds of the row stored under its key
    ///
    /// # Arguments
    ///
    /// * `row` - The row to write
    /// * `expect` - What must be stored under its key for it to be written
    fn write_user(
        &self,
        row: UserRow,
        expect: Expect,
    ) -> impl Future<Output = anyhow::Result<Written>> + Send;

    /// Deletes one user row, if it is still at the version it was read at
    ///
    /// # Arguments
    ///
    /// * `row` - The row to delete, as it was read
    fn delete_user(&self, row: &UserRow) -> impl Future<Output = anyhow::Result<Written>> + Send;

    /// Reads every token row, in hash order
    fn tokens(&self) -> impl Future<Output = anyhow::Result<Vec<TokenRow>>> + Send;

    /// Reads the token row kept under a token's hash, if one is
    ///
    /// # Arguments
    ///
    /// * `hash` - The token's SHA-256, as 64 lowercase hex digits
    fn token(&self, hash: &str) -> impl Future<Output = anyhow::Result<Option<TokenRow>>> + Send;

    /// Writes one token row, if the condition holds of the row stored under its key
    ///
    /// # Arguments
    ///
    /// * `row` - The row to write
    /// * `expect` - What must be stored under its key for it to be written
    fn write_token(
        &self,
        row: TokenRow,
        expect: Expect,
    ) -> impl Future<Output = anyhow::Result<Written>> + Send;

    /// Deletes one token row, if it is still at the version it was read at
    ///
    /// # Arguments
    ///
    /// * `row` - The row to delete, as it was read
    fn delete_token(&self, row: &TokenRow) -> impl Future<Output = anyhow::Result<Written>> + Send;

    /// Reads every remote row, in project order
    fn remotes(&self) -> impl Future<Output = anyhow::Result<Vec<RemoteRow>>> + Send;

    /// Writes one remote row, if the condition holds of the row stored under its key
    ///
    /// # Arguments
    ///
    /// * `row` - The row to write
    /// * `expect` - What must be stored under its key for it to be written
    fn write_remote(
        &self,
        row: RemoteRow,
        expect: Expect,
    ) -> impl Future<Output = anyhow::Result<Written>> + Send;

    /// Deletes rows by their full keys, whatever is stored under them, a row not stored deleting
    /// nothing
    ///
    /// The deletes are not atomic: one that fails partway leaves the rows after it stored.
    ///
    /// # Arguments
    ///
    /// * `rows` - The keys of the rows to delete
    fn delete_rows(&self, rows: Vec<RowKey>) -> impl Future<Output = anyhow::Result<()>> + Send;

    /// Reads the branch rows of a project's plans, in plan order
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    fn plan_branches(
        &self,
        project: &str,
    ) -> impl Future<Output = anyhow::Result<Vec<PlanBranchRow>>> + Send;

    /// Writes one plan's branch row, if the condition holds of the row stored under its key
    ///
    /// # Arguments
    ///
    /// * `row` - The row to write
    /// * `expect` - What must be stored under its key for it to be written
    fn write_plan_branch(
        &self,
        row: PlanBranchRow,
        expect: Expect,
    ) -> impl Future<Output = anyhow::Result<Written>> + Send;

    /// Reads the docs rows of a project's plans, in plan order
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    fn plan_docs(
        &self,
        project: &str,
    ) -> impl Future<Output = anyhow::Result<Vec<PlanDocsRow>>> + Send;

    /// Writes one plan's docs row, if the condition holds of the row stored under its key
    ///
    /// # Arguments
    ///
    /// * `row` - The row to write
    /// * `expect` - What must be stored under its key for it to be written
    fn write_plan_docs(
        &self,
        row: PlanDocsRow,
        expect: Expect,
    ) -> impl Future<Output = anyhow::Result<Written>> + Send;

    /// Reads a subject's edit rows, newest first, after a key if one is named, at most a number
    /// of them
    ///
    /// # Arguments
    ///
    /// * `project` - The project the subject belongs to
    /// * `subject` - What was edited: `node/<plan>/<id>`, `page/<plan>/<path>` or `queue`
    /// * `older` - The key to read the rows after, not including it, or `None` for the newest
    /// * `limit` - The most rows to read
    fn edits(
        &self,
        project: &str,
        subject: &str,
        older: Option<&str>,
        limit: usize,
    ) -> impl Future<Output = anyhow::Result<Vec<EditRow>>> + Send;

    /// Reads the edit rows one write kept under its key, in each of the subjects named that kept
    /// one, in no particular order (C140)
    ///
    /// # Arguments
    ///
    /// * `project` - The project every subject belongs to
    /// * `key` - The write's key, which each of its edit rows shares
    /// * `subjects` - The subjects whose rows to read, such as `node/<plan>/<id>`
    fn edits_at(
        &self,
        project: &str,
        key: &str,
        subjects: Vec<String>,
    ) -> impl Future<Output = anyhow::Result<Vec<EditRow>>> + Send;

    /// Writes edit rows, and the plan-wide activity rows beside them, over whatever is stored
    /// under their keys, in one bundle, every answer checked
    ///
    /// The writes are not atomic: one that fails partway leaves the rows before it written.
    ///
    /// # Arguments
    ///
    /// * `rows` - The edit rows to write
    /// * `activity` - The activity rows to write with them
    fn write_edits(
        &self,
        rows: Vec<EditRow>,
        activity: Vec<ActivityRow>,
    ) -> impl Future<Output = anyhow::Result<()>> + Send;

    /// Reads a plan's activity rows, newest first, after a key if one is named, at most a number
    /// of them
    ///
    /// # Arguments
    ///
    /// * `plan` - The plan's full name
    /// * `older` - The key to read the rows after, not including it, or `None` for the newest
    /// * `limit` - The most rows to read
    fn activity(
        &self,
        plan: &PlanName,
        older: Option<&str>,
        limit: usize,
    ) -> impl Future<Output = anyhow::Result<Vec<ActivityRow>>> + Send;

    /// Writes one activity row only if none is stored under its key, for an entry told from a
    /// write's history after the write (C143)
    ///
    /// # Arguments
    ///
    /// * `row` - The activity row to write
    fn insert_activity(
        &self,
        row: ActivityRow,
    ) -> impl Future<Output = anyhow::Result<Written>> + Send;

    /// Reads the attachment rows stored in a node's partition, in name order, or the one of a
    /// name
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    /// * `node` - The node's name within its project, `plan/id`
    /// * `name` - The one attachment's name, or `None` for all of them
    fn attachments(
        &self,
        project: &str,
        node: &str,
        name: Option<&str>,
    ) -> impl Future<Output = anyhow::Result<Vec<AttachmentRow>>> + Send;

    /// Writes one attachment row, if the condition holds of the row stored under its key
    ///
    /// # Arguments
    ///
    /// * `row` - The row to write
    /// * `expect` - What must be stored under its key for it to be written
    fn write_attachment(
        &self,
        row: AttachmentRow,
        expect: Expect,
    ) -> impl Future<Output = anyhow::Result<Written>> + Send;

    /// Deletes one attachment row, if it is still at the version it was read at
    ///
    /// # Arguments
    ///
    /// * `row` - The row to delete, as it was read
    fn delete_attachment(
        &self,
        row: &AttachmentRow,
    ) -> impl Future<Output = anyhow::Result<Written>> + Send;

    /// Writes an object's bytes whole at a path in the attachments' bucket, over any kept there
    ///
    /// # Arguments
    ///
    /// * `path` - The object's path
    /// * `bytes` - Its bytes
    /// * `content_type` - The media type it says it is
    fn put_object(
        &self,
        path: &str,
        bytes: &[u8],
        content_type: &str,
    ) -> impl Future<Output = anyhow::Result<()>> + Send;

    /// Reads an object's bytes from the attachments' bucket, or `None` if none is kept at its
    /// path
    ///
    /// # Arguments
    ///
    /// * `path` - The object's path
    fn get_object(
        &self,
        path: &str,
    ) -> impl Future<Output = anyhow::Result<Option<Vec<u8>>>> + Send;

    /// Deletes an object from the attachments' bucket, saying whether one was kept at its path
    ///
    /// # Arguments
    ///
    /// * `path` - The object's path
    fn delete_object(&self, path: &str) -> impl Future<Output = anyhow::Result<bool>> + Send;

    /// Reads a node's test run rows, in run id order
    ///
    /// # Arguments
    ///
    /// * `project` - The project the node's plan belongs to
    /// * `node` - The node's name within its project, `plan/id`
    fn test_runs(
        &self,
        project: &str,
        node: &str,
    ) -> impl Future<Output = anyhow::Result<Vec<TestRunRow>>> + Send;

    /// Writes one test run row over whatever is stored under its key
    ///
    /// # Arguments
    ///
    /// * `row` - The row to write
    fn write_test_run(&self, row: TestRunRow) -> impl Future<Output = anyhow::Result<()>> + Send;

    /// Reads a project's command rows, each its last finished run of a command, in command order
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    fn test_commands(
        &self,
        project: &str,
    ) -> impl Future<Output = anyhow::Result<Vec<TestCommandRow>>> + Send;

    /// Writes one command row over whatever is stored under its key
    ///
    /// # Arguments
    ///
    /// * `row` - The row to write
    fn write_test_command(
        &self,
        row: TestCommandRow,
    ) -> impl Future<Output = anyhow::Result<()>> + Send;

    /// Reads a node's test result rows in key order, those of tests whose last path segment is
    /// one alone if it is named
    ///
    /// # Arguments
    ///
    /// * `project` - The project the node's plan belongs to
    /// * `node` - The node's name within its project, `plan/id`
    /// * `leaf` - The tests' last path segment, or `None` for every result
    fn test_results(
        &self,
        project: &str,
        node: &str,
        leaf: Option<&str>,
    ) -> impl Future<Output = anyhow::Result<Vec<TestResultRow>>> + Send;

    /// Writes test result rows over whatever is stored under their keys, in one bundle, every
    /// answer checked
    ///
    /// The writes are not atomic: one that fails partway leaves the rows before it written.
    ///
    /// # Arguments
    ///
    /// * `rows` - The rows to write
    fn write_test_results(
        &self,
        rows: Vec<TestResultRow>,
    ) -> impl Future<Output = anyhow::Result<()>> + Send;

    /// Reads the rows of the preferences set for everyone working a project or its plans, in
    /// plan order, the project's every plan's first (C151)
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    fn everyone_preferences(
        &self,
        project: &str,
    ) -> impl Future<Output = anyhow::Result<Vec<EveryonePreferencesRow>>> + Send;

    /// Writes one row of the preferences set for everyone, if the condition holds of the row
    /// stored under its key
    ///
    /// # Arguments
    ///
    /// * `row` - The row to write
    /// * `expect` - What must be stored under its key for it to be written
    fn write_everyone_preferences(
        &self,
        row: EveryonePreferencesRow,
        expect: Expect,
    ) -> impl Future<Output = anyhow::Result<Written>> + Send;

    /// Reads the note rows stored in a plan's partition, in name order, or the one of a name
    /// (C167)
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    /// * `plan` - The plan's name within its project
    /// * `name` - The one note's name, or `None` for all of them
    fn notes(
        &self,
        project: &str,
        plan: &str,
        name: Option<&str>,
    ) -> impl Future<Output = anyhow::Result<Vec<NoteRow>>> + Send;

    /// Writes one note row, if the condition holds of the row stored under its key
    ///
    /// # Arguments
    ///
    /// * `row` - The row to write
    /// * `expect` - What must be stored under its key for it to be written
    fn write_note(
        &self,
        row: NoteRow,
        expect: Expect,
    ) -> impl Future<Output = anyhow::Result<Written>> + Send;

    /// Deletes one note row, if it is still at the version it was read at
    ///
    /// # Arguments
    ///
    /// * `row` - The row to delete, as it was read
    fn delete_note(&self, row: &NoteRow) -> impl Future<Output = anyhow::Result<Written>> + Send;

    /// Reads the promotion rows stored in a plan's partition, or a project's register entries
    /// under [`EVERY_PLAN`](crate::schema::EVERY_PLAN), in key order, or the one of a key (C174)
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    /// * `plan` - The plan's name within its project, or the empty plan's
    /// * `key` - The one row's key, or `None` for all of them
    fn promotions(
        &self,
        project: &str,
        plan: &str,
        key: Option<&str>,
    ) -> impl Future<Output = anyhow::Result<Vec<PromotionRow>>> + Send;

    /// Writes one promotion row, if the condition holds of the row stored under its key
    ///
    /// # Arguments
    ///
    /// * `row` - The row to write
    /// * `expect` - What must be stored under its key for it to be written
    fn write_promotion(
        &self,
        row: PromotionRow,
        expect: Expect,
    ) -> impl Future<Output = anyhow::Result<Written>> + Send;

    /// Deletes one promotion row, if it is still at the version it was read at
    ///
    /// # Arguments
    ///
    /// * `row` - The row to delete, as it was read
    fn delete_promotion(
        &self,
        row: &PromotionRow,
    ) -> impl Future<Output = anyhow::Result<Written>> + Send;

    /// Reads the vector rows stored in one shard of a scope's partitions, in link order, or the
    /// one of a link (C178)
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name, or `""` for a user's own
    /// * `scope` - The plan's name, `""` for the project's own, or the user's name
    /// * `shard` - Which of the scope's partitions to read
    /// * `link` - The one row's link, or `None` for all of them
    fn vectors(
        &self,
        project: &str,
        scope: &str,
        shard: u64,
        link: Option<&str>,
    ) -> impl Future<Output = anyhow::Result<Vec<VectorRow>>> + Send;

    /// Writes vector rows over whatever is stored under their keys, in one bundle, every answer
    /// checked
    ///
    /// The writes are not atomic: one that fails partway leaves the rows before it written.
    ///
    /// # Arguments
    ///
    /// * `rows` - The rows to write
    fn write_vectors(
        &self,
        rows: Vec<VectorRow>,
    ) -> impl Future<Output = anyhow::Result<()>> + Send;

    /// Reads the keys of a project's code blobs stored in some of its shards, those among the
    /// keys named if any are, with none of their text (C186)
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    /// * `shards` - The shards to read
    /// * `keys` - The keys to read, `<blob>/<version>`, or `None` for every one
    fn code_blob_keys(
        &self,
        project: &str,
        shards: Vec<u64>,
        keys: Option<Vec<String>>,
    ) -> impl Future<Output = anyhow::Result<Vec<CodeBlobKey>>> + Send;

    /// Reads the code blob rows of keys in one of a project's shards, those stored (C186)
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    /// * `shard` - The shard the keys are in
    /// * `keys` - The keys, `<blob>/<version>`
    fn code_blobs(
        &self,
        project: &str,
        shard: u64,
        keys: Vec<String>,
    ) -> impl Future<Output = anyhow::Result<Vec<CodeBlobRow>>> + Send;

    /// Writes code blob rows over whatever is stored under their keys, in one bundle, every
    /// answer checked (C186)
    ///
    /// The writes are not atomic: one that fails partway leaves the rows before it written.
    ///
    /// # Arguments
    ///
    /// * `rows` - The rows to write
    fn write_code_blobs(
        &self,
        rows: Vec<CodeBlobRow>,
    ) -> impl Future<Output = anyhow::Result<()>> + Send;

    /// Reads the keys of every commit stored in one of a project's shards, with none of their
    /// files (C186)
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    /// * `shard` - The shard to read
    fn code_commit_keys(
        &self,
        project: &str,
        shard: u64,
    ) -> impl Future<Output = anyhow::Result<Vec<CodeCommitKey>>> + Send;

    /// Reads one commit of a project's code, if it is stored (C186)
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    /// * `shard` - The shard it is in
    /// * `sha` - The commit's id
    fn code_commit(
        &self,
        project: &str,
        shard: u64,
        sha: &str,
    ) -> impl Future<Output = anyhow::Result<Option<CodeCommitRow>>> + Send;

    /// Writes one commit of a project's code over whatever is stored under its key (C186)
    ///
    /// # Arguments
    ///
    /// * `row` - The row to write
    fn write_code_commit(
        &self,
        row: CodeCommitRow,
    ) -> impl Future<Output = anyhow::Result<()>> + Send;

    /// Reads the rows of a project's branches' newest ingested commits, in branch order, or the
    /// one of a branch (C186)
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    /// * `branch` - The one branch to read, or `None` for every one
    fn code_branches(
        &self,
        project: &str,
        branch: Option<&str>,
    ) -> impl Future<Output = anyhow::Result<Vec<CodeBranchRow>>> + Send;

    /// Writes one branch's newest ingested commit over whatever is stored under its key (C186)
    ///
    /// # Arguments
    ///
    /// * `row` - The row to write
    fn write_code_branch(
        &self,
        row: CodeBranchRow,
    ) -> impl Future<Output = anyhow::Result<()>> + Send;

    /// Reads the keys of a project's edge sets stored in some of its shards, those among the
    /// keys named if any are, with none of their edges (C192)
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    /// * `shards` - The shards to read
    /// * `keys` - The keys to read, `<id>/<version>`, or `None` for every one
    fn code_edge_keys(
        &self,
        project: &str,
        shards: Vec<u64>,
        keys: Option<Vec<String>>,
    ) -> impl Future<Output = anyhow::Result<Vec<CodeEdgesKey>>> + Send;

    /// Reads the edge set rows of keys in one of a project's shards, those stored (C192)
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    /// * `shard` - The shard the keys are in
    /// * `keys` - The keys, `<id>/<version>`
    fn code_edge_sets(
        &self,
        project: &str,
        shard: u64,
        keys: Vec<String>,
    ) -> impl Future<Output = anyhow::Result<Vec<CodeEdgesRow>>> + Send;

    /// Writes edge set rows over whatever is stored under their keys, in one bundle, every
    /// answer checked (C192)
    ///
    /// The writes are not atomic: one that fails partway leaves the rows before it written.
    ///
    /// # Arguments
    ///
    /// * `rows` - The rows to write
    fn write_code_edge_sets(
        &self,
        rows: Vec<CodeEdgesRow>,
    ) -> impl Future<Output = anyhow::Result<()>> + Send;

    /// Reads the keys of every commit's edges stored in one of a project's shards (C192)
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    /// * `shard` - The shard to read
    fn code_commit_edge_keys(
        &self,
        project: &str,
        shard: u64,
    ) -> impl Future<Output = anyhow::Result<Vec<CodeCommitEdgesKey>>> + Send;

    /// Reads one commit's edges of a project's code, if they are stored (C192)
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    /// * `shard` - The shard they are in
    /// * `sha` - The commit's id
    fn code_commit_edges(
        &self,
        project: &str,
        shard: u64,
        sha: &str,
    ) -> impl Future<Output = anyhow::Result<Option<CodeCommitEdgesRow>>> + Send;

    /// Writes one commit's edges of a project's code over whatever is stored under its key
    /// (C192)
    ///
    /// # Arguments
    ///
    /// * `row` - The row to write
    fn write_code_commit_edges(
        &self,
        row: CodeCommitEdgesRow,
    ) -> impl Future<Output = anyhow::Result<()>> + Send;

    /// Reads the keys of every reach row a project keeps (C195)
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    fn code_reach_keys(
        &self,
        project: &str,
    ) -> impl Future<Output = anyhow::Result<Vec<CodeReachKey>>> + Send;

    /// Reads the reach rows of a project in a range of keys, one commit's, in key order (C195)
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    /// * `range` - The range of keys, from the first to before the last
    fn code_reach(
        &self,
        project: &str,
        range: (String, String),
    ) -> impl Future<Output = anyhow::Result<Vec<CodeReachRow>>> + Send;

    /// Writes reach rows over whatever is stored under their keys, in one bundle, every answer
    /// checked (C195)
    ///
    /// The writes are not atomic: one that fails partway leaves the rows before it written.
    ///
    /// # Arguments
    ///
    /// * `rows` - The rows to write
    fn write_code_reach(
        &self,
        rows: Vec<CodeReachRow>,
    ) -> impl Future<Output = anyhow::Result<()>> + Send;

    /// Reads the keys of every coverage row a project keeps (C196)
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    fn code_coverage_keys(
        &self,
        project: &str,
    ) -> impl Future<Output = anyhow::Result<Vec<CodeCoverageKey>>> + Send;

    /// Reads the coverage rows of a project in a range of keys, one commit's, in key order
    /// (C196)
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    /// * `range` - The range of keys, from the first to before the last
    fn code_coverage(
        &self,
        project: &str,
        range: (String, String),
    ) -> impl Future<Output = anyhow::Result<Vec<CodeCoverageRow>>> + Send;

    /// Writes coverage rows over whatever is stored under their keys, in one bundle, every
    /// answer checked (C196)
    ///
    /// The writes are not atomic: one that fails partway leaves the rows before it written.
    ///
    /// # Arguments
    ///
    /// * `rows` - The rows to write
    fn write_code_coverage(
        &self,
        rows: Vec<CodeCoverageRow>,
    ) -> impl Future<Output = anyhow::Result<()>> + Send;

    /// Reads the rows of a plan's sections' ties, or a project's own pages', in key order, or
    /// those of one page's or doc's sections (C187)
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    /// * `plan` - The plan's name, or `""` for the project's own pages
    /// * `range` - The range of keys one page's or doc's sections sit in, or `None` for every row
    fn ties(
        &self,
        project: &str,
        plan: &str,
        range: Option<(String, String)>,
    ) -> impl Future<Output = anyhow::Result<Vec<TieRow>>> + Send;

    /// Writes rows of sections' ties over whatever is stored under their keys, in one bundle,
    /// every answer checked (C187)
    ///
    /// # Arguments
    ///
    /// * `rows` - The rows to write
    fn write_ties(&self, rows: Vec<TieRow>) -> impl Future<Output = anyhow::Result<()>> + Send;

    /// Writes an object's bytes whole at a path in the models' bucket, over any kept there (C178)
    ///
    /// # Arguments
    ///
    /// * `path` - The object's path
    /// * `bytes` - Its bytes
    /// * `content_type` - The media type it says it is
    fn put_model_object(
        &self,
        path: &str,
        bytes: &[u8],
        content_type: &str,
    ) -> impl Future<Output = anyhow::Result<()>> + Send;

    /// Reads an object's bytes from the models' bucket, or `None` if none is kept at its path
    /// (C178)
    ///
    /// # Arguments
    ///
    /// * `path` - The object's path
    fn get_model_object(
        &self,
        path: &str,
    ) -> impl Future<Output = anyhow::Result<Option<Vec<u8>>>> + Send;
}
