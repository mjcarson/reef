//! Suggested ties (C190): the `code:` links a section's or a note's own text asks for, offered
//! for the agent to accept or leave
//!
//! ```text
//! reef link suggest [PLACE]               # the node's own text, or one page, doc, section or note
//! reef link accept <PLACE> <NAME> <LINK>  # ties a name a section or a note writes, and stamps it
//! ```
//!
//! - **Two sources.** A backticked name that resolves to exactly one item of the repo, and a
//!   name of exactly one item the node this checkout is on changed, which its own text names.
//! - **Unique only.** A name two items answer to is never offered, since a wrong tie is a false
//!   flag later.
//! - **Offered, never made unasked.** Each offer names the `reef link accept` that writes it, and
//!   one left alone is forgotten: a bare run reads only the node's own text, so it isn't offered
//!   past the node.
//! - **Read where the writer is,** as a tie is stamped: the repo's items from the node's
//!   worktree as a seal takes it, or the worktree as it is where no node was started.

use reef_api::code::{CODE_TEXT_MAX, CodeItem, named, plain};
use reef_api::{CodeFile, NoteScope, NotesOf, PagesOf, StoredNote, TieHome, WorkRecord};
use reef_model::{CodeLink, NOTE_SCHEME, NodeName, NoteLink, PlanName};
use reef_render::links::{CodeSpan, code_spans};
use reef_render::markdown::sections;
use reef_render::source::doc_body;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::io::Write;
use std::path::Path;

use super::{TiedPlace, sections_put};
use crate::capture;
use crate::cli::{self, PlanPick};
use crate::client::Client;
use crate::code::code_files;
use crate::git::Checkout;
use crate::note;
use crate::outline::grammar_for;
use crate::page;
use crate::start::checkout_in;
use crate::update::short;

/// Names std's prelude and collections give, which a span writing one alone means, never an item
/// of the repo that shares it
const STD_NAMES: &[&str] = &[
    "Arc", "BTreeMap", "BTreeSet", "Box", "Clone", "Cow", "Debug", "Default", "Display", "Err",
    "Error", "From", "HashMap", "HashSet", "Into", "Iterator", "None", "Ok", "Option", "Path",
    "PathBuf", "Rc", "Result", "Self", "Send", "Some", "String", "Sync", "Vec",
];

/// The name of an item a code span writes, as [`Names`] keys a tree's items, or `None` for a
/// span that names no item: one with a space, a slash, a macro's `!` or generics
///
/// A trailing `()`, `(..)` or `(...)` is a call's and is left out, a leading `crate::` too, and
/// `Type.member`, its type capitalised, reads as `Type::member`. `<T as Tr>::m` is kept as
/// written, a trait's method on a type. A name of one part is a type's or a constant's,
/// capitalised, or one with an `_`, since a plain word in backticks is far more often a key, a
/// command or a word than an item, and a name std's prelude gives, alone, is std's.
///
/// # Arguments
///
/// * `span` - The span's text, less its backticks
///
/// # Examples
///
/// ```
/// use reef::tie::suggest::code_name;
///
/// assert_eq!(code_name("Store::put_ties()").as_deref(), Some("Store::put_ties"));
/// assert_eq!(code_name("TiesPut.confirm").as_deref(), Some("TiesPut::confirm"));
/// assert_eq!(code_name("crate::tie::waiting").as_deref(), Some("tie::waiting"));
/// assert_eq!(code_name("<Rust as Grammar>::items").as_deref(), Some("<Rust as Grammar>::items"));
/// assert_eq!(code_name("reef link ls"), None);
/// assert_eq!(code_name("self.f"), None);
/// assert_eq!(code_name("Vec<String>"), None);
/// assert_eq!(code_name("String"), None);
/// // a name of one part is a type's or a constant's, or snake_case
/// assert_eq!(code_name("Scene").as_deref(), Some("Scene"));
/// assert_eq!(code_name("read_commit").as_deref(), Some("read_commit"));
/// assert_eq!(code_name("confirm"), None);
/// ```
pub fn code_name(span: &str) -> Option<String> {
    // a call's parens and the crate's own root say nothing of which item it is
    let mut name = span.trim();
    for call in ["()", "(..)", "(...)"] {
        if let Some(cut) = name.strip_suffix(call) {
            name = cut;
            break;
        }
    }
    let name = name.strip_prefix("crate::").unwrap_or(name);
    // a trait's method on a type, `<T as Tr>::m`, kept as written
    if let Some(qualified) = name.strip_prefix('<') {
        let (head, member) = qualified.rsplit_once(">::")?;
        let (owner, via) = head.split_once(" as ")?;
        let named = is_path(owner) && is_path(via) && is_path(member);
        return named.then(|| format!("<{owner} as {via}>::{member}"));
    }
    // a member written as a field is, on a type named by its last part
    let name = match name.split_once('.') {
        Some((head, member)) if capitalised(head) && !member.contains('.') => {
            format!("{head}::{member}")
        }
        Some(_) => return None,
        None => name.to_string(),
    };
    // a plain word alone is rarely an item's name, and a name std gives, alone, is std's
    let alone = !name.contains("::");
    if alone && !capitalised(&name) && !name.contains('_') {
        return None;
    }
    if STD_NAMES.contains(&name.as_str()) {
        return None;
    }
    is_path(&name).then_some(name)
}

/// Whether a path's last part starts with a capital, as a type's name does
///
/// # Arguments
///
/// * `path` - The path
fn capitalised(path: &str) -> bool {
    path.rsplit("::")
        .next()
        .is_some_and(|last| last.starts_with(|first: char| first.is_ascii_uppercase()))
}

/// Whether text is a path of identifiers joined by `::`, none of them `self`, `Self`, `super` or
/// `crate`
///
/// # Arguments
///
/// * `text` - The text
fn is_path(text: &str) -> bool {
    text.split("::").all(|part| {
        let mut chars = part.chars();
        chars
            .next()
            .is_some_and(|first| first == '_' || first.is_ascii_alphabetic())
            && chars.all(|next| next == '_' || next.is_ascii_alphanumeric())
            && !matches!(part, "self" | "Self" | "super" | "crate")
    })
}

/// Whether modules a name writes are among an item's, in order, as a `pub use` that lifts an
/// item past modules between leaves them out
///
/// # Arguments
///
/// * `written` - The modules the name writes
/// * `module` - The item's module, its crate's name first
fn within(written: &[&str], module: &[String]) -> bool {
    let mut parts = module.iter();
    written
        .iter()
        .all(|wanted| parts.any(|part| part == wanted))
}

