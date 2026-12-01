//! A book's plan read from its files: the node files under its `src`, each node checked as part
//! of one graph and briefed from the docs it links to.
//!
//! mdbook-reef draws and checks a book through [`Plan`], and `reef import` reads the same node
//! files through [`read_nodes`] before it lifts them into a central plan's rows. Reading
//! `book.toml` is left to each caller, which already has its own way to.

use crate::markdown::ROOT;
use crate::notes::{NOTES_DIR, note_path};
use crate::paths;
use crate::{DocSource, FsSource, KnownAttachments, Renderer, Sections};
use reef_model::note::has_note_keys;
use reef_model::spec::parse_node_file;
use reef_model::{
    Diagnostic, Graph, Node, NodeSpec, NoteSpec, Origin, Payload, Record, check_attachment_name,
    nodes_from_records, parse_note_file,
};
use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::Path;

/// The folder under a book's `src` that holds its nodes' attachments, a folder a node named by
/// its id (C133)
pub const ATTACHMENTS_DIR: &str = "attachments";

/// The attachments a book holds, each node's by its id, read from `src/attachments/<ID>/`, and
/// the problems of any file there no attachment could be
///
/// Files whose names start with `.` are left out, as a book's walk leaves them out.
///
/// # Arguments
///
/// * `src` - The book's `src` directory
pub fn book_attachments(src: &Path) -> (KnownAttachments, Vec<Diagnostic>) {
    let mut known = KnownAttachments::new();
    let mut diags = Vec::new();
    // a book with no folder of attachments has none
    let Ok(folders) = std::fs::read_dir(src.join(ATTACHMENTS_DIR)) else {
        return (known, diags);
    };
    for folder in folders.flatten() {
        // each folder is a node's, by its id
        let id = folder.file_name().to_string_lossy().to_string();
        if id.starts_with('.') || !folder.path().is_dir() {
            continue;
        }
        let Ok(files) = std::fs::read_dir(folder.path()) else {
            continue;
        };
        let mut names = BTreeSet::new();
        for file in files.flatten() {
            let name = file.file_name().to_string_lossy().to_string();
            if name.starts_with('.') {
                continue;
            }
            // each file must be an attachment a node could have
            match check_attachment_name(&name) {
                Ok(_) if file.path().is_file() => {
                    names.insert(name);
                }
                Ok(_) => {}
                Err(error) => diags.push(Diagnostic {
                    source: format!("{ATTACHMENTS_DIR}/{id}/{name}"),
                    line: None,
                    message: format!("no attachment can be this file: {error}"),
                }),
            }
        }
        known.insert(id, names);
    }
    (known, diags)
}

/// Whether a book's file is a note, as `reef export` writes one: a markdown file right under
/// `src/notes/` whose frontmatter has a `name` and a `type` and no `id` (C167)
///
/// Any other file there is a page, as it would be anywhere else in the book.
///
/// # Arguments
///
/// * `rel` - The file, relative to `src`
/// * `text` - The file's text
///
/// # Examples
///
/// ```
/// use reef_render::book::is_note_file;
///
/// let note = "---\nname: a-trap\ntype: gotcha\n---\nIt bites.\n";
/// assert!(is_note_file("notes/a-trap.md", note));
/// assert!(!is_note_file("design/a-trap.md", note));
/// assert!(!is_note_file("notes/index.md", "# Notes\n"));
/// ```
pub fn is_note_file(rel: &str, text: &str) -> bool {
    // only a markdown file right under the notes' folder can be one
    let in_folder = rel
        .strip_prefix(NOTES_DIR)
        .and_then(|rest| rest.strip_prefix('/'))
        .is_some_and(|file| file.ends_with(".md") && !file.contains('/'));
    if !in_folder {
        return false;
    }
    // and only one whose frontmatter has a note's keys, and no node's
    has_note_keys(text)
}

