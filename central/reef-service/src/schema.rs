//! reef's shoal schema: projects, plans, each revision's nodes and pages, each project's queue,
//! its nodes' work records, each node's captured revisions and their files, each plan's
//! comments, the terminal loops, the users and the tokens they sign in with, the git remotes
//! projects were registered by, who made each edit of a node, a page or a queue, the branch
//! each plan follows, each plan's activity and docs, each node's attachments, whose bytes sit in
//! a bucket of their own, and each node's ended test runs and tests' last results, with each
//! project's last finished run of a command, each document's vectors, and the model that embeds
//! them, in a bucket of its own, each project's code: its files' blobs, its commits and its
//! branches' newest commits (C186), and the ties of its pages' and repo docs' sections (C187)
//!
//! Shoal on its `ScanSupport` branch has no client table scans, so everything reef lists sits in
//! a partition whose key it already knows. All projects share one constant partition, a project's
//! plans sit in that project's, a plan's nodes and its pages each sit in a partition of their
//! revision, and a project's queue and its work records each sit in a partition of their own. A
//! node's revisions sit in the node's partition, and each revision's files in the revision's.
//! Each subject's edits sit in a partition of the subject's, and each plan's activity in one of
//! the plan's, both newest first. A node's test runs and its tests' results each sit in the
//! node's partition, and a project's commands' last runs in the project's. Every loop shares one
//! constant partition, as projects do,
//! sorted by the pane it feeds, and so do every user, sorted by name, every token, sorted by its
//! hash, and every remote, sorted by its project's name.
//! Sort keys are a single `String` there, so each table sorts by a name, an id, a path, a rank, a
//! node's name within its project, or a revision's number padded to sort as a number does.
//!
//! This one module is both halves of the schema. Built with `embedded` it is the whole schema,
//! which `reef-shoal` serves and an in-process pool runs. Built without it, only the client half
//! is generated. Both come from the same rows, so they agree on the fingerprint a client checks
//! when it connects.

use deepsize2::DeepSizeOf;
use rkyv::{Archive, Deserialize, Serialize};
use shoal::{ShoalProjection, ShoalSortedTable};

// a client schema reads its tables' and buckets' types for their names alone, so only the engine
// imports them
#[cfg(feature = "embedded")]
use shoal::{Bucket, FileSystem, PersistentSortedTable};

/// The one partition every project is listed in
pub const PROJECTS: &str = "projects";

/// The one partition every loop is kept in
pub const LOOPS: &str = "loops";

/// The one partition every user is kept in
pub const USERS: &str = "users";

/// The one partition every token is kept in
pub const TOKENS: &str = "tokens";

/// The one partition every project's git remote is kept in
pub const REMOTES: &str = "remotes";

/// The subject a project's queue's edits are kept under
pub const QUEUE_SUBJECT: &str = "queue";

/// The subject a project's registration is kept under, in its own partition of the edits
pub const PROJECT_SUBJECT: &str = "project";

/// The subject the acts on a project's loops and sessions are kept under
pub const LOOPS_SUBJECT: &str = "loops";

/// The project the edits of what belongs to no project are kept under: no project's name is
/// empty, so none shares it
pub const SERVER_PROJECT: &str = "";

/// The subject the acts on reef's users are kept under, in [`SERVER_PROJECT`]'s partition
pub const USERS_SUBJECT: &str = "users";

/// The plan an [`EveryonePreferencesRow`] names for its project's every plan, and a [`NoteRow`]
/// for its project's own notes, which every plan reads: no plan's name is empty, so none shares
/// it
pub const EVERY_PLAN: &str = "";

/// A project: a name and the repo its plans describe
#[derive(
    Debug, Clone, PartialEq, Archive, Serialize, Deserialize, ShoalSortedTable, DeepSizeOf,
)]
#[rkyv(derive(Debug))]
#[shoal_table(db = "Reef")]
pub struct ProjectRow {
    /// The listing partition, always [`PROJECTS`]
    #[shoal(partition)]
    pub list: String,
    /// The project's name, which sorts the listing
    #[shoal(sort)]
    pub name: String,
    /// The absolute path of the repo this project's plans describe
    pub repo: String,
}

/// A plan, listed in its project's partition, and the pointers to its current revisions
///
/// A bulk write names its new revision in `pending` before writing any of its rows, and names
/// the revision it replaced in `retired` when it makes its own current. One that carries pages
/// writes them under the same revision, and names the pages' revision it replaced in
/// `pages_retired`. Whatever a write killed midway leaves behind is named here, so the next write
/// can prune it without a scan.
#[derive(
    Debug, Clone, PartialEq, Archive, Serialize, Deserialize, ShoalSortedTable, DeepSizeOf,
)]
#[rkyv(derive(Debug))]
#[shoal_table(db = "Reef")]
pub struct PlanRow {
    /// The project this plan belongs to
    #[shoal(partition)]
    pub project: String,
    /// The plan's name within its project, which sorts the listing
    #[shoal(sort)]
    pub name: String,
    /// The revision readers load
    #[shoal(update)]
    pub current: u64,
    /// A revision being written and not yet current, or 0
    #[shoal(update)]
    pub pending: u64,
    /// A revision replaced and not yet pruned, or 0
    #[shoal(update)]
    pub retired: u64,
    /// The revision of the plan's pages readers load
    ///
    /// Only a whole-plan write that carries pages moves it, so a batch of node writes leaves
    /// the pages where they are. It can name the same revision as `current`, or an older one.
    #[shoal(update)]
    pub pages_current: u64,
    /// A revision of pages replaced and not yet pruned, or 0
    #[shoal(update)]
    pub pages_retired: u64,
    /// Bumped by every change to this row, and named by the next one
    #[shoal(filter, update)]
    pub version: u64,
}

/// One node of one revision of a plan
///
/// Its spec is one JSON field, so reef's keys can change without changing this table. Beside it
/// sit the few fields reef filters or sorts on.
#[derive(
    Debug, Clone, PartialEq, Archive, Serialize, Deserialize, ShoalSortedTable, DeepSizeOf,
)]
#[rkyv(derive(Debug))]
#[shoal_table(db = "Reef")]
pub struct NodeRow {
    /// The project the node's plan belongs to
    #[shoal(partition)]
    pub project: String,
    /// The node's plan
    #[shoal(partition)]
    pub plan: String,
    /// The revision of the plan this row is part of
    #[shoal(partition)]
    pub revision: u64,
    /// The node's id, which sorts the partition
    #[shoal(sort)]
    pub id: String,
    /// Bumped by every write of this node, and named by the next one
    #[shoal(filter, update)]
    pub version: u64,
    /// The status its author wrote, or empty
    #[shoal(filter)]
    pub status: String,
    /// The group it belongs to, or empty
    #[shoal(filter)]
    pub group: String,
    /// Where it falls in the order its plan was written in
    pub order: u64,
    /// Its `NodeSpec` as JSON, with no inline members
    pub spec: String,
    /// Its body as markdown: a file node's page, empty for one that was listed inline
    pub body: String,
}

/// A node row's keys and version alone, for pruning a revision and carrying versions forward
///
/// Shoal's docs say a projection may leave its partition key out since F27, but the derive on
/// `ScanSupport` still refuses one that does, so it carries all three.
#[derive(Debug, Clone, PartialEq, Archive, Serialize, Deserialize, ShoalProjection)]
#[rkyv(derive(Debug))]
#[shoal_projection(table = "NodeRow")]
pub struct NodeKey {
    /// The project the node's plan belongs to
    #[shoal(partition)]
    pub project: String,
    /// The node's plan
    #[shoal(partition)]
    pub plan: String,
    /// The revision of the plan this row is part of
    #[shoal(partition)]
    pub revision: u64,
    /// The node's id
    pub id: String,
    /// The node's version
    pub version: u64,
}

