//! Removing a project, with its plans and everything else it keeps (C79), or one plan of a
//! project, with everything it keeps (C164)
//!
//! - **Everything is found from the project's or the plan's name.** Shoal can't scan a table, so
//!   each row is reached through a partition whose key the project's name gives, or its plans',
//!   nodes' or pages' names do. A project's plans are its own partition's rows. A plan's nodes are
//!   those any revision its row names lists, and those its activity, comments, work records,
//!   queue and its project's loops name, so a node removed from its plan that kept its work,
//!   attachments or history is found as well. A plan's pages are those its revisions list and
//!   those its activity names, and its notes those its partition holds and those its activity
//!   names (C167). A project's own notes, which every plan of it reads, are found the same way
//!   from their own partition under the empty plan's name, so a plan's removal leaves them and
//!   the project's takes them (C168), and so are its own pages (C169) and its register entries
//!   (C174). A plan's promotion rows are its own partition's, so they go with it, as are its
//!   documents' vectors, and a project's own vectors are under the empty plan's name (C178). A
//!   project's code is its shards' and its branches' partitions, which a plan's removal leaves
//!   (C186). A plan's sections' ties are its own partition's, and a project's own pages' are
//!   under the empty plan's name (C187).
//! - **What names a row goes after the rows it names.** A node's and a page's own rows go first,
//!   then the rows their names were found in, then the plans' rows, and for a project the clone,
//!   the remote's row and the project's row last of all. So a removal killed partway leaves the
//!   project or the plan listed, and removing it again finds what is left and finishes it, and
//!   one registered or listed later under the name never meets a row a removal left.
//! - **Under every lock a write to it takes**, in the order the other writes take them: the
//!   registrations' lock, the project's queue, work, comment and decision locks, each plan's
//!   write lock by name, then the loops' and the users'. No write lands in it while it goes, and
//!   one that waited on a lock finds it gone.
//! - **Only its own rows are deleted.** A row read from a partition whose key hashed the same as
//!   another's is left where it is, and a plan's removal leaves its project's other plans' rows,
//!   and the project's own, as they were, but for its copies in the project's queue log.
//! - **A plan a loop over every plan holds a node of is left.** Its removal is refused, naming
//!   the loop's pane, before anything is deleted, so a session at work on the node never finds it
//!   gone. A loop held to the plan alone goes with it.
//! - **A remote project's clone goes before its rows do**, and only if it is a clone the clones'
//!   directory holds, so a local project's repo is never touched.

use reef_api::{Edited, Loop, Pane, PlanRemoved, RemovedPlan, RemovedProject};
use reef_model::{NodeName, PlanName};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use tracing::instrument;

use super::attachment::object_of;
use super::note::NoteHome;
use super::vectors::CODE_VECTORS;
use super::{BUNDLE_ROWS, Store, history};
use crate::backend::{Backend, RowKey};
use crate::remote;
use crate::schema::{
    EVERY_PLAN, LOOPS_SUBJECT, PROJECT_SUBJECT, PlanRow, QUEUE_SUBJECT, QueueRow, SERVER_PROJECT,
    WorkRow,
};

/// How many of a plan's activity entries are read at a time while its nodes and pages are found
const ACTIVITY_PAGE: usize = 500;

/// What one plan being removed names: its nodes and pages, wherever they are named, and the
/// rows they were found in
#[derive(Debug, Default)]
struct Named {
    /// Each node's id: those its plan has, and those it had that a row still names
    nodes: BTreeSet<String>,
    /// Each page's path: those its plan has, and those its activity says it had
    pages: BTreeSet<String>,
    /// The sort key of each entry of its activity
    activity: Vec<String>,
    /// The sort key of each of its comments
    comments: Vec<String>,
    /// Each note's name: those its plan keeps, and those its activity says it had (C167)
    notes: BTreeSet<String>,
    /// The name of each note its plan keeps a row of
    note_rows: Vec<String>,
    /// The key of each item its promotion keeps a row of (C174)
    promotion_rows: Vec<String>,
}

/// What a removal found from the names of the plans it removes: what each names, the rows
/// naming their nodes, and how many nodes they have now
#[derive(Debug, Default)]
struct Found {
    /// What each plan names, by its name within its project
    named: BTreeMap<String, Named>,
    /// How many nodes the plans' current revisions have
    nodes: usize,
    /// The work records of the plans' nodes
    work: Vec<WorkRow>,
    /// The plans' queue entries
    queue: Vec<QueueRow>,
}

