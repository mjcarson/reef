//! The model behind reef planning graphs: what an author writes (`spec`), the kind of work each
//! node is (`kind`), the plan as one checked graph (`graph`) built from what a plan keeps
//! (`record`), what it says to do next (`next`), in the user's order first (`queue`), what a
//! view of it shows (`view`), the names that hold across projects and plans (`name`), the facts
//! it keeps beside its work (`note`), the features and issues its project keeps once promoted
//! (`register`), its docs read as a book (`chapters`), and the `code:` links that tie a note or a
//! page section to an item of code (`code`).

pub mod accept;
pub mod attachment;
pub mod chapters;
pub mod code;
pub mod graph;
pub mod kind;
pub mod name;
pub mod next;
pub mod note;
pub mod perf;
pub mod queue;
pub mod record;
pub mod register;
pub mod spec;
pub mod view;

pub use accept::{AccChart, Criterion, Kind, Met, Resolved};
pub use attachment::{
    ATTACH_SCHEME, ATTACHMENT_MAX, ATTACHMENT_NAME_MAX, AttachmentError, AttachmentKind,
    attachment_link, check_attachment, check_attachment_name,
};
pub use chapters::{Book, BookFrom, BookItem, Chapter, ChapterText, Run};
pub use code::{
    CODE_SCHEME, CodeLink, CodeLinkError, Fingerprint, FlaggedTie, ItemKind, SectionCode, Tie,
    TieChange, TiedItem,
};
pub use graph::{Diagnostic, EdgeKind, Graph, Link, Node, PerfDoc, Unmet};
pub use kind::{NodeKind, Numbered};
pub use name::{NameError, NodeName, PlanName};
pub use next::{Next, Ready, Waiting, WaitsOn};
#[cfg(feature = "parse")]
pub use note::parse_note_file;
pub use note::{
    LinkChange, NOTE_NAME_MAX, NOTE_SCHEME, NOTE_TYPES, NoteLink, NoteNameError, NoteSpec,
    NoteType, NoteWritten, StaleLink, check_note_name, note_link, repo_path,
};
pub use perf::{Better, Metric, Performance, Value};
pub use queue::{EntryState, PlanGraph, QueueEntry};
pub use record::{Origin, Record, nodes_from_records};
pub use register::RegisterEntry;
pub use spec::{Description, NodeSpec, Status};
pub use view::{Direction, Expand, Layout, Shape, ViewSpec, VisEdge, VisItem, Visible};

/// What the preprocessor embeds in a page and the viewer reads.
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct Payload {
    pub nodes: Vec<Node>,
}