/// One of a plan's own pages, in one revision of the plan's pages
///
/// A page is markdown kept with its plan, which nodes link to as they do to the repo's files.
#[derive(
    Debug, Clone, PartialEq, Archive, Serialize, Deserialize, ShoalSortedTable, DeepSizeOf,
)]
#[rkyv(derive(Debug))]
#[shoal_table(db = "Reef")]
pub struct PageRow {
    /// The project the page's plan belongs to
    #[shoal(partition)]
    pub project: String,
    /// The page's plan
    #[shoal(partition)]
    pub plan: String,
    /// The revision of the plan's pages this row is part of
    #[shoal(partition)]
    pub revision: u64,
    /// The page's path, which sorts the partition
    #[shoal(sort)]
    pub path: String,
    /// Bumped by every write of this page, and named by the next one
    #[shoal(filter, update)]
    pub version: u64,
    /// Its markdown as written
    pub text: String,
}

/// A page row's keys and version alone, for pruning a revision and carrying versions forward
///
/// It carries the partition key, as [`NodeKey`] does, for the derive on `ScanSupport`.
#[derive(Debug, Clone, PartialEq, Archive, Serialize, Deserialize, ShoalProjection)]
#[rkyv(derive(Debug))]
#[shoal_projection(table = "PageRow")]
pub struct PageKey {
    /// The project the page's plan belongs to
    #[shoal(partition)]
    pub project: String,
    /// The page's plan
    #[shoal(partition)]
    pub plan: String,
    /// The revision of the plan's pages this row is part of
    #[shoal(partition)]
    pub revision: u64,
    /// The page's path
    pub path: String,
    /// The page's version
    pub version: u64,
}

/// One entry of a project's queue, sorted by its rank
///
/// A row is written once and deleted, never updated. A move writes the entry's new row before
/// it deletes the old one, so a move killed between the two leaves the node in two rows: the
/// one with the higher `seq` is the move, and wins. Ranks repeat across projects, so a project
/// whose partition key's hash collides with another's could overwrite its rows; the store reads
/// each back against its full key, as it does every row.
#[derive(
    Debug, Clone, PartialEq, Archive, Serialize, Deserialize, ShoalSortedTable, DeepSizeOf,
)]
#[rkyv(derive(Debug))]
#[shoal_table(db = "Reef")]
pub struct QueueRow {
    /// The project whose queue this is
    #[shoal(partition)]
    pub project: String,
    /// The entry's rank, which sorts the queue
    #[shoal(sort)]
    pub rank: String,
    /// The plan of the node queued
    #[shoal(filter)]
    pub plan: String,
    /// The id of the node queued, within its plan
    #[shoal(filter)]
    pub id: String,
    /// The queue's write count when this row was written, higher for each later write
    #[shoal(filter)]
    pub seq: u64,
}

/// One node's work record: where its work happens, what it started from, and what each capture
/// since read
///
/// A project's records share its partition, so the node a worktree is on is found by reading one
/// partition, across the project's plans. The record is one JSON field, as a node's spec is, so
/// what `reef start` and a capture read can change without changing this table. A start writes
/// the row whole, `if_absent` for a node not started and over the version read to start it again,
/// and so does each capture it adds.
#[derive(
    Debug, Clone, PartialEq, Archive, Serialize, Deserialize, ShoalSortedTable, DeepSizeOf,
)]
#[rkyv(derive(Debug))]
#[shoal_table(db = "Reef")]
pub struct WorkRow {
    /// The project the node's plan belongs to
    #[shoal(partition)]
    pub project: String,
    /// The node's name within its project, `plan/id`, which sorts the partition
    #[shoal(sort)]
    pub node: String,
    /// Bumped by every write of this record, and named by the next one
    #[shoal(filter)]
    pub version: u64,
    /// The record as JSON, its name and version left to the fields beside it
    pub record: String,
}

/// One revision of a node's captured changes: what the capture read, and its files without their
/// hunks
///
/// A node's revisions share its partition, so they are listed by reading one partition, oldest
/// first. A revision is written once, `if_absent`, after its files, so a revision that reads
/// has every file it lists. Its record is one JSON field, as a work record is, so what a revision
/// keeps can change without changing this table.
#[derive(
    Debug, Clone, PartialEq, Archive, Serialize, Deserialize, ShoalSortedTable, DeepSizeOf,
)]
#[rkyv(derive(Debug))]
#[shoal_table(db = "Reef")]
pub struct RevisionRow {
    /// The project the node's plan belongs to
    #[shoal(partition)]
    pub project: String,
    /// The node's name within its project, `plan/id`
    #[shoal(partition)]
    pub node: String,
    /// The revision's number, padded with zeros to ten digits so the partition sorts by it
    #[shoal(sort)]
    pub revision: String,
    /// Bumped by every write of this row, so a later write can name the one it read
    #[shoal(filter)]
    pub version: u64,
    /// The revision as JSON, its node and number left to the fields beside it
    pub record: String,
}

/// One file of a node's captured revision, its hunks and lines
///
/// A revision's files share its partition, sorted by the path each is shown under, so a file is
/// read alone when it is opened. A file's row is bounded by shoal's frame, so one whose hunks
/// would pass the store's limit is kept without them.
#[derive(
    Debug, Clone, PartialEq, Archive, Serialize, Deserialize, ShoalSortedTable, DeepSizeOf,
)]
#[rkyv(derive(Debug))]
#[shoal_table(db = "Reef")]
pub struct RevisionFileRow {
    /// The project the node's plan belongs to
    #[shoal(partition)]
    pub project: String,
    /// The node's name within its project, `plan/id`
    #[shoal(partition)]
    pub node: String,
    /// The revision's number
    #[shoal(partition)]
    pub revision: u64,
    /// The path the file is shown under, which sorts the partition
    #[shoal(sort)]
    pub path: String,
    /// The file's diff as JSON, its hunks and all
    pub file: String,
}

/// One comment on a node's work: a thread's first, which holds the thread's target and state,
/// or a reply in a thread
///
/// A plan's comments share its partition, sorted by their numbers, so a node's threads and the
/// plan's are each read from one partition, and the next number is the last one's after it.
/// Each comment is written once, `if_absent`, and only a thread's first is written again, by
/// version, when the thread is marked. Its record is one JSON field, as a work record is, so
/// what a comment keeps can change without changing this table.
#[derive(
    Debug, Clone, PartialEq, Archive, Serialize, Deserialize, ShoalSortedTable, DeepSizeOf,
)]
#[rkyv(derive(Debug))]
#[shoal_table(db = "Reef")]
pub struct CommentRow {
    /// The project the plan belongs to
    #[shoal(partition)]
    pub project: String,
    /// The plan's name within its project
    #[shoal(partition)]
    pub plan: String,
    /// The comment's number in its plan, padded with zeros to ten digits so the partition sorts
    /// by it
    #[shoal(sort)]
    pub number: String,
    /// Bumped by every write of this row, so a later write can name the one it read
    #[shoal(filter)]
    pub version: u64,
    /// The comment as JSON, its plan and number left to the fields beside it
    pub record: String,
}