/// The notes a book holds, each read from its file under `src/notes/`, and the problems of any
/// that doesn't read or is at a path other than its name's (C167)
///
/// # Arguments
///
/// * `src` - The book's `src` directory
pub fn book_notes(src: &Path) -> (Vec<NoteSpec>, Vec<Diagnostic>) {
    let mut notes = Vec::new();
    let mut diags = Vec::new();
    // a book with no folder of notes has none
    let Ok(files) = std::fs::read_dir(src.join(NOTES_DIR)) else {
        return (notes, diags);
    };
    // the files in name order, so the notes are read in the same order each time
    let mut names: Vec<String> = files
        .flatten()
        .map(|file| file.file_name().to_string_lossy().to_string())
        .collect();
    names.sort();
    for name in names {
        // each markdown file that is a note, read as one
        let rel = format!("{NOTES_DIR}/{name}");
        let Ok(text) = std::fs::read_to_string(src.join(&rel)) else {
            continue;
        };
        if name.starts_with('.') || !is_note_file(&rel, &text) {
            continue;
        }
        match parse_note_file(&text) {
            // at the path its name gives it
            Ok(note) if note_path(&note.name) == rel => notes.push(note),
            Ok(note) => diags.push(Diagnostic {
                source: rel,
                line: None,
                message: format!(
                    "the note `{}` is written at a path other than its own, `{}`",
                    note.name,
                    note_path(&note.name)
                ),
            }),
            Err(error) => diags.push(Diagnostic {
                source: rel,
                line: error.line,
                message: error.message,
            }),
        }
    }
    (notes, diags)
}

/// `[preprocessor.reef]` in `book.toml`
#[derive(Debug, Clone, Default, serde::Deserialize)]
#[serde(default, rename_all = "kebab-case")]
pub struct Config {
    /// Directories under `src` to look for nodes in. Default: all of `src`.
    pub roots: Vec<String>,
    /// The doc sections a node's why, what, design choices and measurements are taken from
    #[serde(flatten)]
    pub sections: Sections,
}

/// A book's plan: its nodes checked as one graph, with the problems found in them
pub struct Plan {
    /// Every node, checked and briefed
    pub graph: Graph,
    /// The problems found, each with where it was written
    pub diags: Vec<Diagnostic>,
    /// Renders the nodes against the book's docs
    pub renderer: Renderer<Box<dyn DocSource>>,
}

/// A node file of a book, as written
#[derive(Debug, Clone)]
pub struct BookNode {
    /// The file, relative to `src`
    pub rel: String,
    /// Where the file falls among the book's markdown files, in the order they sort in
    pub order: u64,
    /// The file's node, its inline members still listed in it
    pub spec: NodeSpec,
    /// The file's body as markdown, its frontmatter left out
    pub body: String,
    /// The file's frontmatter, without its fences
    yaml: String,
    /// The line of the file its frontmatter starts on
    yaml_line: usize,
}

/// Every markdown file under `src`, or under each of its `roots`, relative to `src` and sorted
///
/// Dotfiles and mdbook's `SUMMARY.md` at the root are left out. A `SUMMARY.md` under a folder is
/// kept, since a plan's docs may name one as a page (C122). The order they sort in is the order
/// the plan was written in.
///
/// # Arguments
///
/// * `src` - The book's `src` directory
/// * `roots` - The directories under `src` to look in, or all of it when empty
pub fn markdown_files(src: &Path, roots: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    // no roots named means all of `src`
    let roots: Vec<String> = if roots.is_empty() {
        vec![String::new()]
    } else {
        roots.to_vec()
    };
    for root in roots {
        // walk each root, a directory at a time
        let mut stack = vec![src.join(&root)];
        while let Some(dir) = stack.pop() {
            let Ok(entries) = std::fs::read_dir(&dir) else {
                continue;
            };
            for entry in entries.flatten() {
                let path = entry.path();
                let name = entry.file_name().to_string_lossy().to_string();
                // dotfiles are never nodes
                if name.starts_with('.') {
                    continue;
                }
                if path.is_dir() {
                    stack.push(path);
                } else if name.ends_with(".md")
                    && let Ok(rel) = path.strip_prefix(src)
                {
                    // write the file's path from the root with `/` between its parts
                    let rel = rel.to_string_lossy().replace('\\', "/");
                    // skip the root's summary since it is mdbook's, but keep every other
                    // markdown file, a nested summary among them, since any may be a node
                    if rel != "SUMMARY.md" {
                        out.push(rel);
                    }
                }
            }
        }
    }
    // roots that overlap name a file once
    out.sort();
    out.dedup();
    out
}

