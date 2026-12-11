//! The queue panel: the plan's order of work, beside it, reordered by dragging
//!
//! - **One queue a plan, outside the canvas's key.** Each plan has a queue of its own, which the
//!   panel shows beside the canvas in the plan's page, read again when the route names another
//!   plan, and the sidebar's buttons reach it through context.
//! - **Followed on the plan's stream.** An entry is ready or waits on its own plan alone, so the
//!   queue is read again after any change to the plan or its queue, not just its own edits.
//! - **A drag is one move.** It writes the one row of the entry moved, placed after the entry
//!   it was dropped below, or at the top. The place is worked out by name from the queue as the
//!   drag began, so a change read mid-drag can't put it elsewhere.
//! - **Dragged with the pointer, as the canvas is**: pointer capture and a movement threshold,
//!   so touch works too, and the arrow keys, Home, End and Delete do the same from the keyboard.
//! - **A group is queued as its members** (C131). The node menu and the sidebar queue each of
//!   its pieces of work that isn't done, in plan order, in one edit, so each is an entry of its
//!   own and the panel redraws once.
//! - **Queue last leaves a group's queued members in place** (C217). Queue first moves every
//!   member not done to the top, each queued already moved up there, but Queue last adds only
//!   those not queued yet, itself or through a group queued whole, so work placed earlier keeps
//!   its place. A group with nothing left to add greys Queue last out, and its title says why,
//!   as [`NothingToQueue`] names it.
//! - **A node's needs are offered with it** (C132). Queuing a node whose needs aren't done or
//!   queued ahead of where it goes asks whether to queue them ahead of it too, naming each. Yes
//!   queues them and the node in one edit, in plan order, and No queues the node alone. The
//!   needs are found when the button is pressed, so drawing the sidebar never walks the plan.
//! - **A queued node's box shows its place** (C138). The page shares each of the plan's queued
//!   nodes' place, as the panel numbers it, as [`QueuePlaces`], a memo over the same reads the
//!   panel draws, so the canvas's badges follow the queue with no stream of their own.
//! - **The badge says how near the work is** (C158). Each canvas walks the page's queue in the
//!   order the loop takes it, with the plan it draws, as a [`QueueSpot`]: the work in progress
//!   is `active`, the first taken after it `next`, and the rest their place. An entry whose
//!   needs the queue holds is taken once they are; one whose needs it doesn't hold is
//!   `waiting`, and a blocked one `blocked`, neither counted.
//! - **A click on an entry shows its node** (C144). A click anywhere on an entry but its grip
//!   and its ×, or Enter on a focused one, puts its node in [`Queue::shown`], which the plan
//!   page's own canvas takes and shows as a docs link's node is shown. The grip and the × keep
//!   their clicks, so a press on the grip, a drag let go and a take-off show nothing.
//! - **Done entries can be hidden** (C139). A Hide done switch in the panel's head, kept by the
//!   browser under [`HIDE_DONE_KEY`], leaves done entries out as they go done, and the head says
//!   how many it hides. Each entry shown keeps its place in the whole queue, so the numbers agree
//!   with `reef queue ls`, and drags and keys work among the shown entries alone: a drop lands
//!   after the shown entry it is let go below, and an arrow key steps over hidden ones.
//! - **An entry's state is a badge** (C139), a pill filled with its state's colour from the
//!   `--reef-*` variables the canvas uses, its text dark or light so it reads in either theme.

use crate::calls;
use crate::canvas::dom::{self, El};
use crate::live::use_queue_changes;
use dioxus::prelude::*;
use reef_api::{Listed, Place, Placed, QueueEdit, QueueListing, Queued};
use reef_model::next::needs_lines;
use reef_model::queue::{leaves, needs_to_queue, queued_as};
use reef_model::{EntryState, Graph, NodeName, PlanName, QueueEntry, Status, WaitsOn};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

/// How far a press must move before it is a drag rather than a click, in CSS pixels
const MIN_DRAG: f64 = 4.0;

/// The key the browser keeps the queue panel's Hide done switch under (C139)
pub const HIDE_DONE_KEY: &str = "reef:queue-hide-done";

/// The queue panel's Hide done switch as the browser kept it, read once the page is live, since
/// the server's markup draws it off (C139)
pub fn use_hide_done() -> Signal<bool> {
    // off until the browser says otherwise
    let mut hide = use_signal(|| false);
    use_effect(move || {
        if let Some(kept) = dom::load(HIDE_DONE_KEY) {
            hide.set(kept == "on");
        }
    });
    hide
}

/// Keeps the queue panel's Hide done switch for every plan's page to open with (C139)
///
/// # Arguments
///
/// * `on` - Whether it hides done entries
pub fn keep_hide_done(on: bool) {
    dom::store(HIDE_DONE_KEY, if on { "on" } else { "off" });
}

/// The entries the queue panel shows, in the queue's order, each with its place in the whole
/// queue from 1: every entry, or with done ones hidden, those not done, a group queued whole
/// among them (C139)
///
/// # Arguments
///
/// * `entries` - The queue's entries, in its order
/// * `hide_done` - Whether to leave done entries out
pub fn shown_entries(entries: &[Listed], hide_done: bool) -> Vec<(usize, &Listed)> {
    entries
        .iter()
        .enumerate()
        // each keeps its place in the whole queue, hidden or not
        .map(|(k, listed)| (k + 1, listed))
        // and only a done one is left out, while the switch is on
        .filter(|(_, listed)| !(hide_done && listed.entry.state == EntryState::Done))
        .collect()
}

/// Where a key moves a focused entry among the entries shown: a place up or down, or to either
/// end, or `None` for a key that moves nothing or a move past an end
///
/// The entries shown are the queue's own with any done ones hidden left out, so a move steps
/// over hidden entries and lands beside a shown one, or at an end (C139).
///
/// # Arguments
///
/// * `key` - The key pressed
/// * `k` - The entry's place among those shown, from 0
/// * `order` - The entries shown, in order
fn key_place(key: &Key, k: usize, order: &[NodeName]) -> Option<Place> {
    match key {
        // up to the top from just below it, or just before the one above
        Key::ArrowUp if k == 1 => Some(Place::Top),
        Key::ArrowUp if k > 1 => Some(Place::Before(order[k - 1].clone())),
        // down just after the one below
        Key::ArrowDown if k + 1 < order.len() => Some(Place::After(order[k + 1].clone())),
        // or to either end, from anywhere but that end
        Key::Home if k > 0 => Some(Place::Top),
        Key::End if k + 1 < order.len() => Some(Place::Bottom),
        _ => None,
    }
}

/// The nodes a queue as read holds as entries, none if it isn't read or its read failed
///
/// # Arguments
///
/// * `listing` - The queue as read
fn queued_names(listing: &Option<Result<QueueListing, ServerFnError>>) -> HashSet<NodeName> {
    match listing {
        // each entry's node, in full
        Some(Ok(listing)) => listing
            .entries
            .iter()
            .map(|l| l.entry.node.clone())
            .collect(),
        _ => HashSet::new(),
    }
}

/// A plan's queue as the page reads it, shared through context with whatever edits it
#[derive(Clone, Copy)]
pub struct Queue {
    /// The project whose queue it is
    project: ReadSignal<String>,
    /// The queue as last read
    pub listing: Resource<Result<QueueListing, ServerFnError>>,
    /// Why the last edit changed nothing, or failed, until the next
    pub problem: Signal<Option<String>>,
    /// The question a queue action is asking, whether to queue a node's needs with it (C132)
    pub asking: Signal<Option<Asking>>,
    /// The node a click on an entry asked the canvas to show, until the canvas takes it (C144)
    pub shown: Signal<Option<NodeName>>,
}

impl Queue {
    /// What a node's queue actions do, `None` for an id the plan's names can't hold
    ///
    /// It follows the queue, so a menu or sidebar that draws them draws again as it changes.
    ///
    /// # Arguments
    ///
    /// * `graph` - The plan, built
    /// * `i` - The node
    /// * `plan` - The plan's full name
    pub fn actions(self, graph: &Rc<Graph>, i: usize, plan: &PlanName) -> Option<QueueActions> {
        // the node in full
        let node = plan.node(graph.node(i).id.clone()).ok()?;
        // what is queued now, followed, and whether the node is queued itself
        let queued = queued_names(&self.listing.read());
        let held = queued.contains(&node);
        // and what queuing it at either end puts in the queue
        Some(QueueActions {
            queue: self,
            held,
            first: queuing(graph, i, plan, Place::Top, &queued),
            last: queuing(graph, i, plan, Place::Bottom, &queued),
            node,
            graph: graph.clone(),
            index: i,
            plan: plan.clone(),
        })
    }

