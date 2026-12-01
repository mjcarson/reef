//! Checking a plan's notes against the plan (C167)
//!
//! A note is judged against the plan it is kept in: its type must be one of a note's, its
//! description one line, its name its own, and each of its links must lead somewhere. A link to
//! a node must name one of the plan's, one to a note one of its notes, and one to a page a page
//! and a heading of it, as a node's doc link must. A link to a file of the repo is never judged,
//! since a note may outlive the file it names. A page's links to notes are judged here too, and
//! a page at the path a note is exported to is a problem, since both would be written there.

use crate::docs::Renderer;
use crate::links::note_links;
use crate::source::{DocSource, doc_body};
use reef_model::{Diagnostic, Graph, NOTE_TYPES, NoteLink, NoteSpec, NoteType, check_note_name};
use std::collections::BTreeSet;

/// The folder a book keeps its notes in, under its `src`, each at `<name>.md`
pub const NOTES_DIR: &str = "notes";

/// The path a note is exported to, under its book's `src`
///
/// # Arguments
///
/// * `name` - The note's name
///
/// # Examples
///
/// ```
/// use reef_render::notes::note_path;
///
/// assert_eq!(note_path("rustfmt-scope"), "notes/rustfmt-scope.md");
/// ```
pub fn note_path(name: &str) -> String {
    format!("{NOTES_DIR}/{name}.md")
}

/// The problem of a link naming a note the plan doesn't have
///
/// # Arguments
///
/// * `name` - The note's name, as the link writes it
pub fn unknown_note(name: &str) -> String {
    format!("the link `note:{name}` names `{name}`, which is not a note")
}

/// The problems of a plan's notes, and of its pages' links to notes: each note's in name order,
/// then each page's in path order
///
/// # Arguments
///
/// * `renderer` - Reads the pages and docs a note links, as a node's doc links are read
/// * `graph` - The plan's nodes, built
/// * `notes` - The plan's notes
/// * `pages` - The plan's pages, each by its path, whose links to notes are judged
///
/// # Examples
///
/// ```
/// use reef_model::{Graph, Node, NoteSpec};
/// use reef_render::notes::note_problems;
/// use reef_render::{MemSource, Renderer, Sections};
///
/// let (graph, _) = Graph::build(vec![Node { id: "C1".into(), ..Node::default() }]);
/// let note = NoteSpec {
///     name: "a-trap".into(),
///     note_type: "gotcha".into(),
///     description: "A trap".into(),
///     links: vec!["node:C1".into(), "node:C9".into()],
///     ..NoteSpec::default()
/// };
/// let renderer = Renderer::new(MemSource::new(), Sections::default());
/// let problems = note_problems(&renderer, &graph, &[note], []);
/// assert_eq!(problems.len(), 1);
/// assert_eq!(problems[0].to_string(), "note `a-trap`: the link `node:C9` names `C9`, which is not a node");
/// ```
pub fn note_problems<'a, S, I>(
    renderer: &Renderer<S>,
    graph: &Graph,
    notes: &[NoteSpec],
    pages: I,
) -> Vec<Diagnostic>
where
    S: DocSource,
    I: IntoIterator<Item = (&'a str, &'a str)>,
{
    // the notes in name order, so the problems are said in the same order each time
    let mut sorted: Vec<&NoteSpec> = notes.iter().collect();
    sorted.sort_by(|a, b| a.name.cmp(&b.name));
    let names: BTreeSet<&str> = notes.iter().map(|note| note.name.as_str()).collect();
    // and the pages in path order, the same way
    let mut pages: Vec<(&str, &str)> = pages.into_iter().collect();
    pages.sort_unstable_by_key(|(path, _)| *path);
    let paths: BTreeSet<&str> = pages.iter().map(|(path, _)| *path).collect();
    let mut diags = Vec::new();
    let mut seen = BTreeSet::new();
    for note in sorted {
        // each problem is said as the note's, which holds still across writes
        let mut said = |message: String| {
            diags.push(Diagnostic {
                source: format!("note `{}`", note.name),
                line: None,
                message,
            })
        };
        // a name that can be a path's segment, and is no other note's
        if let Err(error) = check_note_name(&note.name) {
            said(error.to_string());
        }
        if !seen.insert(note.name.as_str()) {
            said("its name is taken by another note of the plan".to_string());
        }
        // a type that is one of a note's
        if NoteType::parse(&note.note_type).is_none() {
            said(format!(
                "its type `{}` is not one of {}",
                note.note_type,
                NOTE_TYPES.join(", ")
            ));
        }
        // a description of one line
        let description = note.description.trim();
        if description.is_empty() {
            said("it has no description, the one line its listing shows".to_string());
        } else if description.contains('\n') {
            said("its description runs past one line, the most its listing shows".to_string());
        }
        // each link leading somewhere
        for link in &note.links {
            if let Some(message) = link_problem(renderer, graph, &names, link) {
                said(message);
            }
        }
        // and no page where it is exported
        let exported = note_path(&note.name);
        if paths.contains(exported.as_str()) {
            said(format!(
                "the page `{exported}` is where it is exported, so one of them must move"
            ));
        }
    }
    // each page's links to notes, against the notes the plan has
    for (path, text) in pages {
        for name in note_links(doc_body(text)) {
            if !names.contains(name.as_str()) {
                diags.push(Diagnostic {
                    source: format!("page `{path}`"),
                    line: None,
                    message: unknown_note(&name),
                });
            }
        }
    }
    diags
}

