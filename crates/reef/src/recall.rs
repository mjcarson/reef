//! Notes in the loop: what reef knows handed to a session as it works (C175)
//!
//! - **next_task hands a node its notes** ([`for_node`]): first each note the plan reads that
//!   bears on the node, linking it, one of its docs or a repo path its text names, then the best
//!   few notes a search for its title and why finds, each by name and description.
//! - **SessionStart gives the index** ([`for_session`]): every note the session's plan reads, its
//!   own, its project's and the user's, a line each within [`INDEX_CAP`], as Claude Code loads
//!   its own `MEMORY.md`. Where no plan is picked, the project's and the user's.
//!
//! The index keeps no stop words, so a search for a node's title and why is made of its words
//! less English's commonest ([`query_of`]): BM25 scores every shared "the", and without them a
//! note sharing no word that matters is never found.

use reef_api::{
    HitKind, NoteListing, NoteScope, NotesOf, Pane, SEARCH_MAX, SearchHit, SearchOf, SearchQuery,
    StoredNode, StoredNote,
};
use reef_model::{CodeLink, NOTE_TYPES, NodeName, NoteLink, NoteSpec};
use std::collections::HashSet;
use std::path::Path;

use crate::cli::{self, Pick};
use crate::client::Client;
use crate::mcp::loop_plan;
use crate::node::printed_markdown;

/// The most notes a search for a node's title and why adds after those that bear on it
pub const FOUND_MAX: usize = 5;

/// The most bytes the session's index of notes takes, well under the 10,000 characters Claude
/// Code keeps of a hook's context, so the loop's and the skill's lines fit beside it
pub const INDEX_CAP: usize = 6_000;

/// The most characters of a note's description a line shows
pub const DESCRIPTION_CAP: usize = 150;

/// The English words a node's search leaves out, since nearly every text holds them
const STOP_WORDS: &[&str] = &[
    "a", "about", "all", "an", "and", "any", "are", "as", "at", "be", "been", "but", "by", "can",
    "do", "does", "each", "for", "from", "has", "have", "how", "if", "in", "into", "is", "it",
    "its", "no", "nor", "not", "of", "on", "once", "one", "only", "or", "own", "so", "such",
    "than", "that", "the", "their", "them", "then", "there", "these", "they", "this", "those",
    "to", "was", "were", "what", "when", "where", "which", "while", "who", "why", "will", "with",
    "without",
];

/// Whether a note bears on a node: it links the node, a page its docs name, or a repo path its
/// text names
///
/// A page link matches a doc of the same path where either names no heading or both name the
/// same one. A path matches where the node's text names it whole: not inside a longer name, and
/// a directory matches the files under it.
///
/// # Arguments
///
/// * `note` - The note
/// * `node` - The node
/// * `text` - The node's text, as its node file prints it
///
/// # Examples
///
/// ```
/// use reef::recall::bears_on;
/// use reef_api::StoredNode;
/// use reef_model::{NodeSpec, NoteSpec};
///
/// let spec = NodeSpec { id: "C12".into(), docs: vec!["design/store.md#rows".into()], ..NodeSpec::default() };
/// let node = StoredNode { spec, body: "Change `crates/reef/src/note.rs`.\n".into(), order: 0, version: 1 };
/// let text = reef::node::printed_markdown(&node);
/// let linking = |link: &str| NoteSpec { name: "n".into(), links: vec![link.into()], ..NoteSpec::default() };
/// // the node itself, at any heading
/// assert!(bears_on(&linking("node:C12#why"), &node, &text));
/// assert!(!bears_on(&linking("node:C1"), &node, &text));
/// // its doc, the whole page or the same heading
/// assert!(bears_on(&linking("design/store.md"), &node, &text));
/// assert!(bears_on(&linking("design/store.md#rows"), &node, &text));
/// assert!(!bears_on(&linking("design/store.md#ranks"), &node, &text));
/// // a path its text names, or a directory above it, but never a longer name
/// assert!(bears_on(&linking("crates/reef/src/note.rs"), &node, &text));
/// assert!(bears_on(&linking("crates/reef/"), &node, &text));
/// assert!(!bears_on(&linking("src/note.rs"), &node, &text));
/// assert!(!bears_on(&linking("crates/re"), &node, &text));
/// // and an item of code in a file its text names (C187)
/// assert!(bears_on(&linking("code:crates/reef/src/note.rs::put"), &node, &text));
/// assert!(!bears_on(&linking("code:crates/reef/src/page.rs::put"), &node, &text));
/// ```
pub fn bears_on(note: &NoteSpec, node: &StoredNode, text: &str) -> bool {
    note.links.iter().any(|link| match NoteLink::of(link) {
        // the node itself, at any heading of its body
        NoteLink::Node { id, .. } => id == node.spec.id,
        // a page the node's docs name
        NoteLink::Page { path, anchor } => names_page(&node.spec.docs, path, anchor),
        // a file or directory of the repo its text names
        NoteLink::Path(path) => names_path(text, path),
        // an item of code bears as its file does (C187)
        NoteLink::Code(code) => {
            CodeLink::parse(code).is_ok_and(|code| names_path(text, &code.path))
        }
        // another note bears on no node by itself
        NoteLink::Note(_) => false,
    })
}