/// One terminal loop: the pane its session runs in, the project it feeds it from, the node it
/// holds and whether it is paused
///
/// Every loop shares one partition, sorted by its pane's key, so one pane keeps one loop, and a
/// node another loop holds is found by reading one partition. Its record is one JSON field, as a
/// work record is, so what a loop keeps can change without changing this table. A start writes
/// the row `if_absent`, every other change over the version read, and a stop deletes it by
/// version.
#[derive(
    Debug, Clone, PartialEq, Archive, Serialize, Deserialize, ShoalSortedTable, DeepSizeOf,
)]
#[rkyv(derive(Debug))]
#[shoal_table(db = "Reef")]
pub struct LoopRow {
    /// The listing partition, always [`LOOPS`]
    #[shoal(partition)]
    pub list: String,
    /// The pane's key, such as `zellij:reef:0`, which sorts the listing
    #[shoal(sort)]
    pub pane: String,
    /// Bumped by every write of this row, so a later write can name the one it read
    #[shoal(filter)]
    pub version: u64,
    /// The loop as JSON, its pane and version left to the fields beside it
    pub record: String,
}

/// One decision made on a node's work: a plan a session asked approval for, or questions it
/// asked, and what came of it
///
/// Each node's decisions share a partition, sorted by number, as its revisions do. Its record is
/// one JSON field, so what a decision keeps can change without changing this table. A new one is
/// written `if_absent`, and an answer to one kept already over the version read.
#[derive(
    Debug, Clone, PartialEq, Archive, Serialize, Deserialize, ShoalSortedTable, DeepSizeOf,
)]
#[rkyv(derive(Debug))]
#[shoal_table(db = "Reef")]
pub struct DecisionRow {
    /// The project the node's plan belongs to
    #[shoal(partition)]
    pub project: String,
    /// The node's name within its project, `plan/id`
    #[shoal(partition)]
    pub node: String,
    /// The decision's number on its node, padded with zeros to ten digits so the partition sorts
    /// by it
    #[shoal(sort)]
    pub number: String,
    /// Bumped by every write of this row, so a later write can name the one it read
    #[shoal(filter)]
    pub version: u64,
    /// The decision as JSON, its node and number left to the fields beside it
    pub record: String,
}

/// A user of reef: a name, and the hash of the password they sign in with
///
/// Every user shares one partition, sorted by name, as projects do. Its record is one JSON field,
/// so what a user keeps can change without changing this table. A user is added `if_absent`.
#[derive(
    Debug, Clone, PartialEq, Archive, Serialize, Deserialize, ShoalSortedTable, DeepSizeOf,
)]
#[rkyv(derive(Debug))]
#[shoal_table(db = "Reef")]
pub struct UserRow {
    /// The listing partition, always [`USERS`]
    #[shoal(partition)]
    pub list: String,
    /// The user's name, which sorts the listing
    #[shoal(sort)]
    pub name: String,
    /// Bumped by every write of this row, so a later write can name the one it read
    #[shoal(filter)]
    pub version: u64,
    /// The user as JSON, its password's argon2id hash among it, its name left to the field beside
    pub record: String,
}

/// A token that signs a user in, kept by its hash alone
///
/// Every token shares one partition, sorted by the SHA-256 of the token, so the token a request
/// sends is found by one get and never stored. A token is kept `if_absent` and revoked by a
/// delete over the version read.
#[derive(
    Debug, Clone, PartialEq, Archive, Serialize, Deserialize, ShoalSortedTable, DeepSizeOf,
)]
#[rkyv(derive(Debug))]
#[shoal_table(db = "Reef")]
pub struct TokenRow {
    /// The listing partition, always [`TOKENS`]
    #[shoal(partition)]
    pub list: String,
    /// The token's SHA-256, as 64 lowercase hex digits
    #[shoal(sort)]
    pub hash: String,
    /// Bumped by every write of this row, so a later write can name the one it read
    #[shoal(filter)]
    pub version: u64,
    /// What the token signs in as JSON: its user, its kind, its label and when it expires
    pub record: String,
}

/// The git remote a project was registered by, and what the service last fetched of it
///
/// Every remote shares one partition, sorted by its project's name, as projects do. A project
/// registered by its URL keeps its clone's path in its [`ProjectRow`], and this row beside it, so
/// projects needed no new field. Its record is one JSON field, so what a remote keeps can change
/// without changing this table.
#[derive(
    Debug, Clone, PartialEq, Archive, Serialize, Deserialize, ShoalSortedTable, DeepSizeOf,
)]
#[rkyv(derive(Debug))]
#[shoal_table(db = "Reef")]
pub struct RemoteRow {
    /// The listing partition, always [`REMOTES`]
    #[shoal(partition)]
    pub list: String,
    /// The name of the project it was registered for, which sorts the listing
    #[shoal(sort)]
    pub project: String,
    /// Bumped by every write of this row, so a later write can name the one it read
    #[shoal(filter)]
    pub version: u64,
    /// The remote as JSON: its URL, its branch, the clone's path, and the commit last fetched
    pub record: String,
}

/// The branch a plan follows: its docs are read at that branch
///
/// A project's plans' branches share its partition, sorted by plan name, so every plan's branch
/// is read with one partition, as the plans themselves are. A plan with no row follows its
/// project's own branch, as every plan did before this table, so `PlanRow` needed no new field.
/// Its record is one JSON field, so what it keeps can change without changing this table. A
/// branch is set `if_absent` for a plan that has none and over the version read to change it.
#[derive(
    Debug, Clone, PartialEq, Archive, Serialize, Deserialize, ShoalSortedTable, DeepSizeOf,
)]
#[rkyv(derive(Debug))]
#[shoal_table(db = "Reef")]
pub struct PlanBranchRow {
    /// The project the plan belongs to
    #[shoal(partition)]
    pub project: String,
    /// The plan's name within its project, which sorts the partition
    #[shoal(sort)]
    pub plan: String,
    /// Bumped by every write of this row, so a later write can name the one it read
    #[shoal(filter)]
    pub version: u64,
    /// What the plan follows as JSON: its branch, or none
    pub record: String,
}

/// One edit kept in a history: who made it, when, and what it changed of a node, a page or a
/// project's queue
///
/// Each subject's edits share a partition: a node's under `node/<plan>/<id>`, a page's under
/// `page/<plan>/<path>` and the queue's under [`QUEUE_SUBJECT`]. A plan's name and a node's id
/// never hold a `/`, so no two subjects share one, and a node removed and added again keeps one
/// history. The sort key counts down as time goes on, so a read with a limit takes the newest
/// edits first, and ends with a number the store drew when it opened, so a store opened again
/// within a millisecond of the last one's edit never takes its key. A row is written once and
/// never changed, so it has no version. Its record is one
/// JSON field, so what an edit keeps can change without changing this table.
#[derive(
    Debug, Clone, PartialEq, Archive, Serialize, Deserialize, ShoalSortedTable, DeepSizeOf,
)]
#[rkyv(derive(Debug))]
#[shoal_table(db = "Reef")]
pub struct EditRow {
    /// The project the subject belongs to
    #[shoal(partition)]
    pub project: String,
    /// What was edited: `node/<plan>/<id>`, `page/<plan>/<path>`, `note/<plan>/<name>`, `plan/<plan>`,
    /// [`QUEUE_SUBJECT`], [`PROJECT_SUBJECT`], [`LOOPS_SUBJECT`] or, under [`SERVER_PROJECT`],
    /// [`USERS_SUBJECT`]
    #[shoal(partition)]
    pub subject: String,
    /// `u64::MAX` less the edit's stamp, padded to twenty digits so the newest sorts first, then
    /// `.` and the store's random number in sixteen hex digits
    #[shoal(sort)]
    pub key: String,
    /// The edit as JSON: who made it, when, the version it left its subject at, and what it
    /// changed
    pub record: String,
}

