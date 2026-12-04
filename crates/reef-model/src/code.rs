//! The code a note or a page section is tied to (C187): `code:` links, the items they name and
//! what each tie was stamped with when it was written
//!
//! - **A link names an item by its file and its name in it:**
//!   `code:crates/reef/src/outline/rust.rs::Rust::items`. The first `::` ends the file, and a
//!   file alone names its own module, whose name is empty. `<T as Trait>::m` picks a trait's
//!   method on a type, `T::Variant` or `T::field` one member of a type, and `?body` asks the tie
//!   to watch the item's body as well as its signature.
//! - **The name is percent-decoded,** so a markdown link can write `<T%20as%20Trait>::m`, which
//!   can't hold a space, while a note's `links:` writes the spaces as they are.
//! - **A tie keeps both of its item's fingerprints** whatever it watches, with its kind and its
//!   name as resolved, so a later judge can tell a body that moved from one that changed.

use serde::{Deserialize, Serialize};
use std::fmt;

use crate::note::repo_path;

/// The scheme markdown and a note's links name an item of code by, as
/// `code:src/lib.rs::Rust::items`
pub const CODE_SCHEME: &str = "code:";

/// The query that asks a tie to watch its item's body as well as its signature
const BODY_QUERY: &str = "body";

/// A hash of an item's tokens, as tree-sitter reads them, comments and attributes dropped
///
/// It is the first 8 bytes of a SHA-256, so it is the same on every build and every machine,
/// and it is written as 16 hex digits.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Default)]
pub struct Fingerprint(pub u64);

impl fmt::Display for Fingerprint {
    /// Writes the fingerprint as 16 hex digits
    ///
    /// # Arguments
    ///
    /// * `f` - The formatter to write to
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:016x}", self.0)
    }
}

impl std::str::FromStr for Fingerprint {
    type Err = String;

    /// Reads a fingerprint from its 16 hex digits
    ///
    /// # Arguments
    ///
    /// * `text` - The fingerprint's digits
    ///
    /// # Examples
    ///
    /// ```
    /// use reef_model::code::Fingerprint;
    ///
    /// let print: Fingerprint = "00000000000000ff".parse().unwrap();
    /// assert_eq!(print, Fingerprint(255));
    /// assert_eq!(print.to_string(), "00000000000000ff");
    /// assert!("ff".parse::<Fingerprint>().is_err());
    /// ```
    fn from_str(text: &str) -> Result<Self, Self::Err> {
        // exactly 16 hex digits, as one is written
        if text.len() != 16 {
            return Err(format!("a fingerprint is 16 hex digits, not `{text}`"));
        }
        u64::from_str_radix(text, 16)
            .map(Fingerprint)
            .map_err(|_| format!("a fingerprint is 16 hex digits, not `{text}`"))
    }
}

impl Serialize for Fingerprint {
    /// Writes the fingerprint as its 16 hex digits
    ///
    /// # Arguments
    ///
    /// * `serializer` - Where it is written
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(self)
    }
}

impl<'de> Deserialize<'de> for Fingerprint {
    /// Reads the fingerprint from its 16 hex digits
    ///
    /// # Arguments
    ///
    /// * `deserializer` - Where it is read from
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        // read the digits, then parse them
        let text = String::deserialize(deserializer)?;
        text.parse().map_err(serde::de::Error::custom)
    }
}

/// What kind of code an item is
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ItemKind {
    /// A struct's definition
    Struct,
    /// An enum's definition
    Enum,
    /// A union's definition
    Union,
    /// A trait's definition
    Trait,
    /// An impl block's own lines: its head, its closing brace and any line no member holds
    Impl,
    /// A function, or a method of an impl or a trait
    Fn,
    /// A constant
    Const,
    /// A static
    Static,
    /// A type alias, or an associated type
    Type,
    /// A macro's definition, or a macro called where an item goes
    Macro,
    /// An inline module's own lines
    Mod,
    /// One variant of an enum, which a commit's code keeps as an item of its own (C186)
    Variant,
    /// One named field of a struct or a union, which a commit's code keeps as an item of its own
    Field,
    /// A kind a newer grammar names, which this build doesn't know
    #[serde(other)]
    Other,
}

