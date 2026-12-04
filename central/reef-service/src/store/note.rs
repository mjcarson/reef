//! Notes: a row a note in its scope's partition, by name: a plan's, its project's for every plan
//! of it, or a user's own (C167, C168)
//!
//! - **A row a note, in its scope's partition,** keyed as a [`NoteHome`] says, so a scope's notes
//!   are read as one partition. A plan's are in its own partition. A project's are under
//!   [`EVERY_PLAN`], which no plan's name can be. A user's own are under [`SERVER_PROJECT`], which
//!   no project's name can be, with their name in the plan's place. The note is one JSON field,
//!   its body with it, as a node's spec is, so a key a note gains later changes no table.
//! - **A plan reads its own, its project's and its reader's,** and the nearest scope wins a name:
//!   a plan's note hides its project's of the same name, and the project's hides the reader's.
//! - **A plan's note's edit takes the plan's write lock and is checked against the whole plan.**
//!   A note's links are judged against the plan's nodes, pages and notes and its project's
//!   notes, and a node's or a page's links to notes against them too, so a write to any of them
//!   is judged with the notes as they stand under the same lock. An edit that would add a
//!   problem writes nothing.
//! - **A wider note outlives every plan,** so only its links to notes are judged, within its own
//!   scope. A project's note's put holds the projects' lock, and its removal every plan's write
//!   lock too, judged against each plan as it stands, so taking out a note any plan links is
//!   refused. A user's note's edit holds the users' lock, and is refused for a user who is gone.
//! - **A whole plan's write replaces its notes** when it carries them, as an import does, so
//!   notes that link each other, or link nodes the same write adds, land in one judged write.
//! - **A batch of edits is judged as one** (C176): the scope's notes as the whole batch would
//!   leave them, so notes that link each other land together, then each written in turn, as
//!   `reef note import` puts Claude Code's memories.
//! - **Each write is kept in its note's history**, under `note/<plan>/<name>` in its home's
//!   project, and in its home's activity, as a page's edit is.

use reef_api::{
    Author, Edited, ItemOf, NoteEdit, NoteEdited, NoteScope, NotesEdited, PageWrite, Refusal,
    StoredNote,
};
use reef_model::{Diagnostic, NoteSpec, NoteWritten, PlanName, check_note_name};
use reef_render::notes::{project_page_problems, scope_note_problems};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::future::Future;
use tracing::instrument;

use super::{
    NodeWrite, NotRegistered, Proposal, Store, Unkeepable, history, listed_order, records,
};
use crate::backend::{Backend, Expect, Written};
use crate::schema::{EVERY_PLAN, NoteRow, SERVER_PROJECT};
use reef_render::KnownAttachments;

/// The most bytes one note may hold, its keys and its body together
pub const NOTE_MAX_BYTES: usize = 1 << 20;

/// The most bytes a plan's notes may hold together, so they are read as one partition, which
/// must fit in one of shoal's frames (64 MiB by default); a project's and a user's hold as many
pub const PLAN_NOTES_MAX_BYTES: usize = 16 << 20;

/// Where a scope's notes are kept: the partition of their rows, the project their histories are
/// kept under, and the plan their activity is kept as (C168)
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NoteHome {
    /// The plan's or the project's name, or [`SERVER_PROJECT`] for a user's own
    pub project: String,
    /// The plan's name, [`EVERY_PLAN`] for a project's, or the user's name for their own
    pub plan: String,
}

impl NoteHome {
    /// Where a plan's notes are kept: its own partition
    ///
    /// # Arguments
    ///
    /// * `plan` - The plan's full name
    pub fn of_plan(plan: &PlanName) -> NoteHome {
        NoteHome {
            project: plan.project.clone(),
            plan: plan.plan.clone(),
        }
    }

    /// Where a project's notes are kept: under [`EVERY_PLAN`], which no plan's name can be
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    pub fn of_project(project: &str) -> NoteHome {
        NoteHome {
            project: project.to_string(),
            plan: EVERY_PLAN.to_string(),
        }
    }

    /// Where a user's own notes are kept: under [`SERVER_PROJECT`], which no project's name can
    /// be, with their name in the plan's place
    ///
    /// # Arguments
    ///
    /// * `user` - The user's name
    pub fn of_user(user: &str) -> NoteHome {
        NoteHome {
            project: SERVER_PROJECT.to_string(),
            plan: user.to_string(),
        }
    }

    /// The key its activity is kept under, as a plan's is
    ///
    /// Only a plan's home is a listed plan's name. A project's and a user's are never listed, so
    /// this is built as the key it is and not checked as a plan's name.
    pub(super) fn activity_key(&self) -> PlanName {
        PlanName {
            project: self.project.clone(),
            plan: self.plan.clone(),
        }
    }
}

impl std::fmt::Display for NoteHome {
    /// Names whose notes these are: `` `reef/central` ``, `` project `reef` `` or `` user `ada` ``
    ///
    /// # Arguments
    ///
    /// * `f` - The formatter to write to
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if self.project == SERVER_PROJECT {
            write!(f, "user `{}`", self.plan)
        } else if self.plan == EVERY_PLAN {
            write!(f, "project `{}`", self.project)
        } else {
            write!(f, "`{}/{}`", self.project, self.plan)
        }
    }
}

/// A scope wider than one plan, whose notes outlive every plan (C168)
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Wide<'a> {
    /// A project's notes, which every plan of it reads
    Project(&'a str),
    /// A user's own notes, which they alone read, under every plan of every project
    User(&'a str),
}

impl Wide<'_> {
    /// Where its notes are kept
    pub fn home(&self) -> NoteHome {
        match self {
            Wide::Project(project) => NoteHome::of_project(project),
            Wide::User(user) => NoteHome::of_user(user),
        }
    }

    /// The scope its notes are read as
    pub fn scope(&self) -> NoteScope {
        match self {
            Wide::Project(_) => NoteScope::Project,
            Wide::User(_) => NoteScope::Mine,
        }
    }

    /// Whose its notes are, as a problem says it
    fn kept(&self) -> &'static str {
        match self {
            Wide::Project(_) => "the project",
            Wide::User(_) => "yours",
        }
    }
}

