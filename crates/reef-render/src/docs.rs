//! Resolving a plan's doc links and filling in each node's brief form from them, over any
//! source of docs, and rendering the plan for the viewer.

use crate::extract::{self, has_text, Section};
use crate::links::{attachment_links, code_links, node_links, note_links};
use crate::markdown::{attachment_url, heading_spans, inline_html, render_node, HeadingSpan, ROOT};
use crate::paths::{self, Target};
use crate::source::{doc_body, DocSource};
use reef_model::{check_attachment_name, Diagnostic, Graph, Link, Node, Payload, PerfDoc};
use std::cell::RefCell;
use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;

/// The doc sections a node's brief form is taken from, by their titles
#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize)]
#[serde(default, rename_all = "kebab-case")]
pub struct Sections {
    /// The subsections of a doc whose first paragraph or list says why a node's work is needed,
    /// or the first cells of a table row (`| **Impact** | ... |`) whose second cell does.
    pub why_sections: Vec<String>,
    /// The subsections of a doc whose first paragraph or list says what finishing a node's
    /// work will do, or the first cells of a table row whose second cell does.
    #[serde(alias = "description-sections")]
    pub what_sections: Vec<String>,
    /// The subsections of a doc that hold a node's design choices.
    pub design_sections: Vec<String>,
    /// The subsections of a doc that hold the work's measurements. A linked heading without one
    /// shows its tables instead.
    pub performance_sections: Vec<String>,
}

impl Default for Sections {
    /// The section titles reef looks for unless a book names its own
    fn default() -> Self {
        // turn each list of titles into owned strings
        let v = |xs: &[&str]| xs.iter().map(|s| s.to_string()).collect();
        Sections {
            why_sections: v(&["Why", "Context", "Motivation", "Problem", "Symptom", "Question", "The question", "Impact"]),
            what_sections: v(&["What it does", "What", "Summary", "Overview", "The fix"]),
            design_sections: v(&["Design choices", "Design", "Decisions", "The fix"]),
            performance_sections: v(&["Performance", "Results", "Benchmark", "Benchmarks", "Measurements"]),
        }
    }
}

/// A doc as a renderer reads it: its body, and the headings in it
struct Doc {
    /// The doc's body, without its frontmatter
    text: String,
    /// Each heading of the body, with the id mdbook gives it and where it lies in the body
    headings: Vec<HeadingSpan>,
}

/// The attachments each node has, by its id, where they are known (C133)
///
/// A node the map leaves out isn't checked, so a write can name only the nodes it writes.
pub type KnownAttachments = HashMap<String, BTreeSet<String>>;

/// Renders a plan's nodes and resolves their doc links against one source of docs
///
/// Each doc is read and its headings found at most once, however many links lead into it, so
/// a renderer is made for one build of a plan and dropped after it.
pub struct Renderer<S: DocSource> {
    /// Where the docs the nodes link to are read from
    source: S,
    /// The doc sections a node's brief form is taken from
    sections: Sections,
    /// Each doc read, by path, or `None` where there is no such doc
    docs: RefCell<HashMap<String, Option<Arc<Doc>>>>,
    /// The attachments of the nodes whose names are checked
    attachments: KnownAttachments,
    /// The plan's notes by name, where they are known, so the notes a node links are checked
    notes: Option<BTreeSet<String>>,
}

impl<S: DocSource> Renderer<S> {
    /// Render nodes against a source of docs
    ///
    /// # Arguments
    ///
    /// * `source` - Where the docs the nodes link to are read from
    /// * `sections` - The doc sections a node's brief form is taken from
    ///
    /// # Examples
    ///
    /// ```
    /// use reef_render::{MemSource, Renderer, Sections};
    ///
    /// let docs = MemSource::new().with("f.md", "# F\n\n## Design\n\nOne way.\n");
    /// let renderer = Renderer::new(docs, Sections::default());
    /// let link = renderer.doc_link("plan/a.md", "../f.md#design").unwrap();
    /// assert_eq!(link.href, "reef-root:/f.html#design");
    /// ```
    pub fn new(source: S, sections: Sections) -> Self {
        Renderer { source, sections, docs: RefCell::default(), attachments: KnownAttachments::new(), notes: None }
    }

