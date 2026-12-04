//! A plan's notes: each one fact a session or a user wants the next to know
//!
//! A note is a gotcha and its way round, a recipe for running or checking something, what
//! trying something found, a choice made outside any page, a pointer to an outside resource or
//! how the user wants work done. It has a kebab-case `name`, unique in its plan, a `type`, a
//! one-line `description`, a markdown `body`, the `links` it bears on and whether to `promote`
//! it when its plan merges.
//!
//! Its links are written in markdown's own schemes: `node:<ID>` names a node and `note:<name>`
//! another note, a path ending `.md`, with an optional `#anchor`, names a page, and any other
//! path names a file of the repo. `code:<path>::<name>` names an item of the repo's code, which
//! the note is tied to (C187). A node's or a page's markdown links a note as `note:<name>`.
//!
//! As a file, a note is its keys as frontmatter and its body after, as `reef export` writes it
//! to `notes/<name>.md`.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fmt;

use crate::code::{CODE_SCHEME, Tie};

#[cfg(feature = "parse")]
use crate::spec::{SpecError, split_frontmatter};

/// The scheme markdown and a note's links name a note by, as `note:rustfmt-scope`
pub const NOTE_SCHEME: &str = "note:";

/// The scheme a note's links name a node by, as `node:C12`
const NODE_SCHEME: &str = "node:";

/// The most characters a note's name may hold
pub const NOTE_NAME_MAX: usize = 64;

/// Each type's key, in the order the reference lists them
pub const NOTE_TYPES: [&str; 6] = [
    "gotcha",
    "recipe",
    "finding",
    "decision",
    "reference",
    "feedback",
];

/// What kind of fact a note holds
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum NoteType {
    /// A trap and its way round
    Gotcha,
    /// How to run or check something
    Recipe,
    /// What trying something found
    Finding,
    /// A choice made outside any page
    Decision,
    /// A pointer to an outside resource
    Reference,
    /// How the user wants work done
    Feedback,
}

impl NoteType {
    /// The type a note's `type` names, or `None` for one that names no type
    ///
    /// # Arguments
    ///
    /// * `word` - The type's key as written
    ///
    /// # Examples
    ///
    /// ```
    /// use reef_model::NoteType;
    ///
    /// assert_eq!(NoteType::parse("gotcha"), Some(NoteType::Gotcha));
    /// assert_eq!(NoteType::parse("tip"), None);
    /// ```
    pub fn parse(word: &str) -> Option<NoteType> {
        Some(match word {
            "gotcha" => NoteType::Gotcha,
            "recipe" => NoteType::Recipe,
            "finding" => NoteType::Finding,
            "decision" => NoteType::Decision,
            "reference" => NoteType::Reference,
            "feedback" => NoteType::Feedback,
            _ => return None,
        })
    }

    /// The type's key, as a note's `type` writes it
    pub fn as_str(&self) -> &'static str {
        match self {
            NoteType::Gotcha => "gotcha",
            NoteType::Recipe => "recipe",
            NoteType::Finding => "finding",
            NoteType::Decision => "decision",
            NoteType::Reference => "reference",
            NoteType::Feedback => "feedback",
        }
    }

    /// The type's notes, named as a book's Notes part heads them (C173)
    ///
    /// # Examples
    ///
    /// ```
    /// use reef_model::NoteType;
    ///
    /// assert_eq!(NoteType::Gotcha.plural(), "Gotchas");
    /// assert_eq!(NoteType::Feedback.plural(), "Feedback");
    /// ```
    pub fn plural(&self) -> &'static str {
        match self {
            NoteType::Gotcha => "Gotchas",
            NoteType::Recipe => "Recipes",
            NoteType::Finding => "Findings",
            NoteType::Decision => "Decisions",
            NoteType::Reference => "References",
            NoteType::Feedback => "Feedback",
        }
    }
}

/// One note as its writer gives it: its keys and its body
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct NoteSpec {
    /// Its kebab-case name, unique in its plan, which links name it by
    pub name: String,
    /// What kind of fact it holds, one of [`NOTE_TYPES`], kept as written so check judges it
    #[serde(rename = "type")]
    pub note_type: String,
    /// One line, which a list and a search hit show
    #[serde(default)]
    pub description: String,
    /// What it bears on: nodes, pages, other notes and the repo's files, in their schemes
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub links: Vec<String>,
    /// Whether it is promoted to its project when its plan merges
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub promote: bool,
    /// Its markdown, which a note file writes after its frontmatter
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub body: String,
    /// What it was written against, which the writer's checkout stamps on every put, or `None`
    /// for a note never stamped, which is never judged stale (C177)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub written: Option<NoteWritten>,
}

