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
//!   prints differently sends its blobs again rather than read what an older one kept. A service
//!   refuses a version newer than its own, which it would keep without what that walker adds.
//! - **A fn keeps its signature as written** ([`Signature`], C204): its `async`, `const` and
//!   `unsafe`, its params in order and its return type, for the Code view to draw.

use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

use reef_model::code::{CodeLink, Tie};

use crate::outline::{ItemKind, Span};
use crate::search::Snippet;
use crate::user::Author;
use crate::values::CodeValues;

/// The fingerprint, kept in reef-model beside the ties that stamp it (C187)
pub use reef_model::code::Fingerprint;

/// The version of the walker that finds a file's items and prints them, which keys the items
/// kept for a blob, so a walker that changes sends its blobs again: 2 since fns keep their
/// signatures (C204), and 3 since each blob keeps what its fns do with their values (C210)
pub const CODE_VERSION: u32 = 3;

/// The most text a file's blob keeps, past which it is kept unread: 2 MiB since C210, so a
/// test fixture of a couple of megabytes, as shoal's `cluster_fixture.rs` is, keeps its items,
/// edges and values, where a file's outline keeps 1 MiB
pub const CODE_TEXT_MAX: usize = 2 << 20;

/// The most blob text an ingest sends in one request, well under the route's body limit
pub const CODE_BATCH_BYTES: usize = 8 << 20;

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
    /// A fn's signature as it is written (C204), where `sig` is its fingerprint; `None` for
    /// every other kind of item, and for a fn a walker older than C204 found
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub signature: Option<Signature>,
}

/// A fn's signature as it is written: whether it is `async`, `const` or `unsafe`, its params in
/// order and its return type (C204)
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Signature {
    /// Whether it is `async`
    #[serde(rename = "async", default, skip_serializing_if = "std::ops::Not::not")]
    pub is_async: bool,
    /// Whether it is `const`
    #[serde(rename = "const", default, skip_serializing_if = "std::ops::Not::not")]
    pub is_const: bool,
    /// Whether it is `unsafe`
    #[serde(rename = "unsafe", default, skip_serializing_if = "std::ops::Not::not")]
    pub is_unsafe: bool,
    /// Its params in order, a `self` among them
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub params: Vec<Param>,
    /// Its return type as written, or `None` where it writes none
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub returns: Option<String>,
}

/// One param of a fn as it is written, on one line (C204)
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Param {
    /// Its pattern, such as `path`, `mut count`, `(a, _)` or `self`, or a `self` param whole,
    /// such as `&'a mut self`; empty for an edition-2015 trait fn's bare type
    pub pattern: String,
    /// Its type, or `None` for a `self` written without one
    #[serde(rename = "type", default, skip_serializing_if = "Option::is_none")]
    pub ty: Option<String>,
}

impl Param {
    /// A param of a pattern and a type
    ///
    /// # Arguments
    ///
    /// * `pattern` - Its pattern
    /// * `ty` - Its type, if it writes one
    ///
    /// # Examples
    ///
    /// ```
    /// use reef_api::code::Param;
    ///
    /// let param = Param::new("mut count", Some("u32"));
    /// assert_eq!(param.pattern, "mut count");
    /// assert_eq!(param.ty.as_deref(), Some("u32"));
    /// assert_eq!(Param::new("&self", None).ty, None);
    /// ```
    pub fn new<P: Into<String>>(pattern: P, ty: Option<&str>) -> Self {
        Param {
            pattern: pattern.into(),
            ty: ty.map(str::to_string),
        }
    }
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
    ///     signature: None,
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
    ///     signature: None,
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
    ///     signature: None,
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

/// The most items a link naming none of a file's offers in its place
const CLOSEST_MAX: usize = 3;

/// Why a `code:` link resolves to no one item (C187)
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Unresolved {
    /// Its file isn't there
    NoFile(CodeLink),
    /// Its file is there, but no grammar reads it
    NoGrammar(CodeLink),
    /// Its file is there, but too large, not UTF-8 or not parsing, so its items are unknown
    Unread(CodeLink, Unread),
    /// Its file holds no item of its name: the closest are offered, each as a link
    NoItem {
        /// The link
        link: CodeLink,
        /// Up to three links to the items whose plain names are closest to its, closest first
        closest: Vec<CodeLink>,
    },
    /// Its name is the plain name of several items: each is offered, as a link
    Several {
        /// The link
        link: CodeLink,
        /// A link to each item it could name
        names: Vec<CodeLink>,
    },
}

/// Writes links as a list in backticks, `a`, `b` and `c`
///
/// # Arguments
///
/// * `links` - The links
fn listed(links: &[CodeLink]) -> String {
    let quoted: Vec<String> = links.iter().map(|link| format!("`{link}`")).collect();
    match quoted.as_slice() {
        [] => String::new(),
        [one] => one.clone(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}

impl std::fmt::Display for Unresolved {
    /// Says which link resolves to no item, and what it could name instead
    ///
    /// # Arguments
    ///
    /// * `f` - The formatter to write to
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Unresolved::NoFile(link) => {
                write!(f, "`{link}` names `{}`, which isn't a file", link.path)
            }
            Unresolved::NoGrammar(link) => write!(
                f,
                "`{link}` names `{}`, which no grammar reads: only Rust's items can be tied",
                link.path
            ),
            Unresolved::Unread(link, unread) => write!(
                f,
                "`{link}` names `{}`, whose items are unknown since it {}",
                link.path,
                match unread {
                    Unread::TooLarge => "is too large",
                    Unread::NotUtf8 => "isn't UTF-8",
                    Unread::Unparsed => "doesn't parse",
                }
            ),
            Unresolved::NoItem { link, closest } if closest.is_empty() => {
                write!(f, "`{link}` names no item of `{}`", link.path)
            }
            Unresolved::NoItem { link, closest } => write!(
                f,
                "`{link}` names no item of `{}`; the closest are {}",
                link.path,
                listed(closest)
            ),
            Unresolved::Several { link, names } => write!(
                f,
                "`{link}` names {} items of `{}`: name one of {}",
                names.len(),
                link.path,
                listed(names)
            ),
        }
    }
}

impl std::error::Error for Unresolved {}

/// The one item of a file a `code:` link names: the one of its name, else the one whose plain
/// name it is (C187)
///
/// # Arguments
///
/// * `items` - The items of the link's file
/// * `link` - The link
///
/// # Examples
///
/// ```
/// use reef_api::code::{CodeItem, Fingerprint, resolve};
/// use reef_api::outline::{ItemKind, Span};
/// use reef_model::code::CodeLink;
///
/// let item = |name: &str| CodeItem {
///     name: name.to_string(),
///     kind: ItemKind::Fn,
///     owner: None,
///     via: None,
///     span: Span { start: 1, end: 1 },
///     sig: Fingerprint(0),
///     body: Fingerprint(0),
///     signature: None,
/// };
/// let items = vec![item(""), item("<Rust as Grammar>::items")];
/// let link = CodeLink::parse("code:src/rust.rs::Rust::items").unwrap();
/// assert_eq!(resolve(&items, &link).unwrap().name, "<Rust as Grammar>::items");
/// let typo = CodeLink::parse("code:src/rust.rs::Rust::item").unwrap();
/// assert_eq!(
///     resolve(&items, &typo).unwrap_err().to_string(),
///     "`code:src/rust.rs::Rust::item` names no item of `src/rust.rs`; the closest are \
///      `code:src/rust.rs::Rust::items`"
/// );
/// ```
pub fn resolve<'a>(items: &'a [CodeItem], link: &CodeLink) -> Result<&'a CodeItem, Unresolved> {
    // the one item it names, exactly or by its plain name
    let found = named(items, &link.name);
    match found.as_slice() {
        [item] => Ok(item),
        // several, each offered by its own name
        [_, _, ..] => Err(Unresolved::Several {
            link: link.clone(),
            names: found.iter().map(|item| link.named(&item.name)).collect(),
        }),
        // none, the closest offered
        [] => Err(Unresolved::NoItem {
            link: link.clone(),
            closest: closest(items, &link.name)
                .into_iter()
                .map(|name| link.named(&name))
                .collect(),
        }),
    }
}

