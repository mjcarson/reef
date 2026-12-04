//! reef's hooks for git and Claude Code: a node's draft kept current while it is worked on, and
//! sealed once it is done
//!
//! ```text
//! reef hook post-commit          # git: ingest the commit, stamp its docs' ties, draft the node this worktree is on, unless mid-rebase
//! reef hook post-rewrite <KIND>  # git: the same once a rebase ends; an amend is post-commit's
//! reef hook post-merge [SQUASH]  # git: ingest the commit a merge or a pull left
//! reef hook post-tool-use        # Claude Code, after reef's status tool: draft a node marked done
//! reef hook pre-tool-use         # Claude Code, before a tool: hold a node's writes until it is planned
//! reef hook permission-request   # Claude Code, asked for next_task: allow it, in the node's mode
//! reef hook stop [--pane KEY]    # Claude Code: seal the node done here, and end the loop's node
//! reef hook clear ...            # Stop's, in the background: clear the session, ask for the next
//! reef hook worktree-create      # Claude Code, for `claude -w <id>`: the node's worktree, started
//! reef hook worktree-remove      # Claude Code: a last draft, then the worktree, its branch kept
//! ```
//!
//! - **git's hooks keep the draft current.** post-commit drafts the node the worktree is on
//!   after each commit, an amend's included, in whichever worktree it runs, since git runs the
//!   repo's common hooks in every one. A rebase runs post-commit for each pick with HEAD half
//!   built, so it skips mid-rebase, and post-rewrite drafts once the rebase ends.
//! - **git's hooks ingest every commit's code** (C186), whatever node the worktree is on, a
//!   merge's too, and a fast-forward's or a pull's by post-merge, which makes no commit, so the
//!   service keeps each branch's newest code ([`crate::code`]). A rebase's picks are skipped, and
//!   post-rewrite ingests its end. An ingest that fails is said, and never stops the draft.
//! - **post-commit stamps the repo docs a commit changed** (C187): each `.md` file whose text
//!   differs from the first parent's and holds or held a `code:` link has its sections' ties
//!   resolved against the commit and sent to the project's only plan, or the one the checkout
//!   picks ([`crate::tie`]). A link that resolves to no item is said and left out, and a stamp
//!   that fails is said; neither stops the commit or the draft.
//! - **A merge commit is no node's work.** It brings in someone else's: what the base branch
//!   brought in is carried at the next capture, and a group's member merged back after its group
//!   is that member's. So post-commit drafts nothing for one, which would otherwise show a done
//!   node's next revision holding its group's other work.
//! - **So does marking a node done.** Claude marks a node done before it commits, so PostToolUse
//!   on reef's status tool drafts the node it marked done, uncommitted work and all, when the
//!   worktree is on it.
//! - **Every node is planned in plan mode** (C134), **unless its user prefers auto mode**
//!   (C136). PreToolUse on next_task asks for it while it would hand out a node the session
//!   isn't in the mode for: a node to plan whose plan wasn't put up for approval yet, outside
//!   plan mode, or a node worked in auto mode, outside auto mode. PermissionRequest allows it
//!   with a `setMode` update, so the session is in the node's mode once it is taken, whatever
//!   Claude chooses ([`task::to_work`]). Claude Code draws the permission dialog while
//!   PermissionRequest runs, and the first answer wins (C154), so PreToolUse leaves what it found
//!   under the session's id, and PermissionRequest answers from it at once, asking the service
//!   only when no fresh record is there. ExitPlanMode in plan mode marks the plan on the loop
//!   ([`task::mark_planned`]), and until then PreToolUse refuses a planned node's writes outside
//!   plan mode ([`task::unplanned`]): Bash, file edits, and reef's tools that write. A node
//!   worked in auto mode has no plan to wait for. A session whose mode Claude Code doesn't name,
//!   a service that doesn't answer, or one that keeps no plan marks holds nothing back.
//! - **Stop seals.** Only Stop sees everything after the mark, such as the plan's export and its
//!   commit, so once the node the worktree is on is done, Stop seals its draft, or takes its
//!   first revision if it has none. A round of fixes after that leaves a draft of its own, which
//!   the next Stop seals as a revision of its own.
//! - **Stop ends the loop's node once.** Once the node the pane's loop holds is done, Stop acts
//!   on its end once ([`task::ended`]), telling the user what is next, that the loop is paused,
//!   or that nothing else is ready, as a `systemMessage`, since Claude Code shows the user a
//!   Stop's output only as JSON. Mid-node Claude is waiting on the user, so Stop says nothing.
//! - **Stop holds a done node's turn open once for its background work** (C155). A background
//!   shell or monitor still running keeps Claude Code busy, and the injector waits on it, so at
//!   a node's end with one running, as its transcript shows ([`background`]), Stop blocks the
//!   turn's end, naming each task, and tells Claude to stop it or wait for it. It blocks only
//!   then, since Claude Code shows a block as a problem, and only once: `stop_hook_active` is
//!   true on the turn a block continues, so the next Stop acts on the end whatever still runs.
//! - **And for the sections tied to code it changed** (C189). At the same end, a section whose
//!   tie watches an item the node's diff changed, and that wasn't edited or confirmed since
//!   ([`tie::untended`]), is named with what clears it, beside any background work, in the one
//!   block. The next Stop moves on whatever is left, which stays flagged for people, and
//!   sections that can't be read are said, holding nothing.
//! - **Then it clears between nodes.** With another node next in a zellij or tmux pane, Stop
//!   starts the injector in the background ([`crate::clear`]), which types `/clear` and the
//!   next node's kickoff into the pane once Claude is idle and its input box empty. Anywhere
//!   else, or if the injector can't start, the user types `/clear` and `next`.
//! - **A group's last Stop clears the loop's pane.** For a loop wider than one node, each
//!   node's Stop, the loop's own or a member's, says what the group still waits on, and the one
//!   that finds it all done ends the group. It clears the loop's own pane, with the session and
//!   Claude Code process the loop keeps, wherever that Stop ran.
//! - **reef makes a node's worktree.** WorktreeCreate replaces Claude Code's own `git worktree
//!   add`, so `claude -w <id>` gets `.claude/worktrees/<id>` on `reef/<id>`, with the node
//!   started there and the session's pane joined to it where it is a loop's member
//!   ([`crate::worktree`]). Its standard output is the worktree's path alone, as Claude Code
//!   reads it, so everything else it says goes to standard error. A name that is no node gets
//!   a worktree as Claude Code would make it, on `worktree-<name>`. WorktreeRemove takes a last
//!   draft of the node, then removes the worktree, never forced, keeping its branch.
//! - **Nothing to do is no failure.** A directory outside git or outside every project, a
//!   worktree no node was started in, or a node marked something other than done: the hook says
//!   nothing and succeeds. A capture that fails, or a service that doesn't answer, is an error,
//!   which git ignores and Claude Code shows without stopping.
//! - **Each line it prints starts `reef:`**, since git shows it among a commit's own output.

use reef_api::loops::member_of;
use reef_api::{Pane, RecordDecisions, Via, WorkMode, WorkRecord};
use reef_model::{NodeName, Status};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::io::Write;
use std::path::{Path, PathBuf};

