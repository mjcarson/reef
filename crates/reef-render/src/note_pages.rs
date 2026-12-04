//! A plan's notes as chapters of its book: each note a page at `notes/<name>.md`, where export
//! writes its file, and a Notes part ending the book (C173)
//!
//! A note's page is drawn from its keys by [`page`], so the app's docs view and an exported book
//! drawn by mdbook-reef show it alike: its name as its heading, its type and scope, its
//! description, its body, and the links it names. A `note:<name>` link leads to that page
//! ([`crate::markdown::note_anchor`]), so the link and the chapter can't disagree.
//!
//! [`WithNotes`] reads each note's page under a plan's docs, as
//! [`crate::registers::WithRegisters`] reads its register chapters, and [`append_part`] lists
//! them after the registers, a section for each type, each note under its type by name.

use crate::chapters::chapter_of;
use crate::links::rewrite_links;
use crate::markdown::headings_of;
use crate::notes::note_path;
use crate::paths::{self, Target};
use crate::source::{DocSource, Entry, Headings, doc_body};
use reef_model::{
    Book, BookItem, Chapter, FlaggedTie, NOTE_TYPES, NoteLink, NoteSpec, NoteType, StaleLink,
    TieChange,
};
use std::collections::{BTreeMap, HashSet};

/// The title of the part that lists a plan's notes, after its registers
pub const PART: &str = "Notes";

/// A note as a book lists it: its keys and body, the scope it is kept in when that is wider
/// than the plan's own, and each linked path and tie that changed since it was written
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BookNote {
    /// The note
    pub note: NoteSpec,
    /// The wider scope it is kept in, `project` or `mine`, or `None` for the plan's own
    pub wider: Option<String>,
    /// Each repo path it links that changed or went since it was written, as the service judged
    /// them, which an exported book never has (C177)
    pub stale: Vec<StaleLink>,
    /// Each `code:` tie whose item changed, went or moved since it was written, as the service
    /// judged them, which an exported book never has (C188)
    pub flagged: Vec<FlaggedTie>,
}

impl BookNote {
    /// A note as a book lists it
    ///
    /// # Arguments
    ///
    /// * `note` - The note
    /// * `wider` - The wider scope it is kept in, or `None` for the plan's own
    pub fn new(note: NoteSpec, wider: Option<&str>) -> Self {
        BookNote {
            note,
            wider: wider.map(str::to_string),
            stale: Vec::new(),
            flagged: Vec::new(),
        }
    }
}

/// The comment a note's file names the wider scope it is kept in by, inside its frontmatter, as
/// `reef note get` prints it
pub const SCOPE_LINE: &str = "# scope:";

/// A note kept wider than its plan, as a book's file: its keys as frontmatter, a comment naming
/// the scope it is kept in opening them, then its body
///
/// An export writes a project's note that the plan's text links this way, so the book holds a
/// page for every note it links, says whose each is, and an import leaves out one still as its
/// project keeps it (C173).
///
/// # Arguments
///
/// * `note` - The note
/// * `scope` - The wider scope it is kept in, such as `project`
///
/// # Examples
///
/// ```
/// use reef_model::{NoteSpec, parse_note_file};
/// use reef_render::note_pages::{wider_file, wider_of};
///
/// let note = NoteSpec { name: "a-run".into(), note_type: "recipe".into(), body: "Run it.\n".into(), ..NoteSpec::default() };
/// let file = wider_file(&note, "project");
/// assert!(file.starts_with("---\n# scope: project\nname: a-run\n"));
/// assert_eq!(wider_of(&file), Some("project"));
/// assert_eq!(parse_note_file(&file).unwrap(), note);
/// assert_eq!(wider_of(&note.to_file()), None);
/// ```
pub fn wider_file(note: &NoteSpec, scope: &str) -> String {
    // the note as a file, the scope's comment opening its frontmatter
    let file = note.to_file();
    let keys = file.strip_prefix("---\n").unwrap_or(&file);
    format!("---\n{SCOPE_LINE} {scope}\n{keys}")
}

/// The wider scope a note's file names in its frontmatter's `# scope:` comment, or `None` for a
/// plan's own, which names none
///
/// # Arguments
///
/// * `text` - The note's file
pub fn wider_of(text: &str) -> Option<&str> {
    // the frontmatter's lines, up to its closing fence
    let keys = text.strip_prefix("---\n")?;
    keys.lines()
        .take_while(|line| line.trim_end() != "---")
        .find_map(|line| line.strip_prefix(SCOPE_LINE))
        .map(str::trim)
        .filter(|scope| !scope.is_empty())
}