    /// Queues a node with an edit of its queue actions, first asking whether to queue its needs
    /// ahead of it too if any aren't done or queued ahead of where it goes (C132)
    ///
    /// # Arguments
    ///
    /// * `graph` - The plan, built
    /// * `i` - The node to queue
    /// * `plan` - The plan's full name
    /// * `alone` - The edit that queues it alone
    pub fn queue(self, graph: &Graph, i: usize, plan: &PlanName, alone: QueueEdit) {
        // what is queued now, as the queue was last read, without following it
        let queued = queued_names(&self.listing.peek());
        // queued at once, or asked about first
        match queuing_with_needs(graph, i, plan, alone, &queued) {
            Queuing::Now(edit) => self.edit(edit),
            Queuing::Ask(asked) => {
                let mut asking = self.asking;
                asking.set(Some(*asked));
            }
        }
    }

    /// Answers the question a queue action asked: sends the edit picked, or nothing for one
    /// cancelled, and puts the question away
    ///
    /// # Arguments
    ///
    /// * `edit` - The edit picked, `None` for cancelling
    pub fn answer(self, edit: Option<QueueEdit>) {
        // the question is answered either way
        let mut asking = self.asking;
        asking.set(None);
        // and only a pick queues anything
        if let Some(edit) = edit {
            self.edit(edit);
        }
    }

    /// Sends an edit, keeps why if it changed nothing, and reads the queue again
    ///
    /// # Arguments
    ///
    /// * `edit` - The edit
    pub fn edit(self, edit: QueueEdit) {
        let (mut problem, mut listing) = (self.problem, self.listing);
        let project = self.project.peek().clone();
        spawn(async move {
            // what came of it, in words for one that changed nothing
            let said = match calls::edit_queue(project, edit).await {
                Ok(Queued::Applied { .. }) => None,
                Ok(Queued::NotQueued { node }) => Some(format!("`{node}` isn't queued")),
                Ok(Queued::NotInPlan { node }) => Some(format!("`{node}` is not in its plan")),
                Err(error) => Some(format!("Editing the queue failed: {error}")),
            };
            problem.set(said);
            // the change stream says so too, but this page needn't wait for it
            listing.restart();
        });
    }

    /// Asks the plan page's canvas to show a node, as a click on its entry does (C144)
    ///
    /// # Arguments
    ///
    /// * `node` - The node to show
    pub fn show(self, node: NodeName) {
        let mut shown = self.shown;
        shown.set(Some(node));
    }

    /// Takes the node a click asked to show, if one did, so each click shows it once (C144)
    ///
    /// It reads the ask, so an effect that calls it runs again on the next click.
    pub fn take_shown(self) -> Option<NodeName> {
        // followed, and put back to none once taken
        let node = self.shown.read().clone()?;
        let mut shown = self.shown;
        shown.set(None);
        Some(node)
    }
}

/// A plan's queue as its page last read it, with the plan whose page it is (C138, C158)
#[derive(Debug, Clone, PartialEq)]
pub struct PlanQueue {
    /// The plan whose page it is, whose nodes the canvas badges
    pub plan: PlanName,
    /// The queue as it was read, every plan's entries in its order
    pub listing: QueueListing,
}

/// The plan's queue as its page last read it, which each canvas of that plan spots its queued
/// nodes from with the plan it draws (C138, C158)
#[derive(Clone, Copy, PartialEq)]
pub struct QueuePlaces(pub ReadSignal<Option<PlanQueue>>);

/// Each of the plan's queued nodes' spot in its queue, by the node's id, which a canvas works
/// out from [`QueuePlaces`] and the plan it draws, and badges each box with (C158)
#[derive(Clone, Copy, PartialEq)]
pub struct QueueSpots(pub ReadSignal<HashMap<String, QueueSpot>>);

/// Where a queued node stands in the queue's work not done, as its badge says it (C158)
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QueueSpot {
    /// Started, so it is being worked on now
    Active,
    /// The first the loop takes once the work in progress is done
    Next,
    /// Its place in the order the loop takes the queue's work, from 1, the work in progress
    /// included
    Place(usize),
    /// It waits on a need the queue doesn't hold, so the loop never takes it as the queue is
    Waiting,
    /// It is blocked, so the loop passes it over
    Blocked,
}

impl QueueSpot {
    /// What its badge's value says: `active`, `next`, its place, `waiting` or `blocked`
    ///
    /// # Examples
    ///
    /// ```
    /// use reef_app::queue::QueueSpot;
    ///
    /// assert_eq!(QueueSpot::Next.value(), "next");
    /// assert_eq!(QueueSpot::Place(3).value(), "3");
    /// assert_eq!(QueueSpot::Waiting.value(), "waiting");
    /// ```
    pub fn value(self) -> String {
        match self {
            QueueSpot::Place(place) => place.to_string(),
            other => other.state().to_string(),
        }
    }

    /// The class its badge is coloured by: `active`, `next`, `place`, `waiting` or `blocked`
    pub fn state(self) -> &'static str {
        match self {
            QueueSpot::Active => "active",
            QueueSpot::Next => "next",
            QueueSpot::Place(_) => "place",
            QueueSpot::Waiting => "waiting",
            QueueSpot::Blocked => "blocked",
        }
    }

    /// What its badge's tooltip says
    ///
    /// # Examples
    ///
    /// ```
    /// use reef_app::queue::QueueSpot;
    ///
    /// assert_eq!(QueueSpot::Place(3).title(), "3rd of the queue's work not done");
    /// ```
    pub fn title(self) -> String {
        match self {
            QueueSpot::Active => "Being worked on now".to_string(),
            QueueSpot::Next => "The loop takes it next".to_string(),
            QueueSpot::Place(place) => format!("{} of the queue's work not done", ordinal(place)),
            QueueSpot::Waiting => "Waits on a need the queue doesn't hold".to_string(),
            QueueSpot::Blocked => "Blocked, so the loop passes it over".to_string(),
        }
    }
}

/// The nodes the queue's work finishes, as a walk of it in the loop's order takes each entry
struct Finished<'a> {
    /// The plan drawn, whose groups are known
    plan: &'a PlanName,
    /// The plan drawn, built
    graph: &'a Graph,
    /// Each node finished so far, named in full
    nodes: HashSet<NodeName>,
}

impl Finished<'_> {
    /// Marks an entry's node finished, and for a group of the plan drawn, every node under it
    ///
    /// # Arguments
    ///
    /// * `node` - The entry's node
    fn finish(&mut self, node: &NodeName) {
        self.nodes.insert(node.clone());
        // a group queued whole stands for everything under it
        if node.plan == *self.plan
            && let Some(i) = self.graph.index_of(&node.id)
        {
            for under in self.graph.descendants(i) {
                if let Ok(name) = self.plan.node(self.graph.node(under).id.clone()) {
                    self.nodes.insert(name);
                }
            }
        }
    }

    /// Whether a need of an entry is met once what is finished so far is done: the need itself
    /// finished, or, for a group of the plan drawn, each of its pieces of work not done
    ///
    /// # Arguments
    ///
    /// * `plan` - The plan the entry is in, which names its needs
    /// * `need` - The need
    fn meets(&self, plan: &PlanName, need: &WaitsOn) -> bool {
        // the need named in full, finished itself
        let Ok(name) = plan.node(need.id.clone()) else {
            return false;
        };
        if self.nodes.contains(&name) {
            return true;
        }
        // or a group of the plan drawn whose work not done is all finished, as when it was
        // queued as its members
        if *plan != *self.plan {
            return false;
        }
        let Some(group) = self
            .graph
            .index_of(&need.id)
            .filter(|&i| self.graph.is_group(i))
        else {
            return false;
        };
        leaves(self.graph, group)
            .into_iter()
            .filter(|&m| self.graph.status(m) != Status::Done)
            .all(|m| {
                self.plan
                    .node(self.graph.node(m).id.clone())
                    .is_ok_and(|member| self.nodes.contains(&member))
            })
    }

    /// Whether the loop could take an entry once what is finished so far is done: it is ready,
    /// or every need it waits on is met
    ///
    /// # Arguments
    ///
    /// * `entry` - The entry
    fn takes(&self, entry: &QueueEntry) -> bool {
        match &entry.state {
            EntryState::Ready(_) => true,
            EntryState::Waiting(needs) => {
                needs.iter().all(|need| self.meets(&entry.node.plan, need))
            }
            _ => false,
        }
    }
}