/// The bytes a note holds, as its row keeps it
///
/// # Arguments
///
/// * `note` - The note
fn note_bytes(note: &NoteSpec) -> usize {
    // its keys and body, as its row's JSON holds them
    note.name.len()
        + note.note_type.len()
        + note.description.len()
        + note.links.iter().map(String::len).sum::<usize>()
        + note.body.len()
        + note.written.as_ref().map_or(0, written_bytes)
}

/// The bytes what a note was written against holds: its commit, and each path and its object
///
/// # Arguments
///
/// * `written` - What the note was written against
fn written_bytes(written: &NoteWritten) -> usize {
    // the commit, then each path with the object it named, if it named one
    written.commit.len()
        + written
            .paths
            .iter()
            .map(|(path, object)| path.len() + object.as_ref().map_or(0, String::len))
            .sum::<usize>()
}

/// Refuses a note the store can't keep: a name that isn't kebab-case, or more than a note holds
///
/// # Arguments
///
/// * `note` - The note to keep
pub fn check_note(note: &NoteSpec) -> anyhow::Result<()> {
    // a name that is one segment of a path and a URL
    check_note_name(&note.name)?;
    // and no more than a note holds
    let bytes = note_bytes(note);
    if bytes > NOTE_MAX_BYTES {
        let message = format!(
            "note `{}` holds {bytes} bytes, more than the {NOTE_MAX_BYTES} a note keeps",
            note.name
        );
        return Err(Unkeepable(message).into());
    }
    Ok(())
}

/// Refuses a scope's notes the store can't keep together: any it can't keep, or more than a
/// scope's notes hold
///
/// A name written twice is left to the check, which says so as a problem.
///
/// # Arguments
///
/// * `notes` - Every note of the scope
pub(super) fn check_notes(notes: &[NoteSpec]) -> anyhow::Result<()> {
    // each note one the store can keep
    for note in notes {
        check_note(note)?;
    }
    // and all of them fit in one read
    let bytes: usize = notes.iter().map(note_bytes).sum();
    if bytes > PLAN_NOTES_MAX_BYTES {
        let message = format!(
            "the notes hold {bytes} bytes, more than the {PLAN_NOTES_MAX_BYTES} a plan, a \
             project or a user keeps"
        );
        return Err(Unkeepable(message).into());
    }
    Ok(())
}

/// How a note differs from what its editor read, or `None` if it is as they read it
///
/// # Arguments
///
/// * `edit` - The edit, naming the version its writer read
/// * `stored` - The version the note is stored at, or `None` if there is none
fn staleness(edit: &NoteEdit, stored: Option<u64>) -> Option<Refusal> {
    // the version its writer read, or none for a put of a new note
    let read = match edit {
        NoteEdit::Put { read, .. } => *read,
        NoteEdit::Remove { read, .. } => Some(*read),
        // a fork is the plan's own note, new to it
        NoteEdit::Fork { .. } => None,
    };
    match (stored, read) {
        (None, None) => None,
        (Some(stored), Some(read)) if stored == read => None,
        (Some(_), None) => Some(Refusal::Exists),
        (None, Some(_)) => Some(Refusal::Missing),
        (Some(_), Some(_)) => Some(Refusal::Moved),
    }
}

/// A scope's notes as an edit would leave them, by name: the note put in its place, or taken out
///
/// # Arguments
///
/// * `before` - The scope's notes as they stand
/// * `edit` - The edit
fn notes_after(before: &[NoteSpec], edit: &NoteEdit) -> Vec<NoteSpec> {
    // every other note as it stands
    let mut after: Vec<NoteSpec> = before
        .iter()
        .filter(|note| note.name != edit.name())
        .cloned()
        .collect();
    // and the note put, in name order
    if let NoteEdit::Put { note, .. } | NoteEdit::Fork { note, .. } = edit {
        after.push(note.clone());
        after.sort_by(|a, b| a.name.cmp(&b.name));
    }
    after
}

/// The problems `after` has that `before` hadn't, compared as check prints them and counted
///
/// # Arguments
///
/// * `before` - The problems found before a write
/// * `after` - The problems found after it
pub(super) fn added_problems(before: &[Diagnostic], after: Vec<Diagnostic>) -> Vec<Diagnostic> {
    // each problem found before, as many times as it was found
    let mut stood: HashMap<String, usize> = HashMap::new();
    for problem in before {
        *stood.entry(problem.to_string()).or_default() += 1;
    }
    // and each found after past those
    after
        .into_iter()
        .filter(|problem| match stood.get_mut(&problem.to_string()) {
            Some(count) if *count > 0 => {
                *count -= 1;
                false
            }
            _ => true,
        })
        .collect()
}

/// A plan's problem as a wider note's removal or a project page's edit says it: led by the plan
/// unless it names it
///
/// # Arguments
///
/// * `plan` - The plan it was found in
/// * `problem` - The problem
pub(super) fn in_plan(plan: &PlanName, problem: Diagnostic) -> Diagnostic {
    // a node's problem names it by its full name, its plan with it
    if problem.source.starts_with(&format!("{plan}/")) {
        return problem;
    }
    Diagnostic {
        source: format!("{plan}: {}", problem.source),
        ..problem
    }
}