/// Every node file under `src`, in the order the files sort in, with the problems found
/// reading them
///
/// A markdown file without an `id` in its frontmatter is a doc, not a node, and is left out, as
/// is a file that can't be read.
///
/// # Arguments
///
/// * `src` - The book's `src` directory
/// * `roots` - The directories under `src` to look in, or all of it when empty
pub fn read_nodes(src: &Path, roots: &[String]) -> (Vec<BookNode>, Vec<Diagnostic>) {
    let mut nodes = Vec::new();
    let mut diags = Vec::new();
    for (order, rel) in markdown_files(src, roots).into_iter().enumerate() {
        // a file that can't be read is no node
        let Ok(text) = std::fs::read_to_string(src.join(&rel)) else {
            continue;
        };
        match parse_node_file(&text) {
            // a node file keeps its frontmatter, to place its inline members at their lines
            Ok(Some((spec, fm))) => nodes.push(BookNode {
                order: order as u64,
                spec,
                body: fm.body.to_string(),
                yaml: fm.yaml.to_string(),
                yaml_line: fm.yaml_line,
                rel,
            }),
            // a doc has no `id`
            Ok(None) => {}
            Err(error) => diags.push(Diagnostic {
                source: rel,
                line: error.line,
                message: error.message,
            }),
        }
    }
    (nodes, diags)
}

impl Plan {
    /// Find and check every node under `src`, its docs read from the book's files
    ///
    /// # Arguments
    ///
    /// * `src` - The book's `src` directory
    /// * `config` - The book's `[preprocessor.reef]`
    pub fn load(src: &Path, config: &Config) -> Plan {
        Plan::load_with(src, config, Box::new(FsSource::new(src)))
    }

    /// Find and check every node under `src`, its docs read from `docs`
    ///
    /// # Arguments
    ///
    /// * `src` - The book's `src` directory
    /// * `config` - The book's `[preprocessor.reef]`
    /// * `docs` - Where the docs the nodes link to are read from
    pub fn load_with(src: &Path, config: &Config, docs: Box<dyn DocSource>) -> Plan {
        // read every node file, in the order the files sort in
        let (files, mut diags) = read_nodes(src, &config.roots);
        // each node file's frontmatter and the line it starts on, to place its inline nodes
        let mut yamls: HashMap<String, (String, usize)> = HashMap::new();
        let mut records = Vec::with_capacity(files.len());
        for file in files {
            yamls.insert(file.rel.clone(), (file.yaml, file.yaml_line));
            records.push(Record {
                spec: file.spec,
                body: file.body,
                order: file.order,
                origin: Origin::File {
                    source: file.rel,
                    line: 1,
                },
            });
        }
        // turn the records into nodes, and put each inline node at the line its id is on
        let mut nodes = nodes_from_records(records);
        for node in nodes.iter_mut().filter(|node| node.inline) {
            if let Origin::File { source, line } = &mut node.origin
                && let Some((yaml, yaml_line)) = yamls.get(source.as_str())
            {
                *line = line_of_id(yaml, &node.id).map_or(1, |l| l + yaml_line - 1);
            }
        }
        // check the nodes as one graph
        let (mut graph, graph_diags) = Graph::build(nodes);
        diags.extend(graph_diags);
        // the attachments the book holds, each a node's, and every node's known, so each it
        // names is checked
        let (mut attachments, attachment_diags) = book_attachments(src);
        diags.extend(attachment_diags);
        let mut held: Vec<&String> = attachments
            .keys()
            .filter(|id| graph.index_of(id).is_none())
            .collect();
        held.sort();
        for id in held {
            diags.push(Diagnostic {
                source: format!("{ATTACHMENTS_DIR}/{id}"),
                line: None,
                message: format!("it holds attachments of `{id}`, which is not a node"),
            });
        }
        for node in &graph.nodes {
            attachments.entry(node.id.clone()).or_default();
        }
        // check their doc links and fill in their brief forms from their docs
        let renderer = Renderer::new(docs, config.sections.clone()).with_attachments(attachments);
        diags.extend(renderer.prepare(&mut graph));
        Plan {
            graph,
            diags,
            renderer,
        }
    }

