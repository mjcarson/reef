//! Who did what: each node's, page's and queue's history of edits
//!
//! Every write to a node, a page or a project's queue keeps an entry in that one's history: who
//! made it, when, the version it left it at, and what it changed. A node's entry says its status
//! went from one to another, a criterion was met, keys were edited or its body was, rather than
//! holding the node again. A history is read newest first, a page of at most [`HISTORY_MAX`]
//! entries at a time: a [`HistoryPage`] with older entries kept names the cursor that reads them.
//!
//! An entry is kept once its write is, so a write whose entry failed to keep still stands, and
//! its history has a gap where it would be.
//!
//! Acts on what has no history of its own are kept the same way (C89): a project's and a
//! plan's registration, each act on a project's loops and sessions ([`LoopAct`]), and each act
//! on reef's users ([`UserAct`]).
//!
//! Each write to a plan's nodes or pages also keeps one plan-wide entry (C119), an [`Activity`]:
//! when, who, which nodes and pages, and which nodes went done. A plan's activity is read a page
//! at a time too (C140), an [`ActivityPage`] of [`Wrote`]s, each entry joined with what its
//! write changed of each node and page, and counted by day or by hour over a window in a time
//! zone (C142), as [`ActivityCounts`].

use reef_model::{Met, NodeName, Status};
use serde::{Deserialize, Serialize};

use crate::loops::Pane;
use crate::preference::Scope;
use crate::queue::Place;
use crate::user::{Author, TokenKind};

/// The most entries one page of a history holds, newest first
pub const HISTORY_MAX: usize = 200;

/// Which page of a history to read: the newest, or the one older than a cursor a page named
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct HistoryQuery {
    /// The cursor a page named, to read the entries older than its own, or `None` for the newest
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub older: Option<String>,
    /// The most entries the page may hold, `None` for [`HISTORY_MAX`], which is also the most
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit: Option<usize>,
}

impl HistoryQuery {
    /// The page of a history older than a cursor, as full as a page may be
    ///
    /// # Arguments
    ///
    /// * `older` - The cursor the page before named
    pub fn older<T: Into<String>>(older: T) -> Self {
        HistoryQuery {
            older: Some(older.into()),
            limit: None,
        }
    }

    /// The most entries the page holds: its limit, from 1 to [`HISTORY_MAX`]
    ///
    /// # Examples
    ///
    /// ```
    /// use reef_api::{HISTORY_MAX, HistoryQuery};
    ///
    /// assert_eq!(HistoryQuery::default().page_size(), HISTORY_MAX);
    /// let query = HistoryQuery { older: None, limit: Some(0) };
    /// assert_eq!(query.page_size(), 1);
    /// let query = HistoryQuery { older: None, limit: Some(5000) };
    /// assert_eq!(query.page_size(), HISTORY_MAX);
    /// ```
    pub fn page_size(&self) -> usize {
        // none asks for a whole page, and none may ask for more, or for nothing
        self.limit.unwrap_or(HISTORY_MAX).clamp(1, HISTORY_MAX)
    }
}

/// One page of a history: its entries, newest first, and the cursor onto the older ones
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct HistoryPage {
    /// The page's entries, newest first
    pub edits: Vec<Logged>,
    /// The cursor that reads the entries older than these, if any are kept
    ///
    /// It is opaque: hand it back as `older` to read the next page.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub older: Option<String>,
}

/// One write a history kept: who made it, when, and what it changed
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Logged {
    /// When it was made, in milliseconds since the epoch
    pub at: u64,
    /// Who made it
    #[serde(default, skip_serializing_if = "Author::is_unknown")]
    pub author: Author,
    /// The version it left its node or page at, or `None` for a removal or a queue's edit
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<u64>,
    /// Whether it came of writing the whole plan at once, as an import does
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub whole_plan: bool,
    /// What it changed, each part of it in the order a reader is told them
    pub edits: Vec<Edited>,
}

impl Logged {
    /// What it changed, as a reader is told: each part, split by `; `
    ///
    /// # Examples
    ///
    /// ```
    /// use reef_api::{Author, Edited, Logged};
    /// use reef_model::Status;
    ///
    /// let logged = Logged {
    ///     at: 1,
    ///     author: Author::default(),
    ///     version: Some(4),
    ///     whole_plan: false,
    ///     edits: vec![
    ///         Edited::Status { from: Some(Status::InProgress), to: Some(Status::Done) },
    ///         Edited::Body,
    ///     ],
    /// };
    /// assert_eq!(logged.describe(), "status in-progress → done; edited the body");
    /// ```
    pub fn describe(&self) -> String {
        // each part in turn
        let parts: Vec<String> = self.edits.iter().map(Edited::describe).collect();
        parts.join("; ")
    }
}

/// One write to a plan's nodes or pages, as its plan keeps it: when, who, what it touched, and
/// which nodes it took to done (C119)
///
/// A plan's entries are kept beside its nodes' and pages' histories, one a write, so when a plan
/// last changed and what went done in a window are read without reading every node's history.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Activity {
    /// When it was made, in milliseconds since the epoch
    pub at: u64,
    /// Who made it
    #[serde(default, skip_serializing_if = "Author::is_unknown")]
    pub author: Author,
    /// Whether it came of writing the whole plan at once, as an import does
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub whole_plan: bool,
    /// The ids of the nodes it added, changed, removed or moved, in the order it told them
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub nodes: Vec<String>,
    /// The ids of those it took to done: set done, or added done
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub done: Vec<String>,
    /// The ids of those it added, kept since C183
    ///
    /// `None` for an entry kept before then, whose added nodes are told by its edits alone.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub added: Option<Vec<String>>,
    /// The paths of the pages it added, edited or removed
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pages: Vec<String>,
    /// The names of the notes it added, edited or removed (C167)
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<String>,
}

/// One page of a plan's activity: its writes, newest first, each with what it changed of each
/// node and page, and the cursor onto the older ones (C140)
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActivityPage {
    /// The page's writes, newest first
    pub writes: Vec<Wrote>,
    /// The cursor that reads the writes older than these, if any are kept
    ///
    /// It is opaque: hand it back as `older` to read the next page.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub older: Option<String>,
}