/// Whether a node's docs name a page, at the heading a note's link names if both name one
///
/// # Arguments
///
/// * `docs` - The node's docs, as it writes them
/// * `path` - The page's path, as the note's link writes it
/// * `anchor` - The heading the note's link names, if it names one
fn names_page(docs: &[String], path: &str, anchor: Option<&str>) -> bool {
    // a path written with or without a leading `./` is the same page
    let path = path.trim_start_matches("./");
    docs.iter().any(|doc| match NoteLink::of(doc) {
        // the same page, at the same heading or where either names none
        NoteLink::Page {
            path: doc_path,
            anchor: doc_anchor,
        } => {
            doc_path.trim_start_matches("./") == path
                && match (anchor, doc_anchor) {
                    (Some(anchor), Some(doc_anchor)) => anchor == doc_anchor,
                    _ => true,
                }
        }
        // a doc that isn't a page names none
        _ => false,
    })
}

/// Whether a text names a repo path whole: not inside a longer name, a directory matching the
/// files under it
///
/// # Arguments
///
/// * `text` - The node's text
/// * `path` - The path, as the note's link writes it
fn names_path(text: &str, path: &str) -> bool {
    // a path written with a leading `./` or a trailing `/` is the same path
    let path = path.trim_start_matches("./").trim_end_matches('/');
    if path.is_empty() {
        return false;
    }
    // each place the text holds it, judged by the characters either side
    text.match_indices(path).any(|(at, _)| {
        // nothing of a path before it, so it starts a path rather than ends a longer one
        let before = text[..at].chars().next_back();
        let starts = !before.is_some_and(|c| c.is_alphanumeric() || "_-./".contains(c));
        // and no more of a name after it, though a `/` or an extension may follow
        let after = text[at + path.len()..].chars().next();
        let ends = !after.is_some_and(|c| c.is_alphanumeric() || "_-".contains(c));
        starts && ends
    })
}

/// The words a node's title and why are searched for, each once, less English's commonest and
/// any one letter long, or `None` where none is left
///
/// # Arguments
///
/// * `title` - The node's title
/// * `why` - Its why, if it writes one
///
/// # Examples
///
/// ```
/// use reef::recall::query_of;
///
/// assert_eq!(
///     query_of("Notes in the loop", Some("An agent knows nothing a past session learned.")).as_deref(),
///     Some("notes loop agent knows nothing past session learned")
/// );
/// assert_eq!(query_of("The one", None), None);
/// ```
pub fn query_of(title: &str, why: Option<&str>) -> Option<String> {
    // every word of both, lowercased, as the index splits text
    let mut words: Vec<String> = Vec::new();
    for text in std::iter::once(title).chain(why) {
        for word in text.split(|c: char| !c.is_alphanumeric()) {
            let word = word.to_lowercase();
            // a letter alone, or a word nearly every text holds, finds nothing worth listing
            if word.chars().count() < 2 || STOP_WORDS.contains(&word.as_str()) {
                continue;
            }
            // and each word once
            if !words.contains(&word) {
                words.push(word);
            }
        }
    }
    (!words.is_empty()).then(|| words.join(" "))
}

/// Cuts a text at a number of characters, with `…` where it goes on
///
/// # Arguments
///
/// * `text` - The text
/// * `cap` - The most characters to keep, `…` among them
fn cut(text: &str, cap: usize) -> String {
    // a text that fits is kept whole
    if text.chars().count() <= cap {
        return text.to_string();
    }
    // else its first characters, less any space they end on, and `…`
    let kept: String = text.chars().take(cap.saturating_sub(1)).collect();
    format!("{}…", kept.trim_end())
}

