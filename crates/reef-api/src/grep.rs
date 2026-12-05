//! Grep over a project's knowledge: a pattern matched line by line, as ripgrep matches (C172)
//!
//! A grep reads the same documents a search ranks, scoped and filtered as a search is, and finds
//! each line of their written text that a regex, or with `fixed_strings` a literal, matches. It
//! takes ripgrep's `-i`, `-F`, `-w` and `-C`, and answers each document with a matched line, its
//! lines numbered from 1 over the text grep reads, with the lines of context around each match.
//! Each document leads with its link, such as `node:C12` or `note:<name>`, so a printed line reads
//! `note:schema-pins:3:Move all three.` as ripgrep prints a file's.

use crate::note::NoteScope;
use crate::search::{HitKind, Wanted, Within, filters};
use reef_model::Status;
use serde::{Deserialize, Serialize};

/// How many matching lines a grep returns when it names no limit
pub const GREP_LIMIT: usize = 100;

/// The most matching lines a grep may ask for
pub const GREP_MAX: usize = 1_000;

/// The most lines of context a grep may ask for either side of a match
pub const GREP_CONTEXT_MAX: usize = 20;

/// A grep: its pattern, how it is matched, its filters and how many lines it wants, as a route's
/// query takes them
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct GrepQuery {
    /// The regex to match each line against, or with `fixed_strings` the literal text
    pub pattern: String,
    /// Whether case is ignored, as ripgrep's `-i`
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub ignore_case: bool,
    /// Whether the pattern is literal text rather than a regex, as ripgrep's `-F`
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub fixed_strings: bool,
    /// Whether a match must be a whole word, as ripgrep's `-w`
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub word_regexp: bool,
    /// How many lines to show either side of each match, as ripgrep's `-C`, up to
    /// [`GREP_CONTEXT_MAX`]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub context: Option<usize>,
    /// The one scope a matched document may be kept in: a plan's own, the project's, or the
    /// asker's own
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scope: Option<NoteScope>,
    /// The one kind of node a matched document may be, which only a node is, such as `feature`
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
    /// The one type of note a matched document may be, which only a note is, such as `gotcha`
    #[serde(default, rename = "type", skip_serializing_if = "Option::is_none")]
    pub note_type: Option<String>,
    /// The one status a matched node may have written; an unwritten one is to do
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<Status>,
    /// The one kind of document a matched one may be: a node, a doc's section or design choice,
    /// a note, or a session's decision
    #[serde(default, rename = "in", skip_serializing_if = "Option::is_none")]
    pub within: Option<Within>,
    /// How many matching lines to return at most, from 1 to [`GREP_MAX`], else [`GREP_LIMIT`]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit: Option<usize>,
}

impl GrepQuery {
    /// A grep for a regex, with no flag, no filter and the default limit
    ///
    /// # Arguments
    ///
    /// * `pattern` - The regex to match each line against
    ///
    /// # Examples
    ///
    /// ```
    /// use reef_api::GrepQuery;
    ///
    /// let query = GrepQuery::new("next_task");
    /// assert_eq!(query.pattern, "next_task");
    /// assert_eq!(query.checked().unwrap().limit, reef_api::GREP_LIMIT);
    /// ```
    pub fn new<T: Into<String>>(pattern: T) -> Self {
        GrepQuery {
            pattern: pattern.into(),
            ..GrepQuery::default()
        }
    }

    /// How many lines of context it shows either side of a match
    pub fn context_lines(&self) -> usize {
        self.context.unwrap_or_default()
    }