/// What each cell of a plan's activity counts spans: a day, or an hour of one (C142)
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CountBy {
    /// A cell a day
    #[default]
    Day,
    /// A cell an hour of each day
    Hour,
}

impl CountBy {
    /// The word a query names it by
    ///
    /// # Examples
    ///
    /// ```
    /// use reef_api::CountBy;
    ///
    /// assert_eq!(CountBy::Day.as_str(), "day");
    /// assert_eq!(CountBy::Hour.as_str(), "hour");
    /// ```
    pub fn as_str(self) -> &'static str {
        match self {
            CountBy::Day => "day",
            CountBy::Hour => "hour",
        }
    }
}

/// Which counts of a plan's activity to read: by day or by hour, in which time zone, over which
/// days (C142)
///
/// Each part left out takes its default: by day, in UTC, over the window a calendar of that
/// many cells shows, ending today in that zone.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CountsQuery {
    /// What each cell spans, a day if left out
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub by: Option<CountBy>,
    /// The time zone to count in, by its IANA name such as `America/New_York`, UTC if left out
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tz: Option<String>,
    /// The window's first day in that zone, as `YYYY-MM-DD`
    ///
    /// Left out, it is the Sunday 52 weeks before this week's by day, and 27 days before the
    /// window's last by hour.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from: Option<String>,
    /// The window's last day in that zone, as `YYYY-MM-DD`, today if left out
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub to: Option<String>,
}

/// Which of a plan's nodes to name by who added them, or took them to done, and when: a user's,
/// within a span of days in a time zone (C183)
///
/// Each part left out holds for every write: any user's, from the first write kept to the
/// newest.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkedQuery {
    /// The user whose writes count, by name, a write Claude made for them included
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub user: Option<String>,
    /// The time zone the days are in, by its IANA name such as `America/New_York`, UTC if left
    /// out
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tz: Option<String>,
    /// The span's first day in that zone, as `YYYY-MM-DD`
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from: Option<String>,
    /// The span's last day in that zone, as `YYYY-MM-DD`, in the span
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub to: Option<String>,
}

/// The nodes of a plan a [`WorkedQuery`]'s writes added, and those they took to done, each in
/// the order the plan lists them (C183)
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Worked {
    /// The ids of the nodes they added that the plan still has
    #[serde(default)]
    pub added: Vec<String>,
    /// The ids of the nodes they took to done that are done now
    #[serde(default)]
    pub done: Vec<String>,
}

/// A plan's activity counted over a window of days in a time zone: how many node changes its
/// writes made in each day, or in each hour of each day (C142)
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActivityCounts {
    /// What each cell spans
    pub by: CountBy,
    /// The time zone counted in, by its IANA name
    pub tz: String,
    /// The window's first day in that zone, as `YYYY-MM-DD`
    pub from: String,
    /// The window's last day in that zone, as `YYYY-MM-DD`
    pub to: String,
    /// Each cell, oldest first: one a day, or 24 a day, by hour of the day
    pub cells: Vec<ActivityCell>,
    /// When the server counted them, in milliseconds since the epoch
    pub now: u64,
}

/// One day, or one hour of a day, of a plan's activity counts (C142)
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActivityCell {
    /// Its day in the counts' time zone, as `YYYY-MM-DD`
    pub day: String,
    /// Its hour of the day, 0 to 23, when counted by hour
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hour: Option<u8>,
    /// Its day's weekday, 0 for Sunday to 6 for Saturday
    pub weekday: u8,
    /// When it starts, in milliseconds since the epoch
    pub start: u64,
    /// When it ends, in milliseconds since the epoch, not in it
    ///
    /// An hour a change of clocks skips ends where it starts, and one it repeats spans both.
    pub end: u64,
    /// How many node changes the writes in it made: each node a write changed counts one
    pub count: u64,
}

/// One write to a plan's nodes or pages, as its activity tells it: when, who, and what it
/// changed of each (C140)
///
/// It is the write's [`Activity`] joined with the edits its nodes' and pages' histories keep
/// under the same key, so it says what `reef node log` says of each.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Wrote {
    /// When it was made, in milliseconds since the epoch
    pub at: u64,
    /// Who made it
    #[serde(default, skip_serializing_if = "Author::is_unknown")]
    pub author: Author,
    /// Whether it came of writing the whole plan at once, as an import does
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub whole_plan: bool,
    /// What it changed of each node it added, changed, removed or moved, in the order it told
    /// them
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub nodes: Vec<Touched>,
    /// What it changed of each page it added, edited or removed
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pages: Vec<Touched>,
    /// What it changed of each note it added, edited or removed (C167)
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<Touched>,
    /// The ids of the nodes it took to done: set done, or added done
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub done: Vec<String>,
}

/// What one write changed of one node, page or note of a plan (C140)
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Touched {
    /// The node's id, the page's path or the note's name
    pub name: String,
    /// The version it left it at, or `None` for a removal, an act that leaves none, or an edit
    /// its history didn't keep
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<u64>,
    /// What it changed, each part in the order a reader is told them, or none where its history
    /// didn't keep the edit
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub edits: Vec<Edited>,
}

impl Touched {
    /// What it changed, as a reader is told: each part, split by `; `, or that its history
    /// didn't keep it
    ///
    /// # Examples
    ///
    /// ```
    /// use reef_api::{Edited, Touched};
    /// use reef_model::Status;
    ///
    /// let touched = Touched {
    ///     name: "C1".to_string(),
    ///     version: Some(4),
    ///     edits: vec![Edited::Status { from: None, to: Some(Status::Done) }, Edited::Body],
    /// };
    /// assert_eq!(touched.describe(), "status unset → done; edited the body");
    /// let lost = Touched { name: "C2".to_string(), version: None, edits: Vec::new() };
    /// assert_eq!(lost.describe(), "its edit wasn't kept");
    /// ```
    pub fn describe(&self) -> String {
        // an edit its history failed to keep is said so, rather than as nothing changed
        if self.edits.is_empty() {
            return "its edit wasn't kept".to_string();
        }
        // else each part in turn
        let parts: Vec<String> = self.edits.iter().map(Edited::describe).collect();
        parts.join("; ")
    }
}