/// A note as a line of a list: its name, its type, any wider scope and whether it may be stale,
/// then its description, cut at [`DESCRIPTION_CAP`] characters
///
/// # Arguments
///
/// * `stored` - The note
///
/// # Examples
///
/// ```
/// use reef::recall::line;
/// use reef_api::{NoteScope, StoredNote};
/// use reef_model::NoteSpec;
///
/// let note = NoteSpec { name: "schema-pins".into(), note_type: "gotcha".into(), description: "A new table moves the pins".into(), ..NoteSpec::default() };
/// let stored = StoredNote { note, version: 1, scope: NoteScope::Project, stale: Vec::new(), flagged: Vec::new() };
/// assert_eq!(line(&stored), "- schema-pins (gotcha, project): A new table moves the pins");
/// // one whose linked paths changed since it was written may no longer hold (C177)
/// let changed = reef_model::StaleLink { path: "src/schema.rs".into(), change: reef_model::LinkChange::Changed };
/// let stale = StoredNote { scope: NoteScope::Plan, stale: vec![changed], ..stored };
/// assert_eq!(line(&stale), "- schema-pins (gotcha, stale): A new table moves the pins");
/// // and so may one whose tied code changed since (C188)
/// let gone = reef_model::FlaggedTie { link: "code:src/schema.rs::TABLES".into(), change: reef_model::TieChange::Gone };
/// let flagged = StoredNote { stale: Vec::new(), flagged: vec![gone], ..stale };
/// assert_eq!(line(&flagged), "- schema-pins (gotcha, stale): A new table moves the pins");
/// ```
pub fn line(stored: &StoredNote) -> String {
    // a note kept wider than its plan says where
    let scope = match stored.scope {
        NoteScope::Plan => String::new(),
        scope => format!(", {scope}"),
    };
    // and one whose linked paths or tied code changed or went since it was written may no
    // longer hold (C177, C188)
    let scope = match stored.stale.is_empty() && stored.flagged.is_empty() {
        true => scope,
        false => format!("{scope}, stale"),
    };
    let note = &stored.note;
    // then its description, cut short, if it has one
    let description = cut(&note.description, DESCRIPTION_CAP);
    match description.is_empty() {
        true => format!("- {} ({}{scope})", note.name, note.note_type),
        false => format!("- {} ({}{scope}): {description}", note.name, note.note_type),
    }
}