impl<B: Backend> Store<B> {
    /// Lists a plan's own notes, by name
    ///
    /// # Arguments
    ///
    /// * `plan` - The plan's full name
    #[instrument(name = "Store::notes", skip_all, fields(plan = %plan), err(Debug))]
    pub async fn notes(&self, plan: &PlanName) -> anyhow::Result<Vec<StoredNote>> {
        // never while a write of the plan is under way, and only of a plan that is listed
        let _read = self.reading(plan).await;
        self.plan_row(plan).await?;
        let rows = self.note_rows(&NoteHome::of_plan(plan), None).await?;
        rows.iter()
            .map(|row| note_of(row, NoteScope::Plan))
            .collect()
    }

    /// Reads one of a plan's own notes, or `None` if it has none of that name
    ///
    /// # Arguments
    ///
    /// * `plan` - The plan's full name
    /// * `name` - The note's name
    #[instrument(name = "Store::note", skip_all, fields(plan = %plan, name), err(Debug))]
    pub async fn note(&self, plan: &PlanName, name: &str) -> anyhow::Result<Option<StoredNote>> {
        // never while a write of the plan is under way, and only of a plan that is listed
        let _read = self.reading(plan).await;
        self.plan_row(plan).await?;
        let rows = self.note_rows(&NoteHome::of_plan(plan), Some(name)).await?;
        rows.first()
            .map(|row| note_of(row, NoteScope::Plan))
            .transpose()
    }

    /// Lists the notes a plan reads, by name: its own, its project's and its reader's, the
    /// nearest of each name hiding the others (C168)
    ///
    /// # Arguments
    ///
    /// * `plan` - The plan's full name
    /// * `user` - The reader, whose own notes it reads too, or `None` for no one signed in
    #[instrument(name = "Store::notes_under", skip_all, fields(plan = %plan), err(Debug))]
    pub async fn notes_under(
        &self,
        plan: &PlanName,
        user: Option<&str>,
    ) -> anyhow::Result<Vec<StoredNote>> {
        // never while a write of the plan is under way, and only of a plan that is listed
        let _read = self.reading(plan).await;
        self.plan_row(plan).await?;
        // each scope's notes, nearest first, the first of each name kept
        let mut seen: BTreeMap<String, StoredNote> = BTreeMap::new();
        for (home, scope) in homes_under(plan, user) {
            for row in self.note_rows(&home, None).await? {
                if !seen.contains_key(&row.name) {
                    seen.insert(row.name.clone(), note_of(&row, scope)?);
                }
            }
        }
        Ok(seen.into_values().collect())
    }

    /// Reads the note of a name a plan reads, the nearest of its own, its project's and its
    /// reader's, or `None` if none of them has one (C168)
    ///
    /// # Arguments
    ///
    /// * `plan` - The plan's full name
    /// * `name` - The note's name
    /// * `user` - The reader, whose own notes it reads too, or `None` for no one signed in
    #[instrument(name = "Store::note_under", skip_all, fields(plan = %plan, name), err(Debug))]
    pub async fn note_under(
        &self,
        plan: &PlanName,
        name: &str,
        user: Option<&str>,
    ) -> anyhow::Result<Option<StoredNote>> {
        // never while a write of the plan is under way, and only of a plan that is listed
        let _read = self.reading(plan).await;
        self.plan_row(plan).await?;
        // the nearest scope that has one
        for (home, scope) in homes_under(plan, user) {
            if let Some(row) = self.note_rows(&home, Some(name)).await?.first() {
                return note_of(row, scope).map(Some);
            }
        }
        Ok(None)
    }

    /// Lists a project's or a user's own notes, by name (C168)
    ///
    /// # Arguments
    ///
    /// * `wide` - Whose notes
    #[instrument(name = "Store::wide_notes", skip_all, fields(wide = ?wide), err(Debug))]
    pub async fn wide_notes(&self, wide: Wide<'_>) -> anyhow::Result<Vec<StoredNote>> {
        // only of a project that is registered
        self.wide_known(wide).await?;
        let rows = self.note_rows(&wide.home(), None).await?;
        rows.iter().map(|row| note_of(row, wide.scope())).collect()
    }

    /// Reads one of a project's or a user's own notes, or `None` if there is none of that name
    /// (C168)
    ///
    /// # Arguments
    ///
    /// * `wide` - Whose notes
    /// * `name` - The note's name
    #[instrument(name = "Store::wide_note", skip_all, fields(wide = ?wide, name), err(Debug))]
    pub async fn wide_note(
        &self,
        wide: Wide<'_>,
        name: &str,
    ) -> anyhow::Result<Option<StoredNote>> {
        // only of a project that is registered
        self.wide_known(wide).await?;
        let rows = self.note_rows(&wide.home(), Some(name)).await?;
        rows.first()
            .map(|row| note_of(row, wide.scope()))
            .transpose()
    }

    /// Refuses a project that isn't registered as [`NotRegistered`]; a user's own notes are read
    /// for whoever signed in
    ///
    /// # Arguments
    ///
    /// * `wide` - Whose notes
    async fn wide_known(&self, wide: Wide<'_>) -> anyhow::Result<()> {
        if let Wide::Project(project) = wide
            && self.project(project).await?.is_none()
        {
            return Err(NotRegistered(project.to_string()).into());
        }
        Ok(())
    }

    /// Puts a plan's note or takes one out, if it is as its writer read it and a check finds no
    /// problem the edit would add
    ///
    /// A batch of one, as [`Store::edit_notes_checked`] judges and writes it, answered as a single
    /// edit.
    ///
    /// The check runs under the plan's write lock, so it must not read or write this plan
    /// through the store, or it waits forever.
    ///
    /// # Arguments
    ///
    /// * `plan` - The plan's full name
    /// * `edit` - The note to put, with the version its writer read, or the one to take out
    /// * `author` - Who edits it
    /// * `check` - Finds the problems the edit would add, or none
    #[instrument(name = "Store::edit_note_checked", skip_all, fields(plan = %plan), err(Debug))]
    pub async fn edit_note_checked<F, Fut>(
        &self,
        plan: &PlanName,
        edit: NoteEdit,
        author: &Author,
        check: F,
    ) -> anyhow::Result<NoteEdited>
    where
        F: FnOnce(Proposal) -> Fut + Send,
        Fut: Future<Output = anyhow::Result<Vec<Diagnostic>>> + Send,
    {
        // the one note's name, which its answer is told by
        let name = edit.name().to_string();
        let edited = self
            .edit_notes_checked(plan, vec![edit], author, check)
            .await?;
        Ok(edited.into_one(&name))
    }

