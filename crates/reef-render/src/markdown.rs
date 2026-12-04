//! Rendering a node's markdown for the sidebar, and finding the headings of a doc with the ids
//! mdbook gives them.

use crate::highlight;
use crate::paths::{self, Target};
use crate::registers::{self, FenceSpec};
use pulldown_cmark::{CodeBlockKind, CowStr, Event, LinkType, Options, Parser, Tag, TagEnd};
use reef_model::{Graph, Node, RegisterEntry, Run};
use std::collections::HashSet;

/// Where links in rendered node bodies start. Each page replaces it with its way back to the
/// book's root, so a body is rendered once however many pages show it.
pub const ROOT: &str = "reef-root:/";

/// Where a node's attachments start once rendered, each as `<id>/<name>` (C133)
///
/// The service replaces it with the route the plan's attachments are served under, and a book's
/// page with its way back to the book's `attachments/` folder, which export writes them into.
pub const ATTACHED: &str = "reef-attached:/";

/// The URL a node's attachment is rendered as, under [`ATTACHED`]
///
/// # Arguments
///
/// * `node` - The node's id
/// * `name` - The attachment's name
///
/// # Examples
///
/// ```
/// use reef_render::markdown::attachment_url;
///
/// assert_eq!(attachment_url("Item 346", "shot.png"), "reef-attached:/Item%20346/shot.png");
/// ```
pub fn attachment_url(node: &str, name: &str) -> String {
    format!("{ATTACHED}{}/{}", paths::encode_segment(node), paths::encode_segment(name))
}

/// The HTML a cast is drawn as before a viewer mounts its player in place: an empty block that
/// names the cast's URL, and its alt text as its title
///
/// A `span` rather than a `div`, so it can sit in the paragraph an image does; reef.css draws it
/// as a block.
///
/// # Arguments
///
/// * `url` - Where the cast is served
/// * `alt` - Its alt text, or the empty string
pub fn cast_html(url: &str, alt: &str) -> String {
    format!(
        "<span class=\"reef-cast\" data-cast=\"{}\" title=\"{}\"></span>",
        paths::escape(url),
        paths::escape(alt)
    )
}

/// The markdown extensions mdbook turns on, so reef parses a doc the way mdbook renders it
pub fn md_options() -> Options {
    Options::ENABLE_TABLES
        | Options::ENABLE_FOOTNOTES
        | Options::ENABLE_STRIKETHROUGH
        | Options::ENABLE_TASKLISTS
        | Options::ENABLE_HEADING_ATTRIBUTES
}

/// Rendered markdown that is one paragraph, without its `<p>`, so it sits in a line.
///
/// # Arguments
///
/// * `html` - The rendered markdown
pub fn inline_html(html: &str) -> String {
    let t = html.trim();
    match t.strip_prefix("<p>").and_then(|r| r.strip_suffix("</p>")) {
        Some(inner) if !inner.contains("<p>") => inner.to_string(),
        _ => t.to_string(),
    }
}

/// `(id, text, level)` of each heading, with the ids mdbook gives them.
///
/// # Arguments
///
/// * `md` - The markdown to find headings in
pub fn headings_of(md: &str) -> Vec<(String, String, u8)> {
    heading_spans(md).into_iter().map(|h| (h.id, h.text, h.level)).collect()
}

/// A heading, with where it lies in its markdown.
#[derive(Debug, Clone)]
pub struct HeadingSpan {
    /// The id mdbook gives the heading
    pub id: String,
    /// The heading's text
    pub text: String,
    /// The heading's level, 1 for `#`
    pub level: u8,
    /// Where the heading starts.
    pub start: usize,
    /// Where the heading ends and its section's text begins.
    pub end: usize,
}

/// Each heading, with the id mdbook gives it and its byte range.
///
/// # Arguments
///
/// * `md` - The markdown to find headings in
pub fn heading_spans(md: &str) -> Vec<HeadingSpan> {
    let mut out = Vec::new();
    let mut used: HashSet<String> = HashSet::new();
    let mut cur: Option<(Option<String>, String, u8, usize)> = None;
    for (ev, range) in Parser::new_ext(md, md_options()).into_offset_iter() {
        match ev {
            Event::Start(Tag::Heading { level, id, .. }) => cur = Some((id.map(|s| s.to_string()), String::new(), level as u8, range.start)),
            Event::Text(t) | Event::Code(t) => {
                if let Some(c) = &mut cur {
                    c.1.push_str(&t);
                }
            }
            Event::End(TagEnd::Heading(_)) => {
                if let Some((id, text, level, start)) = cur.take() {
                    let id = match id {
                        Some(id) => id,
                        None => {
                            let base = paths::heading_id(&text);
                            let mut id = base.clone();
                            let mut k = 1;
                            while used.contains(&id) {
                                id = format!("{base}-{k}");
                                k += 1;
                            }
                            used.insert(id.clone());
                            id
                        }
                    };
                    out.push(HeadingSpan { id, text, level, start, end: range.end });
                }
            }
            _ => {}
        }
    }
    out
}

/// One section of markdown: the text under its nearest heading, up to the next heading of any
/// level, the `code:` links it writes (C187) and its code spans (C190)
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Section {
    /// The id mdbook gives its heading, or `""` for the text before the first heading
    pub anchor: String,
    /// Where its text starts in the markdown
    pub start: usize,
    /// Its text, its heading's line first
    pub text: String,
    /// Each `code:` link it writes, as written less the space around it, once, in the order it
    /// writes them
    pub links: Vec<String>,
    /// Each inline code span it writes, in order, with where it is in the markdown, as a name
    /// of an item a tie could be offered for may be written (C190)
    pub spans: Vec<crate::links::CodeSpan>,
}

/// Each section of markdown, in order: the text before its first heading, if there is any, as
/// anchor `""`, then each heading's, up to the next heading of any level (C187)
///
/// A section's anchor is the id mdbook gives its heading, as a doc link names it, so a `{#id}`
/// is kept and a repeated heading's id ends `-1`, `-2` and so on. Its `code:` links are found in
/// one pass, a link written by reference where it is used, and none in a fence, and so are its
/// code spans.
///
/// # Arguments
///
/// * `md` - The markdown, after any frontmatter
///
/// # Examples
///
/// ```
/// use reef_render::markdown::sections;
///
/// let md = "Lead [l](code:a.rs).\n\n# A\n\nSee [m](code:a.rs::m).\n\n## B\n\nNone.\n";
/// let found = sections(md);
/// let anchors: Vec<&str> = found.iter().map(|section| section.anchor.as_str()).collect();
/// assert_eq!(anchors, ["", "a", "b"]);
/// assert_eq!(found[1].links, ["code:a.rs::m"]);
/// assert!(found[2].links.is_empty());
/// ```
pub fn sections(md: &str) -> Vec<Section> {
    // where each section starts: the lead's at the top, if it holds anything, then each heading's
    let headings = heading_spans(md);
    let first = headings.first().map_or(md.len(), |heading| heading.start);
    let mut starts: Vec<(String, usize)> = Vec::with_capacity(headings.len() + 1);
    if !md[..first].trim().is_empty() {
        starts.push((String::new(), 0));
    }
    starts.extend(headings.into_iter().map(|heading| (heading.id, heading.start)));
    // the code links, each where it starts, and the code spans
    let links = crate::links::code_link_offsets(md);
    let spans = crate::links::code_spans(md);
    // each section runs to the next one's start, or the end
    let mut found = Vec::with_capacity(starts.len());
    for (index, (anchor, start)) in starts.iter().enumerate() {
        let end = starts.get(index + 1).map_or(md.len(), |(_, next)| *next);
        // the links that start within it, each once
        let mut held: Vec<String> = Vec::new();
        for (_, link) in links.iter().filter(|(at, _)| *start <= *at && *at < end) {
            if !held.contains(link) {
                held.push(link.clone());
            }
        }
        // and the spans that start within it
        let within: Vec<crate::links::CodeSpan> = spans.iter().filter(|span| *start <= span.range.start && span.range.start < end).cloned().collect();
        found.push(Section { anchor: anchor.clone(), start: *start, text: md[*start..end].to_string(), links: held, spans: within });
    }
    found
}

