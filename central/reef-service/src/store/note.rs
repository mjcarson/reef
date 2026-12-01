//! Each plan's notes: a row a note in its plan's partition, by name (C167)
//!
//! - **A row a note, in its plan's partition,** keyed by project and plan as its comments are,
//!   so a plan's notes are read as one partition. The note is one JSON field, its body with it,
//!   as a node's spec is, so a key a note gains later changes no table.
//! - **Writes take the plan's write lock and are checked against the whole plan.** A note's
//!   links are judged against the plan's nodes, pages and other notes, and a node's or a page's
//!   links to notes against its notes, so a write to any of them is judged with the notes as
//!   they stand under the same lock. An edit that would add a problem writes nothing.
//! - **A whole plan's write replaces its notes** when it carries them, as an import does, so
//!   notes that link each other, or link nodes the same write adds, land in one judged write.
//! - **Each write is kept in its note's history**, under `note/<plan>/<name>`, and in the plan's
//!   activity, as a page's edit is.

use reef_api::{Author, NoteEdit, NoteEdited, PageWrite, Refusal, StoredNote};
use reef_model::{Diagnostic, NoteSpec, PlanName, check_note_name};
use std::collections::HashMap;
use std::future::Future;
use tracing::instrument;

use super::{NodeWrite, Proposal, Store, Unkeepable, history, listed_order, records};
use crate::backend::{Backend, Expect, Written};
use crate::schema::NoteRow;
use reef_render::KnownAttachments;

/// The most bytes one note may hold, its keys and its body together
pub const NOTE_MAX_BYTES: usize = 1 << 20;

/// The most bytes a plan's notes may hold together, so they are read as one partition, which
/// must fit in one of shoal's frames (64 MiB by default)
pub const PLAN_NOTES_MAX_BYTES: usize = 16 << 20;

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

/// Refuses a plan's notes the store can't keep together: any it can't keep, or more than a
/// plan's notes hold
///
/// A name written twice is left to the check, which says so as a problem.
///
/// # Arguments
///
/// * `notes` - Every note of the plan
pub(super) fn check_notes(notes: &[NoteSpec]) -> anyhow::Result<()> {
    // each note one the store can keep
    for note in notes {
        check_note(note)?;
    }
    // and all of them fit in one read
    let bytes: usize = notes.iter().map(note_bytes).sum();
    if bytes > PLAN_NOTES_MAX_BYTES {
        let message = format!(
            "the plan's notes hold {bytes} bytes, more than the {PLAN_NOTES_MAX_BYTES} a plan \
             keeps"
        );
        return Err(Unkeepable(message).into());
    }
    Ok(())
}

impl<B: Backend> Store<B> {
    /// Lists a plan's notes, by name
    ///
    /// # Arguments
    ///
    /// * `plan` - The plan's full name
    #[instrument(name = "Store::notes", skip_all, fields(plan = %plan), err(Debug))]
    pub async fn notes(&self, plan: &PlanName) -> anyhow::Result<Vec<StoredNote>> {
        // never while a write of the plan is under way, and only of a plan that is listed
        let _read = self.reading(plan).await;
        self.plan_row(plan).await?;
        let rows = self.note_rows(plan, None).await?;
        rows.iter().map(note_of).collect()
    }

