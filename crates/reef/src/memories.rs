//! Claude Code's memories brought in as notes (C176)
//!
//! ```text
//! reef note import <DIR> [NAME]... [--apply] [--scope S]   # list, then put, a folder's memories
//! ```
//!
//! Claude Code keeps what it learns as auto-memory: a folder of markdown files, one fact each,
//! such as `~/.claude/projects/<repo>/memory`, on one machine for one user. Each file's
//! frontmatter names it, says it in one line and types it, and its body links other memories as
//! `[[name]]`. `reef note import` reads such a folder and puts its memories as notes, so every
//! session and user of the project reads them.
//!
//! - **A memory's keys become a note's.** Its `name` (made kebab-case), its `description` (one
//!   line), its `metadata.type`, or a top-level `type` as older memories write it, and the
//!   `[[name]]` links in its body, which become `note:<name>` links. Claude's `user` and
//!   `feedback` become `feedback`, `reference` stays `reference` and `project` becomes `finding`,
//!   while a memory typed with one of a note's own types keeps it. Its other keys, such as
//!   `originSessionId`, are Claude Code's own and are left out.
//! - **A link leads somewhere or is dropped.** A `[[name]]` naming a memory brought in, or a note
//!   the scope's links may name, becomes `[name](note:name)` in the body and a link. One naming
//!   neither, such as a memory left behind on the machine, becomes plain text, and the listing
//!   says so, since a link to a missing note is a problem.
//! - **It lists before it puts.** Without `--apply` it changes nothing: it lists each memory as
//!   `new`, `update`, over the note of its name at the version read, or `same`, and the files it
//!   skips and why. `--apply` puts every `new` and `update` as one batch, judged as one change,
//!   so memories that link each other land together, and a batch that is stale or adds a problem
//!   writes nothing.
//! - **Running it again is safe.** A note already as its memory would make it is `same`, so a
//!   second run puts only what changed, and finishes a batch killed partway.
//! - **Named memories alone.** Naming memories, by name or by file, brings in those alone.

use reef_api::{NoteEdit, NoteEdits, NoteScope, NotesEdited, NotesOf, StoredNote};
use reef_model::spec::split_frontmatter;
use reef_model::{NOTE_NAME_MAX, NOTE_SCHEME, NoteSpec, NoteType, check_note_name};
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};
use std::io::Write;
use std::path::Path;

use crate::client::Client;
use crate::note::listing;

/// A memory file's frontmatter, as Claude Code writes it
#[derive(Debug, Default, Deserialize)]
struct MemoryKeys {
    /// Its name, which other memories' `[[name]]` links name it by
    name: Option<String>,
    /// The one line Claude Code's index shows
    #[serde(default)]
    description: Option<String>,
    /// Its type, where older memories wrote it, at the top
    #[serde(default, rename = "type")]
    memory_type: Option<String>,
    /// Claude Code's own keys, its type among them
    #[serde(default)]
    metadata: MemoryMetadata,
}

/// The `metadata` of a memory's frontmatter, of which only its type is read
#[derive(Debug, Default, Deserialize)]
struct MemoryMetadata {
    /// Its type: `user`, `feedback`, `project` or `reference`
    #[serde(default, rename = "type")]
    memory_type: Option<String>,
}

/// One memory read from its file: the note it would become, its links not yet settled
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Memory {
    /// The note, its body as the memory wrote it, `[[name]]` links and all, and no links yet
    pub note: NoteSpec,
    /// The name each of its body's `[[name]]` links names, in the order they come, once each
    pub targets: Vec<String>,
}

/// What came of reading one file of a memory folder
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Read {
    /// A memory, which may be brought in
    Memory(Memory),
    /// A file that is no memory, such as Claude Code's `MEMORY.md` index, passed over
    NotAMemory,
    /// A memory that can't be a note, and why
    Skipped(String),
}

