//! The service's notes: the facts a plan keeps beside its work (C167), and those its project
//! keeps for every plan of it, or a user for themselves alone (C168)
//!
//! - **Kept in a listed plan, a registered project, or by whoever signed in.** A read or an edit
//!   of a plan that isn't listed, or of a project that isn't registered, is refused as not found.
//!   A user's own notes are only ever the caller's, so there is no name to give wrongly, and a
//!   caller who isn't signed in has none.
//! - **A plan's read takes its own notes, its project's and the caller's,** the nearest of each
//!   name hiding the others, so no other user's own notes are ever read.
//! - **Each edit of a plan's note is checked against the whole plan**, its docs read at the
//!   branch the plan follows, as a page's edit is, so a note linking a node, page or note the
//!   plan lacks is refused with check's messages. A project's or a user's note is judged within
//!   its scope, and a project's note's removal against every plan of the project, so taking out
//!   one any plan links is refused.
//! - **A batch of edits is judged as one** (C176), so notes that link each other land together,
//!   as `reef note import` puts them.
//! - **Each edit is a change**, [`Change::NotesChanged`], to the note's plan, or to each plan of
//!   the note's project, so a reader of a plan's notes reads them again. A batch of several is
//!   one change naming no note. A user's own notes'
//!   edits are [`Change::OwnNotesChanged`], which the stream sends only to that user's own
//!   followers, since it is shared and would name them to everyone else (C173).
//! - **Each read says which notes may be stale** (C177): each repo path a note links that
//!   changed or went since it was written, judged at the commit the plan's docs are read at, or
//!   for a project's notes read alone at its own branch's. A user's own, read alone, name no repo
//!   to judge them in. A repo that can't be read flags nothing, so a read never fails on it.
//! - **Each read flags the ties whose code changed** (C188): each `code:` tie whose item changed,
//!   went or moved since the note was written, judged at the newest commit ingested on the same
//!   branch, from the store alone, so a note with no code ingested is flagged for nothing.

use reef_api::{
    Author, Change, HistoryPage, HistoryQuery, NoteEdit, NoteEdited, NotesEdited, StoredNote,
};
use reef_model::{Diagnostic, NoteSpec, PlanName};
use std::collections::BTreeMap;
use tracing::{instrument, warn};

use super::judging::TiesAt;
use super::knowledge::Touched;
use super::users::signed_in_user;
use super::{Asker, Service, added_at};
use crate::backend::Backend;
use crate::store::{Proposal, Wide};
use crate::tree::Docs;
use crate::written;

/// Whose notes wider than one plan a caller names: a project's, or their own (C168)
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WideOf<'a> {
    /// A project's notes, which every plan of it reads
    Project(&'a str),
    /// The caller's own notes, which they alone read
    Mine,
}

/// The wider scope a caller names, their own notes only once they signed in
///
/// # Arguments
///
/// * `of` - Whose notes the caller names
/// * `asker` - Who asks
/// * `doing` - What they ask to do, for the refusal
fn wide<'a>(of: WideOf<'a>, asker: Asker<'a>, doing: &str) -> anyhow::Result<Wide<'a>> {
    match of {
        WideOf::Project(project) => Ok(Wide::Project(project)),
        WideOf::Mine => Ok(Wide::User(&signed_in_user(asker, doing)?.name)),
    }
}

/// The note a change names: the one a batch of one wrote, or `None` for a batch of several,
/// which a reader reads again whole (C176)
///
/// # Arguments
///
/// * `versions` - Each note the batch wrote, by name
fn one_name(versions: &BTreeMap<String, Option<u64>>) -> Option<String> {
    match versions.len() {
        1 => versions.keys().next().cloned(),
        _ => None,
    }
}