/// One part of what a write changed
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "edit", rename_all = "kebab-case")]
pub enum Edited {
    /// The node or page was added
    Added,
    /// The node or page was removed
    Removed,
    /// The node's status was changed, each side `None` for one left unsaid
    Status {
        /// The status it had
        #[serde(default, skip_serializing_if = "Option::is_none")]
        from: Option<Status>,
        /// The status it has now
        #[serde(default, skip_serializing_if = "Option::is_none")]
        to: Option<Status>,
    },
    /// One of the node's acceptance criteria was marked, or named another test
    Criterion {
        /// Its number, from 1, in the order the node lists them
        number: u32,
        /// What it says
        text: String,
        /// Whether it was met, `None` for left unsaid
        #[serde(default, skip_serializing_if = "Option::is_none")]
        from: Option<Met>,
        /// Whether it is met now, `None` for left unsaid
        #[serde(default, skip_serializing_if = "Option::is_none")]
        to: Option<Met>,
        /// The test it names now, if that changed
        #[serde(default, skip_serializing_if = "Option::is_none")]
        test: Option<String>,
        /// The attachments it names as its evidence now, if that changed (C133)
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        evidence: Vec<String>,
    },
    /// Other keys of the node's spec were edited, by name, `description`'s parts as
    /// `description.why` and so on
    Keys {
        /// The keys edited, in the order the spec writes them
        keys: Vec<String>,
    },
    /// The node's body was edited
    Body,
    /// The page's text was edited
    Text,
    /// A node was put in the queue
    Queued {
        /// The node queued
        node: NodeName,
        /// Where it was put
        at: Place,
    },
    /// A queued node was moved
    Moved {
        /// The node moved
        node: NodeName,
        /// Where it was moved to
        at: Place,
    },
    /// A node was taken off the queue
    Unqueued {
        /// The node taken off
        node: NodeName,
    },
    /// The node's work was started, by `reef start`, which leaves its version as it was
    Started {
        /// When its work record says it started, in milliseconds since the epoch
        started_at: u64,
        /// The branch checked out where it started, or `None` on a detached HEAD
        #[serde(default, skip_serializing_if = "Option::is_none")]
        branch: Option<String>,
        /// The commit HEAD was at
        start: String,
        /// Whether it was started before, so this start replaced that one
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        again: bool,
    },
    /// An act on a pane's loop, or on the session running in it
    Loop {
        /// The pane whose loop or session it was
        pane: Pane,
        /// What was done
        act: LoopAct,
    },
    /// An act on one of reef's users
    User {
        /// The user's name
        name: String,
        /// What was done
        act: UserAct,
    },
    /// The branch the plan follows was set, changed or dropped, each side `None` for its
    /// project's own
    Branched {
        /// The branch it followed
        #[serde(default, skip_serializing_if = "Option::is_none")]
        from: Option<String>,
        /// The branch it follows now
        #[serde(default, skip_serializing_if = "Option::is_none")]
        to: Option<String>,
    },
    /// The docs the plan names were set, changed or cleared, each side `None` for none (C122)
    DocsNamed {
        /// The docs it named
        #[serde(default, skip_serializing_if = "Option::is_none")]
        from: Option<String>,
        /// The docs it names now
        #[serde(default, skip_serializing_if = "Option::is_none")]
        to: Option<String>,
    },
    /// A screenshot or cast was attached to the node, which leaves its version as it was (C133)
    Attached {
        /// The attachment's name
        name: String,
        /// How many bytes it holds
        size: u64,
        /// Whether it took the place of one of the same name
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        replaced: bool,
    },
    /// One of the node's attachments was removed, which leaves its version as it was (C133)
    Detached {
        /// The attachment's name
        name: String,
    },
    /// The node moved from one plan of its project to another, its work and comments with it
    Relisted {
        /// The plan it left
        from: String,
        /// The plan it joined
        to: String,
    },
    /// A project was removed, with its plans and everything else it kept, which the admins' log
    /// keeps, since the project's own history went with it (C79)
    ProjectRemoved {
        /// The project's name
        project: String,
        /// The names of the plans it had
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        plans: Vec<String>,
        /// How many nodes went with them
        #[serde(default)]
        nodes: usize,
        /// The URL a remote project was registered by, or `None` for one registered by a
        /// directory
        #[serde(default, skip_serializing_if = "Option::is_none")]
        remote: Option<String>,
    },
    /// A plan was removed from its project, with everything it kept, which the admins' log
    /// keeps, since the plan's own history went with it (C164)
    PlanRemoved {
        /// The project it was a plan of
        project: String,
        /// The plan's name within it
        plan: String,
        /// How many nodes went with it
        #[serde(default)]
        nodes: usize,
    },
    /// An admin set a preference for everyone working a project or a plan, or cleared one,
    /// which the admins' log keeps (C151)
    PreferredForEveryone {
        /// The key
        key: String,
        /// The value it was set to, or `None` where it was cleared
        #[serde(default, skip_serializing_if = "Option::is_none")]
        value: Option<String>,
        /// The project or plan it was set for
        scope: Scope,
    },
    /// The note, page or node was promoted to its project from a plan, kept in the project's
    /// copy's history, or in the node's own for a feature or an issue kept as a register entry
    /// (C174)
    Promoted {
        /// The plan it came from, by its name within the project
        plan: String,
        /// The node it came from: the node itself, a note's first `node:` link, or the first
        /// node whose docs name a page, or `None` for none
        #[serde(default, skip_serializing_if = "Option::is_none")]
        node: Option<String>,
        /// The commit the plan's docs were read at, if it knew one
        #[serde(default, skip_serializing_if = "Option::is_none")]
        commit: Option<String>,
    },
    /// An item of a plan was listed for review on its merge, held, promoted or left, kept in the
    /// plan's own history (C174)
    Review {
        /// The item, as its link names it: `note:<name>`, `node:<ID>` or a page's path
        item: String,
        /// What was done
        act: ReviewAct,
    },
    /// A kind of edit a newer reef kept, which this one can't read
    #[serde(other)]
    Other,
}

/// What was done with one item a plan's merge left to promote or leave (C174)
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ReviewAct {
    /// It was listed for review
    Listed,
    /// It was flagged to promote, but held for review
    Held,
    /// It was promoted to the project
    Promoted,
    /// It was left in the plan
    Left,
}

