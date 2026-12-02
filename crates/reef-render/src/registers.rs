//! A plan's registers: its nodes of one kind listed done and open, as shoal's books keep their
//! delivered features, resolved issues and taken optimizations (C148)
//!
//! A ```` ```reef ```` fence naming a kind, `register = "feature"`, draws one. [`read_fence`]
//! tells it from a view, and [`html`] draws it from the built plan, for the service's chapters
//! and mdbook-reef's pages alike. A plan's book ends with a part of them, one chapter per kind
//! its nodes have, at `registers/<kind>.md`: [`WithRegisters`] reads each there under a plan's
//! docs, so a page at that path replaces it, and [`append_part`] lists them. `reef export`
//! writes each as [`page`] gives it, and `reef import` leaves out a file that is just that.

use crate::chapters::chapter_of;
use crate::markdown::{headings_of, inline_html, is_reef, md_options};
use crate::paths;
use crate::source::{DocSource, Entry, Headings, doc_body};
use pulldown_cmark::{CodeBlockKind, Event, Parser, Tag, TagEnd};
use reef_model::kind::{KINDS, unknown};
use reef_model::{Book, BookItem, Graph, Node, NodeKind, RegisterEntry, Status, ViewSpec};
use std::collections::HashSet;
use std::fmt::Write;

/// The key a fence names a register's kind by
pub const KEY: &str = "register";

/// The folder of a plan's docs its register chapters are at
pub const DIR: &str = "registers";

/// The part a plan's book lists its registers under
pub const PART: &str = "Registers";

/// What a ```` ```reef ```` fence asks to draw: a view of the plan, or a register of one kind of
/// its nodes
#[derive(Debug, Clone, PartialEq)]
pub enum FenceSpec {
    /// A view of the plan, drawn as a diagram
    View(ViewSpec),
    /// A register of the plan's nodes of a kind
    Register(NodeKind),
}

/// Reads a ```` ```reef ```` fence's body: a register if it names one, else a view, or why it
/// can't be read
///
/// A register takes its kind alone, so a view's keys beside it are a problem, as is a word that
/// names no kind.
///
/// # Arguments
///
/// * `body` - The fence's body, as TOML
///
/// # Examples
///
/// ```
/// use reef_model::NodeKind;
/// use reef_render::registers::{FenceSpec, read_fence};
///
/// let register = read_fence("register = \"issue\"\n").unwrap();
/// assert_eq!(register, FenceSpec::Register(NodeKind::parse("issue").unwrap()));
/// assert!(matches!(read_fence("focus = \"M3\"\n"), Ok(FenceSpec::View(_))));
/// assert!(read_fence("register = \"issue\"\nroot = \"M3\"\n").is_err());
/// ```
pub fn read_fence(body: &str) -> Result<FenceSpec, String> {
    // read the fence as a table first, to tell a register from a view
    let table: toml::Table = toml::from_str(body).map_err(|error| error.message().to_string())?;
    // a fence that names no register is a view, read as ever
    let Some(value) = table.get(KEY) else {
        return toml::from_str::<ViewSpec>(body)
            .map(FenceSpec::View)
            .map_err(|error| error.message().to_string());
    };
    // a register names its kind as a word
    let Some(word) = value.as_str() else {
        return Err(format!(
            "`{KEY}` names a kind as a string, such as `{KEY} = \"feature\"`"
        ));
    };
    let kind = NodeKind::parse(word).ok_or_else(|| unknown(word))?;
    // and takes none of a view's keys beside it
    let others: Vec<String> = table
        .keys()
        .filter(|key| *key != KEY)
        .map(|key| format!("`{key}`"))
        .collect();
    if !others.is_empty() {
        return Err(format!(
            "`{KEY}` draws a register, which takes none of a view's keys: {}",
            others.join(", ")
        ));
    }
    Ok(FenceSpec::Register(kind))
}