/// The names of up to three items whose plain names are closest to a name, by edit distance,
/// closest first, each as a link would name it: its plain name where that names it alone
///
/// # Arguments
///
/// * `items` - A file's items
/// * `name` - The name that named none of them
fn closest(items: &[CodeItem], name: &str) -> Vec<String> {
    // each item but the file's own module, by how far its plain name is from the name's
    let wanted: Vec<char> = plain(name).chars().collect();
    let mut ranked: Vec<(usize, String)> = items
        .iter()
        .filter(|item| !item.name.is_empty())
        .map(|item| {
            let plain = item.plain();
            let distance = edit_distance(&wanted, &plain.chars().collect::<Vec<char>>());
            // named by its plain name where that finds it alone, else by its own
            let named = match named(items, &plain).as_slice() {
                [only] if only.name == item.name => plain,
                _ => item.name.clone(),
            };
            (distance, named)
        })
        .collect();
    ranked.sort();
    ranked.dedup_by(|a, b| a.1 == b.1);
    ranked
        .into_iter()
        .take(CLOSEST_MAX)
        .map(|(_, name)| name)
        .collect()
}

/// The Levenshtein distance between two strings: the fewest characters inserted, removed or
/// replaced that turn one into the other
///
/// # Arguments
///
/// * `a` - One string's characters
/// * `b` - The other's
fn edit_distance(a: &[char], b: &[char]) -> usize {
    // one row of the table at a time, each cell the distance between prefixes
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.iter().enumerate() {
        let mut diagonal = row[0];
        row[0] = i + 1;
        for (j, cb) in b.iter().enumerate() {
            let above = row[j + 1];
            let replaced = diagonal + usize::from(ca != cb);
            row[j + 1] = replaced.min(above + 1).min(row[j] + 1);
            diagonal = above;
        }
    }
    row[b.len()]
}

impl From<&CodeItem> for Tie {
    /// The stamp of a tie to an item: its name, its kind and both of its fingerprints
    ///
    /// # Arguments
    ///
    /// * `item` - The item the tie's link resolved to
    fn from(item: &CodeItem) -> Self {
        Tie {
            name: item.name.clone(),
            kind: item.kind,
            sig: item.sig,
            body: item.body,
            commit: None,
        }
    }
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
    /// What its fns do with their values, for following a value through its calls, where its
    /// grammar reads them (C210)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub values: Option<CodeValues>,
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

/// The version of the resolver that finds a commit's edges (C192), which keys each file's edge
/// set and each commit's map of them, so a resolver that changes sends them again: 2 since each
/// call keeps its column (C210)
pub const EDGES_VERSION: u32 = 2;

/// What an edge from one item to another says (C192)
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum EdgeKind {
    /// It holds the other: a module its items, a type its variants and fields, a trait or an
    /// impl its members, and a file's module the modules of the files below it
    Contains,
    /// It calls the other, the one fn its call can be
    Calls,
    /// It may call the other, one of the several fns its call can be
    Maybe,
    /// It names the other outside a call: a type, a variant, a constant or a fn as a value
    Uses,
    /// It implements the other: an impl its trait, and an impl's member the trait's own
    Implements,
}

impl EdgeKind {
    /// Every kind, in the order a listing groups them
    pub const ALL: [EdgeKind; 5] = [
        EdgeKind::Calls,
        EdgeKind::Maybe,
        EdgeKind::Uses,
        EdgeKind::Implements,
        EdgeKind::Contains,
    ];