/// A name with a repeat's `#2`, `#3` and so on left out, so repeats answer to the same names
///
/// # Arguments
///
/// * `name` - An item's name, or a part of it
fn unrepeated(name: &str) -> &str {
    match name.rsplit_once('#') {
        Some((head, count)) if count.chars().all(|digit| digit.is_ascii_digit()) => head,
        _ => name,
    }
}

/// An item a name finds: its file, and its name as a link names it there
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    /// Its file's path from the repo's root
    pub path: String,
    /// Its name as a link names it: its plain name where that names it alone in its file, else
    /// its own
    pub name: String,
}

impl Found {
    /// The link that ties it, watching its signature
    pub fn link(&self) -> CodeLink {
        CodeLink {
            path: self.path.clone(),
            name: self.name.clone(),
            body: false,
        }
    }

    /// Its file and plain name, as a tie of it is told from a tie of another
    fn key(&self) -> (String, String) {
        (self.path.clone(), plain(&self.name))
    }
}

/// The items of a tree, each by every name a section could write it by (C190)
#[derive(Debug, Clone, Default)]
pub struct Names {
    /// Each item added
    items: Vec<Found>,
    /// The module each item's file names, its crate's name first, by its place in `items`
    modules: Vec<Vec<String>>,
    /// The items each of their own names finds, by their place in `items`: an item's plain name,
    /// and a trait's method on a type's own name
    by: HashMap<String, BTreeSet<usize>>,
    /// Each file's own module by its module's last part
    files: HashMap<String, BTreeSet<usize>>,
}

impl Names {
    /// Adds the items of one file that `keep` keeps
    ///
    /// A name finds an item by its plain name, after any of the modules above it in order, so
    /// `Resolver::resolve`, `tie::Resolver::resolve` and `reef::Resolver::resolve`, as a `pub
    /// use` names it, all find `reef::tie::Resolver::resolve`, but `resolve` alone never does. A
    /// file's own module is found by its last part after one above it at least, `reef::tie` or
    /// `outline::rust`.
    ///
    /// # Arguments
    ///
    /// * `path` - The file's path from the repo's root
    /// * `module` - The module its path names, its crate's name first
    /// * `items` - Every item of the file, which says whether a plain name names one alone
    /// * `keep` - Which of them to add
    ///
    /// # Examples
    ///
    /// ```
    /// use reef::tie::suggest::Names;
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
    /// let mut names = Names::default();
    /// names.add("src/tie.rs", "reef::tie", &[item("Resolver::resolve")], |_| true);
    /// assert_eq!(names.unique("tie::Resolver::resolve").unwrap().name, "Resolver::resolve");
    /// assert!(names.unique("reef::Resolver::resolve").is_some());
    /// assert!(names.unique("resolve").is_none());
    /// ```
    pub fn add(
        &mut self,
        path: &str,
        module: &str,
        items: &[CodeItem],
        keep: impl Fn(&CodeItem) -> bool,
    ) {
        let module: Vec<String> = module
            .split("::")
            .filter(|part| !part.is_empty())
            .map(String::from)
            .collect();
        for item in items.iter().filter(|item| keep(item)) {
            // an impl block is named by its header, which no span writes as a name
            let plain_name = item.plain();
            if plain_name.contains(' ') {
                continue;
            }
            // the name a link gives it, as `resolve`'s closest are named
            let link = match named(items, &plain_name).as_slice() {
                [only] if only.name == item.name => plain_name.clone(),
                _ => item.name.clone(),
            };
            let at = self.items.len();
            self.items.push(Found {
                path: path.to_string(),
                name: link,
            });
            self.modules.push(module.clone());
            // its own name's parts, a repeat's count left out
            let own: Vec<&str> = plain_name
                .split("::")
                .filter(|part| !part.is_empty())
                .map(unrepeated)
                .collect();
            // a file's own module, by its module's last part
            if own.is_empty() {
                if let Some(last) = module.last() {
                    self.files.entry(last.clone()).or_default().insert(at);
                }
                continue;
            }
            // its plain name
            self.by.entry(own.join("::")).or_default().insert(at);
            // and a trait's method on a type by its own name too
            if item.name != plain_name {
                let exact = unrepeated(&item.name).to_string();
                self.by.entry(exact).or_default().insert(at);
            }
        }
    }

    /// Every item a name finds: its own name after the modules above it, in order, those
    /// between left out
    ///
    /// # Arguments
    ///
    /// * `name` - The name, as [`code_name`] reads it
    pub fn find(&self, name: &str) -> Vec<&Found> {
        let mut found: BTreeSet<usize> = BTreeSet::new();
        // a trait's method on a type is found by its own name alone
        if name.starts_with('<') {
            found.extend(self.by.get(name).into_iter().flatten());
        } else {
            // each split of it into the modules above an item and the item's own name
            let parts: Vec<&str> = name.split("::").collect();
            for split in 0..parts.len() {
                let own = parts[split..].join("::");
                for at in self.by.get(&own).into_iter().flatten() {
                    if within(&parts[..split], &self.modules[*at]) {
                        found.insert(*at);
                    }
                }
            }
            // and a file's own module by its last part, after those above it
            if let [above @ .., last] = parts.as_slice()
                && !above.is_empty()
            {
                for at in self.files.get(*last).into_iter().flatten() {
                    let module = &self.modules[*at];
                    if within(above, &module[..module.len() - 1]) {
                        found.insert(*at);
                    }
                }
            }
        }
        found.into_iter().map(|at| &self.items[at]).collect()
    }

    /// The one item a name finds, or `None` where it finds none or several
    ///
    /// # Arguments
    ///
    /// * `name` - The name, as [`code_name`] reads it
    pub fn unique(&self, name: &str) -> Option<&Found> {
        match self.find(name).as_slice() {
            [only] => Some(only),
            _ => None,
        }
    }

    /// Whether it holds an item
    ///
    /// # Arguments
    ///
    /// * `found` - The item
    pub fn holds(&self, found: &Found) -> bool {
        self.items.contains(found)
    }
}

/// A text a suggestion reads: a section of a page or a doc, or a note
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Text {
    /// Where it is kept
    pub place: TiedPlace,
    /// Each code span it writes
    pub spans: Vec<CodeSpan>,
    /// The file and plain name of each item its `code:` links tie already
    pub tied: BTreeSet<(String, String)>,
}

