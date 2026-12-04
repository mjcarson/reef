//! Checking notes: a plan's against the plan, and a project's or a user's within their scope
//! (C167, C168)
//!
//! A note is judged against the plan it is kept in: its type must be one of a note's, its
//! description one line, its name its own, and each of its links must lead somewhere. A link to
//! a node must name one of the plan's, one to a note one of its notes or its project's, and one
//! to a page a page and a heading of it, as a node's doc link must. A link to a file of the repo
//! is never judged, since a note may outlive the file it names. A page's links to notes are
//! judged here too, and a page at the path a note is exported to is a problem, since both would
//! be written there.
//!
//! A note kept wider than one plan, its project's or a user's own, outlives every plan, so only
//! its links to notes are judged, and only against the notes of its own scope. Its links to
//! nodes and pages are kept as they are written, as a link to a file of the repo is.
//!
//! A project's own pages, which every plan of it reads, outlive every plan in the same way, so
//! only their links to notes are judged, against the project's notes, and a page names no
//! attachment (C169).

use crate::docs::Renderer;
use crate::links::{attachment_links, code_links, note_links};
use crate::source::{DocSource, doc_body};
use reef_model::{
    CodeLink, Diagnostic, Graph, NOTE_TYPES, NoteLink, NoteSpec, NoteType, check_note_name,
};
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
/// A link to a note may name one of the plan's or one of `wider`, its project's notes, which
/// every plan of the project reads. A plan's note of the same name as one of its project's hides
/// it, so a name in both is no problem.
///
/// # Arguments
///
/// * `renderer` - Reads the pages and docs a note links, as a node's doc links are read
/// * `graph` - The plan's nodes, built
/// * `notes` - The plan's notes
/// * `wider` - The name of each of its project's notes, which a link may name too
/// * `pages` - The plan's pages, each by its path, whose links to notes are judged
///
/// # Examples
///
/// ```
/// use reef_model::{Graph, Node, NoteSpec};
/// use reef_render::notes::note_problems;
/// use reef_render::{MemSource, Renderer, Sections};
/// use std::collections::BTreeSet;
///
/// let (graph, _) = Graph::build(vec![Node { id: "C1".into(), ..Node::default() }]);
/// let note = NoteSpec {
///     name: "a-trap".into(),
///     note_type: "gotcha".into(),
///     description: "A trap".into(),
///     links: vec!["node:C1".into(), "node:C9".into(), "note:project-wide".into()],
///     ..NoteSpec::default()
/// };
/// let renderer = Renderer::new(MemSource::new(), Sections::default());
/// let wider = BTreeSet::from(["project-wide".to_string()]);
/// let problems = note_problems(&renderer, &graph, &[note], &wider, []);
/// assert_eq!(problems.len(), 1);
/// assert_eq!(problems[0].to_string(), "note `a-trap`: the link `node:C9` names `C9`, which is not a node");
/// ```
pub fn note_problems<'a, S, I>(
    renderer: &Renderer<S>,
    graph: &Graph,
    notes: &[NoteSpec],
    wider: &BTreeSet<String>,
    pages: I,
) -> Vec<Diagnostic>
where
    S: DocSource,
    I: IntoIterator<Item = (&'a str, &'a str)>,
{
    // the notes a link may name: the plan's own, then its project's
    let mut names: BTreeSet<&str> = notes.iter().map(|note| note.name.as_str()).collect();
    names.extend(wider.iter().map(String::as_str));
    // and the pages in path order, so the problems are said in the same order each time
    let mut pages: Vec<(&str, &str)> = pages.into_iter().collect();
    pages.sort_unstable_by_key(|(path, _)| *path);
    let paths: BTreeSet<&str> = pages.iter().map(|(path, _)| *path).collect();
    // each note's own problems, then its links' and where it is exported
    let mut diags = each_note(notes, "the plan", |note, said| {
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
    });
    // each page's links to notes, against the notes the plan reads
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

/// The problems of the notes of a scope wider than one plan, a project's or a user's own, each
/// note's in name order (C168)
///
/// Each note is judged as a plan's is, but for its links: only its links to notes are judged,
/// each of which must name another note of the same scope. Its links to nodes and pages are
/// kept as written, since the note outlives every plan whose nodes and pages they might name.
///
/// # Arguments
///
/// * `notes` - Every note of the scope
/// * `kept` - Whose the notes are, as a problem says it, such as `the project`
///
/// # Examples
///
/// ```
/// use reef_model::NoteSpec;
/// use reef_render::notes::scope_note_problems;
///
/// let note = NoteSpec {
///     name: "a-trap".into(),
///     note_type: "gotcha".into(),
///     description: "A trap".into(),
///     links: vec!["node:C9".into(), "note:gone".into()],
///     ..NoteSpec::default()
/// };
/// let problems = scope_note_problems(&[note], "the project");
/// assert_eq!(problems.len(), 1);
/// assert_eq!(
///     problems[0].to_string(),
///     "note `a-trap`: the link `note:gone` names `gone`, which is not a note of the project"
/// );
/// ```
pub fn scope_note_problems(notes: &[NoteSpec], kept: &str) -> Vec<Diagnostic> {
    // the notes a link may name: those of the same scope alone
    let names: BTreeSet<&str> = notes.iter().map(|note| note.name.as_str()).collect();
    each_note(notes, kept, |note, said| {
        // each link to a note naming one kept beside it, each to an item of code that reads
        // (C187), and every other link left as written
        for link in &note.links {
            match NoteLink::of(link) {
                NoteLink::Note(name) if !names.contains(name) => said(format!(
                    "the link `note:{name}` names `{name}`, which is not a note of {kept}"
                )),
                NoteLink::Code(code) => {
                    if let Err(error) = CodeLink::parse(code) {
                        said(error.to_string());
                    }
                }
                _ => {}
            }
        }
    })
}

/// The problems of a project's own pages, each page's in path order (C169)
///
/// A project's page outlives every plan, as a project's note does, so only its links to notes
/// are judged, each against the project's notes, and its links to nodes and pages are kept as
/// written. A page names no attachment, which only a node's own text can.
///
/// # Arguments
///
/// * `pages` - The project's pages, each by its path, with its markdown as written
/// * `notes` - The name of each of the project's notes
///
/// # Examples
///
/// ```
/// use reef_render::notes::project_page_problems;
/// use std::collections::BTreeSet;
///
/// let notes = BTreeSet::from(["a-trap".to_string()]);
/// let pages = [("design/k.md", "[t](note:a-trap), [n](node:C9) and [g](note:gone).\n")];
/// let problems = project_page_problems(pages, &notes);
/// assert_eq!(problems.len(), 1);
/// assert_eq!(
///     problems[0].to_string(),
///     "page `design/k.md`: the link `note:gone` names `gone`, which is not a note of the project"
/// );
/// ```
pub fn project_page_problems<'a, I>(pages: I, notes: &BTreeSet<String>) -> Vec<Diagnostic>
where
    I: IntoIterator<Item = (&'a str, &'a str)>,
{
    // the pages in path order, so the problems are said in the same order each time
    let mut pages: Vec<(&str, &str)> = pages.into_iter().collect();
    pages.sort_unstable_by_key(|(path, _)| *path);
    let mut diags = Vec::new();
    for (path, text) in pages {
        // each problem is said as the page's, which holds still across writes
        let mut said = |message: String| {
            diags.push(Diagnostic {
                source: format!("page `{path}`"),
                line: None,
                message,
            });
        };
        // each link to a note naming one of the project's
        for name in note_links(doc_body(text)) {
            if !notes.contains(&name) {
                said(format!(
                    "the link `note:{name}` names `{name}`, which is not a note of the project"
                ));
            }
        }
        // and no attachment, which only a node's own text can name
        for name in attachment_links(doc_body(text)) {
            said(format!(
                "the link `attach:{name}` names an attachment, which only a node's own text can"
            ));
        }
        // and each link to an item of code reads (C187)
        for link in code_links(doc_body(text)) {
            if let Err(error) = CodeLink::parse(&link) {
                said(error.to_string());
            }
        }
    }
    diags
}

/// The problems of each note in name order: its own, a name it can't take, a type, a description,
/// then those `links` finds
///
/// # Arguments
///
/// * `notes` - The notes to judge
/// * `kept` - Whose the notes are, as a name taken twice says it, such as `the plan`
/// * `links` - Says the problems of one note's links, and anything else judged of it
fn each_note<F>(notes: &[NoteSpec], kept: &str, mut links: F) -> Vec<Diagnostic>
where
    F: FnMut(&NoteSpec, &mut dyn FnMut(String)),
{
    // the notes in name order, so the problems are said in the same order each time
    let mut sorted: Vec<&NoteSpec> = notes.iter().collect();
    sorted.sort_by(|a, b| a.name.cmp(&b.name));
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
            said(format!("its name is taken by another note of {kept}"));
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
        // then whatever is judged of its links
        links(note, &mut said);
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
        // an item of code a link that reads, since only the writer's checkout holds its file
        // (C187)
        NoteLink::Code(code) => CodeLink::parse(code).err().map(|error| error.to_string()),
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

    /// Each problem of a plan's notes, said as check says it, its project keeping no notes
    ///
    /// # Arguments
    ///
    /// * `notes` - The plan's notes
    /// * `pages` - The plan's pages, by path
    fn problems(notes: &[NoteSpec], pages: &[(&str, &str)]) -> Vec<String> {
        problems_beside(notes, &[], pages)
    }

    /// Each problem of a plan's notes, said as check says it, beside its project's notes
    ///
    /// # Arguments
    ///
    /// * `notes` - The plan's notes
    /// * `wider` - The name of each of its project's notes
    /// * `pages` - The plan's pages, by path
    fn problems_beside(notes: &[NoteSpec], wider: &[&str], pages: &[(&str, &str)]) -> Vec<String> {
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
        let wider: BTreeSet<String> = wider.iter().map(|name| name.to_string()).collect();
        note_problems(&renderer, &graph, notes, &wider, all)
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

    #[test]
    fn a_plan_links_its_projects_notes_and_may_hide_them() {
        // a plan's note and a page each linking a note its project keeps, and a note of the plan
        // of the same name as another of the project's
        let pages = [("design/app.md", "See [it](note:project-wide).\n")];
        let linking = note("linking", &["note:project-wide"]);
        let hiding = note("shared-name", &[]);
        assert_eq!(
            problems_beside(&[linking, hiding], &["project-wide", "shared-name"], &pages),
            Vec::<String>::new()
        );
        // while a name neither keeps is still a problem
        let missing = note("missing", &["note:nobody"]);
        assert_eq!(
            problems_beside(&[missing], &["project-wide"], &[]),
            ["note `missing`: the link `note:nobody` names `nobody`, which is not a note"]
        );
    }

    #[test]
    fn a_wide_note_judges_only_its_links_to_notes() {
        // a project's note linking a node, a page, a heading and a file, none of which is judged,
        // and a note of its scope and one of no scope
        let wide = note(
            "wide",
            &[
                "node:C9",
                "gone.md",
                "design.md#cols",
                "src/gone.rs",
                "note:beside",
                "note:nobody",
            ],
        );
        // and its own problems judged as a plan's are
        let mut typed = note("typed", &[]);
        typed.note_type = "tip".to_string();
        let problems: Vec<String> =
            scope_note_problems(&[wide, note("beside", &[]), typed], "the project")
                .into_iter()
                .map(|problem| problem.to_string())
                .collect();
        assert_eq!(
            problems,
            [
                "note `typed`: its type `tip` is not one of gotcha, recipe, finding, decision, reference, feedback",
                "note `wide`: the link `note:nobody` names `nobody`, which is not a note of the project",
            ]
        );
        // and a name taken twice is said as the scope's
        let twice = scope_note_problems(&[note("twice", &[]), note("twice", &[])], "yours");
        assert_eq!(
            twice[0].to_string(),
            "note `twice`: its name is taken by another note of yours"
        );
    }

    /// A project's page judges only its links to notes, against the project's, and names no
    /// attachment (C169)
    #[test]
    fn a_project_page_judges_only_its_links_to_notes() {
        // the project keeps one note
        let notes = BTreeSet::from(["beside".to_string()]);
        // a page linking a node, a page, a heading and a file, none of which is judged, a note of
        // the project, one of no scope and an attachment, after its frontmatter
        let linking = "---\ntitle: k\n---\n[n](node:C9) [p](gone.md) [h](design.md#cols) \
                       [f](src/gone.rs) [b](note:beside) [x](note:nobody) ![s](attach:shot.png)\n";
        // and a page with nothing to judge, listed first so the order is the paths'
        let pages = [("z/linking.md", linking), ("a/plain.md", "# Plain\n")];
        let problems: Vec<String> = project_page_problems(pages, &notes)
            .into_iter()
            .map(|problem| problem.to_string())
            .collect();
        assert_eq!(
            problems,
            [
                "page `z/linking.md`: the link `note:nobody` names `nobody`, which is not a note of the project",
                "page `z/linking.md`: the link `attach:shot.png` names an attachment, which only a node's own text can",
            ]
        );
    }
}
