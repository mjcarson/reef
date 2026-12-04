//! next_task: the next node taken for the loop of the pane a session runs in, started in this
//! checkout, and handed back whole
//!
//! ```text
//! reef take [--pane KEY] [--project NAME]   # what the MCP tool next_task does
//! ```
//!
//! - **Through the pane's loop.** A node is taken for the loop its session's pane keeps, which
//!   no other loop may hold ([`LoopEdit::Hold`]). A pane with no loop is refused, saying how to
//!   start one, since starting a loop is the user's to do.
//! - **The same node until it is done.** A loop holding a node to do or in progress hands it
//!   out again. One done, blocked or gone from its plan is passed by, and the next taken. One
//!   held for it but not started yet, as the waiter and `reef take <node>` hold one, is handed
//!   out as taken.
//! - **The queue's work only,** in the queue's order, passing over each node another loop holds
//!   (C135). A loop stops at the queue's end rather than go on in plan order, and in zellij or
//!   tmux it waits there for a node to be queued ([`crate::wait`]). A paused loop takes no new
//!   node.
//! - **Started before plan mode.** The node taken is started in this checkout as `reef take
//!   --here` starts it: pinned, recorded and marked in progress, since plan mode holds writes
//!   back. One that can't be started is let go of again.
//! - **Planned in plan mode, whatever Claude chooses** (C134), **or worked in auto mode where
//!   its user prefers it** (C136). reef's PreToolUse hook asks for next_task while it would hand
//!   out a node the session isn't in the mode for ([`to_work`]), and its PermissionRequest hook
//!   allows it, putting the session in plan mode or auto mode. Each hold records the mode its
//!   holder prefers for each node's plan, so a node keeps the mode it began in. Until a planned
//!   node's plan goes up, ExitPlanMode marking it on the loop ([`mark_planned`]), the PreToolUse
//!   hook refuses its writes outside plan mode ([`unplanned`]).
//! - **Handed back whole:** the node as `reef node get --md` prints it, then the notes that bear
//!   on it and those its title and why find ([`crate::recall`], C175), then the queue's entries
//!   passed over and why. With nothing to take, next's report says what everything waits on.
//! - **With the steps that finish it,** for the plan to end with ([`finish_steps`]): its
//!   criteria, its status, a note of what it taught, and a commit of everything it changed.
//!   Approving a plan may clear the
//!   context, leaving the plan alone, and a seal takes only what is tracked, so a node a plan
//!   never says to commit would be sealed without its new files. A node with a thread that
//!   wants an answer gets steps answering it too, as a round's are.
//! - **The Stop hook ends a node once** ([`ended`]). While the node the loop holds isn't done,
//!   Claude is waiting on the user, and the hook lets it stop. Once it is done, the hook acts on
//!   its end once, recorded as [`LoopEdit::Acted`], whatever `stop_hook_active` says: it names
//!   the next node, or says the loop is paused or nothing queued is ready. In a zellij or tmux
//!   pane, reef then clears the session and asks for the next node itself ([`crate::clear`]), or
//!   waits for one to be queued ([`crate::wait`]).
//! - **A group at once, for a loop wider than one node.** It takes up to its width of ready
//!   nodes, held as one ([`LoopEdit::Hold`]): the loop's session works the first in its own
//!   checkout, and each member gets a session of its own in its own worktree. In zellij or tmux
//!   reef opens a pane for each, running `claude -w <id>` ([`crate::open`]), unless the loop was
//!   started with `--no-open`; elsewhere the user runs that, or `! reef join` in a session they
//!   have open.
//! - **A member's session takes its member.** next_task in a pane that joined a member hands out
//!   that node, started in its worktree already, and joins a pane whose checkout is a member's
//!   worktree that no pane joined.
//! - **The group ends once, when all of it is done** ([`group_end`]). Each node's Stop says what
//!   the group still waits on, and the Stop that finds it all done acts on its end, recorded as
//!   the loop's own node's, whichever pane it runs in. Only then is the loop's pane cleared. A
//!   member let go of with `reef loop release` leaves the group, and the release acts on the end
//!   it kept waiting ([`act_on_end`]).
//! - **Merged before the next group.** A group's members are worked on branches of their own,
//!   so next_task takes no new group while a member's branch isn't in the loop's checkout's HEAD
//!   yet, and names each one to merge. A branch that is gone, as a squash and a delete leave it,
//!   is merged.
//! - **Open comments before any new node.** A done node with a thread that wants an answer, one
//!   open whose last comment is the user's, is taken again first, as a round of its comments
//!   ([`Choice::Round`]): the loop's own group's first, then the node of the oldest thread. The
//!   round is started again in this checkout and marked in progress, and handed back with its
//!   threads and how its fix goes into the node's commit: a fixup naming each thread in a
//!   `Reef-Resolves` trailer, squashed in by `git rebase --autosquash` unless a remote branch
//!   holds the commit already. It is planned like a node, and its end is acted on like one.
//! - **A reply before the commit that resolves a thread.** A trailer resolves its thread but
//!   writes nothing in it, so the steps have Claude reply first in each thread the work answers,
//!   saying what changed and answering any question it asks. The reply leaves the last word
//!   Claude's, so it calls for no round, and the trailer resolves it as before.
//! - **Every node handed out with its open threads,** so a comment left while it is worked on is
//!   there each time it is handed out again.

use reef_api::loops::{holder, member_of};
use reef_api::work::on_worktree;
use reef_api::{EditLoop, Loop, LoopEdit, LoopEdited, LoopState, Pane, Revision, Thread, WorkMode};
use reef_model::next::entry_lines;
use reef_model::{Next, NodeName, PlanName, Status};
use std::collections::HashMap;
use std::io::Write;
use std::path::Path;

use crate::cli::{self, Pick, PlanPick};
use crate::client::Client;
use crate::comment::{ANSWER_OTHERWISE, CHECK_RESOLVED, REPLY_FIRST, trailer_of};
use crate::git::Checkout;
use crate::open::Open;
use crate::{comment, node, recall, start, work};

/// What a node's first step says of its tests, so each run reaches central reef
const TESTS: &str = "Run its tests with `reef test [ARGS]` where you would run `cargo test \
                     [ARGS]`, so central reef follows the run.";

/// What next_task does for a pane's loop, judged before anything is held
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Choice {
    /// The loop holds a node not done yet, which it hands out again
    Again(NodeName),
    /// The loop's own node is done, and these members of its group aren't, so it takes none
    Waiting(Vec<NodeName>),
    /// The loop is paused, and its node is done or it holds none, so it takes no new one
    Paused,
    /// Take the first of these done nodes that no other loop takes meanwhile again, for a round
    /// of the comments that want an answer of it, before any new node
    Round {
        /// The done nodes with a thread that wants an answer, the loop's own group's first,
        /// that no other loop holds
        candidates: Vec<NodeName>,
    },
    /// Take the first of the candidates that no other loop takes meanwhile
    Take {
        /// The ready work, in the order next gives it, that no other loop holds
        candidates: Vec<NodeName>,
        /// The ready work another loop holds, each with the pane that holds it
        elsewhere: Vec<(NodeName, Pane)>,
    },
}

/// Judges what next_task does for a pane's loop: hand out its node again, wait on its group,
/// take nothing, take a done node again for a round of its comments, or take the ready work no
/// other loop holds
///
/// # Arguments
///
/// * `feeding` - The pane's loop
/// * `held` - Where the node it holds stands, or `None` if it holds none or its plan lost it
/// * `waiting` - The members of its group that aren't finished
/// * `rounds` - The done nodes with a thread that wants an answer, in the order to take them
/// * `next` - The ready work over the loop's plans, the queue's first
/// * `loops` - Every loop of the project, the pane's included
///
/// # Examples
///
/// ```
/// use reef::task::{Choice, choose};
/// use reef_api::{Loop, LoopState, Pane};
/// use reef_model::{Next, Status};
///
/// let feeding = Loop {
///     pane: Pane::Claude { pid: 7 },
///     project: "reef".to_string(),
///     plan: Some("central".to_string()),
///     session: None,
///     node: Some("reef/central/C40".parse().unwrap()),
///     acted: None,
///     planned: None,
///     auto: Vec::new(),
///     state: LoopState::Running,
///     version: 2,
///     started_at: 1,
///     width: 1,
///     opens: true,
///     pid: None,
///     members: Vec::new(),
///     started_by: reef_api::Author::default(),
///     changed_by: reef_api::Author::default(),
///     aside: None,
/// };
/// let again = choose(&feeding, Some(Status::InProgress), &[], &[], &Next::default(), &[]);
/// assert_eq!(again, Choice::Again("reef/central/C40".parse().unwrap()));
/// ```
pub fn choose(
    feeding: &Loop,
    held: Option<Status>,
    waiting: &[NodeName],
    rounds: &[NodeName],
    next: &Next,
    loops: &[Loop],
) -> Choice {
    // the node it holds is the one it is on, while it is to do or under way
    if let (Some(node), Some(Status::Todo | Status::InProgress)) = (&feeding.node, held) {
        return Choice::Again(node.clone());
    }
    // its own done, the group it took is worked to its end before another is taken
    if feeding.node.is_some() && !waiting.is_empty() {
        return Choice::Waiting(waiting.to_vec());
    }
    // a paused loop stops once its node is done
    if feeding.state == LoopState::Paused {
        return Choice::Paused;
    }
    // the other loops, whose nodes this one never takes
    let others: Vec<Loop> = loops
        .iter()
        .filter(|other| other.pane != feeding.pane)
        .cloned()
        .collect();
    // a done node whose comments want an answer comes before any new node, unless another loop
    // holds it
    let again: Vec<NodeName> = rounds
        .iter()
        .filter(|node| feeding.covers(node) && holder(&others, node).is_none())
        .cloned()
        .collect();
    if !again.is_empty() {
        return Choice::Round { candidates: again };
    }
    let mut candidates = Vec::new();
    let mut elsewhere = Vec::new();
    // the queue's ready work in its order, each named in full, since a loop stops at the queue's
    // end rather than go on in plan order
    for ready in next.ready.iter().filter(|ready| ready.queued) {
        let Some(node) = ready_name(feeding, ready.plan.as_ref(), &ready.id) else {
            continue;
        };
        // only the loop's own project's or plan's work is its to take
        if !feeding.covers(&node) {
            continue;
        }
        match holder(&others, &node) {
            Some(by) => elsewhere.push((node, by.pane.clone())),
            None => candidates.push(node),
        }
    }
    Choice::Take {
        candidates,
        elsewhere,
    }
}

/// What the Stop hook makes of a turn's end for the loop of the pane it runs in
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ending {
    /// Nothing to act on: no loop, no node held, the node not done, or its end acted on already
    Nothing,
    /// This pane's node is done, and the rest of its group isn't, so nothing moves on yet
    Waiting {
        /// The pane's node, which is done
        done: NodeName,
        /// The group's nodes that aren't
        on: Vec<NodeName>,
        /// Whether the pane works a member, rather than the loop's own node
        member: bool,
    },
    /// The node is done and the loop is paused, so it stops there
    Paused(NodeName),
    /// The node is done and nothing else is ready to take
    Finished(NodeName),
    /// The node is done and this one is next
    Next {
        /// The node done
        done: NodeName,
        /// The node next_task takes next, as things stand
        next: NodeName,
        /// Whether it is taken again for a round of its comments, rather than for the first time
        round: bool,
    },
}

impl Ending {
    /// What the hook tells the user of it, if it acted
    ///
    /// # Arguments
    ///
    /// * `typed` - Whether reef types `/clear` and the next node's kickoff into the pane, else
    ///   the user does
    ///
    /// # Examples
    ///
    /// ```
    /// use reef::task::Ending;
    ///
    /// let paused = Ending::Paused("reef/central/C41".parse().unwrap());
    /// assert!(paused.message(false).unwrap().contains("the loop is paused"));
    /// assert_eq!(Ending::Nothing.message(true), None);
    /// ```
    pub fn message(&self, typed: bool) -> Option<String> {
        match self {
            Ending::Nothing => None,
            // a member's session has nothing more to do
            Ending::Waiting {
                done,
                on,
                member: true,
            } => Some(format!(
                "`{done}` is done. Its group waits on {}: the loop's pane moves on once they are \
                 all done, so this session can be closed",
                listed(on)
            )),
            Ending::Waiting { done, on, .. } => Some(format!(
                "`{done}` is done. Its group waits on {}: this pane moves on once they are all \
                 done",
                listed(on)
            )),
            Ending::Paused(done) => Some(format!(
                "`{done}` is done, and the loop is paused: `! reef start` moves on to the next \
                 node"
            )),
            // reef waits for a node to be queued in a multiplexer's pane
            Ending::Finished(done) if typed => Some(format!(
                "`{done}` is done, and nothing queued is ready to take: reef takes the next node \
                 queued once Claude is idle and the input box is empty"
            )),
            Ending::Finished(done) => Some(format!(
                "`{done}` is done, and nothing queued is ready to take: queue one, then say \
                 `next`"
            )),
            // reef clears the session itself in a multiplexer's pane
            Ending::Next { done, next, round } if typed => Some(format!(
                "{}: reef clears the context and asks for {} once Claude is idle and the input \
                 box is empty",
                coming(done, next, *round),
                if *round { "them" } else { "it" }
            )),
            Ending::Next { done, next, round } => Some(format!(
                "{}: `/clear`, then say `next`",
                coming(done, next, *round)
            )),
        }
    }

    /// What a runner's session is told once its node's end is acted on: what comes next, which
    /// the runner starts in a fresh session itself, or how its paused loop moves on
    ///
    /// # Examples
    ///
    /// ```
    /// use reef::task::Ending;
    ///
    /// let next = Ending::Next {
    ///     done: "reef/central/C45".parse().unwrap(),
    ///     next: "reef/central/C46".parse().unwrap(),
    ///     round: false,
    /// };
    /// assert!(next.run_message().unwrap().ends_with("reef's runner starts it in a fresh session"));
    /// ```
    pub fn run_message(&self) -> Option<String> {
        match self {
            // the runner reads the loop at the turn's end, and moves on itself
            Ending::Next { done, next, round } => Some(format!(
                "{}: reef's runner starts {} in a fresh session",
                coming(done, next, *round),
                if *round { "them" } else { "it" }
            )),
            Ending::Paused(done) => Some(format!(
                "`{done}` is done, and the loop is paused: starting it again in reef's app moves \
                 on to the next node"
            )),
            Ending::Finished(done) => Some(format!(
                "`{done}` is done, and nothing queued is ready to take, so the session ends here"
            )),
            // the rest say the same wherever the session runs
            other => other.message(false),
        }
    }

    /// The node that comes next, if one does, and whether it comes for a round of its comments
    pub fn next(&self) -> Option<(&NodeName, bool)> {
        match self {
            Ending::Next { next, round, .. } => Some((next, *round)),
            _ => None,
        }
    }
}