impl Text {
    /// A text, its ties read from its `code:` links as written
    ///
    /// # Arguments
    ///
    /// * `place` - Where it is kept
    /// * `spans` - Each code span it writes
    /// * `links` - Each `code:` link it writes
    pub fn new<S: AsRef<str>>(place: TiedPlace, spans: Vec<CodeSpan>, links: &[S]) -> Self {
        // a link that doesn't read ties nothing, and was refused as it was written
        let tied = links
            .iter()
            .filter_map(|link| CodeLink::parse(link.as_ref()).ok())
            .map(|link| (link.path, plain(&link.name)))
            .collect();
        Text { place, spans, tied }
    }
}

/// A tie offered: where, the name as its text writes it, the link that would tie it, and whether
/// the node this checkout is on changed its item
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Offer {
    /// Where the name is written
    pub place: TiedPlace,
    /// The name, as written between its backticks
    pub name: String,
    /// The link that would tie it
    pub link: CodeLink,
    /// Whether the node this checkout is on changed the item
    pub changed: bool,
}

impl Offer {
    /// The command that accepts it
    ///
    /// # Examples
    ///
    /// ```
    /// use reef::tie::TiedPlace;
    /// use reef::tie::suggest::Offer;
    /// use reef_api::{NoteScope, TieHome};
    /// use reef_model::CodeLink;
    ///
    /// let link = CodeLink::parse("code:src/lib.rs::<S%20as%20T>::m").unwrap();
    /// let section = TiedPlace::Section { home: TieHome::Page, path: "design/a.md".into(), anchor: "".into(), project: true };
    /// let offer = Offer { place: section, name: "<S as T>::m".into(), link: link.clone(), changed: false };
    /// assert_eq!(offer.accept(), "reef link accept design/a.md# '<S as T>::m' code:src/lib.rs::<S%20as%20T>::m --scope project");
    /// let note = TiedPlace::Note { name: "a-trap".into(), scope: NoteScope::Project };
    /// let offer = Offer { place: note, name: "m".into(), link, changed: true };
    /// assert!(offer.accept().starts_with("reef link accept note:a-trap 'm' code:"));
    /// ```
    pub fn accept(&self) -> String {
        // a name is identifiers, `::`, `<`, `>` and ` as `, so single quotes always hold it
        match &self.place {
            TiedPlace::Note { name, .. } => {
                format!("reef link accept note:{name} '{}' {}", self.name, self.link)
            }
            TiedPlace::Section {
                path,
                anchor,
                project,
                ..
            } => {
                let scope = if *project { " --scope project" } else { "" };
                format!(
                    "reef link accept {path}#{anchor} '{}' {}{scope}",
                    self.name, self.link
                )
            }
        }
    }
}

/// The ties texts' names ask for: each name in a code span outside a link that finds exactly one
/// item of the repo, or that finds several of which the node this checkout is on changed exactly
/// one, unless its text ties that item already or a span before it asked for it (C190)
///
/// The node's changes only choose among the items a name finds, so a member's own name alone,
/// which finds none, is never offered because the node changed some member of that name.
///
/// # Arguments
///
/// * `texts` - The texts
/// * `repo` - The repo's items
/// * `changed` - The items the node this checkout is on changed, if one was started
pub fn offers(texts: &[Text], repo: &Names, changed: Option<&Names>) -> Vec<Offer> {
    let mut found = Vec::new();
    for text in texts {
        // what it ties already, and what it was offered, each asked for once
        let mut asked = text.tied.clone();
        for span in text.spans.iter().filter(|span| !span.linked) {
            let Some(name) = code_name(&span.text) else {
                continue;
            };
            // the one item of the repo it names, else the one of those the node changed
            let touched = |item: &Found| changed.is_some_and(|changed| changed.holds(item));
            let (item, by_node) = match repo.find(&name).as_slice() {
                [] => continue,
                [only] => (*only, touched(only)),
                several => {
                    let mut changed = several.iter().filter(|item| touched(item));
                    match (changed.next(), changed.next()) {
                        (Some(only), None) => (*only, true),
                        _ => continue,
                    }
                }
            };
            if !asked.insert(item.key()) {
                continue;
            }
            found.push(Offer {
                place: text.place.clone(),
                name: span.text.clone(),
                link: item.link(),
                changed: by_node,
            });
        }
    }
    found
}

/// Each offer, a line each: where its name is written, the link that would tie it, whether the
/// node changed its item, and the command that accepts it
///
/// # Arguments
///
/// * `offers` - The offers
/// * `node` - The node this checkout is on, if one was started
///
/// # Examples
///
/// ```
/// use reef::tie::TiedPlace;
/// use reef::tie::suggest::{Offer, listed_offers};
/// use reef_api::TieHome;
/// use reef_model::CodeLink;
///
/// let node = "reef/central/C44".parse().unwrap();
/// let place = TiedPlace::Section { home: TieHome::Repo, path: "docs/a.md".into(), anchor: "one".into(), project: false };
/// let link = CodeLink::parse("code:src/lib.rs::S::m").unwrap();
/// let offer = Offer { place, name: "m".into(), link, changed: true };
/// assert_eq!(
///     listed_offers(&[offer], Some(&node)),
///     "- doc `docs/a.md#one`: `m` is `code:src/lib.rs::S::m`, which `reef/central/C44` \
///      changed. If it describes it, `reef link accept docs/a.md#one 'm' code:src/lib.rs::S::m`\n"
/// );
/// ```
pub fn listed_offers(offers: &[Offer], node: Option<&NodeName>) -> String {
    let mut out = String::new();
    for offer in offers {
        // a changed item says which node changed it
        let changed = match (offer.changed, node) {
            (true, Some(node)) => format!(", which `{node}` changed"),
            _ => String::new(),
        };
        out.push_str(&format!(
            "- {}: `{}` is `{}`{changed}. If it describes it, `{}`\n",
            offer.place,
            offer.name,
            offer.link,
            offer.accept()
        ));
    }
    out
}

/// Every file of a tree, its blob by its path
///
/// # Arguments
///
/// * `checkout` - The checkout the tree is in
/// * `tree` - The tree's or a commit's id
fn files_of(checkout: &Checkout, tree: &str) -> anyhow::Result<BTreeMap<String, String>> {
    Ok(checkout.files_at(tree)?.into_iter().collect())
}

/// A blob's text as an ingest reads it, or `None` for one too large or not UTF-8
///
/// # Arguments
///
/// * `checkout` - The checkout the blob is in
/// * `blob` - The blob's id
fn blob_text(checkout: &Checkout, blob: &str) -> anyhow::Result<Option<String>> {
    let bytes = checkout.blob(blob)?;
    if bytes.len() > CODE_TEXT_MAX {
        return Ok(None);
    }
    Ok(String::from_utf8(bytes).ok())
}