    /// Puts and takes out a batch of a plan's notes, if each is as its writer read it and a check
    /// finds no problem the batch would add (C176)
    ///
    /// Under the plan's write lock, this reads the plan's nodes, pages and notes and its
    /// project's notes' names, refuses the batch if any note is other than its writer read it,
    /// and hands `check` the plan with its notes as they stand and as the whole batch would leave
    /// them, so notes that link each other land together. A check that finds problems refuses
    /// the batch, so nothing is written. Each edit is then written in the batch's order and kept
    /// in its note's history. A batch killed partway leaves the notes it wrote, and running it
    /// again, each note read again, writes the rest.
    ///
    /// The check runs under the plan's write lock, so it must not read or write this plan
    /// through the store, or it waits forever.
    ///
    /// # Arguments
    ///
    /// * `plan` - The plan's full name
    /// * `edits` - The notes to put, each with the version its writer read, or to take out
    /// * `author` - Who edits them
    /// * `check` - Finds the problems the batch would add, or none
    #[instrument(name = "Store::edit_notes_checked", skip_all, fields(plan = %plan), err(Debug))]
    pub async fn edit_notes_checked<F, Fut>(
        &self,
        plan: &PlanName,
        edits: Vec<NoteEdit>,
        author: &Author,
        check: F,
    ) -> anyhow::Result<NotesEdited>
    where
        F: FnOnce(Proposal) -> Fut + Send,
        Fut: Future<Output = anyhow::Result<Vec<Diagnostic>>> + Send,
    {
        // each note must be one the store can keep, named once
        check_batch(&edits)?;
        // a fork is flagged to promote, whatever its writer wrote (C174)
        let edits: Vec<NoteEdit> = edits
            .into_iter()
            .map(|edit| match edit {
                NoteEdit::Fork { mut note, from } => {
                    note.promote = true;
                    NoteEdit::Fork { note, from }
                }
                edit => edit,
            })
            .collect();
        // one write to this plan at a time, so the check judges the plan the batch lands on
        let _write = self.writing(plan).await;
        let row = self.plan_row(plan).await?;
        // 1. prune whatever a killed write left
        let (row, _) = self.recover(plan, row).await?;
        // 2. the plan as it stands: its nodes in written order, its pages and its notes
        let mut current = self.revision(plan, row.current, None).await?;
        listed_order(&mut current);
        let pages = self.page_revision(plan, row.pages_current, None).await?;
        let home = NoteHome::of_plan(plan);
        let rows = self.note_rows(&home, None).await?;
        let before = specs_of(&rows)?;
        // 3. each note must be as its writer read it, before anything is judged
        for edit in &edits {
            let name = edit.name();
            let stored = rows.iter().find(|row| row.name == name);
            if let Some(refusal) = staleness(edit, stored.map(|row| row.version)) {
                let name = name.to_string();
                return Ok(NotesEdited::Stale { name, refusal });
            }
            // and a fork's project's note as its writer read it, else it forks what they never
            // saw
            if let NoteEdit::Fork { from, .. } = edit {
                let project = NoteHome::of_project(&plan.project);
                let theirs = self.note_rows(&project, Some(name)).await?;
                let refusal = match theirs.first() {
                    None => Some(Refusal::Missing),
                    Some(row) if row.version != *from => Some(Refusal::Moved),
                    Some(_) => None,
                };
                if let Some(refusal) = refusal {
                    let name = name.to_string();
                    return Ok(NotesEdited::Stale { name, refusal });
                }
            }
        }
        // 4. the notes as the whole batch would leave them, each note put in its place or taken
        // out
        let after = edits
            .iter()
            .fold(before.clone(), |notes, edit| notes_after(&notes, edit));
        check_notes(&after)?;
        // judged over the plan's nodes and pages as they stand, and nothing written if it adds
        // a problem
        let nodes = records(plan, current.into_iter().map(NodeWrite::from).collect())?;
        let proposal = Proposal {
            before: nodes.clone(),
            after: nodes,
            pages: pages.into_iter().map(PageWrite::from).collect(),
            pages_after: None,
            // read the branch it follows and the docs it names under this same lock, so the check
            // judges the plan where the write lands
            branch: self.plan_branch(plan).await?,
            docs: self.plan_docs(plan).await?,
            // a note's edit leaves every node's text as it was
            attachments: KnownAttachments::new(),
            notes: before.clone(),
            notes_after: Some(after),
            // and its project's notes, which its links may name too (C168)
            project_notes: self.project_note_names(&plan.project).await?,
            project_notes_after: None,
            // and its project's pages, under its own, whose headings its links may name (C169)
            project_pages: self.project_page_writes(&plan.project).await?,
            project_pages_after: None,
        };
        let problems = check(proposal).await?;
        if !problems.is_empty() {
            return Ok(NotesEdited::Refused(problems));
        }
        // 5 and 6. each written in the batch's order, and kept in its history
        let mut versions = BTreeMap::new();
        for edit in edits {
            let name = edit.name().to_string();
            let stored = rows.iter().find(|row| row.name == name).cloned();
            let fork = match &edit {
                NoteEdit::Fork { from, .. } => Some(*from),
                _ => None,
            };
            let removing = matches!(edit, NoteEdit::Remove { .. });
            let edited = self
                .land_note(&home, edit, stored, &before, author, None)
                .await?;
            // 7. a fork keeps the version it was forked from, and a note taken out drops what its
            // promotion kept, so one of its name added later is new (C174)
            let key = ItemOf::Note(&name).link();
            if let Some(from) = fork {
                self.keep_fork(plan, &key, from, false).await?;
            } else if removing {
                self.drop_item(plan, &key).await?;
            }
            // the version it was written at, which the answer names
            if let NoteEdited::Applied { version } = edited {
                versions.insert(name, version);
            }
        }
        Ok(NotesEdited::Applied { versions })
    }

