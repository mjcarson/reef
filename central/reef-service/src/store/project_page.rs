//! A project's own pages, which every plan of it reads under its own (C169)
//!
//! - **Kept as a plan's pages are, under the empty plan name.** A row a page, in the page table's
//!   partition for [`EVERY_PLAN`], which no plan's name can be, at revision
//!   [`PROJECT_PAGES_REVISION`], which no plan's revision is. A project keeps no plan row, so its
//!   pages are written in place, each edit one version on from the one read, as a plan's page
//!   edit is. No table was added, so no schema pin moved.
//! - **A plan reads its own pages over its project's**, so a plan's page hides the project's at
//!   its path, and the project's hides the repo's file. Every write to a plan reads its project's
//!   pages under the plan's write lock, so the check judges the pages the write lands beside.
//! - **Every edit is judged from every plan.** A put can take out a heading as a removal can take
//!   out a page, so an edit holds the projects' lock, then every plan's write lock by name, and
//!   hands the check each plan as it stands with the project's pages as they stand and as the
//!   edit would leave them. One that adds a problem to any plan writes nothing.
//! - **A project's page judges only its links to notes**, against the project's notes, and names
//!   no attachment. Its links to nodes and pages are kept as written, as a project's note's are,
//!   so a page promoted from a plan outlives it.
//! - **Each edit is kept in its page's history**, under `page//<path>` in its project, and in the
//!   activity kept under the empty plan's name, so removing the project finds the history of a
//!   page taken out earlier too.

use reef_api::{
    Author, Edited, PLAN_PAGES_MAX_BYTES, PageEdit, PageEdited, PageWrite, StoredPage,
    check_page_path,
};
use reef_model::{Diagnostic, PlanName};
use reef_render::notes::project_page_problems;
use std::future::Future;
use tracing::instrument;

use super::note::{added_problems, in_plan};
use super::{NotRegistered, Proposal, Store, Unkeepable, check_page, history, stored_page};
use crate::backend::{Backend, Expect, Refusal, RevisionKey, Written};
use crate::schema::{EVERY_PLAN, PageRow};

/// The revision a project's pages are kept at, which no plan's revision is, since a fresh one is
/// never 0
pub const PROJECT_PAGES_REVISION: u64 = 0;

/// The key of the partition a project's pages are kept in
///
/// # Arguments
///
/// * `project` - The project's name
fn project_pages_key(project: &str) -> RevisionKey {
    // built as the key it is, since the empty plan's name is no plan's
    RevisionKey {
        project: project.to_string(),
        plan: EVERY_PLAN.to_string(),
        revision: PROJECT_PAGES_REVISION,
    }
}

/// Refuses a project's pages that hold more text together than one read of them may
///
/// # Arguments
///
/// * `pages` - Every page of the project
fn check_project_pages_size(pages: &[PageWrite]) -> anyhow::Result<()> {
    // a project's pages are read as one partition, which must fit in one of shoal's frames
    let bytes: usize = pages
        .iter()
        .map(|page| page.path.len() + page.text.len())
        .sum();
    if bytes > PLAN_PAGES_MAX_BYTES {
        let message = format!(
            "the project's pages hold {bytes} bytes, more than the {PLAN_PAGES_MAX_BYTES} a \
             project keeps"
        );
        return Err(Unkeepable(message).into());
    }
    Ok(())
}

/// How an edit differs from the page as stored, if it does: `None` for an edit made against the
/// page as it stands
///
/// # Arguments
///
/// * `edit` - The edit, naming the version its writer read
/// * `stored` - The version stored at its path, if a page is
fn staleness(edit: &PageEdit, stored: Option<u64>) -> Option<Refusal> {
    // the version the writer read, which a removal always names
    let read = match edit {
        PageEdit::Put { read, .. } => *read,
        PageEdit::Remove { read, .. } => Some(*read),
        // a fork and a flag are a plan's alone, refused before they get here
        PageEdit::Fork { .. } | PageEdit::Flag { .. } => None,
    };
    match (stored, read) {
        (None, None) => None,
        (Some(stored), Some(read)) if stored == read => None,
        (Some(_), None) => Some(Refusal::Exists),
        (None, Some(_)) => Some(Refusal::Missing),
        (Some(_), Some(_)) => Some(Refusal::Moved),
    }
}

impl<B: Backend> Store<B> {
    /// Reads a project's page rows, or the one at a path, each checked against its full key
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    /// * `path` - The one page to read, or `None` for all of them
    async fn project_page_rows(
        &self,
        project: &str,
        path: Option<&str>,
    ) -> anyhow::Result<Vec<PageRow>> {
        // the project's partition, whole or one row of it
        let key = project_pages_key(project);
        let rows = self.backend.pages(&key, path).await?;
        rows.into_iter()
            .map(|row| {
                // a row of another partition that hashed the same is a collision, not a page
                anyhow::ensure!(
                    key.holds_page(&row) && path.is_none_or(|path| row.path == path),
                    "page row `{}/{}/{}` at revision {} was stored where project `{project}`'s \
                     pages are: their partition keys' hashes collide",
                    row.project,
                    row.plan,
                    row.path,
                    row.revision
                );
                Ok(row)
            })
            .collect()
    }