impl<B: Backend> Service<B> {
    /// Lists the notes a plan reads, by name: its own, its project's and the caller's own, the
    /// nearest of each name hiding the others
    ///
    /// # Arguments
    ///
    /// * `plan` - The plan's full name
    /// * `asker` - Who asks, whose own notes are read beside the plan's
    #[instrument(name = "Service::notes", skip_all, err(Debug))]
    pub async fn notes(
        &self,
        plan: &PlanName,
        asker: Asker<'_>,
    ) -> anyhow::Result<Vec<StoredNote>> {
        // refused if the project isn't registered, or its plan isn't listed
        self.listed(plan).await?;
        let user = asker.user.map(|user| user.name.as_str());
        let mut notes = self.store.notes_under(plan, user).await?;
        // each flagged if its paths changed since it was written, at the plan's commit (C177),
        // or its ties' code, at the plan's newest ingested commit (C188)
        let docs = self.docs(plan).await;
        self.judge_notes(docs, &mut notes).await;
        self.flag_note_ties(TiesAt::Plan(plan), &mut notes).await;
        Ok(notes)
    }

    /// Reads the note of a name a plan reads, the nearest of its own, its project's and the
    /// caller's own, or `None` if none of them has one
    ///
    /// # Arguments
    ///
    /// * `plan` - The plan's full name
    /// * `name` - The note's name
    /// * `asker` - Who asks, whose own notes are read beside the plan's
    #[instrument(name = "Service::note", skip_all, err(Debug))]
    pub async fn note(
        &self,
        plan: &PlanName,
        name: &str,
        asker: Asker<'_>,
    ) -> anyhow::Result<Option<StoredNote>> {
        // refused if the project isn't registered, or its plan isn't listed
        self.listed(plan).await?;
        let user = asker.user.map(|user| user.name.as_str());
        let Some(note) = self.store.note_under(plan, name, user).await? else {
            return Ok(None);
        };
        // flagged if its paths changed since it was written, at the plan's commit (C177), or its
        // ties' code, at the plan's newest ingested commit (C188)
        let mut notes = [note];
        let docs = self.docs(plan).await;
        self.judge_notes(docs, &mut notes).await;
        self.flag_note_ties(TiesAt::Plan(plan), &mut notes).await;
        let [note] = notes;
        Ok(Some(note))
    }

