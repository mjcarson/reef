//! Notes: each one fact a session or a user wants the next to know (C167), kept with a plan,
//! with its project for every plan of it, or with one user alone (C168)
//!
//! A note is named by its kebab-case name, unique in its scope, which `note:<name>` links name it
//! by. A plan's read takes its own notes, its project's and its reader's, and the nearest scope
//! wins a name: a plan's note hides its project's of the same name, and the project's hides the
//! reader's. Each edit names the version its writer read, or `None` for a new note, so an edit
//! made against a note that has moved on is refused as stale, an answer and not a failure. An
//! edit that would add a problem is refused with check's messages. Either refusal writes nothing.

use crate::node::Refusal;
use reef_model::{Diagnostic, FlaggedTie, NoteSpec, PlanName, StaleLink};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Where a note is kept, nearest first, so the nearer of two scopes sorts first (C168)
#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
#[serde(rename_all = "kebab-case")]
pub enum NoteScope {
    /// With one plan, which alone reads it
    #[default]
    Plan,
    /// With a project, which every plan of it reads
    Project,
    /// With one user, who alone reads it, under every plan of every project
    Mine,
}

/// Every scope a note is kept in, nearest first, as `--scope` takes them
pub const NOTE_SCOPES: [&str; 3] = ["plan", "project", "mine"];

impl NoteScope {
    /// The scope as `--scope` and a note's file name it
    ///
    /// # Examples
    ///
    /// ```
    /// use reef_api::NoteScope;
    ///
    /// assert_eq!(NoteScope::Project.as_str(), "project");
    /// ```
    pub fn as_str(&self) -> &'static str {
        match self {
            NoteScope::Plan => "plan",
            NoteScope::Project => "project",
            NoteScope::Mine => "mine",
        }
    }

    /// Reads a scope as `--scope` and a note's file name it, or `None` for one that isn't
    ///
    /// # Arguments
    ///
    /// * `text` - The scope's name
    ///
    /// # Examples
    ///
    /// ```
    /// use reef_api::NoteScope;
    ///
    /// assert_eq!(NoteScope::parse("mine"), Some(NoteScope::Mine));
    /// assert_eq!(NoteScope::parse("everyone"), None);
    /// ```
    pub fn parse(text: &str) -> Option<NoteScope> {
        match text.trim() {
            "plan" => Some(NoteScope::Plan),
            "project" => Some(NoteScope::Project),
            "mine" => Some(NoteScope::Mine),
            _ => None,
        }
    }
}

impl std::fmt::Display for NoteScope {
    /// Writes the scope as `--scope` names it
    ///
    /// # Arguments
    ///
    /// * `f` - The formatter to write to
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Whose notes a request reads or writes: one plan's, one project's, or the caller's own (C168)
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NotesOf<'a> {
    /// A plan's: read with its project's and the caller's, and written as its own
    Plan(&'a PlanName),
    /// A project's, which every plan of it reads
    Project(&'a str),
    /// The caller's own, which only they read
    Mine,
}

impl NotesOf<'_> {
    /// The scope the notes it names are kept in
    ///
    /// # Examples
    ///
    /// ```
    /// use reef_api::{NoteScope, NotesOf};
    ///
    /// assert_eq!(NotesOf::Project("reef").scope(), NoteScope::Project);
    /// ```
    pub fn scope(&self) -> NoteScope {
        match self {
            NotesOf::Plan(_) => NoteScope::Plan,
            NotesOf::Project(_) => NoteScope::Project,
            NotesOf::Mine => NoteScope::Mine,
        }
    }
}

impl std::fmt::Display for NotesOf<'_> {
    /// Says whose the notes are, as a message names them: `` `reef/central` ``, `` project
    /// `reef` `` or `your own`
    ///
    /// # Arguments
    ///
    /// * `f` - The formatter to write to
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            NotesOf::Plan(plan) => write!(f, "`{plan}`"),
            NotesOf::Project(project) => write!(f, "project `{project}`"),
            NotesOf::Mine => f.write_str("your own"),
        }
    }
}