impl ItemKind {
    /// The kind as a file's outline labels it
    ///
    /// # Examples
    ///
    /// ```
    /// use reef_model::code::ItemKind;
    ///
    /// assert_eq!(ItemKind::Struct.label(), "struct");
    /// assert_eq!(ItemKind::Fn.label(), "fn");
    /// ```
    pub fn label(self) -> &'static str {
        match self {
            ItemKind::Struct => "struct",
            ItemKind::Enum => "enum",
            ItemKind::Union => "union",
            ItemKind::Trait => "trait",
            ItemKind::Impl => "impl",
            ItemKind::Fn => "fn",
            ItemKind::Const => "const",
            ItemKind::Static => "static",
            ItemKind::Type => "type",
            ItemKind::Macro => "macro",
            ItemKind::Mod => "mod",
            ItemKind::Variant => "variant",
            ItemKind::Field => "field",
            ItemKind::Other => "item",
        }
    }

    /// Whether items of this kind head a group of their own members: a type, a trait or a
    /// module
    pub fn owns(self) -> bool {
        matches!(
            self,
            ItemKind::Struct | ItemKind::Enum | ItemKind::Union | ItemKind::Trait | ItemKind::Mod
        )
    }
}

/// One item of code a `code:` link names: its file, its name in it and what the tie watches
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct CodeLink {
    /// The file's path from the repo's root, as [`repo_path`] reads it
    pub path: String,
    /// The item's name in its file, percent-decoded, or empty for the file's own module
    pub name: String,
    /// Whether the tie watches the item's body as well as its signature
    pub body: bool,
}

/// Why a `code:` link doesn't read
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CodeLinkError {
    /// The link as written
    pub link: String,
    /// What is wrong with it
    pub why: String,
}

impl fmt::Display for CodeLinkError {
    /// Says which link doesn't read and why
    ///
    /// # Arguments
    ///
    /// * `f` - The formatter to write to
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "the link `{}` doesn't read: {}", self.link, self.why)
    }
}

impl std::error::Error for CodeLinkError {}

impl CodeLink {
    /// Reads a `code:` link: `code:<path>[::<name>][?body]`
    ///
    /// # Arguments
    ///
    /// * `link` - The link as written, its scheme included
    ///
    /// # Examples
    ///
    /// ```
    /// use reef_model::code::CodeLink;
    ///
    /// let link = CodeLink::parse("code:src/lib.rs::<Rust%20as%20Grammar>::items?body").unwrap();
    /// assert_eq!(link.path, "src/lib.rs");
    /// assert_eq!(link.name, "<Rust as Grammar>::items");
    /// assert!(link.body);
    /// // a file alone names its own module
    /// assert_eq!(CodeLink::parse("code:src/lib.rs").unwrap().name, "");
    /// assert!(CodeLink::parse("code:src/lib.rs?sig").is_err());
    /// ```
    pub fn parse(link: &str) -> Result<CodeLink, CodeLinkError> {
        // a link is read as written, less the space around it
        let written = link.trim();
        let refuse = |why: &str| CodeLinkError {
            link: written.to_string(),
            why: why.to_string(),
        };
        let Some(rest) = written.strip_prefix(CODE_SCHEME) else {
            return Err(refuse("it doesn't start with `code:`"));
        };
        // the query, which only asks for the body
        let (rest, body) = match rest.split_once('?') {
            Some((rest, BODY_QUERY)) => (rest, true),
            Some((_, query)) => {
                return Err(refuse(&format!(
                    "its query `?{query}` is none a tie takes: only `?body` is"
                )));
            }
            None => (rest, false),
        };
        // the file, up to the first `::`, then the item's name
        let (path, name) = match rest.split_once("::") {
            Some((path, name)) => (path, Some(name)),
            None => (rest, None),
        };
        let path = decode(path).map_err(|why| refuse(&why))?;
        if path.contains('#') {
            return Err(refuse(
                "its file holds a `#`, which names no file of the repo",
            ));
        }
        let Some(path) = repo_path(&path) else {
            return Err(refuse(
                "it names no file within the repo: write its path from the repo's root",
            ));
        };
        // a name written is one, and a file alone names its own module
        let name = match name {
            Some(name) => {
                let name = decode(name).map_err(|why| refuse(&why))?;
                if name.trim().is_empty() {
                    return Err(refuse(
                        "it names no item after its `::`: leave the `::` out to name the file's \
                         own module",
                    ));
                }
                if name.chars().any(char::is_control) {
                    return Err(refuse("its name holds a control character"));
                }
                name
            }
            None => String::new(),
        };
        Ok(CodeLink {
            path: path.to_string(),
            name,
            body,
        })
    }

    /// The link that names another item of the same file, watching what this one does
    ///
    /// # Arguments
    ///
    /// * `name` - The other item's name in the file
    ///
    /// # Examples
    ///
    /// ```
    /// use reef_model::code::CodeLink;
    ///
    /// let link = CodeLink::parse("code:src/lib.rs::S::n?body").unwrap();
    /// assert_eq!(link.named("S::m").to_string(), "code:src/lib.rs::S::m?body");
    /// ```
    pub fn named(&self, name: &str) -> CodeLink {
        CodeLink {
            path: self.path.clone(),
            name: name.to_string(),
            body: self.body,
        }
    }

