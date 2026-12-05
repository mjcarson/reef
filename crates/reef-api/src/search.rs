//! Search over a project's knowledge, ranked by BM25 (C171)
//!
//! A search is scoped as a read is: a plan's sees its own nodes, pages, decisions and notes, its
//! project's pages and notes, and the asker's own notes, the nearest scope winning a name, while a
//! project's sees every plan's beside the project's and the asker's. Nobody's search finds another
//! user's own notes. Filters narrow which documents may be hits, by scope, node kind, node status,
//! note type and kind of document, and never change a hit's score. Each hit leads with its link,
//! such as `node:C12`, `design/store.md#plans-branches` or `note:<name>`, and carries a snippet of
//! its text around the words it matched.

use crate::note::NoteScope;
use reef_model::kind::KINDS;
use reef_model::{FlaggedTie, NOTE_TYPES, NodeKind, NoteType, PlanName, StaleLink, Status};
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
    /// The one kind of document a hit may be: a node, a doc's section or design choice, a note,
    /// a session's decision, or an item of code (C206)
    #[serde(default, rename = "in", skip_serializing_if = "Option::is_none")]
    pub within: Option<Within>,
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
    /// The one kind of document a hit may be
    pub within: Option<Within>,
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
    /// has the one and only a note the other, so together they find nothing, and so is either
    /// with an `in` that keeps to other documents. Code is kept in no scope, so a `scope` with
    /// `in code` is refused too (C206).
    ///
    /// # Examples
    ///
    /// ```
    /// use reef_api::{SearchQuery, Within};
    ///
    /// let mut query = SearchQuery::new("rows");
    /// query.kind = Some("bug".to_string());
    /// assert_eq!(query.checked().unwrap().node_kind.unwrap().as_str(), "issue");
    /// query.note_type = Some("gotcha".to_string());
    /// assert!(query.checked().is_err());
    /// query.note_type = None;
    /// query.within = Within::parse("notes");
    /// assert!(query.checked().is_err());
    /// assert!(SearchQuery::new(" -- ").checked().is_err());
    /// let mut code = SearchQuery::new("rows");
    /// code.within = Some(Within::Code);
    /// assert!(code.checked().is_ok());
    /// code.scope = Some(reef_api::NoteScope::Project);
    /// assert!(code.checked().is_err());
    /// ```
    pub fn checked(&self) -> Result<Wanted, String> {
        // a word to look for, as the index splits text: a run of letters or digits
        if !self.q.chars().any(char::is_alphanumeric) {
            return Err("a search needs a word to look for".to_string());
        }
        // a kind and a type each one that is known, and not a node's with a note's or another
        // kind of document's
        let (node_kind, note_type) = filters(
            self.kind.as_deref(),
            self.note_type.as_deref(),
            self.status,
            self.within,
        )?;
        // code is kept in no scope, so a scope with it finds nothing (C206)
        if let (Some(scope), Some(Within::Code)) = (self.scope, self.within) {
            return Err(format!(
                "`scope {scope}` keeps to knowledge kept there and `in code` finds code, which is \
                 kept in no scope, so together they find nothing"
            ));
        }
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
            within: self.within,
            limit,
        })
    }
}

/// A search's or a grep's filters of a node's kind and a note's type, each read, or what is wrong
/// with them: a kind or type that names nothing known, or a node's filter with a note's, or with
/// an `in` that keeps to other documents, which together find nothing (C172, C182)
///
/// # Arguments
///
/// * `kind` - The one kind of node a hit may be, as asked
/// * `note_type` - The one type of note a hit may be, as asked
/// * `status` - The one status a node hit may have
/// * `within` - The one kind of document a hit may be
pub(crate) fn filters(
    kind: Option<&str>,
    note_type: Option<&str>,
    status: Option<Status>,
    within: Option<Within>,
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
    let node_filter = node_kind.is_some() || status.is_some();
    if note_type.is_some() && node_filter {
        return Err(
            "`kind` and `status` find nodes and `type` finds notes, so together they find nothing"
                .to_string(),
        );
    }
    // and nor do they with an `in` that keeps to other documents
    if let Some(within) = within {
        if node_filter && within != Within::Nodes {
            return Err(format!(
                "`kind` and `status` find nodes and `in {within}` finds none, so together they find nothing"
            ));
        }
        if note_type.is_some() && within != Within::Notes {
            return Err(format!(
                "`type` finds notes and `in {within}` finds none, so together they find nothing"
            ));
        }
    }
    Ok((node_kind, note_type))
}