/// Each of a plan's queued nodes' spot in its queue, by the node's id, walking the queue in the
/// order the loop takes it (C158)
///
/// The work in progress is active, and is finished first. Then, again and again, the first
/// entry in the queue's order that the loop could take once what came before is done is taken:
/// one ready, or one whose needs are each finished by the entries taken before it, a group need
/// met once its pieces of work not done are. The first taken is next, and the rest are their
/// place, counted from the work in progress. An entry whose needs the queue never finishes is
/// waiting, and a blocked one blocked, neither counted. Done and missing entries, and a node
/// queued again, get no spot. Another plan's entries are counted, by their names alone, but only
/// the plan's own are kept.
///
/// # Arguments
///
/// * `queue` - The plan's queue as its page read it
/// * `graph` - The plan, built
///
/// # Examples
///
/// ```
/// use reef_api::{Listed, QueueListing};
/// use reef_app::queue::{PlanQueue, QueueSpot, places};
/// use reef_model::{EntryState, Graph, Node, NodeKind, PlanName, QueueEntry, WaitsOn};
///
/// let plan = PlanName::new("reef", "central").unwrap();
/// let node = |id: &str, needs: &[&str]| Node {
///     id: id.into(),
///     needs: needs.iter().map(|n| n.to_string()).collect(),
///     ..Node::default()
/// };
/// let (graph, _) = Graph::build(vec![node("C1", &[]), node("C2", &["C1"]), node("C3", &["C9"]), node("C9", &[])]);
/// let listed = |id: &str, state: EntryState| Listed {
///     rank: id.to_string(),
///     entry: QueueEntry { node: plan.node(id).unwrap(), title: String::new(), kind: NodeKind::Generic, state },
///     placed: None,
/// };
/// let waits = |id: &str| EntryState::Waiting(vec![WaitsOn { id: id.into(), ..WaitsOn::default() }]);
/// // C2 waits on C1, queued after it, and C3 on C9, which isn't queued
/// let entries = vec![listed("C2", waits("C1")), listed("C3", waits("C9")), listed("C1", EntryState::Ready(vec!["C1".into()]))];
/// let listing = QueueListing { plans: vec![plan.clone()], entries };
/// let spots = places(&PlanQueue { plan, listing }, &graph);
/// assert_eq!(spots["C1"], QueueSpot::Next);
/// assert_eq!(spots["C2"], QueueSpot::Place(2));
/// assert_eq!(spots["C3"], QueueSpot::Waiting);
/// ```
pub fn places(queue: &PlanQueue, graph: &Graph) -> HashMap<String, QueueSpot> {
    // the entries not done, in the queue's order, a node queued again left out
    let mut seen = HashSet::new();
    let entries: Vec<&QueueEntry> = queue
        .listing
        .entries
        .iter()
        .map(|listed| &listed.entry)
        .filter(|entry| !matches!(entry.state, EntryState::Done | EntryState::Missing))
        .filter(|entry| seen.insert(entry.node.clone()))
        .collect();
    let mut spots: Vec<Option<QueueSpot>> = vec![None; entries.len()];
    let mut finished = Finished {
        plan: &queue.plan,
        graph,
        nodes: HashSet::new(),
    };
    let mut count = 0;
    // the work in progress is active, and is done before the loop takes anything more
    for (k, entry) in entries.iter().enumerate() {
        match entry.state {
            EntryState::InProgress => {
                count += 1;
                spots[k] = Some(QueueSpot::Active);
                finished.finish(&entry.node);
            }
            // a blocked entry is passed over, and never counted
            EntryState::Blocked => spots[k] = Some(QueueSpot::Blocked),
            _ => {}
        }
    }
    // then the first entry the loop could take, again and again, the first of them next
    while let Some(k) =
        (0..entries.len()).find(|&k| spots[k].is_none() && finished.takes(entries[k]))
    {
        count += 1;
        let first = !spots.contains(&Some(QueueSpot::Next));
        spots[k] = Some(match first {
            true => QueueSpot::Next,
            false => QueueSpot::Place(count),
        });
        finished.finish(&entries[k].node);
    }
    // the plan's own entries, and those never taken waiting on needs the queue doesn't hold
    entries
        .iter()
        .zip(spots)
        .filter(|(entry, _)| entry.node.plan == queue.plan)
        .map(|(entry, spot)| (entry.node.id.clone(), spot.unwrap_or(QueueSpot::Waiting)))
        .collect()
}

/// Each queued node's spot for a canvas of a plan, from the plan's page's queue, or none for a
/// canvas of another plan, or with no queue (C158)
///
/// # Arguments
///
/// * `queue` - The page's queue, if it has read one
/// * `plan` - The plan the canvas draws, named in full
/// * `graph` - The plan the canvas draws, built
pub fn spots_for(
    queue: Option<&PlanQueue>,
    plan: Option<&PlanName>,
    graph: &Graph,
) -> HashMap<String, QueueSpot> {
    match (queue, plan) {
        (Some(queue), Some(plan)) if queue.plan == *plan => places(queue, graph),
        _ => HashMap::new(),
    }
}

/// A place in words, as its badge's tooltip names it: `1st`, `2nd`, `3rd`, `4th`, `11th`
///
/// # Arguments
///
/// * `n` - The place, from 1
///
/// # Examples
///
/// ```
/// use reef_app::queue::ordinal;
///
/// assert_eq!(ordinal(2), "2nd");
/// assert_eq!(ordinal(12), "12th");
/// ```
pub fn ordinal(n: usize) -> String {
    // the teens take th, and otherwise the last digit picks the suffix
    let suffix = match (n % 10, n % 100) {
        (_, 11..=13) => "th",
        (1, _) => "st",
        (2, _) => "nd",
        (3, _) => "rd",
        _ => "th",
    };
    format!("{n}{suffix}")
}

/// What a node's queue actions do: queue it first or last, or take it off if it is queued itself
#[derive(Clone)]
pub struct QueueActions {
    /// The plan's queue
    pub queue: Queue,
    /// The node in full, as the queue names it
    pub node: NodeName,
    /// Whether the node itself is queued, which Off the queue shows for
    pub held: bool,
    /// The edit that queues it first, or why a group has nothing to queue
    pub first: Result<QueueEdit, NothingToQueue>,
    /// The edit that queues it last, or why a group has nothing to add (C217)
    pub last: Result<QueueEdit, NothingToQueue>,
    /// The plan, built, which its needs are found in
    pub graph: Rc<Graph>,
    /// The node, in the plan
    pub index: usize,
    /// The plan's full name
    pub plan: PlanName,
}

impl QueueActions {
    /// Queues the node at either end, asking first about its needs not done or queued ahead of
    /// it, and does nothing for a group with nothing left to queue there
    ///
    /// # Arguments
    ///
    /// * `at` - Which end, `Place::Top` for Queue first and `Place::Bottom` for Queue last
    pub fn put(&self, at: Place) {
        // the edit the button sends alone
        let alone = match at {
            Place::Top => self.first.clone(),
            _ => self.last.clone(),
        };
        // and whether to ask about its needs first
        if let Ok(alone) = alone {
            self.queue.queue(&self.graph, self.index, &self.plan, alone);
        }
    }
}

/// What queuing a node with one of its actions does: queue it at once, or ask first (C132)
#[derive(Debug, Clone, PartialEq)]
pub enum Queuing {
    /// Its needs are all done or queued ahead of it, so this edit queues it now
    Now(QueueEdit),
    /// Some aren't, so the question asks whether to queue them too
    Ask(Box<Asking>),
}

/// The question queuing a node asks when its needs aren't done or queued ahead of it: whether to
/// queue them ahead of it too
#[derive(Debug, Clone, PartialEq)]
pub struct Asking {
    /// The node's id
    pub node: String,
    /// Whether it is a group, queued as its members
    pub group: bool,
    /// The needs it would queue, in plan order, each named in full with its title
    pub needs: Vec<(NodeName, String)>,
    /// The edit Yes sends: the needs, then the node, in one edit
    pub with: QueueEdit,
    /// The edit No sends: the node alone, as it is queued without asking
    pub alone: QueueEdit,
}