/// What a plan's removal came to in the store, and the panes whose loops went with it (C164)
#[derive(Debug)]
pub struct PlanRemoval {
    /// What came of it
    pub removed: PlanRemoved,
    /// The panes of the loops held to the plan, which went with it
    pub panes: Vec<Pane>,
}

impl PlanRemoval {
    /// A removal that removed nothing, for the reason given
    ///
    /// # Arguments
    ///
    /// * `removed` - Why nothing was removed
    fn left(removed: PlanRemoved) -> Self {
        // no loop went with it
        PlanRemoval {
            removed,
            panes: Vec::new(),
        }
    }
}

/// The revisions of a plan's nodes its row names: current, and any a write left behind
///
/// # Arguments
///
/// * `row` - The plan's row
fn node_revisions(row: &PlanRow) -> BTreeSet<u64> {
    // 0 names no revision
    [row.current, row.pending, row.retired]
        .into_iter()
        .filter(|revision| *revision != 0)
        .collect()
}

/// The revisions of a plan's pages its row names: current, and any a write left behind
///
/// # Arguments
///
/// * `row` - The plan's row
fn page_revisions(row: &PlanRow) -> BTreeSet<u64> {
    // 0 names no revision
    [row.pages_current, row.pending, row.pages_retired]
        .into_iter()
        .filter(|revision| *revision != 0)
        .collect()
}

/// Every node a loop names: the one it holds, the one whose end it acted on, those it marked
/// planned or worked in auto mode, and its members
///
/// # Arguments
///
/// * `held` - The loop
fn loop_nodes(held: &Loop) -> impl Iterator<Item = &NodeName> {
    // its own and its members', then the ones it marked
    held.group()
        .chain(held.acted.iter())
        .chain(held.planned.iter().flatten())
        .chain(held.auto.iter())
}

/// The node an edit of a queue placed, moved or took off, or `None` for any other edit
///
/// # Arguments
///
/// * `edit` - The edit, as a queue's history keeps it
fn queued_node(edit: &Edited) -> Option<&NodeName> {
    // only a queue's own edits name a node of it
    match edit {
        Edited::Queued { node, .. } | Edited::Moved { node, .. } | Edited::Unqueued { node } => {
            Some(node)
        }
        _ => None,
    }
}

/// Whether a removal takes a plan: every plan of the project, or only the one it names
///
/// # Arguments
///
/// * `only` - The one plan it takes, or `None` for every plan of the project
/// * `plan` - The plan's name within the project
fn takes(only: Option<&str>, plan: &str) -> bool {
    // a project's removal takes all of them
    only.is_none_or(|only| only == plan)
}