/// The one kind of document a search or a grep keeps to: nodes, docs, notes or decisions
/// (C182), or code, which a search alone reads (C206)
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Within {
    /// A plan's nodes
    Nodes,
    /// The docs' page sections and their design choices
    Docs,
    /// The notes
    Notes,
    /// The plans and questions sessions asked approval for on nodes
    Decisions,
    /// The items of the code at the plan's head, which a search lists only when asked (C206)
    Code,
}

impl Within {
    /// Every kind of document, in the order they are offered
    pub const ALL: [Within; 5] = [
        Within::Nodes,
        Within::Docs,
        Within::Notes,
        Within::Decisions,
        Within::Code,
    ];

    /// The kinds of a project's knowledge, which a search with no `in` reads and the plan bar
    /// offers: every kind but code (C206)
    pub const KNOWLEDGE: [Within; 4] = [
        Within::Nodes,
        Within::Docs,
        Within::Notes,
        Within::Decisions,
    ];

    /// Its name, as `in` writes it
    pub fn as_str(self) -> &'static str {
        match self {
            Within::Nodes => "nodes",
            Within::Docs => "docs",
            Within::Notes => "notes",
            Within::Decisions => "decisions",
            Within::Code => "code",
        }
    }

    /// The kind of document a name names, or `None` for a name that is none
    ///
    /// # Arguments
    ///
    /// * `name` - The name, as `in` writes it
    ///
    /// # Examples
    ///
    /// ```
    /// use reef_api::Within;
    ///
    /// assert_eq!(Within::parse("docs"), Some(Within::Docs));
    /// assert_eq!(Within::parse("pages"), None);
    /// ```
    pub fn parse(name: &str) -> Option<Within> {
        Within::ALL
            .into_iter()
            .find(|within| within.as_str() == name)
    }

    /// Whether a hit of a kind is one of these documents
    ///
    /// # Arguments
    ///
    /// * `kind` - What the hit is
    ///
    /// # Examples
    ///
    /// ```
    /// use reef_api::{HitKind, Within};
    ///
    /// assert!(Within::Docs.admits(HitKind::Choice));
    /// assert!(!Within::Nodes.admits(HitKind::Decision));
    /// assert!(Within::Code.admits(HitKind::Code));
    /// ```
    pub fn admits(self, kind: HitKind) -> bool {
        match self {
            Within::Nodes => kind == HitKind::Node,
            Within::Docs => matches!(kind, HitKind::Section | HitKind::Choice),
            Within::Notes => kind == HitKind::Note,
            Within::Decisions => kind == HitKind::Decision,
            Within::Code => kind == HitKind::Code,
        }
    }
}

impl std::fmt::Display for Within {
    /// Writes its name, as `in` writes it
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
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
    /// An item of the code at the plan's head, `code:<file>::<name>`, or `code:<file>` for a
    /// file's own module (C206)
    Code,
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
    /// Each `code:` tie of a note or a page's section whose item changed, went or moved since it
    /// was stamped, so it may no longer hold (C188)
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub flagged: Vec<FlaggedTie>,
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
            flagged: Vec::new(),
        };
        let json = serde_json::to_string(&hit).unwrap();
        assert!(!json.contains("plan"), "{json}");
        assert_eq!(serde_json::from_str::<SearchHit>(&json).unwrap(), hit);
    }
}
