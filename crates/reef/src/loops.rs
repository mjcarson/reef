//! reef's commands for the terminal loop: which pane feeds a project, and whether it is paused
//!
//! ```text
//! reef start [--plan NAME] [--pane KEY] [--session ID] [--width N] [--no-open]
//!                                                   # start, resume or move on the loop
//! reef take <NODE> [--pane KEY]                     # work that node next
//! reef stop [--pane KEY]                            # end it, letting go of its node
//! reef join [NODE] [--pane KEY]                     # work a group's member in this session
//! reef loop pause [--pane KEY]                      # stop once its node is done
//! reef loop ls                                      # the project's loops
//! reef loop release <NODE>                          # let go of a group's member
//! reef hook session-start [--pane KEY]              # Claude Code's SessionStart hook
//! ```
//!
//! `reef loop start`, `stop`, `take` and `attach` are the older names of `reef start`, `stop`,
//! `take` and `join`, and do the same.
//!
//! - **A loop is its pane's.** Every `/clear` starts a new session with a new id, so a loop is
//!   kept by the pane its session runs in: zellij's or tmux's, else the Claude Code process,
//!   which Claude Code names to every command and hook it runs as `CLAUDE_PID`. So a loop command
//!   is run in the session's own pane, as `! reef start`, or names one with `--pane`.
//! - **A start sets it working.** A new loop, or one holding no node, is asked for its first node
//!   at once: in zellij or tmux the injector waits out the start's own turn, then holds the
//!   queue's first ready node and types the kickoff, or waits for a node to be queued
//!   ([`crate::wait`]). Elsewhere the user says `next`. Typed in a Claude Code session, a start
//!   attaches the session to central reef too, as `reef attach` does.
//! - **The queue's work only.** A loop takes the user's queue, in its order, and stops at its
//!   end rather than go on in plan order (C135).
//! - **The session is the pane's.** A start in the session's own pane records the session that
//!   ran it, `CLAUDE_CODE_SESSION_ID`, and the SessionStart hook hands the pane's loop to each
//!   session that starts there, a clear's included, so the loop follows its pane. A clear
//!   between nodes holds a queued node next for the session and is told which node is next
//!   ([`between`]), and each session is named for the node its loop holds for it
//!   ([`crate::title`]).
//! - **Its checkout's plan, else every plan.** A loop takes the ready work of the plan `--plan`
//!   names, else, among a project's several plans, the one its checkout picks, by its branch or
//!   the node its worktree is on. Where nothing picks one it takes from every plan. A pane's loop
//!   kept already resumes on the plans it was kept with.
//! - **A start between nodes moves on.** Stop acts on a node's end once, so after a paused
//!   loop's node, or once the injector stepped aside, a start in the session's own pane hands off
//!   as Stop did: in zellij or tmux it starts the injector, or the waiter when nothing queued is
//!   ready, and elsewhere it says `/clear`, then `next`. A start naming a pane types nothing into
//!   it, since its session isn't known.
//! - **A take works a node next** ([`take`]), named by its id or its full name. In a pane with no
//!   loop it starts one holding that node alone, paused so it stops once the node is done. A
//!   loop holding none, or between nodes, holds it at once. A loop mid-node, or one whose last
//!   group's members are its to merge, has it queued at the top, so it comes next. Each is asked
//!   for its node as a start asks.
//! - **As wide as it is started.** `--width N` has a loop take up to N ready nodes at once, its
//!   own session working the first, and each other one, a member, worked by a session of its
//!   own in its own worktree. reef opens their panes in zellij or tmux unless `--no-open` says
//!   not to ([`crate::open`]).
//! - **An open session can work a member.** `! reef join [NODE]` in a session with no loop of
//!   its own makes the member's worktree, starts the node there, joins the pane to it, and tells
//!   Claude to enter that worktree with EnterWorktree before it takes the node.
//! - **A member can be let go of.** `reef loop release <NODE>`, from any terminal, has the loop
//!   holding a member that never got a session, or is blocked, let go of it ([`release`]). Its
//!   group waits on it no more, and any loop may take it again. Where that leaves the rest of the
//!   group done, the release acts on its end as the last Stop would, clearing the loop's pane.

use reef_api::loops::{holder, member_of};
use reef_api::{EditLoop, Loop, LoopEdit, LoopEdited, LoopState, Pane, Place, QueueEdit, Queued};
use reef_model::{NodeName, Status};
use serde::Deserialize;
use std::io::Write;
use std::path::{Path, PathBuf};

use crate::clear::{self, Clear};
use crate::cli::{self, Pick, PlanPick};
use crate::client::Client;
use crate::follow;
use crate::queue;
use crate::recall;
use crate::skill;
use crate::task::{self, Ending, Found};
use crate::title;
use crate::worktree;

/// The pane a loop command works on, and the session running there if it is this one
pub struct Here {
    /// The pane
    pub pane: Pane,
    /// The session running in it, when the pane is this process's own and Claude Code named it
    pub session: Option<String>,
    /// The Claude Code process the session runs in, `CLAUDE_PID`, when the pane is this
    /// process's own and Claude Code named it
    pub pid: Option<u32>,
}

impl Here {
    /// The pane named, else the one this process runs in, found from its environment
    ///
    /// A session and its Claude Code process are only known for this process's own pane, never
    /// for one named.
    ///
    /// # Arguments
    ///
    /// * `named` - The pane's key as typed, if one was
    /// * `var` - Reads one of this process's environment variables
    ///
    /// # Examples
    ///
    /// ```
    /// use reef::loops::Here;
    ///
    /// let env = |name: &str| (name == "CLAUDE_CODE_SESSION_ID").then(|| "s1".to_string());
    /// let here = Here::find(Some("claude:4242"), env).unwrap();
    /// assert_eq!((here.pane.to_string(), here.session), ("claude:4242".to_string(), None));
    /// assert_eq!(here.pid, None);
    /// ```
    pub fn find<F: Fn(&str) -> Option<String>>(
        named: Option<&str>,
        var: F,
    ) -> anyhow::Result<Here> {
        // a pane named is that one, whose session this process can't know
        if let Some(named) = named {
            return Ok(Here {
                pane: named.parse()?,
                session: None,
                pid: None,
            });
        }
        // else this process's own, and the session Claude Code ran it from
        let pane = Pane::from_env(&var).ok_or_else(|| {
            anyhow::anyhow!(
                "reef can't tell which pane this is: no zellij or tmux pane, and no Claude Code \
                 session ran it. Run it in the session's own pane, as `! reef start` is, or name \
                 one with `--pane`, as `reef loop ls` prints it"
            )
        })?;
        let session = var("CLAUDE_CODE_SESSION_ID").filter(|id| !id.trim().is_empty());
        // and the Claude Code process it runs in, which the injector asks whether it is idle
        let pid = var("CLAUDE_PID").and_then(|pid| pid.trim().parse().ok());
        Ok(Here { pane, session, pid })
    }
}

/// The pane an MCP server Claude Code started runs in: its multiplexer's, else the Claude Code
/// process, named by `CLAUDE_PID` or else by being the server's parent
///
/// Claude Code hands the processes it starts its pane's variables, but `CLAUDE_PID` only to its
/// Bash commands and hooks. It starts each MCP server itself, so the server's parent is the
/// process `CLAUDE_PID` names to the session's Bash.
///
/// # Arguments
///
/// * `var` - Reads one of the server's environment variables
/// * `parent` - The server's parent process's id
///
/// # Examples
///
/// ```
/// use reef::loops::server_pane;
/// use reef_api::Pane;
///
/// let pane = server_pane(|_| None, 4242);
/// assert_eq!(pane, Some(Pane::Claude { pid: 4242 }));
/// ```
pub fn server_pane<F: Fn(&str) -> Option<String>>(var: F, parent: u32) -> Option<Pane> {
    // the multiplexer's pane, or the process its variables name
    if let Some(pane) = Pane::from_env(var) {
        return Some(pane);
    }
    // else the process that started the server, unless the server was orphaned to init
    (parent > 1).then_some(Pane::Claude { pid: parent })
}