/// The notes next_task hands a node: those that bear on it, by name, then up to [`FOUND_MAX`]
/// more its search found, best first, or nothing where there are none
///
/// # Arguments
///
/// * `listing` - The notes the node's plan reads
/// * `hits` - What a search for its title and why found, best first
/// * `node` - The node
///
/// # Examples
///
/// ```
/// use reef::recall::noted;
/// use reef_api::{HitKind, NoteListing, NoteScope, SearchHit, Snippet, StoredNode, StoredNote};
/// use reef_model::{NodeSpec, NoteSpec};
///
/// let note = |name: &str, links: &[&str]| StoredNote {
///     note: NoteSpec { name: name.into(), note_type: "gotcha".into(), description: format!("About {name}"), links: links.iter().map(|link| link.to_string()).collect(), ..NoteSpec::default() },
///     version: 1,
///     scope: NoteScope::Plan,
///     stale: Vec::new(),
///     flagged: Vec::new(),
/// };
/// let hit = |name: &str| SearchHit { link: format!("note:{name}"), kind: HitKind::Note, title: name.into(), scope: NoteScope::Plan, plan: None, score: 1.0, snippet: Snippet::default(), node_kind: None, status: None, note_type: None, stale: Vec::new(), flagged: Vec::new() };
/// let listing = NoteListing { notes: vec![note("a", &["node:C1"]), note("b", &[]), note("c", &[])] };
/// let node = StoredNode { spec: NodeSpec { id: "C1".into(), ..NodeSpec::default() }, body: String::new(), order: 0, version: 1 };
/// // the note linking it first, then what the search found, less what is listed already
/// assert_eq!(
///     noted(&listing, &[hit("c"), hit("a")], &node),
///     "Notes that bear on it, linking it, its docs or a path it names (1):\n- a (gotcha): About a\n\
///      Notes its title and why find (1):\n- c (gotcha): About c\n\
///      Read one with reef's notes tool by its name, or `reef note get <NAME>`.\n"
/// );
/// // and nothing at all says nothing
/// assert_eq!(noted(&listing, &[], &StoredNode { spec: NodeSpec { id: "C2".into(), ..NodeSpec::default() }, ..node }), "");
/// ```
pub fn noted(listing: &NoteListing, hits: &[SearchHit], node: &StoredNode) -> String {
    // the notes that bear on it, in name order as the listing keeps them
    let text = printed_markdown(node);
    let bearing: Vec<&StoredNote> = listing
        .notes
        .iter()
        .filter(|stored| bears_on(&stored.note, node, &text))
        .collect();
    // then the notes its search found, best first, each once and none listed already
    let mut seen: HashSet<&str> = bearing
        .iter()
        .map(|stored| stored.note.name.as_str())
        .collect();
    let found: Vec<&StoredNote> = hits
        .iter()
        .filter(|hit| hit.kind == HitKind::Note)
        .filter_map(|hit| hit.link.strip_prefix("note:"))
        .filter(|name| seen.insert(*name))
        .filter_map(|name| listing.notes.iter().find(|stored| stored.note.name == name))
        .take(FOUND_MAX)
        .collect();
    // nothing to hand out says nothing
    if bearing.is_empty() && found.is_empty() {
        return String::new();
    }
    // each part that has any, a note a line
    let mut said = String::new();
    let parts = [
        (
            "Notes that bear on it, linking it, its docs or a path it names",
            bearing,
        ),
        ("Notes its title and why find", found),
    ];
    for (head, notes) in parts {
        if notes.is_empty() {
            continue;
        }
        said.push_str(&format!("{head} ({}):\n", notes.len()));
        for stored in notes {
            said.push_str(&line(stored));
            said.push('\n');
        }
    }
    // and how to read one whole
    said.push_str("Read one with reef's notes tool by its name, or `reef note get <NAME>`.\n");
    said
}

/// The notes next_task hands a node, as [`noted`] says them, or nothing from a service that
/// keeps no notes
///
/// # Arguments
///
/// * `client` - The service's client
/// * `node` - The node's full name
/// * `stored` - The node as it was read
pub async fn for_node(
    client: &Client,
    node: &NodeName,
    stored: &StoredNode,
) -> anyhow::Result<String> {
    // the notes its plan reads, its own, its project's and the user's
    let Some(listing) = client.notes(NotesOf::Plan(&node.plan)).await? else {
        return Ok(String::new());
    };
    // with none, nothing bears on it and a search finds none
    if listing.notes.is_empty() {
        return Ok(String::new());
    }
    // the plan's knowledge searched for its title and why, its notes among its nodes and pages,
    // so as many hits as a search gives
    let title = stored.spec.title.as_deref().unwrap_or(&stored.spec.id);
    let why = stored
        .spec
        .description
        .as_ref()
        .and_then(|description| description.why.as_deref());
    let hits = match query_of(title, why) {
        Some(q) => {
            let query = SearchQuery {
                q,
                limit: Some(SEARCH_MAX),
                ..SearchQuery::default()
            };
            // a service older than search finds nothing
            client
                .search(SearchOf::Plan(&node.plan), &query)
                .await?
                .map(|found| found.hits)
                .unwrap_or_default()
        }
        None => Vec::new(),
    };
    Ok(noted(&listing, &hits, stored))
}

/// Where a note's type falls in the reference's order, any other type after them all
///
/// # Arguments
///
/// * `note_type` - The note's type
fn type_rank(note_type: &str) -> usize {
    NOTE_TYPES
        .iter()
        .position(|known| *known == note_type)
        .unwrap_or(NOTE_TYPES.len())
}

