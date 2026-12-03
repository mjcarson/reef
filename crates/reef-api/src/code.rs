//! A commit's code as central reef keeps it (C186): each file's items by the file's git blob, and
//! each commit's files, so the service shows, judges and graphs code with no repo of its own
//!
//! - **Content by blob.** A file's text and its items are kept once for its blob, so two commits
//!   that share a file share its rows, and an ingest sends only the blobs the service lacks.
//! - **Place by commit.** A file's module path depends on where it sits, not on what it holds,
//!   so a commit keeps each of its files' paths, blobs and module paths.
//! - **An item's crate path** is its file's module path then its own name in the file, such as
//!   `reef::outline::rust::Rust::items` ([`CodeItem::path`]).
//! - **A walker's version** ([`CODE_VERSION`]) keys each blob's items, so a walker that finds or
//!   prints differently sends its blobs again rather than read what an older one kept.

use serde::{Deserialize, Serialize};

use crate::outline::{ItemKind, Span};
use crate::user::Author;

/// The version of the walker that finds a file's items and prints them, which keys the items
/// kept for a blob, so a walker that changes sends its blobs again
pub const CODE_VERSION: u32 = 1;

/// The most text a file's blob keeps, past which it is kept unread, as a file's outline is
pub const CODE_TEXT_MAX: usize = 1 << 20;

/// The most blob text an ingest sends in one request, well under the route's body limit
pub const CODE_BATCH_BYTES: usize = 8 << 20;

/// A hash of an item's tokens, as tree-sitter reads them, comments and attributes dropped
///
/// It is the first 8 bytes of a SHA-256, so it is the same on every build and every machine,
/// and it is written as 16 hex digits.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Default)]
pub struct Fingerprint(pub u64);

impl std::fmt::Display for Fingerprint {
    /// Writes the fingerprint as 16 hex digits
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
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
    /// use reef_api::code::Fingerprint;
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

/// One item of a file's code, as an ingest finds it
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CodeItem {
    /// Its name in its file, unique there: `Rust` for a type, `Rust::items` for a member,
    /// `<Rust as Grammar>::items` for a trait's method on a type, `Edited::Promoted` for a
    /// variant or a field, `tests::works` for a fn in an inline module, `impl Grammar for Rust`
    /// for an impl block, and empty for the file's own module; a name the file repeats ends
    /// with `#2`, `#3` and so on
    pub name: String,
    /// What kind of item it is
    pub kind: ItemKind,
    /// The type, trait or module it is a member of, if any
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub owner: Option<String>,
    /// The trait the impl it sits in implements, as written, if it sits in one
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub via: Option<String>,
    /// The lines it spans, its attributes and the doc comments above it included
    pub span: Span,
    /// The fingerprint of its interface: a fn's all but its block, a struct's head and public
    /// fields, a constant's name and type, and so on
    pub sig: Fingerprint,
    /// The fingerprint of its every token
    pub body: Fingerprint,
}

impl CodeItem {
    /// Its name with a trait's method on a type written as the type's, `T::m` for `<T as Tr>::m`
    ///
    /// # Examples
    ///
    /// ```
    /// use reef_api::code::{CodeItem, Fingerprint};
    /// use reef_api::outline::{ItemKind, Span};
    ///
    /// let item = |name: &str| CodeItem {
    ///     name: name.to_string(),
    ///     kind: ItemKind::Fn,
    ///     owner: None,
    ///     via: None,
    ///     span: Span { start: 1, end: 1 },
    ///     sig: Fingerprint(0),
    ///     body: Fingerprint(0),
    /// };
    /// assert_eq!(item("<Rust as Grammar>::items").plain(), "Rust::items");
    /// assert_eq!(item("<B as From<A>>::from#2").plain(), "B::from#2");
    /// assert_eq!(item("Rust::items").plain(), "Rust::items");
    /// ```
    pub fn plain(&self) -> String {
        plain(&self.name)
    }