    /// Lists a project's own pages, by path
    ///
    /// No lock is taken: each edit writes one row, so a listing reads the pages as one edit or
    /// another left them.
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    #[instrument(name = "Store::project_pages", skip_all, err(Debug))]
    pub async fn project_pages(&self, project: &str) -> anyhow::Result<Vec<StoredPage>> {
        // every row of the project's partition, by path, as a listing reads
        let mut pages: Vec<StoredPage> = self
            .project_page_rows(project, None)
            .await?
            .into_iter()
            .map(stored_page)
            .collect();
        pages.sort_by(|a, b| a.path.cmp(&b.path));
        Ok(pages)
    }

    /// Gets one of a project's own pages, or `None` if it keeps none at that path
    ///
    /// A path no page can have names none, so asking for one is no failure.
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    /// * `path` - The page's path
    #[instrument(name = "Store::project_page", skip_all, err(Debug))]
    pub async fn project_page(
        &self,
        project: &str,
        path: &str,
    ) -> anyhow::Result<Option<StoredPage>> {
        // a path no page can have is no page
        if check_page_path(path).is_err() {
            return Ok(None);
        }
        // the one row at the path
        let rows = self.project_page_rows(project, Some(path)).await?;
        Ok(rows.into_iter().next().map(stored_page))
    }

    /// A project's own pages as a check reads them, by path
    ///
    /// A plan's writer holds the plan's lock, which a project's page's edit takes too, so they
    /// are the pages the write lands beside.
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    pub(super) async fn project_page_writes(
        &self,
        project: &str,
    ) -> anyhow::Result<Vec<PageWrite>> {
        Ok(self
            .project_pages(project)
            .await?
            .into_iter()
            .map(PageWrite::from)
            .collect())
    }

    /// Writes or takes out one of a project's own pages, if it is as its writer read it and no
    /// plan of the project gains a problem from it
    ///
    /// The edit holds the projects' lock, so no other edit of the project's pages or notes, and
    /// no new plan, lands meanwhile, then every plan's write lock, by name, as every other write
    /// takes them. It is judged within the project, its page's links to notes against the
    /// project's notes, then `check` is handed each plan as it stands with the project's pages as
    /// they stand and as the edit would leave them. So taking out a page, or a heading, that any
    /// plan's node, page or note links is refused with that plan's problems, unless the plan's
    /// own page at the path hides it. Either refusal, or a stale edit, writes nothing.
    ///
    /// The check runs under each plan's write lock, so it must not read or write a plan through
    /// the store, or it waits forever.
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    /// * `edit` - The page to write or take out, with the version its writer read
    /// * `author` - Who edits it
    /// * `check` - Finds the problems the edit would add to one plan, or none
    #[instrument(name = "Store::edit_project_page_checked", skip_all, fields(project = %project), err(Debug))]
    pub async fn edit_project_page_checked<F, Fut>(
        &self,
        project: &str,
        edit: PageEdit,
        author: &Author,
        check: F,
    ) -> anyhow::Result<PageEdited>
    where
        F: Fn(Proposal) -> Fut + Send + Sync,
        Fut: Future<Output = anyhow::Result<Vec<Diagnostic>>> + Send,
    {
        self.edit_project_page_from(project, edit, author, check, None)
            .await
    }