/// What queuing a node does: the edit that queues it alone if its needs are all done or queued
/// ahead of where it goes, and otherwise the question whether to queue them too (C132)
///
/// At the bottom, every entry queued already stays ahead of it, and at the top none does, so a
/// need queued after the top is asked about and moved ahead of it. A need whose group is queued
/// counts as queued, since the group's entry stands for its members.
///
/// # Arguments
///
/// * `graph` - The plan, built
/// * `i` - The node to queue
/// * `plan` - The plan's full name, which the queue names its nodes in
/// * `alone` - The edit that queues it alone
/// * `queued` - The nodes queued now
pub fn queuing_with_needs(
    graph: &Graph,
    i: usize,
    plan: &PlanName,
    alone: QueueEdit,
    queued: &HashSet<NodeName>,
) -> Queuing {
    // where it goes, which only an edit that queues it has
    let Some(at) = alone.place().cloned() else {
        return Queuing::Now(alone);
    };
    // at the bottom every entry is ahead of it, and at the top none is
    let last = at == Place::Bottom;
    let ahead = |m: usize| last && held(graph, plan, queued, m);
    // its needs not done or queued ahead of it, in plan order
    let found = needs_to_queue(graph, i, ahead);
    if found.is_empty() {
        return Queuing::Now(alone);
    }
    // each named in full, with its title
    let needs: Vec<(NodeName, String)> = found
        .into_iter()
        .filter_map(|m| {
            let need = graph.node(m);
            plan.node(need.id.clone())
                .ok()
                .map(|name| (name, need.title.clone()))
        })
        .collect();
    // Yes queues the needs, then what the node is queued as, in one edit
    let nodes = needs
        .iter()
        .map(|(name, _)| name.clone())
        .chain(alone.nodes().iter().cloned())
        .collect();
    Queuing::Ask(Box::new(Asking {
        node: graph.node(i).id.clone(),
        group: graph.is_group(i),
        needs,
        with: QueueEdit::AddAll { nodes, at },
        alone,
    }))
}

/// The question queuing a node asks when its needs aren't done or queued ahead of it: queue them
/// ahead of it too, queue it alone, or cancel (C132)
///
/// The node menu and the sidebar both ask it through the plan's [`Queue`], so it stays once the
/// menu that asked it closes.
#[component]
pub fn QueueQuestion() -> Element {
    let queue = use_context::<Queue>();
    // nothing asked, nothing shown
    let Some(asked) = queue.asking.read().clone() else {
        return rsx! {};
    };
    let Asking {
        node,
        group,
        needs,
        with,
        alone,
    } = asked;
    // a group's members wait on its needs, and No queues them alone
    let (waits, just) = match group {
        true => (
            "Its members wait on these, which aren't done or queued ahead of them:",
            "Just its members".to_string(),
        ),
        false => (
            "It waits on these, which aren't done or queued ahead of it:",
            format!("Just {node}"),
        ),
    };
    rsx! {
        div {
            class: "reef-app-question-backdrop",
            onpointerdown: move |event| {
                // a press outside the question cancels it, and reaches nothing under it
                event.prevent_default();
                event.stop_propagation();
                queue.answer(None);
            },
            oncontextmenu: move |event| {
                // and so does a right-click, which opens no menu
                event.prevent_default();
                queue.answer(None);
            },
        }
        div {
            class: "reef-app-question",
            role: "dialog",
            "aria-modal": "true",
            "aria-label": "Queue {node}'s needs too?",
            "data-node": "{node}",
            onmounted: move |event| {
                // its first answer takes the keyboard's focus
                if let Some(first) = dom::mounted(&event.data()).and_then(|el| dom::query(&el, "button")) {
                    dom::focus(&first);
                }
            },
            onkeydown: move |event| {
                // the canvas's own keys stay out of it, and Escape cancels it
                event.stop_propagation();
                if event.key() == Key::Escape {
                    event.prevent_default();
                    queue.answer(None);
                }
            },
            h2 { class: "reef-app-question-head", "Queue {node}'s needs too?" }
            p { class: "reef-app-question-text", "{waits}" }
            ol { class: "reef-app-question-needs",
                for (name , title) in needs {
                    li { key: "{name}", "data-node": "{name}",
                        code { class: "reef-app-question-id", "{name.id}" }
                        if !title.is_empty() {
                            span { class: "reef-app-question-title", "{title}" }
                        }
                    }
                }
            }
            div { class: "reef-actions reef-app-question-answers",
                button {
                    class: "reef-button",
                    "data-act": "queue-with-needs",
                    title: "Queue each of them ahead of {node}, in plan order",
                    onclick: move |_| queue.answer(Some(with.clone())),
                    "Queue them too"
                }
                button {
                    class: "reef-button",
                    "data-act": "queue-alone",
                    title: "Queue {node} as it is queued now, without them",
                    onclick: move |_| queue.answer(Some(alone.clone())),
                    "{just}"
                }
                button {
                    class: "reef-button",
                    "data-act": "queue-cancel",
                    title: "Queue nothing",
                    onclick: move |_| queue.answer(None),
                    "Cancel"
                }
            }
        }
    }
}

/// What a Queue first or Queue last button says on hover: what it does, or why it does nothing
///
/// # Arguments
///
/// * `edit` - The edit it sends, or why a group has nothing to queue
/// * `end` - Which end it queues at, "first" or "last"
///
/// # Examples
///
/// ```
/// use reef_app::queue::{NothingToQueue, queue_title};
///
/// assert_eq!(queue_title(&Err(NothingToQueue::AllDone), "first"), "Every member is done");
/// assert_eq!(
///     queue_title(&Err(NothingToQueue::AllQueued), "last"),
///     "Every member not done is queued already"
/// );
/// ```
pub fn queue_title(edit: &Result<QueueEdit, NothingToQueue>, end: &str) -> String {
    match edit {
        // a group's members not queued yet, at the bottom, the rest left where they are (C217)
        Ok(QueueEdit::AddAll {
            at: Place::Bottom, ..
        }) => format!(
            "Put each of its members not done and not queued {end} in the queue, leaving those \
             queued where they are"
        ),
        // a group's members, moved there if queued already
        Ok(QueueEdit::AddAll { .. }) => {
            format!("Put each of its members not done {end} in the queue, or move them there")
        }
        // a node itself
        Ok(_) => format!("Put it {end} in the queue, or move it there"),
        // or nothing left to queue
        Err(NothingToQueue::AllDone) => "Every member is done".to_string(),
        Err(NothingToQueue::AllQueued) => "Every member not done is queued already".to_string(),
    }
}

/// Why a group's Queue first or Queue last has nothing to queue, which greys its button out
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NothingToQueue {
    /// Every member of the group is done
    AllDone,
    /// Every member not done is queued already, itself or through a group queued whole, which
    /// Queue last leaves where they are (C217)
    AllQueued,
}

/// Whether the queue holds a node, as an entry of its own or through a group of its queued whole
///
/// # Arguments
///
/// * `graph` - The plan, built
/// * `plan` - The plan's full name, which the queue names its nodes in
/// * `queued` - The nodes queued now
/// * `m` - The node
fn held(graph: &Graph, plan: &PlanName, queued: &HashSet<NodeName>, m: usize) -> bool {
    // the node itself, or any group it is in
    std::iter::once(m).chain(graph.ancestors(m)).any(|k| {
        plan.node(graph.node(k).id.clone())
            .is_ok_and(|name| queued.contains(&name))
    })
}

/// The edit that queues a node at a place: the node itself, or for a group each of its pieces
/// of work that isn't done, in plan order, in one edit
///
/// A node is queued as itself at either end, moved there if it is queued already. A group at the
/// top moves each of its members queued already up with the rest, but at the bottom leaves them
/// where they are and adds only those not queued yet (C217).
///
/// # Arguments
///
/// * `graph` - The plan, built
/// * `i` - The node to queue
/// * `plan` - The plan's full name, which the queue names its nodes in
/// * `at` - Where it goes, or its first member
/// * `queued` - The nodes queued now
pub fn queuing(
    graph: &Graph,
    i: usize,
    plan: &PlanName,
    at: Place,
    queued: &HashSet<NodeName>,
) -> Result<QueueEdit, NothingToQueue> {
    // what it is queued as, a group as its members not done
    let mut members = queued_as(graph, i);
    if members.is_empty() {
        return Err(NothingToQueue::AllDone);
    }
    // a group queued last adds only its members not queued yet, the rest left in place
    let group = graph.is_group(i);
    if group && at == Place::Bottom {
        members.retain(|&m| !held(graph, plan, queued, m));
        if members.is_empty() {
            return Err(NothingToQueue::AllQueued);
        }
    }
    // each named in full
    let mut nodes: Vec<NodeName> = members
        .into_iter()
        .filter_map(|m| plan.node(graph.node(m).id.clone()).ok())
        .collect();
    // a group as all of them at once, and a node as itself
    match group {
        true => Ok(QueueEdit::AddAll { nodes, at }),
        false => nodes
            .pop()
            .map(|node| QueueEdit::Add { node, at })
            .ok_or(NothingToQueue::AllDone),
    }
}