    /// Its path within its crate: its file's module path, then its plain name
    ///
    /// # Arguments
    ///
    /// * `module` - Its file's module path, such as `reef::outline::rust`
    ///
    /// # Examples
    ///
    /// ```
    /// use reef_api::code::{CodeItem, Fingerprint};
    /// use reef_api::outline::{ItemKind, Span};
    ///
    /// let item = |name: &str| CodeItem {
    ///     name: name.to_string(),
    ///     kind: ItemKind::Fn,
    ///     owner: None,
    ///     via: None,
    ///     span: Span { start: 1, end: 1 },
    ///     sig: Fingerprint(0),
    ///     body: Fingerprint(0),
    /// };
    /// let module = "reef::outline::rust";
    /// assert_eq!(item("<Rust as Grammar>::items").path(module), "reef::outline::rust::Rust::items");
    /// assert_eq!(item("").path(module), "reef::outline::rust");
    /// assert_eq!(item("works").path(""), "works");
    /// ```
    pub fn path(&self, module: &str) -> String {
        // the file's own module is its module path alone, and a file in no module its items' names
        let plain = self.plain();
        match (module.is_empty(), plain.is_empty()) {
            (_, true) => module.to_string(),
            (true, false) => plain,
            (false, false) => format!("{module}::{plain}"),
        }
    }

    /// Its source: the lines of its span in its file's text
    ///
    /// # Arguments
    ///
    /// * `text` - Its file's text
    ///
    /// # Examples
    ///
    /// ```
    /// use reef_api::code::{CodeItem, Fingerprint};
    /// use reef_api::outline::{ItemKind, Span};
    ///
    /// let item = CodeItem {
    ///     name: "b".to_string(),
    ///     kind: ItemKind::Fn,
    ///     owner: None,
    ///     via: None,
    ///     span: Span { start: 2, end: 3 },
    ///     sig: Fingerprint(0),
    ///     body: Fingerprint(0),
    /// };
    /// assert_eq!(item.source("fn a() {}\nfn b() {\n}\n"), "fn b() {\n}\n");
    /// ```
    pub fn source(&self, text: &str) -> String {
        // the span's lines, 1-based and inclusive, each with its line ending
        let start = self.span.start.max(1) as usize;
        let count = (self.span.end as usize + 1).saturating_sub(start);
        text.split_inclusive('\n')
            .skip(start - 1)
            .take(count)
            .collect()
    }
}

/// A name with a trait's method on a type written as the type's, `T::m` for `<T as Tr>::m`
///
/// # Arguments
///
/// * `name` - The name, as an item's [`CodeItem::name`] or a link gives it
pub fn plain(name: &str) -> String {
    // a qualified path's type, before its ` as `, and the name after its closing `>::`
    if let Some(qualified) = name.strip_prefix('<')
        && let Some((head, member)) = qualified.rsplit_once(">::")
        && let Some((owner, _)) = head.split_once(" as ")
    {
        return format!("{owner}::{member}");
    }
    name.to_string()
}

/// The items a name names: the one it names exactly, else each whose plain name it is
///
/// So `Rust::items` finds `<Rust as Grammar>::items` while no other item of the file has that
/// plain name, and finds each where several do.
///
/// # Arguments
///
/// * `items` - A file's items
/// * `name` - The name, as an item's [`CodeItem::name`] or its plain name
pub fn named<'a>(items: &'a [CodeItem], name: &str) -> Vec<&'a CodeItem> {
    // an exact name is the one it names
    if let Some(item) = items.iter().find(|item| item.name == name) {
        return vec![item];
    }
    // else each item whose plain name it is
    items.iter().filter(|item| item.plain() == name).collect()
}

/// The parts of a source file's path below its crate's `src/`, or its target's directory, that
/// name a module: none for a crate's root, a `mod.rs` its directory's
///
/// # Arguments
///
/// * `rest` - The file's path's parts below that directory, its extension left out
///
/// # Examples
///
/// ```
/// use reef_api::code::source_module;
///
/// assert!(source_module(&["lib"]).is_empty());
/// assert_eq!(source_module(&["outline", "mod"]), vec!["outline"]);
/// assert_eq!(source_module(&["outline", "rust"]), vec!["outline", "rust"]);
/// ```
pub fn source_module<'a>(rest: &[&'a str]) -> Vec<&'a str> {
    match rest {
        // a crate's root names no module, nor does a binary's
        [] | ["lib" | "main"] => Vec::new(),
        // a `mod.rs` is its directory's module
        [dirs @ .., "mod"] => dirs.to_vec(),
        // and any other file is the module its path names
        rest => rest.to_vec(),
    }
}

