//! Every route's path: the templates the router matches, and builders for clients
//!
//! Every route sits under [`PREFIX`], apart from the app's own pages and server functions, which
//! share its port once reef-app mounts the router, and the browser's sign-in page and sign-out,
//! [`SIGN_IN`] and [`SIGN_OUT`], which both servers serve. A builder percent-encodes each segment it
//! fills in, since an id may hold spaces or other characters a path can't.
//!
//! | Route | Template |
//! |---|---|
//! | `GET`, `POST` | [`PROJECTS`] |
//! | `DELETE` | [`PROJECT`] |
//! | `GET ?dir=&remote=` | [`FIND_PROJECT`] |
//! | `POST` | [`PROJECT_FETCH`] |
//! | `POST` | [`PROJECT_PUSH`] |
//! | `PUT`, `DELETE` | [`PUSH_SECRET`] |
//! | `PUT`, `DELETE` | [`PROJECT_TOKEN`] |
//! | `GET`, `POST` | [`PLANS`] |
//! | `GET` | [`PLAN_SUMMARIES`] |
//! | `GET`, `POST` | [`QUEUE`] |
//! | `GET ?older=&limit=` | [`QUEUE_HISTORY`] |
//! | `GET` | [`PROJECT_NEXT`] |
//! | `GET` | [`WORK`] |
//! | `GET`, `DELETE` | [`PLAN`] |
//! | `GET`, `POST` | [`NODES`] |
//! | `GET` | [`NODE`] |
//! | `PUT` | [`REVISION`] |
//! | `GET` | [`PAYLOAD`] |
//! | `GET` | [`CHECK`] |
//! | `GET` | [`NEXT`] |
//! | `GET` | [`DOC`] |
//! | `GET`, `PUT` | [`BOOK`] |
//! | `GET`, `POST` | [`PAGES`] |
//! | `GET` | [`PAGE`] |
//! | `GET ?older=&limit=` | [`PAGE_HISTORY`] |
//! | `GET`, `POST` | [`NOTES`] |
//! | `GET` | [`NOTE`] |
//! | `GET ?older=&limit=` | [`NOTE_HISTORY`] |
//! | `GET`, `POST` | [`PROJECT_NOTES`] |
//! | `GET` | [`PROJECT_NOTE`] |
//! | `GET ?older=&limit=` | [`PROJECT_NOTE_HISTORY`] |
//! | `GET`, `POST` | [`PROJECT_PAGES`] |
//! | `GET` | [`PROJECT_PAGE`] |
//! | `GET ?older=&limit=` | [`PROJECT_PAGE_HISTORY`] |
//! | `GET ?all=`, `POST` | [`PROMOTIONS`] |
//! | `GET` | [`REGISTERS`] |
//! | `GET`, `POST` | [`MY_NOTES`] |
//! | `GET` | [`MY_NOTE`] |
//! | `GET ?older=&limit=` | [`MY_NOTE_HISTORY`] |
//! | `GET ?q=&scope=&kind=&type=&status=&limit=` | [`PLAN_SEARCH`] |
//! | `GET ?q=&scope=&kind=&type=&status=&limit=` | [`PROJECT_SEARCH`] |
//! | `GET ?pattern=&ignore_case=&fixed_strings=&word_regexp=&context=&scope=&kind=&type=&status=&limit=` | [`PLAN_GREP`] |
//! | `GET ?pattern=&ignore_case=&fixed_strings=&word_regexp=&context=&scope=&kind=&type=&status=&limit=` | [`PROJECT_GREP`] |
//! | `GET ?older=&limit=` | [`PLAN_ACTIVITY`] |
//! | `GET ?by=&tz=&from=&to=` | [`PLAN_ACTIVITY_COUNTS`] |
//! | `GET ?user=&tz=&from=&to=` | [`PLAN_ACTIVITY_NODES`] |
//! | `GET` | [`PLAN_ATTACHMENTS`] |
//! | `GET` | [`NODE_ATTACHMENTS`] |
//! | `GET`, `PUT`, `DELETE` | [`ATTACHMENT`] |
//! | `GET`, `POST` | [`NODE_WORK`] |
//! | `POST` | [`CAPTURES`] |
//! | `GET` | [`REVISIONS`] |
//! | `GET` | [`NODE_REVISION`] |
//! | `GET` | [`REVISION_FILE`] |
//! | `GET` | [`PLAN_COMMENTS`] |
//! | `GET`, `POST` | [`NODE_COMMENTS`] |
//! | `GET`, `PUT` | [`NODE_REVIEW`] |
//! | `GET`, `POST` | [`NODE_DECISIONS`] |
//! | `GET ?older=&limit=` | [`NODE_HISTORY`] |
//! | `GET` | [`THREAD`] |
//! | `POST` | [`REPLIES`] |
//! | `PUT` | [`THREAD_STATE`] |
//! | `POST` | [`SESSIONS`] |
//! | `GET ?after=`, `POST`, `DELETE` | [`SESSION`] |
//! | `GET ?after=&wait=`, `POST` | [`SESSION_ORDERS`] |
//! | `GET` | [`PROJECT_SESSIONS`] |
//! | `POST` | [`TEST_RUNS`] |
//! | `GET`, `POST` | [`TEST_RUN`] |
//! | `GET` | [`PROJECT_TEST_RUNS`] |
//! | `POST` | [`CODE_LACKS`] |
//! | `POST` | [`CODE_BLOBS`] |
//! | `POST` | [`CODE_COMMITS`] |
//! | `GET` | [`CODE_COMMIT`] |
//! | `GET ?path=` | [`CODE_ITEMS`] |
//! | `GET ?path=&name=` | [`CODE_SOURCE`] |
//! | `GET` | [`PLAN_CODE`] |
//! | `GET`, `PUT` | [`CODE_COMMIT_COVERAGE`] |
//! | `POST` | [`CODE_COMMIT_REACHING`] |
//! | `POST` | [`CODE_MAPS`] |
//! | `GET ?path=`, `POST` | [`PLAN_TIES`] |
//! | `GET ?path=`, `POST` | [`PROJECT_TIES`] |
//! | `GET ?project=&plan=` | [`CHANGES`] |
//! | `POST` | [`TOKENS`] |
//! | `DELETE` | [`CURRENT_TOKEN`] |
//! | `GET` | [`ME`] |
//! | `GET`, `POST` | [`USERS`] |
//! | `GET ?older=&limit=` | [`USER_HISTORY`] |
//! | `GET`, `PUT` | [`PREFERENCES`] |
//! | `GET ?older=&limit=` | [`LOOP_HISTORY`] |
//! | `GET` | [`CLIENT`] |
//! | `GET` | [`CLIENT_BINARY`] |
//! | `GET ?next=`, `POST` | [`SIGN_IN`] |
//! | `POST` | [`SIGN_OUT`] |

use crate::grep::GrepQuery;
use crate::note::NotesOf;
use crate::page::PagesOf;
use crate::search::{SearchOf, SearchQuery};
use reef_model::{NodeName, PlanName};

/// What every route's path starts with
pub const PREFIX: &str = "/api/v1";

/// Every project: listed by `GET`, registered by `POST`
pub const PROJECTS: &str = "/api/v1/projects";

/// One project, removed by `DELETE`, by an admin, with everything it keeps (C79)
pub const PROJECT: &str = "/api/v1/projects/{project}";

/// The project a directory belongs to, named by the `dir` query, or that one of its checkout's
/// remotes, each a `remote` query, was registered by
pub const FIND_PROJECT: &str = "/api/v1/find-project";

/// A remote project's fetch, which `POST` asks for
pub const PROJECT_FETCH: &str = "/api/v1/projects/{project}/fetch";

/// A remote project's push webhook, which a forge's `POST` asks to fetch it, signed with the
/// project's push secret rather than by a user's token (C78)
pub const PROJECT_PUSH: &str = "/api/v1/projects/{project}/push";

/// A remote project's push secret, made anew by `PUT` and removed by `DELETE`, by the user who
/// registered the project or an admin (C78)
pub const PUSH_SECRET: &str = "/api/v1/projects/{project}/push-secret";

/// A remote project's personal access token, set by `PUT` and removed by `DELETE`, by the user
/// who registered the project or an admin (C159)
pub const PROJECT_TOKEN: &str = "/api/v1/projects/{project}/token";

/// The branches a project's repo has, which its plans can follow, listed by `GET`
pub const BRANCHES: &str = "/api/v1/projects/{project}/branches";

/// A project's plans: listed by `GET`, added to by `POST`
pub const PLANS: &str = "/api/v1/projects/{project}/plans";

/// Each of a project's plans summed up, as the plan explorer shows them, listed by `GET`
///
/// It is not under [`PLANS`], where a plan named `summary` would lose its own route.
pub const PLAN_SUMMARIES: &str = "/api/v1/projects/{project}/plan-summaries";

/// A project's queue: listed by `GET`, edited an entry at a time by `POST`
pub const QUEUE: &str = "/api/v1/projects/{project}/queue";

/// A project's queue's history: who queued, moved or took off each entry, newest first, a page
/// at a time ([`history_page`])
pub const QUEUE_HISTORY: &str = "/api/v1/projects/{project}/queue/history";

/// The work ready to start across a project's plans, in the user's order first, and what the
/// rest waits on
pub const PROJECT_NEXT: &str = "/api/v1/projects/{project}/next";

/// Every work record of a project's nodes, across its plans
pub const WORK: &str = "/api/v1/projects/{project}/work";

/// One plan, and the revision readers load, removed by `DELETE`, by an admin, with everything it
/// keeps (C164)
pub const PLAN: &str = "/api/v1/projects/{project}/plans/{plan}";

/// The branch a plan follows, set, changed or dropped by `PUT`
pub const PLAN_BRANCH: &str = "/api/v1/projects/{project}/plans/{plan}/branch";

/// A plan's own queue: its entries of its project's queue, in their order, listed by `GET`
pub const PLAN_QUEUE: &str = "/api/v1/projects/{project}/plans/{plan}/queue";

/// A plan's queue's history: who queued, moved or took off each of its entries, newest first,
/// a page at a time ([`history_page`])
pub const PLAN_QUEUE_HISTORY: &str = "/api/v1/projects/{project}/plans/{plan}/queue/history";