/// The note type a memory's type becomes, or `None` for one that is neither a memory's nor a
/// note's
///
/// # Arguments
///
/// * `word` - The memory's type, as its frontmatter writes it
///
/// # Examples
///
/// ```
/// use reef::memories::note_type;
///
/// assert_eq!(note_type("project"), Some("finding"));
/// assert_eq!(note_type("user"), Some("feedback"));
/// assert_eq!(note_type("gotcha"), Some("gotcha"));
/// assert_eq!(note_type("idea"), None);
/// ```
pub fn note_type(word: &str) -> Option<&'static str> {
    // one of a note's own types, as written, which `feedback` and `reference` are too
    let word = word.trim();
    if let Some(kind) = NoteType::parse(word) {
        return Some(kind.as_str());
    }
    // and Claude's other two: how the user works is how they want work done, and a project's
    // goals and constraints are what was found to hold
    match word {
        "user" => Some(NoteType::Feedback.as_str()),
        "project" => Some(NoteType::Finding.as_str()),
        _ => None,
    }
}

/// A memory's name made kebab-case, as a note's name must be: lowercase ASCII letters and
/// digits, every other run of characters one `-`, cut to the longest a name may be
///
/// # Arguments
///
/// * `name` - The name as the memory writes it
///
/// # Examples
///
/// ```
/// use reef::memories::slug;
///
/// assert_eq!(slug("rustfmt-scope"), "rustfmt-scope");
/// assert_eq!(slug("Disk space (C42)"), "disk-space-c42");
/// assert_eq!(slug("__"), "");
/// ```
pub fn slug(name: &str) -> String {
    let mut slug = String::with_capacity(name.len());
    for c in name.trim().chars() {
        // letters and digits kept, lowercased
        if c.is_ascii_alphanumeric() {
            slug.push(c.to_ascii_lowercase());
        // and every other run one `-`, none leading
        } else if !slug.is_empty() && !slug.ends_with('-') {
            slug.push('-');
        }
    }
    // no longer than a name may be, and no `-` trailing, which ASCII cuts anywhere
    slug.truncate(NOTE_NAME_MAX);
    while slug.ends_with('-') {
        slug.pop();
    }
    slug
}

/// One `[[name]]` link in a memory's body
#[derive(Debug, Clone, PartialEq, Eq)]
struct WikiLink {
    /// Where it starts in the body, at its `[[`
    start: usize,
    /// Where it ends in the body, past its `]]`
    end: usize,
    /// The memory it names, made kebab-case
    target: String,
    /// What it shows: its `|alias` if it has one, else the name as written
    shown: String,
}

/// The memory a `[[...]]` link's text names and what it shows, or `None` for text that names no
/// memory, such as a YAML list's `[[x, y]]`
///
/// # Arguments
///
/// * `inner` - The text between the `[[` and the `]]`
fn wiki_link(inner: &str) -> Option<(String, String)> {
    // a name, and maybe what to show for it
    let (name, shown) = match inner.split_once('|') {
        Some((name, shown)) => (name.trim(), shown.trim()),
        None => (inner.trim(), inner.trim()),
    };
    // a name is words, never a list or an expression
    let wordy = name
        .chars()
        .all(|c| c.is_alphanumeric() || matches!(c, '-' | '_' | ' ' | '.'));
    if name.is_empty() || !wordy {
        return None;
    }
    // and one a note could have
    let target = slug(name);
    check_note_name(&target).ok()?;
    let shown = if shown.is_empty() { name } else { shown };
    Some((target, shown.to_string()))
}

/// Every `[[name]]` link in a memory's body, in order, outside code blocks and code spans
///
/// # Arguments
///
/// * `body` - The memory's body
fn wiki_links(body: &str) -> Vec<WikiLink> {
    let mut links = Vec::new();
    let mut fenced = false;
    let mut line_start = 0;
    for line in body.split_inclusive('\n') {
        let start = line_start;
        line_start += line.len();
        // a fence opens or closes a code block, whose text links nothing
        let trimmed = line.trim_start();
        if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
            fenced = !fenced;
            continue;
        }
        if fenced {
            continue;
        }
        // and a code span's text links nothing either
        let bytes = line.as_bytes();
        let mut spanned = false;
        let mut at = 0;
        while at < bytes.len() {
            if bytes[at] == b'`' {
                spanned = !spanned;
                at += 1;
                continue;
            }
            // a `[[` closed on the same line by `]]`, around a name
            if !spanned
                && bytes[at..].starts_with(b"[[")
                && let Some(close) = line[at + 2..].find("]]")
                && let Some((target, shown)) = wiki_link(&line[at + 2..at + 2 + close])
            {
                let end = at + 2 + close + 2;
                links.push(WikiLink {
                    start: start + at,
                    end: start + end,
                    target,
                    shown,
                });
                at = end;
                continue;
            }
            at += 1;
        }
    }
    links
}