use crate::background;
use crate::capture::{Keep, Report, capture_record, seal_if_done};
use crate::clear::{self, Clear};
use crate::client::Client;
use crate::code;
use crate::decisions;
use crate::git::Checkout;
use crate::work::parse_status;
use crate::{task, tie, worktree};

/// What Claude Code hands PostToolUse: the tool that ran, what it was called with, and where
#[derive(Debug, Deserialize)]
struct ToolUsed {
    /// The session's working directory
    #[serde(default)]
    cwd: Option<PathBuf>,
    /// The tool, such as `mcp__reef__status`
    tool_name: String,
    /// What it was called with
    #[serde(default)]
    tool_input: serde_json::Value,
}

/// What Claude Code hands PreToolUse and PermissionRequest: the tool asked for, in which mode,
/// and where
#[derive(Debug, Deserialize)]
struct ToolAsked {
    /// The session's working directory
    #[serde(default)]
    cwd: Option<PathBuf>,
    /// The tool, such as `Write` or `mcp__reef__next_task`
    tool_name: String,
    /// The session's permission mode, such as `plan` or `auto`, if Claude Code named it
    #[serde(default)]
    permission_mode: Option<String>,
    /// The session's id, which names the record PreToolUse leaves for PermissionRequest
    #[serde(default)]
    session_id: Option<String>,
    /// The tool call's id, which PreToolUse is handed and PermissionRequest, as of Claude Code
    /// 2.1.332, isn't
    #[serde(default)]
    tool_use_id: Option<String>,
}

/// How long, in milliseconds, what PreToolUse found stays fresh enough for PermissionRequest to
/// answer from
const ASKED_FOR: u64 = 10_000;

/// What PreToolUse found next_task would hand out, left for the PermissionRequest that follows it
///
/// Claude Code draws the permission dialog while PermissionRequest runs, and the first answer
/// wins, so PermissionRequest answers from this at once rather than asking the service again.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct AskedFor {
    /// The node next_task would hand out
    node: NodeName,
    /// The mode it is worked in
    mode: WorkMode,
    /// The pane the session runs in
    pane: Pane,
    /// The tool call PreToolUse was asked about, if Claude Code named it
    tool_use_id: Option<String>,
    /// When PreToolUse found it, in milliseconds since the epoch
    at: u64,
}

/// Where a session's record of what PreToolUse found is kept, if its id is safe as a file's name
///
/// # Arguments
///
/// * `dir` - The directory records are kept in
/// * `session` - The session's id
fn asked_path(dir: &Path, session: &str) -> Option<PathBuf> {
    // only an id of letters, digits, dashes and underscores names a file in the directory
    let safe = !session.is_empty()
        && session
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
    safe.then(|| dir.join(format!("{session}.json")))
}

/// Leaves what PreToolUse found for the session's PermissionRequest, written whole or not at all
///
/// # Arguments
///
/// * `dir` - The directory records are kept in, made if it isn't there
/// * `session` - The session's id
/// * `found` - What PreToolUse found
fn leave_asked(dir: &Path, session: &str, found: &AskedFor) -> anyhow::Result<()> {
    // a session id that can't name a file leaves nothing
    let path = asked_path(dir, session)
        .ok_or_else(|| anyhow::anyhow!("the session's id `{session}` can't name a file"))?;
    std::fs::create_dir_all(dir)?;
    // written beside it, then renamed over it, so a reader never sees half of it
    let temp = dir.join(format!("{session}.json.{}", std::process::id()));
    std::fs::write(&temp, serde_json::to_vec(found)?)?;
    std::fs::rename(&temp, &path)?;
    Ok(())
}

/// Takes what PreToolUse left for the session, if it is fresh and was found for this call: the
/// mode to put the session in. The record is gone once read, whether it was used or not
///
/// # Arguments
///
/// * `dir` - The directory records are kept in
/// * `session` - The session's id
/// * `pane` - The pane the session runs in
/// * `tool_use_id` - The tool call PermissionRequest was asked about, if Claude Code named it
/// * `now` - The time, in milliseconds since the epoch
fn take_asked(
    dir: &Path,
    session: &str,
    pane: &Pane,
    tool_use_id: Option<&str>,
    now: u64,
) -> Option<WorkMode> {
    // the session's record, read once and then removed
    let path = asked_path(dir, session)?;
    let read = std::fs::read(&path).ok()?;
    let _ = std::fs::remove_file(&path);
    let found: AskedFor = serde_json::from_slice(&read).ok()?;
    // only a fresh one, for this pane, and for this call where both name one
    let fresh = now.saturating_sub(found.at) < ASKED_FOR;
    let call = match (found.tool_use_id.as_deref(), tool_use_id) {
        (Some(left), Some(asked)) => left == asked,
        _ => true,
    };
    (fresh && found.pane == *pane && call).then_some(found.mode)
}

/// Forgets what PreToolUse left for the session, so a record it no longer stands by is never
/// answered from
///
/// # Arguments
///
/// * `dir` - The directory records are kept in
/// * `session` - The session's id
fn forget_asked(dir: &Path, session: &str) -> anyhow::Result<()> {
    // an id that can't name a file has nothing to forget
    let Some(path) = asked_path(dir, session) else {
        return Ok(());
    };
    match std::fs::remove_file(&path) {
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(error.into()),
        _ => Ok(()),
    }
}

/// Leaves what PreToolUse found for PermissionRequest, or forgets any record when it found
/// nothing to ask for; one it can't write is said on standard error, and holds nothing back
///
/// # Arguments
///
/// * `records` - The directory records are kept in, if this reef keeps them
/// * `asked_now` - What Claude Code handed PreToolUse
/// * `found` - What it found, if anything
fn note_asked(records: Option<&Path>, asked_now: &ToolAsked, found: Option<&AskedFor>) {
    // nothing is kept with no directory, or for a session Claude Code didn't name
    let (Some(dir), Some(session)) = (records, asked_now.session_id.as_deref()) else {
        return;
    };
    let noted = match found {
        Some(found) => leave_asked(dir, session, found),
        None => forget_asked(dir, session),
    };
    if let Err(error) = noted {
        eprintln!("reef: PermissionRequest will ask the service itself, since {error:#}");
    }
}

/// What a tool asked for is to reef's hooks that hold a node's writes until it is planned
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Asked {
    /// ExitPlanMode, which puts a plan up for the user's approval
    Plan,
    /// reef's next_task, which may hand out a node to plan
    Take,
    /// A tool that writes: a command, a file's edit, or one of reef's tools that writes
    Write,
    /// Anything else, which is never held back
    Other,
}

/// The tools Claude Code runs that write, which a node's plan comes before
const WRITERS: &[&str] = &["Bash", "Edit", "Write", "MultiEdit", "NotebookEdit"];

