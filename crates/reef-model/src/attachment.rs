//! A node's attachments: the screenshots and asciinema casts kept with it
//!
//! A node's markdown names one of its own attachments as `attach:<name>`, the way it names a
//! node as `node:<ID>`, and a criterion names those that show it met in its `evidence`. An
//! attachment is a PNG or JPEG image, drawn inline, or an asciicast, as `asciinema rec` writes
//! it, played in place. Its name says which by its extension, and its bytes must agree.

use serde::{Deserialize, Serialize};
use std::fmt;

/// The scheme a node's markdown names one of its attachments by, as `attach:shot.png`
pub const ATTACH_SCHEME: &str = "attach:";

/// The most bytes one attachment may hold
///
/// Each is kept inline in shoal's bucket, as a row its shards hold, so the cap keeps one well
/// under a frame (64 MiB by default) while a full-page screenshot or a long cast still fits.
pub const ATTACHMENT_MAX: usize = 8 << 20;

/// The most characters an attachment's name may hold
pub const ATTACHMENT_NAME_MAX: usize = 100;

/// What an attachment is, which its name's extension says and its bytes must agree with
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AttachmentKind {
    /// A PNG image, named `.png`
    Png,
    /// A JPEG image, named `.jpg` or `.jpeg`
    Jpeg,
    /// An asciinema cast, named `.cast`, in asciicast's version 2 or 3
    Cast,
}

impl AttachmentKind {
    /// The kind a name's extension says, if it names one
    ///
    /// # Arguments
    ///
    /// * `name` - The attachment's name
    ///
    /// # Examples
    ///
    /// ```
    /// use reef_model::AttachmentKind;
    ///
    /// assert_eq!(AttachmentKind::of_name("shot.PNG"), Some(AttachmentKind::Png));
    /// assert_eq!(AttachmentKind::of_name("run.cast"), Some(AttachmentKind::Cast));
    /// assert_eq!(AttachmentKind::of_name("notes.txt"), None);
    /// ```
    pub fn of_name(name: &str) -> Option<AttachmentKind> {
        // the extension is what follows the last `.`, in any case
        let (_, extension) = name.rsplit_once('.')?;
        match extension.to_ascii_lowercase().as_str() {
            "png" => Some(AttachmentKind::Png),
            "jpg" | "jpeg" => Some(AttachmentKind::Jpeg),
            "cast" => Some(AttachmentKind::Cast),
            _ => None,
        }
    }

    /// The kind some bytes are, by what they begin with, if they are one reef keeps
    ///
    /// A cast is told by its first line, a JSON object naming asciicast's version 2 or 3.
    ///
    /// # Arguments
    ///
    /// * `bytes` - The attachment's bytes
    ///
    /// # Examples
    ///
    /// ```
    /// use reef_model::AttachmentKind;
    ///
    /// let png = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR";
    /// assert_eq!(AttachmentKind::sniff(png), Some(AttachmentKind::Png));
    /// let cast = b"{\"version\": 2, \"width\": 80, \"height\": 24}\n[0.5, \"o\", \"hi\"]\n";
    /// assert_eq!(AttachmentKind::sniff(cast), Some(AttachmentKind::Cast));
    /// assert_eq!(AttachmentKind::sniff(b"plain text"), None);
    /// ```
    pub fn sniff(bytes: &[u8]) -> Option<AttachmentKind> {
        // the images by their signatures
        if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
            return Some(AttachmentKind::Png);
        }
        if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
            return Some(AttachmentKind::Jpeg);
        }
        // a cast by its header, the first line
        let header = bytes.split(|byte| *byte == b'\n').next()?;
        let header: serde_json::Value = serde_json::from_slice(header).ok()?;
        match header.get("version").and_then(serde_json::Value::as_u64) {
            Some(2 | 3) => Some(AttachmentKind::Cast),
            _ => None,
        }
    }

    /// The media type it is served as
    pub fn content_type(self) -> &'static str {
        match self {
            AttachmentKind::Png => "image/png",
            AttachmentKind::Jpeg => "image/jpeg",
            AttachmentKind::Cast => "application/x-asciicast",
        }
    }

    /// Whether it is an image, drawn inline, rather than a cast, played in place
    pub fn is_image(self) -> bool {
        !matches!(self, AttachmentKind::Cast)
    }

    /// Its name in a listing and in markup
    pub fn as_str(self) -> &'static str {
        match self {
            AttachmentKind::Png => "png",
            AttachmentKind::Jpeg => "jpeg",
            AttachmentKind::Cast => "cast",
        }
    }
}

/// Why an attachment was refused
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AttachmentError {
    /// A name that is empty, too long, holds a character names can't, or has no kind's extension
    Name(String),
    /// Bytes that are not the kind the name says
    Kind {
        /// The attachment's name
        name: String,
        /// The kind its name says
        named: AttachmentKind,
        /// The kind its bytes are, if they are one reef keeps
        found: Option<AttachmentKind>,
    },
    /// Bytes past [`ATTACHMENT_MAX`]
    TooLarge {
        /// The attachment's name
        name: String,
        /// How many bytes it holds
        size: usize,
    },
}