    /// Check the attachments the nodes name against those they have, for each node the map
    /// names (C133)
    ///
    /// # Arguments
    ///
    /// * `attachments` - The attachments each checked node has, by its id
    ///
    /// # Examples
    ///
    /// ```
    /// use reef_model::{Graph, Node};
    /// use reef_render::{MemSource, Renderer, Sections};
    ///
    /// let body = "![now](attach:shot.png)".to_string();
    /// let (mut graph, _) = Graph::build(vec![Node { id: "C133".into(), body, ..Node::default() }]);
    /// let known = [("C133".to_string(), Default::default())].into_iter().collect();
    /// let renderer = Renderer::new(MemSource::new(), Sections::default()).with_attachments(known);
    /// let problems = renderer.prepare(&mut graph);
    /// assert!(problems[0].message.contains("`C133` has no attachment of"));
    /// ```
    pub fn with_attachments(mut self, attachments: KnownAttachments) -> Self {
        self.attachments = attachments;
        self
    }

    /// Check the notes the nodes link against those the plan has (C167)
    ///
    /// A renderer given no notes, as a book's is, leaves its nodes' links to notes unchecked.
    ///
    /// # Arguments
    ///
    /// * `notes` - The name of each note the plan has
    ///
    /// # Examples
    ///
    /// ```
    /// use reef_model::{Graph, Node};
    /// use reef_render::{MemSource, Renderer, Sections};
    ///
    /// let body = "See [the scope](note:rustfmt-scope).".to_string();
    /// let (mut graph, _) = Graph::build(vec![Node { id: "C167".into(), body, ..Node::default() }]);
    /// let renderer = Renderer::new(MemSource::new(), Sections::default()).with_notes(Default::default());
    /// let problems = renderer.prepare(&mut graph);
    /// assert!(problems[0].message.contains("`rustfmt-scope`, which is not a note"));
    /// ```
    pub fn with_notes(mut self, notes: BTreeSet<String>) -> Self {
        self.notes = Some(notes);
        self
    }

    /// The plan's notes by name, if they are known
    pub fn notes(&self) -> Option<&BTreeSet<String>> {
        self.notes.as_ref()
    }

    /// Where the docs are read from
    pub fn source(&self) -> &S {
        &self.source
    }

    /// The doc sections a node's brief form is taken from
    pub fn sections(&self) -> &Sections {
        &self.sections
    }

    /// A doc's body without its frontmatter and the headings in it, or `None` if there is no
    /// such doc
    ///
    /// The headings are found in the body this reads, as the source's own `headings` would
    /// find them, so the doc is parsed once for both.
    ///
    /// # Arguments
    ///
    /// * `path` - The doc's path from the source's root
    fn doc(&self, path: &str) -> Option<Arc<Doc>> {
        // a doc is read, and its headings found, once
        if let Some(d) = self.docs.borrow().get(path) {
            return d.clone();
        }
        let d = self.source.read(path).map(|text| {
            let text = doc_body(&text).to_string();
            let headings = heading_spans(&text);
            Arc::new(Doc { text, headings })
        });
        self.docs.borrow_mut().insert(path.to_string(), d.clone());
        d
    }

    /// Resolve a doc link written in `from`, checking that its source can hold it and that its
    /// file and anchor exist.
    ///
    /// # Arguments
    ///
    /// * `from` - The path the link is written relative to
    /// * `link` - The link as written
    pub fn doc_link(&self, from: &str, link: &str) -> Result<Link, String> {
        match paths::resolve(from, link) {
            Target::External(url) => Ok(Link { label: url.clone(), href: url }),
            Target::Internal { path, anchor } => {
                // the source names where it looks, or refuses a path it can't hold, whatever it names
                let place = self.source.place(&path).map_err(|why| format!("doc `{link}` {why}"))?;
                if !path.ends_with(".md") {
                    return Ok(Link { label: path.clone(), href: format!("{ROOT}{path}") });
                }
                let Some(doc) = self.doc(&path) else {
                    return Err(format!("doc `{link}` not found (looked for {place})"));
                };
                let label = match &anchor {
                    Some(a) => match doc.headings.iter().find(|h| &h.id == a) {
                        Some(h) => h.text.clone(),
                        None => return Err(format!("doc `{link}`: {place} has no heading with the id `{a}`")),
                    },
                    None => doc.headings.first().map_or_else(|| path.clone(), |h| h.text.clone()),
                };
                let href = match anchor {
                    Some(a) => format!("{ROOT}{}#{a}", paths::html_of(&path)),
                    None => format!("{ROOT}{}", paths::html_of(&path)),
                };
                Ok(Link { label, href })
            }
        }
    }

