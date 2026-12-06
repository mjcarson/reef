//! reef's JSON API: the service's data types, and the requests, answers and changes its routes
//! carry
//!
//! `reef-service` keeps plans in shoal and checks every write against the whole plan. Its JSON
//! API is a plain axum router the CLI, the MCP server and the hooks call, so none of them depends
//! on the app's server functions or on shoal. These are the types both sides speak, and they are
//! the service's own: a [`NodeWrite`] given to the service is the one a client sends.
//!
//! - **Nodes** ([`node`]): a node as read, as written, as put and as removed, what came of a
//!   batch or a whole-plan write, a plan's listing, and a spec's inline members lifted out.
//! - **Projects and plans** ([`project`]): a project and the repo its plans describe, a plan and
//!   the revision readers load, and the requests that add them.
//! - **Attachments** ([`attachment`]): the screenshots and casts kept with a node, as a listing
//!   tells them, and what came of a put or a removal of one.
//! - **Pages** ([`page`]): a plan's own markdown docs, as read and as written, an edit of one,
//!   what came of it, and the paths a page can have.
//! - **Notes** ([`note`]): the facts a plan keeps beside its work, as read, an edit of one, and
//!   what came of it.
//! - **Promotion** ([`promotion`]): what a plan's merge moves to its project, the items it
//!   leaves to promote or leave, and the register entries a project keeps (C174).
//! - **Search** ([`search`]): a search of a project's knowledge, its filters, and its hits, each
//!   with its link and a snippet (C171).
//! - **Grep** ([`grep`]): a pattern matched line by line over the same knowledge, as ripgrep
//!   matches, and each document's matched lines and their context (C172).
//! - **The queue** ([`queue`]): a project's order of work, where an edit puts an entry, and
//!   what came of one.
//! - **Work records** ([`work`]): where a node's work happens and what it started from, as
//!   `reef start` read it from the node's checkout, and the SHAs each capture since read.
//! - **Revisions** ([`revision`]): each capture of a node's changes, its files, hunks and lines,
//!   and the anchor a comment names a line by.
//! - **Diffs** (`diff`, with the `diff` feature): two texts diffed into hunks as `git diff` cuts
//!   them, for a capture and for a tied item's change since its stamp (C191).
//! - **Outlines** ([`outline`]): the items of a file's code a revision changed, which item each
//!   line is, and the groups the app draws them in.
//! - **Code** ([`code`]): a commit's code as an ingest sends it (C186): each file's items by its
//!   blob, their fingerprints, each commit's files, and the newest commit ingested on a branch.
//! - **Values** ([`values`]): what a blob's fns do with their values, each call's slots' reads,
//!   each binder's and each return point's, for following a value through its calls (C210).
//! - **Comments** ([`comment`]): threads on a line of a node's revision or on the node as a
//!   whole, each open or resolved, where a line's thread followed it to in later revisions, the
//!   changes that resolved it, and what came of a comment, a mark or a resolve.
//! - **Loops** ([`loops`]): the terminal loop's state: the pane a session feeds a project in,
//!   the node it holds, the node whose end it acted on, and whether it is paused.
//! - **Decisions** ([`decision`]): each plan a node's sessions asked approval for and its
//!   verdict, and each question and the answer picked, read from the sessions' transcripts.
//! - **Sessions** ([`session`]): the sessions a runner the user started runs headless, as
//!   central reef relays them: each one's transcript and prompts, what the app asks of it, and the
//!   orders the runner takes.
//! - **Test runs** ([`test_run`]): how far a run of a repo's tests has got, as `reef test`
//!   reports it: each binary's counts and times, and each failed test with its output.
//! - **Test results** ([`test_result`]): how each test a run ended went, kept on its node, and
//!   the tests a criterion's `test:` names, matched against them.
//! - **Users** ([`user`]): reef's users, the tokens they sign in with, and the requests that add
//!   and remove them, sign them in and out, change their passwords and list their tokens.
//! - **Preferences** ([`preference`]): what a user prefers reef to do for them, such as the mode
//!   a node is worked in, for everything they work or overridden for a project or a plan.
//! - **Embedding** ([`embedding`]): how deep each project's embedding queue is, how fast it
//!   drains and how long its batches take, as the service samples them (C207).
//! - **History** ([`history`]): who made each edit of a node, a page or a queue, what it changed
//!   and when.
//! - **Changes** ([`change`]): what the change stream tells of each write.
//! - **Builds** ([`build`]): which build of `reef` a binary is, its commit and the commit's time,
//!   as `reef version --json` prints it and central reef serves it.
//! - **Errors** ([`error`]): what a route answers when it can't do what was asked.
//! - **Paths** ([`paths`]): every route's path, for the router and for clients to agree on.
//! - **Prompts** (`prompt`, with the `prompt` feature): asking for a password on the terminal,
//!   or reading one from a file, for the CLI and `reef-serve`.
//! - **Config** ([`config`]): where reef's config file is, which the service and its clients read.
//!
//! The service serves HTTPS to localhost, at [`DEFAULT_ADDRESS`] unless reef's config names
//! another, with a certificate of its own, and other hosts where its `[api.tls]` says.

