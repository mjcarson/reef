//! A commit's code as X11 searches it: every item of every file reef's ingest reads, each with
//! its own text
//!
//! Files are read at a pinned commit by the ingest's own path: the commit's tree, each file's
//! module from its manifests ([`reef::code::code_files`]), and each blob's items
//! ([`reef::code::read_blob`]), so a file too large or that doesn't parse is left out as the
//! ingest leaves it. Every item is searched but variants and fields, which stay in their type's
//! text. A container, such as a file's module, an inline module, an impl block or a trait, is
//! its own lines less those of the items searched inside it, each of which leaves only its head,
//! so no line is embedded twice and a container reads as an outline of what it holds.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;

use reef::git::Checkout;
use reef_api::code::CodeItem;
use reef_api::outline::ItemKind;

/// The most lines a head is read from, for a signature rustfmt broke over lines
const HEAD_LINES: usize = 12;

/// One item searched
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct Item {
    /// What a hit on it leads with, as a `code:` tie names it: `<file>::<name>`, or the file
    /// alone for its own module
    pub link: String,
    /// Its path: its module's, then its name in its file
    pub path: String,
    /// Its kind, as a box's badge names it, such as `fn` or `struct`
    pub kind: String,
    /// Whether it is a member of a type, trait or impl, such as a method
    pub member: bool,
    /// Its head on one line: a fn's signature, a type's or an impl's first line
    pub head: String,
    /// Its doc comments, their markers dropped, on one line
    pub docs: String,
    /// Its own lines of source, each searched item inside it left as its head
    pub source: String,
    /// How many lines its own source holds
    pub lines: usize,
}

/// A project's items at one commit
#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct Corpus {
    /// The project
    pub project: String,
    /// The commit they were read at
    pub commit: String,
    /// How many files a grammar reads
    pub files: usize,
    /// The files left unread, each with why, as the ingest leaves them
    pub unread: Vec<(String, String)>,
    /// Every item searched, in file order
    pub items: Vec<Item>,
}

impl Corpus {
    /// Reads every item of a commit's code
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    /// * `repo` - Its checkout
    /// * `rev` - The commit, as a revision the checkout resolves
    pub fn read(project: &str, repo: &Path, rev: &str) -> anyhow::Result<Corpus> {
        // the commit, then every file of its tree and the module each names
        let checkout = Checkout::open(repo)?;
        let commit = checkout
            .commit(rev)?
            .ok_or_else(|| anyhow::anyhow!("{rev} names no commit in {}", repo.display()))?;
        let tree: BTreeMap<String, String> = checkout.files_at(&commit)?.into_iter().collect();
        let files = reef::code::code_files(&checkout, &tree);
        let mut items = Vec::new();
        let mut unread = Vec::new();
        for file in &files {
            // each file through its grammar, as the ingest reads its blob
            let Some(grammar) = reef::outline::grammar_for(&file.path) else {
                continue;
            };
            let blob = reef::code::read_blob(&checkout, grammar, &file.blob)?;
            if let Some(why) = blob.unread {
                unread.push((file.path.clone(), format!("{why:?}")));
                continue;
            }
            let text = blob.text.unwrap_or_default();
            items.extend(file_items(&file.path, &file.module, &text, &blob.items));
        }
        Ok(Corpus {
            project: project.to_string(),
            commit,
            files: files.len(),
            unread,
            items,
        })
    }

    /// Reads a corpus `x11-code corpus` wrote
    ///
    /// # Arguments
    ///
    /// * `path` - The corpus's JSON file
    pub fn load(path: &Path) -> anyhow::Result<Corpus> {
        // read and parse it, saying which file was wrong
        let text = std::fs::read_to_string(path)
            .map_err(|error| anyhow::anyhow!("reading {}: {error}", path.display()))?;
        serde_json::from_str(&text)
            .map_err(|error| anyhow::anyhow!("parsing {}: {error}", path.display()))
    }

    /// Reads a project's corpus from the folder `x11-code corpus` wrote it in
    ///
    /// # Arguments
    ///
    /// * `dir` - The folder, holding `<project>.json`
    /// * `project` - The project
    pub fn of(dir: &Path, project: &str) -> anyhow::Result<Corpus> {
        Corpus::load(&dir.join(format!("{project}.json")))
    }
}

/// Whether an item is searched on its own: every kind but a variant or a field
///
/// # Arguments
///
/// * `kind` - The item's kind
pub fn searched(kind: ItemKind) -> bool {
    !matches!(kind, ItemKind::Variant | ItemKind::Field)
}

