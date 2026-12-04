//! The ties a page's or a repo doc's sections hold to items of code, as the writer's checkout
//! stamped them (C187)
//!
//! - **A section is the text under its nearest heading,** up to the next heading of any level,
//!   and the text before a page's first heading is the section of anchor `""`. Each `code:` link
//!   in that text is one of its ties.
//! - **Two homes.** A store page's sections are stamped by the put that writes it, and a repo
//!   doc's by the post-commit hook of a commit that changes it, so a plan page and a repo file at
//!   one path never share a stamp.
//! - **A section whose text is unchanged keeps its stamp,** so a put that changes one section of
//!   a page restamps that section alone, and a section left out of a put has lost its ties,
//!   unless the put confirms it, which stamps it anew to say it still holds (C188).
//! - **A section read back is judged** against the plan's newest ingested code, each tie whose
//!   item changed, went or moved since its stamp flagged (C188).
//! - **The app opens a tie** as a [`TiedSource`], its source and a flagged one's diff since its
//!   stamp, and confirms one tie alone at the commit it showed (C191).

use reef_model::code::{Fingerprint, FlaggedTie, Tie, TieChange};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

use crate::outline::Span;
use crate::revision::Hunk;
use crate::user::Author;

/// Where the sections a put stamps are written
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum TieHome {
    /// A page the service keeps, a plan's or its project's, stamped by `reef page put`
    Page,
    /// A markdown file of the repo, stamped by the post-commit hook of a commit that changes it
    Repo,
}

impl TieHome {
    /// The home as a listing and a row's key name it: `page` or `repo`
    ///
    /// # Examples
    ///
    /// ```
    /// use reef_api::TieHome;
    ///
    /// assert_eq!(TieHome::Repo.as_str(), "repo");
    /// ```
    pub fn as_str(&self) -> &'static str {
        match self {
            TieHome::Page => "page",
            TieHome::Repo => "repo",
        }
    }

    /// The home a listing or a row's key names, if it names one
    ///
    /// # Arguments
    ///
    /// * `word` - The home as written
    ///
    /// # Examples
    ///
    /// ```
    /// use reef_api::TieHome;
    ///
    /// assert_eq!(TieHome::parse("page"), Some(TieHome::Page));
    /// assert_eq!(TieHome::parse("book"), None);
    /// ```
    pub fn parse(word: &str) -> Option<TieHome> {
        match word {
            "page" => Some(TieHome::Page),
            "repo" => Some(TieHome::Repo),
            _ => None,
        }
    }
}