impl<B: Backend> Store<B> {
    /// Removes a project with its plans and everything else it keeps, and a remote project's
    /// clone with it, answering what went, or `None` if no project has the name
    ///
    /// Whoever may remove it is judged before this is called. A removal killed partway leaves
    /// the project listed, and removing it again finishes it.
    ///
    /// # Arguments
    ///
    /// * `name` - The project's name
    /// * `clones` - The directory the service makes clones in, or `None` if it makes none, so a
    ///   remote project's clone is left where it is
    #[instrument(name = "Store::remove_project", skip_all, err(Debug))]
    pub async fn remove_project(
        &self,
        name: &str,
        clones: Option<&Path>,
    ) -> anyhow::Result<Option<RemovedProject>> {
        // one registration or removal at a time, so no project or plan is added meanwhile
        let _registering = self.projects.lock().await;
        let Some(project) = self.project(name).await? else {
            return Ok(None);
        };
        // the project's locks, then each plan's by name, then the loops' and the users', in the
        // order the other writes take them, so none lands while the project goes
        let queue_lock = self.queue_lock(name);
        let _queue = queue_lock.lock().await;
        let work_lock = self.work_lock(name);
        let _work = work_lock.lock().await;
        let comment_lock = self.comment_lock(name);
        let _comments = comment_lock.lock().await;
        let decision_lock = self.decision_lock(name);
        let _decisions = decision_lock.lock().await;
        let rows = self.plan_rows_of(name).await?;
        let mut plans = Vec::with_capacity(rows.len());
        let mut writes = Vec::with_capacity(rows.len());
        for row in &rows {
            let plan = PlanName::new(name, &row.name)?;
            writes.push(self.writing(&plan).await);
            plans.push(plan);
        }
        let _loops = self.loop_lock.lock().await;
        let _users = self.user_lock.lock().await;
        // what each plan names, and every node the project's work records, queue and loops name
        let held: Vec<Loop> = self
            .loops()
            .await?
            .into_iter()
            .filter(|held| held.project == name)
            .collect();
        let found = self.find(name, &plans, &rows, &held, None).await?;
        // the project's own notes and pages, which every plan read (C168, C169)
        let (notes_history, notes_naming) = self.wide_keys(&NoteHome::of_project(name)).await?;
        // first the rows found only through a node's, a page's or a note's name, and every edit
        let mut gone = self.named_rows(name, &found).await?;
        gone.extend(notes_history);
        for subject in [PROJECT_SUBJECT, QUEUE_SUBJECT, LOOPS_SUBJECT] {
            self.edit_rows(name, subject, &mut gone).await?;
        }
        self.delete_all(gone).await?;
        // then the rows those names were found in, and the project's commands' last runs
        let mut naming = self.naming_rows(name, &found);
        naming.extend(notes_naming);
        let commands = self.backend.test_commands(name).await?;
        naming.extend(
            commands
                .into_iter()
                .filter(|row| row.project == name)
                .map(|row| RowKey::TestCommand {
                    project: name.to_string(),
                    command: row.command,
                }),
        );
        naming.extend(self.settings_rows(name, None).await?);
        // and every plan's documents' vectors, and the project's own (C178)
        for row in &rows {
            naming.extend(self.vector_keys(name, &row.name).await?);
        }
        naming.extend(self.vector_keys(name, "").await?);
        // and its code's vectors, kept by text hash (C206)
        naming.extend(self.vector_keys(name, CODE_VECTORS).await?);
        // and its code: each shard's blobs and commits, and its branches' newest (C186)
        naming.extend(self.code_keys(name).await?);
        // and every plan's sections' ties, and its own pages' (C187)
        for row in &rows {
            naming.extend(self.tie_keys(name, &row.name).await?);
        }
        naming.extend(self.tie_keys(name, "").await?);
        self.delete_all(naming).await?;
        // and its own pages, which no row key names (C169)
        self.drop_project_pages(name).await?;
        self.drop_entries_and_revisions(&plans, &rows, &found)
            .await?;
        // then its loops, and every user's overrides for it or its plans
        for held in &held {
            self.drop_loop_held(held).await?;
        }
        self.drop_overrides_held(name, None).await?;
        // then its plans' rows
        let listed = rows
            .iter()
            .map(|row| RowKey::Plan {
                project: name.to_string(),
                name: row.name.clone(),
            })
            .collect();
        self.delete_all(listed).await?;
        // then a remote project's clone, if it is one the service made, and its remote's row
        let remote = project.remote.as_ref().map(|remote| remote.url.clone());
        let clone = match (&remote, clones) {
            (Some(_), Some(clones)) => {
                remote::remove_clone(&project.repo, clones).await?;
                Some(project.repo.clone())
            }
            (Some(_), None) => {
                tracing::warn!(
                    project = name,
                    clone = %project.repo.display(),
                    "the service makes no clones, so a removed project's clone was left"
                );
                None
            }
            (None, _) => None,
        };
        let remote_row = RowKey::Remote {
            project: name.to_string(),
        };
        self.backend.delete_rows(vec![remote_row]).await?;
        // and its own row, last of all, so a removal killed before it is finished by another
        let project_row = RowKey::Project {
            name: name.to_string(),
        };
        self.backend.delete_rows(vec![project_row]).await?;
        // every lock let go of only once it is all gone
        drop(writes);
        Ok(Some(RemovedProject {
            project: name.to_string(),
            plans: rows.into_iter().map(|row| row.name).collect(),
            nodes: found.nodes,
            remote,
            clone,
        }))
    }