/// What a start asks of a pane's loop beyond the project it feeds
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Starts {
    /// The session feeding it, named on the command line
    pub session: Option<String>,
    /// How many nodes it works at once, or `None` to keep its width, one for a new loop
    pub width: Option<u8>,
    /// Whether reef opens its members' panes, or `None` to keep what it does
    pub opens: Option<bool>,
}

/// What Claude Code's SessionStart hook is handed on standard input, the parts reef reads
#[derive(Debug, Deserialize)]
struct SessionStarted {
    /// The session that started, a clear's new one included
    session_id: String,
    /// Why it started: `startup`, `resume`, `clear` or `compact`
    #[serde(default)]
    source: String,
    /// The transcript Claude Code writes for it
    #[serde(default)]
    transcript_path: Option<PathBuf>,
}

/// Starts a loop in a pane feeding the picked project, or one plan of it, or sets the pane's
/// paused loop running again, moving on to the next node when it is between nodes, and asks a
/// loop holding no node for its first
///
/// # Arguments
///
/// * `client` - The service's client
/// * `cwd` - The working directory, which picks the project
/// * `here` - The pane, and the session and Claude Code process running in it if known
/// * `starts` - The session named, the width and whether it opens its members' panes
/// * `pick` - The project and plan named, if they were
/// * `spawn` - Starts the injector in the background, as [`crate::clear::spawn`] does
/// * `out` - Where to print what came of it
pub async fn start<W, S>(
    client: &Client,
    cwd: &Path,
    here: &Here,
    starts: &Starts,
    pick: &PlanPick,
    spawn: S,
    out: &mut W,
) -> anyhow::Result<()>
where
    W: Write,
    S: FnOnce(&Clear) -> anyhow::Result<()>,
{
    // the project the working directory belongs to
    let project = cli::picked(client, cwd, &pick.project).await?;
    if starts.width == Some(0) {
        anyhow::bail!("a loop works at least one node at a time: `--width` takes 1 or more");
    }
    // the plan named, else the one the pane's loop of this project is held to, so it resumes
    // as it was kept, else for a new loop the one the checkout picks
    let plan = match &pick.plan {
        Some(plan) => Some(cli::named_plan(&project.name, plan)?.plan),
        None => {
            let loops = client.loops().await?;
            match loops
                .into_iter()
                .find(|kept| kept.pane == here.pane && kept.project == project.name)
            {
                Some(kept) => kept.plan,
                None => cli::held_plan(client, cwd, &project).await?,
            }
        }
    };
    let edit = LoopEdit::Start {
        project: project.name.clone(),
        plan,
        session: starts.session.clone().or(here.session.clone()),
        width: starts.width,
        opens: starts.opens,
        pid: here.pid,
    };
    match edited(client, &here.pane, edit).await? {
        LoopEdited::Started { r#loop } => {
            writeln!(
                out,
                "started a loop in {}, feeding it {}{}",
                r#loop.pane.describe(),
                feeds(&r#loop),
                wide(&r#loop)
            )?;
            // a new loop holds nothing, so it is asked for its first node at once
            kick_off(client, &r#loop, here, spawn, out).await
        }
        LoopEdited::Resumed { r#loop } => {
            writeln!(
                out,
                "the loop in {} is running, feeding it {}{}{}",
                r#loop.pane.describe(),
                feeds(&r#loop),
                wide(&r#loop),
                holding(&r#loop)
            )?;
            // holding nothing, it is asked for its first node, as a new loop is
            if r#loop.node.is_none() {
                return kick_off(client, &r#loop, here, spawn, out).await;
            }
            // between nodes, it moves on as the Stop that ended its node would have
            move_on(client, &r#loop, here, spawn, out).await
        }
        // a pane working another loop's member runs that session, not a loop
        LoopEdited::Busy { r#loop } if r#loop.pane != here.pane => anyhow::bail!(
            "{} works a member of the group of the loop in {}: a loop starts in a pane of its \
             own",
            here.pane.describe(),
            r#loop.pane.describe()
        ),
        LoopEdited::Busy { r#loop } => anyhow::bail!(
            "{} has a loop already, feeding it {}: `reef stop` ends it first",
            r#loop.pane.describe(),
            feeds(&r#loop)
        ),
        other => unexpected(&here.pane, other),
    }
}

/// Asks a loop holding no node for its first, as a start does: in a zellij or tmux pane whose
/// session is known, the injector waits out the start's own turn, then holds the queue's first
/// ready node and asks for it, or waits for one to be queued; elsewhere the queue's first ready
/// node is held for the session at once, so its prompt names it, and the user says `next`
///
/// # Arguments
///
/// * `client` - The service's client
/// * `feeding` - The pane's loop, holding no node
/// * `here` - The pane, and the session and Claude Code process running in it if known
/// * `spawn` - Starts the injector in the background
/// * `out` - Where to print what came of it
async fn kick_off<W, S>(
    client: &Client,
    feeding: &Loop,
    here: &Here,
    spawn: S,
    out: &mut W,
) -> anyhow::Result<()>
where
    W: Write,
    S: FnOnce(&Clear) -> anyhow::Result<()>,
{
    // what it takes first as things stand, over the loops of its project
    let loops = client.loops().await?;
    let first = task::first(client, feeding, &loops).await?;
    // a session that worked no node is asked for its first with no `/clear`, once it is idle
    let order = typed_in(here).map(|(session, pid)| {
        Clear::waiting(here.pane.clone(), session, pid, None, feeding.acted.clone())
    });
    let started = order.map(|order| spawn(&order));
    let typed = matches!(started, Some(Ok(())));
    // where reef can't ask for it, in the session's own pane, a queued node or a round first is
    // held for the session now, as the waiter would hold it, so the prompt that asks for it names
    // the session for the node next_task hands out; a start naming a pane, or a runner's, holds
    // nothing
    let own = here.session.is_some() && !here.pane.runs();
    let held = match (&first, typed) {
        (Some(_), false) if own => match task::waited(client, feeding, &loops).await? {
            Some(Found::Held(held)) => held.node,
            Some(Found::Ready(_)) | None => None,
        },
        _ => None,
    };
    let round = first.as_ref().is_some_and(|(_, round)| *round);
    let coming = match (&held, &first) {
        (Some(node), _) if round => {
            format!("`{node}`'s open comments come first, held for this session")
        }
        (Some(node), _) => format!("`{node}` is first, held for this session"),
        (None, Some((node, false))) => format!("`{node}` is first"),
        (None, Some((node, true))) => format!("`{node}`'s open comments come first"),
        (None, None) => "nothing queued is ready to take yet".to_string(),
    };
    let how = match (first.is_some(), typed) {
        (true, true) => "reef asks for it once Claude is idle and the input box is empty",
        (false, true) => {
            "reef takes the first node queued once Claude is idle and the input box is empty"
        }
        (true, false) => "say `next` to take it",
        (false, false) => "queue one, then say `next`",
    };
    match started {
        Some(Err(error)) => writeln!(
            out,
            "{coming}: {how} (reef couldn't ask for it itself: {error:#})"
        )?,
        _ => writeln!(out, "{coming}: {how}")?,
    }
    Ok(())
}

/// The session and Claude Code process the injector types into, when this is their own zellij
/// or tmux pane and Claude Code named both
///
/// # Arguments
///
/// * `here` - The pane, and the session and Claude Code process running in it if known
fn typed_in(here: &Here) -> Option<(String, u32)> {
    // a pane named, a pane with no multiplexer, or a runner's, is never typed into
    if !here.pane.typed() {
        return None;
    }
    let session = here
        .session
        .clone()
        .filter(|session| !session.trim().is_empty())?;
    Some((session, here.pid?))
}

/// Moves a loop that a start set running on to its next node, if it is between nodes, as the
/// Stop that ended its node does: the injector started where reef can type into the session,
/// else the user told to `/clear`, then say `next`
///
/// A loop mid-node, or one holding nothing, is left to its session.
///
/// # Arguments
///
/// * `client` - The service's client
/// * `feeding` - The pane's loop, set running
/// * `here` - The pane, and the session and Claude Code process running in it if known
/// * `spawn` - Starts the injector in the background
/// * `out` - Where to print what came of it
async fn move_on<W, S>(
    client: &Client,
    feeding: &Loop,
    here: &Here,
    spawn: S,
    out: &mut W,
) -> anyhow::Result<()>
where
    W: Write,
    S: FnOnce(&Clear) -> anyhow::Result<()>,
{
    // only a loop whose node's end was acted on is between nodes
    let Some(done) = between(feeding) else {
        return Ok(());
    };
    // what comes after its node, over the loops of its project
    let loops = client.loops().await?;
    let ending = task::upcoming(client, feeding, done, &loops).await?;
    if let Some(message) = handed_off(&ending, here, spawn) {
        writeln!(out, "{message}")?;
    }
    Ok(())
}

/// Hands a start's ending off as Stop does, from the pane, session and process it ran in, and
/// says what the user is told of it
///
/// # Arguments
///
/// * `ending` - What comes after the loop's node, which is done
/// * `here` - The pane, and the session and Claude Code process running in it if known
/// * `spawn` - Starts the injector in the background
fn handed_off<S>(ending: &Ending, here: &Here, spawn: S) -> Option<String>
where
    S: FnOnce(&Clear) -> anyhow::Result<()>,
{
    // a pane named has no session or process known, so it is never typed into
    clear::hand_off(
        ending,
        Some(&here.pane),
        here.session.clone(),
        here.pid,
        spawn,
    )
}

/// Works a node next in this pane's loop, named by its id or its full name: a new loop holding
/// it alone, paused so it stops once the node is done; or held at once by a loop holding none or
/// between nodes; or queued at the top for a loop mid-node, or one whose last group's members
/// are its to merge first. A loop that holds it is asked for it as a start asks.
///
/// # Arguments
///
/// * `client` - The service's client
/// * `cwd` - The working directory, which picks the project
/// * `here` - The pane, and the session and Claude Code process running in it if known
/// * `text` - The node as typed: an id in the picked plan, or a full name
/// * `pick` - The project and plan named, if they were
/// * `spawn` - Starts the injector in the background, as [`crate::clear::spawn`] does
/// * `out` - Where to print what came of it
pub async fn take<W, S>(
    client: &Client,
    cwd: &Path,
    here: &Here,
    text: &str,
    pick: &PlanPick,
    spawn: S,
    out: &mut W,
) -> anyhow::Result<()>
where
    W: Write,
    S: FnOnce(&Clear) -> anyhow::Result<()>,
{
    // the node named, which must be work to do, and the project's loops
    let (project, node) = queue::target(client, cwd, pick, text).await?;
    let waits = takeable(client, &node).await?;
    let loops = client.project_loops(&project).await?;
    // another loop's node, or a member of its group, is that loop's
    let others: Vec<Loop> = loops
        .iter()
        .filter(|other| other.pane != here.pane)
        .cloned()
        .collect();
    if let Some(by) = holder(&others, &node) {
        anyhow::bail!(
            "`{node}` is held by the loop in {}: `reef loop ls` lists each loop's nodes",
            by.pane.describe()
        );
    }
    if let Some(waits) = waits {
        writeln!(out, "{waits}")?;
    }
    let Some(feeding) = loops.iter().find(|feeding| feeding.pane == here.pane) else {
        // a pane working a member runs that member's session, not a loop
        if let Some((by, member)) = member_of(&loops, &here.pane) {
            anyhow::bail!(
                "{} works `{}`, a member of the group of the loop in {}: a loop starts in a pane \
                 of its own",
                here.pane.describe(),
                member.node,
                by.pane.describe()
            );
        }
        return take_alone(client, cwd, here, &node, pick, spawn, out).await;
    };
    // its node's end acted on, running or paused, it is between nodes
    let between = feeding.node.is_some() && feeding.acted == feeding.node;
    // the node it is on already is carried on with
    if feeding.node.as_ref() == Some(&node) && !between {
        writeln!(
            out,
            "`{node}` is the node the loop in {} is on already: carry on with it",
            here.pane.describe()
        )?;
        return Ok(());
    }
    // mid-node, or with its last group's members to merge first, it comes next by the queue
    let mid = feeding.node.is_some() && !between;
    if mid || !feeding.members.is_empty() {
        let edit = QueueEdit::Add {
            node: node.clone(),
            at: Place::Top,
        };
        if let Queued::NotInPlan { .. } = client.edit_queue(&project, &edit).await? {
            anyhow::bail!("`{node}` isn't in its plan, so it wasn't queued");
        }
        let when = match &feeding.node {
            Some(on) if mid => format!("once `{on}` is done"),
            _ => "next".to_string(),
        };
        writeln!(
            out,
            "queued `{node}` at the top, so the loop in {} takes it {when}",
            here.pane.describe()
        )?;
        // between nodes, a running loop moves on to it as a start does
        if mid {
            return Ok(());
        }
        return move_on(client, feeding, here, spawn, out).await;
    }
    // holding none, or between nodes, it holds it at once
    let hold = LoopEdit::Hold {
        node: Some(node.clone()),
        members: Vec::new(),
    };
    let held = held_alone(client, here, &node, hold).await?;
    writeln!(
        out,
        "the loop in {} holds `{node}` now: {}",
        here.pane.describe(),
        ask_for(&held, here, between, spawn)
    )?;
    Ok(())
}

/// Starts a loop in a pane that has none, holding a node alone and paused, so it stops once the
/// node is done, then asks the session for it
///
/// # Arguments
///
/// * `client` - The service's client
/// * `cwd` - The working directory, which picks the project
/// * `here` - The pane, and the session and Claude Code process running in it if known
/// * `node` - The node to hold
/// * `pick` - The project named, if one was
/// * `spawn` - Starts the injector in the background
/// * `out` - Where to print what came of it
async fn take_alone<W, S>(
    client: &Client,
    cwd: &Path,
    here: &Here,
    node: &NodeName,
    pick: &PlanPick,
    spawn: S,
    out: &mut W,
) -> anyhow::Result<()>
where
    W: Write,
    S: FnOnce(&Clear) -> anyhow::Result<()>,
{
    // the plan the checkout picks, as a start would hold it to, unless the node is another's
    let project = cli::picked(client, cwd, &pick.project).await?;
    let plan =
        cli::held_plan(client, cwd, &project)
            .await?
            .map(|plan| match plan == node.plan.plan {
                true => plan,
                false => node.plan.plan.clone(),
            });
    let edit = LoopEdit::Start {
        project: project.name.clone(),
        plan,
        session: here.session.clone(),
        width: None,
        opens: None,
        pid: here.pid,
    };
    match edited(client, &here.pane, edit).await? {
        LoopEdited::Started { .. } => {}
        LoopEdited::Busy { r#loop } => anyhow::bail!(
            "{} has a loop already, feeding it {}: `reef stop` ends it first",
            r#loop.pane.describe(),
            feeds(&r#loop)
        ),
        other => return unexpected(&here.pane, other),
    }
    // the node held, else the loop just started is stopped again
    let hold = LoopEdit::Hold {
        node: Some(node.clone()),
        members: Vec::new(),
    };
    if let Err(error) = held_alone(client, here, node, hold).await {
        let _ = edited(client, &here.pane, LoopEdit::Stop).await;
        return Err(error);
    }
    // and paused, so it stops once the node is done
    let paused = match edited(client, &here.pane, LoopEdit::Pause).await? {
        LoopEdited::Edited { r#loop } => r#loop,
        other => return unexpected(&here.pane, other),
    };
    writeln!(
        out,
        "started a loop in {} holding `{node}` alone, which stops once `{node}` is done, for `! \
         reef start` to move on to the queue: {}",
        here.pane.describe(),
        ask_for(&paused, here, false, spawn)
    )?;
    Ok(())
}

/// Holds a node alone for the pane's loop, saying why it couldn't be
///
/// # Arguments
///
/// * `client` - The service's client
/// * `here` - The pane
/// * `node` - The node held
/// * `hold` - The hold
async fn held_alone(
    client: &Client,
    here: &Here,
    node: &NodeName,
    hold: LoopEdit,
) -> anyhow::Result<Loop> {
    match edited(client, &here.pane, hold).await? {
        LoopEdited::Edited { r#loop } => Ok(r#loop),
        LoopEdited::Held { by, .. } => anyhow::bail!(
            "the loop in {} took `{node}` meanwhile, so it wasn't held",
            by.pane.describe()
        ),
        LoopEdited::NotInLoop { r#loop, .. } => anyhow::bail!(
            "`{node}` is none of the loop in {}'s work, which feeds it {}",
            r#loop.pane.describe(),
            feeds(&r#loop)
        ),
        LoopEdited::NotInPlan { .. } => anyhow::bail!("`{node}` isn't in its plan"),
        other => Err(unexpected(&here.pane, other).expect_err("an outcome not asked for fails")),
    }
}

/// Starts the injector to ask the session for the node its loop was just handed, where reef can
/// type into its pane, and says who asks for it
///
/// # Arguments
///
/// * `held` - The loop as the hold left it
/// * `here` - The pane, and the session and Claude Code process running in it if known
/// * `clears` - Whether the session worked a node already, so it is cleared first
/// * `spawn` - Starts the injector in the background
fn ask_for<S>(held: &Loop, here: &Here, clears: bool, spawn: S) -> String
where
    S: FnOnce(&Clear) -> anyhow::Result<()>,
{
    // typed into only the pane this runs in, its session and process known
    let order = typed_in(here)
        .map(|(session, pid)| Clear::kickoff(here.pane.clone(), session, pid, held, clears));
    let started = order.map(|order| spawn(&order));
    let how = match (matches!(started, Some(Ok(()))), clears) {
        (true, true) => {
            "reef clears the context and asks for it once Claude is idle and the input box is empty"
        }
        (true, false) => "reef asks for it once Claude is idle and the input box is empty",
        (false, true) => "`/clear`, then say `next`",
        (false, false) => "say `next` to take it",
    };
    match started {
        Some(Err(error)) => format!("{how} (reef couldn't ask for it itself: {error:#})"),
        _ => how.to_string(),
    }
}

/// Whether a node can be taken, to do or under way and not a group, and a note when it waits on
/// needs not done yet, which a take works it ahead of
///
/// # Arguments
///
/// * `client` - The service's client
/// * `node` - The node named
async fn takeable(client: &Client, node: &NodeName) -> anyhow::Result<Option<String>> {
    // the node as its plan holds it
    let listing = client.list(&node.plan).await?;
    let Some(stored) = listing
        .nodes
        .iter()
        .find(|stored| stored.spec.id == node.id)
    else {
        anyhow::bail!("`{node}` isn't in its plan: `reef next` lists its ready work");
    };
    // a group is worked as its members, each a node of its own
    let group = listing
        .nodes
        .iter()
        .any(|stored| stored.spec.group.as_deref() == Some(node.id.as_str()));
    if group {
        anyhow::bail!(
            "`{node}` is a group, worked as its members: `reef queue add {}` queues it, so the \
             loop takes its members in turn",
            node.id
        );
    }
    match stored.spec.status.unwrap_or_default() {
        Status::Done => {
            anyhow::bail!("`{node}` is done: a comment left on it comes back as a round of its own")
        }
        Status::Blocked => anyhow::bail!(
            "`{node}` is blocked: `reef status {} todo` unblocks it first",
            node.id
        ),
        Status::Todo | Status::InProgress => {}
    }
    // one that waits on needs is worked if asked, said so
    let next = client.next(&node.plan).await?;
    let waits = next.waiting.iter().any(|waiting| waiting.id == node.id);
    Ok(waits.then(|| {
        format!(
            "`{node}` waits on needs not done yet, which `reef next` names: it is worked ahead \
             of them"
        )
    }))
}

/// Whether a node is the one a command names: by its full name, or by its id alone
///
/// # Arguments
///
/// * `node` - The node
/// * `text` - The node as typed
fn named_as(node: &NodeName, text: &str) -> bool {
    // a full name names its plan, and an id any plan's node of that id
    match text.contains('/') {
        true => node.to_string() == text,
        false => node.id == text,
    }
}

/// Works a member of a loop's group in the session this runs in: makes the member's worktree,
/// starts the node there, joins the pane to it, and tells Claude to enter it
///
/// # Arguments
///
/// * `client` - The service's client
/// * `cwd` - The working directory, in a checkout of the project's repo
/// * `here` - The pane, which must run no loop of its own
/// * `id` - The member's id, else the first member no session has joined
/// * `pick` - The project named, if one was
/// * `out` - Where to print what came of it
pub async fn attach<W: Write>(
    client: &Client,
    cwd: &Path,
    here: &Here,
    id: Option<&str>,
    pick: &Pick,
    out: &mut W,
) -> anyhow::Result<()> {
    // the project, and the member named or the first waiting for a session
    let project = cli::picked(client, cwd, pick).await?;
    let loops = client.project_loops(&project.name).await?;
    let mut members = loops
        .iter()
        .flat_map(|feeding| feeding.members.iter().map(move |member| (feeding, member)));
    let found = match id {
        Some(id) => members.find(|(_, member)| named_as(&member.node, id)),
        None => members.find(|(_, member)| member.pane.is_none()),
    };
    let Some((by, member)) = found else {
        match id {
            Some(id) => anyhow::bail!(
                "no loop of `{}` holds `{id}` as a member of its group: `reef loop ls` lists \
                 each loop's members",
                project.name
            ),
            None => anyhow::bail!(
                "no member of a loop of `{}` waits for a session: `reef loop ls` lists each \
                 loop's members",
                project.name
            ),
        }
    };
    // its worktree, made from this checkout, with the node started and this pane joined
    let node = member.node.clone();
    let by = by.pane.clone();
    let made = worktree::for_node(client, cwd, &node, Some(&here.pane), out).await?;
    writeln!(
        out,
        "\n`{node}` is this session's, a member of the group of the loop in {}, in {} on \
         `{}`. Enter that worktree with EnterWorktree (path: {}), then take the node with \
         next_task and work it as its reply and the reef skill's loop say. Work it there and \
         nothing else.",
        by.describe(),
        made.path.display(),
        made.branch,
        made.path.display()
    )?;
    Ok(())
}

/// Lets go of a member of a loop's group, so the group waits on it no more and any loop may take
/// its node, then acts on the group's end if that leaves the rest of it done
///
/// The member is found by its id among the project's loops, so this runs from any terminal. A
/// member done already is refused, since its group waits on it no more and its branch is merged
/// before the next group. The node keeps its status, and its worktree and branch are kept.
///
/// # Arguments
///
/// * `client` - The service's client
/// * `cwd` - The working directory, which picks the project
/// * `id` - The member's id
/// * `pick` - The project named, if one was
/// * `spawn` - Starts the injector in the background, as [`crate::clear::spawn`] does
/// * `out` - Where to print what came of it
pub async fn release<W, S>(
    client: &Client,
    cwd: &Path,
    id: &str,
    pick: &Pick,
    spawn: S,
    out: &mut W,
) -> anyhow::Result<()>
where
    W: Write,
    S: FnOnce(&Clear) -> anyhow::Result<()>,
{
    // the project, and the loop holding the member
    let project = cli::picked(client, cwd, pick).await?;
    let loops = client.project_loops(&project.name).await?;
    let found = loops.iter().find_map(|feeding| {
        feeding
            .members
            .iter()
            .find(|member| named_as(&member.node, id))
            .map(|member| (feeding, member.node.clone()))
    });
    let Some((by, node)) = found else {
        // a loop's own node is its session's, which only a stop lets go of
        if let Some(own) = loops
            .iter()
            .find(|feeding| feeding.node.as_ref().is_some_and(|node| named_as(node, id)))
        {
            anyhow::bail!(
                "`{id}` is the loop in {}'s own node, which its own session works, not a member \
                 of its group: `reef stop --pane {}` lets go of it, with the whole loop",
                own.pane.describe(),
                own.pane
            );
        }
        anyhow::bail!(
            "no loop of `{}` holds `{id}` as a member of its group: `reef loop ls` lists each \
             loop's members",
            project.name
        );
    };
    // a member done keeps its group waiting no more, and its branch is merged before the next
    let status = task::status_of(client, &node).await?;
    if status == Some(Status::Done) {
        anyhow::bail!(
            "`{node}` is done, so the group of the loop in {} waits on it no more: its branch is \
             merged into the loop's checkout before the next group",
            by.pane.describe()
        );
    }
    // let go of by the loop holding it, under the loops' lock
    let feeding = match edited(client, &by.pane, LoopEdit::Release { node: node.clone() }).await? {
        LoopEdited::Edited { r#loop } => r#loop,
        LoopEdited::NotMember { .. } => anyhow::bail!(
            "the loop in {} let go of `{node}` meanwhile, so nothing was changed",
            by.pane.describe()
        ),
        other => return unexpected(&by.pane, other),
    };
    // where its node now stands, which a release leaves as it was
    let kept = match (status, client.work_of(&node).await?) {
        (Some(status), Some(record)) => format!(
            ". It stays {}, started {}, which is kept with its branch",
            status.as_str(),
            crate::start::where_started(&record)
        ),
        _ => String::new(),
    };
    writeln!(
        out,
        "let go of `{node}`, a member of the group of the loop in {}: its group waits on it no \
         more, and any loop may take it again{kept}",
        feeding.pane.describe()
    )?;
    // the rest of the group, which may have been waiting on it alone
    let Some(own) = feeding.node.clone() else {
        return Ok(());
    };
    let every = client.loops().await?;
    let ending = task::act_on_end(client, &feeding, &own, false, &every).await?;
    match &ending {
        // its end acted on already, as a member gone from its plan leaves it
        Ending::Nothing if feeding.acted.as_ref() == Some(&own) => writeln!(
            out,
            "Its group was done already, and the loop moves on as it was told"
        )?,
        // else the loop's own node isn't done yet, and its Stop ends the group
        Ending::Nothing => writeln!(
            out,
            "Its group ends once `{own}`, the loop's own node, and the rest of it are done"
        )?,
        Ending::Waiting { on, .. } => writeln!(
            out,
            "Its group still waits on {}",
            on.iter()
                .map(|node| format!("`{node}`"))
                .collect::<Vec<_>>()
                .join(", ")
        )?,
        // the rest of it is done, so the loop's pane moves on as the last Stop would have it
        _ => {
            let told = clear::hand_off(
                &ending,
                Some(&feeding.pane),
                feeding.session.clone(),
                feeding.pid,
                spawn,
            );
            if let Some(told) = told {
                writeln!(
                    out,
                    "`{node}` was the last its group waited on, so the loop's pane moves on. \
                     {told}"
                )?;
            }
        }
    }
    Ok(())
}

/// Pauses a pane's loop, so it stops once the node it is on is done
///
/// # Arguments
///
/// * `client` - The service's client
/// * `here` - The pane
/// * `out` - Where to print what came of it
pub async fn pause<W: Write>(client: &Client, here: &Here, out: &mut W) -> anyhow::Result<()> {
    match edited(client, &here.pane, LoopEdit::Pause).await? {
        LoopEdited::Edited { r#loop } => {
            // what it stops after, if it holds a node
            let after = match &r#loop.node {
                Some(node) => format!("it stops once `{node}` is done"),
                None => "it holds no node, so it takes none".to_string(),
            };
            writeln!(
                out,
                "paused the loop in {}: {after}",
                r#loop.pane.describe()
            )?;
            Ok(())
        }
        other => unexpected(&here.pane, other),
    }
}

/// Stops a pane's loop, letting go of the node it holds
///
/// # Arguments
///
/// * `client` - The service's client
/// * `here` - The pane
/// * `out` - Where to print what came of it
pub async fn stop<W: Write>(client: &Client, here: &Here, out: &mut W) -> anyhow::Result<()> {
    match edited(client, &here.pane, LoopEdit::Stop).await? {
        LoopEdited::Stopped { r#loop } => {
            // the node it let go of keeps its status
            let freed = match &r#loop.node {
                Some(node) => format!(", letting go of `{node}`"),
                None => String::new(),
            };
            writeln!(
                out,
                "stopped the loop in {}, which fed it {}{freed}",
                r#loop.pane.describe(),
                feeds(&r#loop)
            )?;
            Ok(())
        }
        other => unexpected(&here.pane, other),
    }
}

/// Lists the loops feeding the picked project, this pane's marked
///
/// # Arguments
///
/// * `client` - The service's client
/// * `cwd` - The working directory, which picks the project
/// * `here` - This process's pane, if it has one
/// * `pick` - The project named, if one was
/// * `out` - Where to print them
pub async fn ls<W: Write>(
    client: &Client,
    cwd: &Path,
    here: Option<&Pane>,
    pick: &Pick,
    out: &mut W,
) -> anyhow::Result<()> {
    // the project's loops, by pane
    let project = cli::picked(client, cwd, pick).await?;
    let loops = client.project_loops(&project.name).await?;
    if loops.is_empty() {
        writeln!(
            out,
            "no loop feeds `{}`: `! reef start` starts one in this pane",
            project.name
        )?;
        return Ok(());
    }
    let rows = loops.iter().map(|feeding| {
        // this pane's is marked, and each says where it is
        let mark = match Some(&feeding.pane) == here {
            true => " (this pane)",
            false => "",
        };
        (format!("{}{mark}", feeding.pane), listed(feeding))
    });
    cli::columns(out, rows)
}

/// Hands the pane's loop to the session that just started there, as Claude Code's SessionStart
/// hook, a clear's new session included, names the next node to a clear's between nodes, and
/// names the session for the node its loop holds for it
///
/// What a SessionStart hook prints is added to the session's context. So it prints nothing,
/// except after a clear while the loop is between nodes: its node done and its end acted on, and
/// another next. Then it holds a queued node next, or a round of a done node's comments, for the
/// session, as the waiter would, and names it and how to take it, so `next`, or the kickoff reef
/// types, starts it. A wider loop's round or group is named as next, and left to next_task to
/// take. A clear whose loop holds a node not begun yet, or a round, as the waiter holds one
/// before it clears, is told the same. A plan
/// approval's clear, mid-node, is told nothing. A pane with no loop is left as it is. Whenever
/// the repo's skill isn't the one this `reef` writes, as after it updated itself, it says so
/// too, and how to write it again. Last comes the index of the notes the session's plan reads, a
/// line each within a cap, as Claude Code loads its own `MEMORY.md` (C175); a failure to read
/// them is said, and adds nothing.
///
/// The session is named for the node its loop holds for it, once any hold is made, unless it
/// goes by that name already ([`title`]), though Claude Code 2.1.332 takes the name only for a
/// session started, resumed or forked, and the next prompt names one a clear started. A failure
/// to name it is said, and names nothing.
///
/// # Arguments
///
/// * `client` - The service's client
/// * `input` - What the hook was handed on standard input
/// * `cwd` - The session's directory, whose repo holds its skill
/// * `pane` - The pane the session runs in
/// * `pid` - The Claude Code process the session runs in, `CLAUDE_PID`, if it was named
/// * `inbox` - The inbox of a follower of that process, which is told of the session if it
///   exists
/// * `out` - Where the hook's output goes
pub async fn session_start<W: Write>(
    client: &Client,
    input: &str,
    cwd: &Path,
    pane: &Pane,
    pid: Option<u32>,
    inbox: Option<&Path>,
    out: &mut W,
) -> anyhow::Result<()> {
    // what the pane's loop hands the session, if anything
    let handed = handed(client, input, pane, pid, inbox).await?;
    // the index of the notes its plan reads, a failure adding none since the session starts all
    // the same (C175)
    let notes = match recall::for_session(client, cwd, pane).await {
        Ok(notes) => notes,
        Err(error) => {
            eprintln!("reef: listing the notes for the session failed: {error:#}");
            None
        }
    };
    // and the skill, if this `reef` would write it otherwise, before the index, the longest
    let context: Vec<String> = handed
        .into_iter()
        .chain(skill::stale(cwd))
        .chain(notes)
        .collect();
    // the session's name, read once the hand-off made any hold, a failure naming nothing since
    // the session starts all the same
    let named: title::Named = serde_json::from_str(input).unwrap_or_default();
    let title = match title::renamed(client, &named, Some(pane)).await {
        Ok(title) => title,
        Err(error) => {
            eprintln!("reef: naming the session for its node failed: {error:#}");
            None
        }
    };
    if context.is_empty() && title.is_none() {
        out.flush()?;
        return Ok(());
    }
    // added to the session's context, and its name, as Claude Code reads a SessionStart's JSON
    let mut said = serde_json::json!({ "hookEventName": "SessionStart" });
    if !context.is_empty() {
        said["additionalContext"] = serde_json::json!(context.join("\n\n"));
    }
    if let Some(title) = title {
        said["sessionTitle"] = serde_json::json!(title);
    }
    writeln!(out, "{}", serde_json::json!({ "hookSpecificOutput": said }))?;
    Ok(())
}

/// Hands the pane's loop to the session that just started there, returning what to add to the
/// session's context: the next node after a clear between nodes, or the member a pane works, or
/// nothing
///
/// # Arguments
///
/// * `client` - The service's client
/// * `input` - What the hook was handed on standard input
/// * `pane` - The pane the session runs in
/// * `pid` - The Claude Code process the session runs in, `CLAUDE_PID`, if it was named
/// * `inbox` - The inbox of a follower of that process, which is told of the session if it
///   exists
async fn handed(
    client: &Client,
    input: &str,
    pane: &Pane,
    pid: Option<u32>,
    inbox: Option<&Path>,
) -> anyhow::Result<Option<String>> {
    // the session that started
    let started: SessionStarted = serde_json::from_str(input).map_err(|error| {
        anyhow::anyhow!("the SessionStart hook's input doesn't read as Claude Code's: {error}")
    })?;
    // a follower of this process follows the session to its file, whether or not a loop runs
    if let (Some(inbox), Some(transcript)) = (inbox, &started.transcript_path)
        && inbox.exists()
    {
        let moved = follow::Event::Moved {
            claude: started.session_id.clone(),
            transcript: transcript.clone(),
        };
        // best effort: a follower that misses it is no reason for the session not to start
        if let Err(error) = follow::post(inbox, &moved) {
            eprintln!("reef: telling the session's follower it moved failed: {error:#}");
        }
    }
    let edit = LoopEdit::Session {
        session: started.session_id,
        pid,
    };
    let feeding = match edited(client, pane, edit).await? {
        // handed over, or no loop to hand: either way the session goes on
        LoopEdited::Edited { r#loop } => r#loop,
        // a pane with no loop of its own may work a group's member, which it is told of
        LoopEdited::NoLoop { .. } => return member_started(client, pane).await,
        other => return unexpected(pane, other).map(|()| None),
    };
    // only a clear between nodes is told what is next, never a plan approval's mid-node
    if started.source != "clear" {
        return Ok(None);
    }
    let Some(done) = between(&feeding) else {
        // a node held for the session but not begun, as the waiter holds one before it clears
        return held_for(client, &feeding).await;
    };
    // a queued node next, or a round, is held for the session now, as the waiter would hold it,
    // so the name the session is given and the node next_task hands out are the same one
    let loops = client.loops().await?;
    if let Some(Found::Held(held)) = task::waited(client, &feeding, &loops).await?
        && let Some(next) = &held.node
    {
        let round = status_of(client, next).await? == Status::Done;
        return Ok(Some(holds_next(Some(&done), next, round)));
    }
    // else a wider loop's round or group, or nothing, which next_task takes itself
    let Ending::Next { next, round, .. } =
        task::upcoming(client, &feeding, done.clone(), &loops).await?
    else {
        return Ok(None);
    };
    // what comes next: another node, or a round of a done node's open comments
    let coming = match (round, next == done) {
        (false, _) => format!("`{next}` is next"),
        (true, true) => "its open comments come next, in a round of their own".to_string(),
        (true, false) => format!("`{next}`'s open comments come next, in a round of their own"),
    };
    // added to the new session's context
    Ok(Some(format!(
        "reef's loop in this pane is between nodes: `{done}` is done, and {coming}. {TAKE_IT}"
    )))
}

/// What a clear's new session is told of taking the node its loop has next
const TAKE_IT: &str = "When the user says next, or asks for the next node, take it with reef's \
                       next_task tool (`mcp__reef__next_task`, or `reef take` where reef's tools \
                       aren't served), then work it as its reply and the reef skill's loop say: \
                       planned in plan mode, unless the user's preferences ask for auto mode.";

/// What a clear's new session is told of the node its loop holds for it next
///
/// # Arguments
///
/// * `done` - The node whose end the loop acted on last, if any
/// * `next` - The node it holds for the session
/// * `round` - Whether it holds that node, done, for a round of its open comments
///
/// # Examples
///
/// ```
/// use reef::loops::holds_next;
///
/// let done = "reef/central/C135".parse().unwrap();
/// let next = "reef/central/C137".parse().unwrap();
/// assert!(holds_next(Some(&done), &next, false).starts_with(
///     "reef's loop in this pane is between nodes: `reef/central/C135` is done, and it holds \
///      `reef/central/C137` for this session, next. When the user says next"
/// ));
/// assert!(holds_next(None, &next, false)
///     .starts_with("reef's loop in this pane holds `reef/central/C137` for this session, next."));
/// assert!(holds_next(Some(&done), &done, true).starts_with(
///     "reef's loop in this pane is between nodes: `reef/central/C135` is done, and it holds it \
///      again for this session, for a round of its open comments, next."
/// ));
/// ```
pub fn holds_next(done: Option<&NodeName>, next: &NodeName, round: bool) -> String {
    // what it holds: a node, a round of another's comments, or of the one just done
    let holds = match (round, done == Some(next)) {
        (false, _) => format!("`{next}` for this session"),
        (true, false) => format!("`{next}` for this session, for a round of its open comments"),
        (true, true) => "it again for this session, for a round of its open comments".to_string(),
    };
    // where the loop stands: past a node, or holding its first
    let stands = match done {
        Some(done) => format!(
            "reef's loop in this pane is between nodes: `{done}` is done, and it holds {holds}, \
             next"
        ),
        None => format!("reef's loop in this pane holds {holds}, next"),
    };
    // and how to take it
    format!("{stands}. {TAKE_IT}")
}

/// Where a node stands, to do where its plan doesn't say
///
/// # Arguments
///
/// * `client` - The service's client
/// * `node` - The node
async fn status_of(client: &Client, node: &NodeName) -> anyhow::Result<Status> {
    // its status as its plan has it
    let stored = client.node(&node.plan, &node.id).await?;
    Ok(stored.spec.status.unwrap_or_default())
}

/// What to tell a clear's new session of a node its loop holds for it but hasn't handed out yet,
/// as the waiter holds one before it clears the session, or nothing for a loop that doesn't
///
/// # Arguments
///
/// * `client` - The service's client
/// * `feeding` - The pane's loop, not between nodes
async fn held_for(client: &Client, feeding: &Loop) -> anyhow::Result<Option<String>> {
    // a node whose end the loop hasn't acted on
    let Some(node) = &feeding.node else {
        return Ok(None);
    };
    if feeding.acted.as_ref() == Some(node) {
        return Ok(None);
    }
    // not begun yet, or done and held again for a round, since a plan approval's clear mid-node
    // is told nothing
    let round = match status_of(client, node).await? {
        Status::Todo => false,
        Status::Done => true,
        _ => return Ok(None),
    };
    Ok(Some(holds_next(feeding.acted.as_ref(), node, round)))
}

/// What to tell a session that started in a pane working a group's member: which node it works,
/// so the user's `next` takes it, or nothing for a pane working none
///
/// # Arguments
///
/// * `client` - The service's client
/// * `pane` - The pane the session runs in
async fn member_started(client: &Client, pane: &Pane) -> anyhow::Result<Option<String>> {
    // the member this pane joined, if it joined one
    let loops = client.loops().await?;
    let Some((by, member)) = reef_api::loops::member_of(&loops, pane) else {
        return Ok(None);
    };
    // added to the session's context
    Ok(Some(format!(
        "This session works `{}`, a member of the group of reef's loop in {}, in a worktree of \
         its own. When the user says next, or asks for its node, take it with reef's next_task \
         tool (`mcp__reef__next_task`, or `reef take` where reef's tools aren't served), then \
         work it as its reply and the reef skill's loop say: planned in plan mode, unless the \
         user's preferences ask for auto mode.",
        member.node,
        by.pane.describe()
    )))
}

/// The node a loop holds when it is between nodes: running, its node done and that node's end
/// acted on by the Stop hook, which acts only on a node that is done
///
/// A clear's new session, and a start, read it to move on to the next node.
///
/// # Arguments
///
/// * `feeding` - The pane's loop
///
/// # Examples
///
/// ```
/// use reef::loops::between;
/// use reef_api::{Loop, LoopState, Pane};
///
/// let node = Some("reef/central/C61".parse().unwrap());
/// let feeding = Loop {
///     pane: Pane::Claude { pid: 7 },
///     project: "reef".to_string(),
///     plan: None,
///     session: Some("s2".to_string()),
///     node: node.clone(),
///     acted: node.clone(),
///     planned: None,
///     auto: Vec::new(),
///     state: LoopState::Running,
///     version: 5,
///     started_at: 1,
///     width: 1,
///     opens: true,
///     pid: None,
///     members: Vec::new(),
///     started_by: reef_api::Author::default(),
///     changed_by: reef_api::Author::default(),
///     aside: None,
/// };
/// assert_eq!(between(&feeding), node);
/// // mid-node, its node's end not acted on yet, it isn't
/// let mid = Loop { acted: None, ..feeding };
/// assert_eq!(between(&mid), None);
/// ```
pub fn between(feeding: &Loop) -> Option<NodeName> {
    // only a running loop moves on
    if feeding.state != LoopState::Running {
        return None;
    }
    // whose node's end was acted on, so a plan approval's clear mid-node is passed by
    let node = feeding.node.as_ref()?;
    (feeding.acted.as_ref() == Some(node)).then(|| node.clone())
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

/// Fails on an outcome the command didn't ask for, a pane with no loop said plainly
///
/// # Arguments
///
/// * `pane` - The pane the command named
/// * `edited` - What came of it
fn unexpected(pane: &Pane, edited: LoopEdited) -> anyhow::Result<()> {
    match edited {
        LoopEdited::NoLoop { .. } => anyhow::bail!(
            "no loop runs in {}: `! reef start` starts one there",
            pane.describe()
        ),
        other => anyhow::bail!("the service answered {other:?} for the loop in {pane}"),
    }
}

/// What a loop feeds its session: one plan's nodes, or every plan's of its project
///
/// # Arguments
///
/// * `feeding` - The loop
fn feeds(feeding: &Loop) -> String {
    match &feeding.plan {
        Some(plan) => format!("`{}/{plan}`", feeding.project),
        None => format!("every plan of `{}`", feeding.project),
    }
}

/// How many nodes a loop works at once, as a clause after what it feeds, or nothing for one
///
/// # Arguments
///
/// * `feeding` - The loop
fn wide(feeding: &Loop) -> String {
    match feeding.width {
        0 | 1 => String::new(),
        width => format!(", {width} nodes at once"),
    }
}

/// The node a loop holds, as a clause after it, or nothing
///
/// # Arguments
///
/// * `feeding` - The loop
fn holding(feeding: &Loop) -> String {
    match &feeding.node {
        Some(node) => format!(", holding `{node}`"),
        None => String::new(),
    }
}

/// One loop as `ls` lists it: whether it runs, what it feeds, its node, the node it acted on,
/// its session, and who started it and changed it last
///
/// # Arguments
///
/// * `feeding` - The loop
fn listed(feeding: &Loop) -> String {
    let mut parts = vec![
        feeding.state.as_str().to_string(),
        format!("feeding {}", feeds(feeding)),
    ];
    // what it holds, or that it holds nothing
    parts.push(match &feeding.node {
        Some(node) => format!("on `{node}`"),
        None => "on no node".to_string(),
    });
    if feeding.width > 1 {
        let opens = match feeding.opens {
            true => "",
            false => ", opening no panes",
        };
        parts.push(format!("{} at once{opens}", feeding.width));
    }
    // each member of its group, and the session working it if one is
    for member in &feeding.members {
        parts.push(match &member.pane {
            Some(pane) => format!("with `{}` in {pane}", member.node),
            None => format!("with `{}` waiting for a session", member.node),
        });
    }
    if let Some(acted) = &feeding.acted {
        parts.push(format!("acted on `{acted}`'s end"));
    }
    if let Some(session) = &feeding.session {
        parts.push(format!("session {session}"));
    }
    // a paused loop says what pausing means
    if feeding.state == LoopState::Paused && feeding.node.is_some() {
        parts.push("stops once its node is done".to_string());
    }
    // who started it, and who changed it last if that was someone else
    if let Some(started) = crate::history::by_whom("started", &feeding.started_by) {
        parts.push(started);
    }
    if feeding.changed_by != feeding.started_by
        && let Some(changed) = crate::history::by_whom("last changed", &feeding.changed_by)
    {
        parts.push(changed);
    }
    // and last, why reef stepped aside between its nodes, if it did, and what carries on
    if let Some(aside) = &feeding.aside {
        parts.push(aside.told());
    }
    parts.join(", ")
}

#[cfg(test)]
mod tests {
    use super::{Here, handed_off, listed, server_pane};
    use crate::task::Ending;
    use reef_api::{Loop, LoopState, Pane};

    /// An MCP server's pane is its multiplexer's, then `CLAUDE_PID`'s, then its parent's
    #[test]
    fn a_servers_pane_falls_back_to_its_parent() {
        // zellij's pane wins over the parent
        let zellij = |name: &str| match name {
            "ZELLIJ_SESSION_NAME" => Some("reef".to_string()),
            "ZELLIJ_PANE_ID" => Some("0".to_string()),
            _ => None,
        };
        assert_eq!(
            server_pane(zellij, 4242),
            Some(Pane::Zellij {
                session: "reef".to_string(),
                pane: "0".to_string()
            })
        );
        // `CLAUDE_PID` names the process when it is passed
        let named = |name: &str| (name == "CLAUDE_PID").then(|| "7".to_string());
        assert_eq!(server_pane(named, 4242), Some(Pane::Claude { pid: 7 }));
        // else the parent, unless the server was orphaned to init
        assert_eq!(
            server_pane(|_| None, 4242),
            Some(Pane::Claude { pid: 4242 })
        );
        assert_eq!(server_pane(|_| None, 1), None);
    }

    /// A pane named is that one with no session, and this process's own comes with the session
    /// Claude Code named, or with none
    #[test]
    fn here_is_the_pane_named_or_this_ones() {
        // a session and a pane in the environment
        let env = |name: &str| match name {
            "CLAUDE_PID" => Some("4242".to_string()),
            "CLAUDE_CODE_SESSION_ID" => Some("s1".to_string()),
            _ => None,
        };
        let own = Here::find(None, env).unwrap();
        assert_eq!(own.pane, Pane::Claude { pid: 4242 });
        assert_eq!(own.session.as_deref(), Some("s1"));
        assert_eq!(own.pid, Some(4242));
        // a pane named never takes this process's session or process
        let named = Here::find(Some("tmux:/tmp/t:%1"), env).unwrap();
        assert_eq!((named.session, named.pid), (None, None));
        // a key that names no pane, and no pane at all, are refused saying what to do
        assert!(Here::find(Some("nowhere"), env).is_err());
        let error = Here::find(None, |_| None).err().unwrap();
        assert!(error.to_string().contains("`! reef start`"), "{error}");
    }

    /// A start between nodes in its session's own zellij pane starts the injector once, handed
    /// the session and its process, while one with no multiplexer, or naming a pane, starts none
    /// and says `/clear`, then `next`
    #[test]
    fn a_start_between_nodes_says_who_clears() {
        let next = Ending::Next {
            done: "reef/central/C61".parse().unwrap(),
            next: "reef/central/C71".parse().unwrap(),
            round: false,
        };
        // a session in zellij, as Claude Code runs `! reef start` there
        let zellij = |name: &str| match name {
            "ZELLIJ_SESSION_NAME" => Some("work".to_string()),
            "ZELLIJ_PANE_ID" => Some("3".to_string()),
            "CLAUDE_PID" => Some("4242".to_string()),
            "CLAUDE_CODE_SESSION_ID" => Some("s1".to_string()),
            _ => None,
        };
        let here = Here::find(None, zellij).unwrap();
        let mut started = Vec::new();
        let said = handed_off(&next, &here, |order| {
            started.push(order.args().join(" "));
            Ok(())
        })
        .unwrap();
        // holding the next node before it clears, so the kickoff names the session for it
        assert_eq!(
            started,
            vec![
                "hook clear --pane zellij:work:3 --session s1 --pid 4242 --holds reef/central/C61 \
                 --acted reef/central/C61 --clear --wait"
            ]
        );
        assert!(said.contains("reef clears the context"), "{said}");
        // a session with no multiplexer is the user's to clear
        let bare = |name: &str| match name {
            "CLAUDE_PID" => Some("4242".to_string()),
            "CLAUDE_CODE_SESSION_ID" => Some("s1".to_string()),
            _ => None,
        };
        let here = Here::find(None, bare).unwrap();
        let said = handed_off(&next, &here, |_| unreachable!()).unwrap();
        assert_eq!(
            said,
            "`reef/central/C61` is done. `reef/central/C71` is next: `/clear`, then say `next`"
        );
        // as is a zellij pane named from elsewhere, whose session isn't known
        let here = Here::find(Some("zellij:work:3"), zellij).unwrap();
        let said = handed_off(&next, &here, |_| unreachable!()).unwrap();
        assert!(said.ends_with("`/clear`, then say `next`"), "{said}");
    }

    /// A loop is listed by its state, what it feeds, its node, what it acted on and its session
    #[test]
    fn loops_list_where_they_are() {
        // a paused loop of one plan, on a node, having acted on another
        let paused = Loop {
            changed_by: reef_api::Author::default(),
            started_by: reef_api::Author::default(),
            pane: Pane::Claude { pid: 1 },
            project: "reef".to_string(),
            plan: Some("central".to_string()),
            session: Some("s1".to_string()),
            node: Some("reef/central/C39".parse().unwrap()),
            acted: Some("reef/central/C37".parse().unwrap()),
            planned: None,
            auto: Vec::new(),
            state: LoopState::Paused,
            version: 3,
            started_at: 1,
            width: 1,
            opens: true,
            pid: None,
            members: Vec::new(),
            aside: None,
        };
        assert_eq!(
            listed(&paused),
            "paused, feeding `reef/central`, on `reef/central/C39`, acted on \
             `reef/central/C37`'s end, session s1, stops once its node is done"
        );
        // a running one spanning the project, holding nothing
        let running = Loop {
            plan: None,
            session: None,
            node: None,
            acted: None,
            planned: None,
            auto: Vec::new(),
            state: LoopState::Running,
            ..paused
        };
        assert_eq!(
            listed(&running),
            "running, feeding every plan of `reef`, on no node"
        );
        // a group, one member joined and one waiting, from a loop that opens no panes
        let grouped = Loop {
            width: 3,
            opens: false,
            node: Some("reef/central/C40".parse().unwrap()),
            members: vec![
                reef_api::Member {
                    node: "reef/central/C41".parse().unwrap(),
                    pane: Some(Pane::Claude { pid: 9 }),
                },
                reef_api::Member {
                    node: "reef/central/C42".parse().unwrap(),
                    pane: None,
                },
            ],
            ..running.clone()
        };
        assert_eq!(
            listed(&grouped),
            "running, feeding every plan of `reef`, on `reef/central/C40`, 3 at once, opening \
             no panes, with `reef/central/C41` in claude:9, with `reef/central/C42` waiting for \
             a session"
        );
        // a loop between nodes that reef stepped aside from says why, last, and what carries on
        let aside = Loop {
            node: Some("reef/central/C40".parse().unwrap()),
            acted: Some("reef/central/C40".parse().unwrap()),
            aside: Some(reef_api::Aside {
                why: "waited 10 minutes on a draft in the input box".to_string(),
                at: 1,
            }),
            ..running
        };
        assert_eq!(
            listed(&aside),
            "running, feeding every plan of `reef`, on `reef/central/C40`, acted on \
             `reef/central/C40`'s end, reef stepped aside: waited 10 minutes on a draft in the \
             input box; `/clear` and `next`, or `! reef start`, carry on"
        );
    }
}
