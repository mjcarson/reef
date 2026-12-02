//! Promotion: what a plan's merge moves to its project, and what it leaves to promote or leave
//! (C174)
//!
//! - **A merge promotes what is flagged.** Once a plan's branch change lands it on its project's
//!   own branch, each of its notes and pages flagged `promote` is copied to the project, where
//!   the project has none of its name or the plan's is a fork of the project's that the project
//!   hasn't changed since.
//! - **It lists the rest for review**: the plan's other notes and pages, its done features and
//!   its issues, each [`ListedAs`] it stands against the project's. A [`Promote`] decides one at
//!   a time, and a decided item is never listed again.
//! - **A feature or an issue promoted is a register entry** ([`RegisterEntry`]), which the
//!   project keeps once the plan is gone.

use reef_model::{Diagnostic, RegisterEntry};
use serde::{Deserialize, Serialize};

use crate::user::Author;

/// The scheme an item names a note by, as a link names one
const NOTE_ITEM: &str = "note:";

/// The scheme an item names a node by, as a link names one
const NODE_ITEM: &str = "node:";

/// One of a plan's items, as its link names it: a note, a page or a node (C174)
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ItemOf<'a> {
    /// A note, by its name
    Note(&'a str),
    /// A page, by its path
    Page(&'a str),
    /// A node, by its id
    Node(&'a str),
}

impl<'a> ItemOf<'a> {
    /// The item a link names: a path ending `.md` is a page's, `note:<name>` a note's and
    /// `node:<ID>` a node's, or `None` for any other
    ///
    /// A note's name and a node's id hold no `.`, so a page's path, which ends `.md`, is never
    /// read as either.
    ///
    /// # Arguments
    ///
    /// * `item` - The item's link
    ///
    /// # Examples
    ///
    /// ```
    /// use reef_api::ItemOf;
    ///
    /// assert_eq!(ItemOf::parse("note:a-trap"), Some(ItemOf::Note("a-trap")));
    /// assert_eq!(ItemOf::parse("node:C12"), Some(ItemOf::Node("C12")));
    /// assert_eq!(ItemOf::parse("design/app.md"), Some(ItemOf::Page("design/app.md")));
    /// assert_eq!(ItemOf::parse("C12"), None);
    /// ```
    pub fn parse(item: &'a str) -> Option<ItemOf<'a>> {
        // a page's path first, since it may hold anything before its `.md`
        if item.ends_with(".md") {
            return Some(ItemOf::Page(item));
        }
        if let Some(name) = item.strip_prefix(NOTE_ITEM).filter(|name| !name.is_empty()) {
            return Some(ItemOf::Note(name));
        }
        if let Some(id) = item.strip_prefix(NODE_ITEM).filter(|id| !id.is_empty()) {
            return Some(ItemOf::Node(id));
        }
        None
    }

    /// The item's link, as a listing names it and a row is keyed by
    ///
    /// # Examples
    ///
    /// ```
    /// use reef_api::ItemOf;
    ///
    /// assert_eq!(ItemOf::Note("a-trap").link(), "note:a-trap");
    /// assert_eq!(ItemOf::Page("design/app.md").link(), "design/app.md");
    /// ```
    pub fn link(&self) -> String {
        match self {
            ItemOf::Note(name) => format!("{NOTE_ITEM}{name}"),
            ItemOf::Page(path) => path.to_string(),
            ItemOf::Node(id) => format!("{NODE_ITEM}{id}"),
        }
    }
}

/// What a plan's listed item is (C174)
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum PromotionKind {
    /// One of its notes
    Note,
    /// One of its pages
    Page,
    /// A done feature
    Feature,
    /// An issue, open or resolved
    Issue,
}

impl PromotionKind {
    /// The kind's word, as a listing says it
    pub fn as_str(&self) -> &'static str {
        match self {
            PromotionKind::Note => "note",
            PromotionKind::Page => "page",
            PromotionKind::Feature => "feature",
            PromotionKind::Issue => "issue",
        }
    }
}

/// How a listed note or page stands against the project's of its name, or that a node is work a
/// register entry keeps (C174)
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ListedAs {
    /// The project has none of its name, so promoting it adds one
    New,
    /// A fork of the project's that the project hasn't changed since, so promoting it updates it
    Update,
    /// A fork of the project's that the project has changed since, so promoting it writes over
    /// that change
    Conflict,
    /// Not a fork, at a name the project has already, so promoting it writes over the project's
    Taken,
    /// A done feature or an issue, which promoting keeps as a register entry
    Work,
}

impl ListedAs {
    /// Why it was listed, as a listing says it
    pub fn as_str(&self) -> &'static str {
        match self {
            ListedAs::New => "new",
            ListedAs::Update => "an update of the project's",
            ListedAs::Conflict => "the project's changed since this was forked",
            ListedAs::Taken => "the project has another of its name",
            ListedAs::Work => "a register entry",
        }
    }
}

/// Where a listed item stands (C174)
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum PromotionState {
    /// Waiting to be promoted or left
    Open,
    /// Promoted to the project
    Promoted,
    /// Left in the plan
    Left,
}

impl PromotionState {
    /// The state's word, as a listing says it
    pub fn as_str(&self) -> &'static str {
        match self {
            PromotionState::Open => "open",
            PromotionState::Promoted => "promoted",
            PromotionState::Left => "left",
        }
    }
}