    /// Every problem, one an indented line
    pub fn errors(&self) -> String {
        self.diags
            .iter()
            .map(|diag| format!("  {diag}"))
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// The viewer's data: every node, its body rendered, its links resolved, each starting
    /// with [`ROOT`]
    ///
    /// # Arguments
    ///
    /// * `chapters` - The book's chapter files, which have pages of their own
    pub fn payload(&self, chapters: &HashSet<String>) -> Payload {
        // a node written in a chapter links to the chapter's page
        let page_of = |node: &Node| {
            node.origin
                .file()
                .filter(|file| chapters.contains(*file))
                .map(|file| format!("{ROOT}{}", paths::html_of(file)))
        };
        self.renderer.payload(&self.graph, page_of)
    }

    /// The viewer's data as JSON, as a page with fences carries it
    ///
    /// # Arguments
    ///
    /// * `chapters` - The book's chapter files, which have pages of their own
    pub fn payload_json(&self, chapters: &HashSet<String>) -> String {
        // every part of a payload is a string, a number, a bool or a list or map of them
        serde_json::to_string(&self.payload(chapters)).expect("a payload serializes")
    }
}

/// The line (0-based within `yaml`, plus one) an inline node's `id:` is on
///
/// # Arguments
///
/// * `yaml` - The file's frontmatter
/// * `id` - The inline node's id
fn line_of_id(yaml: &str, id: &str) -> Option<usize> {
    yaml.lines()
        .position(|line| {
            // an id is written as a list entry's key, in block or flow style
            let trimmed = line
                .trim_start()
                .trim_start_matches("- ")
                .trim_start_matches('{')
                .trim_start();
            let Some(rest) = trimmed.strip_prefix("id:") else {
                return false;
            };
            // its value, up to the next key in a flow map, unquoted
            let value = rest
                .trim()
                .split([',', '}'])
                .next()
                .unwrap_or("")
                .trim()
                .trim_matches(['"', '\'']);
            value == id
        })
        .map(|line| line + 1)
}

#[cfg(test)]
mod tests {
    use super::{Config, Plan, line_of_id, markdown_files, read_nodes};