/// Says a node is done and what comes next: another node, or a round of a node's comments
///
/// # Arguments
///
/// * `done` - The node done
/// * `next` - The node next_task takes next
/// * `round` - Whether it is taken again for a round of its comments
fn coming(done: &NodeName, next: &NodeName, round: bool) -> String {
    match (round, done == next) {
        (false, _) => format!("`{done}` is done. `{next}` is next"),
        (true, true) => format!("`{done}` is done, and its open comments come next"),
        (true, false) => format!("`{done}` is done. `{next}`'s open comments come next"),
    }
}

/// What a pane's node being done is for its loop's group
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GroupEnd {
    /// The pane's node isn't done, or the group's end was acted on already
    NotYet,
    /// The pane's node is done, and these of its group aren't finished
    Waiting {
        /// The pane's node
        done: NodeName,
        /// The group's nodes not finished
        on: Vec<NodeName>,
    },
    /// The whole group is done, its end recorded as the loop's own node's
    Done(NodeName),
}

/// Judges what the end of a pane's node is for its loop's group: nothing yet, a wait on the rest
/// of the group, or the group's end
///
/// `stop_hook_active` is never read: it stays true across a whole chain of turns, so the node
/// whose end the loop acted on is the guard. A group's end is the loop's own node's, so it is
/// acted on once, whichever of its panes ends last.
///
/// # Arguments
///
/// * `feeding` - The loop
/// * `mine` - The node the pane works: the loop's own, or a member's
/// * `status` - Where a node of the group stands, or `None` if its plan has it no more
///
/// # Examples
///
/// ```
/// use reef::task::{GroupEnd, group_end};
/// use reef_api::{Loop, LoopState, Pane};
/// use reef_model::Status;
///
/// let node = "reef/central/C41".parse().unwrap();
/// let feeding = Loop {
///     pane: Pane::Claude { pid: 7 },
///     project: "reef".to_string(),
///     plan: None,
///     session: None,
///     node: Some(node),
///     acted: None,
///     planned: None,
///     auto: Vec::new(),
///     state: LoopState::Running,
///     version: 2,
///     started_at: 1,
///     width: 1,
///     opens: true,
///     pid: None,
///     members: Vec::new(),
///     started_by: reef_api::Author::default(),
///     changed_by: reef_api::Author::default(),
///     aside: None,
/// };
/// let own = feeding.node.clone().unwrap();
/// assert_eq!(group_end(&feeding, &own, |_| Some(Status::Done)), GroupEnd::Done(own.clone()));
/// assert_eq!(group_end(&feeding, &own, |_| Some(Status::InProgress)), GroupEnd::NotYet);
/// ```
pub fn group_end<F>(feeding: &Loop, mine: &NodeName, status: F) -> GroupEnd
where
    F: Fn(&NodeName) -> Option<Status>,
{
    // a group's end is acted on once, recorded as the loop's own node's
    let Some(own) = feeding.node.as_ref() else {
        return GroupEnd::NotYet;
    };
    if feeding.acted.as_ref() == Some(own) {
        return GroupEnd::NotYet;
    }
    // a node under way, blocked or gone leaves its session waiting on the user
    if status(mine) != Some(Status::Done) {
        return GroupEnd::NotYet;
    }
    // the rest of the group, whatever isn't finished of it
    let on: Vec<NodeName> = feeding
        .group()
        .filter(|node| *node != mine)
        .filter(|node| unfinished(status(node)))
        .cloned()
        .collect();
    match on.is_empty() {
        true => GroupEnd::Done(own.clone()),
        false => GroupEnd::Waiting {
            done: mine.clone(),
            on,
        },
    }
}

/// Whether a node of a group keeps it waiting: to do, under way or blocked, but not done, and not
/// gone from its plan, which would never finish
///
/// # Arguments
///
/// * `status` - Where it stands, or `None` if its plan has it no more
fn unfinished(status: Option<Status>) -> bool {
    matches!(
        status,
        Some(Status::Todo | Status::InProgress | Status::Blocked)
    )
}

/// Nodes as a list a person reads, each quoted
///
/// # Arguments
///
/// * `nodes` - The nodes
fn listed(nodes: &[NodeName]) -> String {
    let quoted: Vec<String> = nodes.iter().map(|node| format!("`{node}`")).collect();
    quoted.join(", ")
}

/// What comes after a node the loop holds is done: it stops if paused, else a round of the first
/// done node whose comments want an answer, else the queue's first ready node no other loop
/// holds, or nothing
///
/// # Arguments
///
/// * `feeding` - The pane's loop
/// * `done` - The node it holds, which is done
/// * `rounds` - The done nodes with a thread that wants an answer, in the order to take them
/// * `next` - The ready work over the loop's plans, the queue's first
/// * `loops` - Every loop of the project, the pane's included
pub fn after(
    feeding: &Loop,
    done: NodeName,
    rounds: &[NodeName],
    next: &Next,
    loops: &[Loop],
) -> Ending {
    // next_task's own choice, as it will make it for a group done
    match choose(feeding, Some(Status::Done), &[], rounds, next, loops) {
        Choice::Paused => Ending::Paused(done),
        Choice::Round { candidates } => match candidates.into_iter().next() {
            Some(next) => Ending::Next {
                done,
                next,
                round: true,
            },
            None => Ending::Finished(done),
        },
        Choice::Take { candidates, .. } => match candidates.into_iter().next() {
            Some(next) => Ending::Next {
                done,
                next,
                round: false,
            },
            None => Ending::Finished(done),
        },
        // a node done is handed out again only for a round, and a group done waits on nothing
        Choice::Again(_) | Choice::Waiting(_) => Ending::Nothing,
    }
}

/// What the Stop hook made of a turn's end: the ending, the loop it was judged for, and the
/// member the pane works if it isn't the loop's own pane
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ended {
    /// What comes of it
    pub ending: Ending,
    /// The loop of the pane, or the loop whose member it works, if either
    pub feeding: Option<Loop>,
    /// The member the pane works, if it works one
    pub member: Option<NodeName>,
}

impl Ended {
    /// A turn's end with nothing to act on, in a pane with no loop or member
    fn nothing() -> Ended {
        Ended {
            ending: Ending::Nothing,
            feeding: None,
            member: None,
        }
    }
}

/// Judges a turn's end for the loop of the pane the Stop hook runs in, or the loop whose member
/// it works, and records that it acted on its group's end before saying what comes next
///
/// # Arguments
///
/// * `client` - The service's client
/// * `pane` - The pane the session runs in
pub async fn ended(client: &Client, pane: &Pane) -> anyhow::Result<Ended> {
    let loops = client.loops().await?;
    // the pane's own loop and its node, else the loop whose member the pane works
    let (feeding, mine, member) = match loops.iter().find(|feeding| feeding.pane == *pane) {
        Some(feeding) => match &feeding.node {
            Some(node) => (feeding, node.clone(), None),
            None => return Ok(Ended::nothing()),
        },
        None => match member_of(&loops, pane) {
            Some((feeding, member)) => (feeding, member.node.clone(), Some(member.node.clone())),
            None => return Ok(Ended::nothing()),
        },
    };
    // what the end of the pane's node is for its loop's group
    let ending = act_on_end(client, feeding, &mine, member.is_some(), &loops).await?;
    Ok(Ended {
        ending,
        feeding: Some(feeding.clone()),
        member,
    })
}

/// The node the pane works, the loop's own or a member's, if it is done and its end is the
/// Stop hook's to act on still: its group's end not acted on yet
///
/// It reads what [`ended`] would act on without acting, so Stop can hold the turn open first,
/// while the session's background work runs (C155).
///
/// # Arguments
///
/// * `client` - The service's client
/// * `pane` - The pane the session runs in
pub async fn due(client: &Client, pane: &Pane) -> anyhow::Result<Option<NodeName>> {
    let loops = client.loops().await?;
    // the pane's own loop and its node, else the loop whose member the pane works
    let (feeding, mine) = match loops.iter().find(|feeding| feeding.pane == *pane) {
        Some(feeding) => match &feeding.node {
            Some(node) => (feeding, node.clone()),
            None => return Ok(None),
        },
        None => match member_of(&loops, pane) {
            Some((feeding, member)) => (feeding, member.node.clone()),
            None => return Ok(None),
        },
    };
    // a group whose end was acted on reads nothing more, as act_on_end reads it
    if feeding.node.is_some() && feeding.acted == feeding.node {
        return Ok(None);
    }
    // done, whether its group waits on the rest or ends with it
    let statuses = statuses(client, feeding.group()).await?;
    Ok(
        match group_end(feeding, &mine, |node| stood(&statuses, node)) {
            GroupEnd::NotYet => None,
            GroupEnd::Waiting { .. } | GroupEnd::Done(_) => Some(mine),
        },
    )
}

/// Acts once on the end of a node of a loop's group: nothing while the node isn't done or the
/// group's end was acted on already, a wait on the rest of the group, or the group's end,
/// recorded as the loop's own node's before what comes after it is said
///
/// The Stop hook asks it of the node its pane works, and `reef loop release` of the loop's own
/// node once a member is let go of, since no Stop may be left to find the group done.
///
/// # Arguments
///
/// * `client` - The service's client
/// * `feeding` - The loop, as it stands
/// * `mine` - The node whose end it is: the loop's own, or a member's
/// * `member` - Whether `mine` is a member's, worked in a pane of its own
/// * `loops` - Every loop the service keeps, whichever project they feed
pub async fn act_on_end(
    client: &Client,
    feeding: &Loop,
    mine: &NodeName,
    member: bool,
    loops: &[Loop],
) -> anyhow::Result<Ending> {
    // a group whose end was acted on reads nothing more
    if feeding.node.is_some() && feeding.acted == feeding.node {
        return Ok(Ending::Nothing);
    }
    // where each node of the group stands
    let statuses = statuses(client, feeding.group()).await?;
    let ending = match group_end(feeding, mine, |node| stood(&statuses, node)) {
        GroupEnd::NotYet => Ending::Nothing,
        GroupEnd::Waiting { done, on } => Ending::Waiting { done, on, member },
        GroupEnd::Done(done) => {
            // what comes after it, over the loops of its project
            let ending = upcoming(client, feeding, done.clone(), loops).await?;
            // recorded before it is told, and told only by the caller that recorded it
            match edited(client, &feeding.pane, LoopEdit::Acted { node: done }).await? {
                LoopEdited::Edited { .. } => ending,
                // another Stop acted on it first, or the loop was stopped meanwhile
                LoopEdited::ActedAlready { .. } | LoopEdited::NoLoop { .. } => Ending::Nothing,
                other => anyhow::bail!(
                    "the service answered {other:?} for the loop in {}",
                    feeding.pane
                ),
            }
        }
    };
    Ok(ending)
}

/// Where each of some nodes stands, each plan they are in read once
///
/// # Arguments
///
/// * `client` - The service's client
/// * `nodes` - The nodes
async fn statuses<'a, I>(
    client: &Client,
    nodes: I,
) -> anyhow::Result<HashMap<NodeName, Option<Status>>>
where
    I: IntoIterator<Item = &'a NodeName>,
{
    let mut listed: HashMap<PlanName, reef_api::Listing> = HashMap::new();
    let mut stood = HashMap::new();
    for node in nodes {
        // each plan listed once, however many of its nodes the group holds
        if !listed.contains_key(&node.plan) {
            let listing = client.list(&node.plan).await?;
            listed.insert(node.plan.clone(), listing);
        }
        let status = listed[&node.plan]
            .nodes
            .iter()
            .find(|stored| stored.spec.id == node.id)
            .map(|stored| stored.spec.status.unwrap_or_default());
        stood.insert(node.clone(), status);
    }
    Ok(stood)
}

/// Where a node stands among those read, `None` if it wasn't read or its plan lost it
///
/// # Arguments
///
/// * `statuses` - The statuses read
/// * `node` - The node
fn stood(statuses: &HashMap<NodeName, Option<Status>>, node: &NodeName) -> Option<Status> {
    statuses.get(node).copied().flatten()
}

/// What comes after a node a loop holds that is done, as next_task will take it: the pause, the
/// queue's first ready node no other loop of its project holds, or nothing
///
/// The SessionStart hook asks it of a clear between nodes, so it reads whether the node's end
/// was acted on no more than [`after`] does.
///
/// # Arguments
///
/// * `client` - The service's client
/// * `feeding` - The pane's loop
/// * `done` - The node it holds, which is done
/// * `loops` - Every loop the service keeps, whichever project they feed
pub async fn upcoming(
    client: &Client,
    feeding: &Loop,
    done: NodeName,
    loops: &[Loop],
) -> anyhow::Result<Ending> {
    // the ready work over the loop's plans, the queue's first, and the rounds before it
    let next = next_for(client, feeding).await?;
    let rounds = rounds_for(client, feeding).await?;
    // and the loops of its project, which hold what this one can't take
    let project: Vec<Loop> = loops
        .iter()
        .filter(|other| other.project == feeding.project)
        .cloned()
        .collect();
    Ok(after(feeding, done, &rounds, &next, &project))
}

/// What a loop holding no node would take first as things stand, as next_task chooses: a round
/// of a done node's comments, then the queue's first ready node no other loop holds, each with
/// whether it is a round; or `None` while nothing queued is ready
///
/// # Arguments
///
/// * `client` - The service's client
/// * `feeding` - The pane's loop, holding no node
/// * `loops` - Every loop the service keeps, whichever project they feed
pub async fn first(
    client: &Client,
    feeding: &Loop,
    loops: &[Loop],
) -> anyhow::Result<Option<(NodeName, bool)>> {
    // the queue's ready work over the loop's plans, the rounds before it, and its project's loops
    let next = next_for(client, feeding).await?;
    let rounds = rounds_for(client, feeding).await?;
    let project: Vec<Loop> = loops
        .iter()
        .filter(|other| other.project == feeding.project)
        .cloned()
        .collect();
    Ok(match choose(feeding, None, &[], &rounds, &next, &project) {
        Choice::Round { candidates } => candidates.into_iter().next().map(|node| (node, true)),
        Choice::Take { candidates, .. } => candidates.into_iter().next().map(|node| (node, false)),
        // a paused loop, or one with a node to carry on with, takes none first
        Choice::Again(_) | Choice::Waiting(_) | Choice::Paused => None,
    })
}

/// What a loop waiting on an empty queue finds once something is ready for it
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Found {
    /// The queue's first ready node, or a done node taken again for a round of its comments,
    /// held for the loop as the hold left it, which next_task hands out as taken, or as its
    /// round once it starts it again
    Held(Box<Loop>),
    /// A round, or the first of a group, for a loop wider than one, which next_task takes
    /// itself, since its last group's members are merged first and a group's are opened by it
    Ready(NodeName),
}