    /// The print this link's tie watches of an item: its every token's for a `?body` tie, else
    /// its signature's
    ///
    /// # Arguments
    ///
    /// * `sig` - The item's signature print
    /// * `body` - The item's every token's print
    ///
    /// # Examples
    ///
    /// ```
    /// use reef_model::code::{CodeLink, Fingerprint};
    ///
    /// let sig = CodeLink::parse("code:src/lib.rs::f").unwrap();
    /// let body = CodeLink::parse("code:src/lib.rs::f?body").unwrap();
    /// assert_eq!(sig.watched(Fingerprint(1), Fingerprint(2)), Fingerprint(1));
    /// assert_eq!(body.watched(Fingerprint(1), Fingerprint(2)), Fingerprint(2));
    /// ```
    pub fn watched(&self, sig: Fingerprint, body: Fingerprint) -> Fingerprint {
        match self.body {
            true => body,
            false => sig,
        }
    }
}

impl fmt::Display for CodeLink {
    /// Writes the link so it can be pasted into markdown or a note's links alike, each space of
    /// its name as `%20`
    ///
    /// # Arguments
    ///
    /// * `f` - The formatter to write to
    ///
    /// # Examples
    ///
    /// ```
    /// use reef_model::code::CodeLink;
    ///
    /// let link = CodeLink::parse("code:src/lib.rs::<A as Tr>::m").unwrap();
    /// assert_eq!(link.to_string(), "code:src/lib.rs::<A%20as%20Tr>::m");
    /// ```
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // the file, then the item named in it, if one is
        write!(f, "{CODE_SCHEME}{}", encode(&self.path))?;
        if !self.name.is_empty() {
            write!(f, "::{}", encode(&self.name))?;
        }
        // and what it watches beyond the signature
        if self.body {
            write!(f, "?{BODY_QUERY}")?;
        }
        Ok(())
    }
}

/// Whether a link is a `code:` link, by its scheme alone
///
/// # Arguments
///
/// * `link` - The link as written
///
/// # Examples
///
/// ```
/// use reef_model::code::is_code_link;
///
/// assert!(is_code_link(" code:src/lib.rs::S "));
/// assert!(!is_code_link("node:C1"));
/// ```
pub fn is_code_link(link: &str) -> bool {
    link.trim().starts_with(CODE_SCHEME)
}

/// Percent-decodes part of a link, refusing a `%` that isn't followed by two hex digits or bytes
/// that aren't UTF-8
///
/// # Arguments
///
/// * `text` - The part as written
fn decode(text: &str) -> Result<String, String> {
    // nothing to decode leaves the text as it is
    if !text.contains('%') {
        return Ok(text.to_string());
    }
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        // each `%` and the two hex digits after it are one byte
        if bytes[at] == b'%' {
            let digits = text
                .get(at + 1..at + 3)
                .and_then(|digits| u8::from_str_radix(digits, 16).ok());
            let Some(byte) = digits else {
                return Err("a `%` in it isn't followed by two hex digits".to_string());
            };
            out.push(byte);
            at += 3;
        } else {
            out.push(bytes[at]);
            at += 1;
        }
    }
    String::from_utf8(out).map_err(|_| "its `%` escapes aren't UTF-8".to_string())
}

/// Encodes the characters a markdown link can't hold as written: a space, a `%`, a `?` and
/// parentheses
///
/// # Arguments
///
/// * `text` - The part to write
fn encode(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            ' ' => out.push_str("%20"),
            '%' => out.push_str("%25"),
            '?' => out.push_str("%3F"),
            '(' => out.push_str("%28"),
            ')' => out.push_str("%29"),
            c => out.push(c),
        }
    }
    out
}

/// One tie's stamp: the item its link named when it was written, its kind and both of its
/// fingerprints, whichever the tie watches
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Tie {
    /// The item's name in its file, as the link resolved to it, such as
    /// `<Rust as Grammar>::items` for `Rust::items`
    pub name: String,
    /// What kind of item it is
    pub kind: ItemKind,
    /// The fingerprint of its interface
    pub sig: Fingerprint,
    /// The fingerprint of its every token
    pub body: Fingerprint,
    /// The commit this tie alone was stamped at, where it was confirmed apart from its section
    /// or note, else `None` for theirs (C191)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub commit: Option<String>,
}