/// A note's page, as markdown: its name as its heading, its type, scope, whether it is promoted
/// and whether it may be stale, each path and tie that changed since it was written, its
/// description, its body, and each link it names
///
/// A page is written at `notes/<name>.md`, while a note's body and links are written from the
/// root of the plan's docs, as its links are judged. So each relative link of its body, and each
/// page it links, is written from one folder up. A link to a node or a note names no file, and a
/// file of the repo is named as code, since a book holds no page for it.
///
/// # Arguments
///
/// * `note` - The note
/// * `wider` - The wider scope it is kept in, `project` or `mine`, or `None` for the plan's own
/// * `stale` - Each repo path it links that changed or went since it was written (C177)
/// * `flagged` - Each tie whose item changed, went or moved since it was written (C188)
///
/// # Examples
///
/// ```
/// use reef_model::{FlaggedTie, LinkChange, NoteSpec, NoteWritten, StaleLink, TieChange};
/// use reef_render::note_pages::page;
///
/// let note = NoteSpec {
///     name: "a-trap".into(),
///     note_type: "gotcha".into(),
///     description: "Never format the workspace".into(),
///     links: vec!["node:C12".into(), "design/app.md#rows".into(), "src/lib.rs".into()],
///     body: "See [the app](design/app.md).\n".into(),
///     ..NoteSpec::default()
/// };
/// let md = page(&note, Some("project"), &[], &[]);
/// assert!(md.starts_with("# a-trap\n\n"));
/// assert!(!md.contains("reef-note-stale"));
/// assert!(md.contains(r#"<span class="reef-note-type note-gotcha">gotcha</span>"#));
/// assert!(md.contains(r#"<span class="reef-note-scope">project</span>"#));
/// assert!(md.contains("> Never format the workspace\n"));
/// assert!(md.contains("See [the app](../design/app.md).\n"));
/// assert!(md.contains("- [`node:C12`](node:C12)\n"));
/// assert!(md.contains("- [`design/app.md#rows`](../design/app.md#rows)\n"));
/// assert!(md.contains("- `src/lib.rs`\n"));
/// // one whose linked path changed since it was written may be stale, and says which
/// let written = NoteSpec { written: Some(NoteWritten { commit: "0123456789".into(), ..NoteWritten::default() }), ..note };
/// let changed = StaleLink { path: "src/lib.rs".into(), change: LinkChange::Changed };
/// let md = page(&written, None, &[changed], &[]);
/// assert!(md.contains(r#"<span class="reef-note-stale">may be stale</span>"#));
/// assert!(md.contains(r#"<p class="reef-note-stale-paths">Since it was written at <code>0123456</code>: <code>src/lib.rs</code> changed.</p>"#));
/// // and one whose tied item moved says where it was found (C188)
/// let moved = FlaggedTie { link: "code:src/a.rs::f".into(), change: TieChange::Moved { to: "code:src/b.rs::f".into() } };
/// let md = page(&written, None, &[], &[moved]);
/// assert!(md.contains(r#"<span class="reef-note-stale">may be stale</span>"#));
/// assert!(md.contains(r#"<code>code:src/a.rs::f</code> moved to <code>code:src/b.rs::f</code>."#));
/// ```
pub fn page(
    note: &NoteSpec,
    wider: Option<&str>,
    stale: &[StaleLink],
    flagged: &[FlaggedTie],
) -> String {
    // its name heads it, so the book lists it by name
    let mut md = format!("# {}\n\n", note.name);
    // then its type, the scope it is kept in if wider, and whether it is promoted, as badges
    let kind = paths::escape(&note.note_type);
    let mut keys = format!("<span class=\"reef-note-type note-{kind}\">{kind}</span>");
    if let Some(wider) = wider {
        keys.push_str(&format!(
            " <span class=\"reef-note-scope\">{}</span>",
            paths::escape(wider)
        ));
    }
    if note.promote {
        keys.push_str(" <span class=\"reef-note-promote\">promote</span>");
    }
    if !stale.is_empty() || !flagged.is_empty() {
        keys.push_str(" <span class=\"reef-note-stale\">may be stale</span>");
    }
    md.push_str(&format!("<p class=\"reef-note-keys\">{keys}</p>\n\n"));
    // and each path and tie that changed since the commit it was written at, if any did (C177,
    // C188)
    if !stale.is_empty() || !flagged.is_empty() {
        md.push_str(&stale_paths(note, stale, flagged));
    }
    // its description leads, quoted, so its markdown is drawn as one line
    let description = note.description.trim();
    if !description.is_empty() {
        md.push_str(&format!("> {description}\n\n"));
    }
    // its body, its links written from one folder up
    let body = note.body.trim_end();
    if !body.is_empty() {
        md.push_str(&from_notes(body));
        md.push_str("\n\n");
    }
    // and each link it names, as the link it is
    if !note.links.is_empty() {
        md.push_str("## Links\n\n");
        for link in &note.links {
            md.push_str(&link_line(link));
        }
    }
    md
}