/// Whether a doc's markdown holds a register fence, which is drawn from its plan
///
/// # Arguments
///
/// * `md` - The doc's markdown
///
/// # Examples
///
/// ```
/// use reef_render::registers::holds;
///
/// assert!(holds("# Features\n\n```reef\nregister = \"feature\"\n```\n"));
/// assert!(!holds("# Plan\n\n```reef\nroot = \"M1\"\n```\n"));
/// ```
pub fn holds(md: &str) -> bool {
    // a doc that never says the key holds none, so most are never parsed
    if !md.contains(KEY) {
        return false;
    }
    // the body of the reef fence being read, if one is
    let mut fence: Option<String> = None;
    for event in Parser::new_ext(md, md_options()) {
        match event {
            Event::Start(Tag::CodeBlock(CodeBlockKind::Fenced(info))) if is_reef(&info) => {
                fence = Some(String::new());
            }
            Event::Text(text) => {
                if let Some(body) = &mut fence {
                    body.push_str(&text);
                }
            }
            // a fence ended: is it a register?
            Event::End(TagEnd::CodeBlock) => {
                if let Some(body) = fence.take()
                    && matches!(read_fence(&body), Ok(FenceSpec::Register(_)))
                {
                    return true;
                }
            }
            _ => {}
        }
    }
    false
}

/// The path a kind's register chapter is at, from the root of its plan's docs
///
/// # Arguments
///
/// * `kind` - The kind
///
/// # Examples
///
/// ```
/// use reef_model::NodeKind;
/// use reef_render::registers::path;
///
/// assert_eq!(path(&NodeKind::parse("feature").unwrap()), "registers/feature.md");
/// ```
pub fn path(kind: &NodeKind) -> String {
    format!("{DIR}/{}.md", kind.as_str())
}

/// The kind a register chapter's path names, or `None` for any other path, a generic node's
/// among them, since generic work has no register
///
/// # Arguments
///
/// * `path` - A doc's path from the root of its plan's docs
///
/// # Examples
///
/// ```
/// use reef_render::registers::kind_at;
///
/// assert_eq!(kind_at("registers/issue.md").map(|kind| kind.as_str()), Some("issue"));
/// assert!(kind_at("registers/generic.md").is_none());
/// assert!(kind_at("registers/bug.md").is_none());
/// assert!(kind_at("design/issue.md").is_none());
/// ```
pub fn kind_at(path: &str) -> Option<NodeKind> {
    // a file right in the registers folder
    let key = path
        .strip_prefix(DIR)?
        .strip_prefix('/')?
        .strip_suffix(".md")?;
    // named by a kind's own key, never an alias, and not generic's
    if key == "generic" || !KINDS.contains(&key) {
        return None;
    }
    NodeKind::parse(key)
}

/// A kind's register's title: the kind's name in the plural
///
/// # Arguments
///
/// * `kind` - The kind
pub fn title(kind: &NodeKind) -> &'static str {
    match kind {
        NodeKind::Feature(_) => "Features",
        NodeKind::Issue(_) => "Issues",
        NodeKind::Optimization(_) => "Optimizations",
        NodeKind::Spike(_) => "Spikes",
        NodeKind::Question(_) => "Questions",
        NodeKind::Milestone(_) => "Milestones",
        NodeKind::Refactor => "Refactors",
        NodeKind::Docs => "Docs",
        NodeKind::Chore => "Chores",
        NodeKind::Generic => "Generic work",
    }
}

/// The headings a kind's register lists its done nodes and its open ones under
///
/// # Arguments
///
/// * `kind` - The kind
///
/// # Examples
///
/// ```
/// use reef_model::NodeKind;
/// use reef_render::registers::heads;
///
/// assert_eq!(heads(&NodeKind::parse("feature").unwrap()), ("Delivered", "Planned"));
/// assert_eq!(heads(&NodeKind::Chore), ("Done", "Open"));
/// ```
pub fn heads(kind: &NodeKind) -> (&'static str, &'static str) {
    match kind {
        NodeKind::Feature(_) => ("Delivered", "Planned"),
        NodeKind::Issue(_) => ("Resolved", "Open"),
        NodeKind::Optimization(_) => ("Taken", "Open"),
        NodeKind::Spike(_) => ("Reported", "Open"),
        NodeKind::Question(_) => ("Decided", "Open"),
        NodeKind::Milestone(_) => ("Delivered", "Ahead"),
        NodeKind::Refactor | NodeKind::Docs | NodeKind::Chore | NodeKind::Generic => {
            ("Done", "Open")
        }
    }
}

/// A kind's register chapter as `reef export` writes it, and as a plan's docs read it where no
/// doc lies at its path: its title, then the fence that draws it
///
/// # Arguments
///
/// * `kind` - The kind
///
/// # Examples
///
/// ```
/// use reef_model::NodeKind;
/// use reef_render::registers::page;
///
/// let text = page(&NodeKind::parse("issue").unwrap());
/// assert_eq!(text, "# Issues\n\n```reef\nregister = \"issue\"\n```\n");
/// ```
pub fn page(kind: &NodeKind) -> String {
    format!(
        "# {}\n\n```reef\n{KEY} = \"{}\"\n```\n",
        title(kind),
        kind.as_str()
    )
}

