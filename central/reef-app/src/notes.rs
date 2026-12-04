//! A plan's notes in the app (C173)
//!
//! Each note the plan reads, its own, its project's and the reader's, has a page in the plan's
//! book at `notes/<name>.md`, which the Docs pane lists under its Notes part. A link naming a note
//! opens that page in the docs, beside whatever else shows, as the timeline's links to pages do,
//! and a node's Details tab lists the notes whose links name it.

use dioxus::prelude::*;
use reef_api::StoredNote;
use reef_model::NoteLink;

use crate::calls;
use crate::live::use_note_changes;
use crate::panes::{Open, Panes};
use crate::side::Sec;
use crate::sign_in::CallFailed;

/// The folder a plan's book keeps its notes' pages in, as reef-render's `NOTES_DIR` names it
const NOTES_DIR: &str = "notes";

/// The path of a note's page in its plan's book, from the root of the plan's docs
///
/// # Arguments
///
/// * `name` - The note's name
///
/// # Examples
///
/// ```
/// use reef_app::notes::note_path;
///
/// assert_eq!(note_path("a-trap"), "notes/a-trap.md");
/// ```
pub fn note_path(name: &str) -> String {
    format!("{NOTES_DIR}/{name}.md")
}

/// Whether a chapter's path is a note's page in its plan's book: a markdown file right in the
/// notes' folder
///
/// # Arguments
///
/// * `path` - The chapter's path from the root of the plan's docs
///
/// # Examples
///
/// ```
/// use reef_app::notes::is_note_path;
///
/// assert!(is_note_path("notes/a-trap.md"));
/// assert!(!is_note_path("notes/deep/a.md"));
/// assert!(!is_note_path("design/notes.md"));
/// ```
pub fn is_note_path(path: &str) -> bool {
    // a markdown file right in the notes' folder, as the service reads one
    path.strip_prefix(NOTES_DIR)
        .and_then(|rest| rest.strip_prefix('/'))
        .is_some_and(|file| file.ends_with(".md") && !file.contains('/'))
}

/// Opens a note's page in the docs, beside whatever else shows: the sidebar's, unless the main
/// area shows the docs or the sidebar holds another view (C181)
///
/// # Arguments
///
/// * `panes` - The plan's panes
/// * `name` - The note's name
pub fn open_note(panes: Panes, name: &str) {
    // the note's page opened in the docs, wherever they show beside what shows now
    panes.open_docs(Open {
        path: note_path(name),
        anchor: String::new(),
    });
}

/// Whether one of a note's links names a node
///
/// # Arguments
///
/// * `note` - The note
/// * `id` - The node's id
///
/// # Examples
///
/// ```
/// use reef_api::{NoteScope, StoredNote};
/// use reef_app::notes::links_node;
/// use reef_model::NoteSpec;
///
/// let note = NoteSpec { name: "a".into(), links: vec!["node:C12#why".into(), "note:b".into()], ..NoteSpec::default() };
/// let stored = StoredNote { note, version: 1, scope: NoteScope::Plan, stale: Vec::new(), flagged: Vec::new() };
/// assert!(links_node(&stored, "C12"));
/// assert!(!links_node(&stored, "C1"));
/// ```
pub fn links_node(note: &StoredNote, id: &str) -> bool {
    // a link to the node, at any heading of its body
    note.note
        .links
        .iter()
        .any(|link| matches!(NoteLink::of(link), NoteLink::Node { id: linked, .. } if linked == id))
}

/// The title of a note's stale badge: each path and each tie that changed or went since the
/// commit it was written at (C177, C188)
///
/// # Arguments
///
/// * `stored` - The note
///
/// # Examples
///
/// ```
/// use reef_app::notes::stale_title;
/// use reef_api::{NoteScope, StoredNote};
/// use reef_model::{FlaggedTie, LinkChange, NoteSpec, NoteWritten, StaleLink, TieChange};
///
/// let note = NoteSpec { written: Some(NoteWritten { commit: "0123456789".into(), ..NoteWritten::default() }), ..NoteSpec::default() };
/// let gone = StaleLink { path: "src/a.rs".into(), change: LinkChange::Gone };
/// let stored = StoredNote { note, version: 1, scope: NoteScope::Plan, stale: vec![gone], flagged: Vec::new() };
/// assert_eq!(stale_title(&stored), "Since it was written at 0123456: src/a.rs gone");
/// // a tie whose item changed is named after the paths
/// let changed = FlaggedTie { link: "code:src/a.rs::f".into(), change: TieChange::Changed };
/// let stored = StoredNote { flagged: vec![changed], ..stored };
/// assert_eq!(stale_title(&stored), "Since it was written at 0123456: src/a.rs gone, code:src/a.rs::f changed");
/// ```
pub fn stale_title(stored: &StoredNote) -> String {
    // the commit it was written at, as git shows it
    let since = match &stored.note.written {
        Some(written) => format!("Since it was written at {}: ", written.short()),
        None => "Since it was written: ".to_string(),
    };
    // then each path and each tie, and how it changed
    let paths: Vec<String> = stored
        .stale
        .iter()
        .map(ToString::to_string)
        .chain(stored.flagged.iter().map(ToString::to_string))
        .collect();
    format!("{since}{}", paths.join(", "))
}

/// The Details tab's Notes section: each note the plan reads whose links name the node, by its
/// type, its name, which opens its page, whether it may be stale, and its description, read
/// again after each change to the notes, and nothing for a node no note links
///
/// # Arguments
///
/// * `project` - The project the node's plan belongs to
/// * `plan` - The plan's name within it
/// * `id` - The node's id
#[component]
pub fn NodeNotes(project: ReadSignal<String>, plan: ReadSignal<String>, id: String) -> Element {
    // the notes the plan reads, read again after each change to them
    let changes = use_note_changes();
    let notes = use_resource(move || async move {
        let _ = changes();
        calls::notes(project(), plan()).await
    });
    let read = notes.read();
    let linking: Vec<StoredNote> = match &*read {
        Some(Ok(notes)) => notes
            .iter()
            .filter(|note| links_node(note, &id))
            .cloned()
            .collect(),
        Some(Err(error)) => {
            return rsx! {
                CallFailed { error: error.clone(), doing: "Reading the plan's notes" }
            };
        }
        None => Vec::new(),
    };
    // no section for a node no note links
    if linking.is_empty() {
        return rsx! {};
    }
    rsx! {
        Sec { head: "Notes".to_string(), class: "reef-app-node-notes",
            ul { class: "reef-app-notes-list",
                for stored in linking {
                    li { key: "{stored.note.name}", class: "reef-app-note-entry",
                        span { class: "reef-app-note-type note-{stored.note.note_type}",
                            "{stored.note.note_type}"
                        }
                        a {
                            class: "reef-app-note-name",
                            href: "javascript:void 0",
                            "data-note": "{stored.note.name}",
                            title: "Open this note beside the plan",
                            "{stored.note.name}"
                        }
                        if stored.scope != reef_api::NoteScope::Plan {
                            span { class: "reef-app-note-scope", "{stored.scope}" }
                        }
                        // one whose linked paths or tied code changed since it was written may
                        // be stale (C177, C188)
                        if !stored.stale.is_empty() || !stored.flagged.is_empty() {
                            span {
                                class: "reef-app-note-stale",
                                title: stale_title(&stored),
                                "may be stale"
                            }
                        }
                        if !stored.note.description.is_empty() {
                            span { class: "reef-app-note-description", "{stored.note.description}" }
                        }
                    }
                }
            }
        }
    }
}
