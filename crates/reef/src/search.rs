//! reef's search: a project's knowledge ranked by BM25, and by meaning, through the JSON API
//! (C171, C178)
//!
//! ```text
//! reef search <WORDS>... [--all-plans] [--scope S] [--kind K] [--type T] [--status S] [--limit N]
//! ```
//!
//! - **Scoped as a read is.** A plan's search sees its own nodes, page sections, design choices,
//!   session decisions and notes, its project's pages and notes, and your own notes, the nearest
//!   of each name. `--all-plans` sees every plan's, each plan's hit marked with its plan. Nobody
//!   else's own notes are ever a hit.
//! - **Ranked by BM25, titles over bodies.** Words are matched lowercased and stemmed, so
//!   "decisions" finds "decision", and a word in a title outranks the same word in a body.
//! - **And by meaning** (C178), once the service has embedded the project's documents: BM25's
//!   ranking is fused with bge-small's, so a question worded unlike its answer still finds it,
//!   and a hit only its meaning found shows its text's opening.
//! - **Filtered, never rescored.** `--scope`, a node's `--kind` and `--status` and a note's
//!   `--type` narrow which documents may be hits. A node's filters with a note's find nothing, so
//!   together they are refused.
//! - **Each hit leads with its link,** as markdown links it: `node:C12`,
//!   `design/store.md#plans-branches` or `note:<name>`. Its title follows unless the link says it
//!   already, then what it is and where, and under it a snippet of its text with the words it
//!   matched in bold.
//! - **Code, when asked for** (C206): `--in code` ranks the items at the head of the branch the
//!   plan follows instead, each led by its `code:<file>::<name>` link and titled by its kind and
//!   path, a hit no other search lists.
//! - **The MCP tool prints the same,** since it runs the same function.

use reef_api::{NoteScope, SearchHits, SearchOf, SearchQuery, Snippet};
use reef_model::PlanName;
use std::io::Write;

use crate::client::Client;

/// Whose knowledge a search or a grep reads, once picked: one plan's, or every plan of a
/// project's (C172)
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Knowledge {
    /// A plan's own, its project's and the user's own, the nearest of each name
    Plan(PlanName),
    /// Every plan of a project's, its project's and the user's own, by the project's name
    Project(String),
}

impl Knowledge {
    /// Whose knowledge, as a route's path names it
    ///
    /// # Examples
    ///
    /// ```
    /// use reef::search::Knowledge;
    /// use reef_api::SearchOf;
    ///
    /// let every = Knowledge::Project("reef".to_string());
    /// assert_eq!(every.of(), SearchOf::Project("reef"));
    /// ```
    pub fn of(&self) -> SearchOf<'_> {
        match self {
            Knowledge::Plan(plan) => SearchOf::Plan(plan),
            Knowledge::Project(project) => SearchOf::Project(project),
        }
    }
}

/// Searches a plan's knowledge, or every plan of a project's, and prints the hits, best first
///
/// # Arguments
///
/// * `client` - The service's client
/// * `of` - Whose knowledge: a plan's, with its project's and the user's own, or every plan's
/// * `query` - The search's words, filters and limit
/// * `out` - Where to print the hits
pub async fn search<W: Write>(
    client: &Client,
    of: SearchOf<'_>,
    query: &SearchQuery,
    out: &mut W,
) -> anyhow::Result<()> {
    // a search with no word, or a filter that names nothing, is refused before anything is read
    query.checked().map_err(anyhow::Error::msg)?;
    let hits = client.search(of, query).await?.ok_or_else(|| {
        anyhow::anyhow!("this reef-serve can't search: it needs upgrading to search")
    })?;
    let every = matches!(of, SearchOf::Project(_));
    out.write_all(printed(&hits, &query.q, every).as_bytes())?;
    Ok(())
}