/// The kinds that have registers among some nodes' kinds: each kind but generic that any of
/// them is, in the reference's order
///
/// # Arguments
///
/// * `kinds` - The nodes' kinds
///
/// # Examples
///
/// ```
/// use reef_model::NodeKind;
/// use reef_render::registers::kinds_of;
///
/// let kinds = [NodeKind::Chore, NodeKind::Generic, NodeKind::parse("issue").unwrap()];
/// let keys: Vec<&str> = kinds_of(&kinds).iter().map(|kind| kind.as_str()).collect();
/// assert_eq!(keys, ["issue", "chore"]);
/// ```
pub fn kinds_of<'a, I: IntoIterator<Item = &'a NodeKind>>(kinds: I) -> Vec<NodeKind> {
    // which keys the nodes have
    let has: HashSet<&str> = kinds.into_iter().map(NodeKind::as_str).collect();
    // each in the reference's order, generic left out
    KINDS
        .iter()
        .filter(|key| **key != "generic" && has.contains(**key))
        .filter_map(|key| NodeKind::parse(key))
        .collect()
}

/// A register of a plan's nodes of one kind: its done nodes, then its open ones, each under its
/// heading in a table of their numbers, names, statuses and whats (done) or whys (open)
///
/// A numbered kind's nodes are in number order, any other kind's in the plan's. The HTML holds
/// no blank line, so a book's markdown keeps it as one block.
///
/// # Arguments
///
/// * `g` - The plan, its nodes' whys and whats rendered
/// * `kind` - The kind to list
/// * `anchor` - The HTML that opens a link to a node, or `None` to name it with no link
pub fn html(g: &Graph, kind: &NodeKind, anchor: &dyn Fn(&Node) -> Option<String>) -> String {
    html_with(g, kind, anchor, &[])
}

/// The heading a register lists the entries other plans promoted to the project under (C174)
pub const PROMOTED_HEAD: &str = "From merged plans";