/// One write to a plan's nodes or pages, kept plan-wide: when, who, which nodes and pages, and
/// which nodes it took to done (C119)
///
/// A plan's entries share its partition, keyed as its edits are, so the newest sorts first: its
/// last update is a get with a limit of one, and a window of time is the keys between two
/// stamps. An entry shares its key with the write's own [`EditRow`]s, and is written in the same
/// bundle as the first of them. A row is written once and never changed, so it has no version.
/// Its record is one JSON field, so what an entry keeps can change without changing this table.
#[derive(
    Debug, Clone, PartialEq, Archive, Serialize, Deserialize, ShoalSortedTable, DeepSizeOf,
)]
#[rkyv(derive(Debug))]
#[shoal_table(db = "Reef")]
pub struct ActivityRow {
    /// The project the plan belongs to
    #[shoal(partition)]
    pub project: String,
    /// The plan's name within its project
    #[shoal(partition)]
    pub plan: String,
    /// `u64::MAX` less the write's stamp, padded to twenty digits so the newest sorts first, then
    /// `.` and the store's random number in sixteen hex digits, as an [`EditRow`]'s key is
    #[shoal(sort)]
    pub key: String,
    /// The entry as JSON: when, who, whether it wrote the whole plan, the nodes and pages it
    /// touched, and the nodes it took to done
    pub record: String,
}

/// The docs a plan names: the folder or summary its book is read from (C122)
///
/// A project's plans' docs share its partition, sorted by plan name, so every plan's docs are
/// read with one partition, as the plans and their branches are. A plan with no row names no
/// docs, so its book is its root node, then its pages, as every plan's was before this table, so
/// `PlanRow` needed no new field. Its record is one JSON field, so what it keeps can change
/// without changing this table. It is set `if_absent` for a plan that has none and over the
/// version read to change it.
#[derive(
    Debug, Clone, PartialEq, Archive, Serialize, Deserialize, ShoalSortedTable, DeepSizeOf,
)]
#[rkyv(derive(Debug))]
#[shoal_table(db = "Reef")]
pub struct PlanDocsRow {
    /// The project the plan belongs to
    #[shoal(partition)]
    pub project: String,
    /// The plan's name within its project, which sorts the partition
    #[shoal(sort)]
    pub plan: String,
    /// Bumped by every write of this row, so a later write can name the one it read
    #[shoal(filter)]
    pub version: u64,
    /// What the plan names as JSON: its docs, or none
    pub record: String,
}

/// One of a node's attachments: a screenshot or cast kept with it (C133)
///
/// A node's attachments share its partition, keyed by project and `plan/id` as its revisions
/// are and sorted by name, so they are listed by reading one partition. The bytes are an object
/// in the [`Attachments`] bucket, which the record names by its path, and the row is written
/// after the object, so an attachment that lists has its bytes. A put of a name already kept
/// writes over the version read, and a removal deletes over it. Its record is one JSON field, so
/// what it keeps can change without changing this table.
#[derive(
    Debug, Clone, PartialEq, Archive, Serialize, Deserialize, ShoalSortedTable, DeepSizeOf,
)]
#[rkyv(derive(Debug))]
#[shoal_table(db = "Reef")]
pub struct AttachmentRow {
    /// The project the node's plan belongs to
    #[shoal(partition)]
    pub project: String,
    /// The node's name within its project, `plan/id`
    #[shoal(partition)]
    pub node: String,
    /// The attachment's name, which sorts the partition
    #[shoal(sort)]
    pub name: String,
    /// Bumped by every write of this row, so a later write can name the one it read
    #[shoal(filter)]
    pub version: u64,
    /// The attachment as JSON: its kind, size, SHA-256, object, author and when
    pub record: String,
}

/// Names the bucket attachments' bytes are kept in (C133)
///
/// A marker, whose name is the bucket's: a shoal node binds `Attachments` to a pool, which the
/// in-process pool does itself ([`crate::pool::shoal_conf`]).
pub struct Attachments;

/// One test run that ended on a node: its summary, kept with the node after the service lets
/// go of it in memory (C108)
///
/// A node's runs share its partition, sorted by the run's id, which its client named, so a run
/// opened again after a restart writes over its own row rather than adding one. A row is written
/// over whatever is stored under its key, so it has no version. Its record is one JSON field, the
/// run as a listing gives it, each failure's name kept and its output left out.
#[derive(
    Debug, Clone, PartialEq, Archive, Serialize, Deserialize, ShoalSortedTable, DeepSizeOf,
)]
#[rkyv(derive(Debug))]
#[shoal_table(db = "Reef")]
pub struct TestRunRow {
    /// The project whose tests it ran
    #[shoal(partition)]
    pub project: String,
    /// The node its checkout was on, `plan/id`
    #[shoal(partition)]
    pub node: String,
    /// The run's id
    #[shoal(sort)]
    pub run: String,
    /// The run as JSON, as a listing gives it
    pub record: String,
}

/// A project's last finished run of one command, which a later run of it is estimated from
/// (C108)
///
/// A project's commands share its partition, sorted by the command as JSON, at most 64 of them,
/// the one whose run ended longest ago let go past it. A row is written over whatever is stored
/// under its key, so it has no version. Its record is one JSON field, the run as a listing gives
/// it.
#[derive(
    Debug, Clone, PartialEq, Archive, Serialize, Deserialize, ShoalSortedTable, DeepSizeOf,
)]
#[rkyv(derive(Debug))]
#[shoal_table(db = "Reef")]
pub struct TestCommandRow {
    /// The project whose tests it ran
    #[shoal(partition)]
    pub project: String,
    /// The command, its program first, as a JSON array
    #[shoal(sort)]
    pub command: String,
    /// The run as JSON, as a listing gives it
    pub record: String,
}

/// A test result's sort key: its last path segment, then its package, target and name, each
/// after a tab, which none of them holds but a target's space
///
/// # Arguments
///
/// * `leaf` - The test's last path segment
/// * `package` - Its package
/// * `target` - Its target
/// * `name` - Its name
pub fn test_result_key(leaf: &str, package: &str, target: &str, name: &str) -> String {
    format!("{leaf}\t{package}\t{target}\t{name}")
}

/// The range of test result keys whose last path segment is one: from it and a tab to it and
/// the character after a tab, a newline, which no key holds
///
/// # Arguments
///
/// * `leaf` - The tests' last path segment
pub fn test_leaf_range(leaf: &str) -> (String, String) {
    (format!("{leaf}\t"), format!("{leaf}\n"))
}

/// A test's last result on a node: how it ended in the latest run on the node's checkout that
/// ran it (C108)
///
/// A node's results share its partition, sorted by the test's last path segment, then its
/// package, target and name, tab-separated, so the results a criterion's test could be are one
/// range of the partition. A row is written over whatever is stored under its key, so it has no
/// version. Its record is one JSON field: the test, how it ended, and the run that found it.
#[derive(
    Debug, Clone, PartialEq, Archive, Serialize, Deserialize, ShoalSortedTable, DeepSizeOf,
)]
#[rkyv(derive(Debug))]
#[shoal_table(db = "Reef")]
pub struct TestResultRow {
    /// The project whose tests it ran
    #[shoal(partition)]
    pub project: String,
    /// The node its run's checkout was on, `plan/id`
    #[shoal(partition)]
    pub node: String,
    /// `<last segment>\t<package>\t<target>\t<name>`
    #[shoal(sort)]
    pub key: String,
    /// The result as JSON
    pub record: String,
}