/// Reads one file of a memory folder: a memory, a file that is none, or a memory that can't be a
/// note and why
///
/// # Arguments
///
/// * `text` - The file's text
///
/// # Examples
///
/// ```
/// use reef::memories::{Read, read_memory};
///
/// let file = "---\nname: a-trap\ndescription: A trap\nmetadata:\n  type: project\n---\nSee [[b-run]].\n";
/// let Read::Memory(memory) = read_memory(file) else { panic!("a memory") };
/// assert_eq!(memory.note.note_type, "finding");
/// assert_eq!(memory.targets, ["b-run"]);
/// assert_eq!(read_memory("- [A trap](a-trap.md)\n"), Read::NotAMemory);
/// ```
pub fn read_memory(text: &str) -> Read {
    // a file with no frontmatter is no memory, as Claude Code's index isn't
    let Some(fm) = split_frontmatter(text) else {
        return Read::NotAMemory;
    };
    let keys: MemoryKeys = match serde_yaml_ng::from_str(fm.yaml) {
        Ok(keys) => keys,
        Err(error) => return Read::Skipped(format!("its frontmatter doesn't read: {error}")),
    };
    // nor is one that names nothing
    let Some(written) = keys.name else {
        return Read::NotAMemory;
    };
    // a name a note can have
    let name = slug(&written);
    if check_note_name(&name).is_err() {
        return Read::Skipped(format!("its name `{written}` makes no note's name"));
    }
    // a type that is a memory's or a note's, where Claude Code writes it now or wrote it before
    let Some(written_type) = keys.metadata.memory_type.or(keys.memory_type) else {
        return Read::Skipped("it names no type".to_string());
    };
    let Some(note_type) = note_type(&written_type) else {
        return Read::Skipped(format!(
            "its type `{written_type}` is neither a memory's (user, feedback, project, \
             reference) nor a note's"
        ));
    };
    // one line to describe it, which a note must have
    let description = keys
        .description
        .unwrap_or_default()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    if description.is_empty() {
        return Read::Skipped("it has no description, the one line a note's listing shows".into());
    }
    // its body less the blank lines after its frontmatter, and the memories it links, once each
    let body = fm.body.trim_start_matches(['\n', '\r']).to_string();
    let mut targets: Vec<String> = Vec::new();
    for link in wiki_links(&body) {
        if link.target != name && !targets.contains(&link.target) {
            targets.push(link.target);
        }
    }
    Read::Memory(Memory {
        note: NoteSpec {
            name,
            note_type: note_type.to_string(),
            description,
            body,
            ..NoteSpec::default()
        },
        targets,
    })
}

/// A memory as the note it becomes, its links settled: each `[[name]]` naming a note it may
/// link becomes a `note:` link and a markdown link in its body, and each naming none plain text
///
/// Returns the note and the names it dropped.
///
/// # Arguments
///
/// * `memory` - The memory as read
/// * `known` - The name of each note its links may name: the memories brought in with it, and
///   the scope's own
///
/// # Examples
///
/// ```
/// use reef::memories::{Read, read_memory, settle};
/// use std::collections::BTreeSet;
///
/// let file = "---\nname: a\ndescription: A\ntype: project\n---\nSee [[b]] and [[gone]].\n";
/// let Read::Memory(memory) = read_memory(file) else { panic!("a memory") };
/// let (note, dropped) = settle(&memory, &BTreeSet::from(["b".to_string()]));
/// assert_eq!(note.links, ["note:b"]);
/// assert_eq!(note.body, "See [b](note:b) and `gone`.\n");
/// assert_eq!(dropped, ["gone"]);
/// ```
pub fn settle(memory: &Memory, known: &BTreeSet<String>) -> (NoteSpec, Vec<String>) {
    let mut note = memory.note.clone();
    // the links kept, in the order the body names them, and those dropped
    let (kept, dropped): (Vec<&String>, Vec<&String>) = memory
        .targets
        .iter()
        .partition(|target| known.contains(*target));
    note.links = kept
        .iter()
        .map(|target| format!("{NOTE_SCHEME}{target}"))
        .collect();
    // each link in the body as markdown leads to its note, or as plain text where none is
    let body = &memory.note.body;
    let mut written = String::with_capacity(body.len());
    let mut at = 0;
    for link in wiki_links(body) {
        written.push_str(&body[at..link.start]);
        if known.contains(&link.target) || link.target == note.name {
            written.push_str(&format!("[{}]({NOTE_SCHEME}{})", link.shown, link.target));
        } else {
            written.push_str(&format!("`{}`", link.shown));
        }
        at = link.end;
    }
    written.push_str(&body[at..]);
    note.body = written;
    (note, dropped.into_iter().cloned().collect())
}