/// A note as a reader got it from the store
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StoredNote {
    /// The note as it was written, its body with it
    pub note: NoteSpec,
    /// The version it was read at, which an edit of it names
    pub version: u64,
    /// Where it is kept, which a reader of a plan's notes reads its project's and its own beside
    /// (C168)
    #[serde(default)]
    pub scope: NoteScope,
    /// Each repo path it links that changed or went since it was written, judged at the commit
    /// its reader's plan is read at, so it may no longer hold, or none (C177)
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub stale: Vec<StaleLink>,
    /// Each `code:` tie whose item changed, went or moved since it was written, judged at its
    /// reader's plan's newest ingested commit, or none (C188)
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub flagged: Vec<FlaggedTie>,
}

/// A plan's notes as a reader got them, with its project's and the reader's own, or one scope's
/// alone
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct NoteListing {
    /// Its notes, sorted by name, each the nearest of its name
    pub notes: Vec<StoredNote>,
}

/// One change to a scope's notes
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum NoteEdit {
    /// Writes a note, new or changed
    Put {
        /// The note as it is to be written
        note: NoteSpec,
        /// The version its writer read, or `None` for a new note
        read: Option<u64>,
    },
    /// Takes a note out of its scope
    Remove {
        /// The note's name
        name: String,
        /// The version its writer read
        read: u64,
    },
    /// Writes a plan's own copy of its project's note, edited or not, flagged to promote, which
    /// its plan's merge writes back over the project's if the project's is still at the version
    /// read (C174)
    Fork {
        /// The plan's copy as it is to be written
        note: NoteSpec,
        /// The version of the project's note its writer read
        from: u64,
    },
}

impl NoteEdit {
    /// The name of the note this edit writes or takes out
    ///
    /// # Examples
    ///
    /// ```
    /// use reef_api::NoteEdit;
    ///
    /// let edit = NoteEdit::Remove { name: "a-trap".into(), read: 2 };
    /// assert_eq!(edit.name(), "a-trap");
    /// ```
    pub fn name(&self) -> &str {
        match self {
            NoteEdit::Put { note, .. } | NoteEdit::Fork { note, .. } => &note.name,
            NoteEdit::Remove { name, .. } => name,
        }
    }
}

/// What came of a note edit
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum NoteEdited {
    /// The edit was written
    Applied {
        /// The note's new version, or `None` once it is taken out
        version: Option<u64>,
    },
    /// The note was other than its writer read it, so nothing was written
    Stale {
        /// The note's name
        name: String,
        /// How the note differs from what its writer read
        refusal: Refusal,
    },
    /// The check found problems the edit would add, so nothing was written
    Refused(Vec<Diagnostic>),
}

/// A batch of changes to one scope's notes, judged together as one change and written in order
/// (C176)
///
/// Notes that link each other land together, which one edit at a time can't do, since a note
/// linking a note not yet there is a problem. Each note is named at most once.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct NoteEdits {
    /// The edits, each with the version its writer read
    pub edits: Vec<NoteEdit>,
}

/// What came of a batch of note edits (C176)
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum NotesEdited {
    /// Every edit was written
    Applied {
        /// Each note's new version by its name, or `None` for one taken out
        versions: BTreeMap<String, Option<u64>>,
    },
    /// A note was other than its writer read it, so nothing was written
    Stale {
        /// The first such note's name
        name: String,
        /// How the note differs from what its writer read
        refusal: Refusal,
    },
    /// The check found problems the batch would add, so nothing was written
    Refused(Vec<Diagnostic>),
}