    /// A book's attachments are its `attachments/<ID>/` files: each one a node names must be
    /// there, a folder must be a node's, and every file there must be one an attachment could be
    #[test]
    fn a_books_attachments_are_its_files() {
        let dir =
            std::env::temp_dir().join(format!("reef-book-attachments-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("attachments/a")).unwrap();
        std::fs::create_dir_all(dir.join("attachments/gone")).unwrap();
        // a node naming one it has and one it doesn't, and evidence it has
        let node = "---\nid: a\ndescription: { why: W, what: X }\nacceptance:\n  - feature: F\n    evidence: run.cast\n---\n![now](attach:shot.png) ![then](attach:old.png)\n";
        std::fs::write(dir.join("a.md"), node).unwrap();
        std::fs::write(dir.join("attachments/a/shot.png"), b"\x89PNG\r\n\x1a\n").unwrap();
        std::fs::write(dir.join("attachments/a/run.cast"), b"{\"version\": 2}\n").unwrap();
        // a file no attachment could be, one hidden, and a folder of no node's
        std::fs::write(dir.join("attachments/a/notes.txt"), b"x").unwrap();
        std::fs::write(dir.join("attachments/a/.DS_Store"), b"x").unwrap();
        std::fs::write(dir.join("attachments/gone/x.png"), b"\x89PNG\r\n\x1a\n").unwrap();
        let plan = Plan::load(&dir, &Config::default());
        let problems: Vec<String> = plan.diags.iter().map(ToString::to_string).collect();
        assert_eq!(problems.len(), 3, "{problems:?}");
        assert!(
            problems
                .iter()
                .any(|p| p.starts_with("attachments/a/notes.txt: no attachment can be this file")),
            "{problems:?}"
        );
        assert!(
            problems
                .iter()
                .any(|p| p
                    == "attachments/gone: it holds attachments of `gone`, which is not a node"),
            "{problems:?}"
        );
        assert!(
            problems.iter().any(|p| p.ends_with(
                "the link `attach:old.png` names `old.png`, which `a` has no attachment of"
            )),
            "{problems:?}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// An inline node is placed at the line its `id:` is on, in block or flow style
    #[test]
    fn inline_lines() {
        let yaml = "id: g\nnodes:\n  - id: a\n  - { id: \"b\", title: x }\n";
        assert_eq!(line_of_id(yaml, "a"), Some(3));
        assert_eq!(line_of_id(yaml, "b"), Some(4));
    }

    /// Node files are read in the order they sort in, docs are left out, and a file that
    /// can't be parsed is a problem at its line
    #[test]
    fn node_files_read_in_order() {
        let dir = std::env::temp_dir().join(format!("reef-book-read-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("plan")).unwrap();
        // a doc, two node files and one that doesn't parse
        std::fs::write(dir.join("doc.md"), "# A doc\n").unwrap();
        std::fs::write(dir.join("plan/b.md"), "---\nid: b\n---\n# B\n\nIts body.\n").unwrap();
        std::fs::write(
            dir.join("plan/a.md"),
            "---\nid: a\nnodes:\n  - { id: m }\n---\n",
        )
        .unwrap();
        std::fs::write(dir.join("plan/c.md"), "---\nid: c\noptional: maybe\n---\n").unwrap();
        std::fs::write(dir.join("SUMMARY.md"), "---\nid: s\n---\n").unwrap();
        let (nodes, diags) = read_nodes(&dir, &[]);
        // the node files in the order they sort in, each with its body and its members
        let ids: Vec<&str> = nodes.iter().map(|node| node.spec.id.as_str()).collect();
        assert_eq!(ids, ["a", "b"]);
        assert_eq!(nodes[0].rel, "plan/a.md");
        assert_eq!(nodes[0].spec.nodes[0].id, "m");
        assert_eq!(nodes[1].body, "# B\n\nIts body.\n");
        // their orders count every markdown file but the summary
        assert_eq!((nodes[0].order, nodes[1].order), (1, 2));
        // the broken file is a problem, the summary never a node
        assert_eq!(diags.len(), 1, "{diags:?}");
        assert_eq!(diags[0].source, "plan/c.md");
        // and the plan built from them places the member at its line
        let plan = Plan::load(&dir, &Config::default());
        let member = plan.graph.node(plan.graph.index_of("m").unwrap());
        assert_eq!(member.origin.file(), Some("plan/a.md"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A kind check can't read, a numbered kind with no number to take, and a number two nodes
    /// of one kind share are each a problem a book's check lists
    #[test]
    fn a_books_kinds_are_checked() {
        let dir = std::env::temp_dir().join(format!("reef-book-kinds-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        // every node says why and what, so only its kind can be a problem
        let said = "description: { why: Slow., what: Fast. }";
        // a kind that isn't one, on the frontmatter's third line
        std::fs::write(dir.join("a.md"), "---\nid: C1\nkind: epic\n---\n").unwrap();
        // a feature whose id has no digits, and two features that are both 7
        std::fs::write(
            dir.join("b.md"),
            format!("---\nid: central\nkind: feature\n{said}\n---\n"),
        )
        .unwrap();
        std::fs::write(
            dir.join("c.md"),
            format!("---\nid: M1\nnodes:\n  - {{ id: C7, kind: feature, {said} }}\n  - {{ id: F2, kind: {{ feature: 7 }}, {said} }}\n---\n"),
        )
        .unwrap();
        // and a feature and an issue that share 2, which is fine
        std::fs::write(
            dir.join("d.md"),
            format!("---\nid: I2\nkind: issue\n{said}\n---\n"),
        )
        .unwrap();
        let plan = Plan::load(&dir, &Config::default());
        let problems: Vec<String> = plan.diags.iter().map(ToString::to_string).collect();
        assert_eq!(problems.len(), 3, "{problems:#?}");
        // the unreadable kind at its line, naming the kinds
        assert!(problems[0].starts_with("a.md:3: "), "{problems:#?}");
        assert!(
            problems[0].contains("`epic` is not a kind"),
            "{problems:#?}"
        );
        // the feature with no number, and the second 7 at its member's line
        assert!(
            problems[1].starts_with("b.md:1: kind `feature` takes its number"),
            "{problems:#?}"
        );
        assert!(
            problems[2].starts_with("c.md:5: Feature 7 is `C7`'s too"),
            "{problems:#?}"
        );
        // the nodes that read are in the plan, each with its kind
        let tag = |id: &str| plan.graph.node(plan.graph.index_of(id).unwrap()).kind.tag();
        assert_eq!(tag("I2").as_deref(), Some("Issue 2"));
        assert_eq!(tag("F2").as_deref(), Some("Feature 7"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Only the root's summary is mdbook's: one under a folder is a page a plan's docs may name,
    /// so a book exported with it reads it back
    #[test]
    fn a_nested_summary_is_kept() {
        // start from an empty scratch folder of this process's own
        let dir = std::env::temp_dir().join(format!("reef-book-summary-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("docs")).unwrap();
        // write a summary at the root, another in a folder, and a chapter beside the second
        std::fs::write(
            dir.join("SUMMARY.md"),
            "# Summary
",
        )
        .unwrap();
        std::fs::write(
            dir.join("docs/SUMMARY.md"),
            "# Docs

- [A](a.md)
",
        )
        .unwrap();
        std::fs::write(
            dir.join("docs/a.md"),
            "# A
",
        )
        .unwrap();
        // check that the folder's summary is listed beside its chapter and the root's is not
        assert_eq!(markdown_files(&dir, &[]), ["docs/SUMMARY.md", "docs/a.md"]);
        // clean up the scratch folder
        let _ = std::fs::remove_dir_all(&dir);
    }
}