impl std::fmt::Display for TieHome {
    /// Writes the home as a listing names it
    ///
    /// # Arguments
    ///
    /// * `f` - The formatter to write to
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// One section of a page or a doc that holds ties, as its writer's checkout stamped it
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SectionTies {
    /// The id of the heading it is under, as mdbook gives it, or `""` for the text before the
    /// first heading
    pub anchor: String,
    /// A fingerprint of its text, trimmed, which tells a section whose text is unchanged
    pub text: Fingerprint,
    /// Each tie it holds: the item its `code:` link resolved to, by the link as written
    pub ties: BTreeMap<String, Tie>,
}

/// The ties of every section of one page or doc that holds any, stamped at a commit
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TiesPut {
    /// Whether it is a page the service keeps or a file of the repo
    pub home: TieHome,
    /// The page's or the file's path from the repo's root
    pub path: String,
    /// The commit the writer's checkout was at, as its full hex id
    pub commit: String,
    /// Each section holding ties, in the order the page holds them; a stored section left out
    /// has lost its ties
    #[serde(default)]
    pub sections: Vec<SectionTies>,
    /// The anchors of the sections sent that are stamped anew though their text is unchanged,
    /// since their writer confirms they still hold (C188)
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub confirm: Vec<String>,
}

/// What came of a put of ties
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct TiesStamped {
    /// How many sections were stamped anew, their text changed or new
    pub stamped: usize,
    /// How many kept the stamp they had, their text unchanged
    pub kept: usize,
    /// How many stored sections were dropped, holding no ties any more
    pub dropped: usize,
}

/// One section's ties as the service keeps them
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StoredTies {
    /// Whether it is in a page the service keeps or a file of the repo
    pub home: TieHome,
    /// The page's or the file's path from the repo's root
    pub path: String,
    /// The section's anchor, `""` for the text before the first heading
    pub anchor: String,
    /// The commit it was stamped at
    pub commit: String,
    /// The fingerprint of its text when it was stamped
    pub text: Fingerprint,
    /// Each tie it holds, by the link as written
    pub ties: BTreeMap<String, Tie>,
    /// When it was stamped, in milliseconds since the epoch
    pub at: u64,
    /// Who stamped it
    #[serde(default, skip_serializing_if = "Author::is_unknown")]
    pub author: Author,
    /// Each tie whose item changed, went or moved since it was stamped, judged at the reader's
    /// plan's newest ingested commit, so the section may no longer hold, or none (C188)
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub flagged: Vec<FlaggedTie>,
}

/// One tied item opened beside its section or its note, from the code central reef keeps alone
/// (C191)
///
/// Its source is read at the newest commit ingested where its section is judged, and a flagged
/// one carries its diff since its stamp: from the item at the commit it was stamped at to the
/// item today, or to the item it moved to, or to nothing once it went.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TiedSource {
    /// The newest ingested commit it was read at, which a confirm of what it shows names
    pub commit: String,
    /// The commit its stamp was taken at: its own where it was confirmed alone, else its
    /// section's or its note's
    pub stamped: String,
    /// The file it is read from, from the repo's root: the moved-to item's file for a moved one
    pub file: String,
    /// The item's path within its crate, such as `judged::S::h`, or its name in its file where
    /// that isn't known
    pub path: String,
    /// The lines of its file it spans today, or `None` where it went
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub span: Option<Span>,
    /// Its source today, highlighted as HTML, or `None` where it went
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub html: Option<String>,
    /// How it changed since its stamp, or `None` where it is fresh
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub change: Option<TieChange>,
    /// For a flagged one, its source's hunks since its stamp, numbered as its file's lines are
    /// on each side
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub diff: Option<Vec<Hunk>>,
}

/// What came of confirming one tie from the app: stamped again at the commit its reader was
/// shown, or why not (C191)
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "outcome", content = "why", rename_all = "kebab-case")]
pub enum TieConfirmed {
    /// The tie was stamped again, its section's or note's other ties left as they were
    Confirmed,
    /// Its note changed since it was read, so nothing was written
    Stale(String),
    /// It can't be confirmed as it stands, such as a tie whose item went, which wants its link
    /// edited instead, so nothing was written
    Refused(String),
}

/// The query of a listing of ties: one page's or doc's, or every one
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TiesQuery {
    /// The page's or the file's path, or none for every one
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use reef_model::code::ItemKind;

    /// A put of ties reads back as written, its homes and prints as words and hex
    #[test]
    fn a_put_of_ties_reads_back() {
        let put = TiesPut {
            home: TieHome::Repo,
            path: "docs/a.md".to_string(),
            commit: "a".repeat(40),
            sections: vec![SectionTies {
                anchor: String::new(),
                text: Fingerprint(7),
                ties: BTreeMap::from([(
                    "code:src/lib.rs::S::m".to_string(),
                    Tie {
                        name: "S::m".to_string(),
                        kind: ItemKind::Fn,
                        sig: Fingerprint(1),
                        body: Fingerprint(2),
                        commit: None,
                    },
                )]),
            }],
            confirm: vec![String::new()],
        };
        let json = serde_json::to_string(&put).unwrap();
        assert!(json.contains("\"home\":\"repo\""), "{json}");
        assert!(json.contains("\"text\":\"0000000000000007\""), "{json}");
        assert_eq!(serde_json::from_str::<TiesPut>(&json).unwrap(), put);
    }
}