    /// Check a built plan's doc links and fill in every node's brief form, returning the
    /// problems found: each doc link that doesn't resolve, then each link naming a node that
    /// the plan doesn't have, then each link naming a note it doesn't have, then each piece of work that does not say why it is needed or
    /// what finishing it will do
    ///
    /// # Arguments
    ///
    /// * `graph` - The plan, whose nodes are briefed in place
    pub fn prepare(&self, graph: &mut Graph) -> Vec<Diagnostic> {
        let mut diags = Vec::new();
        // every doc link must name a doc, and a heading of it if it names one
        for n in &graph.nodes {
            for d in &n.docs_raw {
                if let Err(msg) = self.doc_link(n.origin.base(), d) {
                    diags.push(n.origin.diagnostic(msg));
                }
            }
        }
        // every link naming a node, in any part of a node written as markdown, names one of the
        // plan's, read before the parts are rendered in place
        for n in &graph.nodes {
            for link in written_markdown(n).into_iter().flat_map(node_links) {
                if let Some(msg) = unknown_node(graph, &link) {
                    diags.push(n.origin.diagnostic(msg));
                }
            }
        }
        // every note a node's markdown links is one of the plan's, where its notes are known
        if let Some(notes) = &self.notes {
            for n in &graph.nodes {
                for name in written_markdown(n).into_iter().flat_map(note_links) {
                    if !notes.contains(&name) {
                        diags.push(n.origin.diagnostic(crate::notes::unknown_note(&name)));
                    }
                }
            }
        }
        // every attachment a node names, in its markdown or as a criterion's evidence, is one a
        // node could have, and one it has where its attachments are known
        for n in &graph.nodes {
            for (named, name) in attachments_written(n) {
                if let Some(message) = self.unknown_attachment(n, &named, &name) {
                    diags.push(n.origin.diagnostic(message));
                }
            }
        }
        // fill in every node's brief form once, from what is written or else from its docs
        for n in &mut graph.nodes {
            self.brief(n);
        }
        // every piece of work must say why it is needed and what finishing it will do, each
        // part a problem of its own, so a fix of one part doesn't change the other's
        let missing = (0..graph.len())
            .filter(|&i| !graph.is_group(i))
            .flat_map(|i| self.missing_brief(graph.node(i)));
        diags.extend(missing);
        diags
    }

    /// The problem of an attachment a node names, if no attachment could have its name, or the
    /// node's attachments are known and it has none of that name
    ///
    /// # Arguments
    ///
    /// * `n` - The node that names it
    /// * `named` - Where it is named, such as ``the link `attach:shot.png` ``
    /// * `name` - The attachment's name
    fn unknown_attachment(&self, n: &Node, named: &str, name: &str) -> Option<String> {
        // a name no attachment can have
        if let Err(error) = check_attachment_name(name) {
            return Some(format!("{named} names no attachment a node could have: {error}"));
        }
        // or one the node doesn't have, where what it has is known
        let known = self.attachments.get(&n.id)?;
        (!known.contains(name)).then(|| format!("{named} names `{name}`, which `{}` has no attachment of", n.id))
    }

    /// The problems of a piece of work that does not say why it is needed or what finishing it
    /// will do, once its docs have been looked in: one for each part missing.
    ///
    /// Each part's problem reads the same whether or not the other part is missing, so a write
    /// that fills in one part removes its problem and leaves the other's as it was.
    ///
    /// # Arguments
    ///
    /// * `n` - The briefed node to check
    fn missing_brief(&self, n: &Node) -> Vec<Diagnostic> {
        // name the doc sections each missing part could have come from
        let sections = |names: &[String]| names.join(", ");
        let mut diags = Vec::new();
        // a why with nothing written and nothing found
        if !has_text(&n.why) {
            let message = format!(
                "`{}` does not say why it is needed: write `description: {{ why: ... }}`, or link a doc with a section named one of {}",
                n.id,
                sections(&self.sections.why_sections)
            );
            diags.push(n.origin.diagnostic(message));
        }
        // and a what the same
        if !has_text(&n.what) {
            let message = format!(
                "`{}` does not say what finishing it will do: write `description: {{ what: ... }}`, or link a doc with a section named one of {}",
                n.id,
                sections(&self.sections.what_sections)
            );
            diags.push(n.origin.diagnostic(message));
        }
        diags
    }

