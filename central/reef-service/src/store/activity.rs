//! Each plan's activity: an entry a write to its nodes or pages, newest first (C119)
//!
//! - **Told from a write's history.** A write's history names each subject it changed, so the
//!   entries of a plan's nodes and pages say which plan it wrote and what of it: the nodes it
//!   added, changed, removed or moved, the ones it took to done, and the pages. A start writes a
//!   node's work record, not the node, so its entry is no plan's. A queue's, a loop's, a user's,
//!   a registration's and a branch's subjects aren't a node's or a page's, so they are none
//!   either.
//! - **Kept as the history is.** One row a plan the write touched, under the write's own key,
//!   in the same bundle as the first of its edit rows, once the write has landed. One that fails
//!   to keep leaves the write standing, as its edits do.
//! - **Its last update is its newest entry,** or its listing for a plan none of whose writes was
//!   kept, such as one written only before C119.
//! - **Done in a window is done now.** A window reads its entries from its end back, a page at a
//!   time, and stops at the first older than its start, since keys count down. Of the nodes they
//!   took to done, only those done now are counted, so one set back or removed since isn't.
//! - **Paged as a history is, joined with its edits by key** (C140). A plan's activity reads a
//!   page of at most 200 entries, newest first, one past the page to know whether to name the
//!   cursor onto the older ones. Each entry is joined with the edit rows its write kept under the
//!   same key, one get over its nodes' and pages' partitions, a few entries at a time, so a write
//!   says what it changed of each as `reef node log` does. A subject whose edit failed to keep is
//!   named with none.
//! - **A window reads only its own writes** (C142). The timeline's filter reads a page of the
//!   writes within a window, starting past its end and stopping at its start, and a window's
//!   counts read each entry in it, a page at a time as its done nodes are read, counting the
//!   nodes each changed in the day or hour whose span holds it.

use futures_util::{StreamExt, TryStreamExt, stream};
use reef_api::{
    Activity, ActivityCounts, ActivityPage, Author, CountsQuery, Edited, HistoryQuery, Logged,
    Updated, Wrote,
};
use reef_model::{PlanName, Status};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::ops::Range;
use tracing::instrument;

use super::Store;
use super::counts::Window;
use super::history::{self, BadCursor, Pending, is_cursor};
use crate::backend::Backend;
use crate::schema::ActivityRow;

/// How many of a plan's entries a window's read takes at a time
const ACTIVITY_PAGE: usize = 500;

/// How many of a page's entries are joined with their edits at once
const JOINS_AT_ONCE: usize = 16;

