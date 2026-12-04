//! A book's notes as mdbook draws them: each note's file a page of its own, listed under a Notes
//! part after the summary's chapters, and each `note:` link leading to its page (C173)
//!
//! A note's file is its keys as frontmatter, which mdbook would show as text, so its chapter is
//! drawn from its keys by [`note_pages::page`], as the app draws it. mdbook writes a page only for
//! a chapter its book lists, so each note the summary doesn't list is added under the Notes part,
//! a draft section for each type, numbered on from the summary's last chapter.

use mdbook_preprocessor::book::{Book, BookItem, Chapter, SectionNumber};
use reef_model::Graph;
use reef_render::links::rewrite_links;
use reef_render::markdown::note_name;
use reef_render::note_pages::{self, BookNote, by_type};
use reef_render::notes::{NOTES_DIR, note_path};
use reef_render::paths;
use std::collections::{BTreeMap, HashSet};
use std::path::Path;

/// A book's notes, each by its name, with the scope its file names
#[derive(Debug, Clone, Default)]
pub struct Notes {
    /// Each note, by its name
    by_name: BTreeMap<String, BookNote>,
}

impl Notes {
    /// The notes a book's `src` holds, each read from its file under `notes/`, with the wider
    /// scope its file names, if it names one
    ///
    /// A file that doesn't read as a note is left to the pages, as `reef import` leaves it.
    ///
    /// # Arguments
    ///
    /// * `src` - The book's `src`
    pub fn read(src: &Path) -> Notes {
        // each note that reads, its scope from its file's comment
        let (notes, _) = reef_render::book::book_notes(src);
        let by_name = notes
            .into_iter()
            .map(|note| {
                let text =
                    std::fs::read_to_string(src.join(note_path(&note.name))).unwrap_or_default();
                let wider = note_pages::wider_of(&text).map(str::to_string);
                (note.name.clone(), BookNote::new(note, wider.as_deref()))
            })
            .collect();
        Notes { by_name }
    }

    /// The note whose file a chapter's source is, if it is one of the book's notes
    ///
    /// # Arguments
    ///
    /// * `source` - The chapter's source, from the book's `src`
    pub fn at(&self, source: &str) -> Option<&BookNote> {
        // a markdown file right in the notes' folder, named for a note
        let file = source.strip_prefix(NOTES_DIR)?.strip_prefix('/')?;
        let name = file
            .strip_suffix(".md")
            .filter(|name| !name.contains('/'))?;
        self.by_name.get(name)
    }

    /// A note's page as the book draws it: its keys and body, a `note:` link leading to its
    /// note's page and a `node:` link to its node's chapter, from the note's own page
    ///
    /// # Arguments
    ///
    /// * `note` - The note
    /// * `graph` - The book's plan, whose nodes' chapters a link to a node leads to
    /// * `chapters` - The book's chapter files, which have pages of their own
    pub fn page(&self, note: &BookNote, graph: &Graph, chapters: &HashSet<String>) -> String {
        // drawn as the app draws it, then its links led from its page
        let md = note_pages::page(
            &note.note,
            note.wider.as_deref(),
            &note.stale,
            &note.flagged,
        );
        self.linked(&md, &note_path(&note.note.name), Some((graph, chapters)))
    }

    /// Markdown with each `note:` link naming one of the book's notes leading to its page from
    /// where the markdown's page is, and, given the plan, each `node:` link leading to the
    /// chapter its node is written in
    ///
    /// A link naming a note or a node the book has no page for is left as written, as is any
    /// link at all if the markdown can't be rewritten.
    ///
    /// # Arguments
    ///
    /// * `md` - The markdown
    /// * `page` - The markdown's page, from the book's `src`
    /// * `nodes` - The book's plan and its chapter files, to lead links to nodes too
    pub fn linked(
        &self,
        md: &str,
        page: &str,
        nodes: Option<(&Graph, &HashSet<String>)>,
    ) -> String {
        // markdown that names neither scheme it would lead is left as it is
        let leads_nodes = nodes.is_some() && md.contains(paths::NODE_SCHEME);
        if !md.contains(reef_model::NOTE_SCHEME) && !leads_nodes {
            return md.to_string();
        }
        // the page's way back to the book's root, which each link leads from
        let prefix = paths::prefix_for(page);
        let map = |dest: &str| -> Option<String> {
            // a note the book has, at its page
            if let Some(name) = note_name(dest) {
                if !self.by_name.contains_key(name) {
                    return None;
                }
                let anchor = dest
                    .split_once('#')
                    .map(|(_, anchor)| format!("#{anchor}"))
                    .unwrap_or_default();
                return Some(format!("{prefix}{}{anchor}", note_path(name)));
            }
            // or a node, at the chapter it is written in
            let (graph, chapters) = nodes?;
            let (id, anchor) = paths::node_link(dest)?;
            let file = graph
                .node(graph.index_of(id)?)
                .origin
                .file()
                .filter(|file| chapters.contains(*file))?;
            Some(match anchor {
                Some(anchor) => format!("{prefix}{file}#{anchor}"),
                None => format!("{prefix}{file}"),
            })
        };
        rewrite_links(md, &map).unwrap_or_else(|_| md.to_string())
    }