/// What a memory's note does to the note of its name the scope keeps
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Landing {
    /// The scope has no note of its name
    New,
    /// It goes over the scope's note of its name, at the version read
    Update(u64),
    /// The scope's note of its name says the same, so it isn't put
    Same,
}

impl Landing {
    /// The word a listing leads its line with
    fn word(&self) -> &'static str {
        match self {
            Landing::New => "new",
            Landing::Update(_) => "update",
            Landing::Same => "same",
        }
    }
}

/// Where a memory's note lands beside the note of its name the scope keeps, if it keeps one,
/// keeping that note's `promote` and what it was written against, so bringing a memory in again
/// leaves it be
///
/// # Arguments
///
/// * `note` - The memory's note, settled
/// * `stored` - The scope's own note of its name, if it keeps one
fn landing(note: &mut NoteSpec, stored: Option<&StoredNote>) -> Landing {
    match stored {
        None => Landing::New,
        Some(stored) => {
            note.promote = stored.note.promote;
            // its stamp is the checkout's, never the memory's, so a memory as it was is the same
            note.written = stored.note.written.clone();
            if stored.note == *note {
                Landing::Same
            } else {
                Landing::Update(stored.version)
            }
        }
    }
}

/// Whose notes an import names, as its listing says them: `` `reef/central` ``, `project
/// `reef`` or `your notes`
///
/// # Arguments
///
/// * `of` - Whose notes
fn whose(of: NotesOf<'_>) -> String {
    match of {
        NotesOf::Mine => "your notes".to_string(),
        of => of.to_string(),
    }
}

/// `note` or `notes`, as a count of them says it
///
/// # Arguments
///
/// * `count` - How many notes
fn notes(count: usize) -> &'static str {
    if count == 1 { "note" } else { "notes" }
}

/// A memory folder as read, file by file
#[derive(Debug, Default)]
struct Folder {
    /// Each memory, with its file's name
    memories: Vec<(String, Memory)>,
    /// Each file passed over or skipped, with its name and why
    others: Vec<(String, Read)>,
}

/// Reads every memory file in a folder, by file name: each memory, a name taken twice skipped
///
/// # Arguments
///
/// * `dir` - The memory folder
fn read_folder(dir: &Path) -> anyhow::Result<Folder> {
    // its markdown files, by name
    let entries = std::fs::read_dir(dir)
        .map_err(|error| anyhow::anyhow!("reading memory folder {}: {error}", dir.display()))?;
    let mut files: Vec<String> = Vec::new();
    for entry in entries {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.ends_with(".md") && entry.file_type()?.is_file() {
            files.push(name);
        }
    }
    files.sort();
    // each read, and a memory whose name an earlier file took skipped
    let mut memories: Vec<(String, Memory)> = Vec::new();
    let mut others: Vec<(String, Read)> = Vec::new();
    for file in files {
        let text = std::fs::read_to_string(dir.join(&file))
            .map_err(|error| anyhow::anyhow!("reading memory {file}: {error}"))?;
        match read_memory(&text) {
            Read::Memory(memory) => {
                if let Some((first, _)) = memories
                    .iter()
                    .find(|(_, other)| other.note.name == memory.note.name)
                {
                    let why = format!("its name `{}` is {first}'s too", memory.note.name);
                    others.push((file, Read::Skipped(why)));
                } else {
                    memories.push((file, memory));
                }
            }
            other => others.push((file, other)),
        }
    }
    Ok(Folder { memories, others })
}