/// Reads a plan's queue, again after each change to the plan or its queue, and shares it with
/// the page below, and with each canvas of the plan as [`QueuePlaces`]
///
/// # Arguments
///
/// * `project` - The project the plan belongs to
/// * `plan` - The plan's name within it, which the route can change under the page
pub fn use_queue(project: ReadSignal<String>, plan: ReadSignal<String>) -> Queue {
    // the plan's changes, any of which can make an entry ready or waiting
    let changes = use_queue_changes(project, plan);
    // read in the client alone, as the payload is, after each change and each plan routed to
    let listing = use_resource(move || async move {
        let _ = changes();
        calls::queue(project(), plan()).await
    });
    let problem = use_signal(|| None::<String>);
    // a question asked of one plan's queue is put away when the route names another
    let mut asking = use_signal(|| None::<Asking>);
    use_effect(move || {
        let _ = plan();
        if asking.peek().is_some() {
            asking.set(None);
        }
    });
    // the queue with the plan whose page it is, which each canvas of the plan spots its queued
    // nodes from (C138, C158)
    let placed = use_memo(move || {
        let plan = PlanName::new(project(), plan()).ok()?;
        match &*listing.read() {
            Some(Ok(listing)) => Some(PlanQueue {
                plan,
                listing: listing.clone(),
            }),
            _ => None,
        }
    });
    use_context_provider(|| QueuePlaces(placed.into()));
    // the node a click on an entry asks the canvas to show (C144)
    let shown = use_signal(|| None::<NodeName>);
    use_context_provider(|| Queue {
        project,
        listing,
        problem,
        asking,
        shown,
    })
}

/// A drag of one entry, from where it was pressed
#[derive(Debug, Clone, PartialEq)]
struct Drag {
    /// The pointer dragging it
    pointer: i32,
    /// The entry's place when the drag began
    from: usize,
    /// Where the press began, from the viewport's top
    y0: f64,
    /// Whether it has moved far enough to be a drag
    moved: bool,
    /// The place among the other entries it would go to if let go now
    to: usize,
    /// The queue's nodes as the drag began, which the move is worked out from
    order: Vec<NodeName>,
}

impl Drag {
    /// The edit letting go makes, or `None` for one that leaves the entry where it was
    fn edit(&self) -> Option<QueueEdit> {
        // a press that never moved, or a drop back where it was, changes nothing
        if !self.moved || self.to == self.from {
            return None;
        }
        let node = self.order.get(self.from)?.clone();
        let others: Vec<&NodeName> = self.order.iter().filter(|n| **n != node).collect();
        // after the entry it was dropped below, or at the top
        let at = match self.to.checked_sub(1) {
            Some(above) => Place::After((*others.get(above)?).clone()),
            None => Place::Top,
        };
        Some(QueueEdit::Move { node, at })
    }
}

/// The queue panel: each entry of the plan's queue, its place, its state and why it waits, to
/// drag into order, with a switch that hides the done ones (C139)
///
/// # Arguments
///
/// * `project` - The project the plan belongs to
/// * `plan` - The plan whose queue it is
#[component]
pub fn QueuePanel(project: ReadSignal<String>, plan: ReadSignal<String>) -> Element {
    let queue = use_context::<Queue>();
    let drag = use_signal(|| None::<Drag>);
    let mut hide_done = use_hide_done();
    let hiding = hide_done();
    let problem = queue.problem.read().clone();
    let dragging = drag.read().as_ref().is_some_and(|d| d.moved);
    // how many done entries the switch hides, as the queue was last read
    let hidden = match &*queue.listing.read() {
        Some(Ok(listing)) => listing.entries.len() - shown_entries(&listing.entries, hiding).len(),
        _ => 0,
    };
    let body = match &*queue.listing.read() {
        None => rsx! {
            p { class: "reef-app-muted", "Loading…" }
        },
        Some(Err(error)) => rsx! {
            p { class: "reef-app-error", "Reading the queue failed: {error}" }
        },
        Some(Ok(listing)) if listing.entries.is_empty() => rsx! {
            p { class: "reef-app-muted reef-app-queue-empty",
                "Nothing queued. Queue a node from its sidebar, or with "
                code { "reef queue add <ID>" }
                "."
            }
        },
        Some(Ok(listing)) => {
            // the entries shown, each at its place in the whole queue (C139)
            let shown = shown_entries(&listing.entries, hiding);
            // names in full across several plans, and the order a drag or a key is worked out
            // from, which is the shown entries' alone
            let qualified = listing.plans.len() > 1;
            let order: Vec<NodeName> = shown.iter().map(|(_, l)| l.entry.node.clone()).collect();
            match shown.is_empty() {
                // every entry is done, and hidden
                true => rsx! {
                    p { class: "reef-app-muted reef-app-queue-all-done", "Every entry is done." }
                },
                false => rsx! {
                    ol { class: if dragging { "reef-app-queue-list dragging" } else { "reef-app-queue-list" },
                        for (k , (place , listed)) in shown.into_iter().enumerate() {
                            QueueItem {
                                key: "{listed.entry.node}",
                                k,
                                place,
                                listed: listed.clone(),
                                order: order.clone(),
                                qualified,
                                drag,
                            }
                        }
                    }
                },
            }
        }
    };
    // what the switch's hover says it does
    let switch_title = match hiding {
        true => "Show the done entries again",
        false => "Leave the done entries out of the list",
    };
    rsx! {
        aside { class: "reef-app-queue", "aria-label": "The queue of {project}/{plan}",
            div { class: "reef-app-queue-bar",
                h2 { class: "reef-app-queue-head", "Queue" }
                button {
                    class: "reef-app-queue-hide",
                    role: "switch",
                    "aria-checked": "{hiding}",
                    "data-act": "hide-done",
                    title: switch_title,
                    onclick: move |_| {
                        // flipped, and kept for the next page to open with
                        let on = !hide_done();
                        hide_done.set(on);
                        keep_hide_done(on);
                    },
                    span { class: "reef-app-switch", "aria-hidden": "true" }
                    "Hide done"
                }
            }
            if hidden > 0 {
                p { class: "reef-app-queue-hidden", "{hidden} done hidden" }
            }
            if let Some(problem) = problem {
                p { class: "reef-app-error reef-app-queue-problem", "{problem}" }
            }
            {body}
        }
    }
}