    /// How a listing heads the edges of this kind out of an item
    ///
    /// # Examples
    ///
    /// ```
    /// use reef_api::code::EdgeKind;
    ///
    /// assert_eq!(EdgeKind::Calls.out_label(), "calls");
    /// assert_eq!(EdgeKind::Maybe.out_label(), "maybe calls");
    /// ```
    pub fn out_label(self) -> &'static str {
        match self {
            EdgeKind::Contains => "contains",
            EdgeKind::Calls => "calls",
            EdgeKind::Maybe => "maybe calls",
            EdgeKind::Uses => "uses",
            EdgeKind::Implements => "implements",
        }
    }

    /// How a listing heads the edges of this kind into an item
    ///
    /// # Examples
    ///
    /// ```
    /// use reef_api::code::EdgeKind;
    ///
    /// assert_eq!(EdgeKind::Calls.into_label(), "called by");
    /// assert_eq!(EdgeKind::Contains.into_label(), "contained in");
    /// ```
    pub fn into_label(self) -> &'static str {
        match self {
            EdgeKind::Contains => "contained in",
            EdgeKind::Calls => "called by",
            EdgeKind::Maybe => "maybe called by",
            EdgeKind::Uses => "used by",
            EdgeKind::Implements => "implemented by",
        }
    }
}

/// One edge out of an item of a file, to an item of the same commit (C192)
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct CodeEdge {
    /// The item it starts at, by its name in the file whose edge set holds it
    pub from: String,
    /// What it says
    pub kind: EdgeKind,
    /// The file of the item it ends at, by its path from the repo's root
    pub path: String,
    /// The item it ends at, by its name in that file
    pub to: String,
    /// The 1-based lines of its own file where it is written, for a call or a use
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub lines: Vec<u32>,
    /// For a call or a maybe call, each call's name's 1-based line and byte column, in order,
    /// which a blob's values key their calls by (C210)
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sites: Vec<(u32, u32)>,
}

/// The edges out of one file's items at a commit, kept once by its content's id, as a blob is
/// (C192)
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EdgeSet {
    /// The hex SHA-256 of its edges' JSON, sorted
    pub id: String,
    /// Its edges, sorted
    pub edges: Vec<CodeEdge>,
}

/// The edge sets of a commit's files that an ingest asks whether the service lacks
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EdgesLacks {
    /// The version of the resolver that found them
    pub version: u32,
    /// The commit being ingested
    pub commit: String,
    /// Each set's id
    pub sets: Vec<String>,
}

/// What the service lacks of a commit's edges
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EdgesLacking {
    /// Whether it keeps the commit's map of them already, at the version asked about
    pub commit_known: bool,
    /// The sets asked about that it doesn't keep at that version
    pub sets: Vec<String>,
}

/// Edge sets an ingest sends
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AddEdgeSets {
    /// The version of the resolver that found them
    pub version: u32,
    /// The sets
    pub sets: Vec<EdgeSet>,
}

/// What came of a send of edge sets
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EdgeSetsAdded {
    /// How many were kept
    pub kept: usize,
}

/// A commit's edges: each of its files' edge set, put once the service keeps every set and the
/// commit itself
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommitEdges {
    /// The version of the resolver that found them
    pub version: u32,
    /// Each file's edge set's id, by the file's path; a file with no edges out has none
    pub files: std::collections::BTreeMap<String, String>,
}

/// What came of a put of a commit's edges
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommitEdgesAdded {
    /// The commit
    pub commit: String,
    /// How many of its files have edges out
    pub files: usize,
}

/// The query of an item's edges at a commit
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ItemEdgesQuery {
    /// The item's file's path from the repo's root
    pub path: String,
    /// The item's name in the file, or its plain name; none for the file's own module
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
}

/// The other end of one of an item's edges
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct EdgeEnd {
    /// What the edge says
    pub kind: EdgeKind,
    /// The other item's file, by its path from the repo's root
    pub path: String,
    /// The other item, by its name in that file
    pub name: String,
    /// The other item's path within its crate
    pub crate_path: String,
    /// The 1-based lines where the edge is written, in the file it starts in
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub lines: Vec<u32>,
    /// For a call or a maybe call, each call's name's 1-based line and byte column in the file
    /// it starts in (C210)
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sites: Vec<(u32, u32)>,
}

/// An item's edges at an ingested commit, both ways (C192)
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ItemEdges {
    /// The commit
    pub commit: String,
    /// The version of the resolver that found the edges
    pub version: u32,
    /// The item's file
    pub file: CodeFile,
    /// The item
    pub item: CodeItem,
    /// Its path within its crate
    pub path: String,
    /// The edges out of it, by kind, then by the other end
    #[serde(default)]
    pub out: Vec<EdgeEnd>,
    /// The edges into it, by kind, then by the other end
    #[serde(default)]
    pub into: Vec<EdgeEnd>,
}