    /// Fill in a node's why, what, details and design choices: as written, or else from the
    /// first of its docs that has them.
    ///
    /// # Arguments
    ///
    /// * `n` - The node to brief
    fn brief(&self, n: &mut Node) {
        // the path the node's links are written relative to, and the node its attachments are of
        let base = n.origin.base().to_string();
        let id = n.id.clone();
        let render = |md: &str| render_node(md, &base, &id, None);
        // render each part of the description that is written
        if let Some(d) = &n.description_raw {
            let part = |md: &Option<String>| md.as_deref().map_or(String::new(), render);
            n.why = part(&d.why);
            n.what = part(&d.what);
            n.details = part(&d.details);
        }
        // render the design choices that are written, as a list if there are several
        match n.decisions_raw.as_slice() {
            [] => {}
            [one] => n.design = render(one),
            many => {
                let list: String = many.iter().map(|d| format!("- {}\n", d.replace('\n', "\n  "))).collect();
                n.design = render(&list);
            }
        }
        // render the note under the measurements
        if let Some(p) = &mut n.performance
            && let Some(note) = &p.note
        {
            p.note = Some(render(note));
        }
        // render each acceptance criterion so it sits in a line
        for c in &mut n.acceptance {
            c.text = inline_html(&render(&c.text));
        }
        // take whatever is still missing from the docs, in the order they are linked
        for link in &n.docs_raw {
            if has_text(&n.why) && has_text(&n.what) && !n.design.is_empty() && n.perf_doc.is_some() {
                break;
            }
            let Target::Internal { path, anchor } = paths::resolve(&base, link) else { continue };
            if !path.ends_with(".md") {
                continue;
            }
            let Some(doc) = self.doc(&path) else { continue };
            let Some(sec) = Section::find(&doc.text, &doc.headings, anchor.as_deref()) else { continue };
            // the why from a section or table row named for it
            if !has_text(&n.why)
                && let Some((from, html)) = extract::brief_part(sec, &self.sections.why_sections, &path)
            {
                n.why = html;
                n.why_from = Some(from);
            }
            // the what likewise: never a doc's opening, which rarely says it plainly
            if !has_text(&n.what)
                && let Some((from, html)) = extract::brief_part(sec, &self.sections.what_sections, &path)
            {
                n.what = html;
                n.what_from = Some(from);
            }
            // the design choices from a section named for them
            if n.design.is_empty()
                && let Some((from, html)) = extract::design(sec, &self.sections.design_sections, &path)
            {
                n.design = html;
                n.design_from = Some(from);
            }
            // where the measurements are, linked as the doc is
            if n.perf_doc.is_none() {
                n.perf_doc = perf_doc(sec, anchor.is_some(), &self.sections.performance_sections)
                    .and_then(|pd| self.doc_link(&base, link).ok().map(|l| PerfDoc { href: l.href, label: l.label, ..pd }));
            }
        }
    }

    /// The viewer's data: every node, its body rendered, its links resolved. Links start with
    /// [`ROOT`].
    ///
    /// # Arguments
    ///
    /// * `graph` - The plan, its nodes briefed by [`Renderer::prepare`]
    /// * `page_of` - The node's own page, if it has one
    pub fn payload(&self, graph: &Graph, page_of: impl Fn(&Node) -> Option<String>) -> Payload {
        // each node's brief form was filled in when the plan was prepared
        let nodes = graph
            .nodes
            .iter()
            .map(|n| {
                let mut n = n.clone();
                // render its body and resolve its doc links
                n.html = render_node(&n.body, n.origin.base(), &n.id, Some(&n.title));
                // and name each criterion's evidence by the URL it is served at
                let id = n.id.clone();
                for c in &mut n.acceptance {
                    c.evidence = c.evidence.iter().map(|name| attachment_url(&id, name)).collect();
                }
                n.docs = n.docs_raw.iter().filter_map(|d| self.doc_link(n.origin.base(), d).ok()).collect();
                // link its own page
                n.page = page_of(&n);
                n
            })
            .collect();
        Payload { nodes }
    }
}

