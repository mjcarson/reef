//! A plan's notes: each one fact a session or a user wants the next to know (C167)
//!
//! A note is named by its kebab-case name, unique in its plan, which `note:<name>` links name it
//! by. Each edit names the version its writer read, or `None` for a new note, so an edit made
//! against a note that has moved on is refused as stale, an answer and not a failure. An edit
//! that would add a problem to the plan is refused with check's messages. Either refusal writes
//! nothing.

use crate::node::Refusal;
use reef_model::{Diagnostic, NoteSpec};
use serde::{Deserialize, Serialize};

/// A note as a reader got it from the store
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StoredNote {
    /// The note as it was written, its body with it
    pub note: NoteSpec,
    /// The version it was read at, which an edit of it names
    pub version: u64,
}

/// A plan's notes as a reader got them
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct NoteListing {
    /// Its notes, sorted by name
    pub notes: Vec<StoredNote>,
}

/// One change to a plan's notes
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
    /// Takes a note out of the plan
    Remove {
        /// The note's name
        name: String,
        /// The version its writer read
        read: u64,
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
            NoteEdit::Put { note, .. } => &note.name,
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

#[cfg(test)]
mod tests {
    use super::{NoteEdit, NoteEdited};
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
}
