//! Code as a search reads it (C206): each item an ingest kept, a document of its own text, as
//! X11's spike read them (`spikes/x11-code/src/corpus.rs`)
//!
//! - **Every item but variants and fields,** which stay in their type's text.
//! - **An item's own text.** A container, such as a file's module, an inline module, an impl
//!   block or a trait, is its own lines less those of the items searched inside it, each of which
//!   leaves only its head, so no line is searched twice and a container reads as an outline of
//!   what it holds.
//! - **Its fields, weighted as X11 weighted them:** its path is its title, its doc comments and
//!   head its description, and its source its body, which code's analyzer splits with each
//!   camel-case name followed by its parts ([`Analyzer::code`](super::Analyzer::code)).
//! - **Linked as a tie names it,** `code:<file>::<name>`, or `code:<file>` for a file's own
//!   module, and kept in the project's scope, since a code index holds one branch's head alone.
//! - **Ranked as knowledge is** ([`ranked`]): BM25's best 100 and the vectors' fused by
//!   Reciprocal Rank Fusion, or BM25's alone before any item is embedded.

use reef_api::code::CodeItem;
use reef_api::outline::ItemKind;
use reef_api::{SearchHit, Wanted, Within};
use reef_model::code::CODE_SCHEME;

use super::documents::{Document, Facets, Kind, Scope, Source};
use super::project::Index;
use super::query::{self, Filter};

/// The most lines a head is read from, for a signature rustfmt broke over lines
const HEAD_LINES: usize = 12;

/// Whether an item is searched on its own: every kind but a variant or a field
///
/// # Arguments
///
/// * `kind` - The item's kind
pub fn searched(kind: ItemKind) -> bool {
    !matches!(kind, ItemKind::Variant | ItemKind::Field)
}

/// An item's link, as a `code:` tie names it: its file, then its name in it, or the file alone
/// for its own module
///
/// # Arguments
///
/// * `path` - Its file's path from the repo's root
/// * `name` - Its name in its file, empty for the file's own module
///
/// # Examples
///
/// ```
/// use reef_service::index::code::link;
///
/// assert_eq!(link("src/a.rs", "Widget::new"), "code:src/a.rs::Widget::new");
/// assert_eq!(link("src/a.rs", ""), "code:src/a.rs");
/// ```
pub fn link(path: &str, name: &str) -> String {
    match name.is_empty() {
        true => format!("{CODE_SCHEME}{path}"),
        false => format!("{CODE_SCHEME}{path}::{name}"),
    }
}

/// The file and the name an item's link names, or `None` for a link that isn't code's
///
/// # Arguments
///
/// * `link` - The link, as [`link`] makes it
///
/// # Examples
///
/// ```
/// use reef_service::index::code::linked;
///
/// assert_eq!(linked("code:src/a.rs::Widget::new"), Some(("src/a.rs", "Widget::new")));
/// assert_eq!(linked("code:src/a.rs"), Some(("src/a.rs", "")));
/// assert_eq!(linked("note:a"), None);
/// ```
pub fn linked(link: &str) -> Option<(&str, &str)> {
    // a path never holds `::`, so the first one ends it
    let rest = link.strip_prefix(CODE_SCHEME)?;
    Some(rest.split_once("::").unwrap_or((rest, "")))
}

/// A file's searched items, each a document of its own text
///
/// # Arguments
///
/// * `path` - The file's path from the repo's root
/// * `module` - The module it names, its crate's name first
/// * `text` - Its text
/// * `found` - Its items, as the ingest's walker read them
pub fn file_documents(path: &str, module: &str, text: &str, found: &[CodeItem]) -> Vec<Document> {
    // the file's lines, and the items searched on their own
    let lines: Vec<&str> = text.lines().collect();
    let kept: Vec<&CodeItem> = found.iter().filter(|item| searched(item.kind)).collect();
    // each item's head, from its own lines, so a container can leave it for an item inside
    let heads: Vec<String> = kept
        .iter()
        .map(|item| head(span_lines(&lines, item)))
        .collect();
    let mut made = Vec::with_capacity(kept.len());
    for (at, item) in kept.iter().enumerate() {
        // the searched items inside it, outermost first, each left as its head
        let inner = inside(&kept, at);
        let own = own_lines(&lines, item, &inner, &kept, &heads);
        let docs_text = docs(span_lines(&lines, item));
        // its path: its module's, then its name in its file
        let item_path = if item.name.is_empty() {
            module.to_string()
        } else if module.is_empty() {
            item.name.clone()
        } else {
            format!("{module}::{}", item.name)
        };
        made.push(Document {
            scope: Scope::Project,
            source: Source::Code(path.to_string()),
            link: link(path, &item.name),
            kind: Kind::Code,
            description: format!("{docs_text}\n{}", heads[at]),
            body: own.join("\n"),
            facets: Facets {
                listed: Some(listed(item.kind, &item_path)),
                head: Some(heads[at].clone()),
                ..Facets::default()
            },
            title: item_path,
        });
    }
    made
}