/// Render a node's body for the sidebar: links made book-relative, its `reef` fences and a
/// first heading that repeats its title left out.
///
/// # Arguments
///
/// * `md` - The body as markdown
/// * `source` - The path the body's links are written relative to
/// * `title` - The node's title
pub fn render_body(md: &str, source: &str, title: &str) -> String {
    render(md, source, Some(title), false)
}

/// Render markdown written in `source` for the sidebar. With `title`, a first heading that
/// repeats it is left out. With `drop_struck`, struck-through text is left out.
///
/// # Arguments
///
/// * `md` - The markdown to render
/// * `source` - The path its links are written relative to
/// * `title` - A title a first heading may repeat
/// * `drop_struck` - Whether to leave struck-through text out
pub fn render(md: &str, source: &str, title: Option<&str>, drop_struck: bool) -> String {
    render_in(md, source, None, title, drop_struck)
}

/// Render markdown a node wrote for the sidebar, as [`render`] does, with each `attach:` link
/// naming one of that node's attachments (C133)
///
/// An image of an attachment draws it, a cast's image draws a place for its player, and a link
/// to one leads to its bytes.
///
/// # Arguments
///
/// * `md` - The markdown to render
/// * `source` - The path its links are written relative to
/// * `node` - The id of the node that wrote it
/// * `title` - A title a first heading may repeat
///
/// # Examples
///
/// ```
/// use reef_render::markdown::render_node;
///
/// let html = render_node("![now](attach:shot.png) and ![a run](attach:run.cast)", "", "C133", None);
/// assert!(html.contains("<img src=\"reef-attached:/C133/shot.png\" alt=\"now\" />"));
/// assert!(html.contains("<span class=\"reef-cast\" data-cast=\"reef-attached:/C133/run.cast\" title=\"a run\"></span>"));
/// ```
pub fn render_node(md: &str, source: &str, node: &str, title: Option<&str>) -> String {
    render_in(md, source, Some(node), title, false)
}

/// Render markdown for the sidebar: the work of [`render`] and [`render_node`]
///
/// # Arguments
///
/// * `md` - The markdown to render
/// * `source` - The path its links are written relative to
/// * `node` - The id of the node that wrote it, whose attachments `attach:` names, if a node did
/// * `title` - A title a first heading may repeat
/// * `drop_struck` - Whether to leave struck-through text out
fn render_in(md: &str, source: &str, node: Option<&str>, title: Option<&str>, drop_struck: bool) -> String {
    let title = title.unwrap_or("\u{0}");
    let mut struck = 0usize;
    let mut events = Vec::new();
    let mut links = Links::new(source);
    links.node = node;
    let mut skip_fence = false;
    let mut first_heading: Option<Vec<Event<'_>>> = None;
    let mut seen_block = false;
    // the fenced block being read, to be highlighted by its language
    let mut code: Option<Code> = None;
    for ev in Parser::new_ext(md, md_options()) {
        match &ev {
            Event::Start(Tag::CodeBlock(CodeBlockKind::Fenced(info))) if is_reef(info) => {
                skip_fence = true;
                continue;
            }
            Event::End(TagEnd::CodeBlock) if skip_fence => {
                skip_fence = false;
                continue;
            }
            _ if skip_fence => continue,
            Event::Start(Tag::Strikethrough) if drop_struck => {
                struck += 1;
                continue;
            }
            Event::End(TagEnd::Strikethrough) if drop_struck => {
                struck = struck.saturating_sub(1);
                continue;
            }
            _ if struck > 0 => continue,
            _ => {}
        }
        if !seen_block {
            if let Event::Start(Tag::Heading { .. }) = ev {
                first_heading = Some(vec![]);
            }
            if let Some(h) = &mut first_heading {
                let end = matches!(ev, Event::End(TagEnd::Heading(_)));
                h.push(ev.clone().into_static());
                if end {
                    seen_block = true;
                    let text: String = h.iter().filter_map(|e| if let Event::Text(t) | Event::Code(t) = e { Some(t.to_string()) } else { None }).collect();
                    if text.trim() != title.trim() {
                        events.extend(first_heading.take().unwrap());
                    }
                    first_heading = None;
                }
                continue;
            }
            seen_block = true;
        }
        // a fenced block is read whole, and written highlighted by its language once it ends
        if let Some(event) = Code::read(&mut code, &ev) {
            events.extend(event);
            continue;
        }
        // each link leads where it did, or to the box of the node it names
        events.push(links.event(ev).into_static());
    }
    let mut html = String::new();
    pulldown_cmark::html::push_html(&mut html, events.into_iter());
    html
}

/// Render a comment's markdown for the app, as safe to show as its text
///
/// Raw HTML is shown as text, a link or image whose scheme could run script is left out, its
/// text kept, and a link naming a node is one the viewer follows to its box. A comment is
/// written in no file, so every other link is left as written.
///
/// # Arguments
///
/// * `md` - The comment's body, as markdown
///
/// # Examples
///
/// ```
/// use reef_render::render_comment;
///
/// let html = render_comment("**Why** <b>here</b>?");
/// assert_eq!(html, "<p><strong>Why</strong> &lt;b&gt;here&lt;/b&gt;?</p>\n");
/// ```
pub fn render_comment(md: &str) -> String {
    // whether each link or image still open was kept, so it is closed as it was opened
    let mut open: Vec<Option<bool>> = Vec::new();
    let mut events = Vec::new();
    for ev in Parser::new_ext(md, md_options()) {
        let ev = match ev {
            // raw HTML is shown as the text it was written as
            Event::Html(html) | Event::InlineHtml(html) => Event::Text(html),
            // a link naming a node opens as a link to its box, and one that could run script is
            // left out, its text kept
            Event::Start(Tag::Link { link_type, dest_url, title, id }) => {
                if !matches!(link_type, LinkType::Autolink | LinkType::Email)
                    && let Some((node, _)) = paths::node_link(&dest_url)
                {
                    open.push(Some(true));
                    events.push(Event::InlineHtml(CowStr::from(node_anchor(node, &title))));
                    continue;
                }
                if !safe_link(&dest_url) {
                    open.push(None);
                    continue;
                }
                open.push(Some(false));
                Event::Start(Tag::Link { link_type, dest_url, title, id })
            }
            // an image whose source could run script is left out, its text kept
            Event::Start(Tag::Image { link_type, dest_url, title, id }) => {
                if !safe_link(&dest_url) {
                    open.push(None);
                    continue;
                }
                open.push(Some(false));
                Event::Start(Tag::Image { link_type, dest_url, title, id })
            }
            // each closes as it was opened
            Event::End(end @ (TagEnd::Link | TagEnd::Image)) => match open.pop().flatten() {
                Some(true) => Event::InlineHtml(CowStr::Borrowed("</a>")),
                Some(false) => Event::End(end),
                None => continue,
            },
            ev => ev,
        };
        events.push(ev);
    }
    let mut html = String::new();
    pulldown_cmark::html::push_html(&mut html, events.into_iter());
    html
}

