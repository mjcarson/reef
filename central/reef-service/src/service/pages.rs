//! The service's project pages: the pages a project keeps of its own, which every plan of it reads
//! under its own pages and over its repo's files (C169)
//!
//! - **Kept by a registered project.** A read or an edit of a project that isn't registered is
//!   refused as not found.
//! - **Each edit is judged from every plan of the project**, each plan's docs read at the branch
//!   it follows, as a plan's own page's edit is, so taking out a page or a heading any plan's node,
//!   page or note links is refused with that plan's problems. The page's own links to notes are
//!   judged against the project's notes.
//! - **Each edit is a change**, [`Change::PagesPut`], to each plan of the project, so a reader of
//!   a plan's docs reads them again.

use reef_api::{Author, Change, HistoryPage, HistoryQuery, PageEdit, PageEdited, PutPage};
use tracing::instrument;

use super::knowledge::Touched;
use super::{Service, added_at};
use crate::backend::Backend;
use crate::store::{Proposal, StoredPage};

impl<B: Backend> Service<B> {
    /// Lists a project's own pages, by path
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    #[instrument(name = "Service::project_pages", skip_all, err(Debug))]
    pub async fn project_pages(&self, project: &str) -> anyhow::Result<Vec<StoredPage>> {
        // refused if the project isn't registered
        self.project_named(project).await?;
        self.store.project_pages(project).await
    }

    /// Gets one of a project's own pages, or `None` if it keeps none at that path
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    /// * `path` - The page's path
    #[instrument(name = "Service::project_page", skip_all, err(Debug))]
    pub async fn project_page(
        &self,
        project: &str,
        path: &str,
    ) -> anyhow::Result<Option<StoredPage>> {
        // refused if the project isn't registered
        self.project_named(project).await?;
        self.store.project_page(project, path).await
    }

    /// Writes or takes out one of a project's own pages, unless it is stale or would add a
    /// problem to the project or to any plan of it
    ///
    /// A put names the version its writer read, or `None` for a new page, and a removal the
    /// version its writer read. A stale page is refused as [`PageEdited::Stale`], and an edit that
    /// would add a problem, such as taking out a page or a heading a plan's node links to, as
    /// [`PageEdited::Refused`] with check's messages, each led by the plan it was found in.
    /// Either writes nothing.
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    /// * `edit` - The page to write or take out, with the version its writer read
    /// * `author` - Who edits it, from the caller's token
    #[instrument(name = "Service::edit_project_page", skip_all, err(Debug))]
    pub async fn edit_project_page(
        &self,
        project: &str,
        edit: PageEdit,
        author: &Author,
    ) -> anyhow::Result<PageEdited> {
        // each plan's docs are its pages over the project's pages and repo, at its own branch
        let registered = self.project_named(project).await?;
        let sections = self.sections.clone();
        let judge =
            move |proposal: Proposal| added_at(registered.clone(), sections.clone(), proposal);
        let path = edit.path().to_string();
        // judged under every plan's write lock, against each plan the edit lands beside
        let edited = self
            .store
            .edit_project_page_checked(project, edit, author, judge)
            .await?;
        // bring the project's index up to date with the page, then tell each plan of the
        // project of the page written, at its new version, or taken out
        if let PageEdited::Applied { version } = &edited {
            self.touched(Touched::ProjectPage {
                project,
                path: &path,
            })
            .await;
            let (pages, removed) = match version {
                Some(version) => (
                    vec![PutPage {
                        path: path.clone(),
                        version: *version,
                    }],
                    Vec::new(),
                ),
                None => (Vec::new(), vec![path.clone()]),
            };
            for plan in self.store.plans(project).await? {
                self.publish(Change::PagesPut {
                    plan: plan.name,
                    pages: pages.clone(),
                    removed: removed.clone(),
                });
            }
        }
        Ok(edited)
    }

    /// Reads a page of a project's own page's history, newest first, a page removed included
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    /// * `path` - The page's path
    /// * `query` - Which page of its history to read
    #[instrument(name = "Service::project_page_history", skip_all, err(Debug))]
    pub async fn project_page_history(
        &self,
        project: &str,
        path: &str,
        query: &HistoryQuery,
    ) -> anyhow::Result<HistoryPage> {
        // refused if the project isn't registered
        self.project_named(project).await?;
        self.store.project_page_history(project, path, query).await
    }
}