/// What a loop waiting on an empty queue would take now, as next_task chooses: the queue's first
/// ready node, or a done node whose comments want an answer, that no other loop holds, held for
/// it at once so no turn starts to find it gone and the kickoff names the session for it (C137);
/// or a round or a group left to next_task, for a loop wider than one; or `None` while nothing is
/// ready
///
/// A round held is told from a node by its status, done, and its end isn't acted on any more,
/// since the hold of a node whose end the loop acted on leaves that round's end to act on.
///
/// # Arguments
///
/// * `client` - The service's client
/// * `feeding` - The pane's loop, as the waiter read it
/// * `loops` - Every loop the service keeps, whichever project they feed
pub async fn waited(
    client: &Client,
    feeding: &Loop,
    loops: &[Loop],
) -> anyhow::Result<Option<Found>> {
    // where the node it holds stands, and its group's members not finished
    let statuses = statuses(client, feeding.group()).await?;
    let held = feeding
        .node
        .as_ref()
        .and_then(|node| stood(&statuses, node));
    let waiting: Vec<NodeName> = feeding
        .members
        .iter()
        .map(|member| member.node.clone())
        .filter(|node| unfinished(stood(&statuses, node)))
        .collect();
    // the queue's ready work over the loop's plans, the rounds before it, and the loops of its
    // project, which hold what this one can't take
    let next = next_for(client, feeding).await?;
    let rounds = rounds_for(client, feeding).await?;
    let project: Vec<Loop> = loops
        .iter()
        .filter(|other| other.project == feeding.project)
        .cloned()
        .collect();
    // a wider loop's last group's members are merged before a round lets go of them, and its
    // next group's are opened, both by next_task
    let alone = feeding.width <= 1 && feeding.members.is_empty();
    let candidates = match choose(feeding, held, &waiting, &rounds, &next, &project) {
        // a round, held alone for a loop one node wide, else next_task's to take, as a node it
        // carries on with is
        Choice::Round { candidates } if !alone => {
            return Ok(candidates.into_iter().next().map(Found::Ready));
        }
        Choice::Round { candidates } => candidates,
        Choice::Again(node) => return Ok(Some(Found::Ready(node))),
        // a paused loop, or a group still worked, takes nothing yet
        Choice::Paused | Choice::Waiting(_) => return Ok(None),
        // a group's members are opened by next_task, so a wider loop's group is left to it
        Choice::Take { candidates, .. } if feeding.width > 1 => {
            return Ok(candidates.into_iter().next().map(Found::Ready));
        }
        Choice::Take { candidates, .. } => candidates,
    };
    // the first no other loop takes meanwhile, held alone
    for node in candidates {
        let hold = LoopEdit::Hold {
            node: Some(node),
            members: Vec::new(),
        };
        match edited(client, &feeding.pane, hold).await? {
            LoopEdited::Edited { r#loop } => return Ok(Some(Found::Held(Box::new(r#loop)))),
            // another loop took it first, or it left its plan, so the next is tried
            LoopEdited::Held { .. }
            | LoopEdited::NotInPlan { .. }
            | LoopEdited::NotInLoop { .. } => {
                continue;
            }
            // a loop stopped meanwhile takes nothing, which the waiter's next look sees
            LoopEdited::NoLoop { .. } => return Ok(None),
            other => anyhow::bail!(
                "the service answered {other:?} for the loop in {}",
                feeding.pane
            ),
        }
    }
    Ok(None)
}

/// The loop a session's pane works for and the node of its group the session works: the loop's
/// own node in the loop's own pane, else the member the pane joined; or `None` for a pane that
/// works no node
///
/// # Arguments
///
/// * `loops` - Every loop the service keeps
/// * `pane` - The session's pane
///
/// # Examples
///
/// ```
/// use reef::task::working;
/// use reef_api::{Loop, LoopState, Member, Pane};
///
/// let own: reef_model::NodeName = "reef/central/C134".parse().unwrap();
/// let member: reef_model::NodeName = "reef/central/C136".parse().unwrap();
/// let feeding = Loop {
///     pane: Pane::Claude { pid: 7 },
///     project: "reef".to_string(),
///     plan: None,
///     session: None,
///     node: Some(own.clone()),
///     acted: None,
///     planned: Some(Vec::new()),
///     auto: Vec::new(),
///     state: LoopState::Running,
///     version: 3,
///     started_at: 1,
///     width: 2,
///     opens: true,
///     pid: None,
///     members: vec![Member { node: member.clone(), pane: Some(Pane::Claude { pid: 8 }) }],
///     started_by: reef_api::Author::default(),
///     changed_by: reef_api::Author::default(),
///     aside: None,
/// };
/// let loops = [feeding];
/// assert_eq!(working(&loops, &Pane::Claude { pid: 7 }).map(|(_, node)| node), Some(&own));
/// assert_eq!(working(&loops, &Pane::Claude { pid: 8 }).map(|(_, node)| node), Some(&member));
/// assert!(working(&loops, &Pane::Claude { pid: 9 }).is_none());
/// ```
pub fn working<'a>(loops: &'a [Loop], pane: &Pane) -> Option<(&'a Loop, &'a NodeName)> {
    // the pane's own loop works its own node, or none while it holds none
    if let Some(feeding) = loops.iter().find(|feeding| feeding.pane == *pane) {
        return feeding.node.as_ref().map(|node| (feeding, node));
    }
    // a pane with no loop of its own works the member it joined
    member_of(loops, pane).map(|(by, member)| (by, &member.node))
}

/// The node next_task would hand a pane's session now, and the mode it is worked in, if it would
/// hand out one the session is put in a mode for: one to plan whose plan isn't marked yet, or
/// one worked in auto mode
///
/// The node its loop is on, or a member's pane's member, is worked in the mode its hold recorded
/// ([`Loop::mode_of`]). A round or a queued node, not held yet, is worked in the mode the
/// client's user prefers for its plan, as the hold that takes it records it. Read only, so a
/// hook can ask it before next_task runs. Nothing is handed out from a service that keeps no plan
/// marks, nor while next_task would take nothing, wait on its group, or ask for its last group's
/// branches to be merged.
///
/// # Arguments
///
/// * `client` - The service's client
/// * `cwd` - The session's working directory, which picks the project
/// * `pane` - The session's pane
pub async fn to_work(
    client: &Client,
    cwd: &Path,
    pane: &Pane,
) -> anyhow::Result<Option<(NodeName, WorkMode)>> {
    // the project the session's directory picks, and the loops that feed it
    let project = cli::picked(client, cwd, &Pick::default()).await?;
    let loops = client.project_loops(&project.name).await?;
    let Some(feeding) = loops.iter().find(|feeding| feeding.pane == *pane) else {
        // a pane with no loop of its own works the member it joined, unless it is done
        let Some((by, member)) = member_of(&loops, pane) else {
            return Ok(None);
        };
        if status_of(client, &member.node).await? == Some(Status::Done) {
            return Ok(None);
        }
        return Ok(held_mode(by, &member.node));
    };
    // a service that keeps no plan marks holds nothing back
    if feeding.planned.is_none() {
        return Ok(None);
    }
    // where its group stands, and what it would take, as next_task chooses
    let statuses = statuses(client, feeding.group()).await?;
    let held = feeding
        .node
        .as_ref()
        .and_then(|node| stood(&statuses, node));
    let waiting: Vec<NodeName> = feeding
        .members
        .iter()
        .map(|member| member.node.clone())
        .filter(|node| unfinished(stood(&statuses, node)))
        .collect();
    let next = next_for(client, feeding).await?;
    let rounds = rounds_for(client, feeding).await?;
    let first = match choose(feeding, held, &waiting, &rounds, &next, &loops) {
        // the node it is on, in the mode it was held in, unless its plan went up already
        Choice::Again(node) => return Ok(held_mode(feeding, &node)),
        // nothing is taken while its group is worked, or while it is paused
        Choice::Waiting(_) | Choice::Paused => return Ok(None),
        // a round, else the queue's first ready node, each held afresh and so unplanned
        Choice::Round { candidates } | Choice::Take { candidates, .. } => {
            candidates.into_iter().next()
        }
    };
    let Some(first) = first else {
        return Ok(None);
    };
    // the last group's members are merged before anything is taken, the checkout read with no
    // wait on the service, so the hooks' and the runner's reads can move between threads
    let branches = member_branches(client, feeding).await?;
    let merged = match Checkout::open(cwd) {
        Ok(checkout) => unmerged_in(&checkout, branches)?.is_empty(),
        Err(_) => false,
    };
    if !merged {
        return Ok(None);
    }
    // in the mode the user prefers for its plan, as its hold will record it
    let mode = preferred_mode(client, &first.plan).await;
    Ok(Some((first, mode)))
}

/// A held node and the mode the session is put in for it, if it is put in one: auto mode for
/// one held in it, and plan mode for one whose plan isn't marked yet
///
/// # Arguments
///
/// * `by` - The loop that holds it
/// * `node` - The node
fn held_mode(by: &Loop, node: &NodeName) -> Option<(NodeName, WorkMode)> {
    match by.mode_of(node) {
        WorkMode::Auto => Some((node.clone(), WorkMode::Auto)),
        WorkMode::Plan => by.unplanned(node).then(|| (node.clone(), WorkMode::Plan)),
    }
}

/// The mode the client's user prefers a plan's nodes worked in, plan mode where the service
/// can't say, as one from before preferences can't
///
/// # Arguments
///
/// * `client` - The service's client
/// * `plan` - The plan
pub async fn preferred_mode(client: &Client, plan: &PlanName) -> WorkMode {
    // a service that doesn't answer leaves the node planned, as every node was before
    match client.preferences().await {
        Ok(preferences) => preferences.mode(plan),
        Err(_) => WorkMode::Plan,
    }
}

/// The node a pane's session works whose writes wait for its plan: one handed out, so in
/// progress, its end not acted on, and its plan not put up for approval yet; or `None` when
/// nothing waits
///
/// # Arguments
///
/// * `client` - The service's client
/// * `pane` - The session's pane
pub async fn unplanned(client: &Client, pane: &Pane) -> anyhow::Result<Option<NodeName>> {
    // the node the session works, if its pane works one
    let loops = client.loops().await?;
    let Some((by, node)) = working(&loops, pane) else {
        return Ok(None);
    };
    // a node whose end was acted on is behind the loop, and one marked was planned
    if by.acted.as_ref() == Some(node) || !by.unplanned(node) {
        return Ok(None);
    }
    // only a node handed out, and so begun, waits: one held but not taken yet doesn't
    let stored = client.node(&node.plan, &node.id).await?;
    let begun = stored.spec.status.unwrap_or_default() == Status::InProgress;
    Ok(begun.then(|| node.clone()))
}

/// Marks the plan for the node a pane's session works as put up for the user's approval,
/// returning the node, or `None` where the pane works none, the loop moved on meanwhile, or the
/// service keeps no plan marks
///
/// # Arguments
///
/// * `client` - The service's client
/// * `pane` - The session's pane
pub async fn mark_planned(client: &Client, pane: &Pane) -> anyhow::Result<Option<NodeName>> {
    // the node the session works, marked on the loop that holds it, a member's included
    let loops = client.loops().await?;
    let Some((by, node)) = working(&loops, pane) else {
        return Ok(None);
    };
    // a service that keeps no marks would refuse the edit
    if by.planned.is_none() {
        return Ok(None);
    }
    let planned = LoopEdit::Planned { node: node.clone() };
    match edited(client, &by.pane, planned).await? {
        LoopEdited::Edited { .. } => Ok(Some(node.clone())),
        // let go of, or stopped, meanwhile
        LoopEdited::NotHeld { .. } | LoopEdited::NoLoop { .. } => Ok(None),
        other => anyhow::bail!(
            "the service answered {other:?} marking `{node}`'s plan for the loop in {}",
            by.pane
        ),
    }
}

/// The plans a loop takes work from: its one plan, or every plan of its project
///
/// # Arguments
///
/// * `client` - The service's client
/// * `feeding` - The loop
pub(crate) async fn plans_of(client: &Client, feeding: &Loop) -> anyhow::Result<Vec<PlanName>> {
    match &feeding.plan {
        Some(plan) => Ok(vec![PlanName::new(
            feeding.project.as_str(),
            plan.as_str(),
        )?]),
        None => Ok(client
            .plans(&feeding.project)
            .await?
            .into_iter()
            .map(|info| info.name)
            .collect()),
    }
}

/// The done nodes of a loop's plans with a thread that wants an answer, in the order rounds
/// take them: the loop's own group's first, then by each node's oldest such thread
///
/// A group, a node gone from its plan, and one not done are left out: a group can't be started,
/// and a node to do or under way has its threads handed out with it.
///
/// # Arguments
///
/// * `client` - The service's client
/// * `feeding` - The loop
pub async fn rounds_for(client: &Client, feeding: &Loop) -> anyhow::Result<Vec<NodeName>> {
    // each node with a thread that wants an answer, and when its oldest such thread was started
    let mut wanting: Vec<(u64, NodeName)> = Vec::new();
    for plan in plans_of(client, feeding).await? {
        for thread in client.plan_threads(&plan).await? {
            if !thread.wants_answer() {
                continue;
            }
            let at = thread.comments.first().map_or(0, |comment| comment.at);
            match wanting.iter_mut().find(|(_, node)| *node == thread.node) {
                Some((oldest, _)) => *oldest = (*oldest).min(at),
                None => wanting.push((at, thread.node.clone())),
            }
        }
    }
    if wanting.is_empty() {
        return Ok(Vec::new());
    }
    // only nodes done, never a group, read once a plan
    let mut listed: HashMap<PlanName, reef_api::Listing> = HashMap::new();
    let mut done = Vec::new();
    for (at, node) in wanting {
        if !listed.contains_key(&node.plan) {
            let listing = client.list(&node.plan).await?;
            listed.insert(node.plan.clone(), listing);
        }
        let nodes = &listed[&node.plan].nodes;
        let finished = nodes
            .iter()
            .any(|stored| stored.spec.id == node.id && stored.spec.status == Some(Status::Done));
        let group = nodes
            .iter()
            .any(|stored| stored.spec.group.as_deref() == Some(node.id.as_str()));
        if finished && !group {
            done.push((at, node));
        }
    }
    // the loop's own group's first, in its order, then the oldest thread's
    let own: Vec<&NodeName> = feeding.group().collect();
    done.sort_by_key(|(at, node)| {
        let place = own.iter().position(|mine| *mine == node);
        (place.is_none(), place, *at)
    });
    Ok(done.into_iter().map(|(_, node)| node).collect())
}

/// The ready work a loop takes from: its one plan's, or every plan's of its project
///
/// # Arguments
///
/// * `client` - The service's client
/// * `feeding` - The loop
async fn next_for(client: &Client, feeding: &Loop) -> anyhow::Result<Next> {
    match &feeding.plan {
        Some(plan) => {
            let plan = PlanName::new(feeding.project.as_str(), plan.as_str())?;
            client.next(&plan).await
        }
        None => client.project_next(&feeding.project).await,
    }
}