    /// Puts a plan's own note or takes one out, if it is as its writer read it and the plan
    /// gains no problem from it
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
        // a batch of one, answered as a single edit
        let name = edit.name().to_string();
        let edited = self.edit_notes(plan, vec![edit], author).await?;
        Ok(edited.into_one(&name))
    }

    /// Puts and takes out a batch of a plan's own notes, judged against the whole plan as one
    /// change, if each is as its writer read it and the plan gains no problem from them (C176)
    ///
    /// Notes that link each other land together. A stale note refuses the whole batch as
    /// [`NotesEdited::Stale`], and a batch that would add a problem as [`NotesEdited::Refused`].
    /// Either writes nothing.
    ///
    /// # Arguments
    ///
    /// * `plan` - The plan's full name
    /// * `edits` - The notes to put or take out, each with the version its writer read
    /// * `author` - Who edits them, from the caller's token
    #[instrument(name = "Service::edit_notes", skip_all, err(Debug))]
    pub async fn edit_notes(
        &self,
        plan: &PlanName,
        edits: Vec<NoteEdit>,
        author: &Author,
    ) -> anyhow::Result<NotesEdited> {
        // the plan's docs are its pages over its project's repo, at the branch it follows
        let project = self.project_named(&plan.project).await?;
        let sections = self.sections.clone();
        // judged under the plan's write lock, against the plan the batch lands on
        let edited = self
            .store
            .edit_notes_checked(plan, edits, author, move |proposal| {
                added_at(project, sections, proposal)
            })
            .await?;
        // bring the project's index up to date with each note, then tell the change stream of
        // the notes written or taken out
        if let NotesEdited::Applied { versions } = &edited {
            for name in versions.keys() {
                self.touched(Touched::Note { plan, name }).await;
            }
            self.publish(Change::NotesChanged {
                plan: plan.clone(),
                name: one_name(versions),
            });
        }
        Ok(edited)
    }

    /// Reads a page of a plan's own note's history, newest first, a note removed included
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

    /// Lists a project's notes or the caller's own, by name (C168)
    ///
    /// # Arguments
    ///
    /// * `of` - Whose notes
    /// * `asker` - Who asks, whose own notes they are
    #[instrument(name = "Service::wide_notes", skip_all, err(Debug))]
    pub async fn wide_notes(
        &self,
        of: WideOf<'_>,
        asker: Asker<'_>,
    ) -> anyhow::Result<Vec<StoredNote>> {
        // only the user signed in has notes of their own to read
        let wide = wide(of, asker, "read your own notes")?;
        let mut notes = self.store.wide_notes(wide).await?;
        // a project's flagged at its own branch's commit (C177), and at its newest ingested
        // commit (C188)
        if let Some(docs) = self.wide_docs(of).await {
            self.judge_notes(docs, &mut notes).await;
        }
        if let WideOf::Project(project) = of {
            self.flag_note_ties(TiesAt::Project(project), &mut notes)
                .await;
        }
        Ok(notes)
    }

    /// Reads one of a project's notes or the caller's own, or `None` if there is none of that
    /// name (C168)
    ///
    /// # Arguments
    ///
    /// * `of` - Whose notes
    /// * `name` - The note's name
    /// * `asker` - Who asks, whose own notes they are
    #[instrument(name = "Service::wide_note", skip_all, err(Debug))]
    pub async fn wide_note(
        &self,
        of: WideOf<'_>,
        name: &str,
        asker: Asker<'_>,
    ) -> anyhow::Result<Option<StoredNote>> {
        // only the user signed in has notes of their own to read
        let wide = wide(of, asker, "read your own notes")?;
        let Some(note) = self.store.wide_note(wide, name).await? else {
            return Ok(None);
        };
        // a project's flagged at its own branch's commit (C177), and at its newest ingested
        // commit (C188)
        let mut notes = [note];
        if let Some(docs) = self.wide_docs(of).await {
            self.judge_notes(docs, &mut notes).await;
        }
        if let WideOf::Project(project) = of {
            self.flag_note_ties(TiesAt::Project(project), &mut notes)
                .await;
        }
        let [note] = notes;
        Ok(Some(note))
    }

    /// Where a wider scope's notes are judged from: a project's own branch, or `None` for a
    /// user's own, which name no repo (C177)
    ///
    /// # Arguments
    ///
    /// * `of` - Whose notes
    async fn wide_docs(&self, of: WideOf<'_>) -> Option<anyhow::Result<Docs>> {
        match of {
            // the project's own branch, as a plan that follows none reads it
            WideOf::Project(project) => Some(
                self.project_named(project)
                    .await
                    .and_then(|project| Docs::of(&project, None)),
            ),
            WideOf::Mine => None,
        }
    }

    /// Flags each note whose linked repo paths changed or went since it was written, judged at
    /// the commit the docs are read at, or flags none where they can't be read (C177)
    ///
    /// # Arguments
    ///
    /// * `docs` - Where the plan's docs are read from, or why that isn't known
    /// * `notes` - The notes, each given what it is judged to have
    #[instrument(name = "Service::judge_notes", skip_all)]
    pub(crate) async fn judge_notes(&self, docs: anyhow::Result<Docs>, notes: &mut [StoredNote]) {
        // nothing to judge without a stamped note linking a repo path
        if !notes.iter().any(|stored| written::judges(&stored.note)) {
            return;
        }
        // a branch not fetched yet, or a project gone, flags nothing
        let docs = match docs {
            Ok(docs) => docs,
            Err(error) => {
                warn!(error = %error, "the notes' repo isn't known, so none is judged");
                return;
            }
        };
        // each note's links and stamp alone, judged off the async threads
        let specs: Vec<NoteSpec> = notes
            .iter()
            .map(|stored| NoteSpec {
                name: stored.note.name.clone(),
                links: stored.note.links.clone(),
                written: stored.note.written.clone(),
                ..NoteSpec::default()
            })
            .collect();
        let judged = tokio::task::spawn_blocking(move || written::judge(&docs, &specs)).await;
        match judged {
            Ok(Ok(judged)) => {
                for (stored, stale) in notes.iter_mut().zip(judged) {
                    stored.stale = stale;
                }
            }
            Ok(Err(error)) => warn!(error = %error, "the notes' repo can't be read to judge them"),
            Err(error) => warn!(error = %error, "judging the notes stopped short"),
        }
    }

    /// Puts one of a project's notes or the caller's own, or takes one out, if it is as its
    /// writer read it and no check finds a problem it would add (C168)
    ///
    /// Its notes are judged within their scope, and a project's note's removal against every
    /// plan of the project, its docs read at the branch each plan follows, so taking out a note
    /// any plan's node, page or note links is refused with that plan's problems.
    ///
    /// # Arguments
    ///
    /// * `of` - Whose notes
    /// * `edit` - The note to put or take out, with the version its writer read
    /// * `asker` - Who edits it, whose own notes they are
    #[instrument(name = "Service::edit_wide_note", skip_all, err(Debug))]
    pub async fn edit_wide_note(
        &self,
        of: WideOf<'_>,
        edit: NoteEdit,
        asker: Asker<'_>,
    ) -> anyhow::Result<NoteEdited> {
        // a batch of one, answered as a single edit
        let name = edit.name().to_string();
        let edited = self.edit_wide_notes(of, vec![edit], asker).await?;
        Ok(edited.into_one(&name))
    }

    /// Puts and takes out a batch of a project's notes or the caller's own, judged within their
    /// scope as one change, if each is as its writer read it and no check finds a problem they
    /// would add (C176)
    ///
    /// Notes that link each other land together, and the batch's removals are judged against
    /// every plan of the project, as one note's removal is.
    ///
    /// # Arguments
    ///
    /// * `of` - Whose notes
    /// * `edits` - The notes to put or take out, each with the version its writer read
    /// * `asker` - Who edits them, whose own notes they are
    #[instrument(name = "Service::edit_wide_notes", skip_all, err(Debug))]
    pub async fn edit_wide_notes(
        &self,
        of: WideOf<'_>,
        edits: Vec<NoteEdit>,
        asker: Asker<'_>,
    ) -> anyhow::Result<NotesEdited> {
        // only the user signed in keeps notes of their own
        let wide = wide(of, asker, "keep notes of your own")?;
        let author = asker.author();
        let edited = match wide {
            // each plan's docs are its pages over the project's repo, at the branch it follows
            Wide::Project(project) => {
                let project = self.project_named(project).await?;
                let sections = self.sections.clone();
                let judge =
                    move |proposal: Proposal| added_at(project.clone(), sections.clone(), proposal);
                self.store
                    .edit_wide_notes_checked(wide, edits, &author, judge)
                    .await?
            }
            // while a user's own notes are judged within their scope alone
            Wide::User(_) => {
                let judge = |_: Proposal| async { anyhow::Ok(Vec::<Diagnostic>::new()) };
                self.store
                    .edit_wide_notes_checked(wide, edits, &author, judge)
                    .await?
            }
        };
        let NotesEdited::Applied { versions } = &edited else {
            return Ok(edited);
        };
        // bring the indexes holding each note up to date: its project's, or every project's for
        // a user's own
        for name in versions.keys() {
            let touched = match wide {
                Wide::Project(project) => Touched::ProjectNote { project, name },
                Wide::User(user) => Touched::UserNote { user, name },
            };
            self.touched(touched).await;
        }
        // tell each plan of a project that its notes changed, and a user alone of their own
        let name = one_name(versions);
        match wide {
            Wide::Project(project) => {
                for plan in self.store.plans(project).await? {
                    self.publish(Change::NotesChanged {
                        plan: plan.name,
                        name: name.clone(),
                    });
                }
            }
            Wide::User(user) => {
                self.publish(Change::OwnNotesChanged {
                    user: user.to_string(),
                    name,
                });
            }
        }
        Ok(edited)
    }

    /// Reads a page of one of a project's notes' or the caller's own notes' history, newest
    /// first, a note removed included (C168)
    ///
    /// # Arguments
    ///
    /// * `of` - Whose notes
    /// * `name` - The note's name
    /// * `query` - Which page of its history to read
    /// * `asker` - Who asks, whose own notes they are
    #[instrument(name = "Service::wide_note_history", skip_all, err(Debug))]
    pub async fn wide_note_history(
        &self,
        of: WideOf<'_>,
        name: &str,
        query: &HistoryQuery,
        asker: Asker<'_>,
    ) -> anyhow::Result<HistoryPage> {
        // only the user signed in has notes of their own, and only a project registered
        let wide = wide(of, asker, "read your own notes")?;
        if let Wide::Project(project) = wide {
            self.project_named(project).await?;
        }
        self.store.wide_note_history(wide, name, query).await
    }
}
