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
//! - **Writes from before C119 are told from their histories** (C143). A write's edit rows share
//!   its key across every subject it changed, so the edits under one key in a plan's node and
//!   page histories make its entry, told by `activity_rows` as `keep_edits` tells one. A node's
//!   history is walked from the newest back, its status after each write known from its status
//!   now and each status edit's `from`, so a node added done is told apart from one set done
//!   later. A move copies a node's history into its new plan, so a write made while it sat in
//!   another plan is left out, and a move is both plans'. Only the nodes and pages a plan has now
//!   are read, so one removed before C119 is left out. Each entry is kept `if_absent` under its
//!   key, and a key the plan has an entry under already is passed over, so a second fill-in, or
//!   a write kept since C119, keeps none. reef-serve fills in every plan as it starts.
//! - **Who added what, and who finished it, read from the entries** (C183). Each entry names the
//!   nodes its write added beside those it took to done, so the nodes a user added or finished
//!   within a span are read from the span's entries alone. An entry kept before C183 names no
//!   added nodes, so it is joined with its edits, which say which it added. An added node is
//!   named only while the plan still has it, and a finished one only while it is done.

use futures_util::{StreamExt, TryStreamExt, stream};
use reef_api::{
    Activity, ActivityCounts, ActivityPage, Author, CountsQuery, Edited, HistoryQuery, Logged,
    Updated, Worked, WorkedQuery, Wrote,
};
use reef_model::{PlanName, Status};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::ops::Range;
use tracing::instrument;

use super::Store;
use super::counts::{Window, days_span};
use super::history::{self, BadCursor, Pending, is_cursor};
use crate::backend::{Backend, Written};
use crate::schema::ActivityRow;

/// How many of a plan's entries a window's read takes at a time
const ACTIVITY_PAGE: usize = 500;

/// How many of a page's entries are joined with their edits at once
const JOINS_AT_ONCE: usize = 16;

/// How many histories a fill-in reads at once, and how many entries it keeps at once
const FILLS_AT_ONCE: usize = 16;

/// One write as one of its subjects' histories tells it, the subject's part of the write its
/// plan's entry is told from (C143)
#[derive(Debug, Clone, PartialEq, Eq)]
struct Told {
    /// The write's key, which each of its edit rows shares
    key: String,
    /// The write's stamp
    at: u64,
    /// Who made the write
    author: Author,
    /// Whether it wrote the whole plan at once
    whole_plan: bool,
    /// The subject's part of it
    part: Pending,
}

impl Told {
    /// One write as a subject's history kept it
    ///
    /// # Arguments
    ///
    /// * `subject` - The subject's partition
    /// * `key` - The write's key
    /// * `logged` - What the subject's history kept of the write
    /// * `went_done` - Whether the write took the subject, a node, to done
    fn new(subject: &str, key: String, logged: Logged, went_done: bool) -> Told {
        Told {
            key,
            at: logged.at,
            author: logged.author,
            whole_plan: logged.whole_plan,
            part: Pending {
                subject: subject.to_string(),
                version: logged.version,
                edits: logged.edits,
                went_done,
            },
        }
    }
}

/// The writes a node's history holds that its plan made, newest first, each with whether it
/// took the node to done (C143)
///
/// The history is walked from the newest back. The node's status after each write is its status
/// now, then each status edit's `from` before it, and not known before an add or a removal, so
/// it was added done only where its status after the add is known to be done. A move copies a
/// node's history to the plan it joins, so a write made while the node sat in another plan is
/// left out, and a move is both its plans'.
///
/// # Arguments
///
/// * `plan` - The plan's name within its project
/// * `subject` - The node's subject
/// * `now` - The node's status now
/// * `history` - The node's history, newest first, each edit with its key
fn node_writes(
    plan: &str,
    subject: &str,
    now: Option<Status>,
    history: Vec<(String, Logged)>,
) -> Vec<Told> {
    // its status after the write at hand, and whether it sat in this plan then
    let mut after = now;
    let mut here = true;
    let mut told = Vec::new();
    for (key, logged) in history {
        // a move it made, from one plan to another
        let moved = logged.edits.iter().find_map(|edit| match edit {
            Edited::Relisted { from, to } => Some((from.clone(), to.clone())),
            _ => None,
        });
        // a move is both its plans', and any other write the plan's it sat in then
        let ours = match &moved {
            Some((from, to)) => from == plan || to == plan,
            None => here,
        };
        let went_done = history::went_done(&logged.edits, after);
        // its status before this write, from what this write changed of it
        after = logged.edits.iter().fold(after, |status, edit| match edit {
            Edited::Status { from, .. } => *from,
            Edited::Added | Edited::Removed => None,
            _ => status,
        });
        // before a move, it sat in the plan it left
        if let Some((from, _)) = moved {
            here = from == plan;
        }
        if ours {
            told.push(Told::new(subject, key, logged, went_done));
        }
    }
    told
}