/// An item's kind and path as a hit's title, its kind first unless its path says it, as an
/// impl block's does
///
/// # Arguments
///
/// * `kind` - The item's kind
/// * `path` - Its path
///
/// # Examples
///
/// ```
/// use reef_api::outline::ItemKind;
/// use reef_service::index::code::listed;
///
/// assert_eq!(listed(ItemKind::Fn, "a::f"), "fn a::f");
/// assert_eq!(listed(ItemKind::Impl, "a::impl Grammar for Rust"), "a::impl Grammar for Rust");
/// ```
pub fn listed(kind: ItemKind, path: &str) -> String {
    match kind {
        // an impl block's name is `impl ...` already
        ItemKind::Impl => path.to_string(),
        _ => format!("{} {path}", kind.label()),
    }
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
    let mut line = item.span.start.max(1);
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
///
/// # Examples
///
/// ```
/// use reef_service::index::code::head;
///
/// let lines = ["/// Makes one", "#[inline]", "pub fn new(", "    count: u32,", ") -> Self {", "}"];
/// assert_eq!(head(&lines), "pub fn new(count: u32) -> Self");
/// ```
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
///
/// # Examples
///
/// ```
/// use reef_service::index::code::docs;
///
/// assert_eq!(docs(&["/// Makes", "///", "/// one", "#[inline]", "fn new() {}"]), "Makes one");
/// ```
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

/// The best items of a code index for a query, best first, each with its snippet: BM25's best
/// and the vectors' fused, as knowledge search fuses them, or BM25's alone where no vector is
/// given or none is kept yet
///
/// The service's search and the bench both rank by it, so the bench measures what is served.
///
/// # Arguments
///
/// * `index` - The code index
/// * `query` - The query's words
/// * `vector` - The query's vector, by the model that embedded the items, if any
/// * `limit` - How many hits to return at most
pub fn ranked(index: &Index, query: &str, vector: Option<&[f32]>, limit: usize) -> Vec<SearchHit> {
    // every item may be a hit, and no other kind of document is in a code index
    let wanted = Wanted {
        within: Some(Within::Code),
        limit,
        ..Wanted::default()
    };
    let filter = Filter {
        plan: None,
        user: None,
        wanted: &wanted,
    };
    match (vector, index.vectors()) {
        // its words' ranking and its meaning's fused
        (Some(vector), Some(vectors)) if !vectors.is_empty() => {
            query::fused(index.bm25(), vectors, query, vector, &filter)
        }
        // or its words' alone
        _ => query::hits(index.bm25(), query, &filter),
    }
}

#[cfg(test)]
mod tests {
    use super::{file_documents, linked, ranked};
    use crate::index::documents::{Document, Kind, Scope, Source};
    use crate::index::project::Index;
    use reef_api::HitKind;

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

    /// The file's documents, its items as reef's walker reads them
    fn documents() -> Vec<Document> {
        let found = reef::outline::grammar_for("src/widget.rs")
            .unwrap()
            .code(FILE)
            .unwrap();
        file_documents("src/widget.rs", "demo::widget", FILE, &found)
    }

    /// Each item is linked and pathed as a tie names it, kept in the project's scope as its
    /// file's, and its field isn't searched alone
    #[test]
    fn items_are_named_as_ties_name_them() {
        let docs = documents();
        let links: Vec<&str> = docs.iter().map(|doc| doc.link.as_str()).collect();
        assert_eq!(
            links,
            vec![
                "code:src/widget.rs",
                "code:src/widget.rs::Widget",
                "code:src/widget.rs::impl Widget",
                "code:src/widget.rs::Widget::new",
                "code:src/widget.rs::Widget::double",
            ]
        );
        let new = &docs[3];
        assert_eq!(new.title, "demo::widget::Widget::new");
        assert_eq!(new.kind, Kind::Code);
        assert_eq!(new.scope, Scope::Project);
        assert_eq!(new.source, Source::Code("src/widget.rs".to_string()));
        assert_eq!(
            new.facets.listed.as_deref(),
            Some("fn demo::widget::Widget::new")
        );
        assert_eq!(docs[0].title, "demo::widget");
        assert_eq!(linked(&new.link), Some(("src/widget.rs", "Widget::new")));
    }

    /// A struct keeps its fields, a fn's head is its signature on one line, and an item's docs
    /// and head are its description
    #[test]
    fn heads_and_docs_are_read() {
        let docs = documents();
        // the struct keeps its field, its docs its own
        assert!(docs[1].body.contains("pub count: u32"));
        assert_eq!(docs[1].facets.head.as_deref(), Some("pub struct Widget"));
        assert_eq!(docs[1].description, "A widget\npub struct Widget");
        // a signature rustfmt broke over lines is one line
        assert_eq!(
            docs[3].facets.head.as_deref(),
            Some("pub fn new(count: u32) -> Self")
        );
        assert_eq!(
            docs[3].description,
            "Makes one\npub fn new(count: u32) -> Self"
        );
        // and the module's docs are its inner ones
        assert!(docs[0].description.starts_with("Widgets, counted\n"));
    }

    /// A container keeps only its own lines, each searched item inside it left as its head
    #[test]
    fn containers_are_outlines() {
        let docs = documents();
        // the impl block holds its methods' heads, not their bodies
        let block = &docs[2].body;
        assert!(block.contains("    pub fn new(count: u32) -> Self"));
        assert!(block.contains("    pub fn double(&mut self)"));
        assert!(!block.contains("self.count *= 2"));
        // the file's module holds its own lines and its items' heads alone
        let module = &docs[0].body;
        assert!(module.contains("use std::fmt;"));
        assert!(module.contains("pub struct Widget"));
        assert!(module.contains("impl Widget"));
        assert!(!module.contains("pub fn new"));
        assert!(!module.contains("pub count"));
    }

    /// An item is found by a word of its docs, of its body, and by a part of its camel-case or
    /// snake-case name, its snippet marking the part, before any is embedded
    #[test]
    fn items_are_ranked_by_their_words() {
        // the widget's file beside one with a camel-case type and a snake-case fn
        let view = "/// Draws the graph\npub struct CodeView;\n\n/// Reads a kept file\npub fn read_blob() {\n    let hashed = 1;\n}\n";
        let found = reef::outline::grammar_for("src/view.rs")
            .unwrap()
            .code(view)
            .unwrap();
        let mut docs = documents();
        docs.extend(file_documents("src/view.rs", "demo::view", view, &found));
        let index = Index::build_code(docs);
        let first = |query: &str| ranked(&index, query, None, 10)[0].link.clone();
        // by a word of its docs, of its body, and a part of each name
        assert_eq!(first("doubles"), "code:src/widget.rs::Widget::double");
        assert_eq!(first("draws"), "code:src/view.rs::CodeView");
        assert_eq!(first("hashed"), "code:src/view.rs::read_blob");
        assert_eq!(first("view"), "code:src/view.rs::CodeView");
        assert_eq!(first("blob"), "code:src/view.rs::read_blob");
        // a hit is code's, titled by its kind and path, its snippet marking the part matched
        let hits = ranked(&index, "view", None, 10);
        assert_eq!(hits[0].kind, HitKind::Code);
        assert_eq!(hits[0].title, "struct demo::view::CodeView");
        let [from, to] = hits[0].snippet.marks[0];
        assert_eq!(&hits[0].snippet.text[from..to], "View");
    }
}