    /// Ends a book with its notes the summary doesn't list: a part, then a draft section for
    /// each type, each holding a page for each of its notes, numbered on from the book's last
    /// numbered chapter as mdbook numbers a part's chapters
    ///
    /// # Arguments
    ///
    /// * `book` - The book, as the summary lists it
    /// * `graph` - The book's plan, whose nodes' chapters a note's links lead to
    /// * `chapters` - The book's chapter files, which have pages of their own
    pub fn append_part(&self, book: &mut Book, graph: &Graph, chapters: &HashSet<String>) {
        // the notes the summary doesn't list, which have no page yet
        let unlisted: Vec<BookNote> = self
            .by_name
            .values()
            .filter(|note| !chapters.contains(&note_path(&note.note.name)))
            .cloned()
            .collect();
        if unlisted.is_empty() {
            return;
        }
        // where the numbering stands, if the book numbers its chapters
        let mut next = book
            .items
            .iter()
            .filter_map(|item| match item {
                BookItem::Chapter(chapter) => chapter
                    .number
                    .as_ref()
                    .and_then(|number| number.first().copied()),
                _ => None,
            })
            .max()
            .map(|last| last + 1);
        // the part, then a section a type, each note's page under it
        book.push_item(BookItem::PartTitle(note_pages::PART.to_string()));
        for (title, notes) in by_type(&unlisted) {
            let mut section = Chapter::new_draft(&title, Vec::new());
            section.number = next.map(|number| SectionNumber::new(vec![number]));
            for (i, note) in notes.into_iter().enumerate() {
                let path = note_path(&note.note.name);
                let mut chapter = Chapter::new(
                    &note.note.name,
                    self.page(note, graph, chapters),
                    &path,
                    vec![title.clone()],
                );
                chapter.number = next.map(|number| SectionNumber::new(vec![number, i as u32 + 1]));
                section.sub_items.push(BookItem::Chapter(chapter));
            }
            if let Some(number) = next.as_mut() {
                *number += 1;
            }
            book.push_item(section);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use reef_model::{Node, Origin};

    /// A book's `src` with a node file and two notes, one of them its project's
    ///
    /// # Arguments
    ///
    /// * `dir` - Where to write it
    fn book(dir: &Path) -> std::path::PathBuf {
        // a node file, and the notes beside it
        let src = dir.join("src");
        std::fs::create_dir_all(src.join("notes")).unwrap();
        std::fs::write(src.join("c1.md"), "---\nid: C1\n---\n# C1\n").unwrap();
        let own = reef_model::NoteSpec {
            name: "a-trap".into(),
            note_type: "gotcha".into(),
            description: "A trap".into(),
            links: vec!["node:C1".into(), "note:b-run".into()],
            body: "See [the run](note:b-run) and [C1](node:C1#why).\n".into(),
            ..reef_model::NoteSpec::default()
        };
        let run = reef_model::NoteSpec {
            name: "b-run".into(),
            note_type: "recipe".into(),
            description: "How to run it".into(),
            ..reef_model::NoteSpec::default()
        };
        std::fs::write(src.join("notes/a-trap.md"), own.to_file()).unwrap();
        std::fs::write(
            src.join("notes/b-run.md"),
            note_pages::wider_file(&run, "project"),
        )
        .unwrap();
        src
    }

    /// A section of the Notes part as a test reads it: its title, its number, and each note's
    /// title, number and path
    type Section = (String, String, Vec<(String, String, String)>);

    /// A built plan of one node, written in `c1.md`
    fn graph() -> Graph {
        // C1, at its file
        let node = Node {
            id: "C1".into(),
            origin: Origin::File {
                source: "c1.md".into(),
                line: 1,
            },
            ..Node::default()
        };
        Graph::build(vec![node]).0
    }

    /// A fresh directory of a test's own, under the system's temporary directory
    ///
    /// # Arguments
    ///
    /// * `name` - The test's name
    fn fresh(name: &str) -> std::path::PathBuf {
        // gone first, if a run before left it
        let dir = std::env::temp_dir().join(format!("reef-notes-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    /// The notes a book holds are read with the scope their files name, a chapter's source finds
    /// its note, and each `note:` link leads to the note's page from wherever it is written
    #[test]
    fn notes_are_read_and_their_links_lead_to_their_pages() {
        let dir = fresh("read");
        let notes = Notes::read(&book(&dir));
        assert_eq!(
            notes.at("notes/b-run.md").unwrap().wider.as_deref(),
            Some("project")
        );
        assert_eq!(notes.at("notes/a-trap.md").unwrap().wider, None);
        assert!(notes.at("notes/missing.md").is_none());
        assert!(notes.at("c1.md").is_none());
        // a link to a note leads from the page it is written in, one to a missing note stays
        let md = "See [b](note:b-run#how), [x](note:missing) and <note:b-run>.\n";
        assert_eq!(
            notes.linked(md, "design/deep/page.md", None),
            "See [b](../../notes/b-run.md#how), [x](note:missing) and <note:b-run>.\n"
        );
        // a node's link is led only where the plan is given
        assert_eq!(
            notes.linked("[C1](node:C1)\n", "page.md", None),
            "[C1](node:C1)\n"
        );
    }

    /// A note's page is drawn from its keys, its links leading to the other note's page and to
    /// its node's chapter, and the notes the summary doesn't list end the book under a part, a
    /// numbered section a type
    #[test]
    fn the_notes_end_the_book_each_on_a_page() {
        let dir = fresh("part");
        let notes = Notes::read(&book(&dir));
        let graph = graph();
        let chapters: HashSet<String> = ["c1.md".to_string()].into();
        // a book of one numbered chapter
        let mut listed = Book::new();
        let mut first = Chapter::new("C1", "# C1\n".to_string(), "c1.md", Vec::new());
        first.number = Some(SectionNumber::new(vec![1]));
        listed.push_item(first);
        notes.append_part(&mut listed, &graph, &chapters);
        // the part, then Gotchas and Recipes, each numbered on, each note's page under it
        assert_eq!(listed.items[1], BookItem::PartTitle("Notes".to_string()));
        let sections: Vec<Section> = listed.items[2..]
            .iter()
            .map(|item| match item {
                BookItem::Chapter(section) => (
                    section.name.clone(),
                    section
                        .number
                        .as_ref()
                        .map(ToString::to_string)
                        .unwrap_or_default(),
                    section
                        .sub_items
                        .iter()
                        .map(|item| match item {
                            BookItem::Chapter(note) => (
                                note.name.clone(),
                                note.number
                                    .as_ref()
                                    .map(ToString::to_string)
                                    .unwrap_or_default(),
                                note.path.as_ref().unwrap().to_string_lossy().to_string(),
                            ),
                            other => panic!("not a note's chapter: {other:?}"),
                        })
                        .collect(),
                ),
                other => panic!("not a section: {other:?}"),
            })
            .collect();
        let owned = |a: &str, b: &str, c: &str| (a.to_string(), b.to_string(), c.to_string());
        assert_eq!(
            sections,
            [
                (
                    "Gotchas".to_string(),
                    "2.".to_string(),
                    vec![owned("a-trap", "2.1.", "notes/a-trap.md")]
                ),
                (
                    "Recipes".to_string(),
                    "3.".to_string(),
                    vec![owned("b-run", "3.1.", "notes/b-run.md")]
                ),
            ]
        );
        // the trap's page names its type and links the run's page and its node's chapter
        let BookItem::Chapter(gotchas) = &listed.items[2] else {
            panic!()
        };
        let BookItem::Chapter(trap) = &gotchas.sub_items[0] else {
            panic!()
        };
        assert!(trap.content.starts_with("# a-trap\n"), "{}", trap.content);
        assert!(
            trap.content.contains("[the run](../notes/b-run.md)"),
            "{}",
            trap.content
        );
        assert!(
            trap.content.contains("[C1](../c1.md#why)"),
            "{}",
            trap.content
        );
        assert!(
            trap.content.contains("- [`note:b-run`](../notes/b-run.md)"),
            "{}",
            trap.content
        );
        // and the run's says it is the project's
        let BookItem::Chapter(recipes) = &listed.items[3] else {
            panic!()
        };
        let BookItem::Chapter(run) = &recipes.sub_items[0] else {
            panic!()
        };
        assert!(
            run.content
                .contains(r#"<span class="reef-note-scope">project</span>"#),
            "{}",
            run.content
        );
        // a book that lists every note already gains no part
        let mut whole = Book::new();
        let all: HashSet<String> = ["c1.md", "notes/a-trap.md", "notes/b-run.md"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        notes.append_part(&mut whole, &graph, &all);
        assert!(whole.items.is_empty());
    }
}