/// A ready node's full name: its plan's as next names it, else the loop's one plan's
///
/// # Arguments
///
/// * `feeding` - The loop the report was read for
/// * `plan` - The plan next names the node in, if it names one
/// * `id` - The node's id
fn ready_name(feeding: &Loop, plan: Option<&PlanName>, id: &str) -> Option<NodeName> {
    // next names each node's plan when it reads a project's plans, as it does for a loop
    let plan = match plan {
        Some(plan) => plan.clone(),
        None => PlanName::new(feeding.project.as_str(), feeding.plan.as_deref()?).ok()?,
    };
    plan.node(id).ok()
}

/// Takes the next node for a pane's loop, or the next group for a loop wider than one, or hands
/// out the one it is on again, starts it in this checkout, and prints it whole; or hands a
/// member's session its member; or says why there is nothing to take
///
/// # Arguments
///
/// * `client` - The service's client
/// * `cwd` - The working directory, in a checkout of the project's repo
/// * `pane` - The pane the session runs in, if it could be found
/// * `pick` - The project named, if one was, else the working directory's
/// * `open` - Opens a member's pane beside the loop's, as [`crate::open::open`] does
/// * `out` - Where to print the node, or why there is none
pub async fn next_task<W, O>(
    client: &Client,
    cwd: &Path,
    pane: Option<&Pane>,
    pick: &Pick,
    mut open: O,
    out: &mut W,
) -> anyhow::Result<()>
where
    W: Write,
    O: FnMut(&Open) -> anyhow::Result<()>,
{
    // a session whose pane is unknown has no loop to take a node for
    let Some(pane) = pane else {
        anyhow::bail!(
            "reef can't tell which pane this session runs in: no zellij or tmux pane, and no \
             Claude Code process named. Start Claude Code in zellij or tmux, or start a node's \
             work here by hand with `reef take <ID> --here`"
        );
    };
    // the project, and the loop this pane keeps for it
    let project = cli::picked(client, cwd, pick).await?;
    let loops = client.project_loops(&project.name).await?;
    let Some(feeding) = loops.iter().find(|feeding| feeding.pane == *pane).cloned() else {
        // a pane with no loop of its own may work a group's member
        return member_task(client, cwd, pane, &project.name, &loops, out).await;
    };
    // the checkout must be the project's, before anything is held
    let named = Pick {
        project: Some(project.name.clone()),
    };
    let (checkout, _) = start::checkout_in(client, cwd, &named, "take").await?;
    // a checkout still on a branch its plan moved from is told where the plan went
    if let Some(note) = cli::moved_here(client, cwd, &project).await? {
        writeln!(out, "{note}\n")?;
    }
    // where each node of its group stands, then the ready work over the loop's plans
    let statuses = statuses(client, feeding.group()).await?;
    let held = feeding
        .node
        .as_ref()
        .and_then(|node| stood(&statuses, node));
    let waiting: Vec<NodeName> = feeding
        .members
        .iter()
        .map(|member| member.node.clone())
        .filter(|node| unfinished(stood(&statuses, node)))
        .collect();
    let next = next_for(client, &feeding).await?;
    let rounds = rounds_for(client, &feeding).await?;
    match choose(&feeding, held, &waiting, &rounds, &next, &loops) {
        Choice::Again(node) => {
            // the node it is on, started here if it never was
            let mut started = Vec::new();
            started_here(client, cwd, &node, &mut started).await?;
            let status = held.unwrap_or_default();
            // a round under way is handed out as its round again, since a clear may have lost it
            if let Some(round) = Round::of(client, &checkout, &node).await? {
                writeln!(
                    out,
                    "`{node}` is still this loop's, {}, for a round of its open comments: carry \
                     on with it. A call before it is done hands it out again.\n",
                    status.as_str()
                )?;
                let mode = feeding.mode_of(&node);
                let round = Some(&round);
                return hand_out(client, &node, &next, &[], &started, round, mode, out).await;
            }
            // a node held for the loop but not begun, as the waiter and `reef take` hold one, is
            // handed out as taken, in the mode it was held in, and one under way as carried on
            // with
            let mode = feeding.mode_of(&node);
            match status {
                Status::Todo => writeln!(
                    out,
                    "Took `{node}` for the loop in {}. {}\n",
                    pane.describe(),
                    take_up(mode)
                )?,
                _ => writeln!(
                    out,
                    "`{node}` is still this loop's, {}: carry on with it. A call before it is \
                     done hands it out again.\n",
                    status.as_str()
                )?,
            }
            hand_out(client, &node, &next, &[], &started, None, mode, out).await?;
            members_stand(&feeding, &statuses, checkout.root(), out)
        }
        Choice::Waiting(on) => {
            // its own done, the rest of its group is the members' sessions' to finish
            let own = feeding.node.clone().unwrap_or_else(|| on[0].clone());
            writeln!(
                out,
                "`{own}` is done, and its group waits on {}: the loop takes its next group once \
                 they are all done, and this pane is cleared then. Nothing is taken now.",
                listed(&on)
            )?;
            members_stand(&feeding, &statuses, checkout.root(), out)
        }
        Choice::Paused => {
            writeln!(
                out,
                "the loop in {} is paused, so it takes no new node: `! reef start` sets it \
                 running again",
                pane.describe()
            )?;
            Ok(())
        }
        Choice::Round { candidates } => {
            // the last group's members back in this checkout first, since a round lets go of
            // them, and its fix may go into a member's commit
            let unmerged = unmerged(client, &checkout, &feeding).await?;
            if !unmerged.is_empty() {
                return merge_first(&feeding, &checkout, &unmerged, out);
            }
            let taking = Taking {
                client,
                cwd,
                pane,
                feeding: &feeding,
                checkout: &checkout,
                next: &next,
                loops: &loops,
            };
            // a round taken is handed out, and else the ready work is taken as it would be
            let mut passed = Vec::new();
            if taking.round(candidates, &mut passed, out).await? {
                return Ok(());
            }
            out.write_all(&passed)?;
            let Choice::Take {
                candidates,
                elsewhere,
            } = choose(&feeding, held, &waiting, &[], &next, &loops)
            else {
                return Ok(());
            };
            taking.take(candidates, elsewhere, &mut open, out).await
        }
        Choice::Take {
            candidates,
            elsewhere,
        } => {
            // the last group's members back in this checkout before another group is taken
            let unmerged = unmerged(client, &checkout, &feeding).await?;
            if !unmerged.is_empty() {
                return merge_first(&feeding, &checkout, &unmerged, out);
            }
            let taking = Taking {
                client,
                cwd,
                pane,
                feeding: &feeding,
                checkout: &checkout,
                next: &next,
                loops: &loops,
            };
            taking.take(candidates, elsewhere, &mut open, out).await
        }
    }
}

/// What a take for a pane's loop works from
struct Taking<'a> {
    /// The service's client
    client: &'a Client,
    /// The working directory, in the loop's checkout
    cwd: &'a Path,
    /// The loop's pane
    pane: &'a Pane,
    /// The loop, as read
    feeding: &'a Loop,
    /// The loop's checkout, whose root members' sessions are opened from
    checkout: &'a Checkout,
    /// The ready work it takes from
    next: &'a Next,
    /// Every loop of the project
    loops: &'a [Loop],
}