/// A blob's items as its grammar reads them, or `None` for one too large, not UTF-8 or not
/// parsing, or no grammar reads
///
/// # Arguments
///
/// * `checkout` - The checkout the blob is in
/// * `path` - The file's path, which picks its grammar
/// * `blob` - The blob's id
fn items_of(checkout: &Checkout, path: &str, blob: &str) -> anyhow::Result<Option<Vec<CodeItem>>> {
    let Some(grammar) = grammar_for(path) else {
        return Ok(None);
    };
    Ok(blob_text(checkout, blob)?.and_then(|text| grammar.code(&text)))
}

/// Each file of a tree a grammar reads, with its module and items, parsed across the host's
/// cores since a whole repo's parse is most of a suggestion's time
///
/// # Arguments
///
/// * `checkout` - The checkout the tree is in
/// * `files` - Every file of the tree, its blob by its path
fn parsed(
    checkout: &Checkout,
    files: &BTreeMap<String, String>,
) -> anyhow::Result<Vec<(CodeFile, Vec<CodeItem>)>> {
    // each file's text, read from the repo one at a time, a file left unread passed over
    let mut texts: Vec<(CodeFile, String)> = Vec::new();
    for file in code_files(checkout, files) {
        if let Some(text) = blob_text(checkout, &file.blob)? {
            texts.push((file, text));
        }
    }
    // then parsed in a chunk a thread
    let threads = std::thread::available_parallelism().map_or(1, usize::from);
    let chunk = texts.len().div_ceil(threads).max(1);
    let parse = |part: &[(CodeFile, String)]| -> Vec<(CodeFile, Vec<CodeItem>)> {
        part.iter()
            .filter_map(|(file, text)| {
                let items = grammar_for(&file.path)?.code(text)?;
                Some((file.clone(), items))
            })
            .collect()
    };
    let found = std::thread::scope(|scope| {
        let handles: Vec<_> = texts
            .chunks(chunk)
            .map(|part| scope.spawn(move || parse(part)))
            .collect();
        // a thread's panic is the caller's, since items left out would make names look unique
        handles
            .into_iter()
            .map(|handle| {
                handle
                    .join()
                    .unwrap_or_else(|panic| std::panic::resume_unwind(panic))
            })
            .collect::<Vec<_>>()
    });
    Ok(found.into_iter().flatten().collect())
}

/// The items a node changed, new or with another body print than at its base
///
/// # Arguments
///
/// * `checkout` - The checkout the node's work happens in
/// * `before` - Every file of the node's base, its blob by its path
/// * `now` - Each file of the worktree a grammar reads, with its module and items
fn changed_names(
    checkout: &Checkout,
    before: &BTreeMap<String, String>,
    now: &[(CodeFile, Vec<CodeItem>)],
) -> anyhow::Result<Names> {
    let mut names = Names::default();
    for (file, items) in now {
        // a file as the base had it changed nothing
        let was = before.get(&file.path);
        if was == Some(&file.blob) {
            continue;
        }
        // each item's body print at the base, none for a file the node added
        let prints: HashMap<String, _> = match was {
            Some(blob) => items_of(checkout, &file.path, blob)?
                .unwrap_or_default()
                .into_iter()
                .map(|item| (item.name, item.body))
                .collect(),
            None => HashMap::new(),
        };
        let keep = |item: &CodeItem| prints.get(&item.name) != Some(&item.body);
        names.add(&file.path, &file.module, items, keep);
    }
    Ok(names)
}

/// Whether a file of a tree is in a book reef exports a plan to, whose `book.toml` runs reef's
/// preprocessor, so its text is the plan's, read from the service rather than from it
///
/// # Arguments
///
/// * `checkout` - The checkout the tree is in
/// * `files` - Every file of the tree, its blob by its path
/// * `path` - The file's path
fn in_reef_book(
    checkout: &Checkout,
    files: &BTreeMap<String, String>,
    path: &str,
) -> anyhow::Result<bool> {
    // each directory above it, nearest first, the repo's root last
    let mut dir = path;
    while let Some((parent, _)) = dir.rsplit_once('/') {
        dir = parent;
        if book_runs_reef(checkout, files, &format!("{dir}/book.toml"))? {
            return Ok(true);
        }
    }
    book_runs_reef(checkout, files, "book.toml")
}

/// Whether a tree's file at a path is an mdbook config that runs reef's preprocessor
///
/// # Arguments
///
/// * `checkout` - The checkout the tree is in
/// * `files` - Every file of the tree, its blob by its path
/// * `path` - The config's path
fn book_runs_reef(
    checkout: &Checkout,
    files: &BTreeMap<String, String>,
    path: &str,
) -> anyhow::Result<bool> {
    let Some(blob) = files.get(path) else {
        return Ok(false);
    };
    let text = String::from_utf8_lossy(&checkout.blob(blob)?).into_owned();
    Ok(text.contains("[preprocessor.reef]"))
}

/// Each section of a page's or a doc's markdown as a text, those of one anchor only where
/// `only` names it
///
/// # Arguments
///
/// * `home` - Where its stamps are kept
/// * `path` - The page's or the doc's path
/// * `project` - Whether it is a page of the project's own
/// * `md` - Its markdown, its frontmatter included if it has any
/// * `only` - Whether to read a section only where this says so, by its anchor and text
fn section_texts(
    home: TieHome,
    path: &str,
    project: bool,
    md: &str,
    only: impl Fn(&str, &str) -> bool,
) -> Vec<Text> {
    sections(doc_body(md))
        .into_iter()
        .filter(|section| only(&section.anchor, &section.text))
        .map(|section| {
            let place = TiedPlace::Section {
                home,
                path: path.to_string(),
                anchor: section.anchor,
                project,
            };
            Text::new(place, section.spans, &section.links)
        })
        .collect()
}

/// A note as a text: the spans of its description and its body, its ties its `code:` links
///
/// # Arguments
///
/// * `stored` - The note
fn note_text(stored: &StoredNote) -> Text {
    let note = &stored.note;
    let mut spans = code_spans(&note.description);
    spans.extend(code_spans(&note.body));
    let place = TiedPlace::Note {
        name: note.name.clone(),
        scope: stored.scope,
    };
    Text::new(place, spans, &note.code_links())
}