/// Whether a link a comment holds is safe to follow: one with no scheme, or the web's or mail's
///
/// # Arguments
///
/// * `dest` - The link as written
fn safe_link(dest: &str) -> bool {
    // a browser drops tabs and newlines anywhere in a URL, and controls and spaces around it
    let dest: String = dest.chars().filter(|c| !matches!(c, '\t' | '\n' | '\r')).collect();
    let dest = dest.trim_matches(|c: char| c <= ' ');
    // the scheme is what comes before the first colon, if no slash, query or anchor comes first
    let Some(colon) = dest.find(':') else {
        return true;
    };
    if dest[..colon].contains(['/', '?', '#']) {
        return true;
    }
    let scheme = dest[..colon].to_ascii_lowercase();
    matches!(scheme.as_str(), "http" | "https" | "mailto")
}

/// The links of markdown being rendered: each led where it did from the file it is written in,
/// and each naming a node made a link the viewer follows to the node's box
struct Links<'s> {
    /// The path the links are written relative to
    source: &'s str,
    /// The node that wrote the markdown, whose attachments `attach:` names, if a node did
    node: Option<&'s str>,
    /// The HTML that closes each link still open, where it isn't the link's own end, so it is
    /// closed as it was opened
    open: Vec<Option<&'static str>>,
    /// The cast whose image is being read: its URL, and its alt text so far
    cast: Option<(String, String)>,
}

impl<'s> Links<'s> {
    /// The links of markdown written in a file
    ///
    /// # Arguments
    ///
    /// * `source` - The path the links are written relative to
    fn new(source: &'s str) -> Self {
        Links { source, node: None, open: Vec::new(), cast: None }
    }

    /// The URL an `attach:` link leads to, if it names an attachment and a node wrote it
    ///
    /// # Arguments
    ///
    /// * `link_type` - How the link was written
    /// * `dest` - The link as written
    fn attached<'d>(&self, link_type: LinkType, dest: &'d str) -> Option<(String, &'d str)> {
        // an autolink names a URL, never an attachment
        if matches!(link_type, LinkType::Autolink | LinkType::Email) {
            return None;
        }
        let node = self.node?;
        let name = reef_model::attachment_link(dest)?;
        Some((attachment_url(node, name), name))
    }

    /// An event as the viewer shows it: a link or image led where it did from its file, and a
    /// link naming a node opened and closed as one whose `data-goto` the viewer follows
    ///
    /// A link naming a node has no page to lead to, so it leads nowhere itself, and the viewer
    /// selects the node when it is clicked. An autolink is left as written.
    ///
    /// # Arguments
    ///
    /// * `ev` - The event as parsed
    fn event<'a>(&mut self, ev: Event<'a>) -> Event<'a> {
        // a cast's image is read whole, its alt text kept, and drawn as its player's place
        if let Some((url, alt)) = &mut self.cast {
            return match ev {
                Event::End(TagEnd::Image) => {
                    let html = cast_html(url, alt.trim());
                    self.cast = None;
                    Event::InlineHtml(CowStr::from(html))
                }
                Event::Text(text) | Event::Code(text) => {
                    alt.push_str(&text);
                    Event::InlineHtml(CowStr::Borrowed(""))
                }
                _ => Event::InlineHtml(CowStr::Borrowed("")),
            };
        }
        match ev {
            // a link naming one of the node's attachments leads to its bytes
            Event::Start(Tag::Link { link_type, dest_url, title, id }) if self.attached(link_type, &dest_url).is_some() => {
                let (url, _) = self.attached(link_type, &dest_url).expect("checked just above");
                self.open.push(None);
                Event::Start(Tag::Link { link_type, dest_url: CowStr::from(url), title, id })
            }
            // an image of one draws it, and a cast's draws a place for its player
            Event::Start(Tag::Image { link_type, dest_url, title, id }) if self.attached(link_type, &dest_url).is_some() => {
                let (url, name) = self.attached(link_type, &dest_url).expect("checked just above");
                if reef_model::AttachmentKind::of_name(name).is_some_and(|kind| !kind.is_image()) {
                    self.cast = Some((url, String::new()));
                    return Event::InlineHtml(CowStr::Borrowed(""));
                }
                Event::Start(Tag::Image { link_type, dest_url: CowStr::from(url), title, id })
            }
            Event::Start(Tag::Link { link_type, dest_url, title, id }) => {
                // a link naming a node, not an autolink's URL, opens as a link to its box
                if !matches!(link_type, LinkType::Autolink | LinkType::Email)
                    && let Some((node, _)) = paths::node_link(&dest_url)
                {
                    self.open.push(Some("</a>"));
                    return Event::InlineHtml(CowStr::from(node_anchor(node, &title)));
                }
                // a link naming a note leads to the note's page in the book (C173)
                if !matches!(link_type, LinkType::Autolink | LinkType::Email)
                    && let Some(name) = note_name(&dest_url)
                {
                    self.open.push(Some("</a>"));
                    return Event::InlineHtml(CowStr::from(note_anchor(name, &title)));
                }
                // a link naming an item of code leads nowhere yet, its item named in its title
                // (C187)
                if !matches!(link_type, LinkType::Autolink | LinkType::Email)
                    && reef_model::code::is_code_link(&dest_url)
                {
                    self.open.push(Some("</span>"));
                    return Event::InlineHtml(CowStr::from(tie_span(&dest_url)));
                }
                // any other leads where it did from its file
                self.open.push(None);
                Event::Start(Tag::Link { link_type, dest_url: rebase(link_type, self.source, &dest_url), title, id })
            }
            // a link closes as it was opened
            Event::End(TagEnd::Link) => match self.open.pop() {
                Some(Some(close)) => Event::InlineHtml(CowStr::Borrowed(close)),
                _ => Event::End(TagEnd::Link),
            },
            // an image leads where it did from its file
            Event::Start(Tag::Image { link_type, dest_url, title, id }) => {
                Event::Start(Tag::Image { link_type, dest_url: rebase(link_type, self.source, &dest_url), title, id })
            }
            e => e,
        }
    }
}