/// The index of notes a session starts with: a lead naming whose they are and how to read one,
/// then a line each by type in the reference's order and by name, cut before [`INDEX_CAP`] bytes
/// with how many more there are, or nothing for no notes
///
/// # Arguments
///
/// * `notes` - The notes
/// * `whose` - Whose notes they are, as the lead names them, such as "the plan `reef/central`,
///   its project and you"
///
/// # Examples
///
/// ```
/// use reef::recall::{INDEX_CAP, index};
/// use reef_api::{NoteScope, StoredNote};
/// use reef_model::NoteSpec;
///
/// let note = |name: &str, note_type: &str| StoredNote {
///     note: NoteSpec { name: name.into(), note_type: note_type.into(), description: "x".repeat(140), ..NoteSpec::default() },
///     version: 1,
///     scope: NoteScope::Plan,
///     stale: Vec::new(),
///     flagged: Vec::new(),
/// };
/// // gotchas before recipes, whatever their names
/// let text = index(&[note("a-run", "recipe"), note("b-trap", "gotcha")], "you");
/// assert!(text.find("- b-trap").unwrap() < text.find("- a-run").unwrap());
/// // and many are cut short, saying how many more there are
/// let many: Vec<StoredNote> = (0..100).map(|n| note(&format!("n{n:03}"), "gotcha")).collect();
/// let text = index(&many, "you");
/// assert!(text.len() <= INDEX_CAP, "{}", text.len());
/// assert!(text.contains(" more: reef's notes tool lists every one"));
/// // one is a note, and none no index at all
/// assert!(index(&many[..1], "you").starts_with("reef keeps 1 note for you: "));
/// assert_eq!(index(&[], "you"), "");
/// ```
pub fn index(notes: &[StoredNote], whose: &str) -> String {
    // no notes, no index
    if notes.is_empty() {
        return String::new();
    }
    // by type in the reference's order, then by name
    let mut sorted: Vec<&StoredNote> = notes.iter().collect();
    sorted.sort_by(|a, b| {
        (type_rank(&a.note.note_type), &a.note.name)
            .cmp(&(type_rank(&b.note.note_type), &b.note.name))
    });
    // a lead saying how many, what they are and how to read one
    let count = match notes.len() {
        1 => "1 note".to_string(),
        many => format!("{many} notes"),
    };
    let mut text = format!(
        "reef keeps {count} for {whose}: what past sessions and people learned, a line each. Read \
         one whole with reef's notes tool by its name (`reef note get <NAME>`) before relying on \
         it, and search them with its search tool.\n"
    );
    // a line each while they fit, leaving room to say how many more there are
    let room = INDEX_CAP.saturating_sub(64);
    let mut shown = 0;
    for stored in &sorted {
        let line = line(stored);
        if text.len() + line.len() + 1 > room {
            break;
        }
        text.push_str(&line);
        text.push('\n');
        shown += 1;
    }
    // and how many were left out
    if shown < sorted.len() {
        text.push_str(&format!(
            "…and {} more: reef's notes tool lists every one.\n",
            sorted.len() - shown
        ));
    }
    text
}

/// The index of notes a session in a pane starts with: every note its plan reads, the plan of
/// its pane's loop or the one its checkout picks, else its project's and the user's own, or
/// `None` where there are none or the service keeps none
///
/// # Arguments
///
/// * `client` - The service's client
/// * `cwd` - The session's working directory
/// * `pane` - The pane it runs in
pub async fn for_session(
    client: &Client,
    cwd: &Path,
    pane: &Pane,
) -> anyhow::Result<Option<String>> {
    // the project its checkout is of
    let project = cli::picked(client, cwd, &Pick::default()).await?;
    // the plan its loop is held to, else the one its checkout picks, if any does
    let loops = client.loops().await?;
    let held = loop_plan(&loops, pane, &project.name);
    let plan = cli::plan_in(client, cwd, project.clone(), held.as_deref())
        .await
        .ok();
    let (notes, whose) = match &plan {
        // every note the plan reads, its own, its project's and the user's
        Some(plan) => {
            let Some(listing) = client.notes(NotesOf::Plan(plan)).await? else {
                return Ok(None);
            };
            let whose = format!("the plan `{plan}`, its project and you");
            (listing.notes, whose)
        }
        // else the project's, then the user's own that no project note's name hides
        None => {
            let Some(listing) = client.notes(NotesOf::Project(&project.name)).await? else {
                return Ok(None);
            };
            let mut notes = listing.notes;
            // the user's own need them signed in, so a failed read adds none
            let mine = client.notes(NotesOf::Mine).await.ok().flatten();
            for stored in mine.map(|mine| mine.notes).unwrap_or_default() {
                if !notes.iter().any(|kept| kept.note.name == stored.note.name) {
                    notes.push(stored);
                }
            }
            let whose = format!("project `{}` and you", project.name);
            (notes, whose)
        }
    };
    // a line each, or nothing for none
    let text = index(&notes, &whose);
    Ok((!text.is_empty()).then_some(text))
}