/// Whether a note links a node by its id
///
/// # Arguments
///
/// * `stored` - The note
/// * `id` - The node's id
fn links_node(stored: &StoredNote, id: &str) -> bool {
    stored
        .note
        .links
        .iter()
        .any(|link| matches!(NoteLink::of(link), NoteLink::Node { id: linked, .. } if linked == id))
}

/// A doc's or a page's text from a tree's blob, `None` for none or one not UTF-8
///
/// # Arguments
///
/// * `checkout` - The checkout the blob is in
/// * `blob` - The blob's id, if there is one
fn text_of(checkout: &Checkout, blob: Option<&String>) -> anyhow::Result<Option<String>> {
    match blob {
        Some(blob) => Ok(String::from_utf8(checkout.blob(blob)?).ok()),
        None => Ok(None),
    }
}

/// The text a node wrote of its own: each section of a repo doc its diff changed whose text
/// differs from the base's, every section of the plan's and its project's pages edited since it
/// started, as the service keeps no older text of a page, and each note that links it
///
/// # Arguments
///
/// * `client` - The service's client
/// * `checkout` - The checkout the node's work happens in
/// * `plan` - The node's plan
/// * `record` - The node's work record
/// * `before` - Every file of the node's base, its blob by its path
/// * `now` - Every file of its worktree as a seal takes it
async fn own_texts(
    client: &Client,
    checkout: &Checkout,
    plan: &PlanName,
    record: &WorkRecord,
    before: &BTreeMap<String, String>,
    now: &BTreeMap<String, String>,
) -> anyhow::Result<Vec<Text>> {
    let mut texts = Vec::new();
    // the plan's pages and its project's edited since the node started, each whole
    let mut paged: BTreeSet<String> = BTreeSet::new();
    let listings = [
        (
            PagesOf::Plan(plan),
            false,
            Some(client.pages(PagesOf::Plan(plan)).await?),
        ),
        (
            PagesOf::Project(&plan.project),
            true,
            client.project_pages(&plan.project).await?,
        ),
    ];
    for (of, project, listing) in listings {
        for stored in listing.map(|listing| listing.pages).unwrap_or_default() {
            paged.insert(stored.path.clone());
            let history = client.page_history(of, &stored.path, None).await?;
            let edited = history
                .edits
                .first()
                .is_some_and(|edit| edit.at >= record.started_at);
            if edited {
                texts.extend(section_texts(
                    TieHome::Page,
                    &stored.path,
                    project,
                    &stored.text,
                    |_, _| true,
                ));
            }
        }
    }
    // each repo doc the diff changed, past a page at its path, Claude Code's own files and a
    // book reef exports, its sections whose text the base had otherwise
    for (path, blob) in now {
        if !path.ends_with(".md") || before.get(path) == Some(blob) || paged.contains(path) {
            continue;
        }
        if path.starts_with(".claude/") {
            continue;
        }
        if in_reef_book(checkout, now, path)? {
            continue;
        }
        let Some(text) = text_of(checkout, Some(blob))? else {
            continue;
        };
        let was: BTreeMap<String, String> = text_of(checkout, before.get(path))?
            .map(|old| {
                sections(doc_body(&old))
                    .into_iter()
                    .map(|section| (section.anchor, section.text.trim().to_string()))
                    .collect()
            })
            .unwrap_or_default();
        texts.extend(section_texts(
            TieHome::Repo,
            path,
            false,
            &text,
            |anchor, now| was.get(anchor).map(String::as_str) != Some(now.trim()),
        ));
    }
    // and each note that links the node
    if let Some(listing) = client.notes(NotesOf::Plan(plan)).await? {
        texts.extend(
            listing
                .notes
                .iter()
                .filter(|stored| links_node(stored, &record.node.id))
                .map(note_text),
        );
    }
    Ok(texts)
}

/// A page's or a doc's path and the one anchor named, if one is: `PATH#ANCHOR`, `#` alone for
/// the text before the first heading
///
/// # Arguments
///
/// * `place` - The place as written
fn split_place(place: &str) -> (&str, Option<&str>) {
    match place.split_once('#') {
        Some((path, anchor)) => (path, Some(anchor)),
        None => (place, None),
    }
}

/// The text of the one place named: a note, `note:<NAME>`, or a page's or a repo doc's sections,
/// one of them where an anchor is named
///
/// A page the service keeps hides the repo's doc at its path.
///
/// # Arguments
///
/// * `client` - The service's client
/// * `checkout` - The writer's checkout
/// * `plan` - The plan whose notes, pages and docs are read
/// * `project_pages` - Whether a page is the project's own rather than the plan's
/// * `place` - The place
async fn place_texts(
    client: &Client,
    checkout: &Checkout,
    plan: &PlanName,
    project_pages: bool,
    place: &str,
) -> anyhow::Result<Vec<Text>> {
    // a note, the nearest of its name
    if let Some(name) = place.strip_prefix(NOTE_SCHEME) {
        let stored = plan_note(client, plan, name).await?;
        return Ok(vec![note_text(&stored)]);
    }
    // else a page, or the repo's doc at its path
    let (path, anchor) = split_place(place);
    let texts = match page_or_doc(client, checkout, plan, project_pages, path).await? {
        PageOrDoc::Page(text) => {
            section_texts(TieHome::Page, path, project_pages, &text, |a, _| {
                anchor.is_none_or(|anchor| anchor == a)
            })
        }
        PageOrDoc::Doc(text) => section_texts(TieHome::Repo, path, false, &text, |a, _| {
            anchor.is_none_or(|anchor| anchor == a)
        }),
    };
    if let Some(anchor) = anchor
        && texts.is_empty()
    {
        anyhow::bail!("`{path}` has no section `#{anchor}`");
    }
    Ok(texts)
}

/// The nearest note of a name the plan reads: its own, its project's or the caller's
///
/// # Arguments
///
/// * `client` - The service's client
/// * `plan` - The plan
/// * `name` - The note's name
async fn plan_note(client: &Client, plan: &PlanName, name: &str) -> anyhow::Result<StoredNote> {
    let listing = client.notes(NotesOf::Plan(plan)).await?.unwrap_or_default();
    listing
        .notes
        .into_iter()
        .find(|stored| stored.note.name == name)
        .ok_or_else(|| anyhow::anyhow!("`{plan}` reads no note `{name}`"))
}

/// A page's text or a repo doc's, whichever the path names
enum PageOrDoc {
    /// A page the service keeps, its text as it keeps it
    Page(String),
    /// A markdown file of the repo, its text as the worktree has it
    Doc(String),
}

