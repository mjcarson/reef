//! Removing a project, with its plans and everything else it keeps (C79)
//!
//! - **Everything is found from the project's name.** Shoal can't scan a table, so each row is
//!   reached through a partition whose key the project's name gives, or its plans', nodes' or
//!   pages' names do. Its plans are its own partition's rows. A plan's nodes are those any
//!   revision its row names lists, and those its activity, comments, work records, queue and
//!   loops name, so a node removed from its plan that kept its work, attachments or history is
//!   found as well. A plan's pages are those its revisions list and those its activity names.
//! - **What names a row goes after the rows it names.** A node's and a page's own rows go first,
//!   then the rows their names were found in, then the plans' rows, the clone, the remote's row
//!   and the project's row last of all. So a removal killed partway leaves the project listed,
//!   and removing it again finds what is left and finishes it, and a project registered later
//!   under the name never meets a row a removal left.
//! - **Under every lock a write to the project takes**, in the order the other writes take
//!   them: the registrations' lock, the project's queue, work, comment and decision locks, each
//!   plan's write lock by name, then the loops' and the users'. No write lands in the project
//!   while it goes, and one that waited on a lock finds it gone.
//! - **Only the project's own rows are deleted.** A row read from a partition whose key hashed
//!   the same as another's is left where it is.
//! - **A remote project's clone goes before its rows do**, and only if it is a clone the clones'
//!   directory holds, so a local project's repo is never touched.

use reef_api::{Loop, RemovedProject};
use reef_model::{NodeName, PlanName};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use tracing::instrument;

use super::attachment::object_of;
use super::{BUNDLE_ROWS, Store, history};
use crate::backend::{Backend, RowKey};
use crate::remote;
use crate::schema::{LOOPS_SUBJECT, PROJECT_SUBJECT, PlanRow, QUEUE_SUBJECT};

/// How many of a plan's activity entries are read at a time while its nodes and pages are found
const ACTIVITY_PAGE: usize = 500;

/// What one plan of a project being removed names: its nodes and pages, wherever they are named,
/// and the rows they were found in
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
        // what each plan names, and how many nodes the plans have now
        let mut named: BTreeMap<String, Named> = BTreeMap::new();
        let mut nodes = 0;
        for (plan, row) in plans.iter().zip(&rows) {
            let (found, current) = self.named_in(plan, row).await?;
            named.insert(plan.plan.clone(), found);
            nodes += current;
        }
        // and every node the project's work records, queue and loops name
        let work: Vec<_> = self
            .backend
            .work(name, None)
            .await?
            .into_iter()
            .filter(|row| row.project == name)
            .collect();
        for row in &work {
            if let Some((plan, id)) = row.node.split_once('/') {
                let plan = named.entry(plan.to_string()).or_default();
                plan.nodes.insert(id.to_string());
            }
        }
        let queue = self.queue_rows(name).await?;
        for row in &queue {
            let plan = named.entry(row.plan.clone()).or_default();
            plan.nodes.insert(row.id.clone());
        }
        let held: Vec<Loop> = self
            .loops()
            .await?
            .into_iter()
            .filter(|held| held.project == name)
            .collect();
        for node in held.iter().flat_map(loop_nodes) {
            if node.plan.project == name {
                let plan = named.entry(node.plan.plan.clone()).or_default();
                plan.nodes.insert(node.id.clone());
            }
        }
        // first the rows found only through a node's or a page's name, and every edit
        let mut gone = Vec::new();
        for (plan, found) in &named {
            let plan = PlanName::new(name, plan)?;
            for id in &found.nodes {
                self.node_rows(&plan.node(id)?, &mut gone).await?;
            }
            for path in &found.pages {
                self.edit_rows(name, &history::page_subject(&plan, path), &mut gone)
                    .await?;
            }
            self.edit_rows(name, &history::plan_subject(&plan), &mut gone)
                .await?;
            self.edit_rows(name, &history::queue_subject(&plan), &mut gone)
                .await?;
        }
        for subject in [PROJECT_SUBJECT, QUEUE_SUBJECT, LOOPS_SUBJECT] {
            self.edit_rows(name, subject, &mut gone).await?;
        }
        self.delete_all(gone).await?;
        // then the rows those names were found in
        let mut naming = Vec::new();
        for (plan, found) in &named {
            naming.extend(found.activity.iter().map(|key| RowKey::Activity {
                project: name.to_string(),
                plan: plan.clone(),
                key: key.clone(),
            }));
            naming.extend(found.comments.iter().map(|number| RowKey::Comment {
                project: name.to_string(),
                plan: plan.clone(),
                number: number.clone(),
            }));
        }
        naming.extend(work.iter().map(|row| RowKey::Work {
            project: name.to_string(),
            node: row.node.clone(),
        }));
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
        let branches = self.backend.plan_branches(name).await?;
        naming.extend(
            branches
                .into_iter()
                .filter(|row| row.project == name)
                .map(|row| RowKey::PlanBranch {
                    project: name.to_string(),
                    plan: row.plan,
                }),
        );
        let docs = self.backend.plan_docs(name).await?;
        naming.extend(
            docs.into_iter()
                .filter(|row| row.project == name)
                .map(|row| RowKey::PlanDocs {
                    project: name.to_string(),
                    plan: row.plan,
                }),
        );
        self.delete_all(naming).await?;
        for row in &queue {
            self.delete_row(row).await?;
        }
        for (plan, row) in plans.iter().zip(&rows) {
            for revision in node_revisions(row) {
                self.prune_nodes(plan, revision).await?;
            }
            for revision in page_revisions(row) {
                self.prune_pages(plan, revision).await?;
            }
        }
        // then its loops, and every user's overrides for it or its plans
        for held in &held {
            self.drop_loop_held(held).await?;
        }
        self.drop_overrides_held(name).await?;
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
            nodes,
            remote,
            clone,
        }))
    }

    /// Reads a project's plans' rows, by name, each checked against its full key
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    #[instrument(name = "Store::plan_rows_of", skip_all, err(Debug))]
    async fn plan_rows_of(&self, project: &str) -> anyhow::Result<Vec<PlanRow>> {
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

    /// Finds what one plan of a project being removed names, answering it and how many nodes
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

    /// Deletes rows by their full keys, a bundle at a time, in the order given
    ///
    /// # Arguments
    ///
    /// * `rows` - The keys of the rows to delete
    #[instrument(name = "Store::delete_all", skip_all, err(Debug))]
    async fn delete_all(&self, mut rows: Vec<RowKey>) -> anyhow::Result<()> {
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