/// A file's searched items, each with its own text
///
/// # Arguments
///
/// * `path` - The file's path from the repo's root
/// * `module` - The module it names, its crate's name first
/// * `text` - Its text
/// * `found` - Its items, as the grammar read them
pub fn file_items(path: &str, module: &str, text: &str, found: &[CodeItem]) -> Vec<Item> {
    // the file's lines, and the items searched on their own
    let lines: Vec<&str> = text.lines().collect();
    let kept: Vec<&CodeItem> = found.iter().filter(|item| searched(item.kind)).collect();
    // each item's head, from its own lines, so a container can leave it for an item inside
    let heads: Vec<String> = kept
        .iter()
        .map(|item| head(span_lines(&lines, item)))
        .collect();
    let mut items = Vec::with_capacity(kept.len());
    for (at, item) in kept.iter().enumerate() {
        // the searched items inside it, outermost first, each left as its head
        let inner = inside(&kept, at);
        let own = own_lines(&lines, item, &inner, &kept, &heads);
        let source = own.join("\n");
        let docs = docs(span_lines(&lines, item));
        let link = if item.name.is_empty() {
            path.to_string()
        } else {
            format!("{path}::{}", item.name)
        };
        let item_path = if item.name.is_empty() {
            module.to_string()
        } else if module.is_empty() {
            item.name.clone()
        } else {
            format!("{module}::{}", item.name)
        };
        items.push(Item {
            link,
            path: item_path,
            kind: item.kind.label().to_string(),
            member: item.owner.is_some(),
            head: heads[at].clone(),
            docs,
            lines: own.len(),
            source,
        });
    }
    items
}