/// The crates and modules a view of a commit's code graph has open, by their ids (C203)
///
/// Every crate is drawn; an open crate holds its modules, and an open module whose crate is
/// open holds its items. A module stays open while its crate is closed, so the crate opens again
/// as it was, as a plan's groups do.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(default)]
pub struct CodeOpen {
    /// The crates open, by their ids
    pub crates: BTreeSet<String>,
    /// The modules open, by their ids
    pub modules: BTreeSet<String>,
}

impl CodeOpen {
    /// The open set as the app's call carries it: each id on a line of its own, the crates' first
    pub fn to_query(&self) -> String {
        let ids: Vec<&str> = self
            .crates
            .iter()
            .chain(&self.modules)
            .map(String::as_str)
            .collect();
        ids.join("\n")
    }

    /// The open set the app's call carries, each line a crate's id or a module's, or `None` where a
    /// line is neither
    ///
    /// # Arguments
    ///
    /// * `query` - What the call carries
    ///
    /// # Examples
    ///
    /// ```
    /// use reef_api::code::CodeOpen;
    ///
    /// let mut open = CodeOpen::default();
    /// open.crates.insert("crate:#a".to_string());
    /// open.modules.insert("mod:crates/b#b::c".to_string());
    /// assert_eq!(open.to_query(), "crate:#a\nmod:crates/b#b::c");
    /// assert_eq!(CodeOpen::from_query(&open.to_query()), Some(open));
    /// assert_eq!(CodeOpen::from_query(""), Some(CodeOpen::default()));
    /// assert_eq!(CodeOpen::from_query("crates"), None);
    /// ```
    pub fn from_query(query: &str) -> Option<CodeOpen> {
        let mut open = CodeOpen::default();
        // each line by what its id names, blank ones skipped
        for line in query.lines().map(str::trim).filter(|line| !line.is_empty()) {
            if line.starts_with("crate:") {
                open.crates.insert(line.to_string());
            } else if line.starts_with("mod:") {
                open.modules.insert(line.to_string());
            } else {
                return None;
            }
        }
        Some(open)
    }

    /// How many crates and modules it holds
    pub fn len(&self) -> usize {
        self.crates.len() + self.modules.len()
    }

    /// Whether it holds nothing
    pub fn is_empty(&self) -> bool {
        self.crates.is_empty() && self.modules.is_empty()
    }
}

/// How many calls deep a calls graph walks unless asked otherwise (C208)
pub const CALLS_DEPTH: u32 = 3;

/// The most calls deep a calls graph walks (C208)
pub const CALLS_DEPTH_MAX: u32 = 8;

/// The most fns a calls graph's walk draws, its start among them, before the rest it reaches
/// fold into their modules (C208)
pub const CALLS_MAX: usize = 250;

/// What the id of a calls graph's folded box starts with, before the id of the module holding
/// the fns it folds (C208)
pub const CALLS_FOLDED: &str = "folded:";

/// A graph of the fns a fn reaches by its calls, as a reader asks for it (C208)
///
/// The walk follows each fn's calls, and a trait's own fn on to each impl's of it, out to its
/// depth. What it reaches past the cap folds into the modules holding it. A fn opened draws
/// every fn it calls, past the depth or the cap, and a crate or a module opened draws every fn
/// the walk reached that it holds.
///
/// With a `value`, it follows one of the fn's values instead (C210): into each fn the value is
/// passed to, as the param it becomes, and back out where a fn gives it back.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct CodeCalls {
    /// The fn it starts at, by its id: its file, then its name in it
    pub from: String,
    /// The fn's param or `let` whose value it follows, by its name, `#2` and on for the second
    /// and later of a name the fn binds, its params first; none to follow every call (C210)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value: Option<String>,
    /// How many calls deep it walks, from 1 to [`CALLS_DEPTH_MAX`]
    pub depth: u32,
    /// Whether it follows maybe calls too, each a call one of several fns may answer
    #[serde(default)]
    pub maybe: bool,
    /// The fns, modules and crates opened further, by their ids
    #[serde(default)]
    pub open: BTreeSet<String>,
}

impl CodeCalls {
    /// A calls graph from a fn, at the depth it walks unless asked otherwise, following no
    /// maybe calls and with nothing opened further
    ///
    /// # Arguments
    ///
    /// * `from` - The fn's id: its file, then its name in it
    ///
    /// # Examples
    ///
    /// ```
    /// use reef_api::code::{CALLS_DEPTH, CodeCalls};
    ///
    /// let calls = CodeCalls::new("src/lib.rs::h");
    /// assert_eq!((calls.from.as_str(), calls.depth, calls.maybe), ("src/lib.rs::h", CALLS_DEPTH, false));
    /// assert!(calls.open.is_empty());
    /// ```
    pub fn new<T: Into<String>>(from: T) -> Self {
        CodeCalls {
            from: from.into(),
            value: None,
            depth: CALLS_DEPTH,
            maybe: false,
            open: BTreeSet::new(),
        }
    }

    /// A graph of a value a fn binds, followed through its calls, at the depth a calls graph
    /// walks unless asked otherwise (C210)
    ///
    /// # Arguments
    ///
    /// * `from` - The fn's id: its file, then its name in it
    /// * `value` - The param or `let`, by its name, `#2` and on for a name bound again
    ///
    /// # Examples
    ///
    /// ```
    /// use reef_api::code::CodeCalls;
    ///
    /// let chain = CodeCalls::of_value("src/lib.rs::h", "path#2");
    /// assert_eq!(chain.value.as_deref(), Some("path#2"));
    /// assert_eq!(chain.from, "src/lib.rs::h");
    /// ```
    pub fn of_value<T: Into<String>, V: Into<String>>(from: T, value: V) -> Self {
        CodeCalls {
            value: Some(value.into()),
            ..CodeCalls::new(from)
        }
    }