impl Edited {
    /// What it changed, as a reader is told
    ///
    /// # Examples
    ///
    /// ```
    /// use reef_api::Edited;
    /// use reef_model::Met;
    ///
    /// let met = Edited::Criterion {
    ///     number: 2,
    ///     text: "Rows read back".to_string(),
    ///     from: None,
    ///     to: Some(Met::Met),
    ///     test: Some("tests/store.rs::rows".to_string()),
    ///     evidence: vec!["rows.cast".to_string()],
    /// };
    /// assert_eq!(met.describe(), "criterion 2 met, by tests/store.rs::rows, shown by rows.cast");
    /// let attached = Edited::Attached { name: "shot.png".to_string(), size: 2048, replaced: false };
    /// assert_eq!(attached.describe(), "attached shot.png (2 KiB)");
    /// let keys = Edited::Keys { keys: vec!["needs".to_string(), "title".to_string()] };
    /// assert_eq!(keys.describe(), "edited needs, title");
    /// let branched = Edited::Branched { from: None, to: Some("dev".to_string()) };
    /// assert_eq!(branched.describe(), "follows dev, not its project's branch");
    /// let named = Edited::DocsNamed { from: None, to: Some("docs/".to_string()) };
    /// assert_eq!(named.describe(), "reads its docs from `docs/`, not its root node and pages");
    /// let promoted = Edited::Promoted {
    ///     plan: "app".to_string(),
    ///     node: Some("C12".to_string()),
    ///     commit: Some("0123456789abcdef".to_string()),
    /// };
    /// assert_eq!(promoted.describe(), "promoted from plan `app` (C12) at 0123456");
    /// let left = Edited::Review { item: "note:a-trap".to_string(), act: reef_api::ReviewAct::Left };
    /// assert_eq!(left.describe(), "left note:a-trap in the plan");
    /// ```
    pub fn describe(&self) -> String {
        // a side left unsaid reads as unset
        let status = |status: &Option<Status>| status.map_or("unset", Status::as_str);
        match self {
            Edited::Added => "added".to_string(),
            Edited::Removed => "removed".to_string(),
            Edited::Status { from, to } => {
                format!("status {} → {}", status(from), status(to))
            }
            Edited::Criterion {
                number,
                from,
                to,
                test,
                evidence,
                ..
            } => {
                // its mark if that changed, then the test it names now if that did
                let mut said = format!("criterion {number}");
                if from != to {
                    said.push(' ');
                    said.push_str(to.map_or("unset", Met::as_str));
                }
                if let Some(test) = test {
                    said.push_str(match from != to {
                        true => ", by ",
                        false => " checked by ",
                    });
                    said.push_str(test);
                }
                // and the attachments that show it now, if those changed
                if !evidence.is_empty() {
                    said.push_str(", shown by ");
                    said.push_str(&evidence.join(", "));
                }
                said
            }
            Edited::Keys { keys } => format!("edited {}", keys.join(", ")),
            Edited::Body => "edited the body".to_string(),
            Edited::Text => "edited the text".to_string(),
            Edited::Queued { node, at } => format!("queued {node} {}", at.describe()),
            Edited::Moved { node, at } => format!("moved {node} {}", at.describe()),
            Edited::Unqueued { node } => format!("took {node} off the queue"),
            Edited::Loop { pane, act } => act.describe(pane),
            Edited::User { name, act } => act.describe(name),
            Edited::Started {
                branch,
                start,
                again,
                ..
            } => {
                // started, or again, then where: on its branch, at its commit's short form
                let mut said = match again {
                    true => "started again".to_string(),
                    false => "started".to_string(),
                };
                if let Some(branch) = branch {
                    said.push_str(&format!(" on {branch}"));
                }
                let short: String = start.chars().take(7).collect();
                said.push_str(&format!(" at {short}"));
                said
            }
            Edited::Branched { from, to } => {
                // the branch it follows now, then the one it followed
                let side = |branch: &Option<String>| match branch {
                    Some(branch) => branch.clone(),
                    None => "its project's branch".to_string(),
                };
                format!("follows {}, not {}", side(to), side(from))
            }
            Edited::DocsNamed { from, to } => {
                // describe each side as the docs named, or its root node and pages for none
                let side = |docs: &Option<String>| match docs {
                    Some(docs) => format!("`{docs}`"),
                    None => "its root node and pages".to_string(),
                };
                // say which docs the plan reads now before the ones it read
                match to {
                    Some(_) => format!("reads its docs from {}, not {}", side(to), side(from)),
                    None => format!("names no docs, not {}", side(from)),
                }
            }
            Edited::Attached {
                name,
                size,
                replaced,
            } => {
                // attached, or in another's place, and how big, in KiB rounded up
                let kib = size.div_ceil(1024);
                match replaced {
                    true => format!("replaced attachment {name} ({kib} KiB)"),
                    false => format!("attached {name} ({kib} KiB)"),
                }
            }
            Edited::Detached { name } => format!("removed attachment {name}"),
            Edited::Relisted { from, to } => format!("moved from plan `{from}` to `{to}`"),
            Edited::ProjectRemoved {
                project,
                plans,
                nodes,
                remote,
            } => {
                // its plans and nodes, and the URL it was registered by, if it was
                let (plans, nodes) = crate::project::plans_and_nodes(plans, *nodes);
                match remote {
                    Some(url) => format!(
                        "removed project `{project}`, registered by {url}, with {plans} and {nodes}"
                    ),
                    None => format!("removed project `{project}` with {plans} and {nodes}"),
                }
            }
            Edited::PlanRemoved {
                project,
                plan,
                nodes,
            } => {
                // the plan by its full name, and its nodes
                let (_, nodes) = crate::project::plans_and_nodes(&[], *nodes);
                format!("removed plan `{project}/{plan}` with {nodes}")
            }
            Edited::PreferredForEveryone { key, value, scope } => match value {
                // set, or cleared, for everyone working the project or plan
                Some(value) => format!("set `{key}` to `{value}` for everyone working {scope}"),
                None => format!("cleared `{key}` for everyone working {scope}"),
            },
            Edited::Promoted { plan, node, commit } => {
                // the plan, then the node and the commit's short form, where it knew them
                let mut said = format!("promoted from plan `{plan}`");
                if let Some(node) = node {
                    said.push_str(&format!(" ({node})"));
                }
                if let Some(commit) = commit {
                    let short: String = commit.chars().take(7).collect();
                    said.push_str(&format!(" at {short}"));
                }
                said
            }
            Edited::Review { item, act } => match act {
                ReviewAct::Listed => format!("listed {item} for review"),
                ReviewAct::Held => format!("held {item} for review"),
                ReviewAct::Promoted => format!("promoted {item} to the project"),
                ReviewAct::Left => format!("left {item} in the plan"),
            },
            Edited::Other => "an edit this reef can't read".to_string(),
        }
    }
}