/// The lines an item spans, its attributes and doc comments included
///
/// # Arguments
///
/// * `lines` - The file's lines
/// * `item` - The item
fn span_lines<'a>(lines: &'a [&'a str], item: &CodeItem) -> &'a [&'a str] {
    // its 1-based inclusive span, kept within the file
    let start = (item.span.start as usize)
        .saturating_sub(1)
        .min(lines.len());
    let end = (item.span.end as usize).min(lines.len()).max(start);
    &lines[start..end]
}

/// The searched items directly or deeply inside one, by index, outermost first
///
/// An item is inside another if its span lies within the other's and isn't the same span.
///
/// # Arguments
///
/// * `items` - The file's searched items
/// * `at` - The index of the item whose insides are wanted
fn inside(items: &[&CodeItem], at: usize) -> Vec<usize> {
    // every item within its span but itself, then the outermost of them first
    let outer = items[at].span;
    let mut inner: Vec<usize> = (0..items.len())
        .filter(|&i| {
            let span = items[i].span;
            i != at && span != outer && outer.start <= span.start && span.end <= outer.end
        })
        .collect();
    inner.sort_by_key(|&i| (items[i].span.start, std::cmp::Reverse(items[i].span.end)));
    inner
}

/// An item's own lines: its span, each outermost searched item inside it left as its head
///
/// # Arguments
///
/// * `lines` - The file's lines
/// * `item` - The item
/// * `inner` - The searched items inside it, outermost first
/// * `items` - The file's searched items
/// * `heads` - Each searched item's head
fn own_lines(
    lines: &[&str],
    item: &CodeItem,
    inner: &[usize],
    items: &[&CodeItem],
    heads: &[String],
) -> Vec<String> {
    // the span's lines in order, skipping each inner item's lines but for its head
    let mut own = Vec::new();
    let mut line = item.span.start;
    let mut inners = inner.iter().peekable();
    while line <= item.span.end && (line as usize) <= lines.len() {
        // an inner item starting here leaves its head, indented as its first line is
        if let Some(&&next) = inners.peek()
            && items[next].span.start == line
        {
            let first = lines[line as usize - 1];
            let indent = &first[..first.len() - first.trim_start().len()];
            if !heads[next].is_empty() {
                own.push(format!("{indent}{}", heads[next]));
            }
            line = items[next].span.end + 1;
            // and any item nested within the one skipped is skipped with it
            while let Some(&&skip) = inners.peek() {
                if items[skip].span.start < line {
                    inners.next();
                } else {
                    break;
                }
            }
            continue;
        }
        own.push(lines[line as usize - 1].to_string());
        line += 1;
    }
    own
}

/// Whether a line, trimmed, is a comment
///
/// # Arguments
///
/// * `trimmed` - The line with its indent dropped
fn is_comment(trimmed: &str) -> bool {
    trimmed.starts_with("//") || trimmed.starts_with("/*") || trimmed.starts_with('*')
}

/// An item's head on one line: its first lines of code after its attributes and comments, up
/// to the brace that opens its body or the semicolon that ends it
///
/// # Arguments
///
/// * `lines` - The item's lines
pub fn head(lines: &[&str]) -> String {
    // skip its doc comments, comments and attributes, an attribute until its brackets close
    let mut at = 0;
    let mut depth: i32 = 0;
    while at < lines.len() {
        let trimmed = lines[at].trim();
        if depth > 0 || trimmed.starts_with("#[") || trimmed.starts_with("#![") {
            depth += trimmed.matches('[').count() as i32 - trimmed.matches(']').count() as i32;
            at += 1;
            continue;
        }
        if trimmed.is_empty() || is_comment(trimmed) {
            at += 1;
            continue;
        }
        break;
    }
    // then its code, joined, until its body opens or it ends
    let mut joined = String::new();
    for line in lines.iter().skip(at).take(HEAD_LINES) {
        let trimmed = line.trim();
        if let Some(brace) = trimmed.find('{') {
            joined.push(' ');
            joined.push_str(&trimmed[..brace]);
            break;
        }
        joined.push(' ');
        joined.push_str(trimmed);
        if trimmed.ends_with(';') {
            break;
        }
    }
    // whitespace made one space, and a trailing comma before a close paren dropped
    let collapsed = joined.split_whitespace().collect::<Vec<_>>().join(" ");
    collapsed
        .replace(", )", ")")
        .replace("( ", "(")
        .trim()
        .to_string()
}

/// An item's doc comments, `///` and `//!`, their markers dropped, on one line
///
/// # Arguments
///
/// * `lines` - The item's lines
pub fn docs(lines: &[&str]) -> String {
    // each doc comment line before its code, its marker dropped
    let mut words = Vec::new();
    for line in lines {
        let trimmed = line.trim();
        if let Some(rest) = trimmed
            .strip_prefix("///")
            .or_else(|| trimmed.strip_prefix("//!"))
        {
            words.push(rest.trim().to_string());
        } else if trimmed.is_empty() || trimmed.starts_with('#') || is_comment(trimmed) {
            continue;
        } else {
            // the code starts, so a file's module reads only the inner docs above its first line
            break;
        }
    }
    words
        .into_iter()
        .filter(|word| !word.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A file's text: a module doc, a struct with a field, and an impl with two methods
    const FILE: &str = "\
//! Widgets, counted
use std::fmt;

/// A widget
#[derive(Debug)]
pub struct Widget {
    /// How many
    pub count: u32,
}

impl Widget {
    /// Makes one
    pub fn new(
        count: u32,
    ) -> Self {
        Widget { count }
    }

    /// Doubles it
    pub fn double(&mut self) {
        self.count *= 2;
    }
}
";

    /// The file's items, as reef's walker reads them
    fn items() -> Vec<Item> {
        let found = reef::outline::grammar_for("src/widget.rs")
            .unwrap()
            .code(FILE)
            .unwrap();
        file_items("src/widget.rs", "demo::widget", FILE, &found)
    }

    /// Each item is linked and pathed as a tie names it, and its field isn't searched alone
    #[test]
    fn items_are_named_as_ties_name_them() {
        let items = items();
        let links: Vec<&str> = items.iter().map(|item| item.link.as_str()).collect();
        assert_eq!(
            links,
            vec![
                "src/widget.rs",
                "src/widget.rs::Widget",
                "src/widget.rs::impl Widget",
                "src/widget.rs::Widget::new",
                "src/widget.rs::Widget::double",
            ]
        );
        assert_eq!(items[3].path, "demo::widget::Widget::new");
        assert!(items[3].member);
        assert!(!items[1].member);
    }

    /// A struct keeps its fields, and a fn's head is its signature on one line
    #[test]
    fn heads_and_docs_are_read() {
        let items = items();
        // the struct keeps its field, its docs its own
        assert!(items[1].source.contains("pub count: u32"));
        assert_eq!(items[1].head, "pub struct Widget");
        assert_eq!(items[1].docs, "A widget");
        // a signature rustfmt broke over lines is one line
        assert_eq!(items[3].head, "pub fn new(count: u32) -> Self");
        assert_eq!(items[3].docs, "Makes one");
        // and the module's docs are its inner ones
        assert_eq!(items[0].docs, "Widgets, counted");
    }

    /// A container keeps only its own lines, each searched item inside it left as its head
    #[test]
    fn containers_are_outlines() {
        let items = items();
        // the impl block holds its methods' heads, not their bodies
        let block = &items[2].source;
        assert!(block.contains("    pub fn new(count: u32) -> Self"));
        assert!(block.contains("    pub fn double(&mut self)"));
        assert!(!block.contains("self.count *= 2"));
        // the file's module holds its own lines and its items' heads alone
        let module = &items[0].source;
        assert!(module.contains("use std::fmt;"));
        assert!(module.contains("pub struct Widget"));
        assert!(module.contains("impl Widget"));
        assert!(!module.contains("pub fn new"));
        assert!(!module.contains("pub count"));
    }
}
