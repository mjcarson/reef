//! The user's queue: where an edit puts an entry, the edits, and what came of one
//!
//! A project has one queue, spanning its plans, so every entry names its node in full. The
//! service keeps each entry under a rank that sorts it, which only the service makes; a client
//! says where an entry goes by its neighbours.

use reef_model::{NodeName, PlanName, QueueEntry};
use serde::{Deserialize, Serialize};

use crate::user::Author;

/// Where in the queue an edit puts its node
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Place {
    /// First, ahead of every other entry
    Top,
    /// Last, after every other entry
    Bottom,
    /// Just before a queued node
    Before(NodeName),
    /// Just after a queued node
    After(NodeName),
}

impl Place {
    /// The queued node this place is beside, if it is beside one
    pub fn anchor(&self) -> Option<&NodeName> {
        match self {
            Place::Before(anchor) | Place::After(anchor) => Some(anchor),
            Place::Top | Place::Bottom => None,
        }
    }

    /// Where it is, as a reader is told: "at the top", "before reef/central/C21"
    ///
    /// # Examples
    ///
    /// ```
    /// use reef_api::Place;
    ///
    /// assert_eq!(Place::Top.describe(), "at the top");
    /// let after = Place::After("reef/central/C21".parse().unwrap());
    /// assert_eq!(after.describe(), "after reef/central/C21");
    /// ```
    pub fn describe(&self) -> String {
        // an end by its name, and a place beside a node by the node
        match self {
            Place::Top => "at the top".to_string(),
            Place::Bottom => "at the bottom".to_string(),
            Place::Before(anchor) => format!("before {anchor}"),
            Place::After(anchor) => format!("after {anchor}"),
        }
    }
}

/// One change to a project's queue
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum QueueEdit {
    /// Puts a node in the queue, or moves it there if it is queued already
    Add {
        /// The node to queue
        node: NodeName,
        /// Where it goes
        at: Place,
    },
    /// Puts several nodes of one plan in the queue in the order given, each moved there if it
    /// is queued already: the first at a place, and each after the one before it
    ///
    /// The app queues a group as its members with one of these (C131), so the queue's lock is
    /// taken once, its history keeps one entry, and the change stream says so once.
    AddAll {
        /// The nodes to queue, in their order, each once
        nodes: Vec<NodeName>,
        /// Where the first goes
        at: Place,
    },
    /// Moves a queued node
    Move {
        /// The node to move
        node: NodeName,
        /// Where it goes
        at: Place,
    },
    /// Takes a node off the queue
    Remove {
        /// The node to take off
        node: NodeName,
    },
}

impl QueueEdit {
    /// The nodes this edit queues, moves or takes off, in its order
    ///
    /// # Examples
    ///
    /// ```
    /// use reef_api::{Place, QueueEdit};
    ///
    /// let node = "reef/central/C21".parse().unwrap();
    /// let edit = QueueEdit::Remove { node };
    /// assert_eq!(edit.nodes().len(), 1);
    /// let edit = QueueEdit::AddAll { nodes: Vec::new(), at: Place::Top };
    /// assert!(edit.nodes().is_empty());
    /// ```
    pub fn nodes(&self) -> &[NodeName] {
        // a single node as a slice of one
        match self {
            QueueEdit::Add { node, .. } | QueueEdit::Move { node, .. } => {
                std::slice::from_ref(node)
            }
            QueueEdit::Remove { node } => std::slice::from_ref(node),
            QueueEdit::AddAll { nodes, .. } => nodes,
        }
    }

    /// The nodes this edit puts in the queue, none for a move or a removal
    pub fn added(&self) -> &[NodeName] {
        // only an add queues a node that may not be queued yet
        match self {
            QueueEdit::Add { node, .. } => std::slice::from_ref(node),
            QueueEdit::AddAll { nodes, .. } => nodes,
            QueueEdit::Move { .. } | QueueEdit::Remove { .. } => &[],
        }
    }

    /// Where this edit puts its node, or its first, or `None` for one that takes it off
    pub fn place(&self) -> Option<&Place> {
        match self {
            QueueEdit::Add { at, .. } | QueueEdit::Move { at, .. } => Some(at),
            QueueEdit::AddAll { at, .. } => Some(at),
            QueueEdit::Remove { .. } => None,
        }
    }
}

/// One entry of a queue, with the rank it sorts by
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Ranked {
    /// The node queued
    pub node: NodeName,
    /// The rank that sorts it, which only the service makes
    pub rank: String,
}

/// What came of a queue edit
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Queued {
    /// The edit was made, or there was nothing to change, and the queue now reads so
    Applied {
        /// The queue's entries, in its order
        queue: Vec<Ranked>,
    },
    /// The node moved or taken off, or the one placed beside, isn't queued, so nothing changed
    NotQueued {
        /// The node that isn't queued
        node: NodeName,
    },
    /// The node added is not in its plan, so nothing changed
    NotInPlan {
        /// The node that isn't in its plan
        node: NodeName,
    },
}