/// The writes a page's history holds, newest first, each its plan's, none taking it to done
/// (C143)
///
/// # Arguments
///
/// * `subject` - The page's subject
/// * `history` - The page's history, newest first, each edit with its key
fn page_writes(subject: &str, history: Vec<(String, Logged)>) -> Vec<Told> {
    history
        .into_iter()
        .map(|(key, logged)| Told::new(subject, key, logged, false))
        .collect()
}

/// A plan's activity rows told from the writes its subjects' histories hold, one a write, newest
/// first, as `keep_edits` would have kept them (C143)
///
/// # Arguments
///
/// * `project` - The project the plan belongs to
/// * `plan` - The plan's name within its project
/// * `told` - Each subject's part of each write, the subjects in the order an entry names them
fn told_rows(project: &str, plan: &str, told: Vec<Told>) -> Vec<ActivityRow> {
    // each write's parts by its key, which sorts the newest first
    let mut writes: BTreeMap<String, (u64, Author, bool, Vec<Pending>)> = BTreeMap::new();
    for Told {
        key,
        at,
        author,
        whole_plan,
        part,
    } in told
    {
        let (_, _, _, parts) = writes
            .entry(key)
            .or_insert_with(|| (at, author, whole_plan, Vec::new()));
        parts.push(part);
    }
    // each one's row in this plan, as a write's own is told
    writes
        .into_iter()
        .flat_map(|(key, (at, author, whole_plan, parts))| {
            activity_rows(project, &key, at, &author, whole_plan, &parts)
        })
        .filter(|row| row.plan == plan)
        .collect()
}