/// An act on a pane's loop, or on the session running in it
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "act", rename_all = "kebab-case")]
pub enum LoopAct {
    /// A loop was started in the pane
    Started {
        /// The one plan it takes nodes from, or `None` for every plan of its project
        #[serde(default, skip_serializing_if = "Option::is_none")]
        plan: Option<String>,
        /// How many nodes it works at once
        width: u8,
    },
    /// The pane's paused loop was set running again
    Resumed,
    /// The pane's loop was paused, to stop once its node is done
    Paused,
    /// The pane's loop was stopped, letting go of what it held
    Stopped {
        /// The nodes it held, its own first
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        held: Vec<NodeName>,
    },
    /// The pane's loop was handed to another session, after a clear or a resume
    HandedOff {
        /// The session's id
        session: String,
    },
    /// The pane's loop took a node, and its group's members beside it
    Took {
        /// The node it works itself
        node: NodeName,
        /// The group's other nodes, each worked by a session of its own
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        members: Vec<NodeName>,
    },
    /// The pane's loop let go of everything it held
    LetGo {
        /// The nodes it held, its own first
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        held: Vec<NodeName>,
    },
    /// The pane's loop let go of one member of its group, which its group waits on no more
    Released {
        /// The member's node
        node: NodeName,
    },
    /// The pane joined another loop's member, to work its node
    Joined {
        /// The member's node
        node: NodeName,
        /// The pane whose loop holds it
        of: Pane,
    },
    /// A session was attached in the pane, to be shown in the app
    Attached {
        /// The session's id
        session: String,
    },
    /// The pane's session let go, as its runner or its terminal stopped
    Detached {
        /// The session's id
        session: String,
    },
    /// A prompt the pane's session raised was answered from the app
    Answered {
        /// The session's id
        session: String,
        /// The prompt's id
        prompt: String,
    },
    /// Something was said to Claude in the pane's session from the app, its turn ended mid-node
    Said {
        /// The session's id
        session: String,
    },
    /// An act a newer reef kept, which this one can't read
    #[serde(other)]
    Other,
}

impl LoopAct {
    /// What was done, as a reader is told, naming the pane it was done in
    ///
    /// # Arguments
    ///
    /// * `pane` - The pane whose loop or session it was
    ///
    /// # Examples
    ///
    /// ```
    /// use reef_api::LoopAct;
    /// use reef_api::loops::Pane;
    ///
    /// let pane = Pane::Claude { pid: 7 };
    /// let started = LoopAct::Started { plan: Some("central".to_string()), width: 2 };
    /// assert_eq!(
    ///     started.describe(&pane),
    ///     "started a loop in Claude Code process 7, feeding plan `central`, 2 nodes at once"
    /// );
    /// ```
    pub fn describe(&self, pane: &Pane) -> String {
        // the nodes held, by name, in the order held
        let named = |nodes: &[NodeName]| {
            let names: Vec<String> = nodes.iter().map(|node| format!("`{node}`")).collect();
            names.join(", ")
        };
        let pane = pane.describe();
        match self {
            LoopAct::Started { plan, width } => {
                // which plans it feeds, then how many nodes at once if more than one
                let mut said = match plan {
                    Some(plan) => format!("started a loop in {pane}, feeding plan `{plan}`"),
                    None => format!("started a loop in {pane}, feeding every plan"),
                };
                if *width > 1 {
                    said.push_str(&format!(", {width} nodes at once"));
                }
                said
            }
            LoopAct::Resumed => format!("set the loop in {pane} running again"),
            LoopAct::Paused => format!("paused the loop in {pane}"),
            LoopAct::Stopped { held } if held.is_empty() => format!("stopped the loop in {pane}"),
            LoopAct::Stopped { held } => {
                format!("stopped the loop in {pane}, letting go of {}", named(held))
            }
            LoopAct::HandedOff { session } => {
                format!("handed the loop in {pane} to session `{session}`")
            }
            LoopAct::Took { node, members } if members.is_empty() => {
                format!("the loop in {pane} took `{node}`")
            }
            LoopAct::Took { node, members } => {
                format!("the loop in {pane} took `{node}`, with {}", named(members))
            }
            LoopAct::LetGo { held } => {
                format!("the loop in {pane} let go of {}", named(held))
            }
            LoopAct::Released { node } => {
                format!("the loop in {pane} let go of `{node}`, a member of its group")
            }
            LoopAct::Joined { node, of } => {
                format!("{pane} joined `{node}` of the loop in {}", of.describe())
            }
            LoopAct::Attached { session } => format!("attached session `{session}` in {pane}"),
            LoopAct::Detached { session } => format!("detached session `{session}` in {pane}"),
            LoopAct::Answered { session, prompt } => {
                format!("answered prompt `{prompt}` of session `{session}` in {pane}")
            }
            LoopAct::Said { session } => {
                format!("replied to Claude in session `{session}` in {pane}")
            }
            LoopAct::Other => format!("an act on the loop in {pane} this reef can't read"),
        }
    }
}