/// A project's queue as it stands: each entry, its rank, and what it is now
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct QueueListing {
    /// The plans the project lists, so a client knows whether to name nodes in full
    pub plans: Vec<PlanName>,
    /// The queue's entries, in its order
    pub entries: Vec<Listed>,
}

/// One entry of a queue's listing
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Listed {
    /// The rank that sorts it
    pub rank: String,
    /// The node queued, and whether next takes it, and if not why
    pub entry: QueueEntry,
    /// Who put it where it is, and when, if the queue's history still holds it
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub placed: Option<Placed>,
}

/// Who put a queue's entry where it is, and when: the queue's latest edit that queued or moved it
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Placed {
    /// When it was put there, in milliseconds since the epoch
    pub at: u64,
    /// Who put it there
    #[serde(default, skip_serializing_if = "Author::is_unknown")]
    pub author: Author,
    /// Whether it was moved there, rather than queued
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub moved: bool,
}

impl Placed {
    /// How a reader is told who put it there: "queued by ada", "moved by Claude, for ada", or
    /// `None` for nobody
    ///
    /// # Examples
    ///
    /// ```
    /// use reef_api::{Author, Placed};
    ///
    /// let author = Author { user: Some("ada".to_string()), ..Author::default() };
    /// let placed = Placed { at: 1, author, moved: false };
    /// assert_eq!(placed.describe().as_deref(), Some("queued by ada"));
    /// ```
    pub fn describe(&self) -> Option<String> {
        // what was done to it, by whom, if anyone is known
        let done = match self.moved {
            true => "moved",
            false => "queued",
        };
        self.author.describe().map(|who| format!("{done} by {who}"))
    }
}

#[cfg(test)]
mod tests {
    use super::{Listed, Place, QueueEdit, QueueListing, Queued, Ranked};
    use reef_model::{EntryState, NodeKind, NodeName, QueueEntry};

    /// Edits and their outcomes are tagged in kebab-case, and nodes are written in full
    #[test]
    fn queue_edits_and_outcomes_are_externally_tagged_in_kebab_case() {
        let node: NodeName = "reef/central/C21".parse().unwrap();
        let anchor: NodeName = "reef/other/O1".parse().unwrap();
        // a place beside a node names it, and one at an end is a word
        let add = QueueEdit::Add {
            node: node.clone(),
            at: Place::Before(anchor.clone()),
        };
        let json = serde_json::to_string(&add).unwrap();
        assert_eq!(
            json,
            r#"{"add":{"node":"reef/central/C21","at":{"before":"reef/other/O1"}}}"#
        );
        assert_eq!(serde_json::from_str::<QueueEdit>(&json).unwrap(), add);
        let top = QueueEdit::Move {
            node: node.clone(),
            at: Place::Top,
        };
        assert_eq!(
            serde_json::to_string(&top).unwrap(),
            r#"{"move":{"node":"reef/central/C21","at":"top"}}"#
        );
        // several nodes added at once are listed in their order
        let all = QueueEdit::AddAll {
            nodes: vec![node.clone(), "reef/central/C22".parse().unwrap()],
            at: Place::Bottom,
        };
        let json = serde_json::to_string(&all).unwrap();
        assert_eq!(
            json,
            r#"{"add-all":{"nodes":["reef/central/C21","reef/central/C22"],"at":"bottom"}}"#
        );
        assert_eq!(serde_json::from_str::<QueueEdit>(&json).unwrap(), all);
        // what came of an edit is tagged the same way
        let applied = Queued::Applied {
            queue: vec![Ranked {
                node: node.clone(),
                rank: "a0".to_string(),
            }],
        };
        assert_eq!(
            serde_json::to_string(&applied).unwrap(),
            r#"{"applied":{"queue":[{"node":"reef/central/C21","rank":"a0"}]}}"#
        );
        let not = Queued::NotQueued {
            node: anchor.clone(),
        };
        assert_eq!(
            serde_json::to_string(&not).unwrap(),
            r#"{"not-queued":{"node":"reef/other/O1"}}"#
        );
        let missing = Queued::NotInPlan { node: anchor };
        assert_eq!(
            serde_json::to_string(&missing).unwrap(),
            r#"{"not-in-plan":{"node":"reef/other/O1"}}"#
        );
    }

    /// A listing's entry carries its rank beside the entry, its state tagged in kebab-case
    #[test]
    fn listing_reads_back_as_it_was() {
        let node: NodeName = "reef/central/C21".parse().unwrap();
        let listing = QueueListing {
            plans: vec!["reef/central".parse().unwrap()],
            entries: vec![Listed {
                rank: "a0".to_string(),
                entry: QueueEntry {
                    node,
                    title: "C21 Rank strings".to_string(),
                    kind: NodeKind::Generic,
                    state: EntryState::Done,
                },
                placed: None,
            }],
        };
        let json = serde_json::to_string(&listing).unwrap();
        assert_eq!(
            json,
            r#"{"plans":["reef/central"],"entries":[{"rank":"a0","entry":{"node":"reef/central/C21","title":"C21 Rank strings","state":"done"}}]}"#
        );
        assert_eq!(
            serde_json::from_str::<QueueListing>(&json).unwrap(),
            listing
        );
    }
}