/// Sorts a tool for the hooks that hold a node's writes until it is planned
///
/// reef's tools are known by name under whatever name their server was given, as PostToolUse
/// knows its status tool, and its tools marked `readOnlyHint` are never held back.
///
/// # Arguments
///
/// * `tool` - The tool's name, as Claude Code hands it
///
/// # Examples
///
/// ```
/// use reef::hook::{Asked, asked};
///
/// assert_eq!(asked("ExitPlanMode"), Asked::Plan);
/// assert_eq!(asked("mcp__reef__next_task"), Asked::Take);
/// assert_eq!(asked("Bash"), Asked::Write);
/// assert_eq!(asked("mcp__reef__status"), Asked::Write);
/// assert_eq!(asked("mcp__reef__get"), Asked::Other);
/// // a search only reads, so a plan not yet approved holds it back no more than a read (C171)
/// assert_eq!(asked("mcp__reef__search"), Asked::Other);
/// // and so does a grep (C172)
/// assert_eq!(asked("mcp__reef__grep"), Asked::Other);
/// assert_eq!(asked("Read"), Asked::Other);
/// ```
pub fn asked(tool: &str) -> Asked {
    // Claude Code's own tools first
    if tool == "ExitPlanMode" {
        return Asked::Plan;
    }
    if WRITERS.contains(&tool) {
        return Asked::Write;
    }
    // then an MCP server's tool, by the name after its server's
    let Some((_, name)) = tool
        .strip_prefix("mcp__")
        .and_then(|rest| rest.split_once("__"))
    else {
        return Asked::Other;
    };
    if name == "next_task" {
        return Asked::Take;
    }
    // one of reef's tools that doesn't only read
    let reefs = crate::mcp::tool_names().iter().any(|known| known == name);
    let reads = crate::mcp::read_only_tools()
        .iter()
        .any(|known| known == name);
    match reefs && !reads {
        true => Asked::Write,
        false => Asked::Other,
    }
}

/// What PreToolUse prints to refuse a write for a node whose plan wasn't put up for approval
///
/// # Arguments
///
/// * `node` - The node the session works
fn held_back(node: &NodeName) -> serde_json::Value {
    let reason = format!(
        "reef's loop holds `{node}` for this session, and its plan hasn't been put up for the \
         user's approval yet, so nothing is written for it before then. Enter plan mode with \
         EnterPlanMode, plan `{node}`, and exit plan mode with ExitPlanMode for the user's \
         approval, then carry on."
    );
    serde_json::json!({
        "hookSpecificOutput": {
            "hookEventName": "PreToolUse",
            "permissionDecision": "deny",
            "permissionDecisionReason": reason,
        }
    })
}

/// What PreToolUse prints to have next_task asked for, so PermissionRequest can allow it in
/// the mode the node is worked in
///
/// # Arguments
///
/// * `node` - The node next_task would hand out
/// * `mode` - The mode it is worked in
fn asked_for(node: &NodeName, mode: WorkMode) -> serde_json::Value {
    // planned in plan mode, or worked in auto mode as the user prefers
    let reason = match mode {
        WorkMode::Plan => format!("reef puts this session in plan mode to plan `{node}`"),
        WorkMode::Auto => {
            format!("reef puts this session in auto mode to work `{node}`, as your preferences ask")
        }
    };
    serde_json::json!({
        "hookSpecificOutput": {
            "hookEventName": "PreToolUse",
            "permissionDecision": "ask",
            "permissionDecisionReason": reason,
        }
    })
}

/// What PermissionRequest prints to allow next_task and put the session in the mode its node
/// is worked in
///
/// # Arguments
///
/// * `mode` - The mode, plan mode or auto mode
fn allowed_working(mode: WorkMode) -> serde_json::Value {
    serde_json::json!({
        "hookSpecificOutput": {
            "hookEventName": "PermissionRequest",
            "decision": {
                "behavior": "allow",
                "updatedPermissions": [
                    { "type": "setMode", "mode": mode.claude(), "destination": "session" }
                ],
            },
        }
    })
}

/// Claude Code's PreToolUse: marks a plan put up for approval in plan mode on the loop, has
/// next_task asked for while it would hand out a node to plan, and refuses a write for the node
/// the session works while its plan isn't up yet, outside plan mode; anything else, it lets by
///
/// # Arguments
///
/// * `client` - The service's client
/// * `cwd` - The working directory, unless the input names the session's
/// * `input` - The event Claude Code handed the hook, as JSON
/// * `pane` - The pane the session runs in, if it could be found
/// * `records` - Where what it finds next_task would hand out is left for PermissionRequest
/// * `out` - Where the hook's answer goes, which Claude Code reads as JSON
pub async fn pre_tool_use<W: Write>(
    client: &Client,
    cwd: &Path,
    input: &str,
    pane: Option<&Pane>,
    records: Option<&Path>,
    out: &mut W,
) -> anyhow::Result<()> {
    // the tool asked for, and the session's mode
    let asked_now: ToolAsked = serde_json::from_str(input)
        .map_err(|error| anyhow::anyhow!("PreToolUse's input doesn't read as one: {error}"))?;
    // a session in no pane has no loop to hold work for
    let Some(pane) = pane else {
        return Ok(());
    };
    let planning = asked_now.permission_mode.as_deref() == Some("plan");
    // a mode Claude Code didn't name is never taken for plan mode or another
    let known = asked_now.permission_mode.is_some();
    let dir = asked_now.cwd.as_deref().unwrap_or(cwd);
    match asked(&asked_now.tool_name) {
        // a plan put up in plan mode is marked on the loop, so the node's writes may follow it
        Asked::Plan if planning => {
            task::mark_planned(client, pane).await?;
        }
        // next_task is asked for while it would hand out a node the session isn't in the mode
        // for: one to plan outside plan mode, or one worked in auto mode outside auto mode
        Asked::Take => {
            // a mode Claude Code didn't name asks for nothing
            let found = match known {
                true => lenient(task::to_work(client, dir, pane).await),
                false => None,
            };
            let found = found
                .filter(|(_, mode)| asked_now.permission_mode.as_deref() != Some(mode.claude()))
                .map(|(node, mode)| AskedFor {
                    node,
                    mode,
                    pane: pane.clone(),
                    tool_use_id: asked_now.tool_use_id.clone(),
                    at: crate::run::now_ms(),
                });
            // what it found is left for PermissionRequest, and a stale record forgotten
            note_asked(records, &asked_now, found.as_ref());
            if let Some(found) = found {
                writeln!(out, "{}", asked_for(&found.node, found.mode))?;
            }
        }
        // and a write waits for the plan of the node the session works
        Asked::Write if known && !planning => {
            if let Some(node) = lenient(task::unplanned(client, pane).await) {
                writeln!(out, "{}", held_back(&node))?;
            }
        }
        // anything else, or any tool in plan mode, which holds writes back itself
        _ => {}
    }
    Ok(())
}