/// Lists what bringing a folder of Claude Code's memories in would put, and with `apply` puts it
/// as one batch
///
/// # Arguments
///
/// * `client` - The service's client
/// * `of` - Whose notes to put them in
/// * `dir` - The memory folder
/// * `names` - The memories to bring in, by name or by file, or none for all of them
/// * `apply` - Whether to put them, rather than list them alone
/// * `checkout` - The directory whose checkout stamps each note put, its working directory
/// * `out` - Where to print the listing and what was put
pub async fn import<W: Write>(
    client: &Client,
    of: NotesOf<'_>,
    dir: &Path,
    names: &[String],
    apply: bool,
    checkout: &Path,
    out: &mut W,
) -> anyhow::Result<()> {
    // 1. the folder's memories, and the files that are none or can't be notes
    let Folder { memories, others } = read_folder(dir)?;
    // 2. those chosen: every one named, each by its name or its file, or all of them
    let mut chosen: Vec<&(String, Memory)> = Vec::new();
    for name in names {
        let found = memories.iter().find(|(file, memory)| {
            memory.note.name == slug(name) || file == name || file.strip_suffix(".md") == Some(name)
        });
        match found {
            Some(found) if !chosen.contains(&found) => chosen.push(found),
            Some(_) => {}
            None => {
                let held: Vec<&str> = memories.iter().map(|(_, m)| m.note.name.as_str()).collect();
                anyhow::bail!(
                    "{} holds no memory `{name}`: it holds {}",
                    dir.display(),
                    if held.is_empty() {
                        "none".to_string()
                    } else {
                        held.join(", ")
                    }
                );
            }
        }
    }
    if names.is_empty() {
        chosen = memories.iter().collect();
    }
    chosen.sort_by(|a, b| a.1.note.name.cmp(&b.1.note.name));
    // 3. the scope's notes as they stand: its own, which a memory may go over, and those its
    // links may name, a plan's own and its project's but never a user's
    let mut listing = listing(client, of).await?;
    let scope = of.scope();
    let linkable = |stored: &StoredNote| match scope {
        NoteScope::Plan => stored.scope != NoteScope::Mine,
        _ => stored.scope == scope,
    };
    let mut known: BTreeSet<String> = listing
        .notes
        .iter()
        .filter(|stored| linkable(stored))
        .map(|stored| stored.note.name.clone())
        .collect();
    known.extend(chosen.iter().map(|(_, memory)| memory.note.name.clone()));
    listing.notes.retain(|stored| stored.scope == scope);
    let own: BTreeMap<&str, &StoredNote> = listing
        .notes
        .iter()
        .map(|stored| (stored.note.name.as_str(), stored))
        .collect();
    // 4. each chosen memory as its note, where it lands, and the links it drops
    let mut edits: Vec<NoteEdit> = Vec::new();
    let mut lines = String::new();
    let mut drops = String::new();
    for (_, memory) in &chosen {
        let (mut note, dropped) = settle(memory, &known);
        let stored = own.get(note.name.as_str()).copied();
        let landing = landing(&mut note, stored);
        let at = match landing {
            Landing::Update(version) => format!(" over version {version}"),
            _ => String::new(),
        };
        lines.push_str(&format!(
            "{} {} ({}){at}: {}\n",
            landing.word(),
            note.name,
            note.note_type,
            note.description
        ));
        for target in dropped {
            drops.push_str(&format!(
                "drops [[{target}]] from {}: no memory brought in and no note it may link has \
                 that name\n",
                note.name
            ));
        }
        // a new note or one that changed is put, at the version read, stamped at this checkout
        if !matches!(landing, Landing::Same) {
            note.written = crate::note::stamp(checkout, &note)?;
        }
        match landing {
            Landing::New => edits.push(NoteEdit::Put { note, read: None }),
            Landing::Update(read) => edits.push(NoteEdit::Put {
                note,
                read: Some(read),
            }),
            Landing::Same => {}
        }
    }
    // 5. listed: each memory, the links dropped, and the files skipped or passed over
    out.write_all(lines.as_bytes())?;
    out.write_all(drops.as_bytes())?;
    for (file, read) in &others {
        match read {
            Read::Skipped(why) => writeln!(out, "skips {file}: {why}")?,
            Read::NotAMemory => writeln!(out, "passes over {file}: it has no memory's name")?,
            Read::Memory(_) => {}
        }
    }
    // 6. and put as one batch only when asked
    if edits.is_empty() {
        writeln!(out, "nothing to put in {}", whose(of))?;
        return Ok(());
    }
    let count = edits.len();
    if !apply {
        writeln!(
            out,
            "{count} {} to put in {}: --apply puts them as one batch",
            notes(count),
            whose(of)
        )?;
        return Ok(());
    }
    let edited = client
        .edit_notes(of, &NoteEdits { edits })
        .await?
        .ok_or_else(|| {
            anyhow::anyhow!(
                "this reef-serve takes no batch of notes: it needs upgrading to bring memories in"
            )
        })?;
    match edited {
        NotesEdited::Applied { versions } => {
            let put: Vec<String> = versions
                .iter()
                .map(|(name, version)| format!("{name} at version {}", version.unwrap_or(0)))
                .collect();
            writeln!(
                out,
                "put {count} {} in {} as one batch: {}",
                notes(count),
                whose(of),
                put.join(", ")
            )?;
            Ok(())
        }
        // a note moved since it was read, so nothing was written
        NotesEdited::Stale { name, refusal } => anyhow::bail!(
            "the batch was refused, since note `{name}` of {} is not as it was read: {refusal}: \
             run the import again to read it as it stands",
            whose(of)
        ),
        // check's own messages, one a line
        NotesEdited::Refused(problems) => {
            let lines: Vec<String> = problems
                .iter()
                .map(|problem| format!("  {problem}"))
                .collect();
            anyhow::bail!(
                "the batch was refused, since it would add these problems to {}:\n{}",
                whose(of),
                lines.join("\n")
            )
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Landing, Read, landing, note_type, read_memory, settle, wiki_links};
    use reef_api::{NoteScope, StoredNote};
    use reef_model::NoteSpec;
    use std::collections::BTreeSet;

    /// A memory as Claude Code writes it now: its type under `metadata`, with its own keys
    const MEMORY: &str = "---
name: schema-pins
description: \"reef's schema id is pinned in three tests,
  not one\"
metadata:
  node_type: memory
  type: project
  originSessionId: 8c53ae33
  modified: 2026-12-01T05:27:15.995Z
---

A new table moves the pinned schema id in three places.

Related: [[central-tests-from-central]], [[Rustfmt Scope|formatting]] and [[left-behind]].
";

    /// Read a file that must be a memory
    ///
    /// # Arguments
    ///
    /// * `text` - The file's text
    fn memory(text: &str) -> super::Memory {
        match read_memory(text) {
            Read::Memory(memory) => memory,
            other => panic!("not a memory: {other:?}"),
        }
    }

    /// A memory's name, description, `metadata.type` and `[[links]]` become a note's name,
    /// description, type and links
    #[test]
    fn a_memory_becomes_a_note() {
        let read = memory(MEMORY);
        // its name, its description on one line and its type made a note's
        assert_eq!(read.note.name, "schema-pins");
        assert_eq!(
            read.note.description,
            "reef's schema id is pinned in three tests, not one"
        );
        assert_eq!(read.note.note_type, "finding");
        // and the memories it links, each made kebab-case, once each
        assert_eq!(
            read.targets,
            ["central-tests-from-central", "rustfmt-scope", "left-behind"]
        );
        // which become links where the memory is brought in or the scope has the note
        let known = BTreeSet::from([
            "central-tests-from-central".to_string(),
            "rustfmt-scope".to_string(),
        ]);
        let (note, dropped) = settle(&read, &known);
        assert_eq!(
            note.links,
            ["note:central-tests-from-central", "note:rustfmt-scope"]
        );
        assert_eq!(dropped, ["left-behind"]);
        // its body less the blank line after its frontmatter, each link markdown leading to its
        // note, or plain text where none is
        assert_eq!(
            note.body,
            "A new table moves the pinned schema id in three places.\n\nRelated: \
             [central-tests-from-central](note:central-tests-from-central), \
             [formatting](note:rustfmt-scope) and `left-behind`.\n"
        );
        // and Claude Code's own keys left out
        assert!(!note.promote);
        assert_eq!(
            note,
            NoteSpec {
                name: "schema-pins".to_string(),
                note_type: "finding".to_string(),
                description: note.description.clone(),
                links: note.links.clone(),
                promote: false,
                body: note.body.clone(),
                written: None,
            }
        );
    }

    /// Claude's four types become notes' types, a note's own type is kept, and an older memory's
    /// top-level type is read too
    #[test]
    fn claudes_types_map_to_notes_types() {
        // each of Claude's types
        for (claudes, notes) in [
            ("user", "feedback"),
            ("feedback", "feedback"),
            ("project", "finding"),
            ("reference", "reference"),
        ] {
            assert_eq!(note_type(claudes), Some(notes), "{claudes}");
        }
        // and each of a note's own, as written
        for own in reef_model::NOTE_TYPES {
            assert_eq!(note_type(own), Some(own));
        }
        assert_eq!(note_type("idea"), None);
        // an older memory writes its type at the top
        let older = memory("---\nname: Disk space\ndescription: d\ntype: user\n---\nb\n");
        assert_eq!(
            (older.note.name.as_str(), older.note.note_type.as_str()),
            ("disk-space", "feedback")
        );
        // and `metadata.type` wins over it where both are written
        let both =
            memory("---\nname: a\ndescription: d\ntype: user\nmetadata:\n  type: gotcha\n---\n");
        assert_eq!(both.note.note_type, "gotcha");
    }

    /// Claude Code's index and other files with no memory's keys are passed over, and a memory
    /// that can't be a note is skipped with why
    #[test]
    fn files_without_a_memorys_keys_are_passed_over() {
        // the index, and frontmatter naming nothing
        let index = "- [rustfmt scope](rustfmt-scope.md) — never `cargo fmt`\n";
        assert_eq!(read_memory(index), Read::NotAMemory);
        assert_eq!(read_memory("---\ntitle: a\n---\nb\n"), Read::NotAMemory);
        // a type that is neither a memory's nor a note's
        let Read::Skipped(why) = read_memory("---\nname: a\ndescription: d\ntype: idea\n---\n")
        else {
            panic!("an unknown type is skipped");
        };
        assert!(why.contains("`idea`"), "{why}");
        // no type, no description, or a name that makes no note's name
        for (file, said) in [
            ("---\nname: a\ndescription: d\n---\n", "no type"),
            ("---\nname: a\ntype: project\n---\n", "no description"),
            (
                "---\nname: '__'\ndescription: d\ntype: project\n---\n",
                "`__`",
            ),
            ("---\nname: [a\n---\n", "doesn't read"),
        ] {
            let Read::Skipped(why) = read_memory(file) else {
                panic!("{file} is skipped");
            };
            assert!(why.contains(said), "{file}: {why}");
        }
    }

    /// A link to a memory left behind is dropped, and text in code, or no name, is no link
    #[test]
    fn links_to_memories_left_behind_are_dropped() {
        let body =
            "See [[a]], `[[b]]` and [[c, d]].\n```\n[[e]]\n```\n[[a]] again, and [[a|it]].\n";
        let file = format!("---\nname: n\ndescription: d\ntype: project\n---\n{body}");
        let read = memory(&file);
        // only `a` is linked, once, while code and a list link nothing
        assert_eq!(read.targets, ["a"]);
        assert_eq!(wiki_links(body).len(), 3);
        // left behind, every mention of it is plain text
        let (note, dropped) = settle(&read, &BTreeSet::new());
        assert!(note.links.is_empty());
        assert_eq!(dropped, ["a"]);
        assert_eq!(
            note.body,
            "See `a`, `[[b]]` and [[c, d]].\n```\n[[e]]\n```\n`a` again, and `it`.\n"
        );
    }

    /// A memory brought in again is the same as the note it made, which keeps its `promote`
    #[test]
    fn a_memory_brought_in_again_is_the_same() {
        let (mut note, _) = settle(&memory(MEMORY), &BTreeSet::new());
        assert_eq!(landing(&mut note.clone(), None), Landing::New);
        // the note it made, since flagged to promote
        let stored = StoredNote {
            note: NoteSpec {
                promote: true,
                ..note.clone()
            },
            version: 2,
            scope: NoteScope::Plan,
            stale: Vec::new(),
            flagged: Vec::new(),
        };
        assert_eq!(landing(&mut note, Some(&stored)), Landing::Same);
        assert!(note.promote);
        // while a memory that changed goes over it at the version read
        note.body.push_str("And one more.\n");
        assert_eq!(landing(&mut note, Some(&stored)), Landing::Update(2));
    }
}