/// The problems of the links a plan's pages write that name a node the plan doesn't have, each
/// at its page, the pages in path order
///
/// A page's problem has no line, so an edit that moves the link up or down a line leaves the
/// problem as it was.
///
/// # Arguments
///
/// * `graph` - The plan, built
/// * `pages` - Each of the plan's pages, by its path, with its markdown as written
///
/// # Examples
///
/// ```
/// use reef_model::{Graph, Node};
/// use reef_render::docs::page_node_problems;
///
/// let (graph, _) = Graph::build(vec![Node { id: "M6".into(), ..Node::default() }]);
/// let pages = [("design/app.md", "[M6](node:M6) and [gone](node:C99).\n")];
/// let problems = page_node_problems(&graph, pages);
/// assert_eq!(problems[0].to_string(), "page `design/app.md`: the link `node:C99` names `C99`, which is not a node");
/// ```
pub fn page_node_problems<'a, I: IntoIterator<Item = (&'a str, &'a str)>>(graph: &Graph, pages: I) -> Vec<Diagnostic> {
    // the pages in path order, so the problems are said in the same order each time
    let mut pages: Vec<(&str, &str)> = pages.into_iter().collect();
    pages.sort_unstable_by_key(|(path, _)| *path);
    let mut diags = Vec::new();
    for (path, text) in pages {
        // a page's links are in the markdown after its frontmatter
        for link in node_links(doc_body(text)) {
            if let Some(message) = unknown_node(graph, &link) {
                diags.push(Diagnostic { source: format!("page `{path}`"), line: None, message });
            }
        }
        // and a page has no attachments, which only a node's text can name
        for name in attachment_links(doc_body(text)) {
            let message = format!("the link `attach:{name}` names an attachment, which only a node's own text can");
            diags.push(Diagnostic { source: format!("page `{path}`"), line: None, message });
        }
        // and each link to an item of code reads, since only the writer's checkout holds its file (C187)
        for link in code_links(doc_body(text)) {
            if let Err(error) = reef_model::CodeLink::parse(&link) {
                diags.push(Diagnostic { source: format!("page `{path}`"), line: None, message: error.to_string() });
            }
        }
    }
    diags
}

/// Each attachment a node names, as written, with where it names it: each `attach:` link of its
/// markdown, then each criterion's evidence
///
/// # Arguments
///
/// * `n` - The node, not yet briefed, so its parts are as written
fn attachments_written(n: &Node) -> Vec<(String, String)> {
    // the links of every part written as markdown
    let mut named: Vec<(String, String)> = written_markdown(n)
        .into_iter()
        .flat_map(attachment_links)
        .map(|name| (format!("the link `attach:{name}`"), name))
        .collect();
    // then each criterion's evidence, by its number
    for (index, c) in n.acceptance.iter().enumerate() {
        for name in &c.evidence {
            named.push((format!("criterion {}'s evidence", index + 1), name.clone()));
        }
    }
    named
}

/// The problem of a link naming a node, if the plan has no node of that id
///
/// # Arguments
///
/// * `graph` - The plan, built
/// * `link` - The link, which names a node
fn unknown_node(graph: &Graph, link: &str) -> Option<String> {
    let (id, _) = paths::node_link(link)?;
    graph.index_of(id).is_none().then(|| format!("the link `{link}` names `{id}`, which is not a node"))
}

/// Each part of a node written as markdown, as written: its body, its description, its design
/// choices, the note under its measurements and its acceptance criteria
///
/// # Arguments
///
/// * `n` - The node, not yet briefed, so its note and criteria are as written
fn written_markdown(n: &Node) -> Vec<&str> {
    let mut parts = vec![n.body.as_str()];
    // each part of the description that is written
    if let Some(d) = &n.description_raw {
        parts.extend([&d.why, &d.what, &d.details].into_iter().flatten().map(String::as_str));
    }
    // then the design choices, the note and the criteria
    parts.extend(n.decisions_raw.iter().map(String::as_str));
    parts.extend(n.performance.as_ref().and_then(|p| p.note.as_deref()));
    parts.extend(n.acceptance.iter().map(|c| c.text.as_str()));
    parts
}