    /// Its filters and limit, read and checked, or what is wrong with them
    ///
    /// A grep needs a pattern, its context at most [`GREP_CONTEXT_MAX`] lines, a limit from 1 to
    /// [`GREP_MAX`], and filters a search would take: each a value it knows, and never a node's
    /// with a note's. Whether its pattern is a regex the service can read is the service's to
    /// say, since it compiles it.
    ///
    /// # Examples
    ///
    /// ```
    /// use reef_api::GrepQuery;
    ///
    /// let mut query = GrepQuery::new("rows");
    /// query.kind = Some("bug".to_string());
    /// assert_eq!(query.checked().unwrap().node_kind.unwrap().as_str(), "issue");
    /// query.context = Some(21);
    /// assert!(query.checked().is_err());
    /// assert!(GrepQuery::new("").checked().is_err());
    /// let mut code = GrepQuery::new("rows");
    /// code.within = Some(reef_api::Within::Code);
    /// assert!(code.checked().unwrap_err().contains("reef search --in code"));
    /// ```
    pub fn checked(&self) -> Result<Wanted, String> {
        // a pattern to match, which an empty one would at every line
        if self.pattern.is_empty() {
            return Err("a grep needs a pattern to match".to_string());
        }
        // a grep reads knowledge alone, never code (C206)
        if self.within == Some(Within::Code) {
            return Err(
                "a grep matches knowledge, not code: find code with `reef search --in code`"
                    .to_string(),
            );
        }
        // its context within what a grep shows
        let context = self.context_lines();
        if context > GREP_CONTEXT_MAX {
            return Err(format!(
                "a grep shows at most {GREP_CONTEXT_MAX} lines of context, not {context}"
            ));
        }
        // a kind and a type each one that is known, and not a node's with a note's or another
        // kind of document's
        let (node_kind, note_type) = filters(
            self.kind.as_deref(),
            self.note_type.as_deref(),
            self.status,
            self.within,
        )?;
        // and a limit a grep may ask for
        let limit = self.limit.unwrap_or(GREP_LIMIT);
        if !(1..=GREP_MAX).contains(&limit) {
            return Err(format!(
                "a grep returns from 1 to {GREP_MAX} matching lines, not {limit}"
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

/// One line a grep returns: a line that matched, or one of context around a match
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GrepLine {
    /// Its number in its document, from 1, over the text grep reads
    pub number: usize,
    /// The line as written
    pub text: String,
    /// Whether it matched, rather than shown as context
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub matched: bool,
    /// Each match in a matched line, by its first byte in `text` and the byte after its last
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub marks: Vec<[usize; 2]>,
}

/// A document a grep matched, with its matched lines and their context, in order
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GrepDocument {
    /// What it leads with and opens, such as `node:C12` or `design/store.md#rows`
    pub link: String,
    /// What it is
    pub kind: HitKind,
    /// Where it is kept: a plan's own, the project's, or the asker's own
    pub scope: NoteScope,
    /// The plan it is kept in, for a plan's own
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plan: Option<String>,
    /// Its matched lines and their context, by number
    pub lines: Vec<GrepLine>,
}

/// What a grep matched: each document with a matched line, in order, and how many lines matched
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct GrepMatches {
    /// Each document with a matched line it returns, in the order grep prints them
    pub documents: Vec<GrepDocument>,
    /// How many lines matched in all, more than it returns if its limit cut them
    pub matched: usize,
}

impl GrepMatches {
    /// How many matched lines it returns, which its limit may have made fewer than matched
    ///
    /// # Examples
    ///
    /// ```
    /// use reef_api::GrepMatches;
    ///
    /// assert_eq!(GrepMatches::default().returned(), 0);
    /// ```
    pub fn returned(&self) -> usize {
        self.documents
            .iter()
            .flat_map(|doc| &doc.lines)
            .filter(|line| line.matched)
            .count()
    }
}

#[cfg(test)]
mod tests {
    use super::{GrepDocument, GrepLine, GrepMatches, GrepQuery};
    use crate::{HitKind, NoteScope};
    use reef_model::Status;

    /// A grep's flags, context, filters and limit are read, and each wrong one is refused saying
    /// what it takes
    #[test]
    fn a_grep_is_checked() {
        // the default limit and context, and a search's filters
        let mut query = GrepQuery::new("rows");
        query.status = Some(Status::Done);
        query.scope = Some(NoteScope::Project);
        let wanted = query.checked().unwrap();
        assert_eq!(wanted.limit, 100);
        assert_eq!(wanted.status, Some(Status::Done));
        assert_eq!(wanted.scope, Some(NoteScope::Project));
        assert_eq!(query.context_lines(), 0);
        // no pattern, too much context, a filter that names nothing or finds nothing, and a
        // limit out of range
        let refused = |edit: fn(&mut GrepQuery)| {
            let mut query = GrepQuery::new("rows");
            edit(&mut query);
            query.checked().unwrap_err()
        };
        assert_eq!(
            refused(|query| query.pattern = String::new()),
            "a grep needs a pattern to match"
        );
        assert_eq!(
            refused(|query| query.context = Some(21)),
            "a grep shows at most 20 lines of context, not 21"
        );
        assert!(refused(|query| query.kind = Some("epic".to_string())).starts_with("`epic`"));
        assert!(
            refused(|query| {
                query.kind = Some("feature".to_string());
                query.note_type = Some("gotcha".to_string());
            })
            .contains("together they find nothing")
        );
        assert_eq!(
            refused(|query| query.limit = Some(1_001)),
            "a grep returns from 1 to 1000 matching lines, not 1001"
        );
        assert!(refused(|query| query.limit = Some(0)).ends_with("not 0"));
        // a pattern of punctuation alone is a grep's to match, unlike a search's words
        assert!(GrepQuery::new("::").checked().is_ok());
    }

    /// A grep's answer reads back as written, its false flags and empty marks left out, and
    /// counts the matched lines it returns
    #[test]
    fn matches_read_back() {
        let found = GrepMatches {
            documents: vec![GrepDocument {
                link: "note:schema-pins".to_string(),
                kind: HitKind::Note,
                scope: NoteScope::Project,
                plan: None,
                lines: vec![
                    GrepLine {
                        number: 2,
                        text: "A new table".to_string(),
                        matched: false,
                        marks: Vec::new(),
                    },
                    GrepLine {
                        number: 3,
                        text: "Move all three.".to_string(),
                        matched: true,
                        marks: vec![[0, 4]],
                    },
                ],
            }],
            matched: 4,
        };
        let json = serde_json::to_string(&found).unwrap();
        assert!(!json.contains("\"plan\""), "{json}");
        assert_eq!(json.matches("matched\":true").count(), 1, "{json}");
        assert_eq!(serde_json::from_str::<GrepMatches>(&json).unwrap(), found);
        assert_eq!(found.returned(), 1);
        // a query's flags are left out of its JSON when they are off
        let query = serde_json::to_string(&GrepQuery::new("rows")).unwrap();
        assert_eq!(query, "{\"pattern\":\"rows\"}");
    }
}