/// A plan's activity: each write to its nodes or pages, with what it changed of each, newest
/// first, a page at a time ([`history_page`], C140)
pub const PLAN_ACTIVITY: &str = "/api/v1/projects/{project}/plans/{plan}/activity";

/// A plan's activity counted by day or by hour over a window in a time zone (C142)
pub const PLAN_ACTIVITY_COUNTS: &str = "/api/v1/projects/{project}/plans/{plan}/activity/counts";

/// The nodes of a plan a user added, or took to done, within a span of days in a time zone (C183)
pub const PLAN_ACTIVITY_NODES: &str = "/api/v1/projects/{project}/plans/{plan}/activity/nodes";

/// A plan's nodes: listed by `GET`, put and removed in batches by `POST`
pub const NODES: &str = "/api/v1/projects/{project}/plans/{plan}/nodes";

/// One node of a plan
pub const NODE: &str = "/api/v1/projects/{project}/plans/{plan}/nodes/{id}";

/// A plan's nodes moved to another plan of its project, by `POST`
pub const NODE_MOVE: &str = "/api/v1/projects/{project}/plans/{plan}/move";

/// A plan's current revision, replaced whole by `PUT`
pub const REVISION: &str = "/api/v1/projects/{project}/plans/{plan}/revision";

/// A plan built into the viewer's payload
pub const PAYLOAD: &str = "/api/v1/projects/{project}/plans/{plan}/payload";

/// A plan's problems, as `mdbook-reef check` finds a book's
pub const CHECK: &str = "/api/v1/projects/{project}/plans/{plan}/check";

/// The work ready to start in a plan, its entries of its project's queue first, and what the
/// rest waits on, as `mdbook-reef next` says
pub const NEXT: &str = "/api/v1/projects/{project}/plans/{plan}/next";

/// One of a plan's docs, rendered as the page its links lead to
///
/// `path` is the page mdbook would write for the doc, from the root of the plan's docs:
/// `docs/design.html` for the repo's `docs/design.md`.
pub const DOC: &str = "/api/v1/projects/{project}/plans/{plan}/docs/{*path}";

/// A plan's docs as a book, a tree of chapters, read by `GET`; the folder or summary it reads
/// them from is named, or cleared, by `PUT` (C122)
pub const BOOK: &str = "/api/v1/projects/{project}/plans/{plan}/book";

/// A plan's own pages: listed by `GET`, edited a page at a time by `POST`
pub const PAGES: &str = "/api/v1/projects/{project}/plans/{plan}/pages";

/// One of a plan's own pages, by its path: `design/app.md`
pub const PAGE: &str = "/api/v1/projects/{project}/plans/{plan}/pages/{*path}";

/// One of a plan's own pages' history, by its path: who edited it and when, newest first, a page
/// at a time ([`history_page`])
///
/// It sits beside the pages, not under one, since a page's path is the route's last part.
pub const PAGE_HISTORY: &str = "/api/v1/projects/{project}/plans/{plan}/page-history/{*path}";

/// A plan's notes: listed by `GET` with its project's and the caller's own, the nearest of each
/// name, and its own edited a note at a time by `POST` (C167, C168), or a batch at a time by
/// `PATCH` (C176)
pub const NOTES: &str = "/api/v1/projects/{project}/plans/{plan}/notes";

/// The nearest of a plan's notes of a name, its own, its project's or the caller's:
/// `rustfmt-scope`
pub const NOTE: &str = "/api/v1/projects/{project}/plans/{plan}/notes/{name}";

/// One of a plan's notes' history, by its name: who edited it and when, newest first, a page
/// at a time ([`history_page`])
pub const NOTE_HISTORY: &str = "/api/v1/projects/{project}/plans/{plan}/notes/{name}/history";

/// A project's notes, which every plan of it reads: listed by `GET`, edited a note at a time by
/// `POST` (C168), or a batch at a time by `PATCH` (C176)
pub const PROJECT_NOTES: &str = "/api/v1/projects/{project}/notes";

/// One of a project's notes, by its name
pub const PROJECT_NOTE: &str = "/api/v1/projects/{project}/notes/{name}";

/// One of a project's notes' history, by its name, a page at a time ([`history_page`])
pub const PROJECT_NOTE_HISTORY: &str = "/api/v1/projects/{project}/notes/{name}/history";

/// A project's pages, which every plan of it reads under its own: listed by `GET`, edited a page
/// at a time by `POST` (C169)
pub const PROJECT_PAGES: &str = "/api/v1/projects/{project}/pages";

/// One of a project's pages, by its path: `design/knowledge.md`
pub const PROJECT_PAGE: &str = "/api/v1/projects/{project}/pages/{*path}";

/// One of a project's pages' history, by its path, a page at a time ([`history_page`])
///
/// It sits beside the pages, not under one, since a page's path is the route's last part.
pub const PROJECT_PAGE_HISTORY: &str = "/api/v1/projects/{project}/page-history/{*path}";

/// What a plan's merge left to promote or leave: its open items listed by `GET`, every one with
/// `?all=true`, and one promoted or left at a time by `POST`, which promotes any note, page or
/// node of the plan by hand too (C174)
pub const PROMOTIONS: &str = "/api/v1/projects/{project}/plans/{plan}/promotions";

/// A project's register entries: the features and issues its plans promoted, listed by `GET`
/// (C174)
pub const REGISTERS: &str = "/api/v1/projects/{project}/registers";

/// The caller's own notes, which they read under every plan of every project: listed by `GET`,
/// edited a note at a time by `POST`, or a batch at a time by `PATCH` (C176), so nobody reads or
/// writes another user's (C168)
pub const MY_NOTES: &str = "/api/v1/notes";

/// One of the caller's own notes, by its name
pub const MY_NOTE: &str = "/api/v1/notes/{name}";

/// One of the caller's own notes' history, by its name, a page at a time ([`history_page`])
pub const MY_NOTE_HISTORY: &str = "/api/v1/notes/{name}/history";

/// A search of a plan's knowledge, its project's and the caller's own, the nearest of each name,
/// ranked by BM25 (C171)
pub const PLAN_SEARCH: &str = "/api/v1/projects/{project}/plans/{plan}/search";

/// A search of every plan of a project's knowledge, its project's and the caller's own (C171)
pub const PROJECT_SEARCH: &str = "/api/v1/projects/{project}/search";

/// A grep of a plan's knowledge, its project's and the caller's own, the nearest of each name,
/// line by line (C172)
pub const PLAN_GREP: &str = "/api/v1/projects/{project}/plans/{plan}/grep";

/// A grep of every plan of a project's knowledge, its project's and the caller's own (C172)
pub const PROJECT_GREP: &str = "/api/v1/projects/{project}/grep";

/// Every attachment of a plan's nodes, listed by `GET`, as export reads them (C133)
pub const PLAN_ATTACHMENTS: &str = "/api/v1/projects/{project}/plans/{plan}/attachments";

/// One node's attachments, listed by `GET`
pub const NODE_ATTACHMENTS: &str = "/api/v1/projects/{project}/plans/{plan}/attachments/{id}";

/// One of a node's attachments, by its name: its bytes read by `GET`, written by `PUT` and
/// removed by `DELETE`
///
/// A payload names each attachment it draws under [`attachments`], so this is also the path a
/// sidebar's image or player loads.
pub const ATTACHMENT: &str = "/api/v1/projects/{project}/plans/{plan}/attachments/{id}/{name}";

/// One node's work record: read by `GET`, and recorded by `POST`, which starts the node
pub const NODE_WORK: &str = "/api/v1/projects/{project}/plans/{plan}/work/{id}";

/// A node's captures: each one sent by `POST`, kept as a revision and its SHAs added to the
/// node's record
pub const CAPTURES: &str = "/api/v1/projects/{project}/plans/{plan}/work/{id}/captures";

/// A node's revisions, oldest first, each listing its files without their hunks
pub const REVISIONS: &str = "/api/v1/projects/{project}/plans/{plan}/work/{id}/revisions";

/// One of a node's revisions, by its number
pub const NODE_REVISION: &str =
    "/api/v1/projects/{project}/plans/{plan}/work/{id}/revisions/{revision}";

/// One file of a node's revision, its hunks and all, by the path it is shown under
pub const REVISION_FILE: &str =
    "/api/v1/projects/{project}/plans/{plan}/work/{id}/revisions/{revision}/files/{*path}";

/// A plan's comment threads, on every node of it, by their numbers
pub const PLAN_COMMENTS: &str = "/api/v1/projects/{project}/plans/{plan}/comments";

/// One node's comment threads, read by `GET`, and a new one started by `POST`
pub const NODE_COMMENTS: &str = "/api/v1/projects/{project}/plans/{plan}/nodes/{id}/comments";

/// A node's open review: read by `GET`, submitted or discarded by `PUT`
pub const NODE_REVIEW: &str = "/api/v1/projects/{project}/plans/{plan}/nodes/{id}/review";

/// A node's decisions: listed by `GET`, those a hook read from a session's transcript kept by
/// `POST`
pub const NODE_DECISIONS: &str = "/api/v1/projects/{project}/plans/{plan}/nodes/{id}/decisions";

/// A node's history: who made each edit of it, what it changed and when, newest first, a page at
/// a time ([`history_page`])
pub const NODE_HISTORY: &str = "/api/v1/projects/{project}/plans/{plan}/nodes/{id}/history";

/// The query a thread's routes take to serve threads pending in a review too, which they leave
/// out otherwise
pub const PENDING_QUERY: &str = "pending=true";

/// One comment thread, by its number in its plan
pub const THREAD: &str = "/api/v1/projects/{project}/plans/{plan}/comments/{thread}";

/// A thread's replies, each one sent by `POST`
pub const REPLIES: &str = "/api/v1/projects/{project}/plans/{plan}/comments/{thread}/replies";

/// A thread's state, marked open or resolved by `PUT`
pub const THREAD_STATE: &str = "/api/v1/projects/{project}/plans/{plan}/comments/{thread}/state";

/// A thread resolved by hand by `POST`, a revision linked to it as the one that answered it
pub const THREAD_RESOLUTION: &str =
    "/api/v1/projects/{project}/plans/{plan}/comments/{thread}/resolution";

/// Every loop, read by `GET`, and a change to a pane's loop sent by `POST`
pub const LOOPS: &str = "/api/v1/loops";

/// One project's loops
pub const PROJECT_LOOPS: &str = "/api/v1/projects/{project}/loops";