/// The problem of one of a note's links, if it leads nowhere
///
/// # Arguments
///
/// * `renderer` - Reads the pages and docs the link may name
/// * `graph` - The plan's nodes, built
/// * `names` - The name of each of the plan's notes
/// * `link` - The link as the note writes it
fn link_problem<S: DocSource>(
    renderer: &Renderer<S>,
    graph: &Graph,
    names: &BTreeSet<&str>,
    link: &str,
) -> Option<String> {
    match NoteLink::of(link) {
        // a node must be one of the plan's
        NoteLink::Node { id, .. } => graph.index_of(id).is_none().then(|| {
            format!(
                "the link `{}` names `{id}`, which is not a node",
                link.trim()
            )
        }),
        // a note one of its notes
        NoteLink::Note(name) => (!names.contains(name)).then(|| unknown_note(name)),
        // a page a doc the plan reads, and the heading it names one of the doc's, as a node's
        // doc link must be
        NoteLink::Page { .. } => renderer.doc_link("", link.trim()).err(),
        // while a file of the repo is never judged
        NoteLink::Path(_) => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{MemSource, Sections};
    use reef_model::Node;

    /// A note of a type, linking what it is given
    ///
    /// # Arguments
    ///
    /// * `name` - The note's name
    /// * `links` - What it links
    fn note(name: &str, links: &[&str]) -> NoteSpec {
        NoteSpec {
            name: name.to_string(),
            note_type: "finding".to_string(),
            description: "What it found".to_string(),
            links: links.iter().map(|link| link.to_string()).collect(),
            ..NoteSpec::default()
        }
    }

    /// Each problem of a plan's notes, said as check says it
    ///
    /// # Arguments
    ///
    /// * `notes` - The plan's notes
    /// * `pages` - The plan's pages, by path
    fn problems(notes: &[NoteSpec], pages: &[(&str, &str)]) -> Vec<String> {
        // a plan of one node, with a page of one heading
        let (graph, _) = Graph::build(vec![Node {
            id: "C1".into(),
            ..Node::default()
        }]);
        let mut docs = MemSource::new().with("design.md", "# Design\n\n## Rows\n\nOne a note.\n");
        for (path, text) in pages {
            docs = docs.with(*path, *text);
        }
        let renderer = Renderer::new(docs, Sections::default());
        let mut all: Vec<(&str, &str)> =
            vec![("design.md", "# Design\n\n## Rows\n\nOne a note.\n")];
        all.extend(pages.iter().copied());
        note_problems(&renderer, &graph, notes, all)
            .into_iter()
            .map(|problem| problem.to_string())
            .collect()
    }

    #[test]
    fn a_note_linking_what_the_plan_has_has_no_problem() {
        // a note linking a node, a page, a heading of it, another note and a file of the repo
        let linked = note(
            "linked",
            &[
                "node:C1",
                "design.md",
                "design.md#rows",
                "note:other",
                "src/gone.rs",
            ],
        );
        assert_eq!(
            problems(&[linked, note("other", &[])], &[]),
            Vec::<String>::new()
        );
    }

    #[test]
    fn each_problem_of_a_note_is_its_own() {
        // an unknown type
        let mut typed = note("typed", &[]);
        typed.note_type = "tip".to_string();
        // a description left out, and one of two lines
        let mut blank = note("blank", &[]);
        blank.description = " ".to_string();
        let mut long = note("long", &[]);
        long.description = "One\nTwo".to_string();
        // a link to a missing node, page, heading and note
        let missing = note(
            "missing",
            &["node:C9", "gone.md", "design.md#cols", "note:nobody"],
        );
        // a name taken twice, and one that isn't kebab-case
        let (first, again) = (note("twice", &[]), note("twice", &[]));
        let shouted = note("Shouted", &[]);
        assert_eq!(
            problems(&[typed, blank, long, missing, first, again, shouted], &[]),
            [
                "note `Shouted`: note name `Shouted` is not kebab-case: 1 to 64 lowercase ASCII letters, digits and single `-`s, starting and ending with a letter or digit",
                "note `blank`: it has no description, the one line its listing shows",
                "note `long`: its description runs past one line, the most its listing shows",
                "note `missing`: the link `node:C9` names `C9`, which is not a node",
                "note `missing`: doc `gone.md` not found (looked for src/gone.md)",
                "note `missing`: doc `design.md#cols`: src/design.md has no heading with the id `cols`",
                "note `missing`: the link `note:nobody` names `nobody`, which is not a note",
                "note `twice`: its name is taken by another note of the plan",
                "note `typed`: its type `tip` is not one of gotcha, recipe, finding, decision, reference, feedback",
            ]
        );
    }

    #[test]
    fn pages_link_notes_the_plan_has_and_leave_their_paths_free() {
        // a page linking a note there is and one there isn't
        let pages = [
            (
                "design/app.md",
                "See [it](note:kept) and [gone](note:gone).\n",
            ),
            ("notes/kept.md", "# Not a note\n"),
        ];
        assert_eq!(
            problems(&[note("kept", &[])], &pages),
            [
                "note `kept`: the page `notes/kept.md` is where it is exported, so one of them must move",
                "page `design/app.md`: the link `note:gone` names `gone`, which is not a note",
            ]
        );
    }
}