/// A register of a plan's nodes of one kind, as [`html`] draws it, then the entries of that kind
/// other plans promoted to the project, under [`PROMOTED_HEAD`] in a table of their numbers,
/// names, plans, statuses and whats or whys (C174)
///
/// The entries are in number order, ties broken by plan and node, and a kind none of them is
/// draws no third list.
///
/// # Arguments
///
/// * `g` - The plan, its nodes' whys and whats rendered
/// * `kind` - The kind to list
/// * `anchor` - The HTML that opens a link to a node, or `None` to name it with no link
/// * `promoted` - The project's register entries other plans promoted, of any kind
pub fn html_with(
    g: &Graph,
    kind: &NodeKind,
    anchor: &dyn Fn(&Node) -> Option<String>,
    promoted: &[RegisterEntry],
) -> String {
    // this kind's nodes, in the plan's order
    let mut rows: Vec<usize> = g
        .whole_order()
        .into_iter()
        .filter(|&i| g.node(i).kind.as_str() == kind.as_str())
        .collect();
    // a numbered kind's by number, any with none last, ties broken by id
    let numbered = kind.numbered().is_some();
    if numbered {
        rows.sort_by(|&a, &b| {
            let key = |i: usize| {
                let node = g.node(i);
                (
                    node.kind.number().is_none(),
                    node.kind.number(),
                    node.id.clone(),
                )
            };
            key(a).cmp(&key(b))
        });
    }
    // split into those done and those still open
    let (done, open): (Vec<usize>, Vec<usize>) =
        rows.into_iter().partition(|&i| g.status(i) == Status::Done);
    let (done_head, open_head) = heads(kind);
    // the register, its done nodes first
    let mut s = format!(r#"<div class="reef-register kind-{}">"#, kind.as_str());
    let table = Table {
        g,
        numbered,
        anchor,
    };
    table.write(&mut s, done_head, "What", &done);
    table.write(&mut s, open_head, "Why", &open);
    // then the entries of this kind other plans promoted, where there are any
    let mut entries: Vec<&RegisterEntry> = promoted
        .iter()
        .filter(|entry| entry.kind == kind.as_str())
        .collect();
    if !entries.is_empty() {
        entries.sort_by(|a, b| {
            (a.number.is_none(), a.number, &a.plan, &a.node).cmp(&(
                b.number.is_none(),
                b.number,
                &b.plan,
                &b.node,
            ))
        });
        write_promoted(&mut s, numbered, &entries);
    }
    s.push_str("</div>");
    s
}

/// Writes the entries other plans promoted under their heading, as a table of their numbers,
/// names, plans, statuses and whats or whys (C174)
///
/// # Arguments
///
/// * `s` - The register's HTML so far
/// * `numbered` - Whether the kind is numbered, so its table has a column of numbers
/// * `entries` - The entries, in order
fn write_promoted(s: &mut String, numbered: bool, entries: &[&RegisterEntry]) {
    // the heading, under the id mdbook would give it, with how many it lists
    let _ = write!(
        s,
        r#"<h2 id="{id}">{PROMOTED_HEAD} <span class="reef-register-count">{count}</span></h2>"#,
        id = paths::heading_id(PROMOTED_HEAD),
        count = entries.len(),
    );
    s.push_str(r#"<table class="reef-register-promoted"><thead><tr>"#);
    if numbered {
        s.push_str(r#"<th class="reef-register-num">#</th>"#);
    }
    s.push_str("<th>Name</th><th>Plan</th><th>Status</th><th>What or why</th></tr></thead><tbody>");
    for entry in entries {
        s.push_str("<tr>");
        // its number, for a numbered kind, blank if it has none
        if numbered {
            let number = entry.number.map(|n| n.to_string()).unwrap_or_default();
            let _ = write!(s, r#"<td class="reef-register-num">{number}</td>"#);
        }
        // its name, and the plan and node it came from, which may be gone
        let _ = write!(
            s,
            r#"<td class="reef-register-name">{}</td><td class="reef-register-plan">{}/{}</td>"#,
            paths::escape(&entry.name),
            paths::escape(&entry.plan),
            paths::escape(&entry.node),
        );
        // done or open when it was promoted, as the badges say it
        let (class, label) = match entry.done {
            true => ("s-done", "done"),
            false => ("s-todo", "open"),
        };
        let _ = write!(
            s,
            r#"<td class="reef-register-status"><span class="reef-badge {class}">{label}</span></td>"#
        );
        // and its what or why as it was rendered, one block with no blank line in it
        let text = inline_html(&entry.text);
        let text: Vec<&str> = text
            .lines()
            .filter(|line| !line.trim().is_empty())
            .collect();
        let _ = write!(
            s,
            r#"<td class="reef-register-text">{}</td>"#,
            text.join("\n")
        );
        s.push_str("</tr>");
    }
    s.push_str("</tbody></table>");
}

/// One of a register's two lists, drawn as a heading and a table
struct Table<'a> {
    /// The plan
    g: &'a Graph,
    /// Whether the kind is numbered, so its table has a column of numbers
    numbered: bool,
    /// The HTML that opens a link to a node, if it has somewhere to lead
    anchor: &'a dyn Fn(&Node) -> Option<String>,
}

impl Table<'_> {
    /// Writes a list's heading, and its nodes as a table or a line saying there are none
    ///
    /// # Arguments
    ///
    /// * `s` - The register's HTML so far
    /// * `head` - The list's heading
    /// * `says` - What the text column holds: `What` or `Why`
    /// * `rows` - The list's nodes, in order
    fn write(&self, s: &mut String, head: &str, says: &str, rows: &[usize]) {
        // the heading, under the id mdbook would give it, with how many it lists
        let _ = write!(
            s,
            r#"<h2 id="{id}">{head} <span class="reef-register-count">{count}</span></h2>"#,
            id = paths::heading_id(head),
            count = rows.len(),
        );
        // a list with nothing in it says so
        if rows.is_empty() {
            s.push_str(r#"<p class="reef-register-none">None yet.</p>"#);
            return;
        }
        // the table's head, a column of numbers only for a numbered kind
        s.push_str("<table><thead><tr>");
        if self.numbered {
            s.push_str(r#"<th class="reef-register-num">#</th>"#);
        }
        let _ = write!(
            s,
            "<th>Name</th><th>Status</th><th>{says}</th></tr></thead><tbody>"
        );
        // then a row for each node
        for &i in rows {
            self.row(s, i, says == "What");
        }
        s.push_str("</tbody></table>");
    }

    /// Writes a node's row: its number, its name as a link, its status and its what or why
    ///
    /// # Arguments
    ///
    /// * `s` - The register's HTML so far
    /// * `i` - The node
    /// * `done` - Whether it is listed as done, so its what is shown rather than its why
    fn row(&self, s: &mut String, i: usize, done: bool) {
        let node = self.g.node(i);
        s.push_str("<tr>");
        // its number, for a numbered kind, blank if it has none
        if self.numbered {
            let number = node
                .kind
                .number()
                .map(|n| n.to_string())
                .unwrap_or_default();
            let _ = write!(s, r#"<td class="reef-register-num">{number}</td>"#);
        }
        // its name, linked where it leads somewhere
        let name = paths::escape(node.kind.name().unwrap_or(&node.title));
        match (self.anchor)(node) {
            Some(open) => {
                let _ = write!(s, r#"<td class="reef-register-name">{open}{name}</a></td>"#);
            }
            None => {
                let _ = write!(s, r#"<td class="reef-register-name">{name}</td>"#);
            }
        }
        // its status as the sidebar's badge says it
        let (class, label) = status(self.g, i);
        let _ = write!(
            s,
            r#"<td class="reef-register-status"><span class="reef-badge {class}">{label}</span></td>"#
        );
        // and what it did, or why it is needed, as one block with no blank line in it
        let text = if done { &node.what } else { &node.why };
        let text = inline_html(text);
        let text: Vec<&str> = text
            .lines()
            .filter(|line| !line.trim().is_empty())
            .collect();
        let _ = write!(
            s,
            r#"<td class="reef-register-text">{}</td>"#,
            text.join("\n")
        );
        s.push_str("</tr>");
    }
}

/// A node's status as the sidebar's badge draws it, its class and its words, ready counted as a
/// status of its own, as reef-draw's `markup::status_class` and `status_label` give them
///
/// # Arguments
///
/// * `g` - The plan
/// * `i` - The node
fn status(g: &Graph, i: usize) -> (&'static str, &'static str) {
    // ready work is told apart from work that waits
    if g.is_ready(i) {
        return ("s-ready", "ready to start");
    }
    match g.status(i) {
        Status::Todo => ("s-todo", "to do"),
        Status::InProgress => ("s-progress", "in progress"),
        Status::Done => ("s-done", "done"),
        Status::Blocked => ("s-blocked", "blocked"),
    }
}

/// A plan's docs with its register chapters under them: `registers/<kind>.md` reads as [`page`]
/// gives it, unless a doc lies at that path, which replaces it
///
/// The register chapters are listed in no folder, so a book read from a folder never takes them
/// for chapters of its own, and a doc is placed where the docs over them place it.
#[derive(Debug, Clone)]
pub struct WithRegisters<S> {
    /// The plan's docs, read first
    docs: S,
}

impl<S: DocSource> WithRegisters<S> {
    /// A plan's docs with its register chapters under them
    ///
    /// # Arguments
    ///
    /// * `docs` - The plan's docs, such as its pages over its repo
    ///
    /// # Examples
    ///
    /// ```
    /// use reef_render::registers::WithRegisters;
    /// use reef_render::{DocSource, MemSource};
    ///
    /// let docs = WithRegisters::new(MemSource::new().with("registers/issue.md", "# Fixed\n"));
    /// assert_eq!(docs.read("registers/issue.md").as_deref(), Some("# Fixed\n"));
    /// assert!(docs.read("registers/feature.md").unwrap().starts_with("# Features\n"));
    /// assert!(docs.read("registers/generic.md").is_none());
    /// ```
    pub fn new(docs: S) -> Self {
        WithRegisters { docs }
    }
}

impl<S: DocSource> DocSource for WithRegisters<S> {
    /// Read a doc from the plan's docs, else a register chapter at its path
    ///
    /// # Arguments
    ///
    /// * `path` - The doc's path
    fn read(&self, path: &str) -> Option<String> {
        self.docs
            .read(path)
            .or_else(|| kind_at(path).map(|kind| page(&kind)))
    }

    /// The headings of the doc at a path, else of the register chapter there
    ///
    /// # Arguments
    ///
    /// * `path` - The doc's path
    fn headings(&self, path: &str) -> Option<Headings> {
        self.docs
            .headings(path)
            .or_else(|| kind_at(path).map(|kind| headings_of(doc_body(&page(&kind)))))
    }

    /// Where the plan's docs look for a doc, or why they can't hold one there
    ///
    /// # Arguments
    ///
    /// * `path` - The doc's path
    fn place(&self, path: &str) -> Result<String, String> {
        self.docs.place(path)
    }

    /// The plan's docs' files and folders in a folder, the register chapters never among them
    ///
    /// # Arguments
    ///
    /// * `dir` - The folder's path
    fn list(&self, dir: &str) -> Vec<Entry> {
        self.docs.list(dir)
    }
}

/// Ends a plan's book with its registers: a part, then a chapter for each kind that isn't
/// listed already, titled by the doc at its path, so a page that replaces one titles it
///
/// Each chapter is numbered on from the book's last numbered chapter, as mdbook numbers the
/// chapters a summary lists after a part, or not at all in a book that numbers none.
///
/// # Arguments
///
/// * `book` - The plan's book
/// * `kinds` - The kinds the plan's nodes have that have registers, in order
/// * `source` - The plan's docs, its register chapters under them
///
/// # Examples
///
/// ```
/// use reef_model::{Book, BookItem, NodeKind};
/// use reef_render::MemSource;
/// use reef_render::registers::{WithRegisters, append_part};
///
/// let mut book = Book::default();
/// let kinds = [NodeKind::parse("feature").unwrap()];
/// append_part(&mut book, &kinds, &WithRegisters::new(MemSource::new()));
/// assert!(matches!(&book.items[0], BookItem::Part { title } if title == "Registers"));
/// assert_eq!(book.chapters()[0].path.as_deref(), Some("registers/feature.md"));
/// assert_eq!(book.chapters()[0].title, "Features");
/// ```
pub fn append_part<S: DocSource>(book: &mut Book, kinds: &[NodeKind], source: &S) {
    // the paths the book lists already, which keep their places
    let listed: HashSet<String> = book
        .chapters()
        .iter()
        .filter_map(|chapter| chapter.path.clone())
        .collect();
    // where mdbook's numbering stands, if the book numbers its chapters
    let mut next = book
        .items
        .iter()
        .filter_map(|item| match item {
            BookItem::Chapter(chapter) => chapter.number.first().copied(),
            _ => None,
        })
        .max()
        .map(|last| last + 1);
    // a chapter for each kind the book doesn't list yet
    let mut chapters = Vec::new();
    for kind in kinds {
        let path = path(kind);
        if listed.contains(&path) {
            continue;
        }
        let mut chapter = chapter_of(source, &path);
        if let Some(number) = next.as_mut() {
            chapter.number = vec![*number];
            *number += 1;
        }
        chapters.push(BookItem::Chapter(chapter));
    }
    // a part only if it holds a chapter
    if chapters.is_empty() {
        return;
    }
    book.items.push(BookItem::Part {
        title: PART.to_string(),
    });
    book.items.extend(chapters);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::MemSource;

    /// A node of a kind, its kind resolved, with a why and a what rendered
    ///
    /// # Arguments
    ///
    /// * `id` - The node's id
    /// * `title` - Its title
    /// * `kind` - Its kind's key
    /// * `status` - Its status as written
    fn node(id: &str, title: &str, kind: &str, status: Option<Status>) -> Node {
        Node {
            id: id.into(),
            title: title.into(),
            kind: NodeKind::parse(kind).unwrap().resolve(id, title),
            status,
            why: format!("<p>Why {id}.</p>\n"),
            what: format!("<p>What {id}.</p>\n"),
            ..Node::default()
        }
    }

    /// The HTML a register's names open with in the app: a link naming its node
    ///
    /// # Arguments
    ///
    /// * `node` - The node a name links
    fn goto(node: &Node) -> Option<String> {
        Some(format!(r#"<a data-goto="{}">"#, node.id))
    }

    /// A register draws its kind's nodes in number order under its done heading and its open
    /// one, each name a link to its node, a done node's text its what and an open one's its why
    #[test]
    fn a_register_lists_its_kind_done_then_open() {
        // features out of number order, done and open, and an issue that isn't one
        let done = Some(Status::Done);
        let nodes = vec![
            node("C30", "C30 Thirty", "feature", done),
            node("C4", "C4 Four", "feature", None),
            node("C12", "Twelve", "feature", done),
            node("C2", "C2 Two", "feature", Some(Status::Blocked)),
            node("C7", "C7 Seven", "issue", done),
        ];
        let (g, problems) = Graph::build(nodes);
        assert!(problems.is_empty(), "{problems:?}");
        let html = html(&g, &NodeKind::parse("feature").unwrap(), &goto);
        // one block, the kind's class on it, with no blank line
        assert!(
            html.starts_with(r#"<div class="reef-register kind-feature">"#),
            "{html}"
        );
        assert!(!html.contains("\n\n"), "{html}");
        // the done heading before the open one, each counting its nodes
        let delivered = html
            .find(r#"<h2 id="delivered">Delivered "#)
            .expect("a done heading");
        let planned = html
            .find(r#"<h2 id="planned">Planned "#)
            .expect("an open heading");
        assert!(delivered < planned, "{html}");
        assert!(html.contains(r#"count">2</span>"#), "{html}");
        // the done ones in number order before the heading, the open ones after it
        let at = |s: &str| html.find(s).unwrap_or_else(|| panic!("{s} in {html}"));
        let order = [
            r#"<a data-goto="C12">Twelve</a>"#,
            r#"<a data-goto="C30">Thirty</a>"#,
            r#"<a data-goto="C2">Two</a>"#,
            r#"<a data-goto="C4">Four</a>"#,
        ];
        let places: Vec<usize> = order.iter().map(|s| at(s)).collect();
        assert!(places.windows(2).all(|pair| pair[0] < pair[1]), "{html}");
        assert!(places[1] < planned && planned < places[2], "{html}");
        // each with its number, and its what if done or its why if open
        assert!(
            html.contains(r#"<td class="reef-register-num">12</td>"#),
            "{html}"
        );
        assert!(html.contains("What C12."), "{html}");
        assert!(!html.contains("Why C12."), "{html}");
        assert!(html.contains("Why C4."), "{html}");
        assert!(!html.contains("What C4."), "{html}");
        // each with its status's badge
        assert!(
            html.contains(r#"<span class="reef-badge s-done">done</span>"#),
            "{html}"
        );
        assert!(
            html.contains(r#"<span class="reef-badge s-blocked">blocked</span>"#),
            "{html}"
        );
        // and the issue in none of it
        assert!(!html.contains("C7"), "{html}");
    }

    /// A register lists the entries of its kind other plans promoted after the plan's own nodes,
    /// in number order, each with the plan and node it came from, and draws no third list where
    /// none is of its kind (C174)
    #[test]
    fn a_register_lists_what_other_plans_promoted() {
        // one feature of the plan's own, and two of other plans' and an issue promoted
        let nodes = vec![node("C3", "C3 Three", "feature", Some(Status::Done))];
        let (g, problems) = Graph::build(nodes);
        assert!(problems.is_empty(), "{problems:?}");
        let entry = |plan: &str, node: &str, kind: &str, number: u32, done: bool| RegisterEntry {
            kind: kind.to_string(),
            number: Some(number),
            name: format!("Name {node}"),
            done,
            text: format!("<p>Text {node}.</p>\n"),
            plan: plan.to_string(),
            node: node.to_string(),
            commit: None,
            promoted_at: 0,
            by: None,
        };
        let promoted = [
            entry("app", "C21", "feature", 21, true),
            entry("old", "C9", "feature", 9, false),
            entry("app", "C5", "issue", 5, true),
        ];
        let feature = NodeKind::parse("feature").unwrap();
        let html = html_with(&g, &feature, &goto, &promoted);
        // the plan's own lists, then the promoted ones under their heading, counted
        let own = html
            .find(r#"<a data-goto="C3">Three</a>"#)
            .expect("its own");
        let head = html
            .find(r#"<h2 id="from-merged-plans">From merged plans <span class="reef-register-count">2</span></h2>"#)
            .unwrap_or_else(|| panic!("a promoted heading in {html}"));
        assert!(own < head, "{html}");
        // in number order, each naming its plan and node, its badge and its text
        let nine = html.find("Name C9").expect("C9");
        let twenty_one = html.find("Name C21").expect("C21");
        assert!(head < nine && nine < twenty_one, "{html}");
        assert!(
            html.contains(r#"<td class="reef-register-plan">old/C9</td>"#),
            "{html}"
        );
        assert!(
            html.contains(r#"<span class="reef-badge s-todo">open</span>"#),
            "{html}"
        );
        assert!(
            html.contains("<td class=\"reef-register-text\">Text C21.</td>"),
            "{html}"
        );
        // the issue in none of it, and no blank line
        assert!(!html.contains("Name C5"), "{html}");
        assert!(!html.contains("\n\n"), "{html}");
        // and a register with nothing promoted of its kind draws no third list
        let chores = html_with(&g, &NodeKind::Chore, &goto, &promoted);
        assert!(!chores.contains("From merged plans"), "{chores}");
    }

    /// An unnumbered kind's register keeps the plan's order, has no column of numbers, and
    /// says a list with nothing in it has none yet; a name with nowhere to lead is plain text
    #[test]
    fn an_unnumbered_kind_keeps_plan_order() {
        // two chores, the second needing the first, so the plan orders them so
        let mut later = node("C9", "C9 Later", "chore", None);
        later.needs = vec!["C10".into()];
        let nodes = vec![later, node("C10", "C10 Sooner", "chore", None)];
        let (g, problems) = Graph::build(nodes);
        assert!(problems.is_empty(), "{problems:?}");
        let html = html(&g, &NodeKind::Chore, &|_| None);
        // its heads, the done one empty
        assert!(html.contains(r#"<h2 id="done">Done "#), "{html}");
        assert!(
            html.contains(r#"<p class="reef-register-none">None yet.</p>"#),
            "{html}"
        );
        assert!(html.contains(r#"<h2 id="open">Open "#), "{html}");
        // no numbers, and the titles as written in the plan's order, unlinked
        assert!(!html.contains("reef-register-num"), "{html}");
        let sooner = html.find(r#"<td class="reef-register-name">C10 Sooner</td>"#);
        let later = html.find(r#"<td class="reef-register-name">C9 Later</td>"#);
        assert!(sooner.is_some() && sooner < later, "{html}");
    }

    /// A register takes its kind alone: a view's key beside it is a problem, naming the key
    #[test]
    fn register_with_view_keys_is_a_problem() {
        let error = read_fence("register = \"feature\"\nroot = \"M1\"\nfocus = \"M2\"\n");
        let error = error.expect_err("a register with a view's keys");
        assert!(error.contains("takes none of a view's keys"), "{error}");
        assert!(
            error.contains("`root`") && error.contains("`focus`"),
            "{error}"
        );
        // and a view reads as ever, its own problems its own
        assert!(matches!(
            read_fence("root = \"M1\"\n"),
            Ok(FenceSpec::View(_))
        ));
        let error = read_fence("bogus = 1\n").expect_err("a key no view has");
        assert!(error.contains("bogus"), "{error}");
    }

    /// A register naming no kind, or naming it as anything but a word, is a problem
    #[test]
    fn an_unknown_register_kind_is_a_problem() {
        let error = read_fence("register = \"epic\"\n").expect_err("a word that is no kind");
        assert!(error.starts_with("`epic` is not a kind"), "{error}");
        let error = read_fence("register = 3\n").expect_err("a number");
        assert!(error.contains("names a kind as a string"), "{error}");
        // an alias names its kind, as a node's kind may
        let read = read_fence("register = \"bug\"\n");
        assert_eq!(
            read,
            Ok(FenceSpec::Register(NodeKind::parse("issue").unwrap()))
        );
    }

    /// The register chapters lie under a plan's docs, a doc at their path replacing them, and
    /// are listed in no folder; a book ends with them, a chapter listed already kept in place
    #[test]
    fn with_registers_reads_under_a_page_and_lists_nothing() {
        // a page that replaces the issues' chapter, beside a page of its own
        let pages = MemSource::new()
            .with("registers/issue.md", "# Fixed\n\nBy hand.\n")
            .with("design.md", "# Design\n");
        let docs = WithRegisters::new(&pages);
        assert_eq!(
            docs.read("registers/issue.md").as_deref(),
            Some("# Fixed\n\nBy hand.\n")
        );
        let features = docs
            .read("registers/feature.md")
            .expect("a generated chapter");
        assert_eq!(features, page(&NodeKind::parse("feature").unwrap()));
        assert!(docs.headings("registers/spike.md").is_some());
        assert!(docs.read("registers/generic.md").is_none());
        // the folder lists only what the docs hold
        let names: Vec<String> = docs.list(DIR).into_iter().map(|entry| entry.name).collect();
        assert_eq!(names, ["issue.md"]);
        // a book listing the issues' chapter already gets a part with the features' alone
        let mut book = crate::chapters::plan_book(None, &pages);
        let kinds = [
            NodeKind::parse("feature").unwrap(),
            NodeKind::parse("issue").unwrap(),
        ];
        append_part(&mut book, &kinds, &docs);
        let titles: Vec<&str> = book.chapters().iter().map(|c| c.title.as_str()).collect();
        assert_eq!(titles, ["Design", "Fixed", "Features"]);
        assert!(matches!(book.items.last(), Some(BookItem::Chapter(c)) if c.title == "Features"));
        assert!(
            matches!(&book.items[book.items.len() - 2], BookItem::Part { title } if title == PART)
        );
    }
}