/// The module path a source file names, its crate's name first
///
/// - `src/` holds the package's library and its main binary, both named for the package.
/// - `src/bin/<x>` is the binary `x`, and so is a test, a bench or an example's `<x>`.
/// - A directory deeper in `tests/`, such as `tests/common/`, is the module every test that
///   declares it names it by.
/// - `build.rs` is the package's build script.
///
/// # Arguments
///
/// * `package` - The name of the package the file sits in, as its manifest gives it, if any
/// * `below` - The file's path below the package's directory, or from the repo's root where it
///   sits in none
///
/// # Examples
///
/// ```
/// use reef_api::code::module_path;
///
/// assert_eq!(module_path(Some("reef"), "src/outline/rust.rs"), "reef::outline::rust");
/// assert_eq!(module_path(Some("reef-api"), "src/lib.rs"), "reef_api");
/// assert_eq!(module_path(Some("reef-service"), "src/bin/reef-serve.rs"), "reef_serve");
/// assert_eq!(module_path(Some("reef-service"), "tests/hooks.rs"), "hooks");
/// assert_eq!(module_path(Some("reef-service"), "tests/common/http.rs"), "common::http");
/// assert_eq!(module_path(Some("reef"), "build.rs"), "build_script_build");
/// assert_eq!(module_path(None, "scripts/tool.rs"), "scripts::tool");
/// ```
pub fn module_path(package: Option<&str>, below: &str) -> String {
    // the path's parts, its extension left out
    let below = below.strip_suffix(".rs").unwrap_or(below);
    let parts: Vec<&str> = below.split('/').filter(|part| !part.is_empty()).collect();
    // the crate it is in, and the module it names there
    let (krate, module): (Option<&str>, Vec<&str>) = match parts.as_slice() {
        // a build script is a crate of its own
        ["build"] if package.is_some() => (Some("build_script_build"), Vec::new()),
        // a binary under `src/bin/` is the crate of its name
        ["src", "bin", name, rest @ ..] => (Some(name), source_module(rest)),
        // the package's library and its main binary
        ["src", rest @ ..] => (package, source_module(rest)),
        // a test, a bench or an example of its own file
        ["tests" | "benches" | "examples", stem] => (Some(stem), Vec::new()),
        // or of its own directory, or a module its tests share
        ["tests" | "benches" | "examples", dir, rest @ ..] => (Some(dir), source_module(rest)),
        // any other file is the module its path names
        rest => (package, source_module(rest)),
    };
    // the crate's name as Rust writes it, then the module's parts
    krate
        .map(|krate| krate.replace('-', "_"))
        .into_iter()
        .chain(module.into_iter().map(|part| part.replace('-', "_")))
        .collect::<Vec<String>>()
        .join("::")
}

/// Why a file's blob is kept with no items
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Unread {
    /// Its text is over [`CODE_TEXT_MAX`], so none of it is kept
    TooLarge,
    /// Its text isn't UTF-8, so none of it is kept
    NotUtf8,
    /// Its text doesn't parse cleanly, so it is kept with no items
    Unparsed,
}

impl Unread {
    /// Why, as a listing says it
    pub fn label(self) -> &'static str {
        match self {
            Unread::TooLarge => "too large",
            Unread::NotUtf8 => "not UTF-8",
            Unread::Unparsed => "doesn't parse",
        }
    }
}

/// One file's blob: its text and its items, or why it has none
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CodeBlob {
    /// The blob's git object id, as 40 hex digits
    pub id: String,
    /// Its text, unless it is too large or isn't UTF-8
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    /// Its items, in the order the file holds them, each type's members after it
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub items: Vec<CodeItem>,
    /// Why it has no items, if it has none for a reason
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unread: Option<Unread>,
}

/// One file of a commit's code: where it sits, its blob, and the module it names
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CodeFile {
    /// Its path from the repo's root
    pub path: String,
    /// Its blob's git object id
    pub blob: String,
    /// The module path it names, its crate's name first, such as `reef::outline::rust`
    #[serde(default)]
    pub module: String,
}

/// One commit's code: its parents and every file of it a grammar reads
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CodeCommit {
    /// The commit's id, as 40 hex digits
    pub sha: String,
    /// Its parents' ids, in git's order, so the service walks history with no repo
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub parents: Vec<String>,
    /// The version of the walker that found its files' items ([`CODE_VERSION`])
    pub version: u32,
    /// Every file of it a grammar reads, by path
    pub files: Vec<CodeFile>,
}