/// The HTML that opens a `code:` link: a span leading nowhere, which names its item and file in
/// its title, or the link as written where it doesn't read (C187)
///
/// # Arguments
///
/// * `dest` - The link as written
///
/// # Examples
///
/// ```
/// use reef_render::markdown::tie_span;
///
/// assert_eq!(tie_span("code:src/a.rs::<A%20as%20T>::m"), r#"<span class="tie" title="src/a.rs::&lt;A as T&gt;::m">"#);
/// assert_eq!(tie_span("code:src/a.rs"), r#"<span class="tie" title="src/a.rs">"#);
/// ```
pub fn tie_span(dest: &str) -> String {
    // the item and its file, or the link where it names none
    let title = match reef_model::CodeLink::parse(dest) {
        Ok(link) if link.name.is_empty() => link.path,
        Ok(link) => format!("{}::{}", link.path, link.name),
        Err(_) => dest.trim().to_string(),
    };
    format!("<span class=\"tie\" title=\"{}\">", paths::escape(&title))
}

/// The HTML that opens a link to a node's box: no page of its own to lead to, and the node's id
/// in `data-goto`, which a viewer's sidebar follows to select it
///
/// # Arguments
///
/// * `id` - The node's id
/// * `title` - The link's title, if it was written with one
pub(crate) fn node_anchor(id: &str, title: &str) -> String {
    // the title the link was written with, as the HTML writer gives a link's
    let title = match title.is_empty() {
        true => String::new(),
        false => format!(" title=\"{}\"", paths::escape(title)),
    };
    format!("<a href=\"javascript:void 0\" data-goto=\"{}\"{title}>", paths::escape(id))
}

/// The note a link names, if it names one: the name after `note:`, any heading after a `#` left
/// out, since a note's page is read whole
///
/// # Arguments
///
/// * `dest` - The link as written
///
/// # Examples
///
/// ```
/// use reef_render::markdown::note_name;
///
/// assert_eq!(note_name("note:rustfmt-scope"), Some("rustfmt-scope"));
/// assert_eq!(note_name("note:a-trap#why"), Some("a-trap"));
/// assert_eq!(note_name("note:"), None);
/// assert_eq!(note_name("node:C12"), None);
/// ```
pub fn note_name(dest: &str) -> Option<&str> {
    // the name, up to any heading, which names nothing when it is empty
    let named = reef_model::note_link(dest)?;
    let name = named.split('#').next().unwrap_or(named);
    (!name.is_empty()).then_some(name)
}

/// The HTML that opens a link to a note: its page in the book, at `notes/<name>`, from [`ROOT`],
/// and its name in `data-note`, which the app follows to open the note beside what it shows
/// (C173)
///
/// # Arguments
///
/// * `name` - The note's name
/// * `title` - The link's title, if it was written with one
///
/// # Examples
///
/// ```
/// use reef_render::markdown::note_anchor;
///
/// assert_eq!(
///     note_anchor("a-trap", ""),
///     r#"<a href="reef-root:/notes/a-trap.html" data-note="a-trap">"#
/// );
/// ```
pub fn note_anchor(name: &str, title: &str) -> String {
    // the title the link was written with, as the HTML writer gives a link's
    let title = match title.is_empty() {
        true => String::new(),
        false => format!(" title=\"{}\"", paths::escape(title)),
    };
    // the page its book writes for the note's file
    let href = format!("{ROOT}{}", paths::html_of(&crate::notes::note_path(name)));
    format!("<a href=\"{}\" data-note=\"{}\"{title}>", paths::escape(&href), paths::escape(name))
}

/// A link written in `source`, made to start from [`ROOT`] if it names a file of the book, with a
/// markdown file's name changed to the page mdbook writes for it
///
/// An autolink is left as written: `<a@b.org>` is a mail address, whose `mailto:` the HTML
/// writer adds, not a file beside `source`.
///
/// # Arguments
///
/// * `link_type` - How the link was written
/// * `source` - The path the link is written relative to
/// * `dest` - The link as written
fn rebase(link_type: LinkType, source: &str, dest: &str) -> CowStr<'static> {
    // an autolink names a URL or a mail address, never a file of the book
    if matches!(link_type, LinkType::Autolink | LinkType::Email) {
        return CowStr::from(dest.to_string());
    }
    match paths::resolve(source, dest) {
        Target::External(u) => CowStr::from(u),
        Target::Internal { path, anchor } => {
            let base = format!("{ROOT}{}", paths::html_of(&path));
            CowStr::from(match anchor {
                Some(a) => format!("{base}#{a}"),
                None => base,
            })
        }
    }
}

/// Render a doc as the page mdbook writes for it: a whole HTML document whose `<main>` holds
/// the doc, each heading with the id mdbook gives it, so a section is cut out of it as out of a
/// book's page. Its links start with [`ROOT`], and its `reef` fences are left out.
///
/// # Arguments
///
/// * `md` - The doc's markdown, without its frontmatter
/// * `source` - The doc's path, which its links are written relative to
///
/// # Examples
///
/// ```
/// use reef_render::render_page;
///
/// let page = render_page("# Design\n\n## Rows\n\nSee [f](f.md#x).\n", "docs/design.md");
/// assert!(page.contains("<h2 id=\"rows\">Rows</h2>"));
/// assert!(page.contains("href=\"reef-root:/docs/f.html#x\""));
/// ```
pub fn render_page(md: &str, source: &str) -> String {
    // the page is titled by its first heading, or else by its path
    let title = page_title(md, source);
    // the doc's runs of HTML inside a page's `<main>`, as mdbook lays its pages out, a plan drawn
    // on the doc's page not drawn here
    let main: String = render_runs(md, source)
        .into_iter()
        .filter_map(|run| match run {
            Run::Html { html } => Some(html),
            Run::View { .. } | Run::Unread { .. } => None,
        })
        .collect();
    format!(
        "<!doctype html>\n<html lang=\"en\">\n<head>\n<meta charset=\"utf-8\">\n<title>{}</title>\n</head>\n<body>\n<main>\n{main}</main>\n</body>\n</html>\n",
        paths::escape(&title)
    )
}

/// The title a doc's page or chapter is given: its first heading, or else its path
///
/// # Arguments
///
/// * `md` - The doc's markdown, without its frontmatter
/// * `source` - The doc's path
pub fn page_title(md: &str, source: &str) -> String {
    // the first heading's text, as mdbook titles a chapter
    heading_spans(md).into_iter().next().map_or_else(|| source.to_string(), |h| h.text)
}