    /// Reads one of a plan's notes, or `None` if it has none of that name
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
        let rows = self.note_rows(plan, Some(name)).await?;
        rows.first().map(note_of).transpose()
    }

    /// Puts a note or takes one out, if it is as its writer read it and a check finds no
    /// problem the edit would add
    ///
    /// Under the plan's write lock, this reads the plan's nodes, pages and notes, refuses an edit
    /// of a note other than its writer read it as stale, and hands `check` the plan with its
    /// notes as they stand and as the edit would leave them. A check that finds problems refuses
    /// the edit, so nothing is written. Once written, the edit is kept in the note's history.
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
        // the note must be one the store can keep
        match &edit {
            NoteEdit::Put { note, .. } => check_note(note)?,
            NoteEdit::Remove { name, .. } => check_note_name(name)?,
        }
        // one write to this plan at a time, so the check judges the plan the edit lands on
        let _write = self.writing(plan).await;
        let row = self.plan_row(plan).await?;
        // 1. prune whatever a killed write left
        let (row, _) = self.recover(plan, row).await?;
        // 2. the plan as it stands: its nodes in written order, its pages and its notes
        let mut current = self.revision(plan, row.current, None).await?;
        listed_order(&mut current);
        let pages = self.page_revision(plan, row.pages_current, None).await?;
        let rows = self.note_rows(plan, None).await?;
        let notes = rows
            .iter()
            .map(note_of)
            .collect::<anyhow::Result<Vec<_>>>()?;
        // 3. the note must be as its writer read it, before anything is judged
        let name = edit.name().to_string();
        let stored = rows.iter().find(|row| row.name == name);
        let read = match &edit {
            NoteEdit::Put { read, .. } => *read,
            NoteEdit::Remove { read, .. } => Some(*read),
        };
        let refusal = match (stored.map(|row| row.version), read) {
            (None, None) => None,
            (Some(stored), Some(read)) if stored == read => None,
            (Some(_), None) => Some(Refusal::Exists),
            (None, Some(_)) => Some(Refusal::Missing),
            (Some(_), Some(_)) => Some(Refusal::Moved),
        };
        if let Some(refusal) = refusal {
            return Ok(NoteEdited::Stale { name, refusal });
        }
        // 4. the notes as the edit would leave them, the note put in its place or taken out
        let before: Vec<NoteSpec> = notes.into_iter().map(|stored| stored.note).collect();
        let mut after: Vec<NoteSpec> = before
            .iter()
            .filter(|note| note.name != name)
            .cloned()
            .collect();
        let put = match &edit {
            NoteEdit::Put { note, .. } => Some(note),
            NoteEdit::Remove { .. } => None,
        };
        if let Some(note) = put {
            after.push(note.clone());
            after.sort_by(|a, b| a.name.cmp(&b.name));
        }
        check_notes(&after)?;
        // what the edit changes of the note, told once it is written
        let was = before.iter().find(|note| note.name == name);
        let edits = history::note_edits(was, put);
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
            notes: before,
            notes_after: Some(after),
        };
        let problems = check(proposal).await?;
        if !problems.is_empty() {
            return Ok(NoteEdited::Refused(problems));
        }
        // 5. the note written in place, one version on from the one read, or deleted outright
        let version = match edit {
            NoteEdit::Put { note, read } => {
                let (version, expect) = match read {
                    Some(read) => (read + 1, Expect::Version(read)),
                    None => (1, Expect::Absent),
                };
                let new = note_row(plan, &note, version)?;
                let written = self
                    .backend
                    .write_note(new, expect)
                    .await
                    .map_err(|error| {
                        error.context(format!("writing note `{name}` of plan `{plan}`"))
                    })?;
                // this process holds the plan's lock and saw the note as read, so another wrote it
                if let Written::Refused(refusal) = written {
                    anyhow::bail!(
                        "note `{name}` of plan `{plan}` changed under this edit ({refusal}): \
                         another process wrote the plan"
                    );
                }
                Some(version)
            }
            NoteEdit::Remove { .. } => {
                // the row read, which the staleness check found at the version named
                let stored = stored.expect("a removal judged fresh names a stored note");
                let written = self.backend.delete_note(stored).await.map_err(|error| {
                    error.context(format!("removing note `{name}` of plan `{plan}`"))
                })?;
                if let Written::Refused(refusal) = written {
                    anyhow::bail!(
                        "note `{name}` of plan `{plan}` changed under its removal ({refusal}): \
                         another process wrote the plan"
                    );
                }
                None
            }
        };
        // 6. kept in its history, unless it was written again as it was
        if !edits.is_empty() {
            let pending = history::Pending {
                subject: history::note_subject(plan, &name),
                version,
                edits,
                went_done: false,
            };
            self.keep_edits(&plan.project, author, false, vec![pending])
                .await;
        }
        Ok(NoteEdited::Applied { version })
    }

    /// The note rows of a plan's partition, or the one of a name, each checked against its full
    /// key
    ///
    /// # Arguments
    ///
    /// * `plan` - The plan's full name
    /// * `name` - The one note's name, or `None` for all of them
    pub(super) async fn note_rows(
        &self,
        plan: &PlanName,
        name: Option<&str>,
    ) -> anyhow::Result<Vec<NoteRow>> {
        let rows = self.backend.notes(&plan.project, &plan.plan, name).await?;
        // a partition whose key collides with another's holds the other's rows too, so only
        // this plan's are kept
        Ok(rows
            .into_iter()
            .filter(|row| {
                row.project == plan.project
                    && row.plan == plan.plan
                    && name.is_none_or(|name| row.name == name)
            })
            .collect())
    }

    /// A plan's notes as a check judges them, by name
    ///
    /// The caller holds the plan's lock, so they are the notes the write lands beside.
    ///
    /// # Arguments
    ///
    /// * `plan` - The plan's full name
    pub(super) async fn note_specs(&self, plan: &PlanName) -> anyhow::Result<Vec<NoteSpec>> {
        let rows = self.note_rows(plan, None).await?;
        rows.iter()
            .map(|row| note_of(row).map(|stored| stored.note))
            .collect()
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
        let rows = self.note_rows(plan, None).await?;
        let mut stood: HashMap<String, (NoteRow, NoteSpec)> = HashMap::with_capacity(rows.len());
        for row in rows {
            let note = note_of(&row)?.note;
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
                .write_note(note_row(plan, &note, version)?, expect)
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
        for (row, _) in gone {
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
                edits: history::note_edits(Some(&note_of(&row)?.note), None),
                went_done: false,
            });
        }
        Ok(())
    }
}

/// A note as its row keeps it
///
/// # Arguments
///
/// * `row` - The note's row
fn note_of(row: &NoteRow) -> anyhow::Result<StoredNote> {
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
    })
}

/// A note's row, at a version
///
/// # Arguments
///
/// * `plan` - The plan the note is one of
/// * `note` - The note
/// * `version` - The version to write it at
fn note_row(plan: &PlanName, note: &NoteSpec, version: u64) -> anyhow::Result<NoteRow> {
    Ok(NoteRow {
        project: plan.project.clone(),
        plan: plan.plan.clone(),
        name: note.name.clone(),
        version,
        spec: serde_json::to_string(note)?,
    })
}