/// Claude Code's PermissionRequest: allows next_task, putting the session in plan mode or auto
/// mode, while it would hand out a node to plan or one worked in auto mode; anything else is left
/// to the dialog
///
/// Claude Code draws the dialog while this runs, and takes whichever answer comes first, so it
/// answers from what PreToolUse left, with no round trip to the service, where that is fresh.
///
/// # Arguments
///
/// * `client` - The service's client
/// * `cwd` - The working directory, unless the input names the session's
/// * `input` - The event Claude Code handed the hook, as JSON
/// * `pane` - The pane the session runs in, if it could be found
/// * `records` - Where PreToolUse left what it found next_task would hand out
/// * `out` - Where the hook's answer goes, which Claude Code reads as JSON
pub async fn permission_request<W: Write>(
    client: &Client,
    cwd: &Path,
    input: &str,
    pane: Option<&Pane>,
    records: Option<&Path>,
    out: &mut W,
) -> anyhow::Result<()> {
    // the tool asked for, which must be next_task, in a pane
    let asked_now: ToolAsked = serde_json::from_str(input).map_err(|error| {
        anyhow::anyhow!("PermissionRequest's input doesn't read as one: {error}")
    })?;
    let Some(pane) = pane else {
        return Ok(());
    };
    if asked(&asked_now.tool_name) != Asked::Take {
        return Ok(());
    }
    // what PreToolUse found and left for this call answers at once, where it is fresh
    if let (Some(dir), Some(session)) = (records, asked_now.session_id.as_deref()) {
        let tool_use_id = asked_now.tool_use_id.as_deref();
        if let Some(mode) = take_asked(dir, session, pane, tool_use_id, crate::run::now_ms()) {
            writeln!(out, "{}", allowed_working(mode))?;
            return Ok(());
        }
    }
    // else it is allowed, in the node's mode, only while the service says it would hand out a
    // node to put a mode on
    let dir = asked_now.cwd.as_deref().unwrap_or(cwd);
    if let Some((_, mode)) = lenient(task::to_work(client, dir, pane).await) {
        writeln!(out, "{}", allowed_working(mode))?;
    }
    Ok(())
}

/// What asking the service found, or none where it couldn't say, which holds nothing back: said
/// on standard error, which Claude Code keeps in the session's transcript
///
/// # Arguments
///
/// * `found` - What asking the service came to
fn lenient<T>(found: anyhow::Result<Option<T>>) -> Option<T> {
    match found {
        Ok(node) => node,
        Err(error) => {
            eprintln!("reef: holding nothing back, since the service couldn't say: {error:#}");
            None
        }
    }
}

/// What reef's status tool is called with
#[derive(Debug, Deserialize)]
struct StatusSet {
    /// The node's id
    id: String,
    /// The status it was set to
    status: String,
    /// The plan it is in, if the call named one
    #[serde(default)]
    plan: Option<String>,
}

/// What Claude Code hands WorktreeCreate: the worktree's name, and where the session is
#[derive(Debug, Deserialize)]
struct WorktreeAsked {
    /// The name `claude -w` or EnterWorktree was given
    name: String,
    /// The session's working directory, which the worktree is made from
    #[serde(default)]
    cwd: Option<PathBuf>,
}

/// What Claude Code hands WorktreeRemove: the worktree it is done with
#[derive(Debug, Deserialize)]
struct WorktreeDone {
    /// The worktree's root
    worktree_path: PathBuf,
}

/// What Claude Code hands Stop: the session, and where it is
#[derive(Debug, Deserialize)]
struct Stopped {
    /// The session that stopped, which the injector clears
    #[serde(default)]
    session_id: Option<String>,
    /// The session's working directory
    #[serde(default)]
    cwd: Option<PathBuf>,
    /// The session's transcript, which its decisions and background work are read from
    #[serde(default)]
    transcript_path: Option<PathBuf>,
    /// Whether a Stop hook kept this turn going, as it does on the turn a block continues
    #[serde(default)]
    stop_hook_active: bool,
}

/// What Claude Code hands SessionEnd: the session's transcript, and where it was
#[derive(Debug, Deserialize)]
struct Ended {
    /// The session's working directory
    #[serde(default)]
    cwd: Option<PathBuf>,
    /// The session's transcript, which its decisions are read from
    #[serde(default)]
    transcript_path: Option<PathBuf>,
}

/// Ingests a commit's code, then drafts the node the worktree is on, unless a rebase is under
/// way, and drafts nothing for a merge
///
/// # Arguments
///
/// * `client` - The service's client
/// * `cwd` - The working directory, which git runs its hooks at the worktree's root in
/// * `out` - Where to print what came of it
pub async fn post_commit<W: Write>(client: &Client, cwd: &Path, out: &mut W) -> anyhow::Result<()> {
    // a directory outside git has no node's work in it
    let Some(checkout) = open(cwd) else {
        return Ok(());
    };
    // a rebase's picks are half built, so only its end is ingested and drafted, by post-rewrite
    if checkout.rebasing() {
        return Ok(());
    }
    // every commit's code is kept, a merge's too
    ingest(client, &checkout, out).await?;
    // and the repo docs it changed have their ties stamped again (C187)
    stamp_docs(client, &checkout, out).await?;
    // but a merge brings in work that isn't the node's
    if checkout.head_merges()? {
        return Ok(());
    }
    draft(client, &checkout, out).await
}

/// Ingests the commit a merge or a pull left, a fast-forward's included, which makes no commit
/// for post-commit to see
///
/// # Arguments
///
/// * `client` - The service's client
/// * `cwd` - The working directory, which git runs its hooks at the worktree's root in
/// * `out` - Where to print what came of it
pub async fn post_merge<W: Write>(client: &Client, cwd: &Path, out: &mut W) -> anyhow::Result<()> {
    // a directory outside git has no code to keep
    let Some(checkout) = open(cwd) else {
        return Ok(());
    };
    ingest(client, &checkout, out).await
}

/// Ingests a checkout's HEAD into its project's code, saying so if it fails, which leaves the
/// hook's other work to go on
///
/// # Arguments
///
/// * `client` - The service's client
/// * `checkout` - The checkout the hook runs in
/// * `out` - Where to say it failed
async fn ingest<W: Write>(client: &Client, checkout: &Checkout, out: &mut W) -> anyhow::Result<()> {
    // an ingest says nothing when it works, since it runs on every commit
    if let Err(error) = code::ingest_checkout(client, checkout).await {
        writeln!(out, "reef: code ingest: {error:#}")?;
    }
    Ok(())
}

/// Stamps the ties of each repo doc a commit changed again, saying so if it fails, which leaves
/// the hook's other work to go on (C187)
///
/// # Arguments
///
/// * `client` - The service's client
/// * `checkout` - The checkout the hook runs in
/// * `out` - Where to say what didn't resolve, or that it failed
async fn stamp_docs<W: Write>(
    client: &Client,
    checkout: &Checkout,
    out: &mut W,
) -> anyhow::Result<()> {
    // a stamp says nothing when it works, since it runs on every commit
    if let Err(error) = tie::stamp_docs(client, checkout, out).await {
        writeln!(out, "reef: doc ties: {error:#}")?;
    }
    Ok(())
}

