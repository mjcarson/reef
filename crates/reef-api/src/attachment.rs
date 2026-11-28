//! A node's attachments: the screenshots and asciinema casts kept with it (C133)
//!
//! An attachment's bytes are written whole by a `PUT` of them, under the name its node's
//! markdown and criteria name it by, and read back by a `GET`. Its name says its kind, which its
//! bytes must agree with, and it holds at most [`ATTACHMENT_MAX`] bytes. A put of a name a node
//! has already replaces it. A removal of one its node's text or evidence names is refused with
//! check's messages, an answer and not a failure, as a page edit's is.

use crate::user::Author;
use reef_model::Diagnostic;
pub use reef_model::{ATTACHMENT_MAX, AttachmentKind};
use serde::{Deserialize, Serialize};

/// One of a node's attachments, as a listing tells it
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Attachment {
    /// The id of the node it is attached to
    pub node: String,
    /// Its name, which its node's markdown and criteria name it by
    pub name: String,
    /// What it is
    pub kind: AttachmentKind,
    /// How many bytes it holds
    pub size: u64,
    /// The SHA-256 of its bytes, in lowercase hex, which its `ETag` is
    pub sha256: String,
    /// Who attached it
    #[serde(default)]
    pub author: Author,
    /// When it was attached, in milliseconds since the Unix epoch
    pub at: u64,
}

/// A node's attachments, or a plan's, in the order they are kept: by node, then by name
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AttachmentListing {
    /// Each attachment
    pub attachments: Vec<Attachment>,
}

/// What came of a put of an attachment
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Attached {
    /// The attachment as it is now kept
    pub attachment: Attachment,
    /// Whether it took the place of one of the same name
    pub replaced: bool,
}

/// What came of a removal of an attachment
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Detached {
    /// The attachment was removed
    Removed,
    /// Its node's text or evidence names it, so nothing was removed
    Refused(Vec<Diagnostic>),
}