/// One project's loops' and sessions' history: who started, paused, stopped or handed off each
/// loop, what each took and let go of, and who attached each session and acted on it, newest
/// first, a page at a time ([`history_page`])
pub const LOOP_HISTORY: &str = "/api/v1/projects/{project}/loops/history";

/// Runners' sessions: a runner attaches by `POST`
pub const SESSIONS: &str = "/api/v1/sessions";

/// One runner's session: its transcript after the `after` query's entry, read by `GET`, the
/// runner's report sent by `POST`, and its letting go by `DELETE`
pub const SESSION: &str = "/api/v1/sessions/{session}";

/// One session's orders: those after the `after` query's number, waited for up to the `wait`
/// query's milliseconds by `GET`, and the app's act on the session sent by `POST`
pub const SESSION_ORDERS: &str = "/api/v1/sessions/{session}/orders";

/// One project's runners' sessions
pub const PROJECT_SESSIONS: &str = "/api/v1/projects/{project}/sessions";

/// Test runs: a client opens one, or opens it again, by `POST`
pub const TEST_RUNS: &str = "/api/v1/test-runs";

/// One test run: read whole by `GET`, and its client's report sent by `POST`
pub const TEST_RUN: &str = "/api/v1/test-runs/{run}";

/// One project's test runs, newest first, each failure's output left out
pub const PROJECT_TEST_RUNS: &str = "/api/v1/projects/{project}/test-runs";

/// Which of the blobs an ingest names a project's code lacks items for, asked by `POST` (C186)
pub const CODE_LACKS: &str = "/api/v1/projects/{project}/code/lacks";

/// Blobs of a project's code, each with its text and items, sent by `POST`
pub const CODE_BLOBS: &str = "/api/v1/projects/{project}/code/blobs";

/// A commit of a project's code, sent by `POST` once every blob it names is kept
pub const CODE_COMMITS: &str = "/api/v1/projects/{project}/code/commits";

/// One ingested commit of a project's code: its parents and its files
pub const CODE_COMMIT: &str = "/api/v1/projects/{project}/code/commits/{commit}";

/// One file's items at an ingested commit, the file named by the `path` query
pub const CODE_ITEMS: &str = "/api/v1/projects/{project}/code/commits/{commit}/items";

/// One item's source at an ingested commit, or its whole file's, by the `path` and `name`
/// queries
pub const CODE_SOURCE: &str = "/api/v1/projects/{project}/code/commits/{commit}/source";

/// The newest commit ingested on the branch a plan follows, with its files
pub const PLAN_CODE: &str = "/api/v1/projects/{project}/plans/{plan}/code";

/// Which of the edge sets an ingest names a project's code lacks, asked by `POST` (C192)
pub const CODE_EDGES_LACKS: &str = "/api/v1/projects/{project}/code/edges/lacks";

/// Edge sets of a project's code, each a file's edges out at a commit, sent by `POST`
pub const CODE_EDGES: &str = "/api/v1/projects/{project}/code/edges";

/// One ingested commit's edges: its files' edge sets put by `PUT`, and one item's edges both
/// ways read by `GET`, the item named by the `path` and `name` queries
pub const CODE_COMMIT_EDGES: &str = "/api/v1/projects/{project}/code/commits/{commit}/edges";

/// The coverage map `reef test --map` kept at a commit: put by `PUT`, and read by `GET` (C196)
pub const CODE_COMMIT_COVERAGE: &str = "/api/v1/projects/{project}/code/commits/{commit}/coverage";

/// The tests that reach any of a set of items at a commit, by its tests' reach, asked by `POST`
/// (C197)
pub const CODE_COMMIT_REACHING: &str = "/api/v1/projects/{project}/code/commits/{commit}/reaching";

/// The maps `reef test --affected` reads, a commit's or else its branches' newest, asked by
/// `POST` (C197)
pub const CODE_MAPS: &str = "/api/v1/projects/{project}/code/maps";

/// The ties of a plan's pages' and its repo docs' sections: one page's or doc's put by `POST`,
/// and listed by `GET`, narrowed to one by the `path` query (C187)
pub const PLAN_TIES: &str = "/api/v1/projects/{project}/plans/{plan}/ties";

/// The ties of a project's own pages' sections, put by `POST` and listed by `GET`, narrowed to
/// one page by the `path` query (C187)
pub const PROJECT_TIES: &str = "/api/v1/projects/{project}/ties";

/// The change stream, as server-sent events, narrowed by the `project` and `plan` queries
pub const CHANGES: &str = "/api/v1/changes";

/// Tokens: one issued by `POST` for a user's name and password, and the caller's listed by
/// `GET`, or a user's an admin names with the `user` query
pub const TOKENS: &str = "/api/v1/tokens";

/// One token, by its id, revoked by `DELETE`
pub const TOKEN: &str = "/api/v1/tokens/{id}";

/// The token the caller sent, revoked by `DELETE`
pub const CURRENT_TOKEN: &str = "/api/v1/tokens/current";

/// Who the service takes the caller for, and whether it asks callers to sign in
pub const ME: &str = "/api/v1/me";

/// reef's users: listed by `GET` and added to by `POST`, by an admin, or the first from the
/// service's own host
pub const USERS: &str = "/api/v1/users";

/// One user, removed by `DELETE`, by an admin
pub const USER: &str = "/api/v1/users/{name}";

/// The log of every act on reef's users, read by an admin: who added or removed each, set a
/// password or revoked a token, newest first, a page at a time ([`history_page`])
///
/// It is not under [`USERS`], where a user named `history` would lose their own route.
pub const USER_HISTORY: &str = "/api/v1/user-history";

/// One user's password, changed by `PUT`: their own with their current one, or another's by an
/// admin
pub const USER_PASSWORD: &str = "/api/v1/users/{name}/password";

/// The caller's own preferences: every one they set, read by `GET`, and one set or cleared by
/// `PUT`, so nobody reads or sets another user's
pub const PREFERENCES: &str = "/api/v1/preferences";

/// The build of the `reef` the service hands its users, read by `GET`, which anyone may
pub const CLIENT: &str = "/api/v1/client";

/// The `reef` the service hands its users, its bytes read by `GET`, which anyone may
pub const CLIENT_BINARY: &str = "/api/v1/client/reef";

/// The header every API answer carries while the service hands its users a `reef`, naming that
/// build as `<commit> <committed>` ([`Build::header`](crate::Build::header)), so a client can
/// tell when its server serves a newer one
pub const CLIENT_HEADER: &str = "reef-client";

/// The browser's sign-in page by `GET`, and its form sent by `POST`, which sets the sign-in
/// cookie
pub const SIGN_IN: &str = "/sign-in";

/// The browser's sign-out by `POST`, which revokes its cookie's token and clears it
pub const SIGN_OUT: &str = "/sign-out";