/// A commit's code as the service keeps it
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StoredCommit {
    /// The commit's code
    #[serde(flatten)]
    pub commit: CodeCommit,
    /// When it was ingested, in milliseconds since the epoch
    pub at: u64,
    /// Who ingested it
    #[serde(default, skip_serializing_if = "Author::is_unknown")]
    pub author: Author,
}

/// The blobs of a commit's files that an ingest asks whether the service lacks
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CodeLacks {
    /// The version of the walker that would find their items
    pub version: u32,
    /// The commit being ingested
    pub commit: String,
    /// Each blob's id
    pub blobs: Vec<String>,
}

/// What the service lacks of a commit's code
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CodeLacking {
    /// Whether it keeps the commit already, at the version asked about
    pub commit_known: bool,
    /// The blobs asked about that it keeps no items for at that version
    pub blobs: Vec<String>,
}

/// Blobs an ingest sends, each with its items
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AddCodeBlobs {
    /// The version of the walker that found their items
    pub version: u32,
    /// The blobs
    pub blobs: Vec<CodeBlob>,
}

/// What came of a send of blobs
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CodeBlobsAdded {
    /// How many were kept
    pub kept: usize,
}

/// A commit an ingest sends once the service keeps every blob it names
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AddCodeCommit {
    /// The commit's code
    pub commit: CodeCommit,
    /// The branch it was made on, whose newest ingested commit it becomes, if it was on one
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub branch: Option<String>,
}

/// The newest commit ingested on a branch
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CodeHead {
    /// The branch, without `refs/heads/`
    pub branch: String,
    /// When the branch was last ingested, in milliseconds since the epoch
    pub at: u64,
    /// Who ingested it
    #[serde(default, skip_serializing_if = "Author::is_unknown")]
    pub author: Author,
    /// The commit's code
    pub commit: StoredCommit,
}

/// What came of a send of a commit
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CodeCommitAdded {
    /// The commit as kept
    pub commit: StoredCommit,
    /// The branch it is now the newest ingested commit of, if it was sent with one
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub head: Option<CodeHead>,
}

/// One file's items at an ingested commit
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CodeFileItems {
    /// The commit
    pub commit: String,
    /// The file
    pub file: CodeFile,
    /// Its items, in the order the file holds them
    #[serde(default)]
    pub items: Vec<CodeItem>,
    /// Why it has no items, if it has none for a reason
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unread: Option<Unread>,
}

/// The query of a file's items at a commit
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CodeItemsQuery {
    /// The file's path from the repo's root
    pub path: String,
}

/// The query of an item's source at a commit
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CodeSourceQuery {
    /// The file's path from the repo's root
    pub path: String,
    /// The item's name in the file, or its plain name, or none for the whole file
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
}

/// An item's source at an ingested commit, or a whole file's
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CodeSource {
    /// The commit
    pub commit: String,
    /// The item's file
    pub file: CodeFile,
    /// The item, or none for the whole file
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub item: Option<CodeItem>,
    /// Its path within its crate
    pub path: String,
    /// Its source: its lines of its file's text
    pub text: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Builds an item of a name, its other fields alike
    ///
    /// # Arguments
    ///
    /// * `name` - The item's name in its file
    fn item(name: &str) -> CodeItem {
        CodeItem {
            name: name.to_string(),
            kind: ItemKind::Fn,
            owner: None,
            via: None,
            span: Span { start: 1, end: 1 },
            sig: Fingerprint(1),
            body: Fingerprint(2),
        }
    }

    /// A name finds its item exactly, else every item it is the plain name of
    #[test]
    fn a_name_finds_its_items() {
        let items = vec![
            item("<A as Tr>::m"),
            item("<A as Other>::m"),
            item("<B as Tr>::n"),
            item("B::n"),
        ];
        // an exact name finds that item alone
        assert_eq!(named(&items, "B::n"), vec![&items[3]]);
        // a plain name finds each item it is the plain name of
        assert_eq!(named(&items, "A::m"), vec![&items[0], &items[1]]);
        // and a name of no item finds none
        assert!(named(&items, "C::m").is_empty());
    }

    /// An item reads back as it was written, its fingerprints as hex digits
    #[test]
    fn an_item_reads_back() {
        let item = item("works");
        let json = serde_json::to_string(&item).unwrap();
        assert!(json.contains("\"sig\":\"0000000000000001\""), "{json}");
        assert_eq!(serde_json::from_str::<CodeItem>(&json).unwrap(), item);
    }
}