/// Ingests the commit and drafts the node the worktree is on once a rebase has rewritten its
/// commits
///
/// An amend runs post-commit too, which drafted it already, so only a rebase drafts here.
///
/// # Arguments
///
/// * `client` - The service's client
/// * `cwd` - The working directory, which git runs its hooks at the worktree's root in
/// * `kind` - What rewrote the commits, as git passes it: `rebase` or `amend`
/// * `out` - Where to print what came of it
pub async fn post_rewrite<W: Write>(
    client: &Client,
    cwd: &Path,
    kind: &str,
    out: &mut W,
) -> anyhow::Result<()> {
    // an amend was post-commit's
    if kind != "rebase" {
        return Ok(());
    }
    let Some(checkout) = open(cwd) else {
        return Ok(());
    };
    // the rebased commit's code, then the node's draft
    ingest(client, &checkout, out).await?;
    draft(client, &checkout, out).await
}

/// Drafts the node reef's status tool marked done, if the worktree is on it
///
/// # Arguments
///
/// * `client` - The service's client
/// * `cwd` - The working directory, unless the input names the session's
/// * `input` - The event Claude Code handed the hook, as JSON
/// * `out` - Where to print what came of it
pub async fn post_tool_use<W: Write>(
    client: &Client,
    cwd: &Path,
    input: &str,
    out: &mut W,
) -> anyhow::Result<()> {
    // only a status set to done, by reef's status tool, marks a node done
    let used: ToolUsed = serde_json::from_str(input)
        .map_err(|error| anyhow::anyhow!("PostToolUse's input doesn't read as one: {error}"))?;
    let Some(set) = marked_done(&used) else {
        return Ok(());
    };
    let dir = used.cwd.as_deref().unwrap_or(cwd);
    let Some(checkout) = open(dir) else {
        return Ok(());
    };
    // the node marked must be the one this worktree is on, or this worktree holds none of it
    let Some(record) = on_node(client, &checkout).await? else {
        return Ok(());
    };
    // a plan named alone, or in full as the tools take it too
    let named = record.node.id == set.id
        && set.plan.as_ref().is_none_or(|plan| {
            *plan == record.node.plan.plan || *plan == record.node.plan.to_string()
        });
    if !named {
        return Ok(());
    }
    let mut said = Vec::new();
    capture_record(
        client,
        &checkout,
        &record,
        Keep::Draft,
        Report::Line,
        &mut said,
    )
    .await?;
    prefixed(&said, out)
}

/// Seals the node the worktree is on once it is done, its draft or its first revision if it has
/// none, then acts once on the end of the node the pane's loop holds, starting the injector
/// that clears the session when another node is next and the pane can be typed into
///
/// A node done while the session's background work still runs has its turn held open once
/// first, with a block telling Claude to stop that work, and its end acted on at the next Stop.
///
/// # Arguments
///
/// * `client` - The service's client
/// * `cwd` - The working directory, unless the input names the session's
/// * `input` - The event Claude Code handed the hook, as JSON
/// * `pane` - The pane the session runs in, if it could be found
/// * `pid` - The Claude Code process the session runs in, `CLAUDE_PID`, if it was named
/// * `spawn` - Starts the injector in the background, as [`crate::clear::spawn`] does
/// * `out` - Where to print what came of it
pub async fn stop<W, S>(
    client: &Client,
    cwd: &Path,
    input: &str,
    pane: Option<&Pane>,
    pid: Option<u32>,
    spawn: S,
    out: &mut W,
) -> anyhow::Result<()>
where
    W: Write,
    S: FnOnce(&Clear) -> anyhow::Result<()>,
{
    // the session's directory, which its worktree is found from
    let stopped: Stopped = serde_json::from_str(input)
        .map_err(|error| anyhow::anyhow!("Stop's input doesn't read as one: {error}"))?;
    let dir = stopped.cwd.as_deref().unwrap_or(cwd);
    // sealed first, so the loop moves on only from a node whose changes are kept
    let mut said = Vec::new();
    let checkout = open(dir);
    let record = match &checkout {
        Some(checkout) => on_node(client, checkout).await?,
        None => None,
    };
    if let (Some(checkout), Some(record)) = (&checkout, &record) {
        // sealed only once it is done, and only what isn't sealed yet
        let mut sealed = Vec::new();
        seal_if_done(client, checkout, record, Report::Line, &mut sealed).await?;
        prefixed(&sealed, &mut said)?;
    }
    // the plans and questions of the turn, kept with their nodes, a failure said but no stop
    let transcript = stopped.transcript_path.as_deref();
    if let Err(error) = keep_decisions(client, dir, transcript, pane, Place::Session).await {
        writeln!(
            said,
            "reef: keeping the session's decisions failed: {error:#}"
        )?;
    }
    // a node done with background work still running, or with sections tied to code it changed
    // left unedited and unconfirmed, holds its turn open once, so Claude sees to them first
    // (C155, C189)
    let worked = checkout.as_ref().zip(record.as_ref());
    let holding = Holding {
        transcript,
        pane,
        active: stopped.stop_hook_active,
        worked,
    };
    if let Some(reason) = held_open(client, &holding, &mut said).await? {
        // the seal's lines shown the user beside the block, which Claude reads
        let mut held = serde_json::json!({ "decision": "block", "reason": reason });
        if !said.is_empty() {
            let sealed = String::from_utf8_lossy(&said).trim_end().to_string();
            held["systemMessage"] = serde_json::Value::String(sealed);
        }
        writeln!(out, "{held}")?;
        return Ok(());
    }
    // then the end of the loop's node, or of its group, acted on once, wherever the session runs
    let ended = match pane {
        Some(pane) => task::ended(client, pane).await?,
        None => task::Ended {
            ending: task::Ending::Nothing,
            feeding: None,
            member: None,
        },
    };
    // the loop's own pane is the one cleared, with its session and process
    let (target, session, pid) = match &ended.feeding {
        Some(feeding) if ended.member.is_some() => {
            (Some(&feeding.pane), feeding.session.clone(), feeding.pid)
        }
        Some(feeding) => (pane, stopped.session_id, pid.or(feeding.pid)),
        None => (pane, stopped.session_id, pid),
    };
    // another node next clears the session, wherever reef can type into its pane
    let Some(message) = clear::hand_off(&ended.ending, target, session, pid, spawn) else {
        // nothing for the user: the seal's lines as they are
        out.write_all(&said)?;
        return Ok(());
    };
    // a member's Stop that ended its group says it was the last
    let message = match (&ended.member, &ended.ending) {
        (
            Some(member),
            task::Ending::Next { .. } | task::Ending::Paused(_) | task::Ending::Finished(_),
        ) => format!(
            "`{member}` was the last of its group to be done, so the loop's pane moves on. \
             {message}"
        ),
        _ => message,
    };
    // Claude Code shows a Stop's output to the user only when all of it is JSON
    let mut told = String::from_utf8_lossy(&said).into_owned();
    told.push_str(&format!("reef: {message}"));
    writeln!(out, "{}", serde_json::json!({ "systemMessage": told }))?;
    Ok(())
}

/// What Stop reads to judge whether to hold a turn open
struct Holding<'a> {
    /// The session's transcript, if Claude Code named one
    transcript: Option<&'a Path>,
    /// The pane the session runs in, if it could be found
    pane: Option<&'a Pane>,
    /// Whether a Stop hook kept this turn going already
    active: bool,
    /// The session's checkout and the record of the node its worktree is on, if it is on one
    worked: Option<(&'a Checkout, &'a WorkRecord)>,
}