/// The paragraph saying which of a note's linked paths and ties changed or went since the commit
/// it was written at
///
/// # Arguments
///
/// * `note` - The note
/// * `stale` - Each path that changed or went
/// * `flagged` - Each tie whose item changed, went or moved
fn stale_paths(note: &NoteSpec, stale: &[StaleLink], flagged: &[FlaggedTie]) -> String {
    // the commit it was written at, as git shows it
    let since = match &note.written {
        Some(written) => format!(
            "Since it was written at <code>{}</code>: ",
            paths::escape(written.short())
        ),
        None => "Since it was written: ".to_string(),
    };
    // then each path and how it changed
    let mut changes: Vec<String> = stale
        .iter()
        .map(|link| format!("<code>{}</code> {}", paths::escape(&link.path), link.change))
        .collect();
    // and each tie, a moved one naming where its item was found
    changes.extend(flagged.iter().map(|tie| {
        let change = match &tie.change {
            TieChange::Moved { to } => format!("moved to <code>{}</code>", paths::escape(to)),
            change => change.to_string(),
        };
        format!("<code>{}</code> {change}", paths::escape(&tie.link))
    }));
    format!(
        "<p class=\"reef-note-stale-paths\">{since}{}.</p>\n\n",
        changes.join(", ")
    )
}

/// A note's markdown with each relative link written from the notes' folder rather than from
/// the root of the plan's docs, or as it is if a link can't be rewritten
///
/// # Arguments
///
/// * `md` - The markdown, written from the root of the plan's docs
fn from_notes(md: &str) -> String {
    // a link to a file of the docs, written from the root, is written from one folder up
    let map = |dest: &str| match paths::resolve("", dest) {
        Target::Internal { .. } if !dest.trim().starts_with('#') => {
            Some(format!("../{}", dest.trim()))
        }
        _ => None,
    };
    rewrite_links(md, &map).unwrap_or_else(|_| md.to_string())
}

/// One line of a note's page's list of links: a node or a note by its scheme, a page from one
/// folder up, an item of code by its name and file, and a file of the repo as code
///
/// # Arguments
///
/// * `link` - The link as the note writes it
fn link_line(link: &str) -> String {
    // the link as written, as its text
    let link = link.trim();
    match NoteLink::of(link) {
        NoteLink::Node { .. } | NoteLink::Note(_) => format!("- [`{link}`]({link})\n"),
        NoteLink::Page { .. } => format!("- [`{link}`](../{link})\n"),
        NoteLink::Code(code) => code_line(code),
        NoteLink::Path(_) => format!("- `{link}`\n"),
    }
}

/// One line of a note's page's list of links for an item of code it is tied to: the item, its
/// file and whether its body is watched, or the link as written where it doesn't read (C187)
///
/// # Arguments
///
/// * `link` - The `code:` link as the note writes it
fn code_line(link: &str) -> String {
    match reef_model::CodeLink::parse(link) {
        Ok(code) => {
            // the item, or the file's own module, then what the tie watches
            let item = match code.name.is_empty() {
                true => format!("the module of `{}`", code.path),
                false => format!("`{}` in `{}`", code.name, code.path),
            };
            let body = if code.body { ", its body watched" } else { "" };
            format!("- {item}{body}\n")
        }
        Err(_) => format!("- `{link}`\n"),
    }
}

/// A plan's docs with its notes' pages under them: `notes/<name>.md` reads as [`page`] draws the
/// note of that name, unless a doc lies at that path, which a plan's check refuses for its own
#[derive(Debug, Clone)]
pub struct WithNotes<S> {
    /// The plan's docs, read first
    docs: S,
    /// Each note's page, by its path
    pages: BTreeMap<String, String>,
}