/// The preferences an admin set for everyone working a project, or one plan of it (C151)
///
/// A project's rows share its partition, sorted by plan, the row for its every plan under the
/// empty name, which no plan has, so everything set for everyone working a plan of it is read with
/// one partition, as its plans and their branches and docs are. `ProjectRow` and `PlanRow` have
/// no JSON field, so this is a table of its own, and a project or plan with no row has none set.
/// Its record is one JSON field, so what it keeps can change without changing this table. It is
/// written `if_absent` for a project or plan that has none and over the version read to change it.
#[derive(
    Debug, Clone, PartialEq, Archive, Serialize, Deserialize, ShoalSortedTable, DeepSizeOf,
)]
#[rkyv(derive(Debug))]
#[shoal_table(db = "Reef")]
pub struct EveryonePreferencesRow {
    /// The project they are set in
    #[shoal(partition)]
    pub project: String,
    /// The plan they are set for within it, or empty for the project's every plan, which sorts
    /// the partition
    #[shoal(sort)]
    pub plan: String,
    /// Bumped by every write of this row, so a later write can name the one it read
    #[shoal(filter)]
    pub version: u64,
    /// Every preference set there for everyone, as JSON
    pub record: String,
}

/// One of a plan's notes: a fact a session or a user wants the next to know (C167), or one of a
/// project's or a user's own (C168)
///
/// A plan's notes share its partition, sorted by name, so the plan's are read as one partition,
/// as its comments are. A project's own notes, which every plan of it reads, sit under
/// [`EVERY_PLAN`], and a user's own under [`SERVER_PROJECT`] with their name in the plan's place,
/// neither of which a plan's partition can be, so neither needed a table of its own. The note is
/// one JSON field, its body with it, as a node's spec is, so a key a note gains later changes no
/// table. It is written `if_absent` when new and over the version read to change it, and is
/// deleted over that version too.
#[derive(
    Debug, Clone, PartialEq, Archive, Serialize, Deserialize, ShoalSortedTable, DeepSizeOf,
)]
#[rkyv(derive(Debug))]
#[shoal_table(db = "Reef")]
pub struct NoteRow {
    /// The project the plan belongs to, or [`SERVER_PROJECT`] for a user's own notes
    #[shoal(partition)]
    pub project: String,
    /// The plan's name within its project, [`EVERY_PLAN`] for the project's own notes, or the
    /// user's name for their own
    #[shoal(partition)]
    pub plan: String,
    /// The note's name, unique in its partition, which sorts it
    #[shoal(sort)]
    pub name: String,
    /// Bumped by every write of this row, so a later write can name the one it read
    #[shoal(filter)]
    pub version: u64,
    /// The note as JSON: its keys and its body, its name with them
    pub spec: String,
}

/// One of a plan's items as its promotion keeps it, or under [`EVERY_PLAN`] one of its project's
/// register entries (C174)
///
/// Under a plan, a row is keyed by its item's link, `note:<name>`, `node:<ID>` or a page's path.
/// It keeps a page's flag to promote it when the plan merges, the version of the project's note
/// or page the plan's was forked from or last promoted to, and once a merge listed the item, its
/// review: why it was listed and whether it was promoted or left. Under [`EVERY_PLAN`], which no
/// plan's name can be, a row is a feature or an issue a plan promoted, keyed `<plan>/<ID>`, so
/// removing the plan leaves it. Either is one JSON field, so neither needed a table of its own,
/// and a key either gains later changes no table. It is written `if_absent` when new and over the
/// version read to change it.
#[derive(
    Debug, Clone, PartialEq, Archive, Serialize, Deserialize, ShoalSortedTable, DeepSizeOf,
)]
#[rkyv(derive(Debug))]
#[shoal_table(db = "Reef")]
pub struct PromotionRow {
    /// The project the plan belongs to
    #[shoal(partition)]
    pub project: String,
    /// The plan's name within its project, or [`EVERY_PLAN`] for the project's register entries
    #[shoal(partition)]
    pub plan: String,
    /// The item's link, or a register entry's `<plan>/<ID>`, unique in its partition, which sorts
    /// it
    #[shoal(sort)]
    pub key: String,
    /// Bumped by every write of this row, so a later write can name the one it read
    #[shoal(filter)]
    pub version: u64,
    /// What it keeps, as JSON
    pub spec: String,
}

/// Names the bucket the model a search by meaning embeds with is kept in (C178)
///
/// A marker, whose name is the bucket's: a shoal node binds `Models` to a pool, which the
/// in-process pool does itself ([`crate::pool::shoal_conf`]). Each of the model's files is kept as
/// chunks small enough for a pool that keeps every object inline.
pub struct Models;

/// The partitions each scope's vectors are spread over, so no one is read as more than a frame
/// holds: shoal/scans' 26 MiB are about 1.6 MiB a partition
pub const VECTOR_SHARDS: u64 = 16;

/// One document's vectors, a vector of each of its windows, as a search by meaning ranks it
/// (C178)
///
/// A document is kept under its scope as a project's index keys it, by its link: a plan's own
/// under its project and plan, the project's under its project and `""`, and a user's own under
/// `""` and the user, as their notes are, since every project's index holds them. Each scope's
/// documents are spread over [`VECTOR_SHARDS`] partitions by a hash of the link, which a read of
/// the scope reads each of. A row is written over whatever is stored under its key, so it has no
/// version: it says which model embedded it and the hash of the text it was cut from, and a row
/// that names another model or text is embedded again.
#[derive(
    Debug, Clone, PartialEq, Archive, Serialize, Deserialize, ShoalSortedTable, DeepSizeOf,
)]
#[rkyv(derive(Debug))]
#[shoal_table(db = "Reef")]
pub struct VectorRow {
    /// The project the document is kept in, or `""` for a user's own
    #[shoal(partition)]
    pub project: String,
    /// The plan's name within its project, `""` for the project's own, or the user's name
    #[shoal(partition)]
    pub scope: String,
    /// Which of the scope's partitions it is in, by a hash of its link
    #[shoal(partition)]
    pub shard: u64,
    /// The document's link, unique in its scope, which sorts the partition
    #[shoal(sort)]
    pub link: String,
    /// The model that embedded it, its name and revision
    pub model: String,
    /// The hash of the model and the text its windows were cut from
    pub hash: u64,
    /// Each window's vector, one after another
    pub vectors: Vec<f32>,
}

/// The partitions each project's code blobs and commits are spread over, by their ids' first
/// byte, so a project's rows are listed a partition at a time and none outgrows a frame (C186)
pub const CODE_SHARDS: u64 = 256;

/// One file's blob in a project's code: its text and its items, as one walker's version found
/// them (C186)
///
/// A project's blobs are spread over [`CODE_SHARDS`] partitions by their id's first byte, sorted
/// by `<blob>/<version>`, the walker's version padded to four digits, so a walker that changes
/// keeps its own rows beside an older one's. A blob's content never changes, so a row is written
/// over whatever is stored under its key and has no version. Its record is one JSON field: the
/// text, the items and why it has none.
#[derive(
    Debug, Clone, PartialEq, Archive, Serialize, Deserialize, ShoalSortedTable, DeepSizeOf,
)]
#[rkyv(derive(Debug))]
#[shoal_table(db = "Reef")]
pub struct CodeBlobRow {
    /// The project whose code it is
    #[shoal(partition)]
    pub project: String,
    /// Which of the project's partitions it is in, by its id's first byte
    #[shoal(partition)]
    pub shard: u64,
    /// `<blob>/<version>`
    #[shoal(sort)]
    pub key: String,
    /// The blob as JSON
    pub record: String,
}