impl NoteSpec {
    /// The repo paths its links name, each as [`repo_path`] reads it, in the order it links them
    ///
    /// # Examples
    ///
    /// ```
    /// use reef_model::NoteSpec;
    ///
    /// let note = NoteSpec { links: vec!["node:C1".into(), "./src/a.rs#L4".into(), "~/.cargo".into(), "src/".into()], ..NoteSpec::default() };
    /// assert_eq!(note.repo_paths(), vec!["src/a.rs", "src"]);
    /// ```
    pub fn repo_paths(&self) -> Vec<&str> {
        // each link to a file of the repo that names a path within it, once
        let mut paths: Vec<&str> = Vec::new();
        for link in &self.links {
            if let NoteLink::Path(path) = NoteLink::of(link)
                && let Some(path) = repo_path(path)
                && !paths.contains(&path)
            {
                paths.push(path);
            }
        }
        paths
    }

    /// The `code:` links it names, each as written less the space around it, once, in the
    /// order it links them (C187)
    ///
    /// # Examples
    ///
    /// ```
    /// use reef_model::NoteSpec;
    ///
    /// let note = NoteSpec { links: vec!["code:src/a.rs::f".into(), "src/a.rs".into(), " code:src/a.rs::f ".into()], ..NoteSpec::default() };
    /// assert_eq!(note.code_links(), vec!["code:src/a.rs::f"]);
    /// ```
    pub fn code_links(&self) -> Vec<&str> {
        // each link to an item of code, once
        let mut links: Vec<&str> = Vec::new();
        for link in &self.links {
            if let NoteLink::Code(link) = NoteLink::of(link)
                && !links.contains(&link)
            {
                links.push(link);
            }
        }
        links
    }

    /// Whether a put of it is stamped: it links a repo path or an item of code, which a change
    /// can make stale (C177, C187)
    ///
    /// # Examples
    ///
    /// ```
    /// use reef_model::NoteSpec;
    ///
    /// let linking = |link: &str| NoteSpec { links: vec![link.into()], ..NoteSpec::default() };
    /// assert!(linking("src/a.rs").is_stamped());
    /// assert!(linking("code:src/a.rs::f").is_stamped());
    /// assert!(!linking("node:C1").is_stamped());
    /// ```
    pub fn is_stamped(&self) -> bool {
        !self.repo_paths().is_empty() || !self.code_links().is_empty()
    }
}

/// What a note was written against: the commit its writer's checkout was at, and each repo path
/// it links as that checkout's worktree had it, uncommitted edits included (C177)
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct NoteWritten {
    /// The commit the writer's checkout was at, as its full hex id
    pub commit: String,
    /// The git object each repo path it links named in the writer's worktree, by its path as
    /// [`repo_path`] reads it, or `None` where the worktree had nothing at it
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub paths: BTreeMap<String, Option<String>>,
    /// The item each `code:` link it names resolved to in the writer's worktree, with both of
    /// its fingerprints, by the link as written (C187)
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub code: BTreeMap<String, Tie>,
}

impl NoteWritten {
    /// The commit it was written at, cut to the seven characters git shows
    ///
    /// # Examples
    ///
    /// ```
    /// use reef_model::NoteWritten;
    ///
    /// let written = NoteWritten { commit: "33988542355d50b9".into(), ..NoteWritten::default() };
    /// assert_eq!(written.short(), "3398854");
    /// ```
    pub fn short(&self) -> &str {
        // a commit's id is hex, so any cut lands on a character's boundary
        self.commit.get(..7).unwrap_or(&self.commit)
    }
}

/// How a repo path a note links differs from what its writer read (C177)
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum LinkChange {
    /// The path holds other content than its writer read
    Changed,
    /// Nothing is at the path any more
    Gone,
}

impl LinkChange {
    /// The change as a listing says it after the path: `changed` or `gone`
    pub fn as_str(&self) -> &'static str {
        match self {
            LinkChange::Changed => "changed",
            LinkChange::Gone => "gone",
        }
    }
}