    /// Puts a project's or a user's own note, or takes one out, if it is as its writer read it
    /// and no check finds a problem the edit would add (C168)
    ///
    /// Its notes are judged within their scope: each note's name, type and description, and its
    /// links to notes, which must name another of the same scope. A project's note's put holds
    /// the projects' lock, so no other edit of the project's notes lands meanwhile. Its removal
    /// holds every plan's write lock too, and hands `check` each plan as it stands with the
    /// project's notes' names as they stand and as the removal would leave them, so taking out a
    /// note any plan's node, page or note links is refused with that plan's problems, as is one
    /// the project's own pages link (C169). A user's note's edit holds the users' lock, and is
    /// refused for a user who is no longer there, so none is left for a new user of the same
    /// name.
    ///
    /// The check runs under each plan's write lock, so it must not read or write a plan through
    /// the store, or it waits forever.
    ///
    /// # Arguments
    ///
    /// * `wide` - Whose notes
    /// * `edit` - The note to put, with the version its writer read, or the one to take out
    /// * `author` - Who edits it
    /// * `check` - Finds the problems a project's note's removal would add to one plan, or none
    #[instrument(name = "Store::edit_wide_note_checked", skip_all, fields(wide = ?wide), err(Debug))]
    pub async fn edit_wide_note_checked<F, Fut>(
        &self,
        wide: Wide<'_>,
        edit: NoteEdit,
        author: &Author,
        check: F,
    ) -> anyhow::Result<NoteEdited>
    where
        F: Fn(Proposal) -> Fut + Send + Sync,
        Fut: Future<Output = anyhow::Result<Vec<Diagnostic>>> + Send,
    {
        self.edit_wide_note_from(wide, edit, author, check, None)
            .await
    }

    /// Puts a project's or a user's own note, or takes one out, as
    /// [`Store::edit_wide_note_checked`] does, its history naming where a note promoted from a
    /// plan came from (C174)
    ///
    /// # Arguments
    ///
    /// * `wide` - Whose notes
    /// * `edit` - The note to put, with the version its writer read, or the one to take out
    /// * `author` - Who edits it
    /// * `check` - Finds the problems a project's note's removal would add to one plan, or none
    /// * `promoted` - Where a promoted note came from, kept beside the edit, or `None`
    #[instrument(name = "Store::edit_wide_note_from", skip_all, fields(wide = ?wide), err(Debug))]
    pub async fn edit_wide_note_from<F, Fut>(
        &self,
        wide: Wide<'_>,
        edit: NoteEdit,
        author: &Author,
        check: F,
        promoted: Option<Edited>,
    ) -> anyhow::Result<NoteEdited>
    where
        F: Fn(Proposal) -> Fut + Send + Sync,
        Fut: Future<Output = anyhow::Result<Vec<Diagnostic>>> + Send,
    {
        // a batch of one, answered as a single edit
        let name = edit.name().to_string();
        let edited = self
            .edit_wide_notes_from(wide, vec![edit], author, check, promoted)
            .await?;
        Ok(edited.into_one(&name))
    }

    /// Puts and takes out a batch of a project's or a user's own notes, if each is as its writer
    /// read it and no check finds a problem the batch would add (C176)
    ///
    /// The batch is judged as [`Store::edit_wide_note_checked`] judges one edit, with the
    /// scope's notes as the whole batch would leave them, so notes that link each other land
    /// together, then written in the batch's order. A batch killed partway leaves the notes it
    /// wrote, and running it again, each note read again, writes the rest.
    ///
    /// # Arguments
    ///
    /// * `wide` - Whose notes
    /// * `edits` - The notes to put, each with the version its writer read, or to take out
    /// * `author` - Who edits them
    /// * `check` - Finds the problems the batch's removals would add to one plan, or none
    #[instrument(name = "Store::edit_wide_notes_checked", skip_all, fields(wide = ?wide), err(Debug))]
    pub async fn edit_wide_notes_checked<F, Fut>(
        &self,
        wide: Wide<'_>,
        edits: Vec<NoteEdit>,
        author: &Author,
        check: F,
    ) -> anyhow::Result<NotesEdited>
    where
        F: Fn(Proposal) -> Fut + Send + Sync,
        Fut: Future<Output = anyhow::Result<Vec<Diagnostic>>> + Send,
    {
        self.edit_wide_notes_from(wide, edits, author, check, None)
            .await
    }