/// One tie as a reader sees it beside its section or its note: the item it names and how that
/// changed since it was stamped, if it did (C191)
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct TiedItem {
    /// The tie's link as written
    pub link: String,
    /// The item's name in its file, as its stamp resolved it
    pub name: String,
    /// What kind of item it is
    pub kind: ItemKind,
    /// Its file's path from the repo's root
    pub path: String,
    /// How its item changed since it was stamped, or `None` where it is fresh
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub change: Option<TieChange>,
}

impl TiedItem {
    /// A tie as a reader sees it, flagged with the change judging found, if any
    ///
    /// # Arguments
    ///
    /// * `link` - The tie's link as written
    /// * `stamp` - Its stamp
    /// * `flagged` - The flags judging found among its section's or note's ties
    ///
    /// # Examples
    ///
    /// ```
    /// use reef_model::{FlaggedTie, Fingerprint, ItemKind, Tie, TieChange, TiedItem};
    ///
    /// let stamp = Tie { name: "S::m".into(), kind: ItemKind::Fn, sig: Fingerprint(1), body: Fingerprint(2), commit: None };
    /// let flags = [FlaggedTie { link: "code:src/a.rs::S::m".into(), change: TieChange::Changed }];
    /// let item = TiedItem::new("code:src/a.rs::S::m", &stamp, &flags);
    /// assert_eq!((item.path.as_str(), item.change), ("src/a.rs", Some(TieChange::Changed)));
    /// ```
    pub fn new(link: &str, stamp: &Tie, flagged: &[FlaggedTie]) -> Self {
        // the file the link names, which a stamp's link always parses to
        let path = CodeLink::parse(link)
            .map(|parsed| parsed.path)
            .unwrap_or_default();
        let change = flagged
            .iter()
            .find(|flag| flag.link == link)
            .map(|flag| flag.change.clone());
        TiedItem {
            link: link.to_string(),
            name: stamp.name.clone(),
            kind: stamp.kind,
            path,
            change,
        }
    }
}

/// The tied items of one section of a page, or of a note's page under the anchor `""`, as the
/// app lists them beside it (C191)
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct SectionCode {
    /// The section's anchor, or `""` for the text before a page's first heading or a note
    pub anchor: String,
    /// The section's heading, or the note's name
    pub title: String,
    /// Each tie, in the order of their links
    pub items: Vec<TiedItem>,
}

impl SectionCode {
    /// How many of its items are flagged
    pub fn flagged(&self) -> usize {
        self.items
            .iter()
            .filter(|item| item.change.is_some())
            .count()
    }
}

/// How a tie's item at a plan's newest ingested commit differs from what its stamp holds (C188)
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "change", rename_all = "kebab-case")]
pub enum TieChange {
    /// The item is there, but what the tie watches of it isn't what was stamped
    Changed,
    /// No item is at the tie's path any more, and none was found in its place
    Gone,
    /// No item is at the tie's path any more, but one found elsewhere is offered as its place
    Moved {
        /// The link to the item found, watching what the tie does
        to: String,
    },
}

impl fmt::Display for TieChange {
    /// Writes the change as a listing says it after the link: `changed`, `gone` or
    /// `moved to <link>`
    ///
    /// # Arguments
    ///
    /// * `f` - The formatter to write to
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            TieChange::Changed => f.write_str("changed"),
            TieChange::Gone => f.write_str("gone"),
            TieChange::Moved { to } => write!(f, "moved to {to}"),
        }
    }
}

/// A tie whose item changed, went or moved since it was stamped, so its section may no longer
/// hold (C188)
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct FlaggedTie {
    /// The tie's link as written
    pub link: String,
    /// How its item differs from its stamp
    #[serde(flatten)]
    pub change: TieChange,
}