    /// What is opened further as the app's call carries it: each id on a line of its own
    pub fn open_query(&self) -> String {
        let ids: Vec<&str> = self.open.iter().map(String::as_str).collect();
        ids.join("\n")
    }

    /// What is opened further as the app's call carries it, each line an id, blank ones skipped
    ///
    /// # Arguments
    ///
    /// * `query` - What the call carries
    ///
    /// # Examples
    ///
    /// ```
    /// use reef_api::code::CodeCalls;
    ///
    /// let mut calls = CodeCalls::new("src/lib.rs::h");
    /// calls.open.insert("src/lib.rs::<S as T>::m".to_string());
    /// calls.open.insert("mod:#a::b".to_string());
    /// assert_eq!(calls.open_query(), "mod:#a::b\nsrc/lib.rs::<S as T>::m");
    /// assert_eq!(CodeCalls::open_from_query(&calls.open_query()), calls.open);
    /// assert!(CodeCalls::open_from_query("\n \n").is_empty());
    /// ```
    pub fn open_from_query(query: &str) -> BTreeSet<String> {
        query
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty())
            .map(str::to_string)
            .collect()
    }
}

/// What a calls graph drew: what it was asked for and how much its walk reached (C208)
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CallsDrawn {
    /// What it was asked for, its open set holding only the ids the commit has
    pub asked: CodeCalls,
    /// How many fns the walk reached within its depth, its start left out
    pub reached: u32,
    /// How many of those it folds into their modules and crates, not drawn
    pub folded: u32,
}

/// What a box of a code graph is (C194)
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum CodeKind {
    /// A crate
    Crate,
    /// A module: a file's, or an inline one
    Module,
    /// An item of a module, of its kind
    Item(ItemKind),
}

impl CodeKind {
    /// The key its box's kind is drawn by, such as `crate`, `mod` or `fn`
    ///
    /// # Examples
    ///
    /// ```
    /// use reef_api::code::CodeKind;
    /// use reef_api::outline::ItemKind;
    ///
    /// assert_eq!(CodeKind::Crate.key(), "crate");
    /// assert_eq!(CodeKind::Module.key(), "mod");
    /// assert_eq!(CodeKind::Item(ItemKind::Fn).key(), "fn");
    /// ```
    pub fn key(self) -> &'static str {
        match self {
            CodeKind::Crate => "crate",
            CodeKind::Module => "mod",
            CodeKind::Item(kind) => kind.label(),
        }
    }

    /// Whether a click on its box opens it in place, a crate to its modules and a module to its
    /// items
    pub fn opens(self) -> bool {
        matches!(self, CodeKind::Crate | CodeKind::Module)
    }
}

/// One box of a code graph: a crate, a module or an item (C194)
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CodeNode {
    /// Its id: `crate:<dir>#<name>`, `mod:<dir>#<path>`, or an item's `<file>::<name>`
    pub id: String,
    /// What its box says
    pub label: String,
    /// Its path within its crate, or a crate's name and its package's directory, which a search
    /// matches beside its label
    pub path: String,
    /// What it is
    pub kind: CodeKind,
    /// The group it is drawn in, by its index, if any
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent: Option<usize>,
    /// An item's file, by its path from the repo's root
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file: Option<String>,
    /// An item's name in its file
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// The module an item is in, by the module's id
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub module: Option<String>,
    /// How many items a crate or a module holds
    #[serde(default)]
    pub items: u32,
    /// How many ties name it, or the items it holds
    #[serde(default)]
    pub tied: u32,
    /// How many of those ties are flagged
    #[serde(default)]
    pub flagged: u32,
    /// Whether it is a test fn
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub test: bool,
    /// A fn's signature as it is written, for its box to draw (C204)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub signature: Option<Signature>,
    /// In a calls graph, how many fns a fn calls that aren't drawn, past the depth or the cap,
    /// which opening it draws (C208)
    #[serde(default, skip_serializing_if = "is_zero")]
    pub more: u32,
    /// In a calls graph, how many fns the walk reached that a crate, a module or a folded box
    /// holds but doesn't draw (C208)
    #[serde(default, skip_serializing_if = "is_zero")]
    pub folded: u32,
    /// A fn's source, highlighted, where its graph was asked for with code inlined and its file
    /// keeps text (C209)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub code: Option<CodeLines>,
    /// In a value's graph, the 1-based lines of a fn's file that read the value, which its code
    /// lights where it is inlined (C210)
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub lit: Vec<u32>,
}

/// A fn's source as its box draws it inlined: its lines, numbered as its file numbers them,
/// each highlighted (C209)
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CodeLines {
    /// The number its file gives its first line, from 1
    pub first: u32,
    /// Which of its lines declares it, from 0, which an arrow into it enters at
    pub head: u32,
    /// Its lines, each as its runs of text
    pub lines: Vec<Vec<CodeRun>>,
}

/// A run of a line of code, coloured as one kind, or plain where it has none (C209)
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CodeRun(pub Option<Hl>, pub String);

/// What a run of highlighted code is coloured as: the six kinds the app's theme colours (C209)
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Hl {
    /// A comment
    Comment,
    /// A string, or raw markup
    String,
    /// A keyword, or a storage word such as `fn` or `struct`
    Keyword,
    /// A number or another constant, a built-in type or an annotation
    Number,
    /// A name being declared, a section's heading, or a function or macro named
    Title,
    /// A variable read or written, or a tag's name
    Variable,
}