impl<S: DocSource> WithNotes<S> {
    /// A plan's docs with its notes' pages under them
    ///
    /// # Arguments
    ///
    /// * `docs` - The plan's docs, such as its pages over its repo
    /// * `notes` - The notes the plan reads, the nearest of each name
    ///
    /// # Examples
    ///
    /// ```
    /// use reef_model::NoteSpec;
    /// use reef_render::note_pages::{BookNote, WithNotes};
    /// use reef_render::{DocSource, MemSource};
    ///
    /// let note = NoteSpec { name: "a-trap".into(), note_type: "gotcha".into(), ..NoteSpec::default() };
    /// let docs = WithNotes::new(MemSource::new(), &[BookNote::new(note, None)]);
    /// assert!(docs.read("notes/a-trap.md").unwrap().starts_with("# a-trap\n"));
    /// assert!(docs.read("notes/other.md").is_none());
    /// ```
    pub fn new(docs: S, notes: &[BookNote]) -> Self {
        // each note's page, drawn once
        let pages = notes
            .iter()
            .map(|book| {
                (
                    note_path(&book.note.name),
                    page(
                        &book.note,
                        book.wider.as_deref(),
                        &book.stale,
                        &book.flagged,
                    ),
                )
            })
            .collect();
        WithNotes { docs, pages }
    }
}

impl<S: DocSource> DocSource for WithNotes<S> {
    /// Read a doc from the plan's docs, else a note's page at its path
    ///
    /// # Arguments
    ///
    /// * `path` - The doc's path
    fn read(&self, path: &str) -> Option<String> {
        self.docs
            .read(path)
            .or_else(|| self.pages.get(path).cloned())
    }

    /// The headings of the doc at a path, else of the note's page there
    ///
    /// # Arguments
    ///
    /// * `path` - The doc's path
    fn headings(&self, path: &str) -> Option<Headings> {
        self.docs
            .headings(path)
            .or_else(|| self.pages.get(path).map(|text| headings_of(doc_body(text))))
    }

    /// Where the plan's docs look for a doc, or why they can't hold one there
    ///
    /// # Arguments
    ///
    /// * `path` - The doc's path
    fn place(&self, path: &str) -> Result<String, String> {
        self.docs.place(path)
    }

    /// The plan's docs' files and folders in a folder, the notes' pages never among them, so a
    /// book read from a folder never takes them for chapters of its own
    ///
    /// # Arguments
    ///
    /// * `dir` - The folder's path
    fn list(&self, dir: &str) -> Vec<Entry> {
        self.docs.list(dir)
    }
}

/// The notes of each type in a book's order: the types in the reference's order, then any other
/// as written, each type's notes by name
///
/// # Arguments
///
/// * `notes` - The notes
///
/// # Examples
///
/// ```
/// use reef_model::NoteSpec;
/// use reef_render::note_pages::{BookNote, by_type};
///
/// let note = |name: &str, kind: &str| {
///     BookNote::new(NoteSpec { name: name.into(), note_type: kind.into(), ..NoteSpec::default() }, None)
/// };
/// let notes = [note("b", "recipe"), note("c", "gotcha"), note("a", "recipe")];
/// let types: Vec<(String, Vec<&str>)> = by_type(&notes)
///     .into_iter()
///     .map(|(title, notes)| (title, notes.iter().map(|n| n.note.name.as_str()).collect()))
///     .collect();
/// assert_eq!(types, [("Gotchas".to_string(), vec!["c"]), ("Recipes".to_string(), vec!["a", "b"])]);
/// ```
pub fn by_type(notes: &[BookNote]) -> Vec<(String, Vec<&BookNote>)> {
    // each note under its type's place: a known type's in the reference's order, then the rest
    let mut types: BTreeMap<(usize, &str), Vec<&BookNote>> = BTreeMap::new();
    for book in notes {
        let kind = book.note.note_type.as_str();
        let place = NOTE_TYPES
            .iter()
            .position(|known| *known == kind)
            .unwrap_or(NOTE_TYPES.len());
        types.entry((place, kind)).or_default().push(book);
    }
    // each type titled by its notes' plural, or as written for one that names no type
    types
        .into_iter()
        .map(|((_, kind), mut notes)| {
            notes.sort_by(|a, b| a.note.name.cmp(&b.note.name));
            let title = NoteType::parse(kind)
                .map_or_else(|| kind.to_string(), |known| known.plural().to_string());
            (title, notes)
        })
        .collect()
}