/// Hits as `reef search` prints them: each led by its link, then its title unless the link says
/// it, then what it is and where, and its snippet under it, its matched words in bold
///
/// # Arguments
///
/// * `hits` - The hits, best first
/// * `q` - The words searched for, which a search with no hits names
/// * `every` - Whether every plan was searched, so each plan's hit names its plan
///
/// # Examples
///
/// ```
/// use reef_api::{HitKind, NoteScope, SearchHit, SearchHits, Snippet};
/// use reef_model::Status;
///
/// let hit = |link: &str, title: &str, scope, plan: Option<&str>| SearchHit {
///     link: link.into(),
///     kind: HitKind::Node,
///     title: title.into(),
///     scope,
///     plan: plan.map(Into::into),
///     score: 1.0,
///     snippet: Snippet { text: "Rows go out together.".into(), marks: vec![[0, 4]] },
///     node_kind: None,
///     status: None,
///     note_type: None,
///     stale: Vec::new(),
///     flagged: Vec::new(),
/// };
/// let mut node = hit("node:C12", "Feature 12 Rows in batches", NoteScope::Plan, Some("central"));
/// node.status = Some(Status::Done);
/// let mut note = hit("note:a-trap", "a-trap", NoteScope::Mine, None);
/// note.note_type = Some("gotcha".into());
/// let hits = SearchHits { hits: vec![node, note] };
/// assert_eq!(
///     reef::search::printed(&hits, "rows", false),
///     "node:C12  Feature 12 Rows in batches (done)\n  **Rows** go out together.\n\
///      note:a-trap (gotcha, mine)\n  **Rows** go out together.\n"
/// );
/// assert!(reef::search::printed(&hits, "rows", true).starts_with("node:C12  Feature 12 Rows in batches (done, plan central)\n"));
/// // a note whose linked paths changed or went since it was written says which (C177)
/// let mut stale = hits.clone();
/// stale.hits[1].stale = vec![reef_model::StaleLink { path: "src/a.rs".into(), change: reef_model::LinkChange::Gone }];
/// assert!(reef::search::printed(&stale, "rows", false).contains("note:a-trap (gotcha, mine, stale: src/a.rs gone)\n"));
/// // and a note or a section whose tied code changed since it was stamped, which (C188)
/// let mut flagged = hits.clone();
/// flagged.hits[0].flagged = vec![reef_model::FlaggedTie { link: "code:src/a.rs::f".into(), change: reef_model::TieChange::Gone }];
/// assert!(reef::search::printed(&flagged, "rows", false).starts_with("node:C12  Feature 12 Rows in batches (done, stale: code:src/a.rs::f gone)\n"));
/// assert_eq!(reef::search::printed(&SearchHits::default(), "zebra", false), "nothing matches `zebra`\n");
/// ```
pub fn printed(hits: &SearchHits, q: &str, every: bool) -> String {
    // a search that found nothing says what it looked for
    if hits.hits.is_empty() {
        return format!("nothing matches `{q}`\n");
    }
    let mut text = String::new();
    for hit in &hits.hits {
        // its link, then its title unless the link already says it
        text.push_str(&hit.link);
        if !says(&hit.link, &hit.title) {
            text.push_str("  ");
            text.push_str(&hit.title);
        }
        // what it is: a node's status or a note's type, then where, if not the plan's own
        let mut about: Vec<String> = Vec::new();
        if let Some(status) = hit.status {
            about.push(status.as_str().to_string());
        }
        if let Some(note_type) = &hit.note_type {
            about.push(note_type.clone());
        }
        match (hit.scope, &hit.plan) {
            (NoteScope::Plan, Some(plan)) if every => about.push(format!("plan {plan}")),
            (NoteScope::Plan, _) => (),
            (scope, _) => about.push(scope.to_string()),
        }
        // and a note whose linked paths changed or went since it was written, or a note or a
        // section whose tied code did since it was stamped, which (C177, C188)
        if !hit.stale.is_empty() || !hit.flagged.is_empty() {
            about.push(format!(
                "stale: {}",
                crate::note::stale_paths(&hit.stale, &hit.flagged)
            ));
        }
        if !about.is_empty() {
            text.push_str(&format!(" ({})", about.join(", ")));
        }
        text.push('\n');
        // its snippet under it
        if !hit.snippet.text.is_empty() {
            text.push_str("  ");
            text.push_str(&bold(&hit.snippet));
            text.push('\n');
        }
    }
    text
}

/// Whether a hit's link already says its title: a note's link names it, and a page's text
/// before any heading is titled by its path
///
/// # Arguments
///
/// * `link` - The hit's link
/// * `title` - Its title
fn says(link: &str, title: &str) -> bool {
    link == title || link.strip_prefix("note:") == Some(title)
}

/// A snippet's text with each matched word in markdown's bold
///
/// # Arguments
///
/// * `snippet` - The snippet
fn bold(snippet: &Snippet) -> String {
    let text = &snippet.text;
    let mut out = String::with_capacity(text.len() + snippet.marks.len() * 4);
    let mut at = 0;
    for &[from, to] in &snippet.marks {
        // a mark that doesn't lie on the text, from a service that cut it otherwise, is left
        // unmarked rather than cut mid-character
        if from < at
            || to > text.len()
            || !text.is_char_boundary(from)
            || !text.is_char_boundary(to)
        {
            continue;
        }
        out.push_str(&text[at..from]);
        out.push_str("**");
        out.push_str(&text[from..to]);
        out.push_str("**");
        at = to;
    }
    out.push_str(&text[at..]);
    out
}