impl fmt::Display for LinkChange {
    /// Write the change as a listing says it
    ///
    /// # Arguments
    ///
    /// * `f` - The formatter to write to
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// A repo path a note links that changed or went since its writer read it, which flags the
/// note as one that may be stale (C177)
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct StaleLink {
    /// The path, as [`repo_path`] reads the link
    pub path: String,
    /// How it differs from what its writer read
    pub change: LinkChange,
}

impl fmt::Display for StaleLink {
    /// Write the path and how it changed, as `src/a.rs changed`
    ///
    /// # Arguments
    ///
    /// * `f` - The formatter to write to
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} {}", self.path, self.change)
    }
}

/// The path of the repo a note's link to a file names, or `None` for one that names no path
/// within the repo
///
/// A leading `./`, a trailing `/` and a `#` heading or line are left out. A path from the root
/// or a home folder, or one that climbs with `..`, names nothing in the repo, so it is never
/// judged.
///
/// # Arguments
///
/// * `link` - The link, as [`NoteLink::Path`] holds it
///
/// # Examples
///
/// ```
/// use reef_model::repo_path;
///
/// assert_eq!(repo_path("./crates/reef/src/note.rs#L12"), Some("crates/reef/src/note.rs"));
/// assert_eq!(repo_path("crates/reef/assets/skill/"), Some("crates/reef/assets/skill"));
/// assert_eq!(repo_path("~/.cargo/registry"), None);
/// assert_eq!(repo_path("../shoal/src"), None);
/// ```
pub fn repo_path(link: &str) -> Option<&str> {
    // the path alone, less the heading or line it names
    let path = link.trim();
    let path = path.split_once('#').map_or(path, |(path, _)| path);
    // written from here or as a folder, it is the same path
    let mut path = path.trim_end_matches('/');
    while let Some(rest) = path.strip_prefix("./") {
        path = rest;
    }
    // one from the root or a home, or that climbs out, isn't the repo's
    let outside = path.starts_with('/')
        || path.starts_with('~')
        || path.contains('\\')
        || path
            .split('/')
            .any(|part| part == ".." || part.is_empty() || part == ".");
    (!path.is_empty() && !outside).then_some(path)
}