impl Hl {
    /// Its name, as a class names it
    pub fn name(self) -> &'static str {
        match self {
            Hl::Comment => "comment",
            Hl::String => "string",
            Hl::Keyword => "keyword",
            Hl::Number => "number",
            Hl::Title => "title",
            Hl::Variable => "variable",
        }
    }
}

/// Whether a count is zero, for serde to leave it out
///
/// # Arguments
///
/// * `n` - The count
fn is_zero(n: &u32) -> bool {
    *n == 0
}

/// An arrow of a code graph, from one box to another: the nearest shown boxes holding the ends
/// of the edges it stands for (C194, C203)
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct CodeArrow {
    /// The box it starts at, by its index
    pub from: usize,
    /// The box it ends at, by its index
    pub to: usize,
    /// Whether any edge it stands for is a call, drawn solid, where uses and implements alone
    /// are drawn dashed
    pub calls: bool,
    /// How many edges between items it stands for (C203)
    #[serde(default = "one")]
    pub count: u32,
    /// Where its box is one fn, the lines of that fn's file each call it stands for is written
    /// on, in order, a line twice for two calls on it, which its code's arrows leave from (C209)
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub lines: Vec<u32>,
    /// In a value's graph, what the value becomes where the arrow ends: the params it is passed
    /// as, or the `let` a fn gives it back into, marked `↩` (C210)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
}

/// One edge, which an arrow stands for unless it says otherwise
fn one() -> u32 {
    1
}

/// A commit's code graph with some crates and modules open: every crate, each open crate's
/// modules and each open module's items, and the arrows between them (C194, C203)
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CodeGraph {
    /// The commit it was read at
    pub commit: String,
    /// The branch that commit is the newest ingested on
    pub branch: String,
    /// The crates and modules it was answered open, those the commit lacks left out
    #[serde(default)]
    pub open: CodeOpen,
    /// Its boxes, each group before its members
    pub nodes: Vec<CodeNode>,
    /// Its arrows, each pair of boxes once
    #[serde(default)]
    pub arrows: Vec<CodeArrow>,
    /// For a graph of a fn's calls, what it was asked for and how much its walk reached; none
    /// for the graph of crates and modules opened (C208)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub calls: Option<CallsDrawn>,
}

/// One crate, module or item of a commit a search of its names and paths found (C203)
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CodeFound {
    /// Its id, as its box names it
    pub id: String,
    /// What its box says
    pub label: String,
    /// Its path within its crate, or a crate's name
    pub path: String,
    /// What it is
    pub kind: CodeKind,
    /// The crate it is or is in, by the crate's id
    #[serde(rename = "crate")]
    pub krate: String,
    /// The module it is or is in, by the module's id, none for a crate
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub module: Option<String>,
}

/// One hit of the Code view's search: a crate, module or item found by its name, or an item
/// found by its words and meaning with its snippet (C206)
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CodeHit {
    /// What it is and where, as a box names it
    #[serde(flatten)]
    pub found: CodeFound,
    /// Its text around the words it matched, for a hit of a search rather than of a name
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub snippet: Option<Snippet>,
}

/// One section or note that ties an item, as the item's panel lists it (C194)
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ItemSection {
    /// The chapter it is in, by its path from the root of the plan's docs: a page's or a repo
    /// doc's path, or a note's page
    pub page: String,
    /// Its heading's anchor, or empty for a note's or the text before a first heading
    pub anchor: String,
    /// Its heading's text, or the note's name
    pub title: String,
    /// The tie's link as written
    pub link: String,
    /// Whether it is a note rather than a page's section
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub note: bool,
    /// How its item changed since it was stamped, or `None` where it is fresh
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub change: Option<reef_model::code::TieChange>,
}

/// One test that reaches an item, as the item's panel lists it (C194)
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ItemTest {
    /// The test fn's file, by its path from the repo's root
    pub file: String,
    /// Its name in its file
    pub name: String,
    /// Its path within its crate
    pub path: String,
    /// The crate it is in, by the crate's id (C203)
    #[serde(rename = "crate")]
    pub krate: String,
    /// The module it is in, by the module's id
    pub module: String,
    /// How many edges it is from the item: 1 where it calls the item itself
    pub steps: u32,
}

/// One item of a commit opened in the code graph's panel: its source, the sections and notes
/// that tie it, the tests that reach it and its edges (C194)
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CodeItemView {
    /// The commit it was read at
    pub commit: String,
    /// Its file
    pub file: CodeFile,
    /// The item
    pub item: CodeItem,
    /// Its path within its crate
    pub path: String,
    /// The crate it is in, by the crate's id (C203)
    #[serde(rename = "crate")]
    pub krate: String,
    /// The module it is in, by the module's id
    pub module: String,
    /// Its source highlighted as HTML, or `None` where its file keeps no text
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub html: Option<String>,
    /// The sections and notes that tie it, flagged ones first
    #[serde(default)]
    pub sections: Vec<ItemSection>,
    /// The tests that reach it back through calls, maybe calls and fns used as values, nearest
    /// first, at most [`ITEM_TESTS_MAX`] of them
    #[serde(default)]
    pub tests: Vec<ItemTest>,
    /// How many tests reach it in all
    #[serde(default)]
    pub tests_found: usize,
    /// The edges out of it, by kind, then by the other end
    #[serde(default)]
    pub out: Vec<EdgeEnd>,
    /// The edges into it, by kind, then by the other end
    #[serde(default)]
    pub into: Vec<EdgeEnd>,
    /// A fn's params and `let`s, each a value its panel can follow through its calls, where its
    /// blob keeps its values (C210)
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub values: Vec<CodeBinding>,
}