/// One entry of the queue: a grip to drag it by, its place, name, state and title, why it
/// waits, and a button that takes it off
///
/// # Arguments
///
/// * `k` - Its place among the entries shown, from 0, which drags and keys move it by
/// * `place` - Its place in the whole queue, from 1, which it is numbered by (C139)
/// * `listed` - The entry
/// * `order` - The nodes of the entries shown, in order
/// * `qualified` - Whether to name it in full, as across several plans
/// * `drag` - The drag under way, if any
#[component]
fn QueueItem(
    k: usize,
    place: usize,
    listed: Listed,
    order: Vec<NodeName>,
    qualified: bool,
    drag: Signal<Option<Drag>>,
) -> Element {
    let queue = use_context::<Queue>();
    let mut grip = use_signal(|| None::<El>);
    let entry = listed.entry;
    let node = entry.node.clone();
    let name = match qualified {
        true => node.to_string(),
        false => node.id.clone(),
    };
    let state = entry.state.as_str();
    let lines = details(&node, &entry.state);
    // who put it where it is, if that is known
    let placed = listed.placed.as_ref().and_then(Placed::describe);
    // how the drag under way marks this entry: dragged, or where the dragged one would land
    let marks = drag.read().as_ref().filter(|d| d.moved).map(|d| {
        let others = d.order.len().saturating_sub(1);
        // this entry's place among the others, if it isn't the one dragged
        let among = match k.cmp(&d.from) {
            std::cmp::Ordering::Less => Some(k),
            std::cmp::Ordering::Equal => None,
            std::cmp::Ordering::Greater => Some(k - 1),
        };
        match among {
            None => " dragged",
            Some(_) if d.to == d.from => "",
            Some(i) if i == d.to => " drop-before",
            Some(i) if d.to == others && i + 1 == others => " drop-after",
            Some(_) => "",
        }
    });
    let class = format!("reef-app-queue-entry{}", marks.unwrap_or(""));
    // the edits a key makes: a place up or down among those shown, to either end, or off
    let keyed = order.clone();
    let off = node.clone();
    let picked = node.clone();
    let on_key = move |event: KeyboardEvent| {
        let node = keyed[k].clone();
        let key = event.key();
        match key {
            // Enter shows its node, as a click on it does (C144)
            Key::Enter => {
                event.prevent_default();
                queue.show(node);
            }
            // Delete takes it off
            Key::Delete => {
                event.prevent_default();
                queue.edit(QueueEdit::Remove { node });
            }
            // and the rest move it, stepping over any entry hidden (C139)
            _ => {
                if let Some(at) = key_place(&key, k, &keyed) {
                    event.prevent_default();
                    queue.edit(QueueEdit::Move { node, at });
                }
            }
        }
    };
    rsx! {
        li {
            class: "{class}",
            tabindex: "0",
            "data-node": "{node}",
            "data-state": "{state}",
            onkeydown: on_key,
            // a click anywhere but its grip and its × shows its node on the canvas (C144)
            onclick: move |_| queue.show(picked.clone()),
            span {
                class: "reef-app-queue-grip",
                title: "Drag to reorder",
                "aria-hidden": "true",
                onmounted: move |event| grip.set(dom::mounted(&event.data())),
                // the click a press or a drag let go fires lands here, the pointer captured, and
                // shows nothing
                onclick: move |event| event.stop_propagation(),
                onpointerdown: move |event| {
                    // the primary button, or a touch, starts a press on this entry
                    if event.trigger_button() != Some(dioxus::html::input_data::MouseButton::Primary) {
                        return;
                    }
                    event.prevent_default();
                    if let Some(el) = grip.peek().as_ref() {
                        dom::capture(el, event.pointer_id());
                    }
                    let y0 = event.client_coordinates().y;
                    drag.set(Some(Drag { pointer: event.pointer_id(), from: k, y0, moved: false, to: k, order: order.clone() }));
                },
                onpointermove: move |event| {
                    let Some(mut held) = drag.peek().clone() else { return };
                    if held.pointer != event.pointer_id() {
                        return;
                    }
                    // a press becomes a drag once it has moved far enough
                    let y = event.client_coordinates().y;
                    held.moved |= (y - held.y0).abs() > MIN_DRAG;
                    // it goes after every other entry whose middle is above the pointer
                    let rows = grip.peek().as_ref().and_then(|el| dom::closest(el, "ol")).map(|list| dom::query_all(&list, "li.reef-app-queue-entry")).unwrap_or_default();
                    held.to = rows.iter().enumerate().filter(|(i, _)| *i != held.from).filter(|(_, row)| {
                        let b = dom::bounds(row);
                        b.top + b.height / 2.0 < y
                    }).count();
                    drag.set(Some(held));
                },
                onpointerup: move |event| released(queue, grip, drag, event.pointer_id()),
                onpointercancel: move |event| released(queue, grip, drag, event.pointer_id()),
                "⠿"
            }
            span { class: "reef-app-queue-place", "{place}." }
            div { class: "reef-app-queue-body",
                div { class: "reef-app-queue-top",
                    code { class: "reef-app-queue-id", "{name}" }
                    span { class: "reef-app-queue-state s-{state}", "{state}" }
                }
                if !entry.title.is_empty() {
                    div { class: "reef-app-queue-title", "{entry.title}" }
                }
                for line in lines {
                    div { class: "reef-app-queue-needs", "{line}" }
                }
                if let Some(placed) = placed {
                    div { class: "reef-app-queue-placed", "{placed}" }
                }
            }
            button {
                class: "reef-app-queue-off",
                "data-act": "unqueue",
                title: "Take off the queue",
                onclick: move |event| {
                    // taking it off shows nothing
                    event.stop_propagation();
                    queue.edit(QueueEdit::Remove { node: off.clone() });
                },
                onkeydown: move |event| {
                    // Enter presses the button, rather than showing the entry's node
                    if event.key() == Key::Enter {
                        event.stop_propagation();
                    }
                },
                "×"
            }
        }
    }
}

/// An entry let go: the pointer released, and the move made if it was dragged somewhere new
///
/// # Arguments
///
/// * `queue` - The queue
/// * `grip` - The entry's grip, holding the pointer
/// * `drag` - The drag
/// * `pointer` - The pointer let go
fn released(queue: Queue, grip: Signal<Option<El>>, mut drag: Signal<Option<Drag>>, pointer: i32) {
    // only the pointer that pressed ends the drag
    let Some(held) = drag.peek().clone() else {
        return;
    };
    if held.pointer != pointer {
        return;
    }
    drag.set(None);
    if let Some(el) = grip.peek().as_ref() {
        dom::release(el, pointer);
    }
    // one move, which writes the one row of the entry moved
    if let Some(edit) = held.edit() {
        queue.edit(edit);
    }
}

