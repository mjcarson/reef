//! Search over a project's knowledge, ranked by BM25 (C171)
//!
//! A search is scoped as a read is: a plan's sees its own nodes, pages, decisions and notes, its
//! project's pages and notes, and the asker's own notes, the nearest scope winning a name, while a
//! project's sees every plan's beside the project's and the asker's. Nobody's search finds another
//! user's own notes. Filters narrow which documents may be hits, by scope, node kind, node status
//! and note type, and never change a hit's score. Each hit leads with its link, such as
//! `node:C12`, `design/store.md#plans-branches` or `note:<name>`, and carries a snippet of its text
//! around the words it matched.

use crate::note::NoteScope;
use reef_model::kind::KINDS;
use reef_model::{NOTE_TYPES, NodeKind, NoteType, PlanName, StaleLink, Status};
use serde::{Deserialize, Serialize};

/// How many hits a search returns when it names no limit
pub const SEARCH_LIMIT: usize = 10;

/// The most hits a search may ask for
pub const SEARCH_MAX: usize = 100;

/// Whose knowledge a search reads: one plan's, with its project's and the asker's, or every plan
/// of a project's
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SearchOf<'a> {
    /// A plan's own, its project's and the asker's own, the nearest of each name
    Plan(&'a PlanName),
    /// Every plan of a project's, its project's and the asker's own
    Project(&'a str),
}

/// A search: its words, its filters and how many hits it wants, as a route's query takes them
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct SearchQuery {
    /// The words to look for, matched lowercased and stemmed, so "decisions" finds "decision"
    pub q: String,
    /// The one scope a hit may be kept in: a plan's own, the project's, or the asker's own
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scope: Option<NoteScope>,
    /// The one kind of node a hit may be, which only a node is, such as `feature`
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
    /// The one type of note a hit may be, which only a note is, such as `gotcha`
    #[serde(default, rename = "type", skip_serializing_if = "Option::is_none")]
    pub note_type: Option<String>,
    /// The one status a hit may have written, which only a node has; an unwritten one is to do
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<Status>,
    /// How many hits to return at most, from 1 to [`SEARCH_MAX`], else [`SEARCH_LIMIT`]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit: Option<usize>,
}

/// A search's filters and limit, each read and checked
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Wanted {
    /// The one scope a hit may be kept in
    pub scope: Option<NoteScope>,
    /// The one kind of node a hit may be
    pub node_kind: Option<NodeKind>,
    /// The one type of note a hit may be
    pub note_type: Option<NoteType>,
    /// The one status a node hit may have
    pub status: Option<Status>,
    /// How many hits to return at most
    pub limit: usize,
}

impl SearchQuery {
    /// A search for some words, with no filter and the default limit
    ///
    /// # Arguments
    ///
    /// * `q` - The words to look for
    ///
    /// # Examples
    ///
    /// ```
    /// use reef_api::SearchQuery;
    ///
    /// let query = SearchQuery::new("design choices");
    /// assert_eq!(query.q, "design choices");
    /// assert_eq!(query.checked().unwrap().limit, reef_api::SEARCH_LIMIT);
    /// ```
    pub fn new<T: Into<String>>(q: T) -> Self {
        SearchQuery {
            q: q.into(),
            ..SearchQuery::default()
        }
    }

    /// Its filters and limit, read and checked, or what is wrong with them
    ///
    /// A search needs a word to look for, each filter a value it knows, and a limit from 1 to
    /// [`SEARCH_MAX`]. A node's kind or status with a note's type is refused, since only a node
    /// has the one and only a note the other, so together they find nothing.
    ///
    /// # Examples
    ///
    /// ```
    /// use reef_api::SearchQuery;
    ///
    /// let mut query = SearchQuery::new("rows");
    /// query.kind = Some("bug".to_string());
    /// assert_eq!(query.checked().unwrap().node_kind.unwrap().as_str(), "issue");
    /// query.note_type = Some("gotcha".to_string());
    /// assert!(query.checked().is_err());
    /// assert!(SearchQuery::new(" -- ").checked().is_err());
    /// ```
    pub fn checked(&self) -> Result<Wanted, String> {
        // a word to look for, as the index splits text: a run of letters or digits
        if !self.q.chars().any(char::is_alphanumeric) {
            return Err("a search needs a word to look for".to_string());
        }
        // a kind and a type each one that is known, and not a node's with a note's
        let (node_kind, note_type) =
            filters(self.kind.as_deref(), self.note_type.as_deref(), self.status)?;
        // and a limit a search may ask for
        let limit = self.limit.unwrap_or(SEARCH_LIMIT);
        if !(1..=SEARCH_MAX).contains(&limit) {
            return Err(format!(
                "a search returns from 1 to {SEARCH_MAX} hits, not {limit}"
            ));
        }
        Ok(Wanted {
            scope: self.scope,
            node_kind,
            note_type,
            status: self.status,
            limit,
        })
    }
}

/// A search's or a grep's filters of a node's kind and a note's type, each read, or what is wrong
/// with them: a kind or type that names nothing known, or a node's filter with a note's, which
/// together find nothing (C172)
///
/// # Arguments
///
/// * `kind` - The one kind of node a hit may be, as asked
/// * `note_type` - The one type of note a hit may be, as asked
/// * `status` - The one status a node hit may have
pub(crate) fn filters(
    kind: Option<&str>,
    note_type: Option<&str>,
    status: Option<Status>,
) -> Result<(Option<NodeKind>, Option<NoteType>), String> {
    // a kind and a type each one that is known
    let node_kind = kind
        .map(|kind| {
            NodeKind::parse(kind)
                .ok_or_else(|| format!("`{kind}` is no node's kind: one of {}", KINDS.join(", ")))
        })
        .transpose()?;
    let note_type = note_type
        .map(|note_type| {
            NoteType::parse(note_type).ok_or_else(|| {
                format!(
                    "`{note_type}` is no note's type: one of {}",
                    NOTE_TYPES.join(", ")
                )
            })
        })
        .transpose()?;
    // a node's filters and a note's together find nothing
    if note_type.is_some() && (node_kind.is_some() || status.is_some()) {
        return Err(
            "`kind` and `status` find nodes and `type` finds notes, so together they find nothing"
                .to_string(),
        );
    }
    Ok((node_kind, note_type))
}

/// What a hit opens
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum HitKind {
    /// A node of a plan, `node:<ID>`
    Node,
    /// A page's section under one heading, `path#anchor`, or its text before any, `path`
    Section,
    /// One bullet of a page section's *Design choices*, `path#anchor:<n>`
    Choice,
    /// A plan or questions a session asked approval for on a node, `node:<ID>#decision-<n>`
    Decision,
    /// A note, `note:<name>`
    Note,
}

/// A few words of a hit's text around what it matched
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Snippet {
    /// The words, on one line, with `…` where the text was cut
    pub text: String,
    /// Each matched word, by its first byte in `text` and the byte after its last
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub marks: Vec<[usize; 2]>,
}

/// One hit of a search
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SearchHit {
    /// What it leads with and opens, such as `node:C12` or `design/store.md#rows`
    pub link: String,
    /// What it is
    pub kind: HitKind,
    /// Its title: a node's name as text lists print it, a section's heading, a choice's bold
    /// lead, a decision's plan's heading, or a note's name
    pub title: String,
    /// Where it is kept: a plan's own, the project's, or the asker's own
    pub scope: NoteScope,
    /// The plan it is kept in, for a plan's own
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plan: Option<String>,
    /// Its score: the sum, over the words it matched and the fields holding them, of BM25
    pub score: f32,
    /// Its text around the words it matched
    pub snippet: Snippet,
    /// A node's kind, as it writes it
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub node_kind: Option<NodeKind>,
    /// A node's status, as it writes it
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<Status>,
    /// A note's type
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note_type: Option<String>,
    /// Each repo path a note links that changed or went since it was written, so it may no
    /// longer hold (C177)
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub stale: Vec<StaleLink>,
}

/// A search's hits, best first
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct SearchHits {
    /// Each hit, best first
    pub hits: Vec<SearchHit>,
}

#[cfg(test)]
mod tests {
    use super::{HitKind, SearchHit, SearchQuery, Snippet};
    use crate::NoteScope;
    use reef_model::Status;

    /// A query's filters are read, and each wrong one is refused saying what it takes
    #[test]
    fn a_query_is_checked() {
        // the default limit, and an alias of a kind read as the kind
        let mut query = SearchQuery::new("index");
        query.kind = Some("bug".to_string());
        query.status = Some(Status::Done);
        let wanted = query.checked().unwrap();
        assert_eq!(wanted.limit, 10);
        assert_eq!(wanted.node_kind.unwrap().as_str(), "issue");
        assert_eq!(wanted.status, Some(Status::Done));
        // no word, an unknown kind or type, a node's filter with a note's, and a limit too big
        let refused = |edit: fn(&mut SearchQuery)| {
            let mut query = SearchQuery::new("index");
            edit(&mut query);
            query.checked().unwrap_err()
        };
        assert_eq!(
            refused(|query| query.q = "?!".to_string()),
            "a search needs a word to look for"
        );
        assert!(refused(|query| query.kind = Some("epic".to_string())).starts_with("`epic`"));
        assert!(refused(|query| query.note_type = Some("tip".to_string())).starts_with("`tip`"));
        assert!(
            refused(|query| {
                query.status = Some(Status::Todo);
                query.note_type = Some("gotcha".to_string());
            })
            .contains("together they find nothing")
        );
        assert_eq!(
            refused(|query| query.limit = Some(101)),
            "a search returns from 1 to 100 hits, not 101"
        );
        assert!(refused(|query| query.limit = Some(0)).ends_with("not 0"));
    }

    /// A hit reads back as written, its empty parts left out
    #[test]
    fn a_hit_reads_back() {
        let hit = SearchHit {
            link: "note:a-trap".to_string(),
            kind: HitKind::Note,
            title: "a-trap".to_string(),
            scope: NoteScope::Mine,
            plan: None,
            score: 1.5,
            snippet: Snippet {
                text: "It bites.".to_string(),
                marks: vec![[3, 8]],
            },
            node_kind: None,
            status: None,
            note_type: Some("gotcha".to_string()),
            stale: Vec::new(),
        };
        let json = serde_json::to_string(&hit).unwrap();
        assert!(!json.contains("plan"), "{json}");
        assert_eq!(serde_json::from_str::<SearchHit>(&json).unwrap(), hit);
    }
}