    /// Removes one plan of a project with everything it keeps, answering what went, or why
    /// nothing did, and the panes whose loops went with it (C164)
    ///
    /// Whoever may remove it is judged before this is called. A removal killed partway leaves
    /// the plan listed, and removing it again finishes it. A loop over every plan of its project
    /// that holds one of its nodes, as its own or a member's, refuses it before anything goes.
    ///
    /// # Arguments
    ///
    /// * `plan` - The plan's full name
    #[instrument(name = "Store::remove_plan", skip_all, err(Debug))]
    pub async fn remove_plan(&self, plan: &PlanName) -> anyhow::Result<PlanRemoval> {
        let project = plan.project.as_str();
        // one registration or removal at a time, so no plan is listed under the name meanwhile
        let _registering = self.projects.lock().await;
        let Some(row) = self
            .plan_rows_of(project)
            .await?
            .into_iter()
            .find(|row| row.name == plan.plan)
        else {
            return Ok(PlanRemoval::left(PlanRemoved::NoSuchPlan));
        };
        // the project's locks, then the plan's, then the loops' and the users', in the order the
        // other writes take them, so none lands while the plan goes
        let queue_lock = self.queue_lock(project);
        let _queue = queue_lock.lock().await;
        let work_lock = self.work_lock(project);
        let _work = work_lock.lock().await;
        let comment_lock = self.comment_lock(project);
        let _comments = comment_lock.lock().await;
        let decision_lock = self.decision_lock(project);
        let _decisions = decision_lock.lock().await;
        let _write = self.writing(plan).await;
        let _loops = self.loop_lock.lock().await;
        let _users = self.user_lock.lock().await;
        // a loop over every plan that holds one of its nodes keeps it listed, nothing removed
        let held: Vec<Loop> = self
            .loops()
            .await?
            .into_iter()
            .filter(|held| held.project == project)
            .collect();
        let holding = held
            .iter()
            .filter(|held| held.plan.is_none())
            .find_map(|held| {
                held.group()
                    .find(|node| node.plan == *plan)
                    .map(|node| (held.pane.clone(), node.clone()))
            });
        if let Some((pane, node)) = holding {
            return Ok(PlanRemoval::left(PlanRemoved::Held { pane, node }));
        }
        // what it names, and every node its work records and queue and the project's loops name
        let plans = [plan.clone()];
        let rows = [row];
        let found = self
            .find(project, &plans, &rows, &held, Some(&plan.plan))
            .await?;
        // first the rows found only through a node's or a page's name, its own histories, and
        // its queue's copies in the project's queue log
        let mut gone = self.named_rows(project, &found).await?;
        self.queue_copies(plan, &mut gone).await?;
        self.delete_all(gone).await?;
        // then the rows those names were found in, and the branch and docs it named
        let mut naming = self.naming_rows(project, &found);
        naming.extend(self.settings_rows(project, Some(&plan.plan)).await?);
        naming.extend(self.vector_keys(project, &plan.plan).await?);
        naming.extend(self.tie_keys(project, &plan.plan).await?);
        self.delete_all(naming).await?;
        self.drop_entries_and_revisions(&plans, &rows, &found)
            .await?;
        // then the loops held to it alone, and every user's overrides for it
        let mut panes = Vec::new();
        for held in held
            .iter()
            .filter(|held| held.plan.as_deref() == Some(plan.plan.as_str()))
        {
            self.drop_loop_held(held).await?;
            panes.push(held.pane.clone());
        }
        self.drop_overrides_held(project, Some(&plan.plan)).await?;
        // and its own row, last of all, so a removal killed before it is finished by another
        let plan_row = RowKey::Plan {
            project: project.to_string(),
            name: plan.plan.clone(),
        };
        self.backend.delete_rows(vec![plan_row]).await?;
        Ok(PlanRemoval {
            removed: PlanRemoved::Removed(RemovedPlan {
                plan: plan.clone(),
                nodes: found.nodes,
            }),
            panes,
        })
    }