/// The lines under an entry: the needs it waits on, or the members next takes for a group
///
/// # Arguments
///
/// * `node` - The entry's node
/// * `state` - The entry's state
fn details(node: &NodeName, state: &EntryState) -> Vec<String> {
    match state {
        EntryState::Waiting(needs) => needs_lines(needs),
        // a group stands for its ready members, which are named
        EntryState::Ready(ids) if !(ids.len() == 1 && ids[0] == node.id) => {
            vec![format!("members ready: {}", ids.join(", "))]
        }
        _ => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::{
        Asking, Drag, NothingToQueue, PlanQueue, QueueSpot, Queuing, key_place, ordinal, places,
        queue_title, queuing, queuing_with_needs, shown_entries, spots_for,
    };
    use dioxus::prelude::Key;
    use reef_api::{Listed, Place, QueueEdit, QueueListing};
    use reef_model::{
        EntryState, Graph, Node, NodeKind, NodeName, PlanName, QueueEntry, Status, WaitsOn,
    };
    use std::collections::{HashMap, HashSet};

    /// A drag of an entry from one place to another
    ///
    /// # Arguments
    ///
    /// * `from` - Where it was pressed
    /// * `to` - Where among the others it would land
    fn drag(from: usize, to: usize) -> Drag {
        let order: Vec<NodeName> = ["p/a/A", "p/a/B", "p/a/C"]
            .iter()
            .map(|n| n.parse().unwrap())
            .collect();
        Drag {
            pointer: 1,
            from,
            y0: 0.0,
            moved: true,
            to,
            order,
        }
    }

    /// A drop is one move after the entry above where it lands, or to the top, and a drop where
    /// it was, or a press that never moved, is none
    #[test]
    fn a_drop_is_one_move_by_name() {
        let named = |n: &str| -> NodeName { n.parse().unwrap() };
        // C to the top, and A below B
        assert_eq!(
            drag(2, 0).edit(),
            Some(QueueEdit::Move {
                node: named("p/a/C"),
                at: Place::Top
            })
        );
        assert_eq!(
            drag(0, 1).edit(),
            Some(QueueEdit::Move {
                node: named("p/a/A"),
                at: Place::After(named("p/a/B"))
            })
        );
        // A to the bottom, below C
        assert_eq!(
            drag(0, 2).edit(),
            Some(QueueEdit::Move {
                node: named("p/a/A"),
                at: Place::After(named("p/a/C"))
            })
        );
        // back where it was, or never moved
        assert_eq!(drag(1, 1).edit(), None);
        let still = Drag {
            moved: false,
            ..drag(2, 0)
        };
        assert_eq!(still.edit(), None);
    }

    /// Hiding done entries leaves the rest in order at their places in the whole queue, a group
    /// queued whole and done hidden too, and a drag or a key among the shown entries lands beside
    /// a shown entry, after the one it was dropped below, stepping over those hidden (C139)
    #[test]
    fn hiding_done_keeps_places_and_moves_land_among_the_shown() {
        let named = |n: &str| -> NodeName { format!("p/a/{n}").parse().unwrap() };
        // an entry in a state, as the queue lists it
        let listed = |id: &str, state: EntryState| Listed {
            rank: id.to_string(),
            entry: QueueEntry {
                node: named(id),
                title: format!("{id} Some work"),
                kind: NodeKind::Generic,
                state,
            },
            placed: None,
        };
        // A, B done, C, D done, the group G queued whole and done, and E
        let entries = vec![
            listed("A", EntryState::Ready(vec!["A".into()])),
            listed("B", EntryState::Done),
            listed("C", EntryState::Waiting(Vec::new())),
            listed("D", EntryState::Done),
            listed("G", EntryState::Done),
            listed("E", EntryState::InProgress),
        ];
        // each entry and its place, as the panel would show them
        let shown = |hide: bool| -> Vec<(usize, String)> {
            shown_entries(&entries, hide)
                .into_iter()
                .map(|(place, l)| (place, l.entry.node.id.clone()))
                .collect()
        };
        // with the switch off, every entry at its place
        let all: Vec<(usize, String)> = ["A", "B", "C", "D", "G", "E"]
            .iter()
            .enumerate()
            .map(|(k, id)| (k + 1, id.to_string()))
            .collect();
        assert_eq!(shown(false), all);
        // and with it on, the rest in order at their places in the whole queue
        assert_eq!(
            shown(true),
            vec![(1, "A".into()), (3, "C".into()), (6, "E".into())]
        );
        // a drag is worked out among the shown entries alone
        let order: Vec<NodeName> = ["A", "C", "E"].iter().map(|id| named(id)).collect();
        let dragged = |from: usize, to: usize| Drag {
            pointer: 1,
            from,
            y0: 0.0,
            moved: true,
            to,
            order: order.clone(),
        };
        // E dropped below A lands just after A, ahead of the hidden B
        assert_eq!(
            dragged(2, 1).edit(),
            Some(QueueEdit::Move {
                node: named("E"),
                at: Place::After(named("A"))
            })
        );
        // A dropped below E lands after E, and C dropped above A at the top
        assert_eq!(
            dragged(0, 2).edit(),
            Some(QueueEdit::Move {
                node: named("A"),
                at: Place::After(named("E"))
            })
        );
        assert_eq!(
            dragged(1, 0).edit(),
            Some(QueueEdit::Move {
                node: named("C"),
                at: Place::Top
            })
        );
        // a key steps over hidden entries to land beside a shown one, or at an end
        assert_eq!(
            key_place(&Key::ArrowDown, 0, &order),
            Some(Place::After(named("C")))
        );
        assert_eq!(
            key_place(&Key::ArrowUp, 2, &order),
            Some(Place::Before(named("C")))
        );
        assert_eq!(key_place(&Key::ArrowUp, 1, &order), Some(Place::Top));
        assert_eq!(key_place(&Key::End, 0, &order), Some(Place::Bottom));
        assert_eq!(key_place(&Key::Home, 2, &order), Some(Place::Top));
        // and moves nothing past an end, nor for a key that doesn't move
        assert_eq!(key_place(&Key::ArrowUp, 0, &order), None);
        assert_eq!(key_place(&Key::ArrowDown, 2, &order), None);
        assert_eq!(key_place(&Key::Home, 0, &order), None);
        assert_eq!(key_place(&Key::End, 2, &order), None);
        assert_eq!(key_place(&Key::Tab, 1, &order), None);
    }

    /// A node is queued as itself, a group as its members not done in one edit, and a group all
    /// done not at all
    #[test]
    fn a_group_is_queued_in_one_edit() {
        // a group with a group inside it, a done member, and a node of its own
        let node = |id: &str, parent: Option<&str>, status: Option<Status>| Node {
            id: id.into(),
            parent: parent.map(Into::into),
            status,
            ..Node::default()
        };
        let (graph, problems) = Graph::build(vec![
            node("G", None, None),
            node("a", Some("G"), Some(Status::Done)),
            node("H", Some("G"), None),
            node("h1", Some("H"), None),
            node("b", Some("G"), None),
            node("E", None, None),
            node("e1", Some("E"), Some(Status::Done)),
        ]);
        assert!(problems.is_empty(), "{problems:?}");
        let plan = PlanName::new("p", "a").unwrap();
        let at = |id: &str| graph.index_of(id).unwrap();
        let named = |n: &str| -> NodeName { n.parse().unwrap() };
        let none = HashSet::new();
        // the group as its members not done, a group within it as its own, in one edit
        assert_eq!(
            queuing(&graph, at("G"), &plan, Place::Top, &none),
            Ok(QueueEdit::AddAll {
                nodes: vec![named("p/a/h1"), named("p/a/b")],
                at: Place::Top
            })
        );
        // a node as itself, as before
        assert_eq!(
            queuing(&graph, at("b"), &plan, Place::Bottom, &none),
            Ok(QueueEdit::Add {
                node: named("p/a/b"),
                at: Place::Bottom
            })
        );
        // and a group with nothing left to do queues nothing
        assert_eq!(
            queuing(&graph, at("E"), &plan, Place::Top, &none),
            Err(NothingToQueue::AllDone)
        );
    }

    /// Queue last on a group adds only its members not done and not queued yet, itself or through
    /// a group queued whole, in plan order, and nothing once all are queued; Queue first moves
    /// them all, and a node queued already is still moved to either end (C217)
    #[test]
    fn queue_last_adds_only_members_not_queued() {
        // a group with a group inside it, a done member, a node of its own, and a group all done
        let node = |id: &str, parent: Option<&str>, status: Option<Status>| Node {
            id: id.into(),
            parent: parent.map(Into::into),
            status,
            ..Node::default()
        };
        let (graph, problems) = Graph::build(vec![
            node("G", None, None),
            node("a", Some("G"), Some(Status::Done)),
            node("H", Some("G"), None),
            node("h1", Some("H"), None),
            node("b", Some("G"), None),
            node("E", None, None),
            node("e1", Some("E"), Some(Status::Done)),
        ]);
        assert!(problems.is_empty(), "{problems:?}");
        let plan = PlanName::new("p", "a").unwrap();
        let named = |id: &str| -> NodeName { plan.node(id).unwrap() };
        // what queuing a node at an end sends, with some nodes queued already
        let queues = |id: &str, at: Place, held: &[&str]| {
            let queued: HashSet<NodeName> = held.iter().map(|id| named(id)).collect();
            queuing(&graph, graph.index_of(id).unwrap(), &plan, at, &queued)
        };
        let all = |ids: &[&str], at: Place| -> Result<QueueEdit, NothingToQueue> {
            let nodes = ids.iter().map(|id| named(id)).collect();
            Ok(QueueEdit::AddAll { nodes, at })
        };
        // with nothing queued, either end queues every member not done
        assert_eq!(
            queues("G", Place::Bottom, &[]),
            all(&["h1", "b"], Place::Bottom)
        );
        assert_eq!(queues("G", Place::Top, &[]), all(&["h1", "b"], Place::Top));
        // with h1 queued, last adds b alone, and first moves h1 up with it
        assert_eq!(
            queues("G", Place::Bottom, &["h1"]),
            all(&["b"], Place::Bottom)
        );
        assert_eq!(
            queues("G", Place::Top, &["h1"]),
            all(&["h1", "b"], Place::Top)
        );
        // a member held by its group queued whole is queued already too
        assert_eq!(
            queues("G", Place::Bottom, &["H"]),
            all(&["b"], Place::Bottom)
        );
        // with every member not done queued, last has nothing to add, and first still moves them
        let queued_already = Err(NothingToQueue::AllQueued);
        assert_eq!(queues("G", Place::Bottom, &["h1", "b"]), queued_already);
        assert_eq!(queues("G", Place::Bottom, &["G"]), queued_already);
        assert_eq!(
            queues("G", Place::Top, &["h1", "b"]),
            all(&["h1", "b"], Place::Top)
        );
        // a node queued already is still moved to the bottom, since it was named
        assert_eq!(
            queues("b", Place::Bottom, &["b"]),
            Ok(QueueEdit::Add {
                node: named("b"),
                at: Place::Bottom
            })
        );
        // and a group all done has nothing at either end, whatever is queued
        assert_eq!(
            queues("E", Place::Bottom, &[]),
            Err(NothingToQueue::AllDone)
        );
        assert_eq!(
            queues("E", Place::Top, &["e1"]),
            Err(NothingToQueue::AllDone)
        );
        // each button's title says what it does, or why it does nothing
        assert_eq!(
            queue_title(&queues("G", Place::Bottom, &["h1"]), "last"),
            "Put each of its members not done and not queued last in the queue, leaving those \
             queued where they are"
        );
        assert_eq!(
            queue_title(&queues("G", Place::Top, &["h1"]), "first"),
            "Put each of its members not done first in the queue, or move them there"
        );
        assert_eq!(
            queue_title(&queued_already, "last"),
            "Every member not done is queued already"
        );
    }

    /// A node whose needs aren't done or queued ahead of where it goes asks about them, and one
    /// whose needs are is queued at once
    #[test]
    fn a_nodes_needs_are_asked_about() {
        // needs in turn, a done need, a group need with a done member, and a group queued whole
        let node = |id: &str, parent: Option<&str>, needs: &[&str], status: Option<Status>| Node {
            id: id.into(),
            title: format!("{id} Some work"),
            parent: parent.map(Into::into),
            needs: needs.iter().map(|n| n.to_string()).collect(),
            status,
            ..Node::default()
        };
        let (graph, problems) = Graph::build(vec![
            node("R1", None, &[], None),
            node("R2", None, &[], Some(Status::Done)),
            node("R3", None, &["R1", "R2"], None),
            node("RG", None, &[], None),
            node("RG1", Some("RG"), &["R3"], None),
            node("RG2", Some("RG"), &[], Some(Status::Done)),
            node("R4", None, &["RG"], None),
            node("R6", None, &["R2"], None),
            node("QG", None, &[], None),
            node("q1", Some("QG"), &[], None),
            node("R7", None, &["q1"], None),
        ]);
        assert!(problems.is_empty(), "{problems:?}");
        let plan = PlanName::new("p", "a").unwrap();
        let named = |n: &str| -> NodeName { plan.node(n).unwrap() };
        let queued =
            |ids: &[&str]| -> HashSet<NodeName> { ids.iter().map(|id| named(id)).collect() };
        let alone = |id: &str, at: Place| QueueEdit::Add {
            node: named(id),
            at,
        };
        // what queuing a node at an end does, with some nodes queued already
        let asks = |id: &str, at: Place, held: &[&str]| {
            let i = graph.index_of(id).unwrap();
            queuing_with_needs(&graph, i, &plan, alone(id, at), &queued(held))
        };
        // R6's need is done, so it is queued at once
        assert_eq!(
            asks("R6", Place::Bottom, &[]),
            Queuing::Now(alone("R6", Place::Bottom))
        );
        // R4's needs in turn are asked about, RG as its member not done, and Yes queues them first
        let needs = |ids: &[&str]| -> Vec<(NodeName, String)> {
            ids.iter()
                .map(|id| (named(id), format!("{id} Some work")))
                .collect()
        };
        assert_eq!(
            asks("R4", Place::Bottom, &[]),
            Queuing::Ask(Box::new(Asking {
                node: "R4".into(),
                group: false,
                needs: needs(&["R1", "R3", "RG1"]),
                with: QueueEdit::AddAll {
                    nodes: ["R1", "R3", "RG1", "R4"]
                        .iter()
                        .map(|id| named(id))
                        .collect(),
                    at: Place::Bottom
                },
                alone: alone("R4", Place::Bottom),
            }))
        );
        // queued last, R3 queued already is ahead of it, so neither it nor R1 below it is asked
        let Queuing::Ask(asked) = asks("R4", Place::Bottom, &["R3"]) else {
            panic!("R4 should ask about RG1");
        };
        assert_eq!(asked.needs, needs(&["RG1"]));
        // and with RG1 queued too, it is queued at once
        assert_eq!(
            asks("R4", Place::Bottom, &["R3", "RG1"]),
            Queuing::Now(alone("R4", Place::Bottom))
        );
        // queued first, those queued already would be after it, so all are asked and moved ahead
        let Queuing::Ask(asked) = asks("R4", Place::Top, &["R3", "RG1"]) else {
            panic!("R4 should ask about its needs queued after the top");
        };
        assert_eq!(asked.needs, needs(&["R1", "R3", "RG1"]));
        assert_eq!(
            asked.with,
            QueueEdit::AddAll {
                nodes: ["R1", "R3", "RG1", "R4"]
                    .iter()
                    .map(|id| named(id))
                    .collect(),
                at: Place::Top
            }
        );
        // a need whose group is queued whole is held by the group's entry
        assert_eq!(
            asks("R7", Place::Bottom, &["QG"]),
            Queuing::Now(alone("R7", Place::Bottom))
        );
    }

    /// Each of a plan's queued nodes is spotted by walking the queue in the order the loop takes
    /// it: the work in progress active and finished first, then the first entry that is ready or
    /// whose needs the entries before it finish, again and again, the first taken next; a need
    /// on a group met once its members queued are taken, and one on a member once its group
    /// queued whole is; an entry waiting on a need the queue doesn't hold waiting, a blocked one
    /// blocked, neither counted; done, missing and repeated entries left out; and another plan's
    /// entries counted but not kept
    #[test]
    fn a_queued_nodes_spot_is_found_from_the_entries() {
        let (plan, other) = (
            PlanName::new("p", "a").unwrap(),
            PlanName::new("p", "b").unwrap(),
        );
        // the plan: needs between loose nodes, a group G of a member to do and one done, which
        // H needs, and a group K whose member M needs
        let node = |id: &str, parent: Option<&str>, needs: &[&str], status: Option<Status>| Node {
            id: id.into(),
            parent: parent.map(Into::into),
            needs: needs.iter().map(|n| n.to_string()).collect(),
            status,
            ..Node::default()
        };
        let (graph, problems) = Graph::build(vec![
            node("D", None, &[], Some(Status::Done)),
            node("A", None, &[], Some(Status::InProgress)),
            node("V", None, &["A"], None),
            node("R", None, &[], None),
            node("W", None, &["R"], None),
            node("Z", None, &[], None),
            node("U", None, &["Z"], None),
            node("B", None, &[], Some(Status::Blocked)),
            node("G", None, &[], None),
            node("g1", Some("G"), &[], None),
            node("g2", Some("G"), &[], Some(Status::Done)),
            node("H", None, &["G"], None),
            node("K", None, &[], None),
            node("k1", Some("K"), &[], None),
            node("M", None, &["k1"], None),
        ]);
        assert!(problems.is_empty(), "{problems:?}");
        // an entry of a plan in a state, as the queue lists it
        let listed = |plan: &PlanName, id: &str, state: EntryState| Listed {
            rank: id.to_string(),
            entry: QueueEntry {
                node: plan.node(id).unwrap(),
                title: format!("{id} Some work"),
                kind: NodeKind::Generic,
                state,
            },
            placed: None,
        };
        let ready = |id: &str| EntryState::Ready(vec![id.to_string()]);
        let waits = |need: &str| {
            EntryState::Waiting(vec![WaitsOn {
                id: need.into(),
                ..WaitsOn::default()
            }])
        };
        // queued ahead of their needs, around the work in progress, another plan's entry, a
        // member of G queued on its own, K queued whole, a missing entry and R queued again
        let listing = QueueListing {
            plans: vec![plan.clone(), other.clone()],
            entries: vec![
                listed(&plan, "D", EntryState::Done),
                listed(&plan, "V", waits("A")),
                listed(&plan, "W", waits("R")),
                listed(&plan, "A", EntryState::InProgress),
                listed(&plan, "R", ready("R")),
                listed(&plan, "U", waits("Z")),
                listed(&plan, "B", EntryState::Blocked),
                listed(&other, "X", ready("X")),
                listed(&plan, "H", waits("G")),
                listed(&plan, "g1", ready("g1")),
                listed(&plan, "M", waits("k1")),
                listed(&plan, "K", ready("k1")),
                listed(&plan, "Gone", EntryState::Missing),
                listed(&plan, "R", ready("R")),
            ],
        };
        let queue = PlanQueue {
            plan: plan.clone(),
            listing,
        };
        // A first, then V once A is done, R, W once R is, X, g1, H once g1 is, K, and M once K
        // is, while U waits on Z, which isn't queued, and B is blocked
        let expected: HashMap<String, QueueSpot> = [
            ("A", QueueSpot::Active),
            ("V", QueueSpot::Next),
            ("R", QueueSpot::Place(3)),
            ("W", QueueSpot::Place(4)),
            ("g1", QueueSpot::Place(6)),
            ("H", QueueSpot::Place(7)),
            ("K", QueueSpot::Place(8)),
            ("M", QueueSpot::Place(9)),
            ("U", QueueSpot::Waiting),
            ("B", QueueSpot::Blocked),
        ]
        .into_iter()
        .map(|(id, spot)| (id.to_string(), spot))
        .collect();
        assert_eq!(places(&queue, &graph), expected);
        // a canvas of this plan spots them, and one of another plan, or with no queue, doesn't
        assert_eq!(spots_for(Some(&queue), Some(&plan), &graph), expected);
        assert!(spots_for(Some(&queue), Some(&other), &graph).is_empty());
        assert!(spots_for(None, Some(&plan), &graph).is_empty());
        // and with nothing in progress, the first ready entry is next
        let listing = QueueListing {
            plans: vec![plan.clone()],
            entries: vec![
                listed(&plan, "W", waits("R")),
                listed(&plan, "R", ready("R")),
                listed(&plan, "Z", ready("Z")),
            ],
        };
        let spots = places(
            &PlanQueue {
                plan: plan.clone(),
                listing,
            },
            &graph,
        );
        let said: Vec<String> = ["R", "W", "Z"]
            .iter()
            .map(|id| spots[*id].value())
            .collect();
        assert_eq!(said, ["next", "2", "3"]);
        // nothing is spotted from an empty queue
        let empty = PlanQueue {
            plan: plan.clone(),
            listing: QueueListing::default(),
        };
        assert!(places(&empty, &graph).is_empty());
        // and each place reads in words as its tooltip says it
        let words: Vec<String> = [1, 2, 3, 4, 11, 12, 13, 21, 22, 23, 101, 102, 111]
            .into_iter()
            .map(ordinal)
            .collect();
        assert_eq!(
            words,
            [
                "1st", "2nd", "3rd", "4th", "11th", "12th", "13th", "21st", "22nd", "23rd",
                "101st", "102nd", "111th"
            ]
        );
    }
}