/// What one of a note's links names
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoteLink<'a> {
    /// A node of the plan, written `node:<ID>`, maybe with a heading of its body
    Node {
        /// The node's id
        id: &'a str,
        /// The heading of its body, if one is named
        anchor: Option<&'a str>,
    },
    /// Another note of the plan, written `note:<name>`
    Note(&'a str),
    /// A page, written as a path ending `.md`, maybe with a heading
    Page {
        /// The page's path
        path: &'a str,
        /// The heading, if one is named
        anchor: Option<&'a str>,
    },
    /// An item of the repo's code, written `code:<path>::<name>`, held as written with its
    /// scheme, which [`CodeLink::parse`](crate::code::CodeLink::parse) reads (C187)
    Code(&'a str),
    /// A file of the repo, at any other path, which is never checked
    Path(&'a str),
}

impl<'a> NoteLink<'a> {
    /// What a note's link names, told from its scheme or its path
    ///
    /// # Arguments
    ///
    /// * `link` - The link as the note writes it
    ///
    /// # Examples
    ///
    /// ```
    /// use reef_model::NoteLink;
    ///
    /// assert_eq!(NoteLink::of("node:C12"), NoteLink::Node { id: "C12", anchor: None });
    /// assert_eq!(NoteLink::of("note:rustfmt-scope"), NoteLink::Note("rustfmt-scope"));
    /// assert_eq!(
    ///     NoteLink::of("design/store.md#rows"),
    ///     NoteLink::Page { path: "design/store.md", anchor: Some("rows") }
    /// );
    /// assert_eq!(NoteLink::of("code:src/a.rs::f"), NoteLink::Code("code:src/a.rs::f"));
    /// assert_eq!(NoteLink::of("crates/reef/src/note.rs"), NoteLink::Path("crates/reef/src/note.rs"));
    /// ```
    pub fn of(link: &'a str) -> NoteLink<'a> {
        // a link is read as written, less the space around it
        let link = link.trim();
        // a node, maybe at a heading of its body
        if let Some(rest) = link.strip_prefix(NODE_SCHEME) {
            let (id, anchor) = split_anchor(rest);
            return NoteLink::Node { id, anchor };
        }
        // another note
        if let Some(name) = link.strip_prefix(NOTE_SCHEME) {
            return NoteLink::Note(name);
        }
        // an item of code, held whole, since its file may end `.md` and its name hold a `#`
        if link.starts_with(CODE_SCHEME) {
            return NoteLink::Code(link);
        }
        // a page is a markdown file, maybe at a heading
        let (path, anchor) = split_anchor(link);
        if path.ends_with(".md") {
            return NoteLink::Page { path, anchor };
        }
        // and anything else is a file of the repo, as written
        NoteLink::Path(link)
    }
}

/// Split a link at its `#`, into what it names and the heading, if one is named
///
/// # Arguments
///
/// * `link` - The link, less any scheme
fn split_anchor(link: &str) -> (&str, Option<&str>) {
    match link.split_once('#') {
        Some((target, anchor)) if !anchor.is_empty() => (target, Some(anchor)),
        Some((target, _)) => (target, None),
        None => (link, None),
    }
}

/// The note a markdown link names, if it names one: the name after `note:`
///
/// # Arguments
///
/// * `link` - The link's destination as written
///
/// # Examples
///
/// ```
/// use reef_model::note_link;
///
/// assert_eq!(note_link("note:rustfmt-scope"), Some("rustfmt-scope"));
/// assert_eq!(note_link("node:C12"), None);
/// ```
pub fn note_link(link: &str) -> Option<&str> {
    link.trim().strip_prefix(NOTE_SCHEME)
}

/// Why a note's name was refused
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NoteNameError(pub String);

impl fmt::Display for NoteNameError {
    /// Say which name was refused and the rule it broke
    ///
    /// # Arguments
    ///
    /// * `f` - The formatter to write to
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "note name `{}` is not kebab-case: 1 to {NOTE_NAME_MAX} lowercase ASCII letters, digits \
             and single `-`s, starting and ending with a letter or digit",
            self.0
        )
    }
}

impl std::error::Error for NoteNameError {}

/// Check that a note's name is kebab-case, so it is one segment of a path and a URL
///
/// # Arguments
///
/// * `name` - The note's name
///
/// # Examples
///
/// ```
/// use reef_model::check_note_name;
///
/// assert!(check_note_name("rustfmt-scope").is_ok());
/// assert!(check_note_name("Rustfmt_Scope").is_err());
/// assert!(check_note_name("../scope").is_err());
/// ```
pub fn check_note_name(name: &str) -> Result<(), NoteNameError> {
    // a name holds only lowercase letters, digits and `-`
    let chars_ok = name
        .chars()
        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-');
    // starts and ends with a letter or digit, so no `-` leads or trails
    let ends_ok = !name.starts_with('-') && !name.ends_with('-');
    // and has no `-` doubled, so each word is one
    let words_ok = !name.contains("--");
    // within the longest a name may be
    let length_ok = !name.is_empty() && name.len() <= NOTE_NAME_MAX;
    if chars_ok && ends_ok && words_ok && length_ok {
        Ok(())
    } else {
        Err(NoteNameError(name.to_string()))
    }
}

#[cfg(feature = "parse")]
impl NoteSpec {
    /// Print this note as YAML, its body as a `body` key when it has one
    ///
    /// Reading what it prints with [`NoteSpec::from_yaml`] gives back the same note.
    ///
    /// # Examples
    ///
    /// ```
    /// use reef_model::NoteSpec;
    ///
    /// let yaml = "name: a-trap\ntype: gotcha\ndescription: A trap\n";
    /// assert_eq!(NoteSpec::from_yaml(yaml).unwrap().to_yaml(), yaml);
    /// ```
    pub fn to_yaml(&self) -> String {
        // every key is a string, a bool or a list of strings, which YAML can always hold
        serde_yaml_ng::to_string(self).expect("a note prints as YAML")
    }

    /// Read a note from YAML, its body as a `body` key if it has one
    ///
    /// # Arguments
    ///
    /// * `yaml` - The note's keys, as `reef note put` takes them
    pub fn from_yaml(yaml: &str) -> Result<NoteSpec, SpecError> {
        // read the note, naming the line of anything that doesn't read
        serde_yaml_ng::from_str(yaml).map_err(|error| SpecError {
            line: error.location().map(|at| at.line()),
            message: error.to_string(),
        })
    }

    /// Print this note as a file: its keys as frontmatter, then its body
    ///
    /// Reading what it prints with [`parse_note_file`] gives back the same note.
    ///
    /// # Examples
    ///
    /// ```
    /// use reef_model::{NoteSpec, parse_note_file};
    ///
    /// let file = "---\nname: a-trap\ntype: gotcha\ndescription: A trap\n---\nIt bites.\n";
    /// let note = parse_note_file(file).unwrap();
    /// assert_eq!(note.body, "It bites.\n");
    /// assert_eq!(note.to_file(), file);
    /// ```
    pub fn to_file(&self) -> String {
        // its keys, less its body, which follows them
        let keys = NoteSpec {
            body: String::new(),
            ..self.clone()
        };
        format!("---\n{}---\n{}", keys.to_yaml(), self.body)
    }
}

/// Read a note from a file, its keys as frontmatter and its body after, or from YAML alone
///
/// A comment line in the frontmatter, such as the `# version: N` `reef note get` prints, is
/// passed over.
///
/// # Arguments
///
/// * `text` - The note as a file, or as YAML with its body as a `body` key
///
/// # Examples
///
/// ```
/// use reef_model::parse_note_file;
///
/// let note = parse_note_file("---\n# version: 2\nname: a\ntype: recipe\n---\nRun it.\n").unwrap();
/// assert_eq!((note.name.as_str(), note.body.as_str()), ("a", "Run it.\n"));
/// let yaml = parse_note_file("name: a\ntype: recipe\nbody: Run it.\n").unwrap();
/// assert_eq!(yaml.body, "Run it.");
/// ```
#[cfg(feature = "parse")]
pub fn parse_note_file(text: &str) -> Result<NoteSpec, SpecError> {
    // a note with no frontmatter is YAML alone
    let Some(fm) = split_frontmatter(text) else {
        return NoteSpec::from_yaml(text);
    };
    // its keys, with each line named as the file's
    let mut note = NoteSpec::from_yaml(fm.yaml).map_err(|error| SpecError {
        line: error.line.map(|line| line + fm.yaml_line - 1),
        message: error.message,
    })?;
    // and its body after them, written once
    if !fm.body.is_empty() {
        if !note.body.is_empty() {
            return Err(SpecError {
                line: None,
                message: "the note's body is written both as `body` and after its frontmatter"
                    .to_string(),
            });
        }
        note.body = fm.body.to_string();
    }
    Ok(note)
}

/// Whether a file's frontmatter has a note's keys, a `name` and a `type`, and no node's `id`
///
/// # Arguments
///
/// * `text` - The file's text
///
/// # Examples
///
/// ```
/// use reef_model::note::has_note_keys;
///
/// assert!(has_note_keys("---\nname: a\ntype: gotcha\n---\nIt bites.\n"));
/// assert!(!has_note_keys("---\nid: C1\nname: a\ntype: gotcha\n---\n"));
/// assert!(!has_note_keys("# A page\n"));
/// ```
#[cfg(feature = "parse")]
pub fn has_note_keys(text: &str) -> bool {
    // a file with no frontmatter, or frontmatter that is no YAML mapping, has none
    let Some(fm) = split_frontmatter(text) else {
        return false;
    };
    let Ok(serde_yaml_ng::Value::Mapping(keys)) = serde_yaml_ng::from_str(fm.yaml) else {
        return false;
    };
    // and one with them names itself and its type, and is no node
    let has = |key: &str| keys.contains_key(serde_yaml_ng::Value::String(key.to_string()));
    has("name") && has("type") && !has("id")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_keep_to_kebab_case() {
        // names of one word and of several
        for good in ["a", "rustfmt-scope", "c167-notes", "9lives"] {
            assert!(check_note_name(good).is_ok(), "{good}");
        }
        // but none in another case, with a separator other than one `-`, or that leaves a folder
        for bad in [
            "", "A", "a_b", "a.b", "a b", "-a", "a-", "a--b", "a/b", "../a", "é",
        ] {
            assert!(check_note_name(bad).is_err(), "{bad}");
        }
        // nor one past the longest
        assert!(check_note_name(&"a".repeat(NOTE_NAME_MAX)).is_ok());
        assert!(check_note_name(&"a".repeat(NOTE_NAME_MAX + 1)).is_err());
    }

    #[test]
    fn links_are_told_by_their_scheme_or_path() {
        // a node, maybe at a heading of its body
        assert_eq!(
            NoteLink::of(" node:M6#rows "),
            NoteLink::Node {
                id: "M6",
                anchor: Some("rows")
            }
        );
        // a page, maybe at a heading, and only a markdown file
        assert_eq!(
            NoteLink::of("design/knowledge.md"),
            NoteLink::Page {
                path: "design/knowledge.md",
                anchor: None
            }
        );
        assert_eq!(NoteLink::of("src/a.rs#L4"), NoteLink::Path("src/a.rs#L4"));
        // a bare id is a path of the repo, since only `node:` names a node
        assert_eq!(NoteLink::of("C12"), NoteLink::Path("C12"));
        // and each type's key reads back as itself
        for key in NOTE_TYPES {
            assert_eq!(NoteType::parse(key).map(|kind| kind.as_str()), Some(key));
        }
    }

    #[test]
    fn a_note_reads_back_as_written() {
        // a note with every key
        let note = NoteSpec {
            name: "rustfmt-scope".to_string(),
            note_type: "gotcha".to_string(),
            description: "Never cargo fmt in either workspace".to_string(),
            links: vec![
                "node:C167".to_string(),
                "note:clippy-baseline".to_string(),
                "design/knowledge.md#notes".to_string(),
                "xtask".to_string(),
            ],
            promote: true,
            body: "Format each touched file through stdin.\n\n- One\n- Two\n".to_string(),
            written: None,
        };
        // reads back from YAML, its body a key
        let yaml = note.to_yaml();
        assert_eq!(NoteSpec::from_yaml(&yaml).unwrap(), note);
        // and from a file, its body after its keys
        let file = note.to_file();
        assert!(
            file.starts_with("---\nname: rustfmt-scope\ntype: gotcha\n"),
            "{file}"
        );
        assert!(!file.contains("body:"), "{file}");
        assert_eq!(parse_note_file(&file).unwrap(), note);
        // while one that leaves out what it can writes none of it
        let bare = NoteSpec {
            name: "a".to_string(),
            note_type: "recipe".to_string(),
            ..NoteSpec::default()
        };
        assert_eq!(bare.to_yaml(), "name: a\ntype: recipe\ndescription: ''\n");
        assert_eq!(parse_note_file(&bare.to_file()).unwrap(), bare);
    }

    #[test]
    fn what_a_note_was_written_against_reads_back() {
        // a note stamped at a commit, one path as its worktree had it and one it had none of
        let note = NoteSpec {
            name: "a-trap".to_string(),
            note_type: "gotcha".to_string(),
            links: vec!["src/a.rs".to_string(), "src/gone.rs".to_string()],
            body: "It bites.\n".to_string(),
            written: Some(NoteWritten {
                commit: "a".repeat(40),
                paths: BTreeMap::from([
                    ("src/a.rs".to_string(), Some("b".repeat(40))),
                    ("src/gone.rs".to_string(), None),
                ]),
                ..NoteWritten::default()
            }),
            ..NoteSpec::default()
        };
        // reads back from YAML and from a file, its stamp after its other keys
        assert_eq!(NoteSpec::from_yaml(&note.to_yaml()).unwrap(), note);
        let file = note.to_file();
        assert!(file.contains("\nwritten:\n  commit: "), "{file}");
        assert!(file.contains("    src/gone.rs: null\n"), "{file}");
        assert_eq!(parse_note_file(&file).unwrap(), note);
        // and a stamp with no paths writes none
        let bare = NoteWritten {
            commit: "c".repeat(40),
            ..NoteWritten::default()
        };
        let yaml = serde_yaml_ng::to_string(&bare).unwrap();
        assert_eq!(yaml, format!("commit: {}\n", "c".repeat(40)));
    }

    #[test]
    fn repo_paths_are_read_within_the_repo() {
        // a path written from here, as a folder or at a line is the same path
        assert_eq!(repo_path(" ././src/a.rs "), Some("src/a.rs"));
        assert_eq!(repo_path("src/#top"), Some("src"));
        // but none from the root, a home, out of the repo, or with an empty part
        for outside in [
            "/etc/hosts",
            "~/.cargo",
            "../a",
            "a/../b",
            "a//b",
            "a/./b",
            "",
            "#L4",
            "./",
            "a\\b",
        ] {
            assert_eq!(repo_path(outside), None, "{outside}");
        }
        // and a note names each once, leaving out what is no repo path
        let note = NoteSpec {
            links: vec![
                "src/a.rs".to_string(),
                "./src/a.rs#L9".to_string(),
                "design/store.md".to_string(),
                "note:other".to_string(),
                "/tmp/x".to_string(),
            ],
            ..NoteSpec::default()
        };
        assert_eq!(note.repo_paths(), vec!["src/a.rs"]);
    }

    #[test]
    fn a_note_that_doesnt_read_is_refused() {
        // a type left out is refused
        let refused = parse_note_file("---\nname: a\nlinks: [x]\n---\n").unwrap_err();
        assert!(refused.message.contains("type"), "{}", refused.message);
        // and a body written twice is refused
        let twice = parse_note_file("---\nname: a\ntype: recipe\nbody: x\n---\ny\n").unwrap_err();
        assert!(twice.message.contains("both"), "{}", twice.message);
    }
}