    /// Finds what the plans a removal takes name: each plan's nodes and pages, and every node
    /// their work records, queue entries and their project's loops name
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    /// * `plans` - The full names of the plans it takes
    /// * `rows` - Their rows, in the same order
    /// * `held` - Every loop of the project's, as read under the loops' lock
    /// * `only` - The one plan it takes, or `None` for every plan of the project
    #[instrument(name = "Store::find", skip_all, err(Debug))]
    async fn find(
        &self,
        project: &str,
        plans: &[PlanName],
        rows: &[PlanRow],
        held: &[Loop],
        only: Option<&str>,
    ) -> anyhow::Result<Found> {
        let mut found = Found::default();
        // what each plan names, and how many nodes the plans have now
        for (plan, row) in plans.iter().zip(rows) {
            let (named, current) = self.named_in(plan, row).await?;
            found.named.insert(plan.plan.clone(), named);
            found.nodes += current;
        }
        // every node the plans' work records name, a project's removal taking all of its records
        found.work = self
            .backend
            .work(project, None)
            .await?
            .into_iter()
            .filter(|row| row.project == project)
            .filter(|row| match only {
                None => true,
                Some(only) => row
                    .node
                    .split_once('/')
                    .is_some_and(|(plan, _)| plan == only),
            })
            .collect();
        for row in &found.work {
            if let Some((plan, id)) = row.node.split_once('/') {
                let plan = found.named.entry(plan.to_string()).or_default();
                plan.nodes.insert(id.to_string());
            }
        }
        // the plans' queue entries, and every node they name
        found.queue = self
            .queue_rows(project)
            .await?
            .into_iter()
            .filter(|row| takes(only, &row.plan))
            .collect();
        for row in &found.queue {
            let plan = found.named.entry(row.plan.clone()).or_default();
            plan.nodes.insert(row.id.clone());
        }
        // and every node of theirs a loop of the project names
        for node in held.iter().flat_map(loop_nodes) {
            if node.plan.project == project && takes(only, &node.plan.plan) {
                let plan = found.named.entry(node.plan.plan.clone()).or_default();
                plan.nodes.insert(node.id.clone());
            }
        }
        Ok(found)
    }

    /// Reads the keys of every row found only through a node's, a page's or a note's name a
    /// removal found, and of the plans' own histories: their listing's and their queues'
    ///
    /// An attachment's object is deleted as its row is found, before its row is.
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    /// * `found` - What the removal found
    #[instrument(name = "Store::named_rows", skip_all, err(Debug))]
    async fn named_rows(&self, project: &str, found: &Found) -> anyhow::Result<Vec<RowKey>> {
        let mut gone = Vec::new();
        // each node's own rows and each page's history, then the plan's histories
        for (plan, named) in &found.named {
            let plan = PlanName::new(project, plan)?;
            for id in &named.nodes {
                self.node_rows(&plan.node(id)?, &mut gone).await?;
            }
            for path in &named.pages {
                self.edit_rows(project, &history::page_subject(&plan, path), &mut gone)
                    .await?;
            }
            for name in &named.notes {
                self.edit_rows(project, &history::note_subject(&plan, name), &mut gone)
                    .await?;
            }
            self.edit_rows(project, &history::plan_subject(&plan), &mut gone)
                .await?;
            self.edit_rows(project, &history::queue_subject(&plan), &mut gone)
                .await?;
        }
        Ok(gone)
    }

    /// The keys of the rows a removal found its plans' nodes, pages and notes named in: their
    /// activity, their comments, their notes' own rows and their nodes' work records
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    /// * `found` - What the removal found
    fn naming_rows(&self, project: &str, found: &Found) -> Vec<RowKey> {
        let mut naming = Vec::new();
        // each plan's activity and comments
        for (plan, named) in &found.named {
            naming.extend(named.activity.iter().map(|key| RowKey::Activity {
                project: project.to_string(),
                plan: plan.clone(),
                key: key.clone(),
            }));
            naming.extend(named.comments.iter().map(|number| RowKey::Comment {
                project: project.to_string(),
                plan: plan.clone(),
                number: number.clone(),
            }));
            naming.extend(named.note_rows.iter().map(|name| RowKey::Note {
                project: project.to_string(),
                plan: plan.clone(),
                name: name.clone(),
            }));
            naming.extend(named.promotion_rows.iter().map(|key| RowKey::Promotion {
                project: project.to_string(),
                plan: plan.clone(),
                key: key.clone(),
            }));
        }
        // and the work records found
        naming.extend(found.work.iter().map(|row| RowKey::Work {
            project: project.to_string(),
            node: row.node.clone(),
        }));
        naming
    }