/// What Stop tells Claude when it holds a turn open at the end of the pane's node, once: the
/// background work still running, and the sections tied to code the node changed that weren't
/// edited or confirmed since, or `None` to let Claude stop
///
/// Only a turn no Stop hook kept going is held, since `stop_hook_active` is true on the turn a
/// block continues (X4), so the next Stop acts on the node's end whatever is left. Mid-node,
/// or once the end was acted on, nothing is held. Sections that can't be read are said in
/// Stop's lines, and hold nothing.
///
/// # Arguments
///
/// * `client` - The service's client
/// * `holding` - What Stop reads to judge it
/// * `said` - Where to say the sections couldn't be read
async fn held_open(
    client: &Client,
    holding: &Holding<'_>,
    said: &mut Vec<u8>,
) -> anyhow::Result<Option<String>> {
    // held once, only in a pane a loop or a member's session runs in
    let Some(pane) = holding.pane.filter(|_| !holding.active) else {
        return Ok(None);
    };
    // the background work its transcript shows still running
    let tasks = match holding
        .transcript
        .and_then(|path| std::fs::read_to_string(path).ok())
    {
        Some(text) => background::running(&text, crate::run::now_ms()),
        None => Vec::new(),
    };
    // nothing to hold for asks nothing of the service
    if tasks.is_empty() && holding.worked.is_none() {
        return Ok(None);
    }
    // and only at the end of the pane's node, before it is acted on
    let Some(node) = task::due(client, pane).await? else {
        return Ok(None);
    };
    let mut reasons = Vec::new();
    if !tasks.is_empty() {
        reasons.push(background::held_open(&node, &tasks));
    }
    // the sections tied to code it changed, where this worktree is on it (C189)
    if let Some((checkout, record)) = holding.worked
        && record.node == node
    {
        match tie::untended(client, checkout, record).await {
            Ok(untended) if untended.is_empty() => (),
            Ok(untended) => reasons.push(tie::held_open(&node, &untended)),
            Err(error) => writeln!(said, "reef: tied sections: {error:#}")?,
        }
    }
    match reasons.is_empty() {
        true => Ok(None),
        false => Ok(Some(reasons.join("\n\n"))),
    }
}

/// Makes the worktree `claude -w <name>` asks for, and prints its path alone: a node's own,
/// started there with the pane joined to it where it is a loop's member, or a plain one for a
/// name that is no node
///
/// # Arguments
///
/// * `client` - The service's client
/// * `cwd` - The working directory, unless the input names the session's
/// * `input` - The event Claude Code handed the hook, as JSON
/// * `pane` - The pane the session runs in, if it could be found
/// * `said` - Where to say what came of it, standard error, since Claude Code reads the path
///   from standard output
/// * `out` - Where to print the worktree's path
pub async fn worktree_create<S: Write, W: Write>(
    client: &Client,
    cwd: &Path,
    input: &str,
    pane: Option<&Pane>,
    said: &mut S,
    out: &mut W,
) -> anyhow::Result<()> {
    // the name asked for, from the session's directory
    let asked: WorktreeAsked = serde_json::from_str(input)
        .map_err(|error| anyhow::anyhow!("WorktreeCreate's input doesn't read as one: {error}"))?;
    let dir = asked.cwd.as_deref().unwrap_or(cwd);
    let checkout = Checkout::open(dir)?;
    // a node of the project the repo is registered as, else a worktree like Claude Code's own
    let node = match client.find_project(checkout.root()).await? {
        Some(project) => worktree::resolve(client, &project.name, &asked.name).await?,
        None => None,
    };
    let path = match node {
        Some(node) => {
            let mut lines = Vec::new();
            let made = worktree::for_node(client, dir, &node, pane, &mut lines).await;
            prefixed(&lines, said)?;
            let made = made?;
            // whose member the pane now works, if it joined one
            if let Some(joined) = &made.joined {
                writeln!(
                    said,
                    "reef: this session works `{node}` for the loop in {}",
                    joined.pane.describe()
                )?;
            }
            made.path
        }
        None => worktree::plain(dir, &asked.name)?,
    };
    // the path alone, as Claude Code reads it
    writeln!(out, "{}", path.display())?;
    Ok(())
}

/// Takes a last draft of the node a worktree is on, then removes the worktree, keeping its
/// branch
///
/// # Arguments
///
/// * `client` - The service's client
/// * `input` - The event Claude Code handed the hook, as JSON
/// * `out` - Where to print what came of it
pub async fn worktree_remove<W: Write>(
    client: &Client,
    input: &str,
    out: &mut W,
) -> anyhow::Result<()> {
    let done: WorktreeDone = serde_json::from_str(input)
        .map_err(|error| anyhow::anyhow!("WorktreeRemove's input doesn't read as one: {error}"))?;
    let checkout = Checkout::open(&done.worktree_path)?;
    // whatever it holds is drafted before it goes
    if let Some(record) = on_node(client, &checkout).await? {
        let mut said = Vec::new();
        capture_record(
            client,
            &checkout,
            &record,
            Keep::Draft,
            Report::Line,
            &mut said,
        )
        .await?;
        prefixed(&said, out)?;
    }
    // removed from the main worktree, so git never removes the one it runs in
    let main = Checkout::open(&checkout.main_root()?)?;
    main.remove_worktree(checkout.root()).map_err(|error| {
        error.context(format!(
            "{} was left as it is: commit or discard its changes, then `git worktree remove` it",
            checkout.root().display()
        ))
    })?;
    writeln!(out, "reef: removed {}", checkout.root().display())?;
    Ok(())
}

/// The status reef's status tool set a node to, if the tool was it and the status was done
///
/// # Arguments
///
/// * `used` - The tool that ran, and what it was called with
fn marked_done(used: &ToolUsed) -> Option<StatusSet> {
    // reef's tool, under whatever name its server was given
    if !used.tool_name.ends_with("__status") {
        return None;
    }
    // called with a node and a status, which must read as done
    let set: StatusSet = serde_json::from_value(used.tool_input.clone()).ok()?;
    (parse_status(&set.status).ok()? == Status::Done).then_some(set)
}

/// Drafts the node the worktree is on, if one was started there
///
/// # Arguments
///
/// * `client` - The service's client
/// * `checkout` - The checkout the hook runs in
/// * `out` - Where to print what came of it
async fn draft<W: Write>(client: &Client, checkout: &Checkout, out: &mut W) -> anyhow::Result<()> {
    // a worktree no node was started in has no draft to keep
    let Some(record) = on_node(client, checkout).await? else {
        return Ok(());
    };
    let mut said = Vec::new();
    capture_record(
        client,
        checkout,
        &record,
        Keep::Draft,
        Report::Line,
        &mut said,
    )
    .await?;
    prefixed(&said, out)
}