impl fmt::Display for FlaggedTie {
    /// Writes the link and how its item changed, as `code:src/a.rs::f changed`
    ///
    /// # Arguments
    ///
    /// * `f` - The formatter to write to
    ///
    /// # Examples
    ///
    /// ```
    /// use reef_model::code::{FlaggedTie, TieChange};
    ///
    /// let moved = FlaggedTie {
    ///     link: "code:src/a.rs::f".into(),
    ///     change: TieChange::Moved { to: "code:src/b.rs::f".into() },
    /// };
    /// assert_eq!(moved.to_string(), "code:src/a.rs::f moved to code:src/b.rs::f");
    /// ```
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} {}", self.link, self.change)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Reads a link, failing the test if it doesn't read
    ///
    /// # Arguments
    ///
    /// * `link` - The link as written
    fn read(link: &str) -> CodeLink {
        CodeLink::parse(link).unwrap_or_else(|error| panic!("{error}"))
    }

    /// A `code:` link parses: a method, a trait's method raw and encoded, a variant, a field, a
    /// body asked for and a file alone, while a malformed one is refused
    #[test]
    fn a_code_link_parses() {
        // a method of a type
        let method = read("code:crates/reef/src/outline/rust.rs::Rust::items");
        assert_eq!(method.path, "crates/reef/src/outline/rust.rs");
        assert_eq!(method.name, "Rust::items");
        assert!(!method.body);
        // a trait's method on a type, as a note writes it and as markdown must
        let raw = read("code:src/lib.rs::<Rust as Grammar>::items");
        let encoded = read("code:src/lib.rs::<Rust%20as%20Grammar>::items");
        assert_eq!(raw, encoded);
        assert_eq!(raw.name, "<Rust as Grammar>::items");
        // a variant and a field, each one member of its type
        assert_eq!(
            read("code:src/lib.rs::Edited::Promoted").name,
            "Edited::Promoted"
        );
        assert_eq!(read("code:src/lib.rs::S::field").name, "S::field");
        // the body asked for
        let body = read(" code:./src/lib.rs::S::m?body ");
        assert_eq!(body.path, "src/lib.rs");
        assert!(body.body);
        // a file alone names its module
        let file = read("code:src/lib.rs");
        assert_eq!((file.name.as_str(), file.body), ("", false));
        assert!(read("code:src/lib.rs?body").body);
        // and each reads back as it is written, its spaces encoded
        for link in [
            "code:src/lib.rs::Rust::items",
            "code:src/lib.rs::<Rust%20as%20Grammar>::items?body",
            "code:src/lib.rs",
            "code:src/lib.rs::f#2",
        ] {
            assert_eq!(read(link).to_string(), link);
            assert_eq!(read(&read(link).to_string()), read(link));
        }
        // while a malformed link is refused, saying why
        for (bad, why) in [
            ("node:C1", "code:"),
            ("code:", "no file"),
            ("code:src/lib.rs::", "no item"),
            ("code:src/lib.rs::S::m?sig", "?sig"),
            ("code:src/lib.rs::S?", "query"),
            ("code:/etc/hosts::x", "no file"),
            ("code:../a.rs::x", "no file"),
            ("code:src/lib.rs#L4::x", "#"),
            ("code:src/lib.rs::S%2", "%"),
            ("code:src/lib.rs::S%ff", "UTF-8"),
        ] {
            let error = CodeLink::parse(bad).unwrap_err();
            assert!(error.to_string().contains(why), "{bad}: {error}");
        }
    }

    /// A tie reads back as written, its fingerprints as hex and its kind as its label
    #[test]
    fn a_tie_reads_back() {
        let tie = Tie {
            name: "Edited::Promoted".to_string(),
            kind: ItemKind::Variant,
            sig: Fingerprint(1),
            body: Fingerprint(2),
            commit: None,
        };
        let json = serde_json::to_string(&tie).unwrap();
        assert_eq!(
            json,
            r#"{"name":"Edited::Promoted","kind":"variant","sig":"0000000000000001","body":"0000000000000002"}"#
        );
        assert_eq!(serde_json::from_str::<Tie>(&json).unwrap(), tie);
        // and one confirmed apart from its section keeps its own commit (C191)
        let confirmed = Tie {
            commit: Some("a".repeat(40)),
            ..tie
        };
        let json = serde_json::to_string(&confirmed).unwrap();
        assert!(
            json.ends_with(&format!(r#","commit":"{}"}}"#, "a".repeat(40))),
            "{json}"
        );
        assert_eq!(serde_json::from_str::<Tie>(&json).unwrap(), confirmed);
    }

    /// A flagged tie reads back as written, its change a tag beside its link (C188)
    #[test]
    fn a_flagged_tie_reads_back() {
        let flags = [
            FlaggedTie {
                link: "code:src/a.rs::f".to_string(),
                change: TieChange::Changed,
            },
            FlaggedTie {
                link: "code:src/a.rs::g".to_string(),
                change: TieChange::Moved {
                    to: "code:src/b.rs::g".to_string(),
                },
            },
        ];
        let json = serde_json::to_string(&flags).unwrap();
        assert_eq!(
            json,
            r#"[{"link":"code:src/a.rs::f","change":"changed"},{"link":"code:src/a.rs::g","change":"moved","to":"code:src/b.rs::g"}]"#
        );
        assert_eq!(
            serde_json::from_str::<Vec<FlaggedTie>>(&json).unwrap(),
            flags
        );
        assert_eq!(flags[0].to_string(), "code:src/a.rs::f changed");
    }
}