    /// Reads the keys of the branch and the docs each plan a removal takes follows, and of the
    /// preferences set for everyone working them
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    /// * `only` - The one plan the removal takes, or `None` for every plan of the project
    #[instrument(name = "Store::settings_rows", skip_all, err(Debug))]
    async fn settings_rows(
        &self,
        project: &str,
        only: Option<&str>,
    ) -> anyhow::Result<Vec<RowKey>> {
        let mut rows = Vec::new();
        // the branches the plans follow, each row checked against its full key
        let branches = self.backend.plan_branches(project).await?;
        rows.extend(
            branches
                .into_iter()
                .filter(|row| row.project == project && takes(only, &row.plan))
                .map(|row| RowKey::PlanBranch {
                    project: project.to_string(),
                    plan: row.plan,
                }),
        );
        // and the docs they name
        let docs = self.backend.plan_docs(project).await?;
        rows.extend(
            docs.into_iter()
                .filter(|row| row.project == project && takes(only, &row.plan))
                .map(|row| RowKey::PlanDocs {
                    project: project.to_string(),
                    plan: row.plan,
                }),
        );
        // and the preferences set for everyone working them, and the project's every plan's
        // with the project alone (C151)
        let everyone = self.backend.everyone_preferences(project).await?;
        rows.extend(
            everyone
                .into_iter()
                .filter(|row| row.project == project && takes(only, &row.plan))
                .map(|row| RowKey::EveryonePreferences {
                    project: project.to_string(),
                    plan: row.plan,
                }),
        );
        Ok(rows)
    }

    /// Deletes the queue entries a removal found, then every revision of nodes and of pages the
    /// plans' rows name
    ///
    /// # Arguments
    ///
    /// * `plans` - The full names of the plans it takes
    /// * `rows` - Their rows, in the same order
    /// * `found` - What the removal found
    #[instrument(name = "Store::drop_entries_and_revisions", skip_all, err(Debug))]
    async fn drop_entries_and_revisions(
        &self,
        plans: &[PlanName],
        rows: &[PlanRow],
        found: &Found,
    ) -> anyhow::Result<()> {
        // the queue's entries, each as read
        for row in &found.queue {
            self.delete_row(row).await?;
        }
        // then each revision the plans' rows name, of their nodes and of their pages
        for (plan, row) in plans.iter().zip(rows) {
            for revision in node_revisions(row) {
                self.prune_nodes(plan, revision).await?;
            }
            for revision in page_revisions(row) {
                self.prune_pages(plan, revision).await?;
            }
        }
        Ok(())
    }

    /// Adds the keys of the project's queue log's entries that name only a plan's nodes to a
    /// removal's, since each copies an entry of the plan's own queue log (C164)
    ///
    /// # Arguments
    ///
    /// * `plan` - The plan's full name
    /// * `gone` - The keys of the rows the removal deletes
    #[instrument(name = "Store::queue_copies", skip_all, err(Debug))]
    async fn queue_copies(&self, plan: &PlanName, gone: &mut Vec<RowKey>) -> anyhow::Result<()> {
        let project = plan.project.as_str();
        // the whole log, an entry naming another plan's node, or none, left as it is
        for (key, logged) in self.whole_history(project, QUEUE_SUBJECT).await? {
            let only_its = !logged.edits.is_empty()
                && logged
                    .edits
                    .iter()
                    .all(|edit| queued_node(edit).is_some_and(|node| node.plan == *plan));
            if only_its {
                gone.push(RowKey::Edit {
                    project: project.to_string(),
                    subject: QUEUE_SUBJECT.to_string(),
                    key,
                });
            }
        }
        Ok(())
    }

    /// Reads a project's plans' rows, by name, each checked against its full key
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    #[instrument(name = "Store::plan_rows_of", skip_all, err(Debug))]
    pub(super) async fn plan_rows_of(&self, project: &str) -> anyhow::Result<Vec<PlanRow>> {
        // the project's own partition, a row of another's that hashed the same left out
        let mut rows: Vec<PlanRow> = self
            .backend
            .plans(project)
            .await?
            .into_iter()
            .filter(|row| row.project == project)
            .collect();
        rows.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(rows)
    }