/// What a subject of a write is of its plan: one of its nodes, pages or notes
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Touched<'a> {
    /// A node, by its id
    Node(&'a str),
    /// A page, by its path
    Page(&'a str),
    /// A note, by its name (C167)
    Note(&'a str),
}

/// The plan a subject's edits belong to, and what of it they touched, for a node's, a page's or
/// a note's subject; `None` for any other
///
/// It undoes `history::node_subject`, `history::page_subject` and `history::note_subject`: a
/// plan's name and a node's id never hold a `/`, so the first two split them, and a page's path
/// keeps the rest.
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
        "note" => Some((plan, Touched::Note(tail))),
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
        // only a node's, a page's or a note's subject is a plan's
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
            added: Some(Vec::new()),
            ..Activity::default()
        });
        match touched {
            Touched::Node(id) => {
                entry.nodes.push(id.to_string());
                // and among the ones it took to done, if it did
                if part.went_done {
                    entry.done.push(id.to_string());
                }
                // and among the ones it added, if it did (C183)
                if part.edits.iter().any(|edit| matches!(edit, Edited::Added)) {
                    entry
                        .added
                        .get_or_insert_with(Vec::new)
                        .push(id.to_string());
                }
            }
            Touched::Page(path) => entry.pages.push(path.to_string()),
            Touched::Note(name) => entry.notes.push(name.to_string()),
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
    pub(super) async fn activity_page(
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
        // the subject of each node, page and note it names, in its order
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
        let notes: Vec<String> = entry
            .notes
            .iter()
            .map(|name| history::note_subject(plan, name))
            .collect();
        // the edit rows its write kept under its key, one get over them all
        let wanted: HashSet<&String> = nodes.iter().chain(&pages).chain(&notes).collect();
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
        // each node, page and note in the order the entry names them, with what the write
        // changed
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
        let notes = entry
            .notes
            .iter()
            .zip(&notes)
            .map(|(name, subject)| touched_in(name, subject, &kept))
            .collect();
        Ok(Wrote {
            at: entry.at,
            author: entry.author,
            whole_plan: entry.whole_plan,
            nodes,
            pages,
            notes,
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
        self.each_in_window(plan, window, |_, entry| went.extend(entry.done))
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
        self.each_in_window(plan, span, |_, entry| {
            window.count(entry.at, entry.nodes.len() as u64)
        })
        .await?;
        Ok(window.into_counts(now))
    }

    /// The nodes of a plan a user's writes added, and those they took to done, within a span of
    /// days in a time zone, each in the order the plan lists them (C183)
    ///
    /// A write Claude made for the user is theirs. An added node is named only while the plan
    /// still has it, and one taken to done only while it is done, so one set back since isn't.
    /// An entry kept before C183 names no added nodes, so it is joined with its edits, which say
    /// which it added. A query naming a zone reef doesn't know, a day that isn't one, or a span
    /// that runs backwards is refused with [`BadCounts`](super::BadCounts).
    ///
    /// # Arguments
    ///
    /// * `plan` - The plan's full name
    /// * `query` - Whose writes, in which zone, over which days
    #[instrument(name = "Store::plan_worked", skip_all, err(Debug))]
    pub async fn plan_worked(
        &self,
        plan: &PlanName,
        query: &WorkedQuery,
    ) -> anyhow::Result<Worked> {
        // the real time the span holds
        let span = days_span(
            query.tz.as_deref(),
            query.from.as_deref(),
            query.to.as_deref(),
        )?;
        // each of the user's entries in it, or everyone's when no user is named
        let user = query.user.as_deref();
        let mut went: HashSet<String> = HashSet::new();
        let mut added: HashSet<String> = HashSet::new();
        let mut untold: Vec<(String, Activity)> = Vec::new();
        self.each_in_window(plan, span, |key, mut entry| {
            if user.is_some_and(|user| entry.author.user.as_deref() != Some(user)) {
                return;
            }
            went.extend(std::mem::take(&mut entry.done));
            match entry.added.take() {
                Some(ids) => added.extend(ids),
                // an entry kept before C183 is told by its edits, if it touched a node
                None if !entry.nodes.is_empty() => untold.push((key, entry)),
                None => (),
            }
        })
        .await?;
        // the nodes each entry kept before C183 added, from its edits, a few at a time
        let joined: Vec<Wrote> = stream::iter(untold)
            .map(|(key, entry)| self.join_activity(plan, key, entry))
            .buffered(JOINS_AT_ONCE)
            .try_collect()
            .await?;
        for wrote in joined {
            let ids = wrote
                .nodes
                .into_iter()
                .filter(|touched| touched.edits.contains(&Edited::Added))
                .map(|touched| touched.name);
            added.extend(ids);
        }
        // nothing added or taken to done is nothing to read the plan for
        if added.is_empty() && went.is_empty() {
            return Ok(Worked::default());
        }
        // of those, the ones the plan has, in its order, and of those finished, the ones done now
        let listing = self.list(plan).await?;
        let mut worked = Worked::default();
        for node in listing.nodes {
            if node.spec.status == Some(Status::Done) && went.contains(&node.spec.id) {
                worked.done.push(node.spec.id.clone());
            }
            if added.contains(&node.spec.id) {
                worked.added.push(node.spec.id);
            }
        }
        Ok(worked)
    }

    /// The users whose writes a plan's activity holds, by name, the newest writer first (C183)
    ///
    /// A write Claude made for a user is that user's, and one no signed-in user made is no one's.
    ///
    /// # Arguments
    ///
    /// * `plan` - The plan's full name
    #[instrument(name = "Store::plan_authors", skip_all, err(Debug))]
    pub async fn plan_authors(&self, plan: &PlanName) -> anyhow::Result<Vec<String>> {
        // each name once, in the order of its newest write
        let mut seen: HashSet<String> = HashSet::new();
        let mut authors: Vec<String> = Vec::new();
        self.each_in_window(plan, 0..u64::MAX, |_, entry| {
            if let Some(user) = entry.author.user
                && seen.insert(user.clone())
            {
                authors.push(user);
            }
        })
        .await?;
        Ok(authors)
    }

    /// Fills in a plan's activity from its nodes' and pages' histories: an entry for each write
    /// they hold that has none, such as one made before C119, answering how many it kept (C143)
    ///
    /// Only the nodes and pages the plan has now are read, so a write of only ones removed since
    /// keeps no entry, and one of others names only those it has. Each entry is kept `if_absent`
    /// under its write's key, so a write that has one already, or a second fill-in, keeps none.
    ///
    /// # Arguments
    ///
    /// * `plan` - The plan's full name
    #[instrument(name = "Store::fill_activity", skip_all, err(Debug))]
    pub async fn fill_activity(&self, plan: &PlanName) -> anyhow::Result<usize> {
        // its nodes now in its order, each with its status now, then its pages by path
        let listing = self.list(plan).await?;
        let pages = self.pages(plan).await?;
        let mut subjects: Vec<(String, Option<Option<Status>>)> = Vec::new();
        for node in &listing.nodes {
            let subject = history::node_subject(&plan.node(&node.spec.id)?);
            subjects.push((subject, Some(node.spec.status)));
        }
        for page in &pages.pages {
            subjects.push((history::page_subject(plan, &page.path), None));
        }
        // the writes of this plan each one's history holds, a few histories at a time
        let told: Vec<Vec<Told>> = stream::iter(subjects)
            .map(|(subject, now)| async move {
                let kept = self.whole_history(&plan.project, &subject).await?;
                Ok::<_, anyhow::Error>(match now {
                    Some(now) => node_writes(&plan.plan, &subject, now, kept),
                    None => page_writes(&subject, kept),
                })
            })
            .buffered(FILLS_AT_ONCE)
            .try_collect()
            .await?;
        // each write's entry, passing over the writes the plan has an entry for already
        let rows = told_rows(
            &plan.project,
            &plan.plan,
            told.into_iter().flatten().collect(),
        );
        let present = self.activity_keys(plan).await?;
        let missing: Vec<ActivityRow> = rows
            .into_iter()
            .filter(|row| !present.contains(&row.key))
            .collect();
        // under the plan's read lock, and only while it is listed, so a plan a removal took, its
        // own or its project's, gets no entry back
        let _read = self.reading(plan).await;
        if self.backend.plan(plan).await?.is_none() {
            return Ok(0);
        }
        // each kept only where none is stored, a few at a time, since a write landing meanwhile
        // writes its own over whatever is
        stream::iter(missing)
            .map(|row| self.backend.insert_activity(row))
            .buffer_unordered(FILLS_AT_ONCE)
            .try_fold(0, |kept, written| async move {
                Ok(kept + usize::from(written == Written::Applied))
            })
            .await
    }

    /// The keys of every entry a plan's activity holds, read a page at a time (C143)
    ///
    /// # Arguments
    ///
    /// * `plan` - The plan's full name
    #[instrument(name = "Store::activity_keys", skip_all, err(Debug))]
    async fn activity_keys(&self, plan: &PlanName) -> anyhow::Result<HashSet<String>> {
        let mut keys = HashSet::new();
        // from the newest, until a page comes back short
        let mut older: Option<String> = None;
        loop {
            let page = self
                .activity_page(plan, older.as_deref(), ACTIVITY_PAGE)
                .await?;
            let ended = page.len() < ACTIVITY_PAGE;
            older = page.last().map(|(key, _)| key.clone());
            keys.extend(page.into_iter().map(|(key, _)| key));
            if ended || older.is_none() {
                return Ok(keys);
            }
        }
    }

    /// Hands each entry of a plan's activity in a window to a closure, newest first, reading a
    /// page at a time from the window's end back and stopping at the first older than its start
    ///
    /// # Arguments
    ///
    /// * `plan` - The plan's full name
    /// * `window` - The window, in milliseconds since the epoch, its start in it and its end not
    /// * `each` - What to do with each entry, given its key
    #[instrument(name = "Store::each_in_window", skip_all, err(Debug))]
    async fn each_in_window(
        &self,
        plan: &PlanName,
        window: Range<u64>,
        mut each: impl FnMut(String, Activity),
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
            for (key, entry) in page {
                // the first older than its start ends it, since every one after is older still
                if entry.at < window.start {
                    return Ok(());
                }
                each(key, entry);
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
    use super::{
        Told, Touched, activity_rows, node_writes, page_writes, told_rows, touched, window_cursor,
    };
    use crate::backend::Backend;
    use crate::schema::ActivityRow;
    use crate::store::history::{self, Pending, edit_key};
    use crate::store::{Proposal, Store};
    use reef_api::{
        Activity, Author, Checked, CountBy, CountsQuery, Edited, HistoryQuery, NodePut, NodeWrite,
        Worked, WorkedQuery, Writer,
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
            part("note/central/a-trap", vec![Edited::Added]),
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
                added: Some(vec!["C1".to_string()]),
                pages: vec!["design/a.md".to_string()],
                notes: vec!["a-trap".to_string()],
            }
        );
        let side: Activity = serde_json::from_str(&rows[1].record).expect("it reads back");
        assert_eq!(side.nodes, ["C9"]);
        // a removal adds nothing, though its entry says so (C183)
        assert_eq!(side.added, Some(Vec::new()));
        // and a write of none of a plan's keeps none
        let queued = activity_rows("reef", "k", 7, &ada, false, &pending[6..]);
        assert!(queued.is_empty());
    }

    /// A write as a subject's history kept it, by ada, at a time
    ///
    /// # Arguments
    ///
    /// * `key` - The write's key
    /// * `at` - Its stamp
    /// * `edits` - What it changed of the subject
    fn kept(key: &str, at: u64, edits: Vec<Edited>) -> (String, reef_api::Logged) {
        let logged = reef_api::Logged {
            at,
            author: user("ada"),
            version: Some(at),
            whole_plan: false,
            edits,
        };
        (key.to_string(), logged)
    }

    /// The keys of the writes told, each with whether it took its node to done
    ///
    /// # Arguments
    ///
    /// * `told` - The writes told
    fn keys_done(told: &[Told]) -> Vec<(&str, bool)> {
        told.iter()
            .map(|told| (told.key.as_str(), told.part.went_done))
            .collect()
    }

    /// A node's history tells the writes its plan made, a move being both plans' and the writes
    /// made while it sat in the other neither of this plan's, and which took it to done
    #[test]
    fn a_nodes_history_tells_its_plans_writes() {
        // C1 was added to central, started, set in progress, moved to side and edited there,
        // then moved back and set done
        let relisted = |from: &str, to: &str| Edited::Relisted {
            from: from.to_string(),
            to: to.to_string(),
        };
        let started = Edited::Started {
            started_at: 2,
            branch: None,
            start: "ec6614e".to_string(),
            again: false,
        };
        let status = |from: Option<Status>, to: Option<Status>| Edited::Status { from, to };
        let history = vec![
            kept(
                "k7",
                7,
                vec![status(Some(Status::InProgress), Some(Status::Done))],
            ),
            kept("k6", 6, vec![relisted("side", "central")]),
            kept("k5", 5, vec![Edited::Body]),
            kept("k4", 4, vec![relisted("central", "side")]),
            kept("k3", 3, vec![status(None, Some(Status::InProgress))]),
            kept("k2", 2, vec![started]),
            kept("k1", 1, vec![Edited::Added]),
        ];
        // central's writes are all but side's edit, and only the last took it to done
        let told = node_writes(
            "central",
            "node/central/C1",
            Some(Status::Done),
            history.clone(),
        );
        assert_eq!(
            keys_done(&told),
            [
                ("k7", true),
                ("k6", false),
                ("k4", false),
                ("k3", false),
                ("k2", false),
                ("k1", false)
            ]
        );
        assert!(
            told.iter()
                .all(|told| told.part.subject == "node/central/C1")
        );
        assert_eq!(told[0].part.version, Some(7));
        // and side's history of it, while it sat there, names its move in and its edit alone
        let side = node_writes(
            "side",
            "node/side/C1",
            Some(Status::InProgress),
            history[2..].to_vec(),
        );
        assert_eq!(keys_done(&side), [("k5", false), ("k4", false)]);
    }

    /// A node added done went done as it was added, one added and set done later went done when
    /// it was set so, and one removed and added again is told the same way each time
    #[test]
    fn a_node_added_done_went_done_as_added() {
        // added done, its body edited since
        let history = vec![
            kept("k2", 2, vec![Edited::Body]),
            kept("k1", 1, vec![Edited::Added]),
        ];
        let told = node_writes("central", "node/central/C1", Some(Status::Done), history);
        assert_eq!(keys_done(&told), [("k2", false), ("k1", true)]);
        // added, set done, removed, then added again done
        let history = vec![
            kept("k4", 4, vec![Edited::Added]),
            kept("k3", 3, vec![Edited::Removed]),
            kept(
                "k2",
                2,
                vec![Edited::Status {
                    from: None,
                    to: Some(Status::Done),
                }],
            ),
            kept("k1", 1, vec![Edited::Added]),
        ];
        let told = node_writes("central", "node/central/C1", Some(Status::Done), history);
        assert_eq!(
            keys_done(&told),
            [("k4", true), ("k3", false), ("k2", true), ("k1", false)]
        );
        // and one not done now wasn't added done
        let history = vec![kept("k1", 1, vec![Edited::Added])];
        let told = node_writes("central", "node/central/C1", Some(Status::Todo), history);
        assert_eq!(keys_done(&told), [("k1", false)]);
    }

    /// The writes told from a plan's histories make one entry a write, newest first, naming its
    /// nodes and pages in the order told, and a start makes none
    #[test]
    fn told_writes_make_one_entry_a_write() {
        // C1 and C2 added in one write, C1 since set done, a page edited, C2 started
        let key = |at: u64| edit_key(at, 0);
        let started = Edited::Started {
            started_at: 4,
            branch: None,
            start: "ec6614e".to_string(),
            again: false,
        };
        let done = Edited::Status {
            from: None,
            to: Some(Status::Done),
        };
        let c1 = vec![
            kept(&key(2), 2, vec![done]),
            kept(&key(1), 1, vec![Edited::Added]),
        ];
        let c2 = vec![
            kept(&key(4), 4, vec![started]),
            kept(&key(1), 1, vec![Edited::Added]),
        ];
        let page = vec![
            kept(&key(3), 3, vec![Edited::Text]),
            kept(&key(1), 1, vec![Edited::Added]),
        ];
        let mut told = node_writes("central", "node/central/C1", Some(Status::Done), c1);
        told.extend(node_writes("central", "node/central/C2", None, c2));
        told.extend(page_writes("page/central/design/a.md", page));
        let rows = told_rows("reef", "central", told);
        // one row a write but the start, newest first, each under its key
        let keys: Vec<&str> = rows.iter().map(|row| row.key.as_str()).collect();
        assert_eq!(keys, [key(3), key(2), key(1)]);
        let entries: Vec<Activity> = rows
            .iter()
            .map(|row| serde_json::from_str(&row.record).expect("it reads back"))
            .collect();
        // the page's edit names it alone, and C1's going done names it done
        assert_eq!(entries[0].pages, ["design/a.md"]);
        assert!(entries[0].nodes.is_empty());
        assert_eq!(
            (entries[1].nodes.clone(), entries[1].done.clone()),
            (vec!["C1".to_string()], vec!["C1".to_string()])
        );
        // and the write that added both names both and the page, in the order told
        assert_eq!(
            entries[2],
            Activity {
                at: 1,
                author: user("ada"),
                whole_plan: false,
                nodes: vec!["C1".to_string(), "C2".to_string()],
                done: Vec::new(),
                added: Some(vec!["C1".to_string(), "C2".to_string()]),
                pages: vec!["design/a.md".to_string()],
                notes: Vec::new(),
            }
        );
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

    /// The milliseconds since the epoch of a time with its offset, such as
    /// `2026-06-01T12:00:00Z`
    ///
    /// # Arguments
    ///
    /// * `time` - The time, in RFC 3339
    fn ms(time: &str) -> u64 {
        let at: jiff::Timestamp = time.parse().expect("a time with its offset");
        u64::try_from(at.as_millisecond()).expect("a time after the epoch")
    }

    /// Plants an entry in a plan's activity under a key of its own stamp
    ///
    /// # Arguments
    ///
    /// * `store` - The store to plant it in
    /// * `plan` - The plan whose activity holds it
    /// * `entry` - The entry
    fn plant_entry(
        store: &Store<crate::memory::MemoryBackend>,
        plan: &PlanName,
        entry: &Activity,
    ) -> anyhow::Result<()> {
        let row = ActivityRow {
            project: plan.project.clone(),
            plan: plan.plan.clone(),
            key: edit_key(entry.at, 0),
            record: serde_json::to_string(entry)?,
        };
        store.backend().plant_activity(plan, row);
        Ok(())
    }

    /// A store holding project `reef` with its plan `central`
    async fn central() -> anyhow::Result<(Store<crate::memory::MemoryBackend>, PlanName)> {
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
        Ok((store, plan))
    }

    /// A query for a user's writes, if one is named, within a span of days in UTC
    ///
    /// # Arguments
    ///
    /// * `user` - The user whose writes count, if only one's do
    /// * `from` - The span's first day, if it has one
    /// * `to` - The span's last day, if it has one
    fn worked_by(user: Option<&str>, from: Option<&str>, to: Option<&str>) -> WorkedQuery {
        WorkedQuery {
            user: user.map(str::to_string),
            tz: None,
            from: from.map(str::to_string),
            to: to.map(str::to_string),
        }
    }

    /// A [`Worked`] of the ids given
    ///
    /// # Arguments
    ///
    /// * `added` - The ids of the nodes added
    /// * `done` - The ids of the nodes taken to done
    fn worked(added: &[&str], done: &[&str]) -> Worked {
        Worked {
            added: added.iter().map(|id| id.to_string()).collect(),
            done: done.iter().map(|id| id.to_string()).collect(),
        }
    }

    /// The nodes a user added or took to done within a span are named in the plan's order, a
    /// write Claude made for them is theirs, and one taken to done counts only while it is done
    #[tokio::test]
    async fn the_nodes_a_user_added_or_finished_within_a_span() -> anyhow::Result<()> {
        // ada adds C1 and C2, and Claude adds C3 for her
        let (store, plan) = central().await?;
        let ada = user("ada");
        let claude_for_ada = Author {
            by: Writer::Claude,
            ..ada.clone()
        };
        let bob = user("bob");
        let added = vec![
            NodePut::new(NodeWrite::new("C1", 0), None),
            NodePut::new(NodeWrite::new("C2", 1), None),
        ];
        store.put_checked(&plan, added, &ada, no_problems).await?;
        let third = vec![NodePut::new(NodeWrite::new("C3", 2), None)];
        store
            .put_checked(&plan, third, &claude_for_ada, no_problems)
            .await?;
        // bob takes C1 and C2 to done, then sets C2 back
        let status = |id: &str, order: u64, status: Option<Status>, read: u64| {
            let mut node = NodeWrite::new(id, order);
            node.spec.status = status;
            NodePut::new(node, Some(read))
        };
        let done = vec![
            status("C1", 0, Some(Status::Done), 1),
            status("C2", 1, Some(Status::Done), 1),
        ];
        store.put_checked(&plan, done, &bob, no_problems).await?;
        let back = vec![status("C2", 1, None, 2)];
        store.put_checked(&plan, back, &bob, no_problems).await?;
        // two older writes in June: ada adding C2 again, and bob taking C1 and C3 to done
        plant_entry(
            &store,
            &plan,
            &Activity {
                at: ms("2026-06-01T12:00:00Z"),
                author: ada.clone(),
                nodes: vec!["C2".to_string()],
                added: Some(vec!["C2".to_string()]),
                ..Activity::default()
            },
        )?;
        plant_entry(
            &store,
            &plan,
            &Activity {
                at: ms("2026-06-02T12:00:00Z"),
                author: bob.clone(),
                nodes: vec!["C1".to_string(), "C3".to_string()],
                done: vec!["C1".to_string(), "C3".to_string()],
                added: Some(Vec::new()),
                ..Activity::default()
            },
        )?;
        // ada added all three, Claude's for her among them, and took none to done
        let ada_all = store
            .plan_worked(&plan, &worked_by(Some("ada"), None, None))
            .await?;
        assert_eq!(ada_all, worked(&["C1", "C2", "C3"], &[]));
        // bob added none, and took C1 to done, C2 being set back since and C3 not done now
        let bob_all = store
            .plan_worked(&plan, &worked_by(Some("bob"), None, None))
            .await?;
        assert_eq!(bob_all, worked(&[], &["C1"]));
        // June's first day holds ada's adding C2 alone, and its second bob's finishing C1, C3
        // not being done now
        let first = store
            .plan_worked(
                &plan,
                &worked_by(None, Some("2026-06-01"), Some("2026-06-01")),
            )
            .await?;
        assert_eq!(first, worked(&["C2"], &[]));
        let second = store
            .plan_worked(
                &plan,
                &worked_by(None, Some("2026-06-02"), Some("2026-06-02")),
            )
            .await?;
        assert_eq!(second, worked(&[], &["C1"]));
        // a span with no last day runs to the newest write, and one by a user only theirs
        let since = store
            .plan_worked(&plan, &worked_by(Some("bob"), Some("2026-06-03"), None))
            .await?;
        assert_eq!(since, worked(&[], &["C1"]));
        // a user who wrote nothing worked nothing, and a span backwards is refused
        let nobody = store
            .plan_worked(&plan, &worked_by(Some("cy"), None, None))
            .await?;
        assert_eq!(nobody, Worked::default());
        let backwards = store
            .plan_worked(
                &plan,
                &worked_by(None, Some("2026-06-02"), Some("2026-06-01")),
            )
            .await;
        assert!(backwards.is_err());
        Ok(())
    }

    /// An entry kept before C183, which names no added nodes, is told what it added by its
    /// edits
    #[tokio::test]
    async fn an_entry_kept_before_c183_tells_its_added_nodes_from_its_edits() -> anyhow::Result<()>
    {
        // ada adds C1 and C2, which her write's entry names as added
        let (store, plan) = central().await?;
        let ada = user("ada");
        let added = vec![
            NodePut::new(NodeWrite::new("C1", 0), None),
            NodePut::new(NodeWrite::new("C2", 1), None),
        ];
        store.put_checked(&plan, added, &ada, no_problems).await?;
        let rows = store.backend().activity(&plan, None, 10).await?;
        let mut entry: Activity = serde_json::from_str(&rows[0].record)?;
        assert_eq!(entry.added, Some(vec!["C1".to_string(), "C2".to_string()]));
        // kept again as an entry from before C183 would have been, under the same key
        entry.added = None;
        let old = ActivityRow {
            record: serde_json::to_string(&entry)?,
            ..rows[0].clone()
        };
        assert!(!old.record.contains("added"));
        store.backend().plant_activity(&plan, old);
        // its edits still say she added both
        let told = store
            .plan_worked(&plan, &worked_by(Some("ada"), None, None))
            .await?;
        assert_eq!(told, worked(&["C1", "C2"], &[]));
        Ok(())
    }

    /// A plan's authors are named once each, the newest writer first, and a write no signed-in
    /// user made names no one
    #[tokio::test]
    async fn a_plans_authors_are_named_newest_first() -> anyhow::Result<()> {
        // ada, then ada again, then bob, then no one
        let store = Store::memory();
        let plan = PlanName::new("reef", "central")?;
        for (at, author) in [
            (1_000, user("ada")),
            (2_000, user("ada")),
            (3_000, user("bob")),
            (4_000, Author::default()),
        ] {
            let entry = Activity {
                at,
                author,
                nodes: vec!["C1".to_string()],
                ..Activity::default()
            };
            plant_entry(&store, &plan, &entry)?;
        }
        assert_eq!(store.plan_authors(&plan).await?, ["bob", "ada"]);
        Ok(())
    }
}