impl Taking<'_> {
    /// Holds the first ready nodes no other loop holds, up to the loop's width, starts the first
    /// here and opens a pane for each member; or says why there is nothing to take
    ///
    /// # Arguments
    ///
    /// * `candidates` - The ready work no other loop holds, in next's order
    /// * `elsewhere` - The ready work another loop holds, each with its pane
    /// * `open` - Opens a member's pane beside the loop's
    /// * `out` - Where to print what came of it
    async fn take<W, O>(
        &self,
        mut candidates: Vec<NodeName>,
        mut elsewhere: Vec<(NodeName, Pane)>,
        open: &mut O,
        out: &mut W,
    ) -> anyhow::Result<()>
    where
        W: Write,
        O: FnMut(&Open) -> anyhow::Result<()>,
    {
        let width = usize::from(self.feeding.width.max(1));
        // the first of them, as many as fit, held as one, since another loop may take one
        while !candidates.is_empty() {
            let group: Vec<NodeName> = candidates.iter().take(width).cloned().collect();
            let hold = LoopEdit::Hold {
                node: Some(group[0].clone()),
                members: group[1..].to_vec(),
            };
            match edited(self.client, self.pane, hold).await? {
                LoopEdited::Edited { r#loop } => {
                    return self.took(&r#loop, &group[0], &elsewhere, open, out).await;
                }
                // another loop took one first, so it is passed over, saying whose it is
                LoopEdited::Held { node, by } => {
                    candidates.retain(|candidate| *candidate != node);
                    elsewhere.push((node, by.pane));
                }
                // gone from its plan meanwhile, or none of the loop's own
                LoopEdited::NotInPlan { node } | LoopEdited::NotInLoop { node, .. } => {
                    candidates.retain(|candidate| *candidate != node);
                }
                LoopEdited::NoLoop { .. } => anyhow::bail!(
                    "the loop in {} was stopped meanwhile, so nothing was taken",
                    self.pane.describe()
                ),
                other => {
                    anyhow::bail!(
                        "the service answered {other:?} for the loop in {}",
                        self.pane
                    )
                }
            }
        }
        // nothing to take: every node the other loops are on, and what everything waits on
        for other in self.loops.iter().filter(|other| other.pane != *self.pane) {
            for node in other.group() {
                if !elsewhere.iter().any(|(held, _)| held == node) {
                    elsewhere.push((node.clone(), other.pane.clone()));
                }
            }
        }
        writeln!(
            out,
            "Nothing queued is ready to take for the loop in {}, which takes only the user's \
             queue: the user queues a node with `reef queue add <ID>`, or from reef's app.\n",
            self.pane.describe()
        )?;
        held_elsewhere(&elsewhere, out)?;
        write!(out, "{}", self.next)?;
        Ok(())
    }

    /// Starts the node a hold just took here, opens its members' panes, and prints it whole with
    /// its group
    ///
    /// # Arguments
    ///
    /// * `held` - The loop as the hold left it
    /// * `node` - The loop's own node, just held
    /// * `elsewhere` - The ready work another loop holds, each with its pane
    /// * `open` - Opens a member's pane beside the loop's
    /// * `out` - Where to print it
    async fn took<W, O>(
        &self,
        held: &Loop,
        node: &NodeName,
        elsewhere: &[(NodeName, Pane)],
        open: &mut O,
        out: &mut W,
    ) -> anyhow::Result<()>
    where
        W: Write,
        O: FnMut(&Open) -> anyhow::Result<()>,
    {
        let started = claimed(self.client, self.cwd, self.pane, node).await?;
        // each member's session opened beside the loop's, where reef can
        let root = self.checkout.root();
        let opened = open_members(held, root, open);
        let beside = match held.members.len() {
            0 => String::new(),
            count => format!(
                ", with {count} more of its group beside it for sessions of their own. Work only \
                 `{node}` here"
            ),
        };
        // in the mode the hold recorded, as its holder prefers for its plan
        let mode = held.mode_of(node);
        writeln!(
            out,
            "Took `{node}` for the loop in {}{beside}. {}\n",
            self.pane.describe(),
            take_up(mode)
        )?;
        hand_out(
            self.client,
            node,
            self.next,
            elsewhere,
            &started,
            None,
            mode,
            out,
        )
        .await?;
        group_said(&opened, root, out)
    }

    /// Holds the first of the done nodes no other loop holds again, alone, starts it again here
    /// and marks it in progress, and hands it out for a round of its comments; or says why each
    /// couldn't be, and that none was taken
    ///
    /// # Arguments
    ///
    /// * `candidates` - The done nodes with a thread that wants an answer, in the order to take
    ///   them
    /// * `passed` - Where to say why a candidate wasn't taken, printed only if none is
    /// * `out` - Where to print the round taken
    async fn round<W: Write>(
        &self,
        candidates: Vec<NodeName>,
        passed: &mut Vec<u8>,
        out: &mut W,
    ) -> anyhow::Result<bool> {
        for node in candidates {
            // held alone, since a round is the loop's own session's to work
            let hold = LoopEdit::Hold {
                node: Some(node.clone()),
                members: Vec::new(),
            };
            let mode = match edited(self.client, self.pane, hold).await? {
                // in the mode the hold recorded, as its holder prefers for its plan
                LoopEdited::Edited { r#loop } => r#loop.mode_of(&node),
                // another loop took it first, or it went from its plan, so the next is tried
                LoopEdited::Held { .. }
                | LoopEdited::NotInPlan { .. }
                | LoopEdited::NotInLoop { .. } => continue,
                LoopEdited::NoLoop { .. } => anyhow::bail!(
                    "the loop in {} was stopped meanwhile, so nothing was taken",
                    self.pane.describe()
                ),
                other => {
                    anyhow::bail!(
                        "the service answered {other:?} for the loop in {}",
                        self.pane
                    )
                }
            };
            // started again here, or let go of again, saying why
            let mut started = Vec::new();
            if let Err(error) = restarted_here(self.client, self.cwd, &node, &mut started).await {
                release(self.client, self.pane).await?;
                writeln!(
                    passed,
                    "`{node}` has open comments, but couldn't be started again here for a round \
                     of them, so the loop let go of it: {error:#}\n"
                )?;
                continue;
            }
            let Some(round) = Round::of(self.client, self.checkout, &node).await? else {
                // its threads were answered meanwhile, so there is no round to work
                writeln!(passed, "`{node}`'s comments were answered meanwhile.\n")?;
                continue;
            };
            // planned as a node is, or worked in auto mode as its holder prefers
            let how = match mode {
                WorkMode::Plan => {
                    "Plan the round now as you would a node, in plan mode, entering it with \
                     EnterPlanMode unless this session is in it already: read its threads and the \
                     code they are on, ask what you need to, and exit plan mode for approval. Put \
                     the steps that finish it, below, in your plan, since approving it may clear \
                     this context."
                }
                WorkMode::Auto => {
                    "Work the round now in auto mode, as your preferences ask, with no plan to put \
                     up for approval: read its threads and the code they are on, ask what you need \
                     to, then fix them, finishing with the steps below."
                }
            };
            writeln!(
                out,
                "`{node}` is done, but {} of its comment threads {} an answer, so the loop in {} \
                 took it again before any new node, for a round of them, started again here. \
                 {how}\n",
                round.wanting.len(),
                if round.wanting.len() == 1 {
                    "wants"
                } else {
                    "want"
                },
                self.pane.describe()
            )?;
            hand_out(
                self.client,
                &node,
                self.next,
                &[],
                &started,
                Some(&round),
                mode,
                out,
            )
            .await?;
            return Ok(true);
        }
        Ok(false)
    }
}

/// The threads that want an answer of a node worked to its end before, and its revisions, or
/// `None` for a node no round is worked for: one with no such thread, or no sealed revision
///
/// next_task takes a done node again for a round of them, and a node under way with them is
/// handed out as its round.
///
/// # Arguments
///
/// * `client` - The service's client
/// * `node` - The node
pub async fn wanted(
    client: &Client,
    node: &NodeName,
) -> anyhow::Result<Option<(Vec<u32>, Vec<Revision>)>> {
    // the threads that want an answer of it
    let threads = client.node_threads(node).await?;
    let wanting: Vec<u32> = threads
        .iter()
        .filter(|thread| thread.wants_answer())
        .map(|thread| thread.number)
        .collect();
    if wanting.is_empty() {
        return Ok(None);
    }
    // a node with no sealed revision was never worked to its end, so it is no round
    let revisions = client.revisions(node).await?;
    if revisions.iter().all(|revision| revision.draft) {
        return Ok(None);
    }
    Ok(Some((wanting, revisions)))
}

/// A round of a node's comments: the threads that want an answer of it, and how its fix goes
/// into its commit
pub struct Round {
    /// The numbers of its threads that want an answer
    pub wanting: Vec<u32>,
    /// How its fix goes into its commit
    pub squash: Squash,
}

impl Round {
    /// The round a node is worked for, if it has a thread that wants an answer and a sealed
    /// revision, which a node worked before has
    ///
    /// # Arguments
    ///
    /// * `client` - The service's client
    /// * `checkout` - The checkout the round is worked in
    /// * `node` - The node
    async fn of(
        client: &Client,
        checkout: &Checkout,
        node: &NodeName,
    ) -> anyhow::Result<Option<Round>> {
        // the threads that want an answer of it, if it was worked to its end before
        let Some((wanting, revisions)) = wanted(client, node).await? else {
            return Ok(None);
        };
        let base = client
            .work_of(node)
            .await?
            .and_then(|record| record.start.base_branch);
        let squash = squash_target(checkout, &revisions, base.as_deref())?;
        Ok(Some(Round { wanting, squash }))
    }

    /// The steps that finish the round, as next_task prints them
    ///
    /// # Arguments
    ///
    /// * `node` - The round's node
    pub fn steps(&self, node: &NodeName) -> String {
        // the trailer naming every thread that wants an answer
        let trailer = trailer_of(&self.wanting);
        // the fix, a reply in each thread it answers, then the node done
        let mut steps = format!(
            "How to finish the round:\n\
             1. Fix what each thread asks. {ANSWER_OTHERWISE}\n\
             2. {REPLY_FIRST} Leave out of the trailer below any thread you didn't answer with \
             the fix.\n\
             3. Mark `{}` done, and its criteria, as the reef skill says.\n",
            node.id
        );
        match &self.squash {
            Squash::Into {
                commit,
                summary,
                root,
            } => {
                let onto = match root {
                    true => "--root".to_string(),
                    false => format!("{commit}~1"),
                };
                steps.push_str(&format!(
                    "4. Commit everything the round changed as a fixup of `{}`'s commit {} \
                     (\"{summary}\"), naming the threads it answers:\n\
                     \x20    git commit --fixup={commit} {trailer}\n\
                     \x20  {CHECK_RESOLVED}\n\
                     5. Squash it into that commit:\n\
                     \x20    GIT_SEQUENCE_EDITOR=true git rebase -i --autosquash --autostash \
                     --rebase-merges {onto}\n\
                     \x20  If the rebase stops for any reason, `git rebase --abort`, which leaves \
                     the fixup commit for a later squash, and say so.\n\
                     6. End the turn.\n",
                    node.id,
                    short(commit)
                ));
            }
            Squash::Pushed {
                commit,
                summary,
                remote,
            } => steps.push_str(&format!(
                "4. `{}`'s commit {} (\"{summary}\") is on `{remote}` already, so it isn't \
                 rewritten: commit everything the round changed as a fixup of it, naming the \
                 threads it answers, and leave it for a later `git rebase --autosquash`:\n\
                 \x20    git commit --fixup={commit} {trailer}\n\
                 \x20  {CHECK_RESOLVED}\n\
                 5. End the turn.\n",
                node.id,
                short(commit)
            )),
            Squash::Unknown(why) => steps.push_str(&format!(
                "4. {why}, so commit everything the round changed as a commit of its own, naming \
                 the threads it answers with `{trailer}`. {CHECK_RESOLVED}\n\
                 5. End the turn.\n"
            )),
        }
        steps
    }
}

/// How a round's fix goes into its node's commit
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Squash {
    /// The node's commit is in this checkout's history and on no remote, so the fix is squashed
    /// into it
    Into {
        /// The commit's id
        commit: String,
        /// Its message's first line
        summary: String,
        /// Whether it has no parent, so the rebase starts at the root
        root: bool,
    },
    /// The node's commit is on a remote branch, so the fix stays a fixup of its own, since a
    /// rewrite would need a force-push
    Pushed {
        /// The commit's id
        commit: String,
        /// Its message's first line
        summary: String,
        /// The remote branch that holds it
        remote: String,
    },
    /// No commit of the node's was found here, for this reason
    Unknown(String),
}

/// Finds the commit a round's fix goes into: the newest commit of the node's oldest revision
/// that read any, in HEAD's history apart from the base branch, by its id or, once rewritten, by
/// the change it is
///
/// # Arguments
///
/// * `checkout` - The checkout the round is worked in
/// * `revisions` - The node's revisions, oldest first
/// * `base` - The base branch the node's record names, if it names one
pub fn squash_target(
    checkout: &Checkout,
    revisions: &[Revision],
    base: Option<&str>,
) -> anyhow::Result<Squash> {
    // the commit the node's first work ended on
    let Some(first) = revisions
        .iter()
        .find(|revision| !revision.commits.is_empty())
    else {
        return Ok(Squash::Unknown(
            "reef read no commit of the node's in any of its revisions: they were captured \
             before reef read commits, or before it committed"
                .to_string(),
        ));
    };
    let Some(change) = first.commits.last() else {
        return Ok(Squash::Unknown(
            "its first revision read no commit".to_string(),
        ));
    };
    let Some(head) = checkout.head()? else {
        return Ok(Squash::Unknown("this checkout has no commit".to_string()));
    };
    // never anything the base branch holds, nor older than the node's work
    let mut hidden: Vec<String> = Vec::new();
    if let Some(branch) = base
        && let Some(tip) = checkout.commit(branch)?
        && let Some(meet) = checkout.merge_base(&head, &tip)?
    {
        hidden.push(meet);
    }
    hidden.extend(first.shas.merge_base.clone());
    let hidden: Vec<&str> = hidden.iter().map(String::as_str).collect();
    let Some(commit) = checkout.find_change(&head, &hidden, change)? else {
        return Ok(Squash::Unknown(format!(
            "the node's commit {} (\"{}\") isn't in this checkout's history apart from its base \
             branch",
            short(&change.commit),
            change.summary
        )));
    };
    // a commit a remote holds is never rewritten
    let summary = change.summary.clone();
    if let Some(remote) = checkout.on_remote(&commit)? {
        let remote = remote
            .strip_prefix("refs/remotes/")
            .unwrap_or(&remote)
            .to_string();
        return Ok(Squash::Pushed {
            commit,
            summary,
            remote,
        });
    }
    let root = checkout.is_root(&commit)?;
    Ok(Squash::Into {
        commit,
        summary,
        root,
    })
}

/// A commit's id cut to the length people read
///
/// # Arguments
///
/// * `commit` - The commit's full id
fn short(commit: &str) -> &str {
    commit.get(..10).unwrap_or(commit)
}

/// Lets go of everything a pane's loop holds
///
/// # Arguments
///
/// * `client` - The service's client
/// * `pane` - The pane whose loop to let go of its node
async fn release(client: &Client, pane: &Pane) -> anyhow::Result<()> {
    let hold = LoopEdit::Hold {
        node: None,
        members: Vec::new(),
    };
    edited(client, pane, hold).await?;
    Ok(())
}

/// Starts a done node again in this checkout for a round of its comments, as `reef take
/// --restart` does, sealing whatever draft its last start left, and marks it in progress
///
/// # Arguments
///
/// * `client` - The service's client
/// * `cwd` - The working directory, in the loop's checkout
/// * `node` - The node's full name
/// * `out` - Where to print what came of it
async fn restarted_here<W: Write>(
    client: &Client,
    cwd: &Path,
    node: &NodeName,
    out: &mut W,
) -> anyhow::Result<()> {
    // started again from here, or for the first time if it never was
    let restart = client.work_of(node).await?.is_some();
    let pick = PlanPick {
        project: Pick {
            project: Some(node.plan.project.clone()),
        },
        plan: Some(node.plan.plan.clone()),
    };
    start::start(client, cwd, &node.id, &pick, None, restart, out).await?;
    // and in progress again, so its end is the round's
    work::status(client, &node.plan, &node.id, Status::InProgress, out).await
}

/// How a member came to have a session, or how it can get one
#[derive(Debug, Clone, PartialEq, Eq)]
enum Opened {
    /// reef opened a pane for it beside the loop's
    Pane,
    /// reef couldn't open one, for this reason
    Failed(String),
    /// reef opens none: the loop doesn't, or its pane is no multiplexer's
    Waits,
}

/// Opens a pane beside the loop's for each member of the group it holds, where it opens them
///
/// # Arguments
///
/// * `held` - The loop, holding its group
/// * `root` - The loop's checkout, which each member's session starts from
/// * `open` - Opens a member's pane
fn open_members<O>(held: &Loop, root: &Path, open: &mut O) -> Vec<(NodeName, Opened)>
where
    O: FnMut(&Open) -> anyhow::Result<()>,
{
    // only a loop that opens them, in a pane reef can open one beside
    let opens = held.opens && held.pane.typed();
    held.members
        .iter()
        .map(|member| {
            if !opens {
                return (member.node.clone(), Opened::Waits);
            }
            let order = Open {
                beside: held.pane.clone(),
                root: root.to_path_buf(),
                id: member.node.id.clone(),
            };
            let opened = match open(&order) {
                Ok(()) => Opened::Pane,
                Err(error) => Opened::Failed(format!("{error:#}")),
            };
            (member.node.clone(), opened)
        })
        .collect()
}

/// Prints a group just taken: each member, and how it got a session or can get one
///
/// # Arguments
///
/// * `opened` - Each member, and what came of opening its pane
/// * `root` - The loop's checkout
/// * `out` - Where to print it
fn group_said<W: Write>(
    opened: &[(NodeName, Opened)],
    root: &Path,
    out: &mut W,
) -> anyhow::Result<()> {
    if opened.is_empty() {
        return Ok(());
    }
    writeln!(out, "\nIts group ({} beside it):", opened.len())?;
    for (node, how) in opened {
        let said = match how {
            Opened::Pane => format!(
                "a pane of its own was opened, running `claude -w {}`",
                node.id
            ),
            Opened::Failed(why) => {
                format!("reef couldn't open its pane ({why}): {}", ways(node, root))
            }
            Opened::Waits => ways(node, root),
        };
        writeln!(out, "  {node}  {said}")?;
    }
    Ok(())
}

/// The ways a member waiting for a session gets one
///
/// # Arguments
///
/// * `node` - The member's node
/// * `root` - The loop's checkout
fn ways(node: &NodeName, root: &Path) -> String {
    format!(
        "waits for a session of its own: `claude -w {id}` run from {}, or `! reef join {id}` in \
         a Claude session already open",
        root.display(),
        id = node.id
    )
}

/// Prints where each member of a loop's group stands, if it has any
///
/// # Arguments
///
/// * `feeding` - The loop
/// * `statuses` - Where each node of its group stands
/// * `root` - The loop's checkout
/// * `out` - Where to print it
fn members_stand<W: Write>(
    feeding: &Loop,
    statuses: &HashMap<NodeName, Option<Status>>,
    root: &Path,
    out: &mut W,
) -> anyhow::Result<()> {
    if feeding.members.is_empty() {
        return Ok(());
    }
    writeln!(out, "\nIts group ({} beside it):", feeding.members.len())?;
    for member in &feeding.members {
        let status = stood(statuses, &member.node).map_or("gone from its plan", Status::as_str);
        let session = match &member.pane {
            Some(pane) => format!("worked in {}", pane.describe()),
            None => ways(&member.node, root),
        };
        writeln!(out, "  {}  {status}, {session}", member.node)?;
    }
    Ok(())
}

/// The members of a loop's last group whose branches aren't in its checkout's HEAD, each with its
/// branch
///
/// A member never started, or started with no branch, has nothing to merge, and a branch gone,
/// as a squash and a delete leave it, is merged.
///
/// # Arguments
///
/// * `client` - The service's client
/// * `checkout` - The loop's checkout
/// * `feeding` - The loop, holding its last group
async fn unmerged(
    client: &Client,
    checkout: &Checkout,
    feeding: &Loop,
) -> anyhow::Result<Vec<(NodeName, String)>> {
    // the branch each member was started on, then those its checkout's HEAD doesn't hold
    let branches = member_branches(client, feeding).await?;
    unmerged_in(checkout, branches)
}

/// The branch each member of a loop's last group was started on, as its work record says: none
/// for one never started, or started with no branch
///
/// # Arguments
///
/// * `client` - The service's client
/// * `feeding` - The loop, holding its last group
async fn member_branches(
    client: &Client,
    feeding: &Loop,
) -> anyhow::Result<Vec<(NodeName, String)>> {
    let mut branches = Vec::new();
    for member in &feeding.members {
        // the branch it was started on, as its record says
        let Some(record) = client.work_of(&member.node).await? else {
            continue;
        };
        if let Some(branch) = record.start.branch {
            branches.push((member.node.clone(), branch));
        }
    }
    Ok(branches)
}

/// The members' branches a checkout's HEAD doesn't hold, read without the service, so no read
/// of the checkout waits on one
///
/// # Arguments
///
/// * `checkout` - The loop's checkout
/// * `branches` - Each member and the branch it was started on
fn unmerged_in(
    checkout: &Checkout,
    branches: Vec<(NodeName, String)>,
) -> anyhow::Result<Vec<(NodeName, String)>> {
    // a checkout with no commit has nothing merged into it, and nothing to take a group from
    let Some(head) = checkout.head()? else {
        return Ok(Vec::new());
    };
    let mut unmerged = Vec::new();
    for (node, branch) in branches {
        // a branch gone, as a squash and a delete leave it, is merged
        let Some(tip) = checkout.commit(&format!("refs/heads/{branch}"))? else {
            continue;
        };
        if !checkout.is_ancestor(&tip, &head)? {
            unmerged.push((node, branch));
        }
    }
    Ok(unmerged)
}

/// Says a loop's last group must be merged before the next is taken, and how
///
/// # Arguments
///
/// * `feeding` - The loop
/// * `checkout` - Its checkout
/// * `unmerged` - Each member whose branch isn't in its HEAD, with that branch
/// * `out` - Where to say it
fn merge_first<W: Write>(
    feeding: &Loop,
    checkout: &Checkout,
    unmerged: &[(NodeName, String)],
    out: &mut W,
) -> anyhow::Result<()> {
    // the branch it merges into, or the checkout's HEAD where none is checked out
    let into = match checkout.branch()? {
        Some(branch) => format!("`{branch}`"),
        None => "this checkout's HEAD".to_string(),
    };
    let own = feeding
        .node
        .as_ref()
        .map_or_else(|| "The loop's".to_string(), |node| format!("`{node}`'s"));
    writeln!(
        out,
        "{own} group is done, but {} of its members' branches aren't in {into} yet, so no new \
         group is taken. Merge each into this checkout, resolving any conflict as the repo's own \
         instructions say, then call next_task again:\n",
        unmerged.len()
    )?;
    for (node, branch) in unmerged {
        writeln!(out, "  git merge {branch}    # {node}")?;
    }
    Ok(())
}

/// Hands a session in a pane with no loop of its own the member it works: the one its pane
/// joined, else the one its checkout's worktree is on that no pane joined, joined from here
///
/// # Arguments
///
/// * `client` - The service's client
/// * `cwd` - The working directory
/// * `pane` - The session's pane
/// * `project` - The project's name
/// * `loops` - Every loop of the project
/// * `out` - Where to print the node, or why there is none
async fn member_task<W: Write>(
    client: &Client,
    cwd: &Path,
    pane: &Pane,
    project: &str,
    loops: &[Loop],
    out: &mut W,
) -> anyhow::Result<()> {
    // the member this pane joined, else one this worktree is on, joined now
    let (by, node) = match member_of(loops, pane) {
        Some((by, member)) => (by.clone(), member.node.clone()),
        None => match unjoined_here(client, cwd, project, loops).await? {
            Some(node) => (joined_here(client, pane, &node).await?, node),
            None => anyhow::bail!(
                "no loop runs in {} for `{project}`: `! reef start` starts one there, typed into \
                 the session's own prompt, or `! reef join` works a member of another loop's \
                 group here",
                pane.describe()
            ),
        },
    };
    // started in its own worktree already, never in whatever checkout this is
    let Some(record) = client.work_of(&node).await? else {
        anyhow::bail!(
            "`{node}` hasn't been started: `claude -w {id}` run from the loop's checkout, or `! \
             reef join {id}` here, starts it in a worktree of its own",
            id = node.id
        );
    };
    let mut said = Vec::new();
    match status_of(client, &node).await? {
        // a member done has nothing more for its session
        Some(Status::Done) => {
            writeln!(
                out,
                "`{node}`, this session's member of the loop in {}'s group, is done: this \
                 session can be closed. The loop takes its next group once the whole group is \
                 done.",
                by.pane.describe()
            )?;
            return Ok(());
        }
        Some(Status::Todo) => {
            work::status(client, &node.plan, &node.id, Status::InProgress, &mut said).await?;
        }
        _ => {}
    }
    // in the mode its group's hold recorded for it
    let mode = by.mode_of(&node);
    writeln!(
        out,
        "`{node}` is this session's, a member of the loop in {}'s group, started in {} on `{}`. \
         Work it there and nothing else. {} Commit its work on that branch: the loop merges it \
         once the group is done.\n",
        by.pane.describe(),
        record.start.worktree.display(),
        record.start.branch.as_deref().unwrap_or("its own branch"),
        take_up(mode)
    )?;
    hand_out(client, &node, &Next::default(), &[], &said, None, mode, out).await
}

/// The member a checkout's worktree is on, if it is one no pane joined
///
/// # Arguments
///
/// * `client` - The service's client
/// * `cwd` - The working directory
/// * `project` - The project's name
/// * `loops` - Every loop of the project
async fn unjoined_here(
    client: &Client,
    cwd: &Path,
    project: &str,
    loops: &[Loop],
) -> anyhow::Result<Option<NodeName>> {
    // a directory outside git is no member's worktree
    let Ok(checkout) = Checkout::open(cwd) else {
        return Ok(None);
    };
    let records = client.work(project).await?;
    let Some(record) = on_worktree(&records, checkout.root()) else {
        return Ok(None);
    };
    // a member of some loop's group, that no session has joined
    let unjoined = loops
        .iter()
        .find_map(|feeding| feeding.member(&record.node))
        .is_some_and(|member| member.pane.is_none());
    Ok(unjoined.then(|| record.node.clone()))
}

/// Joins a pane to a member, returning the loop whose member it is
///
/// # Arguments
///
/// * `client` - The service's client
/// * `pane` - The pane
/// * `node` - The member's node
async fn joined_here(client: &Client, pane: &Pane, node: &NodeName) -> anyhow::Result<Loop> {
    match edited(client, pane, LoopEdit::Join { node: node.clone() }).await? {
        LoopEdited::Joined { r#loop } => Ok(r#loop),
        LoopEdited::Held { .. } => {
            anyhow::bail!("`{node}` has a session already, in another pane: work it there")
        }
        other => anyhow::bail!("the service answered {other:?} for {pane} joining `{node}`"),
    }
}

/// Where a node stands, or `None` if its plan has it no more
///
/// # Arguments
///
/// * `client` - The service's client
/// * `node` - The node's full name
pub(crate) async fn status_of(client: &Client, node: &NodeName) -> anyhow::Result<Option<Status>> {
    // the plan as it stands, the node's status unset meaning to do
    let listing = client.list(&node.plan).await?;
    Ok(listing
        .nodes
        .iter()
        .find(|stored| stored.spec.id == node.id)
        .map(|stored| stored.spec.status.unwrap_or_default()))
}

/// Starts a node just held, letting go of it if it can't be, and returns what the start printed
///
/// # Arguments
///
/// * `client` - The service's client
/// * `cwd` - The working directory, in the node's checkout
/// * `pane` - The pane whose loop holds it
/// * `node` - The node held
async fn claimed(
    client: &Client,
    cwd: &Path,
    pane: &Pane,
    node: &NodeName,
) -> anyhow::Result<Vec<u8>> {
    let mut started = Vec::new();
    let Err(error) = started_here(client, cwd, node, &mut started).await else {
        return Ok(started);
    };
    // a node that can't be started is let go of, so the loop isn't stuck on it
    let release = edited(
        client,
        pane,
        LoopEdit::Hold {
            node: None,
            members: Vec::new(),
        },
    )
    .await;
    match release {
        Ok(_) => Err(error.context(format!(
            "`{node}` couldn't be started here, so the loop let go of it"
        ))),
        Err(release) => Err(error.context(format!(
            "`{node}` couldn't be started here, and letting go of it failed too: {release:#}"
        ))),
    }
}

/// Starts a node in this checkout as `reef take --here` does, unless it was started already, and
/// marks it in progress
///
/// # Arguments
///
/// * `client` - The service's client
/// * `cwd` - The working directory, in the node's checkout
/// * `node` - The node's full name
/// * `out` - Where to print what came of it
async fn started_here<W: Write>(
    client: &Client,
    cwd: &Path,
    node: &NodeName,
    out: &mut W,
) -> anyhow::Result<()> {
    // a node started already keeps its record, wherever it was started
    if let Some(record) = client.work_of(node).await? {
        if status_of(client, node).await? == Some(Status::Todo) {
            work::status(client, &node.plan, &node.id, Status::InProgress, out).await?;
        }
        writeln!(
            out,
            "`{}` was started already, {}",
            node.id,
            start::where_started(&record)
        )?;
        return Ok(());
    }
    // else started here, pinned and recorded, and marked in progress
    let pick = PlanPick {
        project: Pick {
            project: Some(node.plan.project.clone()),
        },
        plan: Some(node.plan.plan.clone()),
    };
    start::start(client, cwd, &node.id, &pick, None, false, out).await
}

/// How Claude is told to take a node handed out up: plan it in plan mode, or work it in auto
/// mode, as its holder prefers
///
/// # Arguments
///
/// * `mode` - The mode it is worked in
///
/// # Examples
///
/// ```
/// use reef_api::WorkMode;
///
/// assert!(reef::task::take_up(WorkMode::Plan).starts_with("Plan it now in plan mode"));
/// assert!(reef::task::take_up(WorkMode::Auto).starts_with("Work it now in auto mode"));
/// ```
pub fn take_up(mode: WorkMode) -> &'static str {
    match mode {
        WorkMode::Plan => {
            "Plan it now in plan mode, entering it with EnterPlanMode unless this session is in it \
             already: read its docs and needs, ask what you need to, and exit plan mode for \
             approval. End your plan with the steps that finish it, below, since approving it may \
             clear this context."
        }
        WorkMode::Auto => {
            "Work it now in auto mode, as your preferences ask, with no plan to put up for \
             approval: read its docs and needs, ask what you need to, then do it, finishing with \
             the steps below."
        }
    }
}

/// Prints a node handed out: the node as a node file, its open comment threads, the steps that
/// finish it, or its round if it is taken for one, then the queue's entries passed over, the
/// ready work another loop holds, and what its start printed
///
/// # Arguments
///
/// * `client` - The service's client
/// * `node` - The node handed out
/// * `next` - The report it was chosen from
/// * `elsewhere` - The ready work another loop holds, each with its pane
/// * `started` - What starting it printed
/// * `round` - The round of its comments it is taken for, if it is
/// * `mode` - The mode it is worked in
/// * `out` - Where to print it all
#[allow(clippy::too_many_arguments)]
async fn hand_out<W: Write>(
    client: &Client,
    node: &NodeName,
    next: &Next,
    elsewhere: &[(NodeName, Pane)],
    started: &[u8],
    round: Option<&Round>,
    mode: WorkMode,
    out: &mut W,
) -> anyhow::Result<()> {
    // the node whole, as `reef node get --md` prints it
    let stored = client.node(&node.plan, &node.id).await?;
    out.write_all(node::printed_markdown(&stored).as_bytes())?;
    // its open threads, each whole
    let mut threads = client.node_threads(node).await?;
    threads.retain(Thread::is_open);
    if !threads.is_empty() {
        writeln!(out, "\nIts open comment threads ({}):\n", threads.len())?;
        comment::show_threads(&threads, out)?;
    }
    // the notes that bear on it, then those its title and why find (C175), a failed read said
    // rather than failing a node started already
    match recall::for_node(client, node, &stored).await {
        Ok(noted) if noted.is_empty() => (),
        Ok(noted) => write!(out, "\n{noted}")?,
        Err(error) => writeln!(out, "\nIts notes couldn't be read: {error:#}")?,
    }
    // and how it is finished, its threads that want an answer among it, or a round of them
    writeln!(out)?;
    match round {
        Some(round) => write!(out, "{}", round.steps(node))?,
        None => {
            let wanting: Vec<u32> = threads
                .iter()
                .filter(|thread| thread.wants_answer())
                .map(|thread| thread.number)
                .collect();
            write!(out, "{}", finish_steps(node, &wanting, mode))?
        }
    }
    // the queue's entries passed over, each with why
    if !next.skipped.is_empty() {
        writeln!(out, "\nSkipped in the queue ({}):", next.skipped.len())?;
        for entry in &next.skipped {
            writeln!(out, "  {}  {}", entry.node, entry.kind.listed(&entry.title))?;
            for why in entry_lines(&entry.state) {
                writeln!(out, "      {why}")?;
            }
        }
    }
    if !elsewhere.is_empty() {
        writeln!(out)?;
        held_elsewhere(elsewhere, out)?;
    }
    // then what its start said
    if !started.is_empty() {
        writeln!(out)?;
        out.write_all(started)?;
    }
    Ok(())
}

/// Where what a node taught goes besides a note, as its finishing step says (C175)
const KEEP_LEARNED: &str = "Keep what holds only on this machine in Claude's memory, and work \
                            found as a node, as the reef skill says.";

/// The finishing step's ask for what a node taught, put as a note that the next session it
/// bears on is handed (C175)
///
/// # Arguments
///
/// * `id` - The node's id
///
/// # Examples
///
/// ```
/// let asked = reef::task::learned("C44");
/// assert!(asked.starts_with("Put what `C44` taught"));
/// assert!(asked.contains("`promote: true`"));
/// ```
pub fn learned(id: &str) -> String {
    format!(
        "Put what `{id}` taught that a later session would want, if anything, as a note with \
         reef's note tool: a gotcha, recipe or finding, linking `node:{id}` and the pages and \
         paths it bears on, with `promote: true` if it holds beyond this plan."
    )
}

/// The step that brings the sections tied to the code a node changed in step with it, which
/// `reef link changed` lists, before the node is marked done (C189)
///
/// # Arguments
///
/// * `id` - The node's id
///
/// # Examples
///
/// ```
/// let step = reef::task::tied("C44");
/// assert!(step.starts_with("Update or confirm each section tied to code `C44` changed"));
/// assert!(step.contains("`reef link changed`"));
/// ```
pub fn tied(id: &str) -> String {
    format!(
        "Update or confirm each section tied to code `{id}` changed: `reef link changed` lists \
         each note, page section and repo doc section whose tie watches an item its diff \
         changed, and that wasn't edited or confirmed since. Edit each that no longer holds, and \
         confirm each that does with the command it names."
    )
}

/// The step that ties the code a node's own new text names, which `reef link suggest` offers,
/// after what it taught is put and before the commit (C190)
///
/// # Arguments
///
/// * `id` - The node's id
///
/// # Examples
///
/// ```
/// let step = reef::task::suggested("C44");
/// assert!(step.starts_with("Tie the code `C44`'s new text names"));
/// assert!(step.contains("`reef link suggest`"));
/// ```
pub fn suggested(id: &str) -> String {
    format!(
        "Tie the code `{id}`'s new text names: `reef link suggest` offers a tie for each name in \
         backticks in its notes and changed sections that resolves to one item, or to several \
         of which it changed one. Accept each whose section describes the item with the command \
         it names, and leave the rest."
    )
}

/// The steps that finish a node taken for the first time, or handed out again mid-node, as
/// next_task prints them
///
/// Approving a plan may clear the context, leaving the plan alone, so the plan carries them.
/// A seal takes only what is tracked, so the commit is among them. A thread left on the node
/// that wants an answer is answered among them: a reply in each one the work answers, then the
/// commit's trailer naming it. A node worked in auto mode has no plan, so its first step is the
/// node's own work. Either way, that step runs the tests through `reef test`, so central reef
/// follows them even where a plan left that out (C106). The sections tied to the code it
/// changed are edited or confirmed before it is marked done (C189). Before the commit, what the
/// node taught is put as a note, so the next session it bears on is handed it (C175), then the
/// code its new text names is tied (C190).
///
/// # Arguments
///
/// * `node` - The node handed out
/// * `wanting` - The numbers of its threads that want an answer
/// * `mode` - The mode it is worked in
///
/// # Examples
///
/// ```
/// use reef_api::WorkMode;
///
/// let node = "reef/central/C44".parse().unwrap();
/// let steps = reef::task::finish_steps(&node, &[], WorkMode::Plan);
/// assert!(steps.starts_with("How to finish it:\n1. Do what the approved plan says"));
/// assert!(steps.contains("Run its tests with `reef test [ARGS]`"));
/// // the sections tied to the code it changed are seen to before it is done
/// assert!(steps.contains("2. Update or confirm each section tied to code `C44` changed"));
/// // what it taught is put as a note, and the code its new text names tied, before the commit
/// assert!(steps.contains("4. Put what `C44` taught"));
/// assert!(steps.contains("5. Tie the code `C44`'s new text names"));
/// assert!(steps.contains("6. Commit everything it changed"));
/// // a thread that wants an answer gets a reply, then the commit's trailer
/// let steps = reef::task::finish_steps(&node, &[7], WorkMode::Plan);
/// assert!(steps.contains("2. Answer its open comment thread #7."));
/// assert!(steps.contains("7. Commit everything it changed"));
/// assert!(steps.contains("--trailer 'Reef-Resolves: 7'"));
/// // and a node worked in auto mode has no plan to follow
/// let steps = reef::task::finish_steps(&node, &[], WorkMode::Auto);
/// assert!(steps.starts_with("How to finish it:\n1. Do what `C44` asks."));
/// ```
pub fn finish_steps(node: &NodeName, wanting: &[u32], mode: WorkMode) -> String {
    let id = &node.id;
    // the plan's work, or the node's own in auto mode, then a reply in each thread it answers
    let work = match mode {
        WorkMode::Plan => "Do what the approved plan says.".to_string(),
        WorkMode::Auto => format!("Do what `{id}` asks."),
    };
    // its tests run through `reef test`, so central reef follows each run
    let first = format!("{work} {TESTS}");
    let mut steps = vec![first];
    if !wanting.is_empty() {
        let named: Vec<String> = wanting.iter().map(|number| format!("#{number}")).collect();
        let noun = if wanting.len() == 1 {
            "thread"
        } else {
            "threads"
        };
        steps.push(format!(
            "Answer its open comment {noun} {}. {REPLY_FIRST} {ANSWER_OTHERWISE}",
            named.join(", ")
        ));
    }
    // the sections tied to the code it changed, edited or confirmed (C189)
    steps.push(tied(id));
    steps.push(format!(
        "Set each of `{id}`'s acceptance criteria met or unmet with reef's accept tool, naming \
         the test that checks it, and mark `{id}` done with the status tool, as the reef skill \
         says."
    ));
    // what it taught, put where the next session it bears on is handed it (C175)
    steps.push(format!("{} {KEEP_LEARNED}", learned(id)));
    // the code its new text names, tied where its sections describe it (C190)
    steps.push(suggested(id));
    // the commit, naming the threads it answers
    let naming = match wanting.is_empty() {
        true => String::new(),
        false => format!(
            ", naming the threads it answers with `{}` and leaving out any it doesn't. \
             {CHECK_RESOLVED}",
            trailer_of(wanting)
        ),
    };
    steps.push(format!(
        "Commit everything it changed, with whatever the repo's own instructions put in the same \
         change{naming}{} A seal takes only what is tracked, so a file left untracked is in none \
         of `{id}`'s revisions.",
        if naming.is_empty() { "." } else { "" }
    ));
    steps.push("End the turn.".to_string());
    // numbered from 1
    let mut text = "How to finish it:\n".to_string();
    for (index, step) in steps.iter().enumerate() {
        text.push_str(&format!("{}. {step}\n", index + 1));
    }
    text
}

/// Prints the ready work another loop holds, each with the pane holding it, if there is any
///
/// # Arguments
///
/// * `elsewhere` - The ready work another loop holds, each with its pane
/// * `out` - Where to print it
fn held_elsewhere<W: Write>(elsewhere: &[(NodeName, Pane)], out: &mut W) -> anyhow::Result<()> {
    if elsewhere.is_empty() {
        return Ok(());
    }
    writeln!(out, "Held by other loops ({}):", elsewhere.len())?;
    for (node, pane) in elsewhere {
        writeln!(out, "  {node}  by the loop in {}", pane.describe())?;
    }
    writeln!(out)?;
    Ok(())
}

/// Sends a change to a pane's loop
///
/// # Arguments
///
/// * `client` - The service's client
/// * `pane` - The pane
/// * `edit` - The change
async fn edited(client: &Client, pane: &Pane, edit: LoopEdit) -> anyhow::Result<LoopEdited> {
    let edit = EditLoop {
        pane: pane.clone(),
        edit,
    };
    client.edit_loop(&edit).await
}

#[cfg(test)]
mod tests {
    use super::{Choice, Ending, GroupEnd, Round, Squash, after, choose, finish_steps, group_end};
    use reef_api::{Loop, LoopState, Member, Pane, WorkMode};
    use reef_model::{Next, NodeName, PlanName, Ready, Status};
    use std::collections::HashMap;

    /// Names a node of `reef/central`
    ///
    /// # Arguments
    ///
    /// * `id` - The node's id
    fn named(id: &str) -> NodeName {
        format!("reef/central/{id}").parse().unwrap()
    }

    /// A running loop of `reef/central` in a Claude Code process, holding a node or none
    ///
    /// # Arguments
    ///
    /// * `pid` - The process it is kept by
    /// * `node` - The id of the node it holds
    fn looped(pid: u32, node: Option<&str>) -> Loop {
        Loop {
            changed_by: reef_api::Author::default(),
            started_by: reef_api::Author::default(),
            pane: Pane::Claude { pid },
            project: "reef".to_string(),
            plan: Some("central".to_string()),
            session: None,
            node: node.map(named),
            acted: None,
            planned: None,
            auto: Vec::new(),
            state: LoopState::Running,
            version: 1,
            started_at: 1,
            width: 1,
            opens: true,
            pid: None,
            members: Vec::new(),
            aside: None,
        }
    }

    /// Judges a group's end from statuses given by id, a node not named being gone
    ///
    /// # Arguments
    ///
    /// * `feeding` - The loop
    /// * `mine` - The id of the node the pane works
    /// * `statuses` - Each node's id and where it stands
    fn judged(feeding: &Loop, mine: &str, statuses: &[(&str, Status)]) -> GroupEnd {
        let stood: HashMap<NodeName, Status> = statuses
            .iter()
            .map(|(id, status)| (named(id), *status))
            .collect();
        group_end(feeding, &named(mine), |node| stood.get(node).copied())
    }

    /// A report whose ready work is these nodes of `reef/central`, in this order, each queued
    /// by the user, as a loop takes only the queue's work
    ///
    /// # Arguments
    ///
    /// * `ids` - The ready nodes' ids
    fn ready(ids: &[&str]) -> Next {
        let plan = PlanName::new("reef", "central").unwrap();
        Next {
            ready: ids
                .iter()
                .map(|id| Ready {
                    id: id.to_string(),
                    title: format!("{id} Some work"),
                    plan: Some(plan.clone()),
                    queued: true,
                    ..Ready::default()
                })
                .collect(),
            plans: vec![plan],
            ..Next::default()
        }
    }

    /// A loop takes only the queue's ready work, in its order, and stops at the queue's end
    /// rather than go on to the ready work no one queued
    #[test]
    fn a_loop_takes_only_the_queue() {
        let feeding = looped(1, None);
        // C42 queued, then C41 and C43 ready in plan order only
        let mut next = ready(&["C42", "C41", "C43"]);
        next.ready[1].queued = false;
        next.ready[2].queued = false;
        assert_eq!(
            choose(&feeding, None, &[], &[], &next, &[]),
            Choice::Take {
                candidates: vec![named("C42")],
                elsewhere: Vec::new(),
            }
        );
        // so once C42 is done, nothing queued is ready and the loop's node's end finishes it
        next.ready.remove(0);
        let held = looped(1, Some("C42"));
        assert_eq!(
            after(&held, named("C42"), &[], &next, &[]),
            Ending::Finished(named("C42"))
        );
        // while a round of a done node's comments still comes first, queued or not
        assert_eq!(
            choose(&feeding, None, &[], &[named("C30")], &next, &[]),
            Choice::Round {
                candidates: vec![named("C30")]
            }
        );
    }

    /// A second call before the node is done returns the same node, and one once it is done or
    /// blocked takes the next
    #[test]
    fn a_second_call_before_the_node_is_done_returns_the_same_node() {
        // a loop on C40, with C41 and C42 ready
        let on = looped(1, Some("C40"));
        let next = ready(&["C41", "C42"]);
        let loops = [on.clone()];
        // to do or under way, C40 is handed out again, however much else is ready
        for status in [Status::Todo, Status::InProgress] {
            assert_eq!(
                choose(&on, Some(status), &[], &[], &next, &loops),
                Choice::Again(named("C40"))
            );
        }
        // done, blocked or gone from its plan, the ready work is taken in next's order
        let take = Choice::Take {
            candidates: vec![named("C41"), named("C42")],
            elsewhere: Vec::new(),
        };
        for held in [Some(Status::Done), Some(Status::Blocked), None] {
            assert_eq!(choose(&on, held, &[], &[], &next, &loops), take);
        }
        // a paused loop keeps its node until it is done, then takes none
        let paused = Loop {
            state: LoopState::Paused,
            ..on.clone()
        };
        assert_eq!(
            choose(&paused, Some(Status::InProgress), &[], &[], &next, &loops),
            Choice::Again(named("C40"))
        );
        assert_eq!(
            choose(&paused, Some(Status::Done), &[], &[], &next, &loops),
            Choice::Paused
        );
    }

    /// The Stop hook acts on a node's end once: a node done is its end until the loop records
    /// acting on it, and an earlier node acted on leaves the new one's end to act on
    #[test]
    fn it_never_acts_twice_on_one_nodes_end() {
        // C40 done, its end not acted on yet, is the end to act on
        let on = looped(1, Some("C40"));
        let done = [("C40", Status::Done)];
        assert_eq!(judged(&on, "C40", &done), GroupEnd::Done(named("C40")));
        // once acted on, every later turn's end is no node's, however often it comes
        let acted = Loop {
            acted: Some(named("C40")),
            planned: None,
            auto: Vec::new(),
            ..on.clone()
        };
        for _ in 0..3 {
            assert_eq!(judged(&acted, "C40", &done), GroupEnd::NotYet);
        }
        // the end acted on last being an earlier node's leaves C40's to act on
        let earlier = Loop {
            acted: Some(named("C39")),
            planned: None,
            auto: Vec::new(),
            ..on
        };
        assert_eq!(judged(&earlier, "C40", &done), GroupEnd::Done(named("C40")));
    }

    /// The Stop hook names no next node mid-node, when the loop is paused, or once nothing else
    /// is ready, and names the first ready node no other loop holds otherwise
    #[test]
    fn it_does_nothing_mid_node_when_paused_or_once_the_plan_is_finished() {
        // mid-node, blocked, gone from its plan or holding nothing, a turn's end is no node's
        let on = looped(1, Some("C40"));
        for held in [Status::Todo, Status::InProgress, Status::Blocked] {
            assert_eq!(
                judged(&on, "C40", &[("C40", held)]),
                GroupEnd::NotYet,
                "{held:?}"
            );
        }
        assert_eq!(judged(&on, "C40", &[]), GroupEnd::NotYet);
        let none = looped(1, None);
        assert_eq!(
            judged(&none, "C40", &[("C40", Status::Done)]),
            GroupEnd::NotYet
        );
        // a paused loop stops at C40's end, however much is ready
        let next = ready(&["C41", "C42"]);
        let paused = Loop {
            state: LoopState::Paused,
            ..on.clone()
        };
        assert_eq!(
            after(
                &paused,
                named("C40"),
                &[],
                &next,
                std::slice::from_ref(&paused)
            ),
            Ending::Paused(named("C40"))
        );
        // nothing ready, or all of it another loop's, is the plan finished for this loop
        assert_eq!(
            after(
                &on,
                named("C40"),
                &[],
                &ready(&[]),
                std::slice::from_ref(&on)
            ),
            Ending::Finished(named("C40"))
        );
        let there = looped(2, Some("C41"));
        let loops = [on.clone(), there];
        assert_eq!(
            after(&on, named("C40"), &[], &ready(&["C41"]), &loops),
            Ending::Finished(named("C40"))
        );
        // else the first ready node no other loop holds is next
        assert_eq!(
            after(&on, named("C40"), &[], &next, &loops),
            Ending::Next {
                done: named("C40"),
                next: named("C42"),
                round: false,
            }
        );
        assert_eq!(
            after(&on, named("C40"), &[], &next, std::slice::from_ref(&on)),
            Ending::Next {
                done: named("C40"),
                next: named("C41"),
                round: false,
            }
        );
        // and only an ending that acted says anything
        assert_eq!(Ending::Nothing.message(false), None);
        assert_eq!(Ending::Nothing.message(true), None);
        let told = Ending::Next {
            done: named("C40"),
            next: named("C41"),
            round: false,
        };
        assert_eq!(
            told.message(false).as_deref(),
            Some(
                "`reef/central/C40` is done. `reef/central/C41` is next: `/clear`, then say `next`"
            )
        );
    }

    /// The next node's message says reef clears the context where it types into the pane, and
    /// that the user does elsewhere, while a pause or a finished plan reads the same either way
    #[test]
    fn the_next_nodes_message_says_who_clears() {
        // reef types into a multiplexer's pane
        let next = Ending::Next {
            done: named("C40"),
            next: named("C41"),
            round: false,
        };
        assert_eq!(
            next.message(true).as_deref(),
            Some(
                "`reef/central/C40` is done. `reef/central/C41` is next: reef clears the context \
                 and asks for it once Claude is idle and the input box is empty"
            )
        );
        // and the user clears and says one word anywhere else
        assert!(
            next.message(false)
                .unwrap()
                .ends_with("is next: `/clear`, then say `next`")
        );
        // a pause types nothing, so it reads the same
        let paused = Ending::Paused(named("C40"));
        assert_eq!(paused.message(true), paused.message(false));
        assert!(
            paused
                .message(true)
                .unwrap()
                .ends_with("`! reef start` moves on to the next node")
        );
        // and nothing queued ready waits for a node in a multiplexer's pane, or is the user's
        let finished = Ending::Finished(named("C40"));
        assert_eq!(
            finished.message(true).as_deref(),
            Some(
                "`reef/central/C40` is done, and nothing queued is ready to take: reef takes the \
                 next node queued once Claude is idle and the input box is empty"
            )
        );
        assert!(
            finished
                .message(false)
                .unwrap()
                .ends_with("nothing queued is ready to take: queue one, then say `next`")
        );
        assert!(
            finished
                .run_message()
                .unwrap()
                .ends_with("so the session ends here")
        );
    }

    /// A node another loop holds is never a candidate, and is listed with the pane holding it
    #[test]
    fn another_loops_node_is_passed_over() {
        // this loop holds nothing, and another holds C41
        let here = looped(1, None);
        let there = looped(2, Some("C41"));
        let next = ready(&["C41", "C42"]);
        let chosen = choose(&here, None, &[], &[], &next, &[here.clone(), there.clone()]);
        assert_eq!(
            chosen,
            Choice::Take {
                candidates: vec![named("C42")],
                elsewhere: vec![(named("C41"), there.pane.clone())],
            }
        );
        // and a loop of another plan takes none of this one's work
        let other = Loop {
            plan: Some("other".to_string()),
            ..looped(3, None)
        };
        assert_eq!(
            choose(&other, None, &[], &[], &next, std::slice::from_ref(&other)),
            Choice::Take {
                candidates: Vec::new(),
                elsewhere: Vec::new(),
            }
        );
    }

    /// A loop of width two in zellij, on C40 with C41 beside it
    ///
    /// # Arguments
    ///
    /// * `joined` - Whether a session has joined C41, from tmux pane `%5`
    fn grouped(joined: bool) -> Loop {
        let pane = joined.then(|| Pane::Tmux {
            server: "/tmp/t".to_string(),
            pane: "%5".to_string(),
        });
        Loop {
            width: 2,
            members: vec![Member {
                node: named("C41"),
                pane,
            }],
            ..looped(1, Some("C40"))
        }
    }

    /// A group's end comes once all of it is done, whichever of its nodes ends last, and is the
    /// loop's own node's; until then each node's end waits on the rest
    #[test]
    fn a_group_ends_once_all_of_it_is_done() {
        let wide = grouped(true);
        // the loop's own node done first waits on its member
        let own_first = [("C40", Status::Done), ("C41", Status::InProgress)];
        assert_eq!(
            judged(&wide, "C40", &own_first),
            GroupEnd::Waiting {
                done: named("C40"),
                on: vec![named("C41")]
            }
        );
        // and the member's session, its node not done, waits on its user
        assert_eq!(judged(&wide, "C41", &own_first), GroupEnd::NotYet);
        // the member done first waits on the loop's own, a blocked one included
        for own in [Status::InProgress, Status::Blocked] {
            let member_first = [("C40", own), ("C41", Status::Done)];
            assert_eq!(
                judged(&wide, "C41", &member_first),
                GroupEnd::Waiting {
                    done: named("C41"),
                    on: vec![named("C40")]
                }
            );
        }
        // all done, either pane's end is the group's, named as the loop's own node
        let all = [("C40", Status::Done), ("C41", Status::Done)];
        for mine in ["C40", "C41"] {
            assert_eq!(judged(&wide, mine, &all), GroupEnd::Done(named("C40")));
        }
        // a member gone from its plan never finishes, so it isn't waited on
        assert_eq!(
            judged(&wide, "C40", &[("C40", Status::Done)]),
            GroupEnd::Done(named("C40"))
        );
        // and once acted on, no pane's end is the group's again
        let acted = Loop {
            acted: Some(named("C40")),
            planned: None,
            auto: Vec::new(),
            ..wide
        };
        for mine in ["C40", "C41"] {
            assert_eq!(judged(&acted, mine, &all), GroupEnd::NotYet);
        }
    }

    /// A loop whose own node is done takes nothing while its group's members aren't, and takes
    /// as next does once they are; a pause still stops it
    #[test]
    fn a_loop_takes_no_new_group_while_its_members_work() {
        let wide = grouped(true);
        let next = ready(&["C42", "C43"]);
        let loops = [wide.clone()];
        // its own done and C41 still under way, it waits on C41
        assert_eq!(
            choose(
                &wide,
                Some(Status::Done),
                &[named("C41")],
                &[],
                &next,
                &loops
            ),
            Choice::Waiting(vec![named("C41")])
        );
        // its own under way, it is handed out again whatever the members do
        assert_eq!(
            choose(
                &wide,
                Some(Status::InProgress),
                &[named("C41")],
                &[],
                &next,
                &loops
            ),
            Choice::Again(named("C40"))
        );
        // all of it done, the ready work is taken in next's order
        assert_eq!(
            choose(&wide, Some(Status::Done), &[], &[], &next, &loops),
            Choice::Take {
                candidates: vec![named("C42"), named("C43")],
                elsewhere: Vec::new(),
            }
        );
        // a member another loop's group holds is never a candidate for this one
        let here = looped(2, None);
        let both = [wide.clone(), here.clone()];
        assert_eq!(
            choose(&here, None, &[], &[], &ready(&["C41", "C42"]), &both),
            Choice::Take {
                candidates: vec![named("C42")],
                elsewhere: vec![(named("C41"), wide.pane.clone())],
            }
        );
        // and a group's end, all of it done, comes after as one node's would
        assert_eq!(
            after(&wide, named("C40"), &[], &next, &loops),
            Ending::Next {
                done: named("C40"),
                next: named("C42"),
                round: false,
            }
        );
    }

    /// A node done while its group isn't says what the group waits on, and a member's session
    /// is told it can be closed
    #[test]
    fn a_wait_on_the_group_says_who_moves_on() {
        let waiting = |member: bool| Ending::Waiting {
            done: named("C41"),
            on: vec![named("C40")],
            member,
        };
        assert_eq!(
            waiting(true).message(true).as_deref(),
            Some(
                "`reef/central/C41` is done. Its group waits on `reef/central/C40`: the loop's \
                 pane moves on once they are all done, so this session can be closed"
            )
        );
        assert!(
            waiting(false)
                .message(false)
                .unwrap()
                .ends_with("this pane moves on once they are all done")
        );
    }

    /// A done node whose comments want an answer is taken again before any new node, unless the
    /// loop is paused or another loop holds it, and the end of its round is acted on again
    #[test]
    fn a_round_of_comments_comes_before_any_new_node() {
        // C40 done, its comments wanting an answer, and C41 ready
        let on = looped(1, Some("C40"));
        let next = ready(&["C41"]);
        let loops = [on.clone()];
        let round = |ids: &[&str]| Choice::Round {
            candidates: ids.iter().map(|id| named(id)).collect(),
        };
        assert_eq!(
            choose(&on, Some(Status::Done), &[], &[named("C40")], &next, &loops),
            round(&["C40"])
        );
        // an older node's comments too, before any node, for a loop holding none as well
        let none = looped(1, None);
        let rounds = [named("C38"), named("C39")];
        assert_eq!(
            choose(
                &none,
                None,
                &[],
                &rounds,
                &next,
                std::slice::from_ref(&none)
            ),
            round(&["C38", "C39"])
        );
        // mid-node, the node it is on is handed out again, its threads with it
        assert_eq!(
            choose(&on, Some(Status::InProgress), &[], &rounds, &next, &loops),
            Choice::Again(named("C40"))
        );
        // a paused loop stops at its node's end
        let paused = Loop {
            state: LoopState::Paused,
            ..on.clone()
        };
        assert_eq!(
            choose(&paused, Some(Status::Done), &[], &rounds, &next, &loops),
            Choice::Paused
        );
        // a node another loop holds is that loop's round, never this one's
        let there = looped(2, Some("C38"));
        let both = [on.clone(), there];
        assert_eq!(
            choose(&on, Some(Status::Done), &[], &rounds, &next, &both),
            round(&["C39"])
        );
        assert_eq!(
            choose(&on, Some(Status::Done), &[], &[named("C38")], &next, &both),
            Choice::Take {
                candidates: vec![named("C41")],
                elsewhere: Vec::new(),
            }
        );
        // so after C40's end, its own round is next, and says so
        let own = after(&on, named("C40"), &[named("C40")], &next, &loops);
        assert_eq!(
            own,
            Ending::Next {
                done: named("C40"),
                next: named("C40"),
                round: true,
            }
        );
        assert_eq!(own.next(), Some((&named("C40"), true)));
        assert_eq!(
            own.message(false).as_deref(),
            Some(
                "`reef/central/C40` is done, and its open comments come next: `/clear`, then say \
                 `next`"
            )
        );
        let older = after(&on, named("C40"), &[named("C38")], &next, &loops);
        assert_eq!(
            older.message(true).as_deref(),
            Some(
                "`reef/central/C40` is done. `reef/central/C38`'s open comments come next: reef \
                 clears the context and asks for them once Claude is idle and the input box is \
                 empty"
            )
        );
        // once its end was acted on, holding C40 again for its round clears that end, as the
        // store's hold does, so the round's own end is acted on too
        let done = [("C40", Status::Done)];
        let acted = Loop {
            acted: Some(named("C40")),
            planned: None,
            auto: Vec::new(),
            ..on.clone()
        };
        assert_eq!(judged(&acted, "C40", &done), GroupEnd::NotYet);
        let again = Loop {
            acted: None,
            ..acted
        };
        assert_eq!(
            judged(&again, "C40", &[("C40", Status::InProgress)]),
            GroupEnd::NotYet
        );
        assert_eq!(judged(&again, "C40", &done), GroupEnd::Done(named("C40")));
    }

    /// A round's steps have Claude reply in each thread its fix answers before the commit whose
    /// trailer names it, whichever way the fix goes into the node's commit
    #[test]
    fn a_rounds_steps_ask_for_a_reply_before_its_commit() {
        // a fix squashed in, one left on a remote's commit, and one with no commit found
        let squashes = [
            Squash::Into {
                commit: "a".repeat(40),
                summary: "Add a".to_string(),
                root: false,
            },
            Squash::Pushed {
                commit: "b".repeat(40),
                summary: "Add b".to_string(),
                remote: "origin/main".to_string(),
            },
            Squash::Unknown("reef read no commit of the node's".to_string()),
        ];
        for squash in squashes {
            let round = Round {
                wanting: vec![3, 5],
                squash,
            };
            let steps = round.steps(&named("C40"));
            // the reply comes as its own step, before the commit naming both threads
            let reply = steps
                .find("2. Before committing, reply in each thread you answer with a change")
                .unwrap_or_else(|| panic!("no reply step: {steps}"));
            let commit = steps
                .find("4. ")
                .unwrap_or_else(|| panic!("no commit step: {steps}"));
            assert!(reply < commit, "{steps}");
            assert!(steps.contains("say what changed and where"), "{steps}");
            assert!(steps.contains("answer any question it asks"), "{steps}");
            assert!(
                steps[commit..].contains("--trailer 'Reef-Resolves: 3, 5'"),
                "{steps}"
            );
            // and git's output is checked for a thread resolved with no reply
            assert!(
                steps[commit..].contains("reply in any it says has no reply"),
                "{steps}"
            );
            assert!(steps.contains("3. Mark `C40` done"), "{steps}");
        }
    }

    /// A node's steps ask for a reply only while a thread on it wants an answer, and then name
    /// each such thread in the commit's trailer
    #[test]
    fn a_nodes_steps_ask_for_a_reply_only_when_a_thread_wants_one() {
        // with no thread wanting an answer, the steps say nothing of threads
        let plain = finish_steps(&named("C40"), &[], WorkMode::Plan);
        assert_eq!(
            plain,
            "How to finish it:\n\
             1. Do what the approved plan says. Run its tests with `reef test [ARGS]` where you \
             would run `cargo test [ARGS]`, so central reef follows the run.\n\
             2. Update or confirm each section tied to code `C40` changed: `reef link changed` \
             lists each note, page section and repo doc section whose tie watches an item its \
             diff changed, and that wasn't edited or confirmed since. Edit each that no longer \
             holds, and confirm each that does with the command it names.\n\
             3. Set each of `C40`'s acceptance criteria met or unmet with reef's accept tool, \
             naming the test that checks it, and mark `C40` done with the status tool, as the \
             reef skill says.\n\
             4. Put what `C40` taught that a later session would want, if anything, as a note \
             with reef's note tool: a gotcha, recipe or finding, linking `node:C40` and the \
             pages and paths it bears on, with `promote: true` if it holds beyond this plan. \
             Keep what holds only on this machine in Claude's memory, and work found as a node, \
             as the reef skill says.\n\
             5. Tie the code `C40`'s new text names: `reef link suggest` offers a tie for each \
             name in backticks in its notes and changed sections that resolves to one item, or to \
             several of which it changed one. Accept each whose section describes the item with \
             the command it names, and leave the rest.\n\
             6. Commit everything it changed, with whatever the repo's own instructions put in \
             the same change. A seal takes only what is tracked, so a file left untracked is in \
             none of `C40`'s revisions.\n\
             7. End the turn.\n"
        );
        assert!(!plain.contains("reply"), "{plain}");
        // with two, each is answered with a reply first, then named in the commit's trailer
        let steps = finish_steps(&named("C40"), &[3, 5], WorkMode::Plan);
        assert!(
            steps.contains(
                "2. Answer its open comment threads #3, #5. Before committing, reply in each \
                 thread you answer with a change"
            ),
            "{steps}"
        );
        assert!(
            steps.contains("3. Update or confirm each section tied"),
            "{steps}"
        );
        assert!(steps.contains("4. Set each of `C40`'s"), "{steps}");
        assert!(steps.contains("5. Put what `C40` taught"), "{steps}");
        assert!(
            steps.contains("6. Tie the code `C40`'s new text names"),
            "{steps}"
        );
        let commit = steps
            .find("7. Commit everything it changed")
            .unwrap_or_else(|| panic!("no commit step: {steps}"));
        assert!(
            steps[commit..]
                .contains("naming the threads it answers with `--trailer 'Reef-Resolves: 3, 5'`"),
            "{steps}"
        );
        assert!(
            steps[commit..].contains("reply in any it says has no reply"),
            "{steps}"
        );
        assert!(steps.ends_with("8. End the turn.\n"), "{steps}");
    }

    /// A node's steps name the sections tied to the code it changed, and the command that lists
    /// them, to be edited or confirmed before it is marked done and committed, whatever mode it
    /// is worked in (C189)
    #[test]
    fn a_nodes_steps_name_its_tied_sections() {
        for mode in [WorkMode::Plan, WorkMode::Auto] {
            for wanting in [&[][..], &[4][..]] {
                let steps = finish_steps(&named("C40"), wanting, mode);
                // the step, once, naming the sections and the command that lists them
                let tied = steps
                    .find(&super::tied("C40"))
                    .unwrap_or_else(|| panic!("no step names the tied sections: {steps}"));
                assert_eq!(steps.matches("reef link changed").count(), 1, "{steps}");
                assert!(
                    steps.contains("each note, page section and repo doc section"),
                    "{steps}"
                );
                // after the work, before the node is marked done and committed
                let work = steps.find("1. Do what").unwrap();
                let done = steps.find("mark `C40` done").unwrap();
                let commit = steps.find("Commit everything it changed").unwrap();
                assert!(work < tied && tied < done && done < commit, "{steps}");
            }
        }
    }

    /// A node's steps ask for the ties its new text's names want, once, after what it taught is
    /// put and before the commit, whatever mode it is worked in (C190)
    #[test]
    fn a_nodes_steps_ask_for_suggested_ties() {
        for mode in [WorkMode::Plan, WorkMode::Auto] {
            for wanting in [&[][..], &[4][..]] {
                let steps = finish_steps(&named("C40"), wanting, mode);
                // the step, once, naming the command that offers them
                let suggested = steps
                    .find(&super::suggested("C40"))
                    .unwrap_or_else(|| panic!("no step asks for suggested ties: {steps}"));
                assert_eq!(steps.matches("reef link suggest").count(), 1, "{steps}");
                // after the note, before the commit
                let learned = steps.find("Put what `C40` taught").unwrap();
                let commit = steps.find("Commit everything it changed").unwrap();
                assert!(learned < suggested && suggested < commit, "{steps}");
            }
        }
    }
}