/// One item a plan's merge listed for review (C174)
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PromotionItem {
    /// The item's link: `note:<name>`, `node:<ID>` or a page's path
    pub item: String,
    /// What it is
    pub kind: PromotionKind,
    /// How it stood against the project's when it was listed
    pub listed: ListedAs,
    /// Why a flagged item wasn't promoted at once, if it was flagged and wasn't
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub held: Option<String>,
    /// Where it stands
    pub state: PromotionState,
    /// What it is as a listing names it: a note's description, a page's title, or a node's kind,
    /// number and name
    #[serde(default)]
    pub title: String,
    /// Whether the plan has it no more, so it can only be left
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub gone: bool,
    /// The commit the plan's docs were read at when it was listed, if it knew one
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub commit: Option<String>,
    /// When it was listed, in milliseconds since the Unix epoch
    #[serde(default)]
    pub listed_at: u64,
    /// Who promoted or left it, once one did
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub decided_by: Option<Author>,
    /// When it was promoted or left, in milliseconds since the Unix epoch
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub decided_at: Option<u64>,
}

/// The items a plan's merge listed for review, in link order (C174)
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PromotionListing {
    /// Each item, open ones alone unless every one was asked for
    pub items: Vec<PromotionItem>,
}

/// A request to promote one of a plan's items to its project, or to leave one listed (C174)
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Promote {
    /// The item's link: `note:<name>`, `node:<ID>` or a page's path
    pub item: String,
    /// Whether to leave it in the plan, listed no more, rather than promote it
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub leave: bool,
}

/// What came of promoting or leaving an item (C174)
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Promoted {
    /// It was promoted: a note or a page written to the project, or a feature or an issue kept
    /// as a register entry
    Applied {
        /// The item's link
        item: String,
        /// What it is
        kind: PromotionKind,
        /// A note's or a page's version in the project now
        #[serde(default, skip_serializing_if = "Option::is_none")]
        version: Option<u64>,
        /// Whether it wrote over one the project had already
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        replaced: bool,
    },
    /// It was left in the plan, listed no more
    Left {
        /// The item's link
        item: String,
    },
    /// Nothing was done: the plan has no such item, a node isn't a feature or an issue, or an
    /// item that isn't listed can't be left
    Unknown {
        /// The item's link
        item: String,
        /// Why
        reason: String,
    },
    /// The project's copy would add problems, so nothing was written
    Refused(Vec<Diagnostic>),
}

/// What a plan's merge promoted at once, and how many items it listed for review (C174)
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Promotion {
    /// Each flagged item promoted at once, by its link
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub promoted: Vec<String>,
    /// Each flagged item held for review, with why
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub held: Vec<PromotionItem>,
    /// How many items it listed for review, the held ones among them, none listed before
    #[serde(default)]
    pub listed: usize,
}

/// A project's register entries, by plan and node (C174)
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RegisterListing {
    /// Each entry, in key order
    pub entries: Vec<RegisterEntry>,
}

#[cfg(test)]
mod tests {
    use super::{ItemOf, ListedAs, Promote, Promoted, PromotionKind};

    /// An item's link reads back as the item it names, and a request leaves `leave` out unless
    /// it is set
    #[test]
    fn items_and_requests_read_back() {
        // each kind of item, through its link
        for item in [
            ItemOf::Note("a-trap"),
            ItemOf::Page("design/app.md"),
            ItemOf::Node("C12"),
        ] {
            assert_eq!(ItemOf::parse(&item.link()), Some(item));
        }
        // a request to promote names its item alone
        let promote = Promote {
            item: "note:a-trap".to_string(),
            leave: false,
        };
        let json = serde_json::to_value(&promote).unwrap();
        assert_eq!(json, serde_json::json!({ "item": "note:a-trap" }));
        assert_eq!(serde_json::from_value::<Promote>(json).unwrap(), promote);
        // and an answer reads back as written
        let applied = Promoted::Applied {
            item: "node:C12".to_string(),
            kind: PromotionKind::Feature,
            version: None,
            replaced: false,
        };
        let json = serde_json::to_string(&applied).unwrap();
        assert_eq!(serde_json::from_str::<Promoted>(&json).unwrap(), applied);
        assert_eq!(
            serde_json::to_value(ListedAs::Conflict).unwrap(),
            serde_json::json!("conflict")
        );
    }
}