/// Render a doc as the app's docs view draws it: runs of HTML, each heading with the id mdbook
/// gives it, with each ```` ```reef ```` fence a view of the plan between them
///
/// Its links start with [`ROOT`] and a link naming a node opens as one whose `data-goto` the
/// viewer follows, as on its page. A fence whose view can't be read is a run saying why.
///
/// # Arguments
///
/// * `md` - The doc's markdown, without its frontmatter
/// * `source` - The doc's path, which its links are written relative to
///
/// # Examples
///
/// ```
/// use reef_model::Run;
/// use reef_render::render_runs;
///
/// let runs = render_runs("# Design\n\n```reef\nfocus = \"M3\"\n```\n\nAfter.\n", "docs/design.md");
/// assert!(matches!(&runs[0], Run::Html { html } if html.contains("<h1 id=\"design\">")));
/// assert!(matches!(&runs[1], Run::View { spec } if spec.focus.as_deref() == Some("M3")));
/// assert!(matches!(&runs[2], Run::Html { html } if html == "<p>After.</p>\n"));
/// ```
pub fn render_runs(md: &str, source: &str) -> Vec<Run> {
    // a doc read without its plan, whose registers can't be drawn
    render_runs_in(md, source, None)
}

/// Render a doc as the app's docs view draws it, as [`render_runs`] does, with each register
/// fence drawn from its plan as a run of HTML, its names opening their nodes (C148)
///
/// A register fence in a doc read without its plan is a run saying why it can't be drawn.
///
/// # Arguments
///
/// * `md` - The doc's markdown, without its frontmatter
/// * `source` - The doc's path, which its links are written relative to
/// * `plan` - The plan its registers are drawn from, its nodes' whys and whats rendered
pub fn render_runs_in(md: &str, source: &str, plan: Option<&Graph>) -> Vec<Run> {
    render_runs_with(md, source, plan, &[])
}

/// Render a doc as the app's docs view draws it, as [`render_runs_in`] does, each register
/// fence listing the entries other plans promoted to the project after the plan's own nodes
/// (C174)
///
/// # Arguments
///
/// * `md` - The doc's markdown, without its frontmatter
/// * `source` - The doc's path, which its links are written relative to
/// * `plan` - The plan its registers are drawn from, its nodes' whys and whats rendered
/// * `promoted` - The project's register entries other plans promoted
pub fn render_runs_with(
    md: &str,
    source: &str,
    plan: Option<&Graph>,
    promoted: &[RegisterEntry],
) -> Vec<Run> {
    // the ids mdbook gives the headings, in the order they come
    let spans = heading_spans(md);
    let mut ids = spans.iter().map(|h| CowStr::from(h.id.clone()));
    let mut runs = Vec::new();
    let mut events = Vec::new();
    // the fence being read, by its body so far
    let mut fence: Option<String> = None;
    // and any other fenced block being read, to be highlighted by its language
    let mut code: Option<Code> = None;
    let mut links = Links::new(source);
    for ev in Parser::new_ext(md, md_options()) {
        // a fenced block is read whole, and written highlighted by its language once it ends
        if fence.is_none()
            && let Some(event) = Code::read(&mut code, &ev)
        {
            events.extend(event);
            continue;
        }
        let ev = match ev {
            // a plan drawn on the doc ends the run before it, and is read whole
            Event::Start(Tag::CodeBlock(CodeBlockKind::Fenced(info))) if is_reef(&info) => {
                html_run(&mut runs, &mut events);
                fence = Some(String::new());
                continue;
            }
            Event::Text(text) if fence.is_some() => {
                if let Some(body) = &mut fence {
                    body.push_str(&text);
                }
                continue;
            }
            // its view is its own run, its register drawn as HTML, or why it can't be read
            Event::End(TagEnd::CodeBlock) if fence.is_some() => {
                let body = fence.take().unwrap_or_default();
                runs.push(fence_run(&body, plan, promoted));
                continue;
            }
            _ if fence.is_some() => continue,
            // each heading gets its id, so a link's anchor finds it
            Event::Start(Tag::Heading { level, classes, attrs, .. }) => Event::Start(Tag::Heading { level, id: ids.next(), classes, attrs }),
            // and each link leads where it did from the doc, or to the box of the node it names
            e => links.event(e),
        };
        events.push(ev);
    }
    // the HTML after the last fence
    html_run(&mut runs, &mut events);
    runs
}

/// A ```` ```reef ```` fence's run: its view, its register drawn from the plan with each name
/// opening its node, or why it can't be read or drawn
///
/// # Arguments
///
/// * `body` - The fence's body
/// * `plan` - The plan its register is drawn from, if the doc was read with it
/// * `promoted` - The project's register entries other plans promoted (C174)
fn fence_run(body: &str, plan: Option<&Graph>, promoted: &[RegisterEntry]) -> Run {
    match (registers::read_fence(body), plan) {
        // a view is drawn by the docs view itself, over the plan's payload
        (Ok(FenceSpec::View(spec)), _) => Run::View { spec },
        // a register is drawn here, each name a link to its node's box
        (Ok(FenceSpec::Register(kind)), Some(g)) => Run::Html {
            html: registers::html_with(
                g,
                &kind,
                &|node: &Node| Some(node_anchor(&node.id, "")),
                promoted,
            ),
        },
        (Ok(FenceSpec::Register(_)), None) => Run::Unread {
            error: "a register is drawn from its plan, which this doc was read without".to_string(),
        },
        (Err(error), _) => Run::Unread { error },
    }
}

/// Ends a run of HTML: the events since the last run, written as HTML, unless there are none
///
/// # Arguments
///
/// * `runs` - The runs so far
/// * `events` - The events since the last run, taken
fn html_run(runs: &mut Vec<Run>, events: &mut Vec<Event<'_>>) {
    // nothing between two fences, or before the first, is no run
    if events.is_empty() {
        return;
    }
    let mut html = String::new();
    pulldown_cmark::html::push_html(&mut html, events.drain(..));
    runs.push(Run::Html { html });
}

/// A fenced code block being read whole, to be written highlighted by its language once it ends
struct Code {
    /// The fence's info string
    info: String,
    /// The block's text so far
    text: String,
}

impl Code {
    /// Reads an event into the fenced block being read, or starts one, and says what to write
    /// for it: nothing while the block is read, the block highlighted or as written once it
    /// ends, or `None` for an event outside a block, which is written as ever
    ///
    /// A ```` ```reef ```` fence is never read here, since it is a view, not code.
    ///
    /// # Arguments
    ///
    /// * `code` - The block being read, if one is
    /// * `ev` - The event
    fn read(code: &mut Option<Code>, ev: &Event<'_>) -> Option<Vec<Event<'static>>> {
        match (code.as_mut(), ev) {
            // a fenced block that isn't a view starts being read
            (None, Event::Start(Tag::CodeBlock(CodeBlockKind::Fenced(info)))) if !is_reef(info) => {
                *code = Some(Code { info: info.to_string(), text: String::new() });
                Some(Vec::new())
            }
            // its text is kept until it ends
            (Some(block), Event::Text(text)) => {
                block.text.push_str(text);
                Some(Vec::new())
            }
            // and it is written once it ends
            (Some(_), Event::End(TagEnd::CodeBlock)) => code.take().map(Code::events),
            _ => None,
        }
    }

    /// The block's events: its highlighted HTML, or the block as written for a language no
    /// syntax knows, or a build that highlights none
    fn events(self) -> Vec<Event<'static>> {
        match highlight::code_block(&self.info, &self.text) {
            Some(html) => vec![Event::Html(CowStr::from(html))],
            None => vec![
                Event::Start(Tag::CodeBlock(CodeBlockKind::Fenced(CowStr::from(self.info)))),
                Event::Text(CowStr::from(self.text)),
                Event::End(TagEnd::CodeBlock),
            ],
        }
    }
}