/// An act on one of reef's users, which an admin's log keeps
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "act", rename_all = "kebab-case")]
pub enum UserAct {
    /// The user was added
    Added {
        /// Whether they were added as an admin
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        admin: bool,
    },
    /// The user was removed, with every token of theirs
    Removed {
        /// How many of their tokens were revoked with them
        revoked: usize,
    },
    /// The user's password was changed: their own, or set by an admin
    Password {
        /// Whether they changed their own, with their current one
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        own: bool,
        /// How many of their tokens were revoked with it
        #[serde(default)]
        revoked: usize,
    },
    /// One of the user's tokens was revoked, by its id
    TokenRevoked {
        /// The token's id, as a listing shows it
        id: String,
        /// What it was issued to
        kind: TokenKind,
        /// What it was for
        label: String,
    },
    /// The user was recovered as an admin on the service's host, by `reef-serve recover`
    Recovered {
        /// Whether no user had the name, so they were added
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        added: bool,
        /// How many of their tokens were revoked
        #[serde(default)]
        revoked: usize,
    },
    /// The user set one of their preferences, or cleared it
    Preferred {
        /// The key
        key: String,
        /// The value it was set to, or `None` where it was cleared
        #[serde(default, skip_serializing_if = "Option::is_none")]
        value: Option<String>,
        /// Where it was set
        scope: Scope,
    },
    /// An act a newer reef kept, which this one can't read
    #[serde(other)]
    Other,
}