/// The page the service keeps at a path, or failing that the repo's doc there
///
/// # Arguments
///
/// * `client` - The service's client
/// * `checkout` - The writer's checkout
/// * `plan` - The plan whose pages are read
/// * `project_pages` - Whether to read the project's own pages rather than the plan's
/// * `path` - The page's or doc's path
async fn page_or_doc(
    client: &Client,
    checkout: &Checkout,
    plan: &PlanName,
    project_pages: bool,
    path: &str,
) -> anyhow::Result<PageOrDoc> {
    // a page of the scope named
    let listing = match project_pages {
        true => client
            .project_pages(&plan.project)
            .await?
            .unwrap_or_default(),
        false => client.pages(PagesOf::Plan(plan)).await?,
    };
    if let Some(stored) = listing.pages.into_iter().find(|stored| stored.path == path) {
        return Ok(PageOrDoc::Page(stored.text));
    }
    // else the plan's repo doc, as the worktree has it
    let file = checkout.root().join(path);
    if !project_pages && path.ends_with(".md") && file.is_file() {
        let text = std::fs::read_to_string(&file)
            .map_err(|error| anyhow::anyhow!("reading {}: {error}", file.display()))?;
        return Ok(PageOrDoc::Doc(text));
    }
    let whose = if project_pages {
        "the project"
    } else {
        "the plan"
    };
    anyhow::bail!(
        "{whose} keeps no page `{path}`, and {} holds no doc there",
        checkout.root().display()
    )
}

/// `reef link suggest`: the ties the node this worktree is on's own text asks for, or one
/// place's, each with the command that accepts it (C190)
///
/// # Arguments
///
/// * `client` - The service's client
/// * `cwd` - The working directory, in the writer's checkout
/// * `pick` - The plan named, if one was
/// * `project_pages` - Whether a page named is the project's own rather than the plan's
/// * `place` - The one place to read, `PATH[#ANCHOR]` or `note:<NAME>`, else the node's own text
/// * `out` - Where to list them
pub async fn suggest<W: Write>(
    client: &Client,
    cwd: &Path,
    pick: &PlanPick,
    project_pages: bool,
    place: Option<&str>,
    out: &mut W,
) -> anyhow::Result<()> {
    // the checkout, its plan, and the node started last in it, if one was
    let (checkout, project) =
        checkout_in(client, cwd, &pick.project, "suggest the ties of").await?;
    let plan = cli::picked_plan(client, cwd, pick).await?;
    let record = cli::worktree_record(client, &project, checkout.root()).await?;
    // the tree: the node's two sides, or the worktree as it is
    let (before, now) = match &record {
        Some(record) => {
            let (base, tree) = capture::sides(&checkout, &record.start)?;
            (
                Some(files_of(&checkout, &base)?),
                files_of(&checkout, &tree)?,
            )
        }
        None => (None, files_of(&checkout, &checkout.snapshot()?)?),
    };
    // every item of it, and those the node changed
    let items = parsed(&checkout, &now)?;
    let mut repo = Names::default();
    for (file, found) in &items {
        repo.add(&file.path, &file.module, found, |_| true);
    }
    let changed = match &before {
        Some(before) => Some(changed_names(&checkout, before, &items)?),
        None => None,
    };
    // the texts it reads: the place named, else the node's own
    let texts = match (place, &record, &before) {
        (Some(place), _, _) => place_texts(client, &checkout, &plan, project_pages, place).await?,
        (None, Some(record), Some(before)) => {
            own_texts(client, &checkout, &plan, record, before, &now).await?
        }
        _ => anyhow::bail!(
            "no node of `{}` has been started in {}, so it has no text of its own: name a page, \
             a doc or `note:<NAME>`, or `reef take <ID> --here` starts one",
            project.name,
            checkout.root().display()
        ),
    };
    // what they ask for, said with whose text it is
    let node = record.as_ref().map(|record| &record.node);
    let whose = match (place, node) {
        (Some(place), _) => format!("`{place}`"),
        (None, Some(node)) => format!("the text `{node}` wrote"),
        (None, None) => unreachable!("a bare run with no node was refused above"),
    };
    let offered = offers(&texts, &repo, changed.as_ref());
    if offered.is_empty() {
        writeln!(out, "no name in {whose} asks for a tie it doesn't hold")?;
        return Ok(());
    }
    writeln!(out, "{whose} names these items, which it doesn't tie yet:")?;
    write!(out, "{}", listed_offers(&offered, node))?;
    Ok(())
}

/// Markdown with one section's first writing of a name in a code span, outside a link, made a
/// link to an item of code, or `None` where the section writes no such span
///
/// # Arguments
///
/// * `md` - The page's or doc's markdown, its frontmatter included if it has any
/// * `anchor` - The section's anchor
/// * `name` - The name, as written between its backticks
/// * `link` - The link
///
/// # Examples
///
/// ```
/// use reef::tie::suggest::linked;
/// use reef_model::CodeLink;
///
/// let link = CodeLink::parse("code:src/lib.rs::S::m").unwrap();
/// let md = "# A\n\n`S::m` and `S::m`.\n\n# B\n\n`S::m`.\n";
/// assert_eq!(
///     linked(md, "b", "S::m", &link).unwrap(),
///     "# A\n\n`S::m` and `S::m`.\n\n# B\n\n[`S::m`](code:src/lib.rs::S::m).\n"
/// );
/// assert!(linked(md, "c", "S::m", &link).is_none());
/// ```
pub fn linked(md: &str, anchor: &str, name: &str, link: &CodeLink) -> Option<String> {
    // the section's spans sit in the body, after any frontmatter
    let body = doc_body(md);
    let offset = md.len() - body.len();
    let section = sections(body)
        .into_iter()
        .find(|section| section.anchor == anchor)?;
    let span = section
        .spans
        .into_iter()
        .find(|span| !span.linked && span.text == name)?;
    // the span as written, backticks and all, made the link's text
    let (start, end) = (offset + span.range.start, offset + span.range.end);
    Some(format!(
        "{}[{}]({link}){}",
        &md[..start],
        &md[start..end],
        &md[end..]
    ))
}