/// Where a doc section keeps its measurements: a subsection named in `names`, or failing that,
/// when the link names a heading, that section's tables. The subsection's heading id is the one
/// it has in the whole file.
///
/// # Arguments
///
/// * `sec` - The linked section of a doc
/// * `anchored` - Whether the link names a heading
/// * `names` - The subsection titles that hold measurements
fn perf_doc(sec: Section<'_>, anchored: bool, names: &[String]) -> Option<PerfDoc> {
    // a subsection named for them, linked by its heading
    if let Some((head, _)) = sec.subsection(names) {
        let heading_text = head.text.trim().to_string();
        return Some(PerfDoc { href: String::new(), label: String::new(), heading: Some(head.id.clone()), heading_text: Some(heading_text), tables: 0 });
    }
    // else the tables of a heading the link names
    if !anchored {
        return None;
    }
    let tables = extract::measured_tables(sec.text()).len();
    (tables > 0).then(|| PerfDoc { href: String::new(), label: String::new(), heading: None, heading_text: None, tables })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::source::MemSource;
    use reef_model::{Description, Node, NodeName, Origin};

    /// A node written in `plan/a.md` that links to `docs`
    fn linked(id: &str, docs: &[&str]) -> Node {
        Node {
            id: id.into(),
            title: id.into(),
            origin: Origin::File { source: "plan/a.md".into(), line: 3 },
            docs_raw: docs.iter().map(|d| d.to_string()).collect(),
            ..Node::default()
        }
    }

    /// A design doc with a why, a what and design choices under one of its headings
    const DESIGN: &str = "---\nid: d\n---\n# Design\n\n## Rows\n\n### Context\n\nRows are slow.\n\n### What it does\n\nRows go out [together](other.md#x).\n\n### Design choices\n\n- **One write.** Atomic.\n";

    #[test]
    fn links_and_anchors() {
        let r = Renderer::new(MemSource::new().with("design.md", DESIGN), Sections::default());
        // an anchored link takes its heading's text and the page mdbook writes
        let l = r.doc_link("plan/a.md", "../design.md#rows").unwrap();
        assert_eq!((l.label.as_str(), l.href.as_str()), ("Rows", "reef-root:/design.html#rows"));
        // a link to the whole doc takes its title
        assert_eq!(r.doc_link("plan/a.md", "../design.md").unwrap().label, "Design");
        // a missing doc or heading is named the way the build names it
        assert_eq!(r.doc_link("plan/a.md", "../gone.md").unwrap_err(), "doc `../gone.md` not found (looked for src/gone.md)");
        assert_eq!(
            r.doc_link("plan/a.md", "../design.md#nope").unwrap_err(),
            "doc `../design.md#nope`: src/design.md has no heading with the id `nope`"
        );
        // links that aren't docs are left as written
        assert_eq!(r.doc_link("a.md", "https://x.y").unwrap().href, "https://x.y");
        assert_eq!(r.doc_link("plan/a.md", "img.png").unwrap().href, "reef-root:/plan/img.png");
    }

    #[test]
    fn briefs_from_a_source_in_memory() {
        let r = Renderer::new(MemSource::new().with("design.md", DESIGN), Sections::default());
        let (mut g, _) = Graph::build(vec![linked("a", &["../design.md#rows"]), linked("b", &["../gone.md"])]);
        let diags: Vec<String> = r.prepare(&mut g).iter().map(|d| d.to_string()).collect();
        // the why, the what and the design choices come from the linked section
        let a = g.node(0);
        assert_eq!((a.why.trim(), a.why_from.as_deref()), ("<p>Rows are slow.</p>", Some("Context")));
        assert!(a.what.contains("href=\"reef-root:/other.html#x\""), "links rebased from the doc: {}", a.what);
        assert_eq!(a.what_from.as_deref(), Some("What it does"));
        assert!(a.design.contains("<summary>One write.</summary>"), "{}", a.design);
        // a missing doc is a problem, and so is each part of the brief that work then lacks
        assert_eq!(diags.len(), 3, "{diags:?}");
        assert_eq!(diags[0], "plan/a.md:3: doc `../gone.md` not found (looked for src/gone.md)");
        assert!(diags[1].starts_with("plan/a.md:3: `b` does not say why it is needed: "), "{diags:?}");
        assert!(diags[2].starts_with("plan/a.md:3: `b` does not say what finishing it will do: "), "{diags:?}");
    }

    #[test]
    fn missing_why_and_what_are_problems_apart() {
        let r = Renderer::new(MemSource::new(), Sections::default());
        // work that says neither has a problem for each part, worded as if it lacked that alone
        let (mut g, _) = Graph::build(vec![linked("a", &[])]);
        let neither: Vec<String> = r.prepare(&mut g).iter().map(|d| d.to_string()).collect();
        assert_eq!(neither.len(), 2, "{neither:?}");
        // a what written fixes its problem and leaves the why's word for word
        let mut n = linked("a", &[]);
        n.description_raw = Some(Description { what: Some("Rows are fast.".into()), ..Description::default() });
        let (mut g, _) = Graph::build(vec![n]);
        let why_only: Vec<String> = r.prepare(&mut g).iter().map(|d| d.to_string()).collect();
        assert_eq!(why_only, neither[..1]);
        // and a why written the same, the other way round
        let mut n = linked("a", &[]);
        n.description_raw = Some(Description { why: Some("Rows are slow.".into()), ..Description::default() });
        let (mut g, _) = Graph::build(vec![n]);
        let what_only: Vec<String> = r.prepare(&mut g).iter().map(|d| d.to_string()).collect();
        assert_eq!(what_only, neither[1..]);
    }

    #[test]
    fn attachments_named_are_checked_and_served() {
        // a node naming an attachment in its text and two as a criterion's evidence
        let mut n = linked("C133", &[]);
        n.description_raw = Some(Description { why: Some("Told".into()), what: Some("Shown".into()), details: None });
        n.body = "Now: ![the canvas](attach:shot.png)\n".into();
        n.acceptance = vec![reef_model::Criterion {
            text: "Plays".into(),
            evidence: vec!["run.cast".into(), "../bad.png".into()],
            ..reef_model::Criterion::default()
        }];
        let (graph, _) = Graph::build(vec![n.clone()]);
        // with its attachments unknown, only a name none could have is a problem
        let renderer = Renderer::new(MemSource::new(), Sections::default());
        let problems: Vec<String> = renderer.prepare(&mut graph.clone()).into_iter().map(|d| d.message).collect();
        assert_eq!(problems.len(), 1, "{problems:?}");
        assert!(problems[0].starts_with("criterion 1's evidence names no attachment a node could have"), "{problems:?}");
        // with them known, each it lacks is a problem too
        let known = [("C133".to_string(), ["run.cast".to_string()].into_iter().collect())].into_iter().collect();
        let renderer = Renderer::new(MemSource::new(), Sections::default()).with_attachments(known);
        let mut checked = graph.clone();
        let problems: Vec<String> = renderer.prepare(&mut checked).into_iter().map(|d| d.message).collect();
        assert_eq!(
            problems[0],
            "the link `attach:shot.png` names `shot.png`, which `C133` has no attachment of",
            "{problems:?}"
        );
        assert_eq!(problems.len(), 2, "{problems:?}");
        // and the payload names each piece of evidence by the URL it is served at
        let payload = renderer.payload(&checked, |_| None);
        let evidence = &payload.nodes[0].acceptance[0].evidence;
        assert_eq!(evidence[0], "reef-attached:/C133/run.cast");
        assert!(payload.nodes[0].html.contains(r#"src="reef-attached:/C133/shot.png""#));
        // while a page that names one is a problem of its own
        let pages = [("design/app.md", "![x](attach:shot.png)\n")];
        let problems = page_node_problems(&graph, pages);
        assert_eq!(problems[0].message, "the link `attach:shot.png` names an attachment, which only a node's own text can");
    }

    #[test]
    fn payload_renders_bodies_and_pages() {
        let r = Renderer::new(MemSource::new().with("design.md", DESIGN), Sections::default());
        let mut n = linked("a", &["../design.md"]);
        n.body = "# a\n\nSee [d](../design.md#rows).\n".into();
        let (g, _) = Graph::build(vec![n]);
        let p = r.payload(&g, |n| n.origin.file().map(|f| format!("{ROOT}{}", paths::html_of(f))));
        let a = &p.nodes[0];
        // the body is rendered, its repeated title dropped, and its doc links resolved
        assert_eq!(a.html.trim(), "<p>See <a href=\"reef-root:/design.html#rows\">d</a>.</p>");
        assert_eq!(a.docs, vec![Link { label: "Design".into(), href: "reef-root:/design.html".into() }]);
        assert_eq!(a.page.as_deref(), Some("reef-root:/plan/a.html"));
    }

    #[test]
    fn stored_nodes_link_from_the_root() {
        let r = Renderer::new(MemSource::new().with("design.md", DESIGN), Sections::default());
        // a stored node's links are written from the root of its plan's docs
        let name: NodeName = "reef/central/a".parse().unwrap();
        let mut n = Node { id: "a".into(), origin: Origin::Stored { name }, docs_raw: vec!["design.md#rows".into(), "gone.md".into()], ..Node::default() };
        n.body = "See [d](design.md).\n".into();
        let (mut g, _) = Graph::build(vec![n]);
        let diags: Vec<String> = r.prepare(&mut g).iter().map(|d| d.to_string()).collect();
        assert_eq!(g.node(0).why_from.as_deref(), Some("Context"));
        // its problems are at its name
        assert_eq!(diags, ["reef/central/a: doc `gone.md` not found (looked for src/gone.md)"]);
        let p = r.payload(&g, |_| None);
        assert!(p.nodes[0].html.contains("href=\"reef-root:/design.html\""), "{}", p.nodes[0].html);
        assert_eq!(p.nodes[0].docs[0].href, "reef-root:/design.html#rows");
    }

    /// A link naming a node the plan doesn't have is a problem at the node that writes it, in
    /// any part written as markdown, and one naming a node it has isn't
    #[test]
    fn links_to_nodes_the_plan_lacks_are_problems() {
        let r = Renderer::new(MemSource::new(), Sections::default());
        let mut a = linked("a", &[]);
        a.description_raw = Some(Description { why: Some("See [b](node:b).".into()), what: Some("Not [x](node:x#h).".into()), ..Description::default() });
        a.body = "[y](node:y), [a](node:a#top), <node:z>.\n".into();
        a.acceptance = vec![reef_model::Criterion { text: "As [w][w] says\n\n[w]: node:w".into(), ..reef_model::Criterion::default() }];
        let (mut g, _) = Graph::build(vec![a, linked("b", &[])]);
        let diags: Vec<String> = r.prepare(&mut g).iter().map(|d| d.to_string()).collect();
        // the body's first, then the description's, then the criteria's, an autolink none
        let lacking: Vec<&String> = diags.iter().filter(|d| d.contains("which is not a node")).collect();
        assert_eq!(lacking, [
            "plan/a.md:3: the link `node:y` names `y`, which is not a node",
            "plan/a.md:3: the link `node:x#h` names `x`, which is not a node",
            "plan/a.md:3: the link `node:w` names `w`, which is not a node",
        ]);
        // and a page's are its own, in path order
        let pages = [("z.md", "[q](node:q)\n"), ("a.md", "---\ntitle: t\n---\n[b](node:b) [r](node:r)\n")];
        let problems: Vec<String> = page_node_problems(&g, pages).iter().map(|d| d.to_string()).collect();
        assert_eq!(problems, [
            "page `a.md`: the link `node:r` names `r`, which is not a node",
            "page `z.md`: the link `node:q` names `q`, which is not a node",
        ]);
    }

    #[test]
    fn sections_from_config() {
        // the kebab-case keys a book.toml uses, and the old name for the what's sections
        let s: Sections = serde_json::from_str(r#"{"why-sections":["Why"],"description-sections":["Gist"]}"#).unwrap();
        assert_eq!(s.why_sections, ["Why"]);
        assert_eq!(s.what_sections, ["Gist"]);
        assert_eq!(s.design_sections, Sections::default().design_sections);
    }
}