    /// Puts and takes out a batch of a project's or a user's own notes, as
    /// [`Store::edit_wide_notes_checked`] does, each one's history naming where a note promoted
    /// from a plan came from (C174, C176)
    ///
    /// # Arguments
    ///
    /// * `wide` - Whose notes
    /// * `edits` - The notes to put, each with the version its writer read, or to take out
    /// * `author` - Who edits them
    /// * `check` - Finds the problems the batch's removals would add to one plan, or none
    /// * `promoted` - Where a promoted note came from, kept beside each edit, or `None`
    #[instrument(name = "Store::edit_wide_notes_from", skip_all, fields(wide = ?wide), err(Debug))]
    async fn edit_wide_notes_from<F, Fut>(
        &self,
        wide: Wide<'_>,
        edits: Vec<NoteEdit>,
        author: &Author,
        check: F,
        promoted: Option<Edited>,
    ) -> anyhow::Result<NotesEdited>
    where
        F: Fn(Proposal) -> Fut + Send + Sync,
        Fut: Future<Output = anyhow::Result<Vec<Diagnostic>>> + Send,
    {
        // each note must be one the store can keep, named once
        check_batch(&edits)?;
        // and a fork is a plan's own copy of its project's note, never a wider one
        if edits
            .iter()
            .any(|edit| matches!(edit, NoteEdit::Fork { .. }))
        {
            anyhow::bail!(
                "a fork is a plan's own copy of its project's note: put it in the plan's notes"
            );
        }
        let removing = edits
            .iter()
            .any(|edit| matches!(edit, NoteEdit::Remove { .. }));
        // 1. the locks the scope's edits take, in the order every other write takes them: the
        // projects', then each plan's by name, then the users'
        let mut _registering = None;
        let mut _users = None;
        let mut plans = Vec::new();
        let mut writes = Vec::new();
        match wide {
            Wide::Project(project) => {
                _registering = Some(self.projects.lock().await);
                if self.project(project).await?.is_none() {
                    return Err(NotRegistered(project.to_string()).into());
                }
                // a removal is judged against every plan, none of which is written meanwhile
                if removing {
                    for row in self.plan_rows_of(project).await? {
                        let plan = PlanName::new(project, &row.name)?;
                        writes.push(self.writing(&plan).await);
                        plans.push(plan);
                    }
                }
            }
            Wide::User(user) => {
                _users = Some(self.user_lock.lock().await);
                if self.user(user).await?.is_none() {
                    anyhow::bail!("there is no user `{user}` to keep notes for");
                }
            }
        }
        // 2. the scope's notes as they stand
        let home = wide.home();
        let rows = self.note_rows(&home, None).await?;
        let before = specs_of(&rows)?;
        // 3. each note must be as its writer read it, before anything is judged
        for edit in &edits {
            let name = edit.name();
            let stored = rows.iter().find(|row| row.name == name);
            if let Some(refusal) = staleness(edit, stored.map(|row| row.version)) {
                let name = name.to_string();
                return Ok(NotesEdited::Stale { name, refusal });
            }
        }
        // 4. the notes as the whole batch would leave them, judged within their scope
        let after = edits
            .iter()
            .fold(before.clone(), |notes, edit| notes_after(&notes, edit));
        check_notes(&after)?;
        let mut problems = added_problems(
            &scope_note_problems(&before, wide.kept()),
            scope_note_problems(&after, wide.kept()),
        );
        // and a project's notes taken out judged against the project's pages and every plan,
        // each as it stands
        if removing {
            let names_before: BTreeSet<String> =
                before.iter().map(|note| note.name.clone()).collect();
            let names_after: BTreeSet<String> =
                after.iter().map(|note| note.name.clone()).collect();
            // the project's own pages, whose links to notes name the project's (C169)
            if let Wide::Project(project) = wide {
                let pages = self.project_page_writes(project).await?;
                let texts = || {
                    pages
                        .iter()
                        .map(|page| (page.path.as_str(), page.text.as_str()))
                };
                problems.extend(added_problems(
                    &project_page_problems(texts(), &names_before),
                    project_page_problems(texts(), &names_after),
                ));
            }
            for plan in &plans {
                let mut proposal = self.standing(plan).await?;
                proposal.project_notes_after = Some(names_after.clone());
                let found = check(proposal).await?;
                problems.extend(found.into_iter().map(|problem| in_plan(plan, problem)));
            }
        }
        if !problems.is_empty() {
            return Ok(NotesEdited::Refused(problems));
        }
        // 5 and 6. each written in the batch's order, and kept in its history
        let mut versions = BTreeMap::new();
        for edit in edits {
            let name = edit.name().to_string();
            let stored = rows.iter().find(|row| row.name == name).cloned();
            let edited = self
                .land_note(&home, edit, stored, &before, author, promoted.clone())
                .await?;
            // the version it was written at, which the answer names
            if let NoteEdited::Applied { version } = edited {
                versions.insert(name, version);
            }
        }
        // every lock let go of only once they are written
        drop(writes);
        Ok(NotesEdited::Applied { versions })
    }

    /// A plan as it stands, as a check judges an edit of its project's notes or pages against
    /// it: its nodes, pages and notes as they are, beside its project's notes and pages, every
    /// side left as it stands for the caller to set the one its edit changes
    ///
    /// The caller holds the plan's write lock, and the projects' lock, so its project's notes and
    /// pages are those the edit is judged beside.
    ///
    /// # Arguments
    ///
    /// * `plan` - The plan's full name
    pub(super) async fn standing(&self, plan: &PlanName) -> anyhow::Result<Proposal> {
        // pruned of whatever a killed write left, as any write of it is first
        let row = self.plan_row(plan).await?;
        let (row, _) = self.recover(plan, row).await?;
        // its nodes in written order, its pages and its notes
        let mut current = self.revision(plan, row.current, None).await?;
        listed_order(&mut current);
        let pages = self.page_revision(plan, row.pages_current, None).await?;
        let nodes = records(plan, current.into_iter().map(NodeWrite::from).collect())?;
        Ok(Proposal {
            before: nodes.clone(),
            after: nodes,
            pages: pages.into_iter().map(PageWrite::from).collect(),
            pages_after: None,
            branch: self.plan_branch(plan).await?,
            docs: self.plan_docs(plan).await?,
            // the removal leaves every node's text as it was
            attachments: KnownAttachments::new(),
            notes: self.note_specs(plan).await?,
            notes_after: None,
            project_notes: self.project_note_names(&plan.project).await?,
            project_notes_after: None,
            project_pages: self.project_page_writes(&plan.project).await?,
            project_pages_after: None,
        })
    }