/// `reef link accept`: ties a name a section or a note writes to the item a link names, as
/// `reef link suggest` offered it, and stamps it at this checkout (C190)
///
/// A page's section has its first writing of the name outside a link made the link and the
/// page put, which stamps it; a repo doc's is written in the worktree and its sections stamped
/// there, as a confirm stamps them, and its commit stamps them again; a note gains the link in
/// its `links:` and is put in its own scope. A link that resolves to no one item refuses it,
/// naming the closest.
///
/// # Arguments
///
/// * `client` - The service's client
/// * `cwd` - The working directory, in the writer's checkout
/// * `pick` - The plan named, if one was
/// * `project_pages` - Whether a page named is the project's own rather than the plan's
/// * `place` - `PATH#ANCHOR`, or `note:<NAME>`
/// * `name` - The name, as written between its backticks
/// * `link` - The `code:` link that ties it
/// * `out` - Where to say what was tied
#[allow(clippy::too_many_arguments)]
pub async fn accept<W: Write>(
    client: &Client,
    cwd: &Path,
    pick: &PlanPick,
    project_pages: bool,
    place: &str,
    name: &str,
    link: &str,
    out: &mut W,
) -> anyhow::Result<()> {
    // the link, which must read before anything is written
    let link = CodeLink::parse(link).map_err(|error| anyhow::anyhow!("{error}"))?;
    let plan = cli::picked_plan(client, cwd, pick).await?;
    // a note gains the link among its own, in its own scope
    if let Some(note_name) = place.strip_prefix(NOTE_SCHEME) {
        return accept_note(client, cwd, &plan, note_name, name, &link, out).await;
    }
    // a section is named by its anchor, as an offer names it
    let (path, Some(anchor)) = split_place(place) else {
        anyhow::bail!(
            "name the section that writes `{name}`: `{place}#<ANCHOR>`, or `{place}#` for the \
             text before its first heading, as `reef link suggest` prints it"
        );
    };
    let checkout = Checkout::open(cwd)?;
    let at = |what: &str| match anchor.is_empty() {
        true => format!("{what} `{path}`"),
        false => format!("{what} `{path}#{anchor}`"),
    };
    let unwritten = |what: &str| {
        anyhow::anyhow!(
            "{} writes no `{name}` in a code span outside a link: it may be tied already",
            at(what)
        )
    };
    match page_or_doc(client, &checkout, &plan, project_pages, path).await? {
        // a page is put, which stamps its ties
        PageOrDoc::Page(_) => {
            let of = match project_pages {
                true => PagesOf::Project(&plan.project),
                false => PagesOf::Plan(&plan),
            };
            let mut stored = client.page(of, path).await?;
            stored.text =
                linked(&stored.text, anchor, name, &link).ok_or_else(|| unwritten("page"))?;
            writeln!(out, "tied `{name}` in {} to `{link}`", at("page"))?;
            let text = page::printed(&stored);
            let put = page::Put {
                path,
                text: &text,
                fork: false,
                flag: None,
            };
            page::put(client, of, put, cwd, out).await
        }
        // a doc is written in the worktree, then its sections stamped from it
        PageOrDoc::Doc(text) => {
            let text = linked(&text, anchor, name, &link).ok_or_else(|| unwritten("doc"))?;
            let ties = sections_put(&checkout, TieHome::Repo, path, &text)?.ok_or_else(|| {
                anyhow::anyhow!(
                    "{} has no commit yet, so nothing can be stamped at one",
                    checkout.root().display()
                )
            })?;
            std::fs::write(checkout.root().join(path), &text)?;
            writeln!(out, "tied `{name}` in {} to `{link}`", at("doc"))?;
            let stamped = client.put_ties(PagesOf::Plan(&plan), &ties).await?;
            writeln!(
                out,
                "stamped the ties of doc `{path}`'s sections at {}: {} stamped, {} kept, {} \
                 dropped",
                short(&ties.commit),
                stamped.stamped,
                stamped.kept,
                stamped.dropped
            )?;
            Ok(())
        }
    }
}

/// Ties a name a note writes: the link joins its `links:`, and it is put in its own scope,
/// which stamps it at this checkout
///
/// # Arguments
///
/// * `client` - The service's client
/// * `cwd` - The working directory, in the writer's checkout
/// * `plan` - The plan that reads the note
/// * `note_name` - The note's name
/// * `name` - The name, as written between its backticks
/// * `link` - The link that ties it
/// * `out` - Where to say what was tied
async fn accept_note<W: Write>(
    client: &Client,
    cwd: &Path,
    plan: &PlanName,
    note_name: &str,
    name: &str,
    link: &CodeLink,
    out: &mut W,
) -> anyhow::Result<()> {
    // the nearest note of its name, which must write the name
    let mut stored = plan_note(client, plan, note_name).await?;
    let text = note_text(&stored);
    if !text
        .spans
        .iter()
        .any(|span| !span.linked && span.text == name)
    {
        anyhow::bail!("note `{note_name}` writes no `{name}` in a code span outside a link");
    }
    // the link among its own, once
    if text.tied.contains(&(link.path.clone(), plain(&link.name))) {
        anyhow::bail!("note `{note_name}` ties `{link}` already");
    }
    stored.note.links.push(link.to_string());
    writeln!(out, "tied `{name}` in note `{note_name}` to `{link}`")?;
    // put back over the version read, in its own scope
    let of = match stored.scope {
        NoteScope::Plan => NotesOf::Plan(plan),
        NoteScope::Project => NotesOf::Project(&plan.project),
        NoteScope::Mine => NotesOf::Mine,
    };
    note::put(client, of, &note::printed(&stored), false, cwd, out).await
}

#[cfg(test)]
mod tests {
    use super::{Names, Text, code_name, offers};
    use crate::tie::TiedPlace;
    use reef_api::TieHome;
    use reef_api::code::{CodeItem, Fingerprint};
    use reef_api::outline::{ItemKind, Span};
    use reef_render::links::{code_links, code_spans};

    /// An item of a file, by its name and kind
    ///
    /// # Arguments
    ///
    /// * `name` - Its name in its file
    /// * `kind` - What kind of item it is
    fn item(name: &str, kind: ItemKind) -> CodeItem {
        CodeItem {
            name: name.to_string(),
            kind,
            owner: None,
            via: None,
            span: Span { start: 1, end: 1 },
            sig: Fingerprint(0),
            body: Fingerprint(0),
            signature: None,
        }
    }