/// A code blob row's keys alone, for asking which blobs a project lacks without reading their
/// text (C186)
#[derive(Debug, Clone, PartialEq, Archive, Serialize, Deserialize, ShoalProjection)]
#[rkyv(derive(Debug))]
#[shoal_projection(table = "CodeBlobRow")]
pub struct CodeBlobKey {
    /// The project whose code it is
    #[shoal(partition)]
    pub project: String,
    /// Which of the project's partitions it is in
    #[shoal(partition)]
    pub shard: u64,
    /// `<blob>/<version>`
    pub key: String,
}

/// One commit of a project's code: its parents, and each of its files' paths, blobs and module
/// paths (C186)
///
/// A project's commits are spread over [`CODE_SHARDS`] partitions by their id's first byte,
/// sorted by id. A commit ingested again, by a newer walker, is written over the one stored. Its
/// record is one JSON field: the commit, when it was ingested and by whom.
#[derive(
    Debug, Clone, PartialEq, Archive, Serialize, Deserialize, ShoalSortedTable, DeepSizeOf,
)]
#[rkyv(derive(Debug))]
#[shoal_table(db = "Reef")]
pub struct CodeCommitRow {
    /// The project whose code it is
    #[shoal(partition)]
    pub project: String,
    /// Which of the project's partitions it is in, by its id's first byte
    #[shoal(partition)]
    pub shard: u64,
    /// The commit's id
    #[shoal(sort)]
    pub sha: String,
    /// The commit as JSON
    pub record: String,
}

/// A code commit row's keys alone, for listing a project's commits without reading their files
/// (C186)
#[derive(Debug, Clone, PartialEq, Archive, Serialize, Deserialize, ShoalProjection)]
#[rkyv(derive(Debug))]
#[shoal_projection(table = "CodeCommitRow")]
pub struct CodeCommitKey {
    /// The project whose code it is
    #[shoal(partition)]
    pub project: String,
    /// Which of the project's partitions it is in
    #[shoal(partition)]
    pub shard: u64,
    /// The commit's id
    pub sha: String,
}

/// The newest commit ingested on one of a project's branches (C186)
///
/// A project's branches share its partition, sorted by name, as its plans' branches do. The
/// latest ingest on a branch wins, so a row is written over whatever is stored under its key and
/// has no version. Its record is one JSON field: the commit, when and by whom.
#[derive(
    Debug, Clone, PartialEq, Archive, Serialize, Deserialize, ShoalSortedTable, DeepSizeOf,
)]
#[rkyv(derive(Debug))]
#[shoal_table(db = "Reef")]
pub struct CodeBranchRow {
    /// The project whose code it is
    #[shoal(partition)]
    pub project: String,
    /// The branch, without `refs/heads/`
    #[shoal(sort)]
    pub branch: String,
    /// The branch's newest commit as JSON
    pub record: String,
}

/// The sort key of one section's ties: its home, its page's or doc's path and its anchor, a
/// newline apart, so one page's or doc's sections are one range and a plan page and a repo file
/// at one path never share rows (C187)
///
/// # Arguments
///
/// * `home` - Where the page is: `page` or `repo`
/// * `path` - The page's or the doc's path
/// * `anchor` - The section's anchor, `""` for the text before the first heading
pub fn tie_key(home: &str, path: &str, anchor: &str) -> String {
    format!("{home}\n{path}\n{anchor}")
}

/// The range of the sort keys of one page's or doc's sections' ties: from its own prefix to the
/// next character after the newline that ends it (C187)
///
/// # Arguments
///
/// * `home` - Where the page is: `page` or `repo`
/// * `path` - The page's or the doc's path
pub fn tie_range(home: &str, path: &str) -> (String, String) {
    (format!("{home}\n{path}\n"), format!("{home}\n{path}\u{b}"))
}

/// One file's edges out of its items at a commit, kept once by its content's id, at one
/// resolver's version (C192)
///
/// A project's edge sets are spread over [`CODE_SHARDS`] partitions by their id's first byte,
/// sorted by `<id>/<version>`, the resolver's version padded to four digits, as its blobs are. A
/// set's content never changes, so a row is written over whatever is stored under its key and
/// has no version. Its record is one JSON field: the set's edges.
#[derive(
    Debug, Clone, PartialEq, Archive, Serialize, Deserialize, ShoalSortedTable, DeepSizeOf,
)]
#[rkyv(derive(Debug))]
#[shoal_table(db = "Reef")]
pub struct CodeEdgesRow {
    /// The project whose code it is
    #[shoal(partition)]
    pub project: String,
    /// Which of the project's partitions it is in, by its id's first byte
    #[shoal(partition)]
    pub shard: u64,
    /// `<id>/<version>`
    #[shoal(sort)]
    pub key: String,
    /// The set as JSON
    pub record: String,
}

/// An edge set row's keys alone, for asking which sets a project lacks without reading their
/// edges (C192)
#[derive(Debug, Clone, PartialEq, Archive, Serialize, Deserialize, ShoalProjection)]
#[rkyv(derive(Debug))]
#[shoal_projection(table = "CodeEdgesRow")]
pub struct CodeEdgesKey {
    /// The project whose code it is
    #[shoal(partition)]
    pub project: String,
    /// Which of the project's partitions it is in
    #[shoal(partition)]
    pub shard: u64,
    /// `<id>/<version>`
    pub key: String,
}

/// One commit's edges: each of its files' edge set's id, by the file's path (C192)
///
/// A project's commits' edges are spread over [`CODE_SHARDS`] partitions by the commit's id's
/// first byte, sorted by id, as its commits are. A commit's edges put again, by a newer resolver,
/// are written over those stored. Its record is one JSON field: the resolver's version and each
/// file's set.
#[derive(
    Debug, Clone, PartialEq, Archive, Serialize, Deserialize, ShoalSortedTable, DeepSizeOf,
)]
#[rkyv(derive(Debug))]
#[shoal_table(db = "Reef")]
pub struct CodeCommitEdgesRow {
    /// The project whose code it is
    #[shoal(partition)]
    pub project: String,
    /// Which of the project's partitions it is in, by its commit's id's first byte
    #[shoal(partition)]
    pub shard: u64,
    /// The commit's id
    #[shoal(sort)]
    pub sha: String,
    /// The commit's edges as JSON
    pub record: String,
}

/// A commit's edges row's keys alone, for listing a project's without reading them (C192)
#[derive(Debug, Clone, PartialEq, Archive, Serialize, Deserialize, ShoalProjection)]
#[rkyv(derive(Debug))]
#[shoal_projection(table = "CodeCommitEdgesRow")]
pub struct CodeCommitEdgesKey {
    /// The project whose code it is
    #[shoal(partition)]
    pub project: String,
    /// Which of the project's partitions it is in
    #[shoal(partition)]
    pub shard: u64,
    /// The commit's id
    pub sha: String,
}