pub mod attachment;
pub mod build;
pub mod change;
pub mod code;
pub mod comment;
pub mod config;
pub mod decision;
#[cfg(feature = "diff")]
pub mod diff;
pub mod embedding;
pub mod error;
pub mod grep;
pub mod history;
pub mod loops;
pub mod node;
pub mod note;
pub mod outline;
pub mod page;
pub mod paths;
pub mod preference;
pub mod project;
pub mod promotion;
#[cfg(feature = "prompt")]
pub mod prompt;
pub mod queue;
pub mod revision;
pub mod search;
pub mod session;
pub mod test_result;
pub mod test_run;
pub mod tie;
pub mod user;
pub mod values;
pub mod work;

pub use attachment::{
    ATTACHMENT_MAX, Attached, Attachment, AttachmentKind, AttachmentListing, Detached,
};
pub use build::Build;
pub use change::{Change, FollowedThread, PutNode, PutPage};
pub use code::{
    AddCodeBlobs, AddCodeCommit, AddEdgeSets, CALLS_DEPTH, CALLS_DEPTH_MAX, CALLS_FOLDED,
    CALLS_MAX, CODE_VERSION, CallsDrawn, CodeArrow, CodeBinding, CodeBlob, CodeBlobsAdded,
    CodeCalls, CodeCommit, CodeCommitAdded, CodeEdge, CodeFile, CodeFileItems, CodeFound,
    CodeGraph, CodeHead, CodeHit, CodeItem, CodeItemView, CodeKind, CodeLacking, CodeLacks,
    CodeLines, CodeNode, CodeOpen, CodeRun, CodeSource, CommitEdges, CommitEdgesAdded,
    EDGES_VERSION, EdgeEnd, EdgeKind, EdgeSet, EdgeSetsAdded, EdgesLacking, EdgesLacks,
    Fingerprint, Hl, ITEM_TESTS_MAX, ItemEdges, ItemEdgesQuery, ItemSection, ItemTest, Param,
    Signature, StoredCommit, Unread, Unresolved,
};
pub use comment::{
    COMMENT_BODY_MAX, Comment, Commented, MarkReview, MarkThread, Marked, NewReply, NewThread,
    RESOLVES_TRAILER, Resolution, ResolveThread, Resolved, Resolves, ResolvingCommit, Review,
    ReviewState, Reviewed, Target, Thread, ThreadMark, ThreadState, TrailerOutcome, TrailerRead,
    Writer,
};
pub use decision::{
    Decided, Decision, DecisionKind, DecisionsRecorded, Outcome, RecordDecisions, Via,
};
pub use error::{ApiError, ErrorCode};
pub use grep::{
    GREP_CONTEXT_MAX, GREP_LIMIT, GREP_MAX, GrepDocument, GrepLine, GrepMatches, GrepQuery,
};
pub use history::{
    Activity, ActivityCell, ActivityCounts, ActivityPage, CountBy, CountsQuery, Edited,
    HISTORY_MAX, HistoryPage, HistoryQuery, Logged, LoopAct, ReviewAct, Touched, UserAct, Worked,
    WorkedQuery, Wrote,
};
pub use loops::{Aside, EditLoop, Loop, LoopEdit, LoopEdited, LoopState, Member, Pane};
pub use node::{
    Checked, Listing, MoveNodes, Moved, NodePut, NodeRemove, NodeWrite, PlanWrite, Puts, Refusal,
    Renumbered, Rewrite, Rewritten, StalePut, StoredNode, lift, puts_for, records,
};
pub use note::{
    NOTE_SCOPES, NoteEdit, NoteEdited, NoteEdits, NoteListing, NoteScope, NotesEdited, NotesOf,
    StoredNote,
};
pub use outline::{Group, Item, ItemChange, ItemKind, Outline, Owner, Segment, Span};
pub use page::{
    PAGE_SCOPES, PLAN_PAGES_MAX_BYTES, PageEdit, PageEdited, PageListing, PageScope, PageWrite,
    PagesOf, StoredPage, WRITE_BODY_MAX, check_page_path,
};
pub use preference::{Preference, Preferences, Scope, SetPreference, WorkMode};
pub use project::{
    AddedPlan, AddedProject, BranchFetched, Branched, DocsNamed, Fetched, LiveRun, LiveSession,
    NewPlan, NewProject, NewRemote, NewToken, NodeCounts, PlanBranch, PlanDocs, PlanInfo,
    PlanRemoved, PlanState, PlanSummary, Project, ProjectRemoved, PushSecret, Registered, Remote,
    RemovedPlan, RemovedProject, Tip, TokenSet, TokenShown, Updated, Working,
};
pub use promotion::{
    ItemOf, ListedAs, Promote, Promoted, Promotion, PromotionItem, PromotionKind, PromotionListing,
    PromotionState, RegisterListing,
};
pub use queue::{Listed, Place, Placed, QueueEdit, QueueListing, Queued, Ranked};
pub use revision::{
    Anchor, FileDiff, FileStatus, FileSummary, Hunk, Line, LineKind, Revision, Side,
};
pub use search::{
    HitKind, SEARCH_LIMIT, SEARCH_MAX, SearchHit, SearchHits, SearchOf, SearchQuery, Snippet,
    Wanted, Within,
};
pub use session::{
    Answer, Attach, Choice, Entry, EntryKind, Order, Ordered, Prompt, PromptKind, Question, Report,
    Session, SessionAct, SessionActed, SessionState, Transcript,
};
pub use test_result::{EndedTest, NamedTest, TestOutcome, TestResult, named_tests, summed};
pub use test_run::{
    Binary, BinaryState, Eta, FailedTest, OpenRun, RunReport, RunState, TestRun, command_line,
    cut_output,
};
pub use tie::{
    SectionTies, StoredTies, TieConfirmed, TieHome, TiedSource, TiesPut, TiesQuery, TiesStamped,
};
pub use user::{
    Author, IssuedToken, Me, NOBODY, NewUser, PasswordChange, PasswordChanged, SignIn, SignedOut,
    TokenInfo, TokenKind, User, UserAdded, UserRemoved, WRITER_HEADER,
};
pub use work::{
    AddCapture, CaptureRead, CaptureShas, Captured, StartWork, Started, WorkRecord, WorkStart,
};

/// Where the service listens when reef's config names no address: localhost only
pub const DEFAULT_ADDRESS: &str = "127.0.0.1:12180";