    /// Writes a note's edit judged fresh and sound, one version on from the one read or deleted
    /// outright, and keeps it in the note's history unless it was written again as it was
    ///
    /// The caller holds the lock its scope's edits take.
    ///
    /// # Arguments
    ///
    /// * `home` - Where the note is kept
    /// * `edit` - The edit
    /// * `stored` - The note's row as read, which the edit was judged fresh against
    /// * `before` - The scope's notes as they stand
    /// * `author` - Who edits it
    /// * `promoted` - Where a note promoted from a plan came from, kept beside its edit, or
    ///   `None` (C174)
    async fn land_note(
        &self,
        home: &NoteHome,
        edit: NoteEdit,
        stored: Option<NoteRow>,
        before: &[NoteSpec],
        author: &Author,
        promoted: Option<Edited>,
    ) -> anyhow::Result<NoteEdited> {
        let name = edit.name().to_string();
        // what the edit changes of the note, told once it is written
        let was = before.iter().find(|note| note.name == name);
        let put = match &edit {
            NoteEdit::Put { note, .. } | NoteEdit::Fork { note, .. } => Some(note),
            NoteEdit::Remove { .. } => None,
        };
        let mut edits = history::note_edits(was, put);
        // a promotion names where it came from, even one that left the note as it was
        edits.extend(promoted);
        // the note written in place, one version on from the one read, or deleted outright
        let version = match edit {
            // a fork is new to its plan, as its staleness found
            NoteEdit::Fork { note, .. } => {
                let new = note_row(home, &note, 1)?;
                let written = self
                    .backend
                    .write_note(new, Expect::Absent)
                    .await
                    .map_err(|error| error.context(format!("writing note `{name}` of {home}")))?;
                if let Written::Refused(refusal) = written {
                    anyhow::bail!(
                        "note `{name}` of {home} changed under this edit ({refusal}): another \
                         process wrote it"
                    );
                }
                Some(1)
            }
            NoteEdit::Put { note, read } => {
                let (version, expect) = match read {
                    Some(read) => (read + 1, Expect::Version(read)),
                    None => (1, Expect::Absent),
                };
                let new = note_row(home, &note, version)?;
                let written = self
                    .backend
                    .write_note(new, expect)
                    .await
                    .map_err(|error| error.context(format!("writing note `{name}` of {home}")))?;
                // this process holds the scope's lock and saw the note as read, so another wrote it
                if let Written::Refused(refusal) = written {
                    anyhow::bail!(
                        "note `{name}` of {home} changed under this edit ({refusal}): another \
                         process wrote it"
                    );
                }
                Some(version)
            }
            NoteEdit::Remove { .. } => {
                // the row read, which the staleness check found at the version named
                let stored = stored.expect("a removal judged fresh names a stored note");
                let written =
                    self.backend.delete_note(&stored).await.map_err(|error| {
                        error.context(format!("removing note `{name}` of {home}"))
                    })?;
                if let Written::Refused(refusal) = written {
                    anyhow::bail!(
                        "note `{name}` of {home} changed under its removal ({refusal}): another \
                         process wrote it"
                    );
                }
                None
            }
        };
        // kept in its history, unless it was written again as it was
        if !edits.is_empty() {
            let pending = history::Pending {
                subject: history::note_subject_in(home, &name),
                version,
                edits,
                went_done: false,
            };
            self.keep_edits(&home.project, author, false, vec![pending])
                .await;
        }
        Ok(NoteEdited::Applied { version })
    }

    /// The note rows of a scope's partition, or the one of a name, each checked against its full
    /// key
    ///
    /// # Arguments
    ///
    /// * `home` - Where the notes are kept
    /// * `name` - The one note's name, or `None` for all of them
    pub(super) async fn note_rows(
        &self,
        home: &NoteHome,
        name: Option<&str>,
    ) -> anyhow::Result<Vec<NoteRow>> {
        let rows = self.backend.notes(&home.project, &home.plan, name).await?;
        // a partition whose key collides with another's holds the other's rows too, so only
        // this scope's are kept
        Ok(rows
            .into_iter()
            .filter(|row| {
                row.project == home.project
                    && row.plan == home.plan
                    && name.is_none_or(|name| row.name == name)
            })
            .collect())
    }

    /// A plan's own notes as a check judges them, by name
    ///
    /// The caller holds the plan's lock, so they are the notes the write lands beside.
    ///
    /// # Arguments
    ///
    /// * `plan` - The plan's full name
    pub(super) async fn note_specs(&self, plan: &PlanName) -> anyhow::Result<Vec<NoteSpec>> {
        let rows = self.note_rows(&NoteHome::of_plan(plan), None).await?;
        specs_of(&rows)
    }

    /// The name of each of a project's notes, which its plans' links may name (C168)
    ///
    /// A plan's writer holds the plan's lock, which a project's note's removal takes too, so
    /// none of them is taken out before the write lands.
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    pub async fn project_note_names(&self, project: &str) -> anyhow::Result<BTreeSet<String>> {
        let rows = self.note_rows(&NoteHome::of_project(project), None).await?;
        Ok(rows.into_iter().map(|row| row.name).collect())
    }