/// One row of a commit's tests' reach: the commit's own, saying how many tests it holds, or
/// one test fn's, the items it reaches (C195)
///
/// A project's reach shares its partition, sorted by [`reach_key`], so one commit's rows are one
/// range, its own row first. Only the commits that are a branch's newest keep theirs, so the
/// partition holds a few commits'. A row is written over whatever its key holds, so it has no
/// version. Its record is one JSON field: for the commit's row, the walk's and the edges'
/// versions and the count of its tests' rows; for a test's, its reached items by file.
#[derive(
    Debug, Clone, PartialEq, Archive, Serialize, Deserialize, ShoalSortedTable, DeepSizeOf,
)]
#[rkyv(derive(Debug))]
#[shoal_table(db = "Reef")]
pub struct CodeReachRow {
    /// The project whose code it is
    #[shoal(partition)]
    pub project: String,
    /// `<sha>` for the commit's own row, `<sha>\n<file>\n<name>` for one test fn's
    #[shoal(sort)]
    pub key: String,
    /// The row as JSON
    pub record: String,
}

/// A reach row's keys alone, for finding the commits a project keeps reach for without reading
/// it (C195)
#[derive(Debug, Clone, PartialEq, Archive, Serialize, Deserialize, ShoalProjection)]
#[rkyv(derive(Debug))]
#[shoal_projection(table = "CodeReachRow")]
pub struct CodeReachKey {
    /// The project whose code it is
    #[shoal(partition)]
    pub project: String,
    /// `<sha>` or `<sha>\n<file>\n<name>`
    pub key: String,
}

/// The sort key of a reach row: the commit's id alone for its own row, or then a test fn's file
/// and name, a newline apart (C195)
///
/// # Arguments
///
/// * `sha` - The commit's id
/// * `test` - The test fn's file and name, or `None` for the commit's own row
///
/// # Examples
///
/// ```
/// use reef_service::schema::reach_key;
///
/// assert_eq!(reach_key("7a66", None), "7a66");
/// assert_eq!(reach_key("7a66", Some(("src/lib.rs", "tests::works"))), "7a66\nsrc/lib.rs\ntests::works");
/// ```
pub fn reach_key(sha: &str, test: Option<(&str, &str)>) -> String {
    match test {
        Some((file, name)) => format!("{sha}\n{file}\n{name}"),
        None => sha.to_string(),
    }
}

/// The range of the sort keys of one commit's reach rows: from its id to the next character
/// after the newline its tests' keys follow it with (C195)
///
/// # Arguments
///
/// * `sha` - The commit's id
pub fn reach_range(sha: &str) -> (String, String) {
    (sha.to_string(), format!("{sha}\u{b}"))
}

/// One row of a commit's coverage map: the commit's own, saying how many tests it holds, or one
/// test's, the items it ran (C196)
///
/// A project's maps share its partition, sorted by [`coverage_key`], so one commit's rows are
/// one range, its own row first. Only each branch's newest map is kept, so the partition holds a
/// few commits'. A row is written over whatever its key holds, so it has no version. Its record
/// is one JSON field: for the commit's row, its branch, its worktree, its run, when and by whom
/// it was kept and the count of its tests' rows; for a test's, its own fn and its items by file.
#[derive(
    Debug, Clone, PartialEq, Archive, Serialize, Deserialize, ShoalSortedTable, DeepSizeOf,
)]
#[rkyv(derive(Debug))]
#[shoal_table(db = "Reef")]
pub struct CodeCoverageRow {
    /// The project whose code it is
    #[shoal(partition)]
    pub project: String,
    /// `<sha>` for the commit's own row, `<sha>\n<binary>\n<test>` for one test's
    #[shoal(sort)]
    pub key: String,
    /// The row as JSON
    pub record: String,
}

/// A coverage row's keys alone, for finding the commits a project keeps maps for without
/// reading them (C196)
#[derive(Debug, Clone, PartialEq, Archive, Serialize, Deserialize, ShoalProjection)]
#[rkyv(derive(Debug))]
#[shoal_projection(table = "CodeCoverageRow")]
pub struct CodeCoverageKey {
    /// The project whose code it is
    #[shoal(partition)]
    pub project: String,
    /// `<sha>` or `<sha>\n<binary>\n<test>`
    pub key: String,
}

/// The sort key of a coverage row: the commit's id alone for its own row, or then a test's
/// binary's id and its name, a newline apart (C196)
///
/// # Arguments
///
/// * `sha` - The commit's id
/// * `test` - The test's binary's id and its name, or `None` for the commit's own row
///
/// # Examples
///
/// ```
/// use reef_service::schema::coverage_key;
///
/// assert_eq!(coverage_key("7a66", None), "7a66");
/// assert_eq!(coverage_key("7a66", Some(("fixture", "tests::adds"))), "7a66\nfixture\ntests::adds");
/// ```
pub fn coverage_key(sha: &str, test: Option<(&str, &str)>) -> String {
    match test {
        Some((binary, name)) => format!("{sha}\n{binary}\n{name}"),
        None => sha.to_string(),
    }
}

/// The range of the sort keys of one commit's coverage rows: from its id to the next character
/// after the newline its tests' keys follow it with (C196)
///
/// # Arguments
///
/// * `sha` - The commit's id
pub fn coverage_range(sha: &str) -> (String, String) {
    (sha.to_string(), format!("{sha}\u{b}"))
}

/// One section's ties, as the writer's checkout stamped them: a section of one of a plan's pages
/// or repo docs, or of a project's own pages (C187)
///
/// A plan's sections share its partition, and a project's own pages' are under the empty plan's
/// name, sorted by [`tie_key`], so one page's or doc's sections are one range. A row is written
/// over whatever its key holds, so it has no version. Its record is one JSON field: the commit it
/// was stamped at, its text's fingerprint, its ties, when and by whom.
#[derive(
    Debug, Clone, PartialEq, Archive, Serialize, Deserialize, ShoalSortedTable, DeepSizeOf,
)]
#[rkyv(derive(Debug))]
#[shoal_table(db = "Reef")]
pub struct TieRow {
    /// The project whose pages or repo the section is in
    #[shoal(partition)]
    pub project: String,
    /// The plan whose page or doc it is, or `""` for a project's own page
    #[shoal(partition)]
    pub plan: String,
    /// `<home>\n<path>\n<anchor>`
    #[shoal(sort)]
    pub key: String,
    /// The section's stamp as JSON
    pub record: String,
}