/// Where a hook keeps the decisions its transcript names no node for
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Place {
    /// On the node the session is on now, as Stop finds it before the loop moves on
    Session,
    /// Nowhere: only those the transcript's own next_task placed are kept, since by a
    /// session's end its pane's loop may hold the next node already
    Named,
}

/// Claude Code's SessionEnd: keeps the plans and questions of a session that ends, a clear's or
/// a plan approval's included, with the nodes its next_task named
///
/// Stop reads them at each turn's end, but a clear ends the session before its turn does. Its
/// last lines may not be written yet when this runs, so an approval that clears is read again
/// from the session the clear starts, by that session's Stop.
///
/// # Arguments
///
/// * `client` - The service's client
/// * `cwd` - The hook's working directory
/// * `input` - What Claude Code handed the hook on standard input
/// * `pane` - The pane the session runs in, if it runs in one
/// * `out` - Where the hook's output goes
pub async fn session_end<W: Write>(
    client: &Client,
    cwd: &Path,
    input: &str,
    pane: Option<&Pane>,
    out: &mut W,
) -> anyhow::Result<()> {
    // the session's directory and transcript
    let ended: Ended = serde_json::from_str(input)
        .map_err(|error| anyhow::anyhow!("SessionEnd's input doesn't read as one: {error}"))?;
    let dir = ended.cwd.as_deref().unwrap_or(cwd);
    let transcript = ended.transcript_path.as_deref();
    keep_decisions(client, dir, transcript, pane, Place::Named).await?;
    out.flush()?;
    Ok(())
}

/// Keeps a session's decisions, read from its transcript, with the nodes they were made on,
/// returning how many were new or changed
///
/// Each is kept on the node the session's last next_task named before it. One asked before any
/// is kept, if `place` says so, on the node its pane's loop holds, else on the node its checkout
/// was started on. One with no node to go on is left out.
///
/// # Arguments
///
/// * `client` - The service's client
/// * `dir` - The session's working directory
/// * `transcript` - The session's transcript, if Claude Code named one
/// * `pane` - The pane the session runs in, if it runs in one
/// * `place` - Where those its transcript names no node for go
pub async fn keep_decisions(
    client: &Client,
    dir: &Path,
    transcript: Option<&Path>,
    pane: Option<&Pane>,
    place: Place,
) -> anyhow::Result<u32> {
    // a transcript not named, or not written yet, holds nothing
    let Some(text) = transcript.and_then(|path| std::fs::read_to_string(path).ok()) else {
        return Ok(0);
    };
    // answered in the app for a runner's session, in the terminal for any other
    let via = match pane.is_some_and(Pane::runs) {
        true => Via::App,
        false => Via::Terminal,
    };
    let read = decisions::read(&text, via);
    if read.is_empty() {
        return Ok(0);
    }
    // the node for those asked before any next_task, found only if one was and may be placed
    let unplaced = read.iter().any(|decision| decision.node.is_none());
    let fallback = match (unplaced, place) {
        (true, Place::Session) => session_node(client, dir, pane).await?,
        _ => None,
    };
    let mut by_node: BTreeMap<NodeName, RecordDecisions> = BTreeMap::new();
    for decision in read {
        let Some(node) = decision.node.or_else(|| fallback.clone()) else {
            continue;
        };
        by_node
            .entry(node)
            .or_insert_with(|| RecordDecisions {
                decisions: Vec::new(),
            })
            .decisions
            .push(decision.decided);
    }
    // each node's kept at once, counting what was new or changed
    let mut kept = 0;
    for (node, record) in by_node {
        if let reef_api::DecisionsRecorded::Recorded { added, updated, .. } =
            client.record_decisions(&node, &record).await?
        {
            kept += added + updated;
        }
    }
    Ok(kept)
}

/// The node a session is on: the one its pane's loop holds, as its own or a member's, else the
/// one its checkout was started on
///
/// # Arguments
///
/// * `client` - The service's client
/// * `dir` - The session's working directory
/// * `pane` - The pane the session runs in, if it runs in one
async fn session_node(
    client: &Client,
    dir: &Path,
    pane: Option<&Pane>,
) -> anyhow::Result<Option<NodeName>> {
    // the pane's loop's node, or the member it works
    if let Some(pane) = pane {
        let loops = client.loops().await?;
        if let Some(node) = loops
            .iter()
            .find(|feeding| feeding.pane == *pane)
            .and_then(|feeding| feeding.node.clone())
        {
            return Ok(Some(node));
        }
        if let Some((_, member)) = member_of(&loops, pane) {
            return Ok(Some(member.node.clone()));
        }
    }
    // else the node the checkout was started on
    let Some(checkout) = open(dir) else {
        return Ok(None);
    };
    Ok(on_node(client, &checkout).await?.map(|record| record.node))
}

/// Opens the checkout a hook runs in, or `None` outside git or in a bare repo
///
/// # Arguments
///
/// * `dir` - The directory the hook runs in
fn open(dir: &Path) -> Option<Checkout> {
    // a hook outside a worktree has no node's work to capture
    Checkout::open(dir).ok()
}

/// The record of the node a checkout's worktree is on, or `None` where no project has its repo
/// or no node was started in it
///
/// # Arguments
///
/// * `client` - The service's client
/// * `checkout` - The checkout the hook runs in
async fn on_node(client: &Client, checkout: &Checkout) -> anyhow::Result<Option<WorkRecord>> {
    // the project whose repo the worktree is part of, if one is registered
    let Some(project) = client.find_project(checkout.root()).await? else {
        return Ok(None);
    };
    // the node started there last, in the plan the checkout's branch picks, else in any
    crate::cli::worktree_record(client, &project, checkout.root()).await
}