    /// Writes or takes out one of a project's own pages, as
    /// [`Store::edit_project_page_checked`] does, its history naming where a page promoted from
    /// a plan came from (C174)
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    /// * `edit` - The page to write or take out, with the version its writer read
    /// * `author` - Who edits it
    /// * `check` - Finds the problems the edit would add to one plan, or none
    /// * `promoted` - Where a promoted page came from, kept beside the edit, or `None`
    #[instrument(name = "Store::edit_project_page_from", skip_all, fields(project = %project), err(Debug))]
    pub async fn edit_project_page_from<F, Fut>(
        &self,
        project: &str,
        edit: PageEdit,
        author: &Author,
        check: F,
        promoted: Option<Edited>,
    ) -> anyhow::Result<PageEdited>
    where
        F: Fn(Proposal) -> Fut + Send + Sync,
        Fut: Future<Output = anyhow::Result<Vec<Diagnostic>>> + Send,
    {
        // the page must be one the store can keep, and a fork or a flag is a plan's own
        match &edit {
            PageEdit::Put { page, .. } => check_page(page)?,
            PageEdit::Remove { path, .. } => check_page_path(path).map_err(Unkeepable)?,
            PageEdit::Fork { .. } | PageEdit::Flag { .. } => anyhow::bail!(
                "a fork or a flag to promote is a plan's own page's: edit the plan's pages"
            ),
        }
        // 1. the projects' lock, then every plan's write lock by name, the order every other
        // write takes them in
        let _registering = self.projects.lock().await;
        if self.project(project).await?.is_none() {
            return Err(NotRegistered(project.to_string()).into());
        }
        let mut plans = Vec::new();
        let mut writes = Vec::new();
        for row in self.plan_rows_of(project).await? {
            let plan = PlanName::new(project, &row.name)?;
            writes.push(self.writing(&plan).await);
            plans.push(plan);
        }
        // 2. the project's pages as they stand
        let rows = self.project_page_rows(project, None).await?;
        // 3. the page must be as its writer read it, before anything is judged
        let path = edit.path().to_string();
        let stored = rows.iter().find(|row| row.path == path);
        if let Some(refusal) = staleness(&edit, stored.map(|row| row.version)) {
            return Ok(PageEdited::Stale { path, refusal });
        }
        // what the edit changes of the page, told once it is written
        let edited = history::page_edit(
            stored.map(|row| row.text.as_str()),
            history::page_text(&edit),
        );
        // 4. the pages as the edit would leave them, the page put in its place or taken out
        let mut before: Vec<PageWrite> = rows
            .iter()
            .map(|row| PageWrite::new(row.path.clone(), row.text.clone()))
            .collect();
        before.sort_by(|a, b| a.path.cmp(&b.path));
        let mut after: Vec<PageWrite> = before
            .iter()
            .filter(|page| page.path != path)
            .cloned()
            .collect();
        if let PageEdit::Put { page, .. } = &edit {
            after.push(page.clone());
            after.sort_by(|a, b| a.path.cmp(&b.path));
        }
        check_project_pages_size(&after)?;
        // judged within the project: its pages' links to the project's notes
        let notes = self.project_note_names(project).await?;
        let judged = |pages: &[PageWrite]| -> Vec<Diagnostic> {
            let pages = pages
                .iter()
                .map(|page| (page.path.as_str(), page.text.as_str()));
            project_page_problems(pages, &notes)
        };
        let mut problems = added_problems(&judged(&before), judged(&after));
        // then against every plan, each as it stands, with the project's pages as it leaves them
        for plan in &plans {
            let mut proposal = self.standing(plan).await?;
            proposal.project_pages_after = Some(after.clone());
            let found = check(proposal).await?;
            problems.extend(found.into_iter().map(|problem| in_plan(plan, problem)));
        }
        if !problems.is_empty() {
            return Ok(PageEdited::Refused(problems));
        }
        // 5. the page written in place, one version on from the one read, or deleted outright
        let key = project_pages_key(project);
        let version = match edit {
            PageEdit::Fork { .. } | PageEdit::Flag { .. } => {
                unreachable!("a fork or a flag is refused before the project's pages are read")
            }
            PageEdit::Put { page, read } => {
                let (version, expect) = match read {
                    Some(read) => (read + 1, Expect::Version(read)),
                    None => (1, Expect::Absent),
                };
                let row = PageRow {
                    project: key.project.clone(),
                    plan: key.plan.clone(),
                    revision: key.revision,
                    path: page.path,
                    version,
                    text: page.text,
                };
                let written = self
                    .backend
                    .write_page(row, expect)
                    .await
                    .map_err(|error| {
                        error.context(format!("writing page `{path}` of project `{project}`"))
                    })?;
                // this process holds the projects' lock and saw the page as read, so another
                // wrote it
                if let Written::Refused(refusal) = written {
                    anyhow::bail!(
                        "page `{path}` of project `{project}` changed under this edit \
                         ({refusal}): another process wrote it"
                    );
                }
                Some(version)
            }
            PageEdit::Remove { .. } => {
                self.backend
                    .delete_pages(&key, vec![path.clone()])
                    .await
                    .map_err(|error| {
                        error.context(format!("removing page `{path}` of project `{project}`"))
                    })?;
                // and its sections' ties (C187)
                self.drop_page_ties(project, "", &path).await?;
                None
            }
        };
        // 6. kept in its history, unless it was written again as it was, a promotion naming where
        // it came from either way (C174)
        let edits: Vec<Edited> = edited.into_iter().chain(promoted).collect();
        if !edits.is_empty() {
            let pending = history::Pending {
                subject: history::project_page_subject(&path),
                version,
                edits,
                went_done: false,
            };
            self.keep_edits(project, author, false, vec![pending]).await;
        }
        // every lock let go of only once it is written
        drop(writes);
        Ok(PageEdited::Applied { version })
    }

    /// Deletes every page a project keeps of its own, as removing the project does
    ///
    /// The caller holds the projects' lock and has deleted the pages' histories.
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    #[instrument(name = "Store::drop_project_pages", skip_all, err(Debug))]
    pub(super) async fn drop_project_pages(&self, project: &str) -> anyhow::Result<()> {
        // the paths its partition holds, deleted a bundle at a time
        let key = project_pages_key(project);
        let mut paths: Vec<String> = self
            .project_page_rows(project, None)
            .await?
            .into_iter()
            .map(|row| row.path)
            .collect();
        while !paths.is_empty() {
            let rest = paths.split_off(paths.len().min(super::BUNDLE_ROWS));
            self.backend
                .delete_pages(&key, std::mem::replace(&mut paths, rest))
                .await?;
        }
        Ok(())
    }
}