/// Ends a plan's book with its notes: a part, then a section for each type its notes have, each
/// holding a chapter for each note of that type that the book doesn't list already, titled by
/// the doc at its path
///
/// Each section is numbered on from the book's last numbered chapter, and each note within it,
/// as mdbook numbers the chapters a summary lists after a part, or not at all in a book that
/// numbers none. A section has no page of its own, so the book draws it as a draft that folds its
/// notes.
///
/// # Arguments
///
/// * `book` - The plan's book, its registers listed already
/// * `notes` - The notes the plan reads, the nearest of each name
/// * `source` - The plan's docs, its notes' pages under them
///
/// # Examples
///
/// ```
/// use reef_model::{Book, BookItem, NoteSpec};
/// use reef_render::MemSource;
/// use reef_render::note_pages::{BookNote, WithNotes, append_part};
///
/// let note = NoteSpec { name: "a-trap".into(), note_type: "gotcha".into(), ..NoteSpec::default() };
/// let notes = [BookNote::new(note, None)];
/// let mut book = Book::default();
/// append_part(&mut book, &notes, &WithNotes::new(MemSource::new(), &notes));
/// assert!(matches!(&book.items[0], BookItem::Part { title } if title == "Notes"));
/// let titles: Vec<&str> = book.chapters().iter().map(|c| c.title.as_str()).collect();
/// assert_eq!(titles, ["Gotchas", "a-trap"]);
/// assert_eq!(book.chapters()[1].path.as_deref(), Some("notes/a-trap.md"));
/// ```
pub fn append_part<S: DocSource>(book: &mut Book, notes: &[BookNote], source: &S) {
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
    // a section for each type, holding each of its notes the book doesn't list yet
    let mut sections = Vec::new();
    for (title, of_type) in by_type(notes) {
        let unlisted: Vec<&BookNote> = of_type
            .into_iter()
            .filter(|book| !listed.contains(&note_path(&book.note.name)))
            .collect();
        if unlisted.is_empty() {
            continue;
        }
        // the section's number, which its notes' numbers start with
        let number = next.map(|number| vec![number]);
        if let Some(number) = next.as_mut() {
            *number += 1;
        }
        let items = unlisted
            .iter()
            .enumerate()
            .map(|(i, book)| {
                let mut chapter = chapter_of(source, &note_path(&book.note.name));
                if let Some(number) = &number {
                    chapter.number = [number.as_slice(), &[i as u32 + 1]].concat();
                }
                BookItem::Chapter(chapter)
            })
            .collect();
        sections.push(BookItem::Chapter(Chapter {
            title,
            number: number.unwrap_or_default(),
            items,
            ..Chapter::default()
        }));
    }
    // a part only if it holds a section
    if sections.is_empty() {
        return;
    }
    book.items.push(BookItem::Part {
        title: PART.to_string(),
    });
    book.items.extend(sections);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::MemSource;
    use crate::markdown::render_runs;
    use reef_model::Run;

    /// A note of a type, with a body and links
    ///
    /// # Arguments
    ///
    /// * `name` - Its name
    /// * `kind` - Its type
    fn note(name: &str, kind: &str) -> NoteSpec {
        NoteSpec {
            name: name.into(),
            note_type: kind.into(),
            description: format!("About {name}"),
            ..NoteSpec::default()
        }
    }

    /// A note's page draws its keys and body, and its links lead where the note means them to
    /// from the notes' folder: a node and a note by name, a page from one folder up
    #[test]
    fn a_notes_page_draws_its_keys_and_leads_its_links() {
        // a promoted note of the plan's own, linking a node, a note, a page and a file
        let mut trap = note("a-trap", "gotcha");
        trap.promote = true;
        trap.links = vec![
            "node:C12".into(),
            "note:b-run".into(),
            "design/app.md#rows".into(),
            "src/lib.rs".into(),
        ];
        trap.body = "Read [the app](design/app.md), [here](#links) and [b](note:b-run).\n".into();
        let md = page(&trap, None, &[], &[]);
        assert!(!md.contains("reef-note-scope"), "{md}");
        assert!(
            md.contains(r#"<span class="reef-note-promote">promote</span>"#),
            "{md}"
        );
        // rendered where its chapter is, each link leads where it means
        let html: String = render_runs(&md, &note_path("a-trap"))
            .into_iter()
            .filter_map(|run| match run {
                Run::Html { html } => Some(html),
                _ => None,
            })
            .collect();
        assert!(html.contains(r#"<h1 id="a-trap">"#), "{html}");
        assert!(html.contains("<blockquote>\n<p>About a-trap</p>"), "{html}");
        assert!(
            html.contains(r#"href="reef-root:/design/app.html""#),
            "{html}"
        );
        assert!(
            html.contains(r#"href="reef-root:/notes/a-trap.html#links""#),
            "{html}"
        );
        assert!(html.contains(r#"data-goto="C12""#), "{html}");
        assert!(html.contains(r#"data-note="b-run""#), "{html}");
        assert!(
            html.contains(r#"href="reef-root:/design/app.html#rows""#),
            "{html}"
        );
        assert!(html.contains("<code>src/lib.rs</code>"), "{html}");
    }

    /// The notes' pages read under the plan's docs, a doc at a note's path read first, and are
    /// never listed in a folder
    #[test]
    fn with_notes_reads_under_the_docs_and_lists_nothing() {
        // a doc at one note's path, and another note with none
        let docs = MemSource::new().with("notes/kept.md", "# Not a note\n");
        let notes = [
            BookNote::new(note("kept", "recipe"), None),
            BookNote::new(note("other", "recipe"), Some("mine")),
        ];
        let source = WithNotes::new(docs, &notes);
        assert_eq!(
            source.read("notes/kept.md").as_deref(),
            Some("# Not a note\n")
        );
        let other = source.read("notes/other.md").unwrap();
        assert!(
            other.contains(r#"<span class="reef-note-scope">mine</span>"#),
            "{other}"
        );
        assert_eq!(source.headings("notes/other.md").unwrap()[0].0, "other");
        let listed: Vec<String> = source
            .list("notes")
            .into_iter()
            .map(|entry| entry.name)
            .collect();
        assert_eq!(listed, ["kept.md"]);
    }

    /// The Notes part follows the book's numbering, a section a type in the reference's order
    /// and its notes by name, leaving out a note the book lists already
    #[test]
    fn the_notes_part_numbers_on_and_leaves_out_what_is_listed() {
        // a book of two numbered chapters, the second a note's page listed by its summary
        let listed = Chapter {
            title: "Listed".into(),
            path: Some("notes/listed.md".into()),
            number: vec![2],
            ..Chapter::default()
        };
        let first = Chapter {
            title: "First".into(),
            path: Some("first.md".into()),
            number: vec![1],
            ..Chapter::default()
        };
        let mut book = Book {
            items: vec![BookItem::Chapter(first), BookItem::Chapter(listed)],
            ..Book::default()
        };
        let notes = [
            BookNote::new(note("z-run", "recipe"), None),
            BookNote::new(note("listed", "finding"), None),
            BookNote::new(note("a-run", "recipe"), Some("project")),
            BookNote::new(note("trap", "gotcha"), Some("mine")),
        ];
        append_part(&mut book, &notes, &WithNotes::new(MemSource::new(), &notes));
        // the part, then Gotchas and Recipes numbered on from the book's last, Findings left out
        assert!(matches!(&book.items[2], BookItem::Part { title } if title == "Notes"));
        let numbered: Vec<(String, String)> = book.chapters()[2..]
            .iter()
            .map(|chapter| (chapter.shown_number(), chapter.title.clone()))
            .collect();
        let expected = [
            ("3.", "Gotchas"),
            ("3.1.", "trap"),
            ("4.", "Recipes"),
            ("4.1.", "a-run"),
            ("4.2.", "z-run"),
        ];
        let expected: Vec<(String, String)> = expected
            .iter()
            .map(|(number, title)| (number.to_string(), title.to_string()))
            .collect();
        assert_eq!(numbered, expected);
        // a section has no page of its own, while each note has its page
        assert_eq!(book.chapters()[2].path, None);
        assert_eq!(book.chapters()[3].path.as_deref(), Some("notes/trap.md"));
        // and a book with no notes gains no part
        let mut empty = Book::default();
        append_part(&mut empty, &[], &MemSource::new());
        assert!(empty.items.is_empty());
    }
}