/// What a subject of a write is of its plan: one of its nodes, or one of its pages
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Touched<'a> {
    /// A node, by its id
    Node(&'a str),
    /// A page, by its path
    Page(&'a str),
}

/// The plan a subject's edits belong to, and what of it they touched, for a node's or a page's
/// subject; `None` for any other
///
/// It undoes `history::node_subject` and `history::page_subject`: a plan's name and a node's id
/// never hold a `/`, so the first two split them, and a page's path keeps the rest.
///
/// # Arguments
///
/// * `subject` - The subject's partition, such as `node/<plan>/<id>`
fn touched(subject: &str) -> Option<(&str, Touched<'_>)> {
    // its kind, its plan, then the node's id or the page's path
    let (kind, rest) = subject.split_once('/')?;
    let (plan, tail) = rest.split_once('/')?;
    match kind {
        "node" => Some((plan, Touched::Node(tail))),
        "page" => Some((plan, Touched::Page(tail))),
        _ => None,
    }
}

/// The cursor a window's read starts after: past every key stamped at or after the window's end
///
/// A key is its stamp's part, then `.`, which sorts before `/`, so every key of that stamp sorts
/// before this and every key of an earlier one after it.
///
/// # Arguments
///
/// * `end` - The window's end, in milliseconds since the epoch, not in it
fn window_cursor(end: u64) -> String {
    format!("{:020}/", u64::MAX - end)
}

/// What a write changed of one of its plan's nodes or pages, from the edit its history kept, or
/// none where it kept none
///
/// # Arguments
///
/// * `name` - The node's id, or the page's path
/// * `subject` - Its subject's partition
/// * `kept` - The write's edits, by subject
fn touched_in(name: &str, subject: &str, kept: &HashMap<String, Logged>) -> reef_api::Touched {
    match kept.get(subject) {
        // the version it left and what it changed, as its own history tells it
        Some(logged) => reef_api::Touched {
            name: name.to_string(),
            version: logged.version,
            edits: logged.edits.clone(),
        },
        // a subject whose edit failed to keep is named with nothing it changed
        None => reef_api::Touched {
            name: name.to_string(),
            ..reef_api::Touched::default()
        },
    }
}

/// Each plan's activity row for one write, from its subjects' parts: one a plan whose nodes or
/// pages it wrote, by plan name, none for a write that wrote neither
///
/// # Arguments
///
/// * `project` - The project every subject belongs to
/// * `key` - The write's key, its edits' own
/// * `at` - The write's stamp
/// * `author` - Who made the write
/// * `whole_plan` - Whether it wrote the whole plan at once
/// * `pending` - Each subject's part of it
pub(super) fn activity_rows(
    project: &str,
    key: &str,
    at: u64,
    author: &Author,
    whole_plan: bool,
    pending: &[Pending],
) -> Vec<ActivityRow> {
    // each plan's entry, its nodes and pages in the order the write told them
    let mut plans: BTreeMap<&str, Activity> = BTreeMap::new();
    for part in pending {
        // only a node's or a page's subject is a plan's
        let Some((plan, touched)) = touched(&part.subject) else {
            continue;
        };
        // a start writes the node's work record, not the node
        if part
            .edits
            .iter()
            .all(|edit| matches!(edit, Edited::Started { .. }))
        {
            continue;
        }
        let entry = plans.entry(plan).or_insert_with(|| Activity {
            at,
            author: author.clone(),
            whole_plan,
            ..Activity::default()
        });
        match touched {
            Touched::Node(id) => {
                entry.nodes.push(id.to_string());
                // and among the ones it took to done, if it did
                if part.went_done {
                    entry.done.push(id.to_string());
                }
            }
            Touched::Page(path) => entry.pages.push(path.to_string()),
        }
    }
    // each kept as JSON under the write's own key
    plans
        .into_iter()
        .filter_map(|(plan, entry)| match serde_json::to_string(&entry) {
            Ok(record) => Some(ActivityRow {
                project: project.to_string(),
                plan: plan.to_string(),
                key: key.to_string(),
                record,
            }),
            Err(error) => {
                tracing::warn!(project, plan, %error, "a plan's activity couldn't be kept as JSON");
                None
            }
        })
        .collect()
}

impl<B: Backend> Store<B> {
    /// Reads a page of a plan's activity, newest first, after a key if one is named: each entry
    /// with its key
    ///
    /// # Arguments
    ///
    /// * `plan` - The plan's full name
    /// * `older` - The key to read the entries after, or `None` for the newest
    /// * `limit` - The most entries to read
    #[instrument(name = "Store::activity_page", skip_all, err(Debug))]
    async fn activity_page(
        &self,
        plan: &PlanName,
        older: Option<&str>,
        limit: usize,
    ) -> anyhow::Result<Vec<(String, Activity)>> {
        let rows = self.backend.activity(plan, older, limit).await?;
        rows.into_iter()
            .map(|row| {
                // a row of another plan whose key hashed the same is a collision, not an entry
                anyhow::ensure!(
                    row.project == plan.project && row.plan == plan.plan,
                    "activity row `{}` of `{}/{}` was stored where `{plan}`'s activity is: their \
                     partition keys' hashes collide",
                    row.key,
                    row.project,
                    row.plan
                );
                let entry = serde_json::from_str(&row.record).map_err(|error| {
                    anyhow::anyhow!("activity `{}` of `{plan}`: {error}", row.key)
                })?;
                Ok((row.key, entry))
            })
            .collect()
    }

    /// Reads a page of a plan's writes, newest first, each with what it changed of each of its
    /// nodes and pages, and the cursor onto the older ones when any are kept (C140)
    ///
    /// # Arguments
    ///
    /// * `plan` - The plan's full name
    /// * `query` - Which page to read, and how many writes it may hold
    #[instrument(name = "Store::plan_activity", skip_all, err(Debug))]
    pub async fn plan_activity(
        &self,
        plan: &PlanName,
        query: &HistoryQuery,
    ) -> anyhow::Result<ActivityPage> {
        // every write, from the newest
        self.plan_activity_within(plan, query, 0..u64::MAX).await
    }

    /// Reads a page of a plan's writes within a window, newest first, each with what it changed
    /// of each of its nodes and pages, and the cursor onto the older ones in the window when any
    /// are kept (C142)
    ///
    /// # Arguments
    ///
    /// * `plan` - The plan's full name
    /// * `query` - Which page to read, and how many writes it may hold
    /// * `window` - The window, in milliseconds since the epoch, its start in it and its end not
    #[instrument(name = "Store::plan_activity_within", skip_all, err(Debug))]
    pub async fn plan_activity_within(
        &self,
        plan: &PlanName,
        query: &HistoryQuery,
        window: Range<u64>,
    ) -> anyhow::Result<ActivityPage> {
        // a cursor this store never handed out is refused, rather than read as a key
        let older = query.older.as_deref();
        if let Some(older) = older
            && !is_cursor(older)
        {
            return Err(BadCursor(older.to_string()).into());
        }
        // an empty window holds no write
        if window.is_empty() {
            return Ok(ActivityPage::default());
        }
        // past the cursor, else past every write at or after a window's end, else the newest
        let after = match older {
            Some(older) => Some(older.to_string()),
            None if window.end < u64::MAX => Some(window_cursor(window.end)),
            None => None,
        };
        // one entry past the page, which says whether any older one is kept
        let limit = query.page_size();
        let mut entries = self
            .activity_page(plan, after.as_deref(), limit + 1)
            .await?;
        // the first older than the window's start ends it, since every one after is older still
        let within = entries
            .iter()
            .take_while(|(_, entry)| entry.at >= window.start)
            .count();
        entries.truncate(within);
        let more = entries.len() > limit;
        entries.truncate(limit);
        // the page's last key is the cursor onto the next, if there is a next
        let older = match more {
            true => entries.last().map(|(key, _)| key.clone()),
            false => None,
        };
        // each entry joined with its edits, a few at a time, in the page's order
        let writes = stream::iter(entries)
            .map(|(key, entry)| self.join_activity(plan, key, entry))
            .buffered(JOINS_AT_ONCE)
            .try_collect()
            .await?;
        Ok(ActivityPage { writes, older })
    }

    /// One entry of a plan's activity joined with the edits its write kept, under its key, of
    /// each node and page it names
    ///
    /// # Arguments
    ///
    /// * `plan` - The plan's full name
    /// * `key` - The entry's key, which its write's edit rows share
    /// * `entry` - The entry
    #[instrument(name = "Store::join_activity", skip_all, err(Debug))]
    async fn join_activity(
        &self,
        plan: &PlanName,
        key: String,
        entry: Activity,
    ) -> anyhow::Result<Wrote> {
        // the subject of each node and page it names, in its order
        let nodes = entry
            .nodes
            .iter()
            .map(|id| Ok(history::node_subject(&plan.node(id)?)))
            .collect::<anyhow::Result<Vec<String>>>()?;
        let pages: Vec<String> = entry
            .pages
            .iter()
            .map(|path| history::page_subject(plan, path))
            .collect();
        // the edit rows its write kept under its key, one get over them all
        let wanted: HashSet<&String> = nodes.iter().chain(&pages).collect();
        let subjects = wanted.iter().map(|subject| (*subject).clone()).collect();
        let rows = self.backend.edits_at(&plan.project, &key, subjects).await?;
        // each by its subject, a row of another project, subject or key being a collision
        let mut kept: HashMap<String, Logged> = HashMap::with_capacity(rows.len());
        for row in rows {
            anyhow::ensure!(
                row.project == plan.project && row.key == key && wanted.contains(&row.subject),
                "edit row `{}` of `{}/{}` was read as one of `{plan}`'s write `{key}`: their \
                 partition keys' hashes collide",
                row.key,
                row.project,
                row.subject
            );
            let logged = serde_json::from_str(&row.record).map_err(|error| {
                anyhow::anyhow!("edit `{key}` of `{}/{}`: {error}", row.project, row.subject)
            })?;
            kept.insert(row.subject, logged);
        }
        // each node and page in the order the entry names them, with what the write changed
        let nodes = entry
            .nodes
            .iter()
            .zip(&nodes)
            .map(|(id, subject)| touched_in(id, subject, &kept))
            .collect();
        let pages = entry
            .pages
            .iter()
            .zip(&pages)
            .map(|(path, subject)| touched_in(path, subject, &kept))
            .collect();
        Ok(Wrote {
            at: entry.at,
            author: entry.author,
            whole_plan: entry.whole_plan,
            nodes,
            pages,
            done: entry.done,
        })
    }

    /// When a plan was last written, and by whom: its newest write to its nodes or pages, else
    /// its listing, for a plan none of whose writes was kept
    ///
    /// A plan written only before C119, or whose every write's history failed to keep, answers
    /// its listing until its next write. `None` means neither is kept.
    ///
    /// # Arguments
    ///
    /// * `plan` - The plan's full name
    #[instrument(name = "Store::plan_updated", skip_all, err(Debug))]
    pub async fn plan_updated(&self, plan: &PlanName) -> anyhow::Result<Option<Updated>> {
        // its newest entry, if it has one
        let newest = self.activity_page(plan, None, 1).await?;
        if let Some((_, entry)) = newest.into_iter().next() {
            return Ok(Some(Updated {
                at: entry.at,
                author: entry.author,
            }));
        }
        // else its listing
        Ok(self.plan_registered(plan).await.map(Updated::from))
    }

    /// The ids of a plan's nodes done now that a write in a window took to done, in the order
    /// the plan lists them
    ///
    /// A node set back or removed since isn't counted, nor is one moved in done, since its going
    /// done is its old plan's.
    ///
    /// # Arguments
    ///
    /// * `plan` - The plan's full name
    /// * `window` - The window, in milliseconds since the epoch, its start in it and its end not
    #[instrument(name = "Store::plan_done", skip_all, err(Debug))]
    pub async fn plan_done(
        &self,
        plan: &PlanName,
        window: Range<u64>,
    ) -> anyhow::Result<Vec<String>> {
        // every node an entry in the window took to done
        let mut went: HashSet<String> = HashSet::new();
        self.each_in_window(plan, window, |entry| went.extend(entry.done))
            .await?;
        // nothing taken to done is nothing to read the plan for
        if went.is_empty() {
            return Ok(Vec::new());
        }
        // of those, only the ones done now
        let listing = self.list(plan).await?;
        Ok(listing
            .nodes
            .into_iter()
            .filter(|node| node.spec.status == Some(Status::Done) && went.contains(&node.spec.id))
            .map(|node| node.spec.id)
            .collect())
    }

    /// Counts a plan's node changes by day or by hour over a window of days in a time zone: each
    /// node a write changed counts one, in the cell whose span holds the write (C142)
    ///
    /// A query naming a zone reef doesn't know, a day that isn't one, or a window that runs
    /// backwards or past its cap is refused with [`BadCounts`](super::BadCounts).
    ///
    /// # Arguments
    ///
    /// * `plan` - The plan's full name
    /// * `query` - What to count by, in which zone, over which days
    /// * `now` - The time now, in milliseconds since the epoch, whose day in the zone is today
    #[instrument(name = "Store::plan_activity_counts", skip_all, err(Debug))]
    pub async fn plan_activity_counts(
        &self,
        plan: &PlanName,
        query: &CountsQuery,
        now: u64,
    ) -> anyhow::Result<ActivityCounts> {
        // the window's cells, each with its span
        let mut window = Window::new(query, now)?;
        // each write in it counted in its cell, by the nodes it changed
        let span = window.span();
        self.each_in_window(plan, span, |entry| {
            window.count(entry.at, entry.nodes.len() as u64)
        })
        .await?;
        Ok(window.into_counts(now))
    }

    /// Hands each entry of a plan's activity in a window to a closure, newest first, reading a
    /// page at a time from the window's end back and stopping at the first older than its start
    ///
    /// # Arguments
    ///
    /// * `plan` - The plan's full name
    /// * `window` - The window, in milliseconds since the epoch, its start in it and its end not
    /// * `each` - What to do with each entry
    #[instrument(name = "Store::each_in_window", skip_all, err(Debug))]
    async fn each_in_window(
        &self,
        plan: &PlanName,
        window: Range<u64>,
        mut each: impl FnMut(Activity),
    ) -> anyhow::Result<()> {
        // an empty window holds nothing
        if window.is_empty() {
            return Ok(());
        }
        // from past every entry at or after its end, a page at a time
        let mut older = Some(window_cursor(window.end));
        loop {
            let page = self
                .activity_page(plan, older.as_deref(), ACTIVITY_PAGE)
                .await?;
            let ended = page.len() < ACTIVITY_PAGE;
            older = page.last().map(|(key, _)| key.clone());
            for (_, entry) in page {
                // the first older than its start ends it, since every one after is older still
                if entry.at < window.start {
                    return Ok(());
                }
                each(entry);
            }
            // a page short of full was the last
            if ended || older.is_none() {
                return Ok(());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Touched, activity_rows, touched, window_cursor};
    use crate::backend::Backend;
    use crate::schema::ActivityRow;
    use crate::store::history::{self, Pending, edit_key};
    use crate::store::{Proposal, Store};
    use reef_api::{
        Activity, Author, Checked, CountBy, CountsQuery, Edited, HistoryQuery, NodePut, NodeWrite,
        Writer,
    };
    use reef_model::{Diagnostic, PlanName, Status};
    use std::path::Path;

    /// A check that finds no problem in any write, so a test judges only what it keeps
    ///
    /// # Arguments
    ///
    /// * `_proposal` - The plan as it stands and as the write would leave it
    async fn no_problems(_proposal: Proposal) -> anyhow::Result<Vec<Diagnostic>> {
        Ok(Vec::new())
    }

    /// A user signed in, writing for themselves
    ///
    /// # Arguments
    ///
    /// * `name` - The user's name
    fn user(name: &str) -> Author {
        Author {
            user: Some(name.to_string()),
            since: Some(1),
            by: Writer::User,
        }
    }

    /// A subject's part of a write, which took no node to done
    ///
    /// # Arguments
    ///
    /// * `subject` - The subject's partition
    /// * `edits` - What the write changed of it
    fn part(subject: &str, edits: Vec<Edited>) -> Pending {
        Pending {
            subject: subject.to_string(),
            version: None,
            edits,
            went_done: false,
        }
    }

    /// A node's and a page's subjects name their plan and what of it they are, and no other
    /// subject does
    #[test]
    fn only_nodes_and_pages_are_a_plans() -> anyhow::Result<()> {
        let plan = PlanName::new("reef", "central")?;
        // a node's and a page's, the page's path whole
        let node = history::node_subject(&plan.node("C119")?);
        assert_eq!(touched(&node), Some(("central", Touched::Node("C119"))));
        let page = history::page_subject(&plan, "design/app.md");
        assert_eq!(
            touched(&page),
            Some(("central", Touched::Page("design/app.md")))
        );
        // a queue's, a plan's listing, a project's, the loops' and the users' are none
        for subject in [
            "queue",
            "queue/central",
            "plan/central",
            "project",
            "loops",
            "users",
        ] {
            assert_eq!(touched(subject), None, "{subject}");
        }
        Ok(())
    }

    /// One write keeps an entry a plan whose nodes or pages it wrote, a start and a queue's edit
    /// being none of a plan's
    #[test]
    fn a_write_keeps_an_entry_a_plan() {
        let ada = user("ada");
        let mut done = part("node/central/C1", vec![Edited::Added]);
        done.went_done = true;
        let started = Edited::Started {
            started_at: 5,
            branch: None,
            start: "ec6614e".to_string(),
            again: false,
        };
        let pending = vec![
            done,
            part("node/central/C2", vec![Edited::Body]),
            part("node/central/C3", vec![started]),
            part("page/central/design/a.md", vec![Edited::Text]),
            part("node/side/C9", vec![Edited::Removed]),
            part("queue", vec![Edited::Removed]),
        ];
        let rows = activity_rows("reef", "k", 7, &ada, false, &pending);
        // one row a plan, by name, each under the write's key
        let plans: Vec<(&str, &str)> = rows
            .iter()
            .map(|row| (row.plan.as_str(), row.key.as_str()))
            .collect();
        assert_eq!(plans, [("central", "k"), ("side", "k")]);
        let central: Activity = serde_json::from_str(&rows[0].record).expect("it reads back");
        assert_eq!(
            central,
            Activity {
                at: 7,
                author: ada.clone(),
                whole_plan: false,
                nodes: vec!["C1".to_string(), "C2".to_string()],
                done: vec!["C1".to_string()],
                pages: vec!["design/a.md".to_string()],
            }
        );
        let side: Activity = serde_json::from_str(&rows[1].record).expect("it reads back");
        assert_eq!(side.nodes, ["C9"]);
        // and a write of none of a plan's keeps none
        let queued = activity_rows("reef", "k", 7, &ada, false, &pending[5..]);
        assert!(queued.is_empty());
    }

    /// A window's cursor sorts after every key stamped at or after its end, and before every
    /// key stamped earlier
    #[test]
    fn a_windows_cursor_starts_before_its_end() {
        let cursor = window_cursor(1_000);
        for nonce in [0, u64::MAX] {
            assert!(edit_key(1_000, nonce) < cursor);
            assert!(edit_key(1_001, nonce) < cursor);
            assert!(edit_key(999, nonce) > cursor);
        }
    }

    /// A batch put that marks two nodes done keeps one plan entry naming both, with its author
    /// and the time its edits were kept at
    #[tokio::test]
    async fn a_batch_marking_two_done_keeps_one_entry() -> anyhow::Result<()> {
        // a plan with two nodes, added by ada
        let store = Store::memory();
        store
            .add_project(
                "reef",
                Path::new(env!("CARGO_MANIFEST_DIR")),
                &reef_api::NOBODY,
            )
            .await?;
        let plan = PlanName::new("reef", "central")?;
        store.add_plan(&plan, &reef_api::NOBODY).await?;
        let (ada, bob) = (user("ada"), user("bob"));
        let added = vec![
            NodePut::new(NodeWrite::new("C1", 0), None),
            NodePut::new(NodeWrite::new("C2", 1), None),
        ];
        store.put_checked(&plan, added, &ada, no_problems).await?;
        // bob marks both done in one batch
        let done = |id: &str, order: u64| {
            let mut node = NodeWrite::new(id, order);
            node.spec.status = Some(Status::Done);
            NodePut::new(node, Some(1))
        };
        let batch = vec![done("C1", 0), done("C2", 1)];
        let checked = store.put_checked(&plan, batch, &bob, no_problems).await?;
        assert!(matches!(checked, Checked::Applied { .. }), "{checked:?}");
        // the plan keeps one entry for it, newest, beside the one that added them
        let rows = store.backend().activity(&plan, None, 10).await?;
        assert_eq!(rows.len(), 2);
        let entry: Activity = serde_json::from_str(&rows[0].record)?;
        assert_eq!(entry.author, bob);
        assert_eq!(entry.nodes, ["C1", "C2"]);
        assert_eq!(entry.done, ["C1", "C2"]);
        assert!(!entry.whole_plan && entry.pages.is_empty());
        // at the time, and under the key, its nodes' own edits were kept at
        let node = store
            .node_history(&plan.node("C1")?, &HistoryQuery::default())
            .await?;
        assert_eq!(entry.at, node.edits[0].at);
        let first = store
            .backend()
            .edits("reef", "node/central/C2", None, 1)
            .await?;
        assert_eq!(rows[0].key, first[0].key);
        // and the one that added them took neither to done
        let earlier: Activity = serde_json::from_str(&rows[1].record)?;
        assert_eq!(earlier.author, ada);
        assert_eq!(earlier.nodes, ["C1", "C2"]);
        assert!(earlier.done.is_empty());
        Ok(())
    }

    /// A row stored in a plan's activity under another plan's key is an error, never an entry
    #[tokio::test]
    async fn collided_activity_row_is_an_error() -> anyhow::Result<()> {
        // a row of another plan's, landing in this one's partition as a hash collision would
        let store = Store::memory();
        let plan = PlanName::new("reef", "central")?;
        let stray = ActivityRow {
            project: "reef".to_string(),
            plan: "side".to_string(),
            key: edit_key(5, 0),
            record: serde_json::to_string(&Activity::default())?,
        };
        store.backend().plant_activity(&plan, stray);
        // the last update and a window's done both catch it
        let updated = store
            .plan_updated(&plan)
            .await
            .expect_err("a collided row was read as an update");
        assert!(format!("{updated:#}").contains("collide"), "{updated:#}");
        let done = store
            .plan_done(&plan, 0..u64::MAX)
            .await
            .expect_err("a collided row was read as an entry");
        assert!(format!("{done:#}").contains("collide"), "{done:#}");
        // and so does a page of its activity
        let page = store
            .plan_activity(&plan, &HistoryQuery::default())
            .await
            .expect_err("a collided row was read as a write");
        assert!(format!("{page:#}").contains("collide"), "{page:#}");
        Ok(())
    }

    /// An edit row stored where one of a write's nodes' edits is, under its key, but of another
    /// subject, is an error when the write is joined with its edits, never what it changed
    #[tokio::test]
    async fn collided_edit_row_in_a_join_is_an_error() -> anyhow::Result<()> {
        // an entry naming C1, under a key its edit row shares
        let store = Store::memory();
        let plan = PlanName::new("reef", "central")?;
        let key = edit_key(5, 0);
        let entry = Activity {
            at: 5,
            nodes: vec!["C1".to_string()],
            ..Activity::default()
        };
        let row = ActivityRow {
            project: "reef".to_string(),
            plan: "central".to_string(),
            key: key.clone(),
            record: serde_json::to_string(&entry)?,
        };
        store.backend().plant_activity(&plan, row);
        // with no edit kept, it names C1 with nothing it changed
        let page = store.plan_activity(&plan, &HistoryQuery::default()).await?;
        assert_eq!(page.writes.len(), 1);
        assert_eq!(page.writes[0].nodes[0].name, "C1");
        assert!(page.writes[0].nodes[0].edits.is_empty());
        // and C2's edit landing in C1's partition, as a hash collision would, is caught
        let logged = reef_api::Logged {
            at: 5,
            author: Author::default(),
            version: Some(1),
            whole_plan: false,
            edits: vec![Edited::Added],
        };
        let stray = crate::schema::EditRow {
            project: "reef".to_string(),
            subject: "node/central/C2".to_string(),
            key,
            record: serde_json::to_string(&logged)?,
        };
        store.backend().plant_edit("reef", "node/central/C1", stray);
        let error = store
            .plan_activity(&plan, &HistoryQuery::default())
            .await
            .expect_err("a collided edit row was read as the write's");
        assert!(format!("{error:#}").contains("collide"), "{error:#}");
        Ok(())
    }

    /// Plants an entry in a plan's activity, made at a time, naming nodes and pages
    ///
    /// # Arguments
    ///
    /// * `store` - The store to plant it in
    /// * `plan` - The plan whose activity holds it
    /// * `at` - When its write was made, in milliseconds since the epoch
    /// * `nodes` - The ids of the nodes it changed
    /// * `pages` - The paths of the pages it changed
    fn plant(
        store: &Store<crate::memory::MemoryBackend>,
        plan: &PlanName,
        at: u64,
        nodes: &[&str],
        pages: &[&str],
    ) -> anyhow::Result<()> {
        let entry = Activity {
            at,
            nodes: nodes.iter().map(|id| id.to_string()).collect(),
            pages: pages.iter().map(|path| path.to_string()).collect(),
            ..Activity::default()
        };
        let row = ActivityRow {
            project: plan.project.clone(),
            plan: plan.plan.clone(),
            key: edit_key(at, 0),
            record: serde_json::to_string(&entry)?,
        };
        store.backend().plant_activity(plan, row);
        Ok(())
    }

    /// A window's page holds only the writes within it, newest first, paged on within it, and
    /// names no cursor once it reaches its start
    #[tokio::test]
    async fn a_window_reads_only_its_own_writes() -> anyhow::Result<()> {
        // three writes, a second apart
        let store = Store::memory();
        let plan = PlanName::new("reef", "central")?;
        for (at, id) in [(1_000, "C1"), (2_000, "C2"), (3_000, "C3")] {
            plant(&store, &plan, at, &[id], &[])?;
        }
        let ats = |page: &reef_api::ActivityPage| -> Vec<u64> {
            page.writes.iter().map(|wrote| wrote.at).collect()
        };
        // the whole of time holds all three, and a window around the second it alone
        let all = store
            .plan_activity_within(&plan, &HistoryQuery::default(), 0..u64::MAX)
            .await?;
        assert_eq!(ats(&all), [3_000, 2_000, 1_000]);
        let second = store
            .plan_activity_within(&plan, &HistoryQuery::default(), 1_500..2_500)
            .await?;
        assert_eq!((ats(&second), second.older), (vec![2_000], None));
        // its end is not in it, and its start is
        let ends = store
            .plan_activity_within(&plan, &HistoryQuery::default(), 1_000..3_000)
            .await?;
        assert_eq!(ats(&ends), [2_000, 1_000]);
        // a write a page, paged on within the window, the last naming no cursor
        let one = HistoryQuery {
            older: None,
            limit: Some(1),
        };
        let first = store
            .plan_activity_within(&plan, &one, 2_000..3_001)
            .await?;
        assert_eq!(ats(&first), [3_000]);
        let older = first.older.expect("an older write in the window");
        let next = store
            .plan_activity_within(&plan, &HistoryQuery::older(older), 2_000..3_001)
            .await?;
        assert_eq!((ats(&next), next.older), (vec![2_000], None));
        // and an empty window holds none
        let empty = store
            .plan_activity_within(&plan, &HistoryQuery::default(), 2_000..2_000)
            .await?;
        assert!(empty.writes.is_empty());
        Ok(())
    }

    /// A window's counts count each node its writes changed in the day whose span holds each,
    /// a page changed counting nothing, and a write outside it counting in none
    #[tokio::test]
    async fn a_windows_counts_count_its_writes_nodes() -> anyhow::Result<()> {
        // 2026-06-01 and 2026-06-02 in UTC, from their midnights
        let store = Store::memory();
        let plan = PlanName::new("reef", "central")?;
        let (first, second) = (1_780_272_000_000, 1_780_358_400_000);
        plant(&store, &plan, first + 5, &["C1", "C2"], &["design/a.md"])?;
        plant(&store, &plan, second - 1, &["C3"], &[])?;
        plant(&store, &plan, second, &[], &["design/a.md"])?;
        plant(&store, &plan, second + 60_000, &["C1", "C2", "C3"], &[])?;
        plant(&store, &plan, first - 1, &["C9"], &[])?;
        // two days of it
        let query = CountsQuery {
            by: Some(CountBy::Day),
            tz: Some("UTC".to_string()),
            from: Some("2026-06-01".to_string()),
            to: Some("2026-06-02".to_string()),
        };
        let counts = store.plan_activity_counts(&plan, &query, second).await?;
        let told: Vec<(&str, u64)> = counts
            .cells
            .iter()
            .map(|cell| (cell.day.as_str(), cell.count))
            .collect();
        assert_eq!(told, [("2026-06-01", 3), ("2026-06-02", 3)]);
        assert_eq!(counts.cells[0].start, first);
        assert_eq!(counts.cells[1].start, second);
        assert_eq!(counts.now, second);
        Ok(())
    }
}