/// One param or `let` of a fn, a value its panel can follow through its calls (C210)
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CodeBinding {
    /// Its name as a value's graph asks for it: its own, then `#2` and on for the second and
    /// later of a name the fn binds
    pub name: String,
    /// The 1-based line it is bound on
    pub line: u32,
    /// Its position among the fn's params, `self` first, or none for a `let`
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub param: Option<u32>,
}

/// The most tests an item's panel lists (C194)
pub const ITEM_TESTS_MAX: usize = 100;

/// The version of how `reef test --map` finds the items each test ran, kept with each map, so a
/// map found another way reads as such (C196)
pub const COVERAGE_VERSION: u32 = 1;

/// One item a coverage map names: its file and its name in the file
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct CoveredItem {
    /// Its file, by its path from the repo's root
    pub file: String,
    /// Its name in its file, as [`CodeItem::name`] gives it
    pub name: String,
}

/// One test's coverage: the test as nextest names it, its own fn, and the items it ran
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TestCoverage {
    /// Its binary's id, as nextest names it, such as `fixture` or `reef-service::cli`
    pub binary: String,
    /// Its name in its binary, such as `tests::adds`
    pub test: String,
    /// Its own fn, by its place in the map's items, where it is among the items it ran
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub test_fn: Option<u32>,
    /// The items it ran, each by its place in the map's items, the innermost holding the code
    /// that ran
    #[serde(default)]
    pub ran: Vec<u32>,
}

/// A coverage map: the items each test ran at a commit, as `reef test --map` found them by
/// running the tests under coverage (C196)
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CoverageMap {
    /// The version of how it was found ([`COVERAGE_VERSION`])
    pub version: u32,
    /// The branch it was made on, or none on a detached HEAD
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub branch: Option<String>,
    /// Whether its worktree had changes its commit lacks, so its items are the worktree's
    #[serde(default)]
    pub dirty: bool,
    /// The test run that made it, where the run was told to central reef
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub run: Option<String>,
    /// Every item a test ran or is, each once
    #[serde(default)]
    pub items: Vec<CoveredItem>,
    /// Each test's coverage
    #[serde(default)]
    pub tests: Vec<TestCoverage>,
}

impl CoverageMap {
    /// A test's coverage as items: its own fn, if found, and the items it ran
    ///
    /// # Arguments
    ///
    /// * `test` - The test's coverage, one of this map's
    pub fn items_of<'a>(
        &'a self,
        test: &TestCoverage,
    ) -> (Option<&'a CoveredItem>, Vec<&'a CoveredItem>) {
        // each place looked up in the map's items, any out of its range left out
        let at = |place: &u32| self.items.get(*place as usize);
        (
            test.test_fn.as_ref().and_then(at),
            test.ran.iter().filter_map(at).collect(),
        )
    }
}

/// A coverage map as central reef keeps it at a commit: the map, and when and by whom it was
/// kept
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeptCoverage {
    /// The commit it was made at
    pub commit: String,
    /// When it was kept, in milliseconds since the epoch by the service's clock
    pub at: u64,
    /// Who kept it
    #[serde(default, skip_serializing_if = "Author::is_unknown")]
    pub author: Author,
    /// The map
    #[serde(flatten)]
    pub map: CoverageMap,
}

/// What came of a put of a coverage map
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CoverageKept {
    /// The commit it was kept at
    pub commit: String,
    /// How many tests it holds
    pub tests: usize,
    /// How many items its tests ran in all
    pub items: usize,
}

/// Which maps `reef test --affected` may read: those of a commit, else of the first of its
/// branches that has one (C197)
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct MapsQuery {
    /// The commit the checkout's HEAD is at, if it has one
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub commit: Option<String>,
    /// The branches whose maps stand in, in order: the checkout's own first, then its base's;
    /// `None` for a detached HEAD's
    #[serde(default)]
    pub branches: Vec<Option<String>>,
}

/// One map central reef keeps, as `reef test --affected` finds it (C197)
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MapAt {
    /// The commit it is of
    pub commit: String,
    /// The branch it is kept for, or none for a detached HEAD's
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub branch: Option<String>,
    /// Whether it was made in a worktree with changes its commit lacks
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub dirty: bool,
    /// When it was kept, in milliseconds since the epoch by the service's clock
    pub at: u64,
    /// How many tests it holds
    pub tests: usize,
}

/// The maps central reef keeps that `reef test --affected` reads: the reach of a commit's tests
/// and a coverage map, each where there is one (C197)
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CodeMaps {
    /// The ingested commit whose tests' reach stands: the one asked about, else the newest its
    /// first branch with one ingested
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reach: Option<MapAt>,
    /// The coverage map that stands: the one kept at the commit asked about, else the newest
    /// its first branch with one kept
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub coverage: Option<MapAt>,
}

/// The items whose tests `reef test --affected` asks for, by reach at a commit (C197)
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReachingQuery {
    /// The items, each by its file and its name in it
    #[serde(default)]
    pub items: Vec<CoveredItem>,
}