impl fmt::Display for AttachmentError {
    /// Say what was refused and the rule it broke
    ///
    /// # Arguments
    ///
    /// * `f` - The formatter to write to
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            AttachmentError::Name(name) => write!(
                f,
                "attachment name `{name}` is not 1 to {ATTACHMENT_NAME_MAX} ASCII letters, digits, `.`, `_` or `-`, \
                 starting with a letter or digit and ending `.png`, `.jpg`, `.jpeg` or `.cast`"
            ),
            AttachmentError::Kind {
                name,
                named,
                found: Some(found),
            } => write!(
                f,
                "`{name}` is named as a {} but its bytes are a {}",
                named.as_str(),
                found.as_str()
            ),
            AttachmentError::Kind {
                name,
                named,
                found: None,
            } => write!(
                f,
                "`{name}` is named as a {} but its bytes are no PNG, JPEG or asciicast",
                named.as_str()
            ),
            AttachmentError::TooLarge { name, size } => write!(
                f,
                "`{name}` holds {size} bytes, past the {} MiB an attachment may hold",
                ATTACHMENT_MAX >> 20
            ),
        }
    }
}

impl std::error::Error for AttachmentError {}

/// Check an attachment's name, and say the kind it names
///
/// # Arguments
///
/// * `name` - The attachment's name
///
/// # Examples
///
/// ```
/// use reef_model::{AttachmentKind, check_attachment_name};
///
/// assert_eq!(check_attachment_name("c133-sidebar.png"), Ok(AttachmentKind::Png));
/// assert!(check_attachment_name("../shot.png").is_err());
/// assert!(check_attachment_name("notes.txt").is_err());
/// ```
pub fn check_attachment_name(name: &str) -> Result<AttachmentKind, AttachmentError> {
    // a name starts with a letter or digit
    let starts_well = name
        .chars()
        .next()
        .is_some_and(|c| c.is_ascii_alphanumeric());
    // holds only letters, digits, `.`, `_` and `-`, so it is one segment of a path
    let chars_ok = name
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'));
    // and ends in a kind's extension
    let kind = AttachmentKind::of_name(name);
    match kind {
        Some(kind) if starts_well && chars_ok && name.len() <= ATTACHMENT_NAME_MAX => Ok(kind),
        _ => Err(AttachmentError::Name(name.to_string())),
    }
}

/// Check an attachment's name and bytes together: its size, and that its bytes are the kind its
/// name says
///
/// # Arguments
///
/// * `name` - The attachment's name
/// * `bytes` - Its bytes
///
/// # Examples
///
/// ```
/// use reef_model::{AttachmentKind, check_attachment};
///
/// let png = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR";
/// assert_eq!(check_attachment("shot.png", png), Ok(AttachmentKind::Png));
/// assert!(check_attachment("run.cast", png).is_err());
/// ```
pub fn check_attachment(name: &str, bytes: &[u8]) -> Result<AttachmentKind, AttachmentError> {
    // the name says the kind
    let named = check_attachment_name(name)?;
    // which may hold no more than the cap
    if bytes.len() > ATTACHMENT_MAX {
        return Err(AttachmentError::TooLarge {
            name: name.to_string(),
            size: bytes.len(),
        });
    }
    // and whose bytes must be that kind
    let found = AttachmentKind::sniff(bytes);
    if found != Some(named) {
        return Err(AttachmentError::Kind {
            name: name.to_string(),
            named,
            found,
        });
    }
    Ok(named)
}

/// The attachment a link names, if it names one: the name after `attach:`
///
/// # Arguments
///
/// * `link` - The link's destination as written
///
/// # Examples
///
/// ```
/// use reef_model::attachment_link;
///
/// assert_eq!(attachment_link("attach:shot.png"), Some("shot.png"));
/// assert_eq!(attachment_link("shot.png"), None);
/// ```
pub fn attachment_link(link: &str) -> Option<&str> {
    link.trim().strip_prefix(ATTACH_SCHEME)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_keep_to_the_rule() {
        // a name of each kind
        assert_eq!(check_attachment_name("a.jpeg"), Ok(AttachmentKind::Jpeg));
        assert_eq!(check_attachment_name("A_1-b.JPG"), Ok(AttachmentKind::Jpeg));
        // but none that leaves its node's folder, hides itself or has no kind
        for bad in [
            "", ".png", "-a.png", "a/b.png", "a b.png", "a.svg", "png", "a.png/",
        ] {
            assert!(check_attachment_name(bad).is_err(), "{bad}");
        }
        // nor one past the longest
        let long = format!("{}.png", "a".repeat(ATTACHMENT_NAME_MAX));
        assert!(check_attachment_name(&long).is_err());
    }

    #[test]
    fn bytes_must_be_the_kind_named() {
        // a cast of version 3 is a cast
        let cast =
            b"{\"version\": 3, \"term\": {\"cols\": 80, \"rows\": 24}}\n[0.1, \"o\", \"x\"]\n";
        assert_eq!(check_attachment("run.cast", cast), Ok(AttachmentKind::Cast));
        // but version 1, a whole JSON file, is not
        let old = b"{\"version\": 1, \"stdout\": []}";
        assert_eq!(AttachmentKind::sniff(old), None);
        // a JPEG named as a PNG is refused, naming both
        let jpeg = [0xFF, 0xD8, 0xFF, 0xE0];
        let refused = check_attachment("shot.png", &jpeg).unwrap_err();
        assert_eq!(
            refused.to_string(),
            "`shot.png` is named as a png but its bytes are a jpeg"
        );
        // and so is one past the cap
        let mut big = b"\x89PNG\r\n\x1a\n".to_vec();
        big.resize(ATTACHMENT_MAX + 1, 0);
        assert!(matches!(
            check_attachment("big.png", &big),
            Err(AttachmentError::TooLarge { .. })
        ));
        // while one at the cap is kept
        big.truncate(ATTACHMENT_MAX);
        assert_eq!(check_attachment("big.png", &big), Ok(AttachmentKind::Png));
    }
}