/// reef's database
///
/// With `embedded` this is the full schema, which also generates the client. Without it only the
/// client half is generated, and the field types are read for their names alone.
#[cfg_attr(feature = "embedded", shoal::db)]
#[cfg_attr(not(feature = "embedded"), shoal::db(client))]
pub struct Reef {
    /// Every project, in one partition
    pub projects: PersistentSortedTable<ProjectRow, FileSystem>,
    /// Each project's plans and their pointers to their current revisions
    pub plans: PersistentSortedTable<PlanRow, FileSystem>,
    /// Each revision's nodes
    #[shoal(projections(NodeKey))]
    pub nodes: PersistentSortedTable<NodeRow, FileSystem>,
    /// Each project's queue, by rank
    pub queue: PersistentSortedTable<QueueRow, FileSystem>,
    /// Each revision's pages
    #[shoal(projections(PageKey))]
    pub pages: PersistentSortedTable<PageRow, FileSystem>,
    /// Each project's work records, by node
    pub work: PersistentSortedTable<WorkRow, FileSystem>,
    /// Each node's captured revisions, by number
    pub revisions: PersistentSortedTable<RevisionRow, FileSystem>,
    /// Each revision's files, by path
    pub revision_files: PersistentSortedTable<RevisionFileRow, FileSystem>,
    /// Each plan's comments, by number
    pub comments: PersistentSortedTable<CommentRow, FileSystem>,
    /// Every terminal loop, by pane
    pub loops: PersistentSortedTable<LoopRow, FileSystem>,
    /// Each node's decisions, by number
    pub decisions: PersistentSortedTable<DecisionRow, FileSystem>,
    /// Every user, by name
    pub users: PersistentSortedTable<UserRow, FileSystem>,
    /// Every token, by its hash
    pub tokens: PersistentSortedTable<TokenRow, FileSystem>,
    /// Every project's git remote, by project
    pub remotes: PersistentSortedTable<RemoteRow, FileSystem>,
    /// Each node's, page's and queue's edits, newest first
    pub edits: PersistentSortedTable<EditRow, FileSystem>,
    /// Each project's plans' branches, by plan
    pub plan_branches: PersistentSortedTable<PlanBranchRow, FileSystem>,
    /// Each plan's writes to its nodes and pages, newest first
    pub activity: PersistentSortedTable<ActivityRow, FileSystem>,
    /// Each project's plans' docs, by plan
    pub plan_docs: PersistentSortedTable<PlanDocsRow, FileSystem>,
    /// Each node's attachments, by name
    pub attachments: PersistentSortedTable<AttachmentRow, FileSystem>,
    /// The attachments' bytes, an object each
    pub attachment_bytes: Bucket<Attachments>,
    /// Each node's runs that ended, by run
    pub test_runs: PersistentSortedTable<TestRunRow, FileSystem>,
    /// Each project's last finished run of each command, by command
    pub test_commands: PersistentSortedTable<TestCommandRow, FileSystem>,
    /// Each node's tests' last results, by test
    pub test_results: PersistentSortedTable<TestResultRow, FileSystem>,
    /// Each project's preferences for everyone working it or one of its plans, by plan
    pub everyone_preferences: PersistentSortedTable<EveryonePreferencesRow, FileSystem>,
    /// Each plan's notes, by name
    pub notes: PersistentSortedTable<NoteRow, FileSystem>,
    /// Each plan's items as its promotion keeps them, and each project's register entries
    pub promotions: PersistentSortedTable<PromotionRow, FileSystem>,
    /// Each document's vectors, by link, a scope's spread over its shards
    pub vectors: PersistentSortedTable<VectorRow, FileSystem>,
    /// The model a search by meaning embeds with, its files' chunks an object each
    pub model_bytes: Bucket<Models>,
    /// Each project's code blobs, by id and walker version, spread over its shards (C186)
    #[shoal(projections(CodeBlobKey))]
    pub code_blobs: PersistentSortedTable<CodeBlobRow, FileSystem>,
    /// Each project's code commits, by id, spread over its shards
    #[shoal(projections(CodeCommitKey))]
    pub code_commits: PersistentSortedTable<CodeCommitRow, FileSystem>,
    /// Each project's branches' newest ingested commits, by branch
    pub code_branches: PersistentSortedTable<CodeBranchRow, FileSystem>,
    /// Each plan's pages' and repo docs' sections' ties, and each project's own pages', by home,
    /// path and anchor (C187)
    pub ties: PersistentSortedTable<TieRow, FileSystem>,
    /// Each project's code's edge sets, by id and resolver version, spread over its shards
    /// (C192)
    #[shoal(projections(CodeEdgesKey))]
    pub code_edges: PersistentSortedTable<CodeEdgesRow, FileSystem>,
    /// Each project's code commits' edges, by id, spread over its shards
    #[shoal(projections(CodeCommitEdgesKey))]
    pub code_commit_edges: PersistentSortedTable<CodeCommitEdgesRow, FileSystem>,
    /// Each project's branches' newest commits' tests' reach, by commit then test (C195)
    #[shoal(projections(CodeReachKey))]
    pub code_reach: PersistentSortedTable<CodeReachRow, FileSystem>,
    /// Each project's branches' newest coverage maps, by commit then test (C196)
    #[shoal(projections(CodeCoverageKey))]
    pub code_coverage: PersistentSortedTable<CodeCoverageRow, FileSystem>,
}

#[cfg(test)]
mod tests {
    use super::ReefClient;
    use shoal::shared::traits::QuerySupport;

    /// The schema's structural id, which moves with any change to a row, a table or a projection
    const SCHEMA_ID: u64 = 13275541699504036764;

    /// Each table's fingerprint, in the order the schema serves them
    const TABLES: &[(&str, u64)] = &[
        ("ProjectRow", 12832186597557680855),
        ("PlanRow", 15730717529105804003),
        ("NodeRow", 1919551679666722412),
        ("QueueRow", 7438970626929457281),
        ("PageRow", 13886911418170667521),
        ("WorkRow", 606948397267046790),
        ("RevisionRow", 17497476575540100941),
        ("RevisionFileRow", 2270476186678581084),
        ("CommentRow", 11872189191251839750),
        ("LoopRow", 8656995277351789761),
        ("DecisionRow", 18226743367225770895),
        ("UserRow", 15958980047123333854),
        ("TokenRow", 10275253647765591281),
        ("RemoteRow", 9724887961174009599),
        ("EditRow", 1157834751091248219),
        ("PlanBranchRow", 17338340728770613526),
        ("ActivityRow", 13988560892749056052),
        ("PlanDocsRow", 12682439399945079619),
        ("AttachmentRow", 1576542841664471190),
        ("AttachmentsObjectMeta", 17679393055863842051),
        ("AttachmentsStripeMeta", 12927408313280496807),
        ("TestRunRow", 7978644366094286656),
        ("TestCommandRow", 3694533156267621629),
        ("TestResultRow", 8768171402221759816),
        ("EveryonePreferencesRow", 2207494900162429368),
        ("NoteRow", 4746588826322137848),
        ("PromotionRow", 14642083716420702528),
        ("VectorRow", 12141642720004639779),
        ("ModelsObjectMeta", 1000765985267623547),
        ("ModelsStripeMeta", 14119576686835241584),
        ("CodeBlobRow", 13506515406486828351),
        ("CodeCommitRow", 8146536155264794391),
        ("CodeBranchRow", 10922462576129420938),
        ("TieRow", 9080711189678791193),
        ("CodeEdgesRow", 1460001078317712829),
        ("CodeCommitEdgesRow", 534292377801980033),
        ("CodeReachRow", 17821793513122839864),
        ("CodeCoverageRow", 18424125884414276561),
    ];

    /// The schema is pinned, so changing it is a deliberate act that needs a fresh data directory
    ///
    /// Shoal can't migrate a table yet, so a row that changes shape can't be read from a data
    /// directory written before it. The pin leaves out shoal's protocol version, which
    /// `SCHEMA_FINGERPRINT` folds in, so a shoal bump that keeps every row moves nothing here. It
    /// runs in both builds, so the client half and the whole schema are shown to agree.
    #[test]
    fn fingerprint_is_pinned() {
        // the structure of the whole schema
        assert_eq!(
            <ReefClient as QuerySupport>::SCHEMA_ID,
            SCHEMA_ID,
            "reef's schema moved: a changed row needs a fresh data directory, then a new pin"
        );
        // and each table, so a failure says which one moved
        assert_eq!(
            <ReefClient as QuerySupport>::table_fingerprints(),
            TABLES,
            "a table of reef's schema moved: it needs a fresh data directory, then a new pin"
        );
    }
}