    /// A repo of two crates: `a`'s `S` with `S::m` and `<S as T>::n`, its `run` and its module
    /// `a::tied`, and `b`'s own `S::m`, `Edited::Promoted` and `run#2` beside `run`
    fn repo() -> Names {
        let mut names = Names::default();
        let a = [
            item("", ItemKind::Mod),
            item("S", ItemKind::Struct),
            item("S::m", ItemKind::Fn),
            item("<S as T>::n", ItemKind::Fn),
            item("run", ItemKind::Fn),
        ];
        names.add("a/src/tied.rs", "a::tied", &a, |_| true);
        let b = [
            item("S::m", ItemKind::Fn),
            item("Edited::Promoted", ItemKind::Variant),
            item("run", ItemKind::Fn),
            item("run#2", ItemKind::Fn),
        ];
        names.add("b/src/lib.rs", "b", &b, |_| true);
        // and an `Index` that `c::index` lifts out of `project` by a `pub use`, beside `d`'s
        let index = [item("Index", ItemKind::Struct)];
        names.add(
            "c/src/index/project.rs",
            "c::index::project",
            &index,
            |_| true,
        );
        names.add("d/src/index.rs", "d::index", &index, |_| true);
        names
    }

    /// A doc's section writing a text, with no tie of its own
    ///
    /// # Arguments
    ///
    /// * `md` - Its markdown
    fn section(md: &str) -> Text {
        let place = TiedPlace::Section {
            home: TieHome::Repo,
            path: "docs/a.md".into(),
            anchor: "one".into(),
            project: false,
        };
        Text::new(place, code_spans(md), &code_links(md))
    }

    /// The links offered for a section's text, as written
    ///
    /// # Arguments
    ///
    /// * `md` - Its markdown
    /// * `changed` - The items the node changed, if one was started
    fn offered(md: &str, changed: Option<&Names>) -> Vec<String> {
        offers(&[section(md)], &repo(), changed)
            .into_iter()
            .map(|offer| format!("{} {}", offer.name, offer.link))
            .collect()
    }

    /// An offer is made only for a name that resolves to exactly one item of the repo (C190)
    #[test]
    fn an_offer_is_made_only_for_a_name_of_one_item() {
        // one item's names, by its crate's path or its file's
        assert_eq!(
            offered("`tied::S::m`", None),
            ["tied::S::m code:a/src/tied.rs::S::m"]
        );
        assert_eq!(
            offered("`a::tied::S::m()`", None),
            ["a::tied::S::m() code:a/src/tied.rs::S::m"]
        );
        assert_eq!(
            offered("`Edited::Promoted`", None),
            ["Edited::Promoted code:b/src/lib.rs::Edited::Promoted"]
        );
        // a trait's method on a type, named by its plain name where that names it alone
        assert_eq!(offered("`S.n`", None), ["S.n code:a/src/tied.rs::S::n"]);
        assert_eq!(
            offered("`<S as T>::n`", None),
            ["<S as T>::n code:a/src/tied.rs::S::n"]
        );
        assert_eq!(offered("`a::tied`", None), ["a::tied code:a/src/tied.rs"]);
        // a plain name two files share, a repeat's and a member's own name alone are none
        assert!(offered("`S::m`", None).is_empty());
        assert!(offered("`b::run`", None).is_empty());
        assert!(offered("`m` and `n`", None).is_empty());
        // nor a module by its own name alone, nor a name no item has
        assert!(offered("`tied` and `S::nothing`", None).is_empty());
        // and `S` is `a`'s alone, while `run` is both crates'
        assert_eq!(offered("`S` and `run`", None), ["S code:a/src/tied.rs::S"]);
        // a path may leave out modules between, as a `pub use` lifts an item past them, so
        // `index::Index` is both `c`'s and `d`'s, and `project::Index` `c`'s alone
        assert_eq!(
            offered("`a::S::m`", None),
            ["a::S::m code:a/src/tied.rs::S::m"]
        );
        assert!(offered("`index::Index`", None).is_empty());
        assert_eq!(
            offered("`project::Index`", None),
            ["project::Index code:c/src/index/project.rs::Index"]
        );
        assert_eq!(
            offered("`d::Index`", None),
            ["d::Index code:d/src/index.rs::Index"]
        );
    }

    /// A name the repo finds several items for is offered where the node changed exactly one of
    /// them, while a member's own name alone is never offered for a member the node changed
    /// (C190)
    #[test]
    fn a_nodes_changed_items_settle_a_name() {
        // the node changed b's `S::m` alone
        let b = [
            item("S::m", ItemKind::Fn),
            item("run", ItemKind::Fn),
            item("run#2", ItemKind::Fn),
        ];
        let mut changed = Names::default();
        changed.add("b/src/lib.rs", "b", &b, |item| item.name == "S::m");
        assert_eq!(
            offered("`S::m`", Some(&changed)),
            ["S::m code:b/src/lib.rs::S::m"]
        );
        let offer = &offers(&[section("`S::m`")], &repo(), Some(&changed))[0];
        assert!(offer.changed);
        assert!(offered("`m`", Some(&changed)).is_empty());
        // with both changed, which it means can't be told
        changed.add(
            "a/src/tied.rs",
            "a::tied",
            &[item("S::m", ItemKind::Fn)],
            |_| true,
        );
        assert!(offered("`S::m`", Some(&changed)).is_empty());
        // and an item of the repo a name finds alone is offered as it is, marked unchanged
        let offer = &offers(&[section("`Edited::Promoted`")], &repo(), Some(&changed))[0];
        assert!(!offer.changed);
    }

    /// A span in a link, in a fence, or of an item its section ties already, or asked for by a
    /// span before it, is offered nothing (C190)
    #[test]
    fn a_tied_or_linked_name_is_offered_nothing() {
        let md = "[`Edited::Promoted`](node:C1), and\n\n```\n`a::tied::S`\n```\n";
        assert!(offered(md, None).is_empty());
        let tied = "`a::tied::S::m` is [it](code:a/src/tied.rs::S::m?body).";
        assert!(offered(tied, None).is_empty());
        assert_eq!(offered("`tied::S::m` and `a::tied::S::m`", None).len(), 1);
    }

    /// What a span's text names, as the index keys it (C190)
    #[test]
    fn a_spans_name_reads_as_a_path() {
        assert_eq!(code_name(" S::m(..) ").as_deref(), Some("S::m"));
        assert_eq!(code_name("SCHEMA_ID").as_deref(), Some("SCHEMA_ID"));
        assert_eq!(code_name("crate::a::b").as_deref(), Some("a::b"));
        for none in [
            "S::m(x)",
            "reef link",
            "a/b.rs",
            "println!",
            "S::<T>",
            "a.b",
            "S.m.n",
            "",
            "1x",
            "Option",
            "self::x",
        ] {
            assert_eq!(code_name(none), None, "{none}");
        }
    }
}