/// Whether a fenced code block's info string makes it a ```` ```reef ```` fence
///
/// # Arguments
///
/// * `info` - The fence's info string
pub fn is_reef(info: &str) -> bool {
    info.split(|c: char| c.is_whitespace() || c == ',' || c == '{').next() == Some("reef")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The HTML of a doc's runs, joined
    ///
    /// # Arguments
    ///
    /// * `md` - The doc's markdown
    fn runs_html(md: &str) -> String {
        render_runs(md, "docs/code.md")
            .into_iter()
            .filter_map(|run| match run {
                Run::Html { html } => Some(html),
                Run::View { .. } | Run::Unread { .. } => None,
            })
            .collect()
    }

    /// A rust fence is written as spans of its scopes, its text escaped, and so is a toml one,
    /// in a doc's runs and in a node's body alike
    #[cfg(feature = "highlight")]
    #[test]
    fn a_rust_fence_is_highlighted() {
        // a rust fence, with what a page must escape in its string
        let html = runs_html("# Code\n\n```rust,ignore\nfn main() {\n    let s = \"<b>\"; // say it\n}\n```\n");
        assert!(html.contains("<pre><code class=\"language-rust reef-hl\">"), "{html}");
        assert!(html.contains("<span class=\"hl-storage hl-type hl-function hl-rust\">fn</span>"), "{html}");
        assert!(html.contains("hl-keyword"), "{html}");
        assert!(html.contains("hl-string"), "{html}");
        assert!(html.contains("hl-comment"), "{html}");
        assert!(html.contains("&lt;b&gt;") && !html.contains("<b>"), "{html}");
        // a toml fence too
        let toml = runs_html("```toml\n[api]\naddress = \"127.0.0.1\"\n```\n");
        assert!(toml.contains("class=\"language-toml reef-hl\"") && toml.contains("hl-string"), "{toml}");
        // and a node's body
        let body = render_body("```sh\necho hi # there\n```\n", "a/n.md", "T");
        assert!(body.contains("class=\"language-sh reef-hl\"") && body.contains("hl-comment"), "{body}");
    }

    /// A fence with no language, or one no syntax knows, is written as the markdown writer
    /// writes it, as is an indented block
    #[test]
    fn a_fence_with_no_language_or_an_unknown_one_is_plain() {
        assert_eq!(runs_html("```\nplain <b>\n```\n"), "<pre><code>plain &lt;b&gt;\n</code></pre>\n");
        assert_eq!(
            runs_html("```nonesuch\nx\ny\n```\n"),
            "<pre><code class=\"language-nonesuch\">x\ny\n</code></pre>\n"
        );
        assert_eq!(runs_html("    indented\n"), "<pre><code>indented\n</code></pre>\n");
        assert_eq!(render_body("```text\nnotes\n```\n", "a/n.md", "T"), "<pre><code class=\"language-text\">notes\n</code></pre>\n");
    }

    #[test]
    fn renders_links_book_relative() {
        let html = render_body("# T\n\nSee [b](../b.md#x) and [w](https://w.org).\n", "a/n.md", "T");
        assert!(html.contains("href=\"reef-root:/b.html#x\""), "{html}");
        assert!(html.contains("https://w.org"));
        assert!(!html.contains("<h1>"), "repeated title dropped: {html}");
    }

    /// A mail autolink keeps its address, and a URL autolink its URL
    #[test]
    fn autolinks_left_as_written() {
        // in a node's body
        let html = render_body("Mail <a@b.org> or see <https://w.org>.\n", "plan/n.md", "T");
        assert!(html.contains("href=\"mailto:a@b.org\""), "{html}");
        assert!(html.contains("href=\"https://w.org\""), "{html}");
        // and on a doc's page
        let page = render_page("Mail <a@b.org>.\n", "docs/a.md");
        assert!(page.contains("href=\"mailto:a@b.org\""), "{page}");
    }

    /// A link naming a node is one the viewer follows to its box, in a node's body and on a
    /// doc's page, and any other link is as it was
    #[test]
    fn node_links_go_to_their_boxes() {
        // inline and by reference, with a title, beside a link to a file and an autolink
        let md = "See [M6 *now*](node:M6#rows \"The milestone\"), [ref] and [f](f.md), <node:C1>.\n\n[ref]: node:C28\n";
        let html = render_body(md, "plan/n.md", "T");
        assert!(html.contains(r#"<a href="javascript:void 0" data-goto="M6" title="The milestone">M6 <em>now</em></a>"#), "{html}");
        assert!(html.contains(r#"<a href="javascript:void 0" data-goto="C28">ref</a>"#), "{html}");
        assert!(html.contains(r#"href="reef-root:/plan/f.html""#), "{html}");
        assert!(html.contains(r#"href="node:C1""#), "{html}");
        // a doc's page draws them the same, its headings still given their ids
        let page = render_page("# D\n\n## Rows\n\n[M6](node:M6) and [f](f.md#x).\n", "design/d.md");
        assert!(page.contains(r#"<a href="javascript:void 0" data-goto="M6">M6</a>"#), "{page}");
        assert!(page.contains(r#"href="reef-root:/design/f.html#x""#), "{page}");
        assert!(page.contains(r#"<h2 id="rows">"#), "{page}");
    }

    /// A link naming a note leads to the note's page in the book, its name in `data-note`, from
    /// a node's body, a doc's page and a doc's runs alike, while an autolink is left as written
    /// (C173)
    #[test]
    fn note_links_lead_to_their_pages() {
        // inline and by reference, with a title, beside an autolink
        let md = "See [the *scope*](note:rustfmt-scope \"Formatting\"), [ref] and <note:x>.\n\n[ref]: note:a-trap#why\n";
        let html = render_body(md, "plan/n.md", "T");
        assert!(
            html.contains(r#"<a href="reef-root:/notes/rustfmt-scope.html" data-note="rustfmt-scope" title="Formatting">the <em>scope</em></a>"#),
            "{html}"
        );
        assert!(html.contains(r#"<a href="reef-root:/notes/a-trap.html" data-note="a-trap">ref</a>"#), "{html}");
        assert!(html.contains(r#"href="note:x""#), "{html}");
        // a doc's page and its runs draw them the same, from wherever the doc is
        let page = render_page("# D\n\n[t](note:a-trap).\n", "design/deep/d.md");
        assert!(page.contains(r#"<a href="reef-root:/notes/a-trap.html" data-note="a-trap">t</a>"#), "{page}");
        let runs = runs_html("# D\n\n[t](note:a-trap).\n");
        assert!(runs.contains(r#"<a href="reef-root:/notes/a-trap.html" data-note="a-trap">t</a>"#), "{runs}");
        // and an empty name names no note, so it is left as written
        let empty = render_body("[t](note:)\n", "plan/n.md", "T");
        assert!(empty.contains(r#"href="note:""#), "{empty}");
    }

    #[test]
    fn heading_ids_match_mdbook() {
        let h = headings_of("# A b\n## A b\n### X {#custom}\n");
        assert_eq!(h[0].0, "a-b");
        assert_eq!(h[1].0, "a-b-1");
        assert_eq!(h[2].0, "custom");
    }

    /// A doc's page holds it in a `<main>`, each heading with the id check finds it by
    #[test]
    fn page_has_main_and_mdbooks_heading_ids() {
        let md = "# A & b\n\n## Rows\n\nSee [o](other.md#x).\n\n```reef\nfocus = \"M3\"\n```\n\n## Rows\n\n### Mine {#custom}\n\n~~Was.~~\n";
        let page = render_page(md, "docs/a.md");
        // titled by its first heading, the doc inside its `<main>`
        assert!(page.starts_with("<!doctype html>"), "{page}");
        assert!(page.contains("<title>A &amp; b</title>"), "{page}");
        assert!(page.contains("<main>\n<h1 id=\"a--b\">"), "{page}");
        // every heading has the id the doc's headings are found by, a repeat's and a written one too
        for (id, _, _) in headings_of(md) {
            assert!(page.contains(&format!(" id=\"{id}\"")), "no heading `{id}`: {page}");
        }
        assert!(page.contains("<h2 id=\"rows-1\">") && page.contains("<h3 id=\"custom\">"), "{page}");
        // its links start from the root, its plan isn't drawn, and struck text stays for the viewer to drop
        assert!(page.contains("href=\"reef-root:/docs/other.html#x\""), "{page}");
        assert!(!page.contains("focus"), "{page}");
        assert!(page.contains("<del>Was.</del>"), "{page}");
    }

    /// A doc read for the docs view keeps each fence as a view between runs of HTML, its
    /// headings under mdbook's ids and its links as on its page
    #[test]
    fn runs_keep_fences_as_views() {
        let md = "# A\n\n## Rows\n\nSee [o](other.md#x) and [M6](node:M6).\n\n```reef\nfocus = \"M3\"\nexpand = \"all\"\n```\n\n```reef\nbogus = 1\n```\n\n## Rows\n\nAfter.\n";
        let runs = render_runs(md, "docs/a.md");
        let [Run::Html { html: first }, Run::View { spec }, Run::Unread { error }, Run::Html { html: last }] = &runs[..] else {
            panic!("runs of HTML, a view, a fence that can't be read and HTML: {runs:?}");
        };
        // the HTML before the fences has its headings' ids, its links rooted and its node's link
        assert!(first.starts_with("<h1 id=\"a\">A</h1>"), "{first}");
        assert!(first.contains("<h2 id=\"rows\">Rows</h2>"), "{first}");
        assert!(first.contains("href=\"reef-root:/docs/other.html#x\""), "{first}");
        assert!(first.contains(r#"<a href="javascript:void 0" data-goto="M6">M6</a>"#), "{first}");
        assert!(!first.contains("focus"), "{first}");
        // the fence is its view, and one that can't be read says why
        assert_eq!(spec.focus.as_deref(), Some("M3"));
        assert_eq!(spec.expand, reef_model::Expand::Keyword("all".to_string()));
        assert!(error.contains("bogus"), "{error}");
        // and the HTML after them goes on with the ids mdbook gives a repeated heading
        assert_eq!(last, "<h2 id=\"rows-1\">Rows</h2>\n<p>After.</p>\n");
        // a doc with no fence is one run, as its page's `<main>` holds it
        let plain = render_runs("# A\n\nText.\n", "docs/a.md");
        assert_eq!(plain, [Run::Html { html: "<h1 id=\"a\">A</h1>\n<p>Text.</p>\n".to_string() }]);
        assert!(render_page("# A\n\nText.\n", "docs/a.md").contains("<main>\n<h1 id=\"a\">A</h1>\n<p>Text.</p>\n</main>"));
    }

    /// A register fence read with its plan is a run of HTML listing the kind's nodes, each
    /// name opening its node's box, and read without it a run saying why it can't be drawn
    /// (C148)
    #[test]
    fn runs_draw_a_register_from_the_plan() {
        // a plan of one feature, done, with its what rendered
        let node = reef_model::Node {
            id: "C9".into(),
            title: "C9 Nine".into(),
            kind: reef_model::NodeKind::parse("feature").unwrap().resolve("C9", "C9 Nine"),
            status: Some(reef_model::Status::Done),
            what: "<p>It works.</p>\n".into(),
            ..reef_model::Node::default()
        };
        let (g, problems) = Graph::build(vec![node]);
        assert!(problems.is_empty(), "{problems:?}");
        let md = "# Features\n\n```reef\nregister = \"feature\"\n```\n\nAfter.\n";
        let runs = render_runs_in(md, "registers/feature.md", Some(&g));
        let [Run::Html { html: head }, Run::Html { html: register }, Run::Html { html: after }] = &runs[..] else {
            panic!("the heading, the register and what follows, each as HTML: {runs:?}");
        };
        assert_eq!(head, "<h1 id=\"features\">Features</h1>\n");
        assert!(register.contains(r#"<a href="javascript:void 0" data-goto="C9">Nine</a>"#), "{register}");
        assert!(register.contains("It works."), "{register}");
        assert_eq!(after, "<p>After.</p>\n");
        // read without its plan, it says why it isn't drawn
        let runs = render_runs(md, "registers/feature.md");
        assert!(matches!(&runs[1], Run::Unread { error } if error.contains("drawn from its plan")), "{runs:?}");
    }

    #[test]
    fn reef_fences() {
        assert!(is_reef("reef"));
        assert!(is_reef("reef {x}"));
        assert!(!is_reef("reefs"));
        assert!(!is_reef("rust"));
    }

    /// A comment's raw HTML is shown as text, a link that could run script is left out, and a
    /// link naming a node goes to its box
    #[test]
    fn comments_render_safe_to_show() {
        // raw HTML, block and inline, is escaped
        let html = render_comment("<script>alert(1)</script>\n\nA <b>bold</b> **claim**.\n");
        assert!(!html.contains("<script>"), "{html}");
        assert!(html.contains("&lt;script&gt;alert(1)&lt;/script&gt;"), "{html}");
        assert!(html.contains("A &lt;b&gt;bold&lt;/b&gt; <strong>claim</strong>."), "{html}");
        // a link or image that could run script keeps only its text, however its scheme is written
        let html = render_comment("[x](javascript:alert(1)) [y](<JaVa\tScript:alert(1)>) ![z](data:text/html,1)\n");
        assert!(!html.to_ascii_lowercase().contains("script:"), "{html}");
        assert!(!html.contains("<a") && !html.contains("<img"), "{html}");
        assert!(html.contains("x") && html.contains("y"), "{html}");
        // the web's links, mail and relative ones are left as written, and a node's goes to its box
        let html = render_comment("[w](https://w.org) [m](mailto:a@b.org) [f](src/a.rs#L3) [C33](node:C33)\n");
        assert!(html.contains(r#"href="https://w.org""#), "{html}");
        assert!(html.contains(r#"href="mailto:a@b.org""#), "{html}");
        assert!(html.contains(r#"href="src/a.rs#L3""#), "{html}");
        assert!(html.contains(r#"<a href="javascript:void 0" data-goto="C33">C33</a>"#), "{html}");
    }

    #[test]
    fn a_nodes_attachments_draw_in_place() {
        // an image of one is drawn from its URL, its alt text and title kept
        let html = render_node("![the *canvas*](attach:shot.png \"now\")\n", "", "C 1", None);
        assert!(html.contains(r#"<img src="reef-attached:/C%201/shot.png" alt="the canvas" title="now" />"#), "{html}");
        // a cast's image is a place for its player, its alt text read whole as its title
        let html = render_node("Run: ![`reef next`, *live*](attach:next.cast).\n", "", "C1", None);
        assert_eq!(
            html,
            "<p>Run: <span class=\"reef-cast\" data-cast=\"reef-attached:/C1/next.cast\" title=\"reef next, live\"></span>.</p>\n"
        );
        // a link to one leads to its bytes, and an autolink is left as it was
        let html = render_node("[the run](attach:next.cast) <https://a.org>\n", "", "C1", None);
        assert!(html.contains(r#"<a href="reef-attached:/C1/next.cast">the run</a>"#), "{html}");
        assert!(html.contains(r#"<a href="https://a.org">"#), "{html}");
        // markdown no node wrote names no attachment, so it is left as written
        let html = render("![x](attach:shot.png)\n", "", None, false);
        assert!(html.contains(r#"src="attach:shot.png""#), "{html}");
        // and text after a cast is drawn as it is
        let html = render_node("![a](attach:a.cast) and **b**\n", "", "C1", None);
        assert!(html.ends_with("</span> and <strong>b</strong></p>\n"), "{html}");
    }

    #[test]
    fn one_paragraph_inline() {
        assert_eq!(inline_html("<p>a <b>b</b></p>\n"), "a <b>b</b>");
        assert_eq!(inline_html("<p>a</p><p>b</p>"), "<p>a</p><p>b</p>");
    }

    /// A tie belongs to the nearest heading above it, whatever its level, and the text before the
    /// first heading is the section of anchor `""` (C187)
    #[test]
    fn a_section_runs_to_the_next_heading_of_any_level() {
        let md = "Lead, tied to [the crate](code:src/lib.rs).\n\n# Ties\n\nThe top [S](code:src/lib.rs::S).\n\n## Stamps\n\nA [m](code:src/lib.rs::S::m) and [again][m].\n\n### Deeper\n\nNo tie.\n\n## Stamps\n\nOne by [ref][r], one [twice](code:src/lib.rs::S::m) and [twice](code:src/lib.rs::S::m).\n\n[m]: code:src/lib.rs::S::m\n[r]: code:src/lib.rs::<S%20as%20T>::n?body\n";
        let found = sections(md);
        // the lead, each heading's, a repeated heading's id ending `-1`
        let anchors: Vec<&str> = found.iter().map(|section| section.anchor.as_str()).collect();
        assert_eq!(anchors, ["", "ties", "stamps", "deeper", "stamps-1"]);
        assert_eq!(found[0].links, ["code:src/lib.rs"]);
        // a heading's section holds none of its subsections' ties
        assert_eq!(found[1].links, ["code:src/lib.rs::S"]);
        assert!(found[1].text.starts_with("# Ties\n"));
        assert!(!found[1].text.contains("Stamps"));
        // a link written by reference is its section's, where it is used, and each link is once
        assert_eq!(found[2].links, ["code:src/lib.rs::S::m"]);
        assert!(found[3].links.is_empty());
        assert_eq!(found[4].links, ["code:src/lib.rs::<S%20as%20T>::n?body", "code:src/lib.rs::S::m"]);
        // and the sections cover the text whole, in order, each from where it starts
        let joined: String = found.iter().map(|section| section.text.as_str()).collect();
        assert_eq!(joined, md);
        assert!(found.iter().all(|section| md[section.start..].starts_with(&section.text)));
    }

    /// A section's code spans are its own, each with where it is in the markdown and whether it
    /// is a link's text, and none in a fence (C190)
    #[test]
    fn a_sections_code_spans_are_its_own() {
        let md = "Lead `S`.\n\n# One\n\nCalls `S::m` and [`S::f`](code:src/lib.rs::S::f).\n\n```rust\nlet x = `y`;\n```\n\n## Two\n\n`Edited::Promoted`, and ``T`s``.\n";
        let found = sections(md);
        let texts = |at: usize| -> Vec<(&str, bool)> { found[at].spans.iter().map(|span| (span.text.as_str(), span.linked)).collect() };
        assert_eq!(texts(0), [("S", false)]);
        assert_eq!(texts(1), [("S::m", false), ("S::f", true)]);
        assert_eq!(texts(2), [("Edited::Promoted", false), ("T`s", false)]);
        // each span's range is its backticks and all
        for section in &found {
            for span in &section.spans {
                let written = &md[span.range.clone()];
                assert!(written.starts_with('`') && written.ends_with('`') && written.contains(&span.text), "{written}");
            }
        }
    }

    /// A page with no lead text has no lead section, a `{#id}` names its section, and a link in
    /// a fence or a code span is no tie
    #[test]
    fn sections_keep_ids_and_skip_fences() {
        let md = "\n# One {#first}\n\n```md\n[x](code:src/lib.rs::X)\n# not a heading\n```\n\n`[y](code:src/lib.rs::Y)`\n\n# Two\n\n<https://example.com/code:z>\n";
        let found = sections(md);
        let anchors: Vec<&str> = found.iter().map(|section| section.anchor.as_str()).collect();
        assert_eq!(anchors, ["first", "two"]);
        assert!(found.iter().all(|section| section.links.is_empty()));
        // and markdown with no heading is one lead section, or none if it is blank
        assert_eq!(sections("Just [a](code:a.rs).\n")[0].anchor, "");
        assert!(sections("  \n").is_empty());
    }

    /// A `code:` link renders as a span that names its item, leading nowhere
    #[test]
    fn a_code_link_renders_as_a_tie() {
        let html = render("See [the items](code:src/rust.rs::Rust::items?body) and [a](a.md).", "design/x.md", None, false);
        assert!(html.contains(r#"<span class="tie" title="src/rust.rs::Rust::items">the items</span>"#), "{html}");
        assert!(html.contains(r#"<a href="reef-root:/design/a.html">a</a>"#), "{html}");
        assert!(!html.contains("code:"), "{html}");
    }
}