    /// Writes a whole plan's notes over those it has: each note new or changed put, and each one
    /// it no longer has taken out, adding each change it wrote to the write's history
    ///
    /// The caller holds the plan's write lock and has checked the notes, so a write refused here
    /// was made by another process. A write killed partway leaves the notes it wrote, each
    /// change already added to `pending`, so the caller keeps their history, and running it again
    /// writes the rest.
    ///
    /// # Arguments
    ///
    /// * `plan` - The plan's full name
    /// * `notes` - Every note of the plan
    /// * `pending` - The write's changes, which each note written joins
    #[instrument(name = "Store::replace_notes", skip_all, fields(plan = %plan), err(Debug))]
    pub(super) async fn replace_notes(
        &self,
        plan: &PlanName,
        notes: Vec<NoteSpec>,
        pending: &mut Vec<history::Pending>,
    ) -> anyhow::Result<()> {
        // the notes as they stand, by name
        let home = NoteHome::of_plan(plan);
        let rows = self.note_rows(&home, None).await?;
        let mut stood: HashMap<String, (NoteRow, NoteSpec)> = HashMap::with_capacity(rows.len());
        for row in rows {
            let note = note_of(&row, NoteScope::Plan)?.note;
            stood.insert(row.name.clone(), (row, note));
        }
        for note in notes {
            // a note left as it was is neither written nor told
            let was = stood.remove(&note.name);
            let edits = history::note_edits(was.as_ref().map(|(_, note)| note), Some(&note));
            if edits.is_empty() {
                continue;
            }
            // one version on from the one stored, or the first
            let (version, expect) = match &was {
                Some((row, _)) => (row.version + 1, Expect::Version(row.version)),
                None => (1, Expect::Absent),
            };
            let name = note.name.clone();
            let written = self
                .backend
                .write_note(note_row(&home, &note, version)?, expect)
                .await?;
            if let Written::Refused(refusal) = written {
                anyhow::bail!(
                    "note `{name}` of plan `{plan}` changed under this write ({refusal}): \
                     another process wrote the plan"
                );
            }
            pending.push(history::Pending {
                subject: history::note_subject(plan, &name),
                version: Some(version),
                edits,
                went_done: false,
            });
        }
        // and each the plan no longer has taken out, in name order
        let mut gone: Vec<(NoteRow, NoteSpec)> = stood.into_values().collect();
        gone.sort_by(|a, b| a.0.name.cmp(&b.0.name));
        for (row, note) in gone {
            let written = self.backend.delete_note(&row).await?;
            if let Written::Refused(refusal) = written {
                anyhow::bail!(
                    "note `{}` of plan `{plan}` changed under this write ({refusal}): another \
                     process wrote the plan",
                    row.name
                );
            }
            pending.push(history::Pending {
                subject: history::note_subject(plan, &row.name),
                version: None,
                edits: history::note_edits(Some(&note), None),
                went_done: false,
            });
            // and what its promotion kept, so one of its name added later is new (C174)
            self.drop_item(plan, &ItemOf::Note(&row.name).link())
                .await?;
        }
        Ok(())
    }
}

/// Refuses an edit naming a note the store can't keep
///
/// # Arguments
///
/// * `edit` - The edit
fn check_edit(edit: &NoteEdit) -> anyhow::Result<()> {
    match edit {
        NoteEdit::Put { note, .. } | NoteEdit::Fork { note, .. } => check_note(note),
        NoteEdit::Remove { name, .. } => Ok(check_note_name(name)?),
    }
}

/// Refuses a batch naming a note the store can't keep, or naming one note twice, which would
/// leave its writer unsure which edit lands (C176)
///
/// # Arguments
///
/// * `edits` - The batch's edits
fn check_batch(edits: &[NoteEdit]) -> anyhow::Result<()> {
    let mut named = BTreeSet::new();
    for edit in edits {
        // each edit one the store can keep
        check_edit(edit)?;
        // and each note named once
        if !named.insert(edit.name()) {
            let message = format!(
                "a batch of notes names `{}` twice: edit each note once",
                edit.name()
            );
            return Err(Unkeepable(message).into());
        }
    }
    Ok(())
}

/// Where the notes a plan reads are kept, nearest first, each with the scope it is read as: the
/// plan's own, its project's, then its reader's
///
/// # Arguments
///
/// * `plan` - The plan's full name
/// * `user` - The reader, or `None` for no one signed in
fn homes_under(plan: &PlanName, user: Option<&str>) -> Vec<(NoteHome, NoteScope)> {
    // the plan's and its project's for everyone
    let mut homes = vec![
        (NoteHome::of_plan(plan), NoteScope::Plan),
        (NoteHome::of_project(&plan.project), NoteScope::Project),
    ];
    // and the reader's own, if anyone signed in
    if let Some(user) = user {
        homes.push((NoteHome::of_user(user), NoteScope::Mine));
    }
    homes
}

/// The notes rows keep, as a check judges them
///
/// # Arguments
///
/// * `rows` - The notes' rows
fn specs_of(rows: &[NoteRow]) -> anyhow::Result<Vec<NoteSpec>> {
    rows.iter()
        .map(|row| note_of(row, NoteScope::Plan).map(|stored| stored.note))
        .collect()
}

/// A note as its row keeps it
///
/// # Arguments
///
/// * `row` - The note's row
/// * `scope` - The scope it is read as
fn note_of(row: &NoteRow, scope: NoteScope) -> anyhow::Result<StoredNote> {
    // the note as its JSON keeps it, under the name its row is sorted by
    let mut note: NoteSpec = serde_json::from_str(&row.spec).map_err(|error| {
        anyhow::anyhow!(
            "note `{}` of `{}/{}` doesn't read: {error}",
            row.name,
            row.project,
            row.plan
        )
    })?;
    note.name = row.name.clone();
    Ok(StoredNote {
        note,
        version: row.version,
        scope,
        stale: Vec::new(),
        flagged: Vec::new(),
    })
}

/// A note's row, at a version
///
/// # Arguments
///
/// * `home` - Where the note is kept
/// * `note` - The note
/// * `version` - The version to write it at
fn note_row(home: &NoteHome, note: &NoteSpec, version: u64) -> anyhow::Result<NoteRow> {
    Ok(NoteRow {
        project: home.project.clone(),
        plan: home.plan.clone(),
        name: note.name.clone(),
        version,
        spec: serde_json::to_string(note)?,
    })
}