    /// Finds what one plan being removed names, answering it and how many nodes
    /// its current revision has
    ///
    /// # Arguments
    ///
    /// * `plan` - The plan's full name
    /// * `row` - The plan's row
    #[instrument(name = "Store::named_in", skip_all, err(Debug))]
    async fn named_in(&self, plan: &PlanName, row: &PlanRow) -> anyhow::Result<(Named, usize)> {
        let mut named = Named::default();
        let mut current = 0;
        // the nodes of every revision its row names, and the pages of every revision of pages
        for revision in node_revisions(row) {
            let keys = self.keys(plan, revision).await?;
            if revision == row.current {
                current = keys.len();
            }
            named.nodes.extend(keys.into_iter().map(|(id, _)| id));
        }
        for revision in page_revisions(row) {
            let keys = self.page_keys(plan, revision).await?;
            named.pages.extend(keys.into_iter().map(|(path, _)| path));
        }
        // the nodes its comments' threads are on
        for (number, node) in self.comment_keys(plan).await? {
            named.comments.push(number);
            named.nodes.insert(node);
        }
        // the notes it keeps
        for row in self.note_rows(&NoteHome::of_plan(plan), None).await? {
            named.notes.insert(row.name.clone());
            named.note_rows.push(row.name);
        }
        // and what its promotion keeps of its items, which its project's register entries outlive
        // (C174)
        for row in self.promotion_rows(&plan.project, &plan.plan, None).await? {
            named.promotion_rows.push(row.key);
        }
        // and the nodes and pages each write in its activity touched, from the newest back
        let mut older: Option<String> = None;
        loop {
            let page = self
                .activity_page(plan, older.as_deref(), ACTIVITY_PAGE)
                .await?;
            let ended = page.len() < ACTIVITY_PAGE;
            older = page.last().map(|(key, _)| key.clone());
            for (key, entry) in page {
                named.nodes.extend(entry.nodes);
                named.pages.extend(entry.pages);
                named.notes.extend(entry.notes);
                named.activity.push(key);
            }
            if ended || older.is_none() {
                return Ok((named, current));
            }
        }
    }

    /// Adds the keys of every row of a node's own to a removal's: its attachments, whose objects
    /// are deleted now, its revisions after their files, its decisions, its test runs and
    /// results, and its history
    ///
    /// # Arguments
    ///
    /// * `node` - The node's full name
    /// * `gone` - The keys of the rows the removal deletes
    #[instrument(name = "Store::node_rows", skip_all, err(Debug))]
    async fn node_rows(&self, node: &NodeName, gone: &mut Vec<RowKey>) -> anyhow::Result<()> {
        let project = node.plan.project.as_str();
        let key = format!("{}/{}", node.plan.plan, node.id);
        // each attachment's bytes before its row, so a removal killed between them is found again
        for row in self.attachment_rows(node, None).await? {
            self.backend.delete_object(&object_of(&row)?).await?;
            gone.push(RowKey::Attachment {
                project: project.to_string(),
                node: key.clone(),
                name: row.name,
            });
        }
        // each revision's files before the revision that lists them
        let revisions = self.backend.revisions(project, &key, None).await?;
        for row in revisions
            .into_iter()
            .filter(|row| row.project == project && row.node == key)
        {
            let number: u64 = row.revision.parse().map_err(|_| {
                anyhow::anyhow!(
                    "revision row `{}` of `{node}` isn't named by its number",
                    row.revision
                )
            })?;
            let files = self
                .backend
                .revision_files(project, &key, number, None)
                .await?;
            gone.extend(
                files
                    .into_iter()
                    .filter(|file| {
                        file.project == project && file.node == key && file.revision == number
                    })
                    .map(|file| RowKey::RevisionFile {
                        project: project.to_string(),
                        node: key.clone(),
                        revision: number,
                        path: file.path,
                    }),
            );
            gone.push(RowKey::Revision {
                project: project.to_string(),
                node: key.clone(),
                revision: row.revision,
            });
        }
        // its decisions, its test runs and its tests' last results
        let decisions = self.backend.decisions(project, &key).await?;
        gone.extend(
            decisions
                .into_iter()
                .filter(|row| row.project == project && row.node == key)
                .map(|row| RowKey::Decision {
                    project: project.to_string(),
                    node: key.clone(),
                    number: row.number,
                }),
        );
        let runs = self.backend.test_runs(project, &key).await?;
        gone.extend(
            runs.into_iter()
                .filter(|row| row.project == project && row.node == key)
                .map(|row| RowKey::TestRun {
                    project: project.to_string(),
                    node: key.clone(),
                    run: row.run,
                }),
        );
        let results = self.backend.test_results(project, &key, None).await?;
        gone.extend(
            results
                .into_iter()
                .filter(|row| row.project == project && row.node == key)
                .map(|row| RowKey::TestResult {
                    project: project.to_string(),
                    node: key.clone(),
                    key: row.key,
                }),
        );
        // and its history
        self.edit_rows(project, &history::node_subject(node), gone)
            .await
    }