/// Prints what a capture said, each line marked as reef's
///
/// # Arguments
///
/// * `said` - What the capture printed
/// * `out` - Where to print it
fn prefixed<W: Write>(said: &[u8], out: &mut W) -> anyhow::Result<()> {
    // git shows a hook's lines among a commit's own, so each says whose it is
    for line in String::from_utf8_lossy(said).lines() {
        writeln!(out, "reef: {line}")?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{
        ASKED_FOR, AskedFor, ToolUsed, forget_asked, leave_asked, marked_done, take_asked,
    };
    use reef_api::{Pane, WorkMode};
    use std::path::PathBuf;

    /// Reads a PostToolUse input
    ///
    /// # Arguments
    ///
    /// * `json` - The input, as Claude Code hands it
    fn used(json: serde_json::Value) -> ToolUsed {
        serde_json::from_value(json).unwrap()
    }

    /// Only reef's status tool setting a node done marks it, under any server name, with or
    /// without its plan
    #[test]
    fn only_a_status_set_done_marks_a_node() {
        // reef's status tool setting done, with a plan named and without
        let done = used(serde_json::json!({
            "session_id": "s1",
            "cwd": "/src/reef",
            "hook_event_name": "PostToolUse",
            "tool_name": "mcp__reef__status",
            "tool_input": { "id": "C56", "status": "done", "plan": "central" },
            "tool_response": [{ "type": "text", "text": "`C56` is done, at version 5\n" }],
        }));
        let set = marked_done(&done).unwrap();
        assert_eq!(
            (set.id.as_str(), set.plan.as_deref()),
            ("C56", Some("central"))
        );
        let bare = used(serde_json::json!({
            "tool_name": "mcp__plan__status",
            "tool_input": { "id": "C56", "status": "done" },
        }));
        assert_eq!(marked_done(&bare).unwrap().plan, None);
        // another status, another tool, or a call missing its node marks nothing
        let wip = used(serde_json::json!({
            "tool_name": "mcp__reef__status",
            "tool_input": { "id": "C56", "status": "in-progress" },
        }));
        assert!(marked_done(&wip).is_none());
        let accept = used(serde_json::json!({
            "tool_name": "mcp__reef__accept",
            "tool_input": { "id": "C56", "status": "done" },
        }));
        assert!(marked_done(&accept).is_none());
        let bash = used(serde_json::json!({
            "tool_name": "Bash",
            "tool_input": { "command": "reef status C56 done" },
        }));
        assert!(marked_done(&bash).is_none());
        let nameless = used(serde_json::json!({
            "tool_name": "mcp__reef__status",
            "tool_input": { "status": "done" },
        }));
        assert!(marked_done(&nameless).is_none());
        // and a status that isn't one marks nothing either
        let odd = used(serde_json::json!({
            "tool_name": "mcp__reef__status",
            "tool_input": { "id": "C56", "status": "finished-ish" },
        }));
        assert!(marked_done(&odd).is_none());
    }

    /// A fresh directory for one case's records, gone if a run before left it
    ///
    /// # Arguments
    ///
    /// * `case` - The case's name
    fn records(case: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("reef-asked-{case}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    /// What PreToolUse would leave for a call in a pane
    ///
    /// # Arguments
    ///
    /// * `pane` - The pane's key
    /// * `mode` - The mode it found
    /// * `tool_use_id` - The call it was asked about, if named
    /// * `at` - When it found it, in milliseconds since the epoch
    fn found(pane: &str, mode: WorkMode, tool_use_id: Option<&str>, at: u64) -> AskedFor {
        AskedFor {
            node: "cli/docs/A".parse().unwrap(),
            mode,
            pane: pane.parse().unwrap(),
            tool_use_id: tool_use_id.map(str::to_string),
            at,
        }
    }

    /// A record PreToolUse left is taken once, for its pane, and then gone; a missing directory,
    /// a missing record or a forgotten one reads as none
    #[test]
    fn a_record_is_taken_once() {
        let dir = records("once");
        let pane: Pane = "tmux:/tmp/tmux-1000/c154:%0".parse().unwrap();
        // nothing is there before anything is left, the directory included
        assert_eq!(take_asked(&dir, "s1", &pane, None, 1_000), None);
        forget_asked(&dir, "s1").unwrap();
        // left, it is taken once, in the mode found
        let left = found(
            "tmux:/tmp/tmux-1000/c154:%0",
            WorkMode::Plan,
            Some("toolu_1"),
            1_000,
        );
        leave_asked(&dir, "s1", &left).unwrap();
        assert_eq!(
            take_asked(&dir, "s1", &pane, None, 1_500),
            Some(WorkMode::Plan)
        );
        assert_eq!(take_asked(&dir, "s1", &pane, None, 1_500), None);
        // a newer one replaces an older, and each session has its own
        leave_asked(&dir, "s1", &left).unwrap();
        let auto = found("tmux:/tmp/tmux-1000/c154:%0", WorkMode::Auto, None, 2_000);
        leave_asked(&dir, "s1", &auto).unwrap();
        leave_asked(&dir, "s2", &left).unwrap();
        assert_eq!(
            take_asked(&dir, "s1", &pane, None, 2_000),
            Some(WorkMode::Auto)
        );
        // and one forgotten is never taken
        forget_asked(&dir, "s2").unwrap();
        assert_eq!(take_asked(&dir, "s2", &pane, None, 2_000), None);
        let left: Vec<_> = std::fs::read_dir(&dir).unwrap().collect();
        assert!(left.is_empty(), "{left:?}");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// A stale record, another pane's, or one left for another call is never answered from, and
    /// is gone once read
    #[test]
    fn only_a_fresh_record_for_this_call_is_taken() {
        let dir = records("fresh");
        let pane: Pane = "zellij:work:3".parse().unwrap();
        // one as old as the window is stale
        let old = found("zellij:work:3", WorkMode::Plan, None, 1_000);
        leave_asked(&dir, "s1", &old).unwrap();
        assert_eq!(take_asked(&dir, "s1", &pane, None, 1_000 + ASKED_FOR), None);
        assert_eq!(take_asked(&dir, "s1", &pane, None, 1_000), None);
        // one just under it isn't
        leave_asked(&dir, "s1", &old).unwrap();
        assert_eq!(
            take_asked(&dir, "s1", &pane, None, 1_000 + ASKED_FOR - 1),
            Some(WorkMode::Plan)
        );
        // another pane's is no answer here
        let other = found("zellij:work:7", WorkMode::Plan, None, 1_000);
        leave_asked(&dir, "s1", &other).unwrap();
        assert_eq!(take_asked(&dir, "s1", &pane, None, 1_000), None);
        // nor is one for another call, where both name theirs; one named on either side alone
        // is taken
        let named = found("zellij:work:3", WorkMode::Auto, Some("toolu_1"), 1_000);
        leave_asked(&dir, "s1", &named).unwrap();
        assert_eq!(take_asked(&dir, "s1", &pane, Some("toolu_2"), 1_000), None);
        for (left, asked) in [
            (Some("toolu_1"), Some("toolu_1")),
            (Some("toolu_1"), None),
            (None, Some("toolu_1")),
        ] {
            let call = found("zellij:work:3", WorkMode::Auto, left, 1_000);
            leave_asked(&dir, "s1", &call).unwrap();
            assert_eq!(
                take_asked(&dir, "s1", &pane, asked, 1_000),
                Some(WorkMode::Auto),
                "{left:?} {asked:?}"
            );
        }
        // a record that doesn't read as one is no answer either, and goes
        std::fs::write(dir.join("s1.json"), "not json").unwrap();
        assert_eq!(take_asked(&dir, "s1", &pane, None, 1_000), None);
        assert!(!dir.join("s1.json").exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// A session id that can't name a file in the directory leaves and takes nothing
    #[test]
    fn a_session_id_must_name_a_file() {
        let dir = records("names");
        let pane: Pane = "claude:4242".parse().unwrap();
        let left = found("claude:4242", WorkMode::Plan, None, 1_000);
        for session in ["", "../s1", "s1/x", "s 1"] {
            assert!(leave_asked(&dir, session, &left).is_err(), "{session:?}");
            assert_eq!(take_asked(&dir, session, &pane, None, 1_000), None);
            forget_asked(&dir, session).unwrap();
        }
        // a UUID, as Claude Code names a session, does
        let session = "72b94918-bf2c-4b70-b674-37bc485e8c85";
        leave_asked(&dir, session, &left).unwrap();
        assert_eq!(
            take_asked(&dir, session, &pane, None, 1_000),
            Some(WorkMode::Plan)
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