/// The tests that reach any of a set of items at a commit, by reach, and every test fn there,
/// so a test no fn of which is found can be told apart (C197)
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TestsReaching {
    /// The commit they were read at
    pub commit: String,
    /// Every test fn of the commit, by its file and its name in it
    #[serde(default)]
    pub tests: Vec<CoveredItem>,
    /// Those that reach any item asked about, each by its place in `tests`
    #[serde(default)]
    pub reaching: Vec<u32>,
    /// How many of the items asked about the commit holds
    pub found: usize,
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
            signature: None,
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

    /// Reads a link, failing the test if it doesn't read
    ///
    /// # Arguments
    ///
    /// * `link` - The link as written
    fn link(link: &str) -> CodeLink {
        CodeLink::parse(link).unwrap()
    }

    /// A link resolves to the one item it names, while one naming none offers up to three of the
    /// closest and one naming several offers each
    #[test]
    fn a_link_naming_no_item_names_the_closest() {
        let items = vec![
            item(""),
            item("S"),
            item("S::field"),
            item("S::m"),
            item("S::new"),
            item("S::next"),
            item("<A as Tr>::m"),
            item("<A as Other>::m"),
            item("Edited::Promoted"),
        ];
        // a member, a trait's method by its plain name and a variant each resolve
        assert_eq!(
            resolve(&items, &link("code:src/lib.rs::S::m"))
                .unwrap()
                .name,
            "S::m"
        );
        assert_eq!(
            resolve(&items, &link("code:src/lib.rs::<A%20as%20Tr>::m"))
                .unwrap()
                .name,
            "<A as Tr>::m"
        );
        assert_eq!(
            resolve(&items, &link("code:src/lib.rs::Edited::Promoted"))
                .unwrap()
                .name,
            "Edited::Promoted"
        );
        // and the file alone its module
        assert_eq!(resolve(&items, &link("code:src/lib.rs")).unwrap().name, "");
        // a typo offers the three closest, by their plain names where those name them alone
        let typo = resolve(&items, &link("code:src/lib.rs::S::nex?body")).unwrap_err();
        match &typo {
            Unresolved::NoItem { closest, .. } => assert_eq!(
                closest.iter().map(ToString::to_string).collect::<Vec<_>>(),
                [
                    "code:src/lib.rs::S::new?body",
                    "code:src/lib.rs::S::next?body",
                    "code:src/lib.rs::S::m?body"
                ]
            ),
            other => panic!("{other:?}"),
        }
        assert_eq!(
            typo.to_string(),
            "`code:src/lib.rs::S::nex?body` names no item of `src/lib.rs`; the closest are \
             `code:src/lib.rs::S::new?body`, `code:src/lib.rs::S::next?body` and \
             `code:src/lib.rs::S::m?body`"
        );
        // and a plain name of several offers each by its own name, which resolves alone
        let several = resolve(&items, &link("code:src/lib.rs::A::m")).unwrap_err();
        assert_eq!(
            several.to_string(),
            "`code:src/lib.rs::A::m` names 2 items of `src/lib.rs`: name one of \
             `code:src/lib.rs::<A%20as%20Tr>::m` and `code:src/lib.rs::<A%20as%20Other>::m`"
        );
        // while a file holding nothing near offers nothing
        let lone = vec![item("")];
        assert_eq!(
            resolve(&lone, &link("code:src/lib.rs::S"))
                .unwrap_err()
                .to_string(),
            "`code:src/lib.rs::S` names no item of `src/lib.rs`"
        );
    }

    /// Edit distance counts the fewest single-character edits
    #[test]
    fn edit_distance_counts_edits() {
        let chars = |text: &str| text.chars().collect::<Vec<char>>();
        assert_eq!(edit_distance(&chars("kitten"), &chars("sitting")), 3);
        assert_eq!(edit_distance(&chars(""), &chars("abc")), 3);
        assert_eq!(edit_distance(&chars("same"), &chars("same")), 0);
    }

    /// An item reads back as it was written, its fingerprints as hex digits
    #[test]
    fn an_item_reads_back() {
        let item = item("works");
        let json = serde_json::to_string(&item).unwrap();
        assert!(json.contains("\"sig\":\"0000000000000001\""), "{json}");
        assert_eq!(serde_json::from_str::<CodeItem>(&json).unwrap(), item);
        // an item with no signature writes none, so what an older walker kept reads alike
        assert!(!json.contains("signature"), "{json}");
    }

    /// A fn's signature reads back as it was written, its qualifiers and a `self` param's
    /// missing type left out (C204)
    #[test]
    fn a_signature_reads_back() {
        // an async fn of a `self` and a typed param, returning a type
        let signed = CodeItem {
            signature: Some(Signature {
                is_async: true,
                params: vec![Param::new("&self", None), Param::new("mut n", Some("u32"))],
                returns: Some("Vec<u8>".to_string()),
                ..Signature::default()
            }),
            ..item("works")
        };
        let json = serde_json::to_string(&signed).unwrap();
        assert!(
            json.contains(
                "\"signature\":{\"async\":true,\"params\":[{\"pattern\":\"&self\"},\
                 {\"pattern\":\"mut n\",\"type\":\"u32\"}],\"returns\":\"Vec<u8>\"}"
            ),
            "{json}"
        );
        assert_eq!(serde_json::from_str::<CodeItem>(&json).unwrap(), signed);
        // and a fn of no params, returning nothing, writes an empty signature
        let bare = CodeItem {
            signature: Some(Signature::default()),
            ..item("bare")
        };
        let json = serde_json::to_string(&bare).unwrap();
        assert!(json.contains("\"signature\":{}"), "{json}");
        assert_eq!(serde_json::from_str::<CodeItem>(&json).unwrap(), bare);
    }
}