    /// Adds the keys of every edit a subject's history keeps to a removal's
    ///
    /// # Arguments
    ///
    /// * `project` - The project the subject belongs to
    /// * `subject` - The subject, such as `node/<plan>/<id>` or `queue`
    /// * `gone` - The keys of the rows the removal deletes
    #[instrument(name = "Store::edit_rows", skip_all, err(Debug))]
    async fn edit_rows(
        &self,
        project: &str,
        subject: &str,
        gone: &mut Vec<RowKey>,
    ) -> anyhow::Result<()> {
        // the whole history, a page at a time, each edit checked against its full key
        for (key, _) in self.whole_history(project, subject).await? {
            gone.push(RowKey::Edit {
                project: project.to_string(),
                subject: subject.to_string(),
                key,
            });
        }
        Ok(())
    }

    /// The keys of every row a scope wider than one plan keeps of its notes, a project's or a
    /// user's own, and of a project's own pages: each note's and page's history, then the rows
    /// that name the notes, their own and the scope's activity (C168, C169)
    ///
    /// A note or a page is found from the scope's partition and from the activity its edits were
    /// kept in, so the history of one taken out earlier is found as well. A project's page rows
    /// themselves go with [`Store::drop_project_pages`], since no row key names a page.
    ///
    /// # Arguments
    ///
    /// * `home` - Where the scope's notes are kept
    #[instrument(name = "Store::wide_keys", skip_all, fields(home = %home), err(Debug))]
    pub(super) async fn wide_keys(
        &self,
        home: &NoteHome,
    ) -> anyhow::Result<(Vec<RowKey>, Vec<RowKey>)> {
        let mut names = BTreeSet::new();
        let mut pages = BTreeSet::new();
        let mut naming = Vec::new();
        // a project's own pages and its register entries, which only a project's scope keeps
        if home.plan == EVERY_PLAN && home.project != SERVER_PROJECT {
            for page in self.project_pages(&home.project).await? {
                pages.insert(page.path);
            }
            for row in self.promotion_rows(&home.project, EVERY_PLAN, None).await? {
                naming.push(RowKey::Promotion {
                    project: home.project.clone(),
                    plan: home.plan.clone(),
                    key: row.key,
                });
            }
        }
        // the notes it keeps
        for row in self.note_rows(home, None).await? {
            names.insert(row.name.clone());
            naming.push(RowKey::Note {
                project: home.project.clone(),
                plan: home.plan.clone(),
                name: row.name,
            });
        }
        // and those each edit in its activity touched, from the newest back
        let key = home.activity_key();
        let mut older: Option<String> = None;
        loop {
            let page = self
                .activity_page(&key, older.as_deref(), ACTIVITY_PAGE)
                .await?;
            let ended = page.len() < ACTIVITY_PAGE;
            older = page.last().map(|(key, _)| key.clone());
            for (key, entry) in page {
                names.extend(entry.notes);
                pages.extend(entry.pages);
                naming.push(RowKey::Activity {
                    project: home.project.clone(),
                    plan: home.plan.clone(),
                    key,
                });
            }
            if ended || older.is_none() {
                break;
            }
        }
        // each note's and page's history, which goes first
        let mut gone = Vec::new();
        for name in &names {
            let subject = history::note_subject_in(home, name);
            self.edit_rows(&home.project, &subject, &mut gone).await?;
        }
        for path in &pages {
            let subject = history::project_page_subject(path);
            self.edit_rows(&home.project, &subject, &mut gone).await?;
        }
        Ok((gone, naming))
    }

    /// Deletes rows by their full keys, a bundle at a time, in the order given
    ///
    /// # Arguments
    ///
    /// * `rows` - The keys of the rows to delete
    #[instrument(name = "Store::delete_all", skip_all, err(Debug))]
    pub(super) async fn delete_all(&self, mut rows: Vec<RowKey>) -> anyhow::Result<()> {
        // each bundle's answer checked before the next is sent
        while !rows.is_empty() {
            let rest = rows.split_off(rows.len().min(BUNDLE_ROWS));
            self.backend
                .delete_rows(std::mem::replace(&mut rows, rest))
                .await?;
        }
        Ok(())
    }
}