impl UserAct {
    /// What was done, as a reader is told, naming the user it was done to
    ///
    /// # Arguments
    ///
    /// * `name` - The user's name
    ///
    /// # Examples
    ///
    /// ```
    /// use reef_api::UserAct;
    ///
    /// assert_eq!(UserAct::Added { admin: true }.describe("carol"), "added carol, an admin");
    /// assert_eq!(
    ///     UserAct::Password { own: false, revoked: 2 }.describe("bob"),
    ///     "set bob's password, revoking 2 tokens"
    /// );
    /// let central = reef_api::Scope::plan(&"reef/central".parse().unwrap());
    /// let auto = UserAct::Preferred {
    ///     key: "mode".to_string(),
    ///     value: Some("auto".to_string()),
    ///     scope: central,
    /// };
    /// assert_eq!(auto.describe("ada"), "ada set `mode` to `auto` for reef/central");
    /// ```
    pub fn describe(&self, name: &str) -> String {
        // how many tokens went with it, if any did
        let revoking = |revoked: usize| match revoked {
            0 => String::new(),
            1 => ", revoking 1 token".to_string(),
            revoked => format!(", revoking {revoked} tokens"),
        };
        match self {
            UserAct::Added { admin: true } => format!("added {name}, an admin"),
            UserAct::Added { admin: false } => format!("added {name}"),
            UserAct::Removed { revoked } => format!("removed {name}{}", revoking(*revoked)),
            UserAct::Password { own: true, .. } => format!("{name} changed their own password"),
            UserAct::Password {
                own: false,
                revoked,
            } => {
                format!("set {name}'s password{}", revoking(*revoked))
            }
            UserAct::TokenRevoked { id, kind, label } => {
                // a terminal's token or a browser's, by its id and what it was for
                let kind = match kind {
                    TokenKind::Cli => "terminal",
                    TokenKind::Browser => "browser",
                };
                format!("revoked {name}'s {kind} token {id} ({label})")
            }
            UserAct::Recovered { added: true, .. } => {
                format!("added {name} as an admin, recovering")
            }
            UserAct::Recovered {
                added: false,
                revoked,
            } => {
                format!("recovered {name} as an admin{}", revoking(*revoked))
            }
            UserAct::Preferred { key, value, scope } => {
                // their own, or an override for a project or a plan
                let place = match scope {
                    Scope::Own => String::new(),
                    scope => format!(" for {scope}"),
                };
                match value {
                    Some(value) => format!("{name} set `{key}` to `{value}`{place}"),
                    None => format!("{name} cleared `{key}`{place}"),
                }
            }
            UserAct::Other => format!("an act on {name} this reef can't read"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{ActivityPage, Edited, HistoryPage, Logged, LoopAct, Touched, UserAct, Wrote};
    use crate::comment::Writer;
    use crate::loops::Pane;
    use crate::preference::Scope;
    use crate::queue::Place;
    use crate::user::Author;
    use crate::user::TokenKind;
    use reef_model::NodeName;
    use reef_model::{Met, Status};
    use serde_json::json;

    /// An entry is tagged by its edits' kinds in kebab-case, and leaves out what it doesn't say
    #[test]
    fn entries_read_back_as_written() {
        let logged = Logged {
            at: 5,
            author: Author {
                user: Some("ada".to_string()),
                since: Some(1),
                by: Writer::Claude,
            },
            version: Some(3),
            whole_plan: false,
            edits: vec![
                Edited::Status {
                    from: None,
                    to: Some(Status::InProgress),
                },
                Edited::Criterion {
                    number: 1,
                    text: "Kept".to_string(),
                    from: Some(Met::Unmet),
                    to: Some(Met::Met),
                    test: None,
                    evidence: Vec::new(),
                },
                Edited::Queued {
                    node: "reef/central/C50".parse().unwrap(),
                    at: Place::Top,
                },
            ],
        };
        let value = serde_json::to_value(&logged).unwrap();
        assert_eq!(
            value,
            json!({
                "at": 5,
                "author": {"user": "ada", "since": 1, "by": "claude"},
                "version": 3,
                "edits": [
                    {"edit": "status", "to": "in-progress"},
                    {"edit": "criterion", "number": 1, "text": "Kept", "from": "unmet", "to": "met"},
                    {"edit": "queued", "node": "reef/central/C50", "at": "top"},
                ],
            })
        );
        assert_eq!(serde_json::from_value::<Logged>(value).unwrap(), logged);
        // an entry by nobody leaves its author out
        let nobody = Logged {
            author: Author::default(),
            version: None,
            edits: vec![Edited::Removed],
            ..logged
        };
        assert_eq!(
            serde_json::to_value(&nobody).unwrap(),
            json!({"at": 5, "edits": [{"edit": "removed"}]})
        );
    }

    /// A page leaves out a cursor when no older entry is kept, and reads back as written
    #[test]
    fn pages_name_their_cursor_only_when_older_edits_remain() {
        let page = HistoryPage {
            edits: vec![Logged {
                at: 2,
                author: Author::default(),
                version: Some(1),
                whole_plan: false,
                edits: vec![Edited::Added],
            }],
            older: None,
        };
        let value = serde_json::to_value(&page).unwrap();
        assert_eq!(
            value,
            json!({"edits": [{"at": 2, "version": 1, "edits": [{"edit": "added"}]}]})
        );
        assert_eq!(serde_json::from_value::<HistoryPage>(value).unwrap(), page);
        // one with older entries names the cursor onto them
        let paged = HistoryPage {
            older: Some("cursor".to_string()),
            ..page
        };
        let value = serde_json::to_value(&paged).unwrap();
        assert_eq!(value["older"], "cursor");
        assert_eq!(serde_json::from_value::<HistoryPage>(value).unwrap(), paged);
    }

    /// A plan's activity page names each write's nodes and pages with what it changed of each,
    /// leaves out what it doesn't say, and reads back as written
    #[test]
    fn activity_pages_read_back_as_written() {
        // a write by ada that set C1 done, removed C2 and edited a page
        let page = ActivityPage {
            writes: vec![Wrote {
                at: 9,
                author: Author {
                    user: Some("ada".to_string()),
                    since: Some(1),
                    by: Writer::User,
                },
                whole_plan: false,
                nodes: vec![
                    Touched {
                        name: "C1".to_string(),
                        version: Some(4),
                        edits: vec![Edited::Status {
                            from: Some(Status::InProgress),
                            to: Some(Status::Done),
                        }],
                    },
                    Touched {
                        name: "C2".to_string(),
                        version: None,
                        edits: vec![Edited::Removed],
                    },
                ],
                pages: vec![Touched {
                    name: "design/a.md".to_string(),
                    version: Some(2),
                    edits: vec![Edited::Text],
                }],
                notes: vec![Touched {
                    name: "a-trap".to_string(),
                    version: Some(1),
                    edits: vec![Edited::Added],
                }],
                done: vec!["C1".to_string()],
            }],
            older: Some("cursor".to_string()),
        };
        let value = serde_json::to_value(&page).unwrap();
        assert_eq!(
            value,
            json!({
                "writes": [{
                    "at": 9,
                    "author": {"user": "ada", "since": 1},
                    "nodes": [
                        {"name": "C1", "version": 4, "edits": [
                            {"edit": "status", "from": "in-progress", "to": "done"},
                        ]},
                        {"name": "C2", "edits": [{"edit": "removed"}]},
                    ],
                    "pages": [{"name": "design/a.md", "version": 2, "edits": [{"edit": "text"}]}],
                    "notes": [{"name": "a-trap", "version": 1, "edits": [{"edit": "added"}]}],
                    "done": ["C1"],
                }],
                "older": "cursor",
            })
        );
        assert_eq!(serde_json::from_value::<ActivityPage>(value).unwrap(), page);
        // a whole-plan write by nobody, whose node's edit wasn't kept, says only that
        let lost = Wrote {
            at: 3,
            whole_plan: true,
            nodes: vec![Touched {
                name: "C3".to_string(),
                ..Touched::default()
            }],
            ..Wrote::default()
        };
        assert_eq!(
            serde_json::to_value(&lost).unwrap(),
            json!({"at": 3, "whole_plan": true, "nodes": [{"name": "C3"}]})
        );
    }

    /// A loop's and a user's acts read back as written, and an act a newer reef keeps, fields
    /// and all, reads as one this reef can't, keeping the pane or the user it was done to
    #[test]
    fn acts_read_back_and_unknown_ones_keep_their_subject() {
        let pane = Pane::Claude { pid: 7 };
        // a start, tagged by its kind
        let started = Edited::Loop {
            pane: pane.clone(),
            act: LoopAct::Started {
                plan: None,
                width: 1,
            },
        };
        let value = serde_json::to_value(&started).unwrap();
        assert_eq!(
            value,
            json!({
                "edit": "loop",
                "pane": {"kind": "claude", "pid": 7},
                "act": {"act": "started", "width": 1},
            })
        );
        assert_eq!(serde_json::from_value::<Edited>(value).unwrap(), started);
        // an act no reef here knows, with a field of its own
        let unknown: Edited = serde_json::from_value(json!({
            "edit": "loop",
            "pane": {"kind": "claude", "pid": 7},
            "act": {"act": "renamed", "to": "elsewhere"},
        }))
        .unwrap();
        assert_eq!(
            unknown,
            Edited::Loop {
                pane,
                act: LoopAct::Other
            }
        );
        assert_eq!(
            unknown.describe(),
            "an act on the loop in Claude Code process 7 this reef can't read"
        );
        // a user's removal, and one of their acts no reef here knows
        let removed = Edited::User {
            name: "bob".to_string(),
            act: UserAct::Removed { revoked: 2 },
        };
        let value = serde_json::to_value(&removed).unwrap();
        assert_eq!(
            value,
            json!({"edit": "user", "name": "bob", "act": {"act": "removed", "revoked": 2}})
        );
        assert_eq!(serde_json::from_value::<Edited>(value).unwrap(), removed);
        assert_eq!(removed.describe(), "removed bob, revoking 2 tokens");
        let unknown: Edited = serde_json::from_value(json!({
            "edit": "user",
            "name": "bob",
            "act": {"act": "renamed", "to": "rob"},
        }))
        .unwrap();
        assert_eq!(unknown.describe(), "an act on bob this reef can't read");
        // a remote project's removal, and a local one's, which names no URL
        let removed = Edited::ProjectRemoved {
            project: "shop".to_string(),
            plans: vec!["app".to_string(), "docs".to_string()],
            nodes: 14,
            remote: Some("https://example.com/shop.git".to_string()),
        };
        let value = serde_json::to_value(&removed).unwrap();
        assert_eq!(
            value,
            json!({
                "edit": "project-removed",
                "project": "shop",
                "plans": ["app", "docs"],
                "nodes": 14,
                "remote": "https://example.com/shop.git",
            })
        );
        assert_eq!(serde_json::from_value::<Edited>(value).unwrap(), removed);
        assert_eq!(
            removed.describe(),
            "removed project `shop`, registered by https://example.com/shop.git, with 2 plans \
             (app, docs) and 14 nodes"
        );
        let local = Edited::ProjectRemoved {
            project: "notes".to_string(),
            plans: vec!["main".to_string()],
            nodes: 1,
            remote: None,
        };
        assert_eq!(
            local.describe(),
            "removed project `notes` with 1 plan (main) and 1 node"
        );
        // a plan's removal, named in full
        let plan = Edited::PlanRemoved {
            project: "shop".to_string(),
            plan: "demo".to_string(),
            nodes: 3,
        };
        let value = serde_json::to_value(&plan).unwrap();
        assert_eq!(
            value,
            json!({
                "edit": "plan-removed",
                "project": "shop",
                "plan": "demo",
                "nodes": 3,
            })
        );
        assert_eq!(serde_json::from_value::<Edited>(value).unwrap(), plan);
        assert_eq!(plan.describe(), "removed plan `shop/demo` with 3 nodes");
        // a preference set for everyone working a plan, and one cleared for a project's
        let preferred = Edited::PreferredForEveryone {
            key: "mode".to_string(),
            value: Some("plan".to_string()),
            scope: Scope::plan(&"shop/demo".parse().unwrap()),
        };
        let value = serde_json::to_value(&preferred).unwrap();
        assert_eq!(
            value,
            json!({
                "edit": "preferred-for-everyone",
                "key": "mode",
                "value": "plan",
                "scope": {"for": "plan", "project": "shop", "plan": "demo"},
            })
        );
        assert_eq!(serde_json::from_value::<Edited>(value).unwrap(), preferred);
        assert_eq!(
            preferred.describe(),
            "set `mode` to `plan` for everyone working shop/demo"
        );
        let cleared = Edited::PreferredForEveryone {
            key: "mode".to_string(),
            value: None,
            scope: Scope::Project {
                project: "shop".to_string(),
            },
        };
        assert_eq!(
            cleared.describe(),
            "cleared `mode` for everyone working shop"
        );
    }

    /// Each act is told plainly, naming its pane or its user
    #[test]
    fn acts_are_told_plainly() {
        let pane = Pane::Claude { pid: 7 };
        let node = |id: &str| -> NodeName { format!("reef/central/{id}").parse().unwrap() };
        let loop_told = |act: LoopAct| act.describe(&pane);
        assert_eq!(
            loop_told(LoopAct::Stopped { held: Vec::new() }),
            "stopped the loop in Claude Code process 7"
        );
        assert_eq!(
            loop_told(LoopAct::LetGo {
                held: vec![node("C1"), node("C2")]
            }),
            "the loop in Claude Code process 7 let go of `reef/central/C1`, `reef/central/C2`"
        );
        assert_eq!(
            loop_told(LoopAct::Released { node: node("C3") }),
            "the loop in Claude Code process 7 let go of `reef/central/C3`, a member of its group"
        );
        assert_eq!(
            loop_told(LoopAct::Answered {
                session: "s1".to_string(),
                prompt: "p2".to_string()
            }),
            "answered prompt `p2` of session `s1` in Claude Code process 7"
        );
        let user_told = |act: UserAct| act.describe("bob");
        assert_eq!(
            user_told(UserAct::Password {
                own: true,
                revoked: 0
            }),
            "bob changed their own password"
        );
        assert_eq!(
            user_told(UserAct::TokenRevoked {
                id: "3f9a".to_string(),
                kind: TokenKind::Browser,
                label: "a phone".to_string()
            }),
            "revoked bob's browser token 3f9a (a phone)"
        );
        assert_eq!(
            user_told(UserAct::Recovered {
                added: false,
                revoked: 1
            }),
            "recovered bob as an admin, revoking 1 token"
        );
    }

    /// An edit a newer reef kept reads as one this reef can't, rather than failing the history
    #[test]
    fn unknown_edits_read_as_other() {
        let logged: Logged = serde_json::from_value(json!({
            "at": 1,
            "edits": [{"edit": "renamed"}, {"edit": "body"}],
        }))
        .unwrap();
        assert_eq!(logged.edits, vec![Edited::Other, Edited::Body]);
        assert_eq!(
            logged.describe(),
            "an edit this reef can't read; edited the body"
        );
    }

    /// Each kind of edit is told plainly
    #[test]
    fn edits_are_told_plainly() {
        let node = || "reef/central/C1".parse().unwrap();
        let told = |edit: Edited| edit.describe();
        assert_eq!(told(Edited::Added), "added");
        assert_eq!(
            told(Edited::Status {
                from: Some(Status::Todo),
                to: None
            }),
            "status todo → unset"
        );
        assert_eq!(
            told(Edited::Criterion {
                number: 4,
                text: "t".to_string(),
                from: Some(Met::Met),
                to: Some(Met::Met),
                test: Some("tests/a.rs::b".to_string()),
                evidence: Vec::new(),
            }),
            "criterion 4 checked by tests/a.rs::b"
        );
        assert_eq!(
            told(Edited::Attached {
                name: "run.cast".to_string(),
                size: 3000,
                replaced: true,
            }),
            "replaced attachment run.cast (3 KiB)"
        );
        assert_eq!(
            told(Edited::Detached {
                name: "shot.png".to_string()
            }),
            "removed attachment shot.png"
        );
        assert_eq!(told(Edited::Text), "edited the text");
        assert_eq!(
            told(Edited::Moved {
                node: node(),
                at: Place::Before("reef/central/C2".parse().unwrap()),
            }),
            "moved reef/central/C1 before reef/central/C2"
        );
        assert_eq!(
            told(Edited::Unqueued { node: node() }),
            "took reef/central/C1 off the queue"
        );
        assert_eq!(
            told(Edited::Started {
                started_at: 1,
                branch: Some("main".to_string()),
                start: "1a2b3c4d5e6f".to_string(),
                again: false,
            }),
            "started on main at 1a2b3c4"
        );
        assert_eq!(
            told(Edited::Started {
                started_at: 1,
                branch: None,
                start: "1a2b3c4d5e6f".to_string(),
                again: true,
            }),
            "started again at 1a2b3c4"
        );
    }

    /// A start reads back as written, leaving out a branch it hasn't and a first start's `again`
    #[test]
    fn starts_read_back_as_written() {
        let started = Edited::Started {
            started_at: 7,
            branch: None,
            start: "abc".to_string(),
            again: false,
        };
        let value = serde_json::to_value(&started).unwrap();
        assert_eq!(
            value,
            json!({"edit": "started", "started_at": 7, "start": "abc"})
        );
        assert_eq!(serde_json::from_value::<Edited>(value).unwrap(), started);
    }
}