/// Percent-encodes one path segment or query value
///
/// Every byte but an unreserved one (letters, digits, `-`, `.`, `_` and `~`) is encoded.
///
/// # Arguments
///
/// * `text` - The segment or value to encode
///
/// # Examples
///
/// ```
/// use reef_api::paths::encode;
///
/// assert_eq!(encode("Item 346"), "Item%20346");
/// ```
pub fn encode(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for byte in text.bytes() {
        // unreserved bytes stand for themselves, and every other byte is escaped
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~') {
            out.push(byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

/// A history's path, asking for the page older than a cursor, or its newest page
///
/// A history route answers a [`HistoryPage`](crate::HistoryPage) of at most
/// [`HISTORY_MAX`](crate::HISTORY_MAX) entries, newest first, and its `older` cursor when older
/// entries are kept. `?older=` hands that cursor back for the next page, and `?limit=` asks for
/// fewer entries a page.
///
/// # Arguments
///
/// * `path` - The history's path, as [`node_history`], [`page_history`] or [`queue_history`]
///   build it
/// * `older` - The cursor a page named, or `None` for the newest page
///
/// # Examples
///
/// ```
/// use reef_api::paths;
///
/// let path = paths::queue_history("reef");
/// assert_eq!(paths::history_page(&path, None), path);
/// assert_eq!(
///     paths::history_page(&path, Some("00001.0a")),
///     "/api/v1/projects/reef/queue/history?older=00001.0a"
/// );
/// ```
pub fn history_page(path: &str, older: Option<&str>) -> String {
    // the newest page needs no query, and a cursor is encoded as any query value is
    match older {
        Some(older) => format!("{path}?older={}", encode(older)),
        None => path.to_string(),
    }
}

/// The path of the project a directory belongs to, or one of its checkout's remotes
///
/// # Arguments
///
/// * `dir` - The directory, as the service's host sees it
/// * `remotes` - The URLs its checkout fetches from, without their credentials, in the order to
///   try them
pub fn find_project(dir: &str, remotes: &[String]) -> String {
    // the directory, then each remote in the order given
    let mut path = format!("{FIND_PROJECT}?dir={}", encode(dir));
    for remote in remotes {
        path.push_str("&remote=");
        path.push_str(&encode(remote));
    }
    path
}

/// The path of one project, which an admin removes
///
/// # Arguments
///
/// * `project` - The project's name
pub fn project(project: &str) -> String {
    format!("{PROJECTS}/{}", encode(project))
}

/// The path of a remote project's fetch
///
/// # Arguments
///
/// * `project` - The project's name
pub fn fetch(project: &str) -> String {
    format!("{PROJECTS}/{}/fetch", encode(project))
}

/// The path of a remote project's push webhook, which a forge posts to
///
/// # Arguments
///
/// * `project` - The project's name
pub fn push(project: &str) -> String {
    format!("{PROJECTS}/{}/push", encode(project))
}

/// Whether a path is a project's push webhook, [`PROJECT_PUSH`] with one segment filled in
///
/// # Arguments
///
/// * `path` - The request's path
///
/// # Examples
///
/// ```
/// use reef_api::paths;
///
/// assert!(paths::is_push(&paths::push("shop")));
/// assert!(!paths::is_push("/api/v1/projects/shop/plans/push"));
/// ```
pub fn is_push(path: &str) -> bool {
    // one project's segment between the projects and the push
    path.strip_prefix(PROJECTS)
        .and_then(|rest| rest.strip_prefix('/'))
        .and_then(|rest| rest.strip_suffix("/push"))
        .is_some_and(|project| !project.is_empty() && !project.contains('/'))
}

/// The path of a remote project's push secret
///
/// # Arguments
///
/// * `project` - The project's name
pub fn push_secret(project: &str) -> String {
    format!("{PROJECTS}/{}/push-secret", encode(project))
}

/// The path of a remote project's personal access token
///
/// # Arguments
///
/// * `project` - The project's name
pub fn project_token(project: &str) -> String {
    format!("{PROJECTS}/{}/token", encode(project))
}

/// The path of a project's plans
///
/// # Arguments
///
/// * `project` - The project's name
pub fn plans(project: &str) -> String {
    format!("{PROJECTS}/{}/plans", encode(project))
}

/// The path of a project's plans summed up
///
/// # Arguments
///
/// * `project` - The project's name
pub fn plan_summaries(project: &str) -> String {
    format!("{PROJECTS}/{}/plan-summaries", encode(project))
}

/// The path of the branches a project's repo has
///
/// # Arguments
///
/// * `project` - The project's name
pub fn branches(project: &str) -> String {
    format!("{PROJECTS}/{}/branches", encode(project))
}

/// The path of a project's queue
///
/// # Arguments
///
/// * `project` - The project's name
pub fn queue(project: &str) -> String {
    format!("{PROJECTS}/{}/queue", encode(project))
}

/// The path of a project's queue's history
///
/// # Arguments
///
/// * `project` - The project's name
pub fn queue_history(project: &str) -> String {
    format!("{}/history", queue(project))
}

/// The path of the work ready to start across a project's plans
///
/// # Arguments
///
/// * `project` - The project's name
pub fn project_next(project: &str) -> String {
    format!("{PROJECTS}/{}/next", encode(project))
}

/// The path of every work record of a project's nodes
///
/// # Arguments
///
/// * `project` - The project's name
pub fn work(project: &str) -> String {
    format!("{PROJECTS}/{}/work", encode(project))
}

/// The path of one plan
///
/// # Arguments
///
/// * `plan` - The plan's full name
pub fn plan(plan: &PlanName) -> String {
    format!("{}/{}", plans(&plan.project), encode(&plan.plan))
}

/// The path of the branch a plan follows
///
/// # Arguments
///
/// * `plan` - The plan's full name
pub fn plan_branch(plan: &PlanName) -> String {
    format!("{}/branch", self::plan(plan))
}

/// The path nodes of a plan are moved from, to another plan
///
/// # Arguments
///
/// * `plan` - The plan's full name
pub fn move_nodes(plan: &PlanName) -> String {
    format!("{}/move", self::plan(plan))
}

/// The path of a plan's own queue
///
/// # Arguments
///
/// * `plan` - The plan's full name
pub fn plan_queue(plan: &PlanName) -> String {
    format!("{}/queue", self::plan(plan))
}

/// The path of a plan's queue's history
///
/// # Arguments
///
/// * `plan` - The plan's full name
pub fn plan_queue_history(plan: &PlanName) -> String {
    format!("{}/queue/history", self::plan(plan))
}

/// The path of a plan's activity: its writes, newest first, each with what it changed
///
/// # Arguments
///
/// * `plan` - The plan's full name
///
/// # Examples
///
/// ```
/// use reef_api::paths;
/// use reef_model::PlanName;
///
/// let plan = PlanName::new("reef", "central").unwrap();
/// assert_eq!(paths::plan_activity(&plan), "/api/v1/projects/reef/plans/central/activity");
/// ```
pub fn plan_activity(plan: &PlanName) -> String {
    format!("{}/activity", self::plan(plan))
}

/// The path of a plan's activity counts: its node changes by day or by hour (C142)
///
/// # Arguments
///
/// * `plan` - The plan's full name
///
/// # Examples
///
/// ```
/// use reef_api::paths;
/// use reef_model::PlanName;
///
/// let plan = PlanName::new("reef", "central").unwrap();
/// assert_eq!(
///     paths::plan_activity_counts(&plan),
///     "/api/v1/projects/reef/plans/central/activity/counts"
/// );
/// ```
pub fn plan_activity_counts(plan: &PlanName) -> String {
    format!("{}/counts", plan_activity(plan))
}

/// The path of the nodes of a plan a user added, or took to done, within a span of days (C183)
///
/// # Arguments
///
/// * `plan` - The plan's full name
///
/// # Examples
///
/// ```
/// use reef_api::paths;
/// use reef_model::PlanName;
///
/// let plan = PlanName::new("reef", "central").unwrap();
/// assert_eq!(
///     paths::plan_activity_nodes(&plan),
///     "/api/v1/projects/reef/plans/central/activity/nodes"
/// );
/// ```
pub fn plan_activity_nodes(plan: &PlanName) -> String {
    format!("{}/nodes", plan_activity(plan))
}

/// The path of a plan's nodes
///
/// # Arguments
///
/// * `plan` - The plan's full name
pub fn nodes(plan: &PlanName) -> String {
    format!("{}/nodes", self::plan(plan))
}

/// The path of one node of a plan
///
/// # Arguments
///
/// * `plan` - The plan's full name
/// * `id` - The node's id
///
/// # Examples
///
/// ```
/// use reef_api::paths;
/// use reef_model::PlanName;
///
/// let plan = PlanName::new("reef", "central").unwrap();
/// assert_eq!(
///     paths::node(&plan, "Item 346"),
///     "/api/v1/projects/reef/plans/central/nodes/Item%20346"
/// );
/// ```
pub fn node(plan: &PlanName, id: &str) -> String {
    format!("{}/{}", nodes(plan), encode(id))
}

/// The path of a plan's current revision
///
/// # Arguments
///
/// * `plan` - The plan's full name
pub fn revision(plan: &PlanName) -> String {
    format!("{}/revision", self::plan(plan))
}

/// The path of a plan's payload
///
/// # Arguments
///
/// * `plan` - The plan's full name
pub fn payload(plan: &PlanName) -> String {
    format!("{}/payload", self::plan(plan))
}

/// The path of a plan's problems
///
/// # Arguments
///
/// * `plan` - The plan's full name
pub fn check(plan: &PlanName) -> String {
    format!("{}/check", self::plan(plan))
}

/// The path of the work ready to start in a plan, and what the rest waits on
///
/// # Arguments
///
/// * `plan` - The plan's full name
pub fn next(plan: &PlanName) -> String {
    format!("{}/next", self::plan(plan))
}

/// The path every page of a plan's docs is under, ending in `/`
///
/// A payload's links start from it, as a book's start from its root.
///
/// # Arguments
///
/// * `plan` - The plan's full name
///
/// # Examples
///
/// ```
/// use reef_api::paths;
/// use reef_model::PlanName;
///
/// let plan = PlanName::new("reef", "central").unwrap();
/// assert_eq!(
///     format!("{}design/app.html", paths::docs(&plan)),
///     "/api/v1/projects/reef/plans/central/docs/design/app.html"
/// );
/// ```
pub fn docs(plan: &PlanName) -> String {
    format!("{}/docs/", self::plan(plan))
}

/// The path of a plan's docs as a book, where the docs it names are set too
///
/// # Arguments
///
/// * `plan` - The plan's full name
pub fn book(plan: &PlanName) -> String {
    format!("{}/book", self::plan(plan))
}

/// The path of a plan's own pages
///
/// # Arguments
///
/// * `plan` - The plan's full name
pub fn pages(plan: &PlanName) -> String {
    format!("{}/pages", self::plan(plan))
}

/// The path of one of a plan's own pages
///
/// Each part of the page's path is encoded on its own, and they stay apart.
///
/// # Arguments
///
/// * `plan` - The plan's full name
/// * `path` - The page's path
///
/// # Examples
///
/// ```
/// use reef_api::paths;
/// use reef_model::PlanName;
///
/// let plan = PlanName::new("reef", "central").unwrap();
/// assert_eq!(
///     paths::page(&plan, "design/the app.md"),
///     "/api/v1/projects/reef/plans/central/pages/design/the%20app.md"
/// );
/// ```
pub fn page(plan: &PlanName, path: &str) -> String {
    // each part is encoded, and the slashes between them kept
    let parts: Vec<String> = path.split('/').map(encode).collect();
    format!("{}/{}", pages(plan), parts.join("/"))
}

/// The path of a plan's notes, which lists them and takes an edit of one (C167)
///
/// # Arguments
///
/// * `plan` - The plan's full name
///
/// # Examples
///
/// ```
/// use reef_api::paths;
/// use reef_model::PlanName;
///
/// let plan = PlanName::new("reef", "central").unwrap();
/// assert_eq!(paths::notes(&plan), "/api/v1/projects/reef/plans/central/notes");
/// ```
pub fn notes(plan: &PlanName) -> String {
    format!("{}/notes", self::plan(plan))
}

/// The path of one of a plan's notes
///
/// # Arguments
///
/// * `plan` - The plan's full name
/// * `name` - The note's name
///
/// # Examples
///
/// ```
/// use reef_api::paths;
/// use reef_model::PlanName;
///
/// let plan = PlanName::new("reef", "central").unwrap();
/// assert_eq!(
///     paths::note(&plan, "rustfmt-scope"),
///     "/api/v1/projects/reef/plans/central/notes/rustfmt-scope"
/// );
/// ```
pub fn note(plan: &PlanName, name: &str) -> String {
    format!("{}/{}", notes(plan), encode(name))
}

/// The path of one of a plan's notes' history
///
/// # Arguments
///
/// * `plan` - The plan's full name
/// * `name` - The note's name
///
/// # Examples
///
/// ```
/// use reef_api::paths;
/// use reef_model::PlanName;
///
/// let plan = PlanName::new("reef", "central").unwrap();
/// assert_eq!(
///     paths::note_history(&plan, "rustfmt-scope"),
///     "/api/v1/projects/reef/plans/central/notes/rustfmt-scope/history"
/// );
/// ```
pub fn note_history(plan: &PlanName, name: &str) -> String {
    format!("{}/history", note(plan, name))
}

/// The path of what a plan's merge left to promote or leave (C174)
///
/// # Arguments
///
/// * `plan` - The plan's full name
///
/// # Examples
///
/// ```
/// use reef_api::paths;
/// use reef_model::PlanName;
///
/// let plan = PlanName::new("reef", "app").unwrap();
/// assert_eq!(paths::promotions(&plan), "/api/v1/projects/reef/plans/app/promotions");
/// ```
pub fn promotions(plan: &PlanName) -> String {
    format!("{}/promotions", self::plan(plan))
}

/// The path of a project's register entries (C174)
///
/// # Arguments
///
/// * `project` - The project's name
///
/// # Examples
///
/// ```
/// use reef_api::paths;
///
/// assert_eq!(paths::registers("reef"), "/api/v1/projects/reef/registers");
/// ```
pub fn registers(project: &str) -> String {
    format!("{PROJECTS}/{}/registers", encode(project))
}

/// The path of a plan's, a project's or the caller's own notes (C168)
///
/// # Arguments
///
/// * `of` - Whose notes
///
/// # Examples
///
/// ```
/// use reef_api::{NotesOf, paths};
/// use reef_model::PlanName;
///
/// let plan = PlanName::new("reef", "central").unwrap();
/// assert_eq!(paths::notes_of(NotesOf::Plan(&plan)), "/api/v1/projects/reef/plans/central/notes");
/// assert_eq!(paths::notes_of(NotesOf::Project("reef")), "/api/v1/projects/reef/notes");
/// assert_eq!(paths::notes_of(NotesOf::Mine), "/api/v1/notes");
/// ```
pub fn notes_of(of: NotesOf<'_>) -> String {
    match of {
        NotesOf::Plan(plan) => notes(plan),
        NotesOf::Project(project) => format!("{PROJECTS}/{}/notes", encode(project)),
        NotesOf::Mine => MY_NOTES.to_string(),
    }
}

/// The path of one of a plan's, a project's or the caller's own notes (C168)
///
/// # Arguments
///
/// * `of` - Whose notes
/// * `name` - The note's name
///
/// # Examples
///
/// ```
/// use reef_api::{NotesOf, paths};
///
/// assert_eq!(paths::note_of(NotesOf::Project("reef"), "a-trap"), "/api/v1/projects/reef/notes/a-trap");
/// assert_eq!(paths::note_of(NotesOf::Mine, "a-trap"), "/api/v1/notes/a-trap");
/// ```
pub fn note_of(of: NotesOf<'_>, name: &str) -> String {
    format!("{}/{}", notes_of(of), encode(name))
}

/// The path of one of a plan's, a project's or the caller's own notes' history (C168)
///
/// # Arguments
///
/// * `of` - Whose notes
/// * `name` - The note's name
///
/// # Examples
///
/// ```
/// use reef_api::{NotesOf, paths};
///
/// assert_eq!(paths::note_history_of(NotesOf::Mine, "a-trap"), "/api/v1/notes/a-trap/history");
/// ```
pub fn note_history_of(of: NotesOf<'_>, name: &str) -> String {
    format!("{}/history", note_of(of, name))
}

/// The path of a search of a plan's knowledge or every plan of a project's, with its query
/// (C171)
///
/// # Arguments
///
/// * `of` - Whose knowledge
/// * `query` - The search's words, filters and limit
///
/// # Examples
///
/// ```
/// use reef_api::{NoteScope, SearchOf, SearchQuery, Within, paths};
/// use reef_model::{PlanName, Status};
///
/// let plan = PlanName::new("reef", "central").unwrap();
/// let mut query = SearchQuery::new("design choices");
/// assert_eq!(
///     paths::search_of(SearchOf::Plan(&plan), &query),
///     "/api/v1/projects/reef/plans/central/search?q=design%20choices"
/// );
/// query.scope = Some(NoteScope::Project);
/// query.status = Some(Status::InProgress);
/// query.within = Some(Within::Nodes);
/// query.limit = Some(5);
/// assert_eq!(
///     paths::search_of(SearchOf::Project("reef"), &query),
///     "/api/v1/projects/reef/search?q=design%20choices&scope=project&status=in-progress&in=nodes\
///      &limit=5"
/// );
/// ```
pub fn search_of(of: SearchOf<'_>, query: &SearchQuery) -> String {
    // the route, then its words, then each filter it names
    let mut path = match of {
        SearchOf::Plan(plan) => format!("{}/search", self::plan(plan)),
        SearchOf::Project(project) => format!("{PROJECTS}/{}/search", encode(project)),
    };
    path.push_str("?q=");
    path.push_str(&encode(&query.q));
    let filters = [
        ("scope", query.scope.map(|scope| scope.as_str().to_string())),
        ("kind", query.kind.clone()),
        ("type", query.note_type.clone()),
        (
            "status",
            query.status.map(|status| status.as_str().to_string()),
        ),
        ("in", query.within.map(|within| within.as_str().to_string())),
        ("limit", query.limit.map(|limit| limit.to_string())),
    ];
    for (key, value) in filters {
        if let Some(value) = value {
            path.push_str(&format!("&{key}={}", encode(&value)));
        }
    }
    path
}

/// The path of a grep of a plan's knowledge or every plan of a project's, with its query (C172)
///
/// # Arguments
///
/// * `of` - Whose knowledge
/// * `query` - The grep's pattern, flags, filters and limit
///
/// # Examples
///
/// ```
/// use reef_api::{GrepQuery, SearchOf, paths};
/// use reef_model::PlanName;
///
/// let plan = PlanName::new("reef", "central").unwrap();
/// let mut query = GrepQuery::new("next_task(");
/// query.fixed_strings = true;
/// query.context = Some(2);
/// assert_eq!(
///     paths::grep_of(SearchOf::Plan(&plan), &query),
///     "/api/v1/projects/reef/plans/central/grep?pattern=next_task%28&fixed_strings=true&context=2"
/// );
/// query.ignore_case = true;
/// query.word_regexp = true;
/// query.note_type = Some("gotcha".to_string());
/// query.limit = Some(5);
/// assert_eq!(
///     paths::grep_of(SearchOf::Project("reef"), &query),
///     "/api/v1/projects/reef/grep?pattern=next_task%28&ignore_case=true&fixed_strings=true\
///      &word_regexp=true&context=2&type=gotcha&limit=5"
/// );
/// ```
pub fn grep_of(of: SearchOf<'_>, query: &GrepQuery) -> String {
    // the route, then its pattern, then each flag and filter it names
    let mut path = match of {
        SearchOf::Plan(plan) => format!("{}/grep", self::plan(plan)),
        SearchOf::Project(project) => format!("{PROJECTS}/{}/grep", encode(project)),
    };
    path.push_str("?pattern=");
    path.push_str(&encode(&query.pattern));
    let on = |flag: bool| flag.then(|| "true".to_string());
    let filters = [
        ("ignore_case", on(query.ignore_case)),
        ("fixed_strings", on(query.fixed_strings)),
        ("word_regexp", on(query.word_regexp)),
        ("context", query.context.map(|context| context.to_string())),
        ("scope", query.scope.map(|scope| scope.as_str().to_string())),
        ("kind", query.kind.clone()),
        ("type", query.note_type.clone()),
        (
            "status",
            query.status.map(|status| status.as_str().to_string()),
        ),
        ("in", query.within.map(|within| within.as_str().to_string())),
        ("limit", query.limit.map(|limit| limit.to_string())),
    ];
    for (key, value) in filters {
        if let Some(value) = value {
            path.push_str(&format!("&{key}={}", encode(&value)));
        }
    }
    path
}

/// The path every attachment of a plan's nodes is under, ending in `/`
///
/// A payload's attachments start from it, each as `<id>/<name>`, as a book's start from its
/// `attachments/` folder.
///
/// # Arguments
///
/// * `plan` - The plan's full name
///
/// # Examples
///
/// ```
/// use reef_api::paths;
/// use reef_model::PlanName;
///
/// let plan = PlanName::new("reef", "central").unwrap();
/// assert_eq!(
///     format!("{}C133/shot.png", paths::attachments(&plan)),
///     "/api/v1/projects/reef/plans/central/attachments/C133/shot.png"
/// );
/// ```
pub fn attachments(plan: &PlanName) -> String {
    format!("{}/attachments/", self::plan(plan))
}

/// The path of every attachment of a plan's nodes, as one listing
///
/// # Arguments
///
/// * `plan` - The plan's full name
pub fn plan_attachments(plan: &PlanName) -> String {
    format!("{}/attachments", self::plan(plan))
}

/// The path of one node's attachments
///
/// # Arguments
///
/// * `plan` - The plan's full name
/// * `id` - The node's id
pub fn node_attachments(plan: &PlanName, id: &str) -> String {
    format!("{}{}", attachments(plan), encode(id))
}

/// The path of one of a node's attachments, by its name
///
/// # Arguments
///
/// * `plan` - The plan's full name
/// * `id` - The node's id
/// * `name` - The attachment's name, such as `shot.png`
///
/// # Examples
///
/// ```
/// use reef_api::paths;
/// use reef_model::PlanName;
///
/// let plan = PlanName::new("reef", "central").unwrap();
/// assert_eq!(
///     paths::attachment(&plan, "Item 346", "run.cast"),
///     "/api/v1/projects/reef/plans/central/attachments/Item%20346/run.cast"
/// );
/// ```
pub fn attachment(plan: &PlanName, id: &str, name: &str) -> String {
    format!("{}/{}", node_attachments(plan, id), encode(name))
}

/// The path of one of a plan's own pages' history, by its path
///
/// # Arguments
///
/// * `plan` - The plan's full name
/// * `path` - The page's path, such as `design/app.md`
///
/// # Examples
///
/// ```
/// use reef_api::paths;
/// use reef_model::PlanName;
///
/// let plan = PlanName::new("reef", "central").unwrap();
/// assert_eq!(
///     paths::page_history(&plan, "design/app.md"),
///     "/api/v1/projects/reef/plans/central/page-history/design/app.md"
/// );
/// ```
pub fn page_history(plan: &PlanName, path: &str) -> String {
    // each part is encoded, and the slashes between them kept, as a page's own path is
    let parts: Vec<String> = path.split('/').map(encode).collect();
    format!("{}/page-history/{}", self::plan(plan), parts.join("/"))
}

/// The path of a plan's own pages or its project's, which lists them and takes an edit of one
/// (C169)
///
/// # Arguments
///
/// * `of` - Whose pages
///
/// # Examples
///
/// ```
/// use reef_api::{PagesOf, paths};
/// use reef_model::PlanName;
///
/// let plan = PlanName::new("reef", "central").unwrap();
/// assert_eq!(paths::pages_of(PagesOf::Plan(&plan)), "/api/v1/projects/reef/plans/central/pages");
/// assert_eq!(paths::pages_of(PagesOf::Project("reef")), "/api/v1/projects/reef/pages");
/// ```
pub fn pages_of(of: PagesOf<'_>) -> String {
    match of {
        PagesOf::Plan(plan) => pages(plan),
        PagesOf::Project(project) => format!("{PROJECTS}/{}/pages", encode(project)),
    }
}

/// The path of one of a plan's own pages or its project's (C169)
///
/// Each part of the page's path is encoded on its own, and they stay apart.
///
/// # Arguments
///
/// * `of` - Whose pages
/// * `path` - The page's path
///
/// # Examples
///
/// ```
/// use reef_api::{PagesOf, paths};
///
/// assert_eq!(
///     paths::page_of(PagesOf::Project("reef"), "design/the app.md"),
///     "/api/v1/projects/reef/pages/design/the%20app.md"
/// );
/// ```
pub fn page_of(of: PagesOf<'_>, path: &str) -> String {
    // each part is encoded, and the slashes between them kept
    let parts: Vec<String> = path.split('/').map(encode).collect();
    format!("{}/{}", pages_of(of), parts.join("/"))
}

/// The path of one of a plan's own pages' history or its project's (C169)
///
/// # Arguments
///
/// * `of` - Whose pages
/// * `path` - The page's path
///
/// # Examples
///
/// ```
/// use reef_api::{PagesOf, paths};
///
/// assert_eq!(
///     paths::page_history_of(PagesOf::Project("reef"), "design/app.md"),
///     "/api/v1/projects/reef/page-history/design/app.md"
/// );
/// ```
pub fn page_history_of(of: PagesOf<'_>, path: &str) -> String {
    match of {
        PagesOf::Plan(plan) => page_history(plan, path),
        PagesOf::Project(project) => {
            // each part is encoded, and the slashes between them kept, as a page's own path is
            let parts: Vec<String> = path.split('/').map(encode).collect();
            format!(
                "{PROJECTS}/{}/page-history/{}",
                encode(project),
                parts.join("/")
            )
        }
    }
}

/// The path of one node's work record
///
/// # Arguments
///
/// * `node` - The node's full name
pub fn node_work(node: &NodeName) -> String {
    format!("{}/work/{}", self::plan(&node.plan), encode(&node.id))
}

/// The path a node's captures are sent to
///
/// # Arguments
///
/// * `node` - The node's full name
pub fn captures(node: &NodeName) -> String {
    format!("{}/captures", node_work(node))
}

/// The path of a node's revisions
///
/// # Arguments
///
/// * `node` - The node's full name
pub fn revisions(node: &NodeName) -> String {
    format!("{}/revisions", node_work(node))
}

/// The path of one of a node's revisions
///
/// # Arguments
///
/// * `node` - The node's full name
/// * `revision` - The revision's number
pub fn node_revision(node: &NodeName, revision: u32) -> String {
    format!("{}/{revision}", revisions(node))
}

/// The path of one file of a node's revision
///
/// Each part of the file's path is encoded on its own, and they stay apart, as a page's are.
///
/// # Arguments
///
/// * `node` - The node's full name
/// * `revision` - The revision's number
/// * `path` - The path the file is shown under
///
/// # Examples
///
/// ```
/// use reef_api::paths;
///
/// let node = "reef/central/C32".parse().unwrap();
/// assert_eq!(
///     paths::revision_file(&node, 2, "src/a b.rs"),
///     "/api/v1/projects/reef/plans/central/work/C32/revisions/2/files/src/a%20b.rs"
/// );
/// ```
pub fn revision_file(node: &NodeName, revision: u32, path: &str) -> String {
    // each part is encoded, and the slashes between them kept
    let parts: Vec<String> = path.split('/').map(encode).collect();
    format!(
        "{}/files/{}",
        node_revision(node, revision),
        parts.join("/")
    )
}

/// The path of a plan's comment threads
///
/// # Arguments
///
/// * `plan` - The plan's full name
pub fn plan_comments(plan: &PlanName) -> String {
    format!("{}/comments", self::plan(plan))
}

/// The path of one node's comment threads, which a new one is sent to
///
/// # Arguments
///
/// * `node` - The node's full name
///
/// # Examples
///
/// ```
/// use reef_api::paths;
///
/// let node = "reef/central/Item 346".parse().unwrap();
/// assert_eq!(
///     paths::node_comments(&node),
///     "/api/v1/projects/reef/plans/central/nodes/Item%20346/comments"
/// );
/// ```
pub fn node_comments(node: &NodeName) -> String {
    format!("{}/comments", self::node(&node.plan, &node.id))
}

/// The path of a node's open review
///
/// # Arguments
///
/// * `node` - The node's full name
pub fn node_review(node: &NodeName) -> String {
    format!("{}/review", self::node(&node.plan, &node.id))
}

/// The path of a node's decisions
///
/// # Arguments
///
/// * `node` - The node's full name
pub fn node_decisions(node: &NodeName) -> String {
    format!("{}/decisions", self::node(&node.plan, &node.id))
}

/// The path of a node's history
///
/// # Arguments
///
/// * `node` - The node's full name
pub fn node_history(node: &NodeName) -> String {
    format!("{}/history", self::node(&node.plan, &node.id))
}

/// The path of one comment thread
///
/// # Arguments
///
/// * `plan` - The plan's full name
/// * `thread` - The thread's number
pub fn thread(plan: &PlanName, thread: u32) -> String {
    format!("{}/{thread}", plan_comments(plan))
}

/// The path a thread's replies are sent to
///
/// # Arguments
///
/// * `plan` - The plan's full name
/// * `thread` - The thread's number
pub fn replies(plan: &PlanName, thread: u32) -> String {
    format!("{}/replies", self::thread(plan, thread))
}

/// The path a thread is marked open or resolved at
///
/// # Arguments
///
/// * `plan` - The plan's full name
/// * `thread` - The thread's number
pub fn thread_state(plan: &PlanName, thread: u32) -> String {
    format!("{}/state", self::thread(plan, thread))
}

/// The path a thread is resolved by hand at, a revision linked to it
///
/// # Arguments
///
/// * `plan` - The plan's full name
/// * `thread` - The thread's number
pub fn thread_resolution(plan: &PlanName, thread: u32) -> String {
    format!("{}/resolution", self::thread(plan, thread))
}

/// The path of one project's loops
///
/// # Arguments
///
/// * `project` - The project's name
pub fn project_loops(project: &str) -> String {
    format!("{PROJECTS}/{}/loops", encode(project))
}

/// The path of one project's loops' and sessions' history
///
/// # Arguments
///
/// * `project` - The project's name
pub fn loop_history(project: &str) -> String {
    format!("{}/history", project_loops(project))
}

/// The path of one runner's session
///
/// # Arguments
///
/// * `session` - The session's id
pub fn session(session: &str) -> String {
    format!("{SESSIONS}/{}", encode(session))
}

/// The path of one session's orders
///
/// # Arguments
///
/// * `session` - The session's id
pub fn session_orders(session: &str) -> String {
    format!("{}/orders", self::session(session))
}

/// The path of one project's runners' sessions
///
/// # Arguments
///
/// * `project` - The project's name
pub fn project_sessions(project: &str) -> String {
    format!("{PROJECTS}/{}/sessions", encode(project))
}

/// The path of one test run
///
/// # Arguments
///
/// * `run` - The run's id
pub fn test_run(run: &str) -> String {
    format!("{TEST_RUNS}/{}", encode(run))
}

/// The path of one project's test runs
///
/// # Arguments
///
/// * `project` - The project's name
pub fn project_test_runs(project: &str) -> String {
    format!("{PROJECTS}/{}/test-runs", encode(project))
}

/// The path a project's code is asked what it lacks at
///
/// # Arguments
///
/// * `project` - The project's name
pub fn code_lacks(project: &str) -> String {
    format!("{PROJECTS}/{}/code/lacks", encode(project))
}

/// The path blobs of a project's code are sent to
///
/// # Arguments
///
/// * `project` - The project's name
pub fn code_blobs(project: &str) -> String {
    format!("{PROJECTS}/{}/code/blobs", encode(project))
}

/// The path commits of a project's code are sent to
///
/// # Arguments
///
/// * `project` - The project's name
pub fn code_commits(project: &str) -> String {
    format!("{PROJECTS}/{}/code/commits", encode(project))
}

/// The path of one ingested commit of a project's code
///
/// # Arguments
///
/// * `project` - The project's name
/// * `commit` - The commit's id
pub fn code_commit(project: &str, commit: &str) -> String {
    format!("{}/{}", code_commits(project), encode(commit))
}

/// The path of one file's items at an ingested commit
///
/// # Arguments
///
/// * `project` - The project's name
/// * `commit` - The commit's id
/// * `path` - The file's path from the repo's root
///
/// # Examples
///
/// ```
/// use reef_api::paths;
///
/// assert_eq!(
///     paths::code_items("reef", "7a66", "src/lib.rs"),
///     "/api/v1/projects/reef/code/commits/7a66/items?path=src%2Flib.rs"
/// );
/// ```
pub fn code_items(project: &str, commit: &str, path: &str) -> String {
    format!(
        "{}/items?path={}",
        code_commit(project, commit),
        encode(path)
    )
}

/// The path of one item's source at an ingested commit, or its whole file's
///
/// # Arguments
///
/// * `project` - The project's name
/// * `commit` - The commit's id
/// * `path` - The file's path from the repo's root
/// * `name` - The item's name in the file, or `None` for the whole file
///
/// # Examples
///
/// ```
/// use reef_api::paths;
///
/// assert_eq!(
///     paths::code_source("reef", "7a66", "src/lib.rs", Some("<A as B>::c")),
///     "/api/v1/projects/reef/code/commits/7a66/source?path=src%2Flib.rs&name=%3CA%20as%20B%3E%3A%3Ac"
/// );
/// ```
pub fn code_source(project: &str, commit: &str, path: &str, name: Option<&str>) -> String {
    // the file, then the item's name if one is asked for
    let mut built = format!(
        "{}/source?path={}",
        code_commit(project, commit),
        encode(path)
    );
    if let Some(name) = name {
        built.push_str("&name=");
        built.push_str(&encode(name));
    }
    built
}

/// The path of the newest commit ingested on the branch a plan follows
///
/// # Arguments
///
/// * `plan` - The plan's full name
pub fn plan_code(plan: &PlanName) -> String {
    format!("{}/code", self::plan(plan))
}

/// The path that asks which edge sets a project's code lacks (C192)
///
/// # Arguments
///
/// * `project` - The project's name
pub fn code_edges_lacks(project: &str) -> String {
    format!("{PROJECTS}/{}/code/edges/lacks", encode(project))
}

/// The path edge sets of a project's code are sent to
///
/// # Arguments
///
/// * `project` - The project's name
pub fn code_edges(project: &str) -> String {
    format!("{PROJECTS}/{}/code/edges", encode(project))
}

/// The path of an ingested commit's edges, or of one item's there, both ways, if the item is
/// named
///
/// # Arguments
///
/// * `project` - The project's name
/// * `commit` - The commit's id
/// * `item` - The item's file's path and its name in it, or `None` for the commit's whole map
///
/// # Examples
///
/// ```
/// use reef_api::paths;
///
/// assert_eq!(
///     paths::code_commit_edges("reef", "7a66", None),
///     "/api/v1/projects/reef/code/commits/7a66/edges"
/// );
/// assert_eq!(
///     paths::code_commit_edges("reef", "7a66", Some(("src/lib.rs", Some("A::b")))),
///     "/api/v1/projects/reef/code/commits/7a66/edges?path=src%2Flib.rs&name=A%3A%3Ab"
/// );
/// ```
pub fn code_commit_edges(
    project: &str,
    commit: &str,
    item: Option<(&str, Option<&str>)>,
) -> String {
    // the commit's edges, then the item asked about if one is
    let mut built = format!("{}/edges", code_commit(project, commit));
    if let Some((path, name)) = item {
        built.push_str("?path=");
        built.push_str(&encode(path));
        if let Some(name) = name {
            built.push_str("&name=");
            built.push_str(&encode(name));
        }
    }
    built
}

/// The path of the coverage map kept at a commit (C196)
///
/// # Arguments
///
/// * `project` - The project's name
/// * `commit` - The commit's id
///
/// # Examples
///
/// ```
/// use reef_api::paths;
///
/// assert_eq!(
///     paths::code_commit_coverage("reef", "7a66"),
///     "/api/v1/projects/reef/code/commits/7a66/coverage"
/// );
/// ```
pub fn code_commit_coverage(project: &str, commit: &str) -> String {
    format!("{}/coverage", code_commit(project, commit))
}

/// The path of the tests that reach a set of items at a commit (C197)
///
/// # Arguments
///
/// * `project` - The project's name
/// * `commit` - The commit's id
///
/// # Examples
///
/// ```
/// use reef_api::paths;
///
/// assert_eq!(
///     paths::code_commit_reaching("reef", "7a66"),
///     "/api/v1/projects/reef/code/commits/7a66/reaching"
/// );
/// ```
pub fn code_commit_reaching(project: &str, commit: &str) -> String {
    format!("{}/reaching", code_commit(project, commit))
}

/// The path of the maps `reef test --affected` reads (C197)
///
/// # Arguments
///
/// * `project` - The project's name
///
/// # Examples
///
/// ```
/// use reef_api::paths;
///
/// assert_eq!(paths::code_maps("reef"), "/api/v1/projects/reef/code/maps");
/// ```
pub fn code_maps(project: &str) -> String {
    format!("{PROJECTS}/{}/code/maps", encode(project))
}

/// The path of the ties of a plan's pages and repo docs, or of a project's own pages, narrowed
/// to one page's or doc's if a path is named (C187)
///
/// # Arguments
///
/// * `of` - Whose pages' ties
/// * `path` - The one page's or doc's path, if one is named
///
/// # Examples
///
/// ```
/// use reef_api::{PagesOf, paths};
/// use reef_model::PlanName;
///
/// let plan = PlanName::new("reef", "central").unwrap();
/// assert_eq!(paths::ties_of(PagesOf::Plan(&plan), None), "/api/v1/projects/reef/plans/central/ties");
/// assert_eq!(paths::ties_of(PagesOf::Project("reef"), Some("docs/a b.md")), "/api/v1/projects/reef/ties?path=docs%2Fa%20b.md");
/// ```
pub fn ties_of(of: PagesOf<'_>, path: Option<&str>) -> String {
    // the plan's or the project's ties
    let ties = match of {
        PagesOf::Plan(plan) => format!("{}/ties", self::plan(plan)),
        PagesOf::Project(project) => format!("{PROJECTS}/{}/ties", encode(project)),
    };
    // narrowed to one page's or doc's
    match path {
        Some(path) => format!("{ties}?path={}", encode(path)),
        None => ties,
    }
}

/// The path of one user's tokens, as an admin lists them
///
/// # Arguments
///
/// * `user` - The user's name
pub fn tokens_of(user: &str) -> String {
    format!("{TOKENS}?user={}", encode(user))
}

/// The path of one token, by its id
///
/// # Arguments
///
/// * `id` - The token's id, as a listing of tokens shows it
pub fn token(id: &str) -> String {
    format!("{TOKENS}/{}", encode(id))
}

/// The path of one user
///
/// # Arguments
///
/// * `name` - The user's name
pub fn user(name: &str) -> String {
    format!("{USERS}/{}", encode(name))
}

/// The path of one user's password
///
/// # Arguments
///
/// * `name` - The user's name
pub fn user_password(name: &str) -> String {
    format!("{}/password", self::user(name))
}

/// The path of the change stream, narrowed to a project or to one plan
///
/// # Arguments
///
/// * `project` - Only this project's changes, or every change
/// * `plan` - Only this plan's changes within that project, or all of the project's
pub fn changes(project: Option<&str>, plan: Option<&str>) -> String {
    // each narrowing given becomes a query
    let mut queries = Vec::new();
    if let Some(project) = project {
        queries.push(format!("project={}", encode(project)));
    }
    if let Some(plan) = plan {
        queries.push(format!("plan={}", encode(plan)));
    }
    match queries.is_empty() {
        true => CHANGES.to_string(),
        false => format!("{CHANGES}?{}", queries.join("&")),
    }
}

#[cfg(test)]
mod tests {
    use super::{PLAN, encode};
    use reef_model::PlanName;

    /// Each builder fills in the template the router matches
    #[test]
    fn builders_fill_in_their_templates() {
        // a plan's path is its template, filled in
        let plan = PlanName::new("reef", "central").unwrap();
        let filled = PLAN
            .replace("{project}", "reef")
            .replace("{plan}", "central");
        assert_eq!(super::plan(&plan), filled);
        // and the routes under it add their own segment
        assert_eq!(super::nodes(&plan), format!("{filled}/nodes"));
        assert_eq!(super::node(&plan, "C53"), format!("{filled}/nodes/C53"));
        assert_eq!(super::revision(&plan), format!("{filled}/revision"));
        assert_eq!(super::payload(&plan), format!("{filled}/payload"));
        assert_eq!(super::check(&plan), format!("{filled}/check"));
        assert_eq!(super::next(&plan), format!("{filled}/next"));
        assert_eq!(super::pages(&plan), format!("{filled}/pages"));
        assert_eq!(
            super::book(&plan),
            super::BOOK
                .replace("{project}", "reef")
                .replace("{plan}", "central")
        );
        // a project's plans summed up fill in their own, beside its plans
        assert_eq!(
            super::plan_summaries("reef"),
            super::PLAN_SUMMARIES.replace("{project}", "reef")
        );
        // a page's path fills in the page's template, its slashes kept
        let page = super::PAGE
            .replace("{project}", "reef")
            .replace("{plan}", "central")
            .replace("{*path}", "design/app.md");
        assert_eq!(super::page(&plan, "design/app.md"), page);
        // and a page's history fills in its own
        let history = super::PAGE_HISTORY
            .replace("{project}", "reef")
            .replace("{plan}", "central")
            .replace("{*path}", "design/app.md");
        assert_eq!(super::page_history(&plan, "design/app.md"), history);
        // and a project's pages, one of them and its history fill in theirs (C169)
        use crate::PagesOf;
        let project_pages = PagesOf::Project("reef");
        let filled_page = |template: &str| {
            template
                .replace("{project}", "reef")
                .replace("{*path}", "design/app.md")
        };
        assert_eq!(
            super::pages_of(project_pages),
            filled_page(super::PROJECT_PAGES)
        );
        assert_eq!(
            super::page_of(project_pages, "design/app.md"),
            filled_page(super::PROJECT_PAGE)
        );
        assert_eq!(
            super::page_history_of(project_pages, "design/app.md"),
            filled_page(super::PROJECT_PAGE_HISTORY)
        );
        assert_eq!(super::page_of(PagesOf::Plan(&plan), "design/app.md"), page);
        assert_eq!(
            super::page_history_of(PagesOf::Plan(&plan), "design/app.md"),
            history
        );
        // a plan's notes, one of them and its history fill in theirs (C167)
        let filled_note = |template: &str| {
            template
                .replace("{project}", "reef")
                .replace("{plan}", "central")
                .replace("{name}", "rustfmt-scope")
        };
        assert_eq!(super::notes(&plan), filled_note(super::NOTES));
        assert_eq!(
            super::note(&plan, "rustfmt-scope"),
            filled_note(super::NOTE)
        );
        assert_eq!(
            super::note_history(&plan, "rustfmt-scope"),
            filled_note(super::NOTE_HISTORY)
        );
        // and a project's and the caller's own fill in theirs (C168)
        use crate::NotesOf;
        let project = NotesOf::Project("reef");
        assert_eq!(super::notes_of(project), filled_note(super::PROJECT_NOTES));
        assert_eq!(
            super::note_of(project, "rustfmt-scope"),
            filled_note(super::PROJECT_NOTE)
        );
        assert_eq!(
            super::note_history_of(project, "rustfmt-scope"),
            filled_note(super::PROJECT_NOTE_HISTORY)
        );
        assert_eq!(super::notes_of(NotesOf::Mine), super::MY_NOTES);
        assert_eq!(
            super::note_of(NotesOf::Mine, "rustfmt-scope"),
            filled_note(super::MY_NOTE)
        );
        assert_eq!(
            super::note_history_of(NotesOf::Mine, "rustfmt-scope"),
            filled_note(super::MY_NOTE_HISTORY)
        );
        assert_eq!(
            super::note_of(NotesOf::Plan(&plan), "rustfmt-scope"),
            filled_note(super::NOTE)
        );
        // what a plan's merge left to promote, and its project's register entries (C174)
        assert_eq!(super::promotions(&plan), filled_note(super::PROMOTIONS));
        assert_eq!(super::registers("reef"), filled_note(super::REGISTERS));
        // a plan's search and a project's fill in theirs, before their query (C171)
        use crate::{SearchOf, SearchQuery};
        let query = SearchQuery::new("rows");
        assert_eq!(
            super::search_of(SearchOf::Plan(&plan), &query),
            format!("{}?q=rows", filled_note(super::PLAN_SEARCH))
        );
        assert_eq!(
            super::search_of(SearchOf::Project("reef"), &query),
            format!("{}?q=rows", filled_note(super::PROJECT_SEARCH))
        );
        // and a plan's grep and a project's, before their query (C172)
        let query = crate::GrepQuery::new("rows");
        assert_eq!(
            super::grep_of(SearchOf::Plan(&plan), &query),
            format!("{}?pattern=rows", filled_note(super::PLAN_GREP))
        );
        assert_eq!(
            super::grep_of(SearchOf::Project("reef"), &query),
            format!("{}?pattern=rows", filled_note(super::PROJECT_GREP))
        );
        let node: reef_model::NodeName = "reef/central/C50".parse().unwrap();
        assert_eq!(
            super::node_history(&node),
            format!("{filled}/nodes/C50/history")
        );
        assert_eq!(
            super::queue_history("reef"),
            super::QUEUE_HISTORY.replace("{project}", "reef")
        );
        // and a project's queue and its next fill in theirs
        assert_eq!(
            super::queue("reef"),
            super::QUEUE.replace("{project}", "reef")
        );
        assert_eq!(
            super::project_next("reef"),
            super::PROJECT_NEXT.replace("{project}", "reef")
        );
        // and so do a project's work records, and one node's with its captures
        assert_eq!(
            super::work("reef"),
            super::WORK.replace("{project}", "reef")
        );
        assert_eq!(
            super::fetch("reef"),
            super::PROJECT_FETCH.replace("{project}", "reef")
        );
        // and its push webhook, which the guard knows by its shape, and its push secret
        let push = super::push("reef");
        assert_eq!(push, super::PROJECT_PUSH.replace("{project}", "reef"));
        assert!(super::is_push(&push));
        assert!(super::is_push(&super::push("a project")));
        for other in [
            "/api/v1/projects/push",
            "/api/v1/projects//push",
            "/api/v1/projects/a/b/push",
            "/api/v1/projects/reef/push/",
            "/api/v1/projects/reef/fetch",
        ] {
            assert!(!super::is_push(other), "{other} is a push");
        }
        assert_eq!(
            super::push_secret("reef"),
            super::PUSH_SECRET.replace("{project}", "reef")
        );
        // and its personal access token, its name encoded as every segment is
        assert_eq!(
            super::project_token("reef"),
            super::PROJECT_TOKEN.replace("{project}", "reef")
        );
        assert_eq!(
            super::project_token("a shop"),
            "/api/v1/projects/a%20shop/token"
        );
        assert_eq!(
            super::project("reef"),
            super::PROJECT.replace("{project}", "reef")
        );
        let node = plan.node("C30").unwrap();
        let work = super::NODE_WORK
            .replace("{project}", "reef")
            .replace("{plan}", "central")
            .replace("{id}", "C30");
        assert_eq!(super::node_work(&node), work);
        assert_eq!(super::captures(&node), format!("{work}/captures"));
        // and its revisions, one of them, and one of that one's files
        let revisions = super::REVISIONS
            .replace("{project}", "reef")
            .replace("{plan}", "central")
            .replace("{id}", "C30");
        assert_eq!(super::revisions(&node), revisions);
        let revision = super::NODE_REVISION
            .replace("{project}", "reef")
            .replace("{plan}", "central")
            .replace("{id}", "C30")
            .replace("{revision}", "3");
        assert_eq!(super::node_revision(&node, 3), revision);
        let file = super::REVISION_FILE
            .replace("{project}", "reef")
            .replace("{plan}", "central")
            .replace("{id}", "C30")
            .replace("{revision}", "3")
            .replace("{*path}", "src/lib.rs");
        assert_eq!(super::revision_file(&node, 3, "src/lib.rs"), file);
        // and the plan's comment threads, a node's, one thread, and its replies, state and resolution
        let fill = |template: &str| {
            template
                .replace("{project}", "reef")
                .replace("{plan}", "central")
                .replace("{id}", "C30")
                .replace("{thread}", "7")
                .replace("{session}", "k3x9-4242")
                .replace("{run}", "r-7f3a")
        };
        assert_eq!(super::plan_comments(&plan), fill(super::PLAN_COMMENTS));
        assert_eq!(super::node_comments(&node), fill(super::NODE_COMMENTS));
        assert_eq!(super::node_review(&node), fill(super::NODE_REVIEW));
        assert_eq!(super::node_decisions(&node), fill(super::NODE_DECISIONS));
        assert_eq!(super::thread(&plan, 7), fill(super::THREAD));
        assert_eq!(super::replies(&plan, 7), fill(super::REPLIES));
        assert_eq!(super::thread_state(&plan, 7), fill(super::THREAD_STATE));
        assert_eq!(
            super::thread_resolution(&plan, 7),
            fill(super::THREAD_RESOLUTION)
        );
        // and a project's loops
        assert_eq!(super::project_loops("reef"), fill(super::PROJECT_LOOPS));
        assert_eq!(super::loop_history("reef"), fill(super::LOOP_HISTORY));
        // and a runner's session, its orders and a project's sessions
        assert_eq!(super::session("k3x9-4242"), fill(super::SESSION));
        assert_eq!(
            super::session_orders("k3x9-4242"),
            fill(super::SESSION_ORDERS)
        );
        assert_eq!(
            super::project_sessions("reef"),
            fill(super::PROJECT_SESSIONS)
        );
        // and a test run and a project's runs
        assert_eq!(super::test_run("r-7f3a"), fill(super::TEST_RUN));
        assert_eq!(
            super::project_test_runs("reef"),
            fill(super::PROJECT_TEST_RUNS)
        );
        // and a project's code, its commits and a plan's newest (C186)
        assert_eq!(super::code_lacks("reef"), filled_note(super::CODE_LACKS));
        assert_eq!(super::code_blobs("reef"), filled_note(super::CODE_BLOBS));
        assert_eq!(
            super::code_commits("reef"),
            filled_note(super::CODE_COMMITS)
        );
        let commit = |template: &str| filled_note(template).replace("{commit}", "7a66");
        assert_eq!(
            super::code_commit("reef", "7a66"),
            commit(super::CODE_COMMIT)
        );
        assert_eq!(
            super::code_items("reef", "7a66", "a.rs"),
            format!("{}?path=a.rs", commit(super::CODE_ITEMS))
        );
        assert_eq!(
            super::code_source("reef", "7a66", "a.rs", None),
            format!("{}?path=a.rs", commit(super::CODE_SOURCE))
        );
        assert_eq!(super::plan_code(&plan), filled_note(super::PLAN_CODE));
        // and a project's edges, and a commit's (C192)
        assert_eq!(
            super::code_edges_lacks("reef"),
            filled_note(super::CODE_EDGES_LACKS)
        );
        assert_eq!(super::code_edges("reef"), filled_note(super::CODE_EDGES));
        assert_eq!(
            super::code_commit_edges("reef", "7a66", None),
            commit(super::CODE_COMMIT_EDGES)
        );
        // and a commit's coverage map (C196)
        assert_eq!(
            super::code_commit_coverage("reef", "7a66"),
            commit(super::CODE_COMMIT_COVERAGE)
        );
        // and the tests reaching a commit's items, and the maps --affected reads (C197)
        assert_eq!(
            super::code_commit_reaching("reef", "7a66"),
            commit(super::CODE_COMMIT_REACHING)
        );
        assert_eq!(super::code_maps("reef"), filled_note(super::CODE_MAPS));
        // and the ties of a plan's pages and docs, and of a project's pages (C187)
        assert_eq!(
            super::ties_of(PagesOf::Plan(&plan), None),
            filled_note(super::PLAN_TIES)
        );
        assert_eq!(
            super::ties_of(PagesOf::Project("reef"), Some("a.md")),
            format!("{}?path=a.md", filled_note(super::PROJECT_TIES))
        );
        // and a token, a user, their password and an admin's listing of their tokens
        let user = |template: &str| template.replace("{id}", "0a1b").replace("{name}", "ada");
        assert_eq!(super::token("0a1b"), user(super::TOKEN));
        assert_eq!(super::user("ada"), user(super::USER));
        assert_eq!(super::user_password("ada"), user(super::USER_PASSWORD));
        assert_eq!(
            super::tokens_of("ada"),
            format!("{}?user=ada", super::TOKENS)
        );
        // and a doc's page fills in the rest of the docs' template
        let page = super::DOC
            .replace("{project}", "reef")
            .replace("{plan}", "central")
            .replace("{*path}", "design/app.html");
        assert_eq!(format!("{}design/app.html", super::docs(&plan)), page);
    }

    /// Anything a segment can't hold is escaped, and nothing else
    #[test]
    fn encode_escapes_what_a_segment_cant_hold() {
        // unreserved bytes are left as they are
        assert_eq!(encode("C53.a_b-c~"), "C53.a_b-c~");
        // spaces, slashes, queries and percent signs are escaped, and so is utf-8, byte by byte
        assert_eq!(encode("a b/c?d%"), "a%20b%2Fc%3Fd%25");
        assert_eq!(encode("é"), "%C3%A9");
    }

    /// The change stream's queries are only those given
    #[test]
    fn changes_takes_only_the_narrowings_given() {
        assert_eq!(super::changes(None, None), "/api/v1/changes");
        assert_eq!(
            super::changes(Some("reef"), Some("central")),
            "/api/v1/changes?project=reef&plan=central"
        );
        assert_eq!(
            super::find_project("/src/my repo", &[]),
            "/api/v1/find-project?dir=%2Fsrc%2Fmy%20repo"
        );
        // each remote is a query of its own, in the order given
        let remotes = ["git@h:o/r.git".to_string(), "https://h/o/r".to_string()];
        assert_eq!(
            super::find_project("/src/r", &remotes),
            "/api/v1/find-project?dir=%2Fsrc%2Fr&remote=git%40h%3Ao%2Fr.git&remote=https%3A%2F%2Fh%2Fo%2Fr"
        );
    }
}
