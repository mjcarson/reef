//! The service's notes: the facts a plan keeps beside its work (C167)
//!
//! - **Kept in a listed plan.** A read or an edit of a plan that isn't listed, or of a project
//!   that isn't registered, is refused as not found.
//! - **Each edit is checked against the whole plan**, its docs read at the branch the plan
//!   follows, as a page's edit is, so a note linking a node, page or note the plan lacks is
//!   refused with check's messages.
//! - **Each edit is a change**, [`Change::NotesChanged`], to the note's plan, so a reader of the
//!   plan's notes reads them again.

use reef_api::{Author, Change, HistoryPage, HistoryQuery, NoteEdit, NoteEdited, StoredNote};
use reef_model::PlanName;
use tracing::instrument;

use super::{Service, added_at};
use crate::backend::Backend;

impl<B: Backend> Service<B> {
    /// Lists a plan's notes, by name
    ///
    /// # Arguments
    ///
    /// * `plan` - The plan's full name
    #[instrument(name = "Service::notes", skip_all, err(Debug))]
    pub async fn notes(&self, plan: &PlanName) -> anyhow::Result<Vec<StoredNote>> {
        // refused if the project isn't registered, or its plan isn't listed
        self.listed(plan).await?;
        self.store.notes(plan).await
    }

    /// Reads one of a plan's notes, or `None` if it has none of that name
    ///
    /// # Arguments
    ///
    /// * `plan` - The plan's full name
    /// * `name` - The note's name
    #[instrument(name = "Service::note", skip_all, err(Debug))]
    pub async fn note(&self, plan: &PlanName, name: &str) -> anyhow::Result<Option<StoredNote>> {
        // refused if the project isn't registered, or its plan isn't listed
        self.listed(plan).await?;
        self.store.note(plan, name).await
    }

    /// Puts a note or takes one out, if it is as its writer read it and the plan gains no
    /// problem from it
    ///
    /// A put names the version its writer read, or `None` for a new note, and a removal the
    /// version its writer read. A stale note is refused as [`NoteEdited::Stale`], and an edit
    /// that would add a problem to the plan, such as a link to a node it lacks or taking out a
    /// note a node links, as [`NoteEdited::Refused`] with check's messages. Either writes
    /// nothing.
    ///
    /// # Arguments
    ///
    /// * `plan` - The plan's full name
    /// * `edit` - The note to put or take out, with the version its writer read
    /// * `author` - Who edits it, from the caller's token
    #[instrument(name = "Service::edit_note", skip_all, err(Debug))]
    pub async fn edit_note(
        &self,
        plan: &PlanName,
        edit: NoteEdit,
        author: &Author,
    ) -> anyhow::Result<NoteEdited> {
        // the plan's docs are its pages over its project's repo, at the branch it follows
        let project = self.project_named(&plan.project).await?;
        let sections = self.sections.clone();
        let name = edit.name().to_string();
        // judged under the plan's write lock, against the plan the edit lands on
        let edited = self
            .store
            .edit_note_checked(plan, edit, author, move |proposal| {
                added_at(project, sections, proposal)
            })
            .await?;
        // tell the change stream of the note written or taken out
        if let NoteEdited::Applied { .. } = &edited {
            self.publish(Change::NotesChanged {
                plan: plan.clone(),
                name: Some(name),
            });
        }
        Ok(edited)
    }

    /// Reads a page of a note's history, newest first, a note removed included
    ///
    /// # Arguments
    ///
    /// * `plan` - The plan's full name
    /// * `name` - The note's name
    /// * `query` - Which page of its history to read
    #[instrument(name = "Service::note_history", skip_all, err(Debug))]
    pub async fn note_history(
        &self,
        plan: &PlanName,
        name: &str,
        query: &HistoryQuery,
    ) -> anyhow::Result<HistoryPage> {
        // refused if the project isn't registered, or its plan isn't listed
        self.listed(plan).await?;
        self.store.note_history(plan, name, query).await
    }
}