impl NotesEdited {
    /// What came of a batch of one edit, as a single edit answers it
    ///
    /// # Arguments
    ///
    /// * `name` - The one edit's note's name
    ///
    /// # Examples
    ///
    /// ```
    /// use reef_api::{NoteEdited, NotesEdited};
    ///
    /// let versions = [("a-trap".to_string(), Some(2))].into();
    /// let edited = NotesEdited::Applied { versions }.into_one("a-trap");
    /// assert_eq!(edited, NoteEdited::Applied { version: Some(2) });
    /// ```
    pub fn into_one(self, name: &str) -> NoteEdited {
        match self {
            // the one note's version, which a batch of one names
            NotesEdited::Applied { mut versions } => NoteEdited::Applied {
                version: versions.remove(name).flatten(),
            },
            NotesEdited::Stale { name, refusal } => NoteEdited::Stale { name, refusal },
            NotesEdited::Refused(problems) => NoteEdited::Refused(problems),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{NoteEdit, NoteEdited, NoteEdits, NoteScope, NotesEdited, StoredNote};
    use crate::node::Refusal;
    use reef_model::NoteSpec;

    #[test]
    fn edits_and_answers_read_back() {
        // a put of a new note, with its body
        let put = NoteEdit::Put {
            note: NoteSpec {
                name: "a-trap".to_string(),
                note_type: "gotcha".to_string(),
                description: "A trap".to_string(),
                body: "It bites.\n".to_string(),
                ..NoteSpec::default()
            },
            read: None,
        };
        let json = serde_json::to_string(&put).unwrap();
        assert!(json.contains("\"type\":\"gotcha\""), "{json}");
        assert_eq!(serde_json::from_str::<NoteEdit>(&json).unwrap(), put);
        // and a stale answer, as a client reads it
        let stale = NoteEdited::Stale {
            name: "a-trap".to_string(),
            refusal: Refusal::Exists,
        };
        let json = serde_json::to_string(&stale).unwrap();
        assert_eq!(serde_json::from_str::<NoteEdited>(&json).unwrap(), stale);
    }

    #[test]
    fn batches_and_their_answers_read_back() {
        // a batch of a put and a removal
        let batch = NoteEdits {
            edits: vec![
                NoteEdit::Put {
                    note: NoteSpec {
                        name: "a-trap".to_string(),
                        note_type: "gotcha".to_string(),
                        description: "A trap".to_string(),
                        links: vec!["note:b-run".to_string()],
                        ..NoteSpec::default()
                    },
                    read: None,
                },
                NoteEdit::Remove {
                    name: "old".to_string(),
                    read: 3,
                },
            ],
        };
        let json = serde_json::to_string(&batch).unwrap();
        assert!(json.starts_with("{\"edits\":[{\"put\":"), "{json}");
        assert_eq!(serde_json::from_str::<NoteEdits>(&json).unwrap(), batch);
        // and an applied answer naming each note's version, a removal's none
        let applied = NotesEdited::Applied {
            versions: [("a-trap".to_string(), Some(1)), ("old".to_string(), None)].into(),
        };
        let json = serde_json::to_string(&applied).unwrap();
        assert_eq!(json, r#"{"applied":{"versions":{"a-trap":1,"old":null}}}"#);
        assert_eq!(serde_json::from_str::<NotesEdited>(&json).unwrap(), applied);
        // which a batch of one answers as a single edit would
        assert_eq!(
            applied.into_one("old"),
            NoteEdited::Applied { version: None }
        );
    }

    #[test]
    fn a_stored_notes_scope_reads_back_and_defaults_to_its_plan() {
        // a project's note says so
        let stored = StoredNote {
            note: NoteSpec {
                name: "a-trap".to_string(),
                note_type: "gotcha".to_string(),
                ..NoteSpec::default()
            },
            version: 3,
            scope: NoteScope::Project,
            stale: Vec::new(),
            flagged: Vec::new(),
        };
        let json = serde_json::to_string(&stored).unwrap();
        assert!(json.contains("\"scope\":\"project\""), "{json}");
        assert_eq!(serde_json::from_str::<StoredNote>(&json).unwrap(), stored);
        // while one an older service wrote, which names none, is its plan's
        let older = r#"{"note":{"name":"a-trap","type":"gotcha"},"version":3}"#;
        let read: StoredNote = serde_json::from_str(older).unwrap();
        assert_eq!(read.scope, NoteScope::Plan);
        // and the nearer of two scopes sorts first
        assert!(NoteScope::Plan < NoteScope::Project && NoteScope::Project < NoteScope::Mine);
    }
}
