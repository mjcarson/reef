//! The injector: `/clear` and the next node's kickoff typed into the session's own pane, once a
//! loop's node is done, or once a node is queued for a loop that waits on an empty queue
//!
//! ```text
//! reef hook clear --pane KEY --session ID --pid PID [--holds NODE] [--acted NODE] [--clear]
//!                 [--paused] [--wait]                    # Stop's, or a start's, in the background
//! ```
//!
//! - **Started by Stop, in the background.** No hook output, tool or command clears an
//!   interactive session. So once the node the pane's loop holds is done and another is next,
//!   Stop starts this as a process of its own ([`spawn`]) and lets Claude stop.
//! - **Or by a start.** Stop acts on a node's end once, so after a paused loop's node, or once
//!   the injector stepped aside, `! reef start` hands off as Stop did ([`hand_off`]). A new loop,
//!   and `! reef take <node>`, ask the session for its node at once, with no `/clear`, since it
//!   worked none yet. Claude Code answers a `!` command with a turn of its own, busy from the
//!   command's Enter to the reply's end, so the injector, started inside it, waits it out as it
//!   waits out the turn that ended a node.
//! - **Where the loop must stand,** the order says ([`Clear`]): the node it holds and the one
//!   whose end it acted on last, as they were when it was handed off, and whether a paused loop
//!   is typed into, as the one-node loop `reef take` starts is paused.
//! - **The next node held before it types** ([`crate::wait`]): once the session is idle it holds
//!   the queue's next ready node for the loop, or waits for one to be queued when nothing queued
//!   is ready, so the kickoff's prompt names the session for the node next_task hands out
//!   ([`crate::title`]). A round is held as a node is, for a loop one node wide, and a wider
//!   loop's round or group is left to next_task to take.
//! - **Only into the session's own pane**, zellij's or tmux's, as X4 typed into it: zellij's
//!   `write-chars` and `write 13`, tmux's `send-keys`. A session with no multiplexer has no pane
//!   reef can reach, so its user types `/clear` and `next`.
//! - **Only once Claude is idle**, as `claude agents --json` says of the Claude Code process
//!   `CLAUDE_PID` names, and only while that process runs the session it waits on.
//! - **Never over a draft.** It reads the pane's input box with its colours, since Claude Code
//!   draws its own suggestions there faint, and waits while the box holds anything else. It
//!   presses Enter only on a box that reads as what it typed, so a line that is partly the
//!   user's is never sent.
//! - **Its waits told apart** (C155): a turn running, as the footer's `esc to interrupt` says;
//!   background work alone, the session busy with an empty box and a footer counting shells or
//!   monitors, as `1 shell`; a draft; and a screen with no box ([`seen`], [`Waiting`]). Each
//!   change of what it waits on goes to its log.
//! - **Background work is waited on for as long as it runs**, never cleared over, since its
//!   notification would start a turn in the new session. Stop asks Claude to stop it first
//!   ([`crate::background`]).
//! - **It steps aside** without typing once a turn starts that it didn't type, or it has waited
//!   ten minutes on a turn, a draft or a screen with no box, naming the wait. The loop is told
//!   why too ([`aside_edit`]), so `reef loop ls` and the sessions panel say it, and that the
//!   user's own `/clear` and `next`, or `! reef start`, carry on. It ends with nothing told once
//!   the loop is paused, stopped or on another node, or the session is cleared or gone.
//! - **Then the kickoff,** once the clear's new session is idle, since `initialUserMessage`
//!   starts no turn after an interactive clear (X4). SessionStart(clear) names the next node to
//!   Claude ([`crate::loops::session_start`]).
//! - **What it did goes to a log,** `$XDG_STATE_HOME/reef/clear.log`, since nothing shows a
//!   background process's output.

use reef_api::{EditLoop, Loop, LoopEdit, LoopState, Pane};
use reef_model::NodeName;
use serde::Deserialize;
use std::fs::OpenOptions;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;
use tokio::time::Instant;

use crate::client::Client;
use crate::task::Ending;
use crate::wait::Ready;

/// What the injector types once the clear's new session is idle
pub const KICKOFF: &str = "Take the next node from reef's loop with next_task";

/// How often it looks again while it waits, for its first half minute
const POLL: Duration = Duration::from_millis(500);

/// How often it looks again once it has waited half a minute, on a draft left in the box or on
/// background work
pub(crate) const SLOW_POLL: Duration = Duration::from_secs(2);

/// How long it looks often before it looks slowly
const QUICK: Duration = Duration::from_secs(30);

/// How long it waits on a turn, a draft or a screen with no box before it steps aside, never on
/// background work
const PATIENCE: Duration = Duration::from_secs(600);

/// How long a typed line is given to settle before the box is read back, since a slash opens
/// Claude Code's command menu (X4)
const SETTLE: Duration = Duration::from_millis(400);

/// How long it waits for a clear's new session before it steps aside
const CLEARING: Duration = Duration::from_secs(10);

/// What the injector is handed, by Stop or by a start: where to type, where the pane's loop must
/// stand while it does, and whether it clears the session first or waits for a node first
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Clear {
    /// The pane the session runs in, zellij's or tmux's
    pub pane: Pane,
    /// The session running in the pane, which is cleared
    pub session: String,
    /// The Claude Code process the session runs in, `CLAUDE_PID`, which a clear keeps
    pub pid: u32,
    /// The node the pane's loop must hold, or `None` for a loop holding none
    pub holds: Option<NodeName>,
    /// The node whose end the loop must have acted on last, or `None` for one that acted on none
    pub acted: Option<NodeName>,
    /// Whether `/clear` is typed before the kickoff, for a session that worked a node already
    pub clears: bool,
    /// Whether a paused loop is typed into, as the one-node loop `reef take` starts is paused
    pub paused: bool,
    /// Whether it first waits for a queued node and holds it, since nothing queued was ready
    pub waits: bool,
}

impl Clear {
    /// The order an older Stop handed off once a node was done and another was next: the
    /// session cleared, then asked for the next node, while the loop still holds the node done
    /// and acted on it
    ///
    /// Stop now hands off [`Clear::waiting`] for that too, which holds the next node before it
    /// clears, so the kickoff names the session for it (C137). This is what `reef hook clear`
    /// runs for an older Stop's `--after`.
    ///
    /// # Arguments
    ///
    /// * `pane` - The pane the session runs in
    /// * `session` - The session running there
    /// * `pid` - The Claude Code process the session runs in
    /// * `done` - The node whose end the loop acted on, which it still holds
    pub fn after(pane: Pane, session: String, pid: u32, done: NodeName) -> Clear {
        Clear {
            pane,
            session,
            pid,
            holds: Some(done.clone()),
            acted: Some(done),
            clears: true,
            paused: false,
            waits: false,
        }
    }

    /// The order for a loop whose node is done, or that holds none: it holds the queue's next
    /// ready node once the session is idle, or waits for one to be queued, then clears the
    /// session if it worked a node already and asks for it
    ///
    /// # Arguments
    ///
    /// * `pane` - The pane the session runs in
    /// * `session` - The session running there
    /// * `pid` - The Claude Code process the session runs in
    /// * `holds` - The node the loop holds, done and acted on, or `None` for a loop holding none
    /// * `acted` - The node whose end the loop acted on last
    pub fn waiting(
        pane: Pane,
        session: String,
        pid: u32,
        holds: Option<NodeName>,
        acted: Option<NodeName>,
    ) -> Clear {
        // a session that worked a node is cleared before the next, one that worked none isn't
        let clears = holds.is_some();
        Clear {
            pane,
            session,
            pid,
            holds,
            acted,
            clears,
            paused: false,
            waits: true,
        }
    }

    /// The order that asks a session for the node its loop was just handed, as `reef take`
    /// hands it one: typed while the loop stands as it was left, paused or not
    ///
    /// # Arguments
    ///
    /// * `pane` - The pane the session runs in
    /// * `session` - The session running there
    /// * `pid` - The Claude Code process the session runs in
    /// * `held` - The loop as the hold left it
    /// * `clears` - Whether the session worked a node already, so it is cleared first
    pub fn kickoff(pane: Pane, session: String, pid: u32, held: &Loop, clears: bool) -> Clear {
        Clear {
            pane,
            session,
            pid,
            holds: held.node.clone(),
            acted: held.acted.clone(),
            clears,
            paused: held.state == LoopState::Paused,
            waits: false,
        }
    }

    /// The command line that runs it, after the program and any `--conf`
    ///
    /// # Examples
    ///
    /// ```
    /// use reef::clear::Clear;
    ///
    /// let done = "reef/central/C61".parse().unwrap();
    /// let order = Clear::after("zellij:work:3".parse().unwrap(), "s1".to_string(), 4242, done);
    /// assert_eq!(
    ///     order.args().join(" "),
    ///     "hook clear --pane zellij:work:3 --session s1 --pid 4242 --holds reef/central/C61 \
    ///      --acted reef/central/C61 --clear"
    /// );
    /// ```
    pub fn args(&self) -> Vec<String> {
        // each part by its flag, the pane and nodes by their keys
        let mut args = vec![
            "hook".to_string(),
            "clear".to_string(),
            "--pane".to_string(),
            self.pane.to_string(),
            "--session".to_string(),
            self.session.clone(),
            "--pid".to_string(),
            self.pid.to_string(),
        ];
        // where the loop must stand, each node only if it is one
        if let Some(holds) = &self.holds {
            args.extend(["--holds".to_string(), holds.to_string()]);
        }
        if let Some(acted) = &self.acted {
            args.extend(["--acted".to_string(), acted.to_string()]);
        }
        // and each flag only when it is set
        for (set, flag) in [
            (self.clears, "--clear"),
            (self.paused, "--paused"),
            (self.waits, "--wait"),
        ] {
            if set {
                args.push(flag.to_string());
            }
        }
        args
    }
}

/// What the injector is handed, when a node's end has another next, or nothing queued is ready
/// so it waits for a node, and the session can be typed into: its pane is a multiplexer's, and
/// its session and Claude Code process are known
///
/// Either way it holds the next queued node before it types, so the kickoff's prompt names the
/// session for the node next_task hands out.
///
/// # Arguments
///
/// * `ending` - What came after the loop's node
/// * `pane` - The pane the session runs in, if it could be found
/// * `session` - The session running there, if Claude Code named it
/// * `pid` - The Claude Code process the session runs in, `CLAUDE_PID`, if it was named
pub fn order(
    ending: &Ending,
    pane: Option<&Pane>,
    session: Option<String>,
    pid: Option<u32>,
) -> Option<Clear> {
    // only a pane reef can type into, watching a session it can name
    let pane = pane.filter(|pane| pane.typed())?.clone();
    let session = session.filter(|session| !session.trim().is_empty())?;
    let pid = pid?;
    match ending {
        // another node next is held first, then the session cleared and asked for it, so the
        // kickoff's prompt names the session for the node next_task hands out (C137); nothing
        // queued ready waits for a node to be queued the same way
        Ending::Next { done, .. } | Ending::Finished(done) => Some(Clear::waiting(
            pane,
            session,
            pid,
            Some(done.clone()),
            Some(done.clone()),
        )),
        // a pause, a group still worked, or nothing to act on, is typed nothing
        Ending::Paused(_) | Ending::Waiting { .. } | Ending::Nothing => None,
    }
}

/// Starts the injector once a node's end has another next, or nothing queued is ready so it
/// waits for one, and the session can be typed into, then says what the user is told of the end,
/// if anything
///
/// Stop hands off at a node's end, and `reef start` when it sets a loop running between nodes.
/// Where the injector can't start, the user is told to clear the session, and why.
///
/// # Arguments
///
/// * `ending` - What came after the loop's node
/// * `pane` - The pane the session runs in, if it could be found
/// * `session` - The session running there, if Claude Code named it
/// * `pid` - The Claude Code process the session runs in, `CLAUDE_PID`, if it was named
/// * `spawn` - Starts the injector in the background, as [`spawn`] does
///
/// # Examples
///
/// ```
/// use reef::clear::hand_off;
/// use reef::task::Ending;
/// use reef_api::Pane;
///
/// let next = Ending::Next {
///     done: "reef/central/C61".parse().unwrap(),
///     next: "reef/central/C71".parse().unwrap(),
///     round: false,
/// };
/// // a Claude Code process with no multiplexer is the user's to clear
/// let bare = Pane::Claude { pid: 4242 };
/// let said = hand_off(&next, Some(&bare), Some("s1".to_string()), Some(4242), |_| unreachable!());
/// assert!(said.unwrap().ends_with("`/clear`, then say `next`"));
/// ```
pub fn hand_off<S>(
    ending: &Ending,
    pane: Option<&Pane>,
    session: Option<String>,
    pid: Option<u32>,
    spawn: S,
) -> Option<String>
where
    S: FnOnce(&Clear) -> anyhow::Result<()>,
{
    // a runner's session is never cleared: the runner starts what comes next in a fresh one
    if pane.is_some_and(Pane::runs) {
        return ending.run_message();
    }
    // another node next clears the session, and an empty queue is waited on, wherever reef can
    // type into its pane
    let started = order(ending, pane, session, pid).map(|order| spawn(&order));
    let message = ending.message(matches!(started, Some(Ok(()))))?;
    // an injector that couldn't start leaves the clear, or the wait, to the user, saying why
    match started {
        Some(Err(error)) => Some(format!(
            "{message} (reef couldn't {} itself: {error:#})",
            match ending {
                Ending::Finished(_) => "wait for one",
                _ => "clear it",
            }
        )),
        _ => Some(message),
    }
}

/// Starts the injector as a process of its own, so the hook or command that starts it returns at
/// once
///
/// It runs this same binary, in a process group of its own so nothing Claude Code sends the
/// hook's group reaches it, with nothing piped back to Claude Code, and its output appended to
/// the log.
///
/// # Arguments
///
/// * `order` - Where to type, and after which node
/// * `conf` - The config this reef was named, passed on so the injector reaches the same service
/// * `credentials` - The credentials file this reef was named, passed on so the injector signs in
///   as it does
pub fn spawn(order: &Clear, conf: Option<&Path>, credentials: Option<&Path>) -> anyhow::Result<()> {
    use std::os::unix::process::CommandExt;
    // what it says goes to the log, since nothing would show it, or nowhere if that can't open
    let log = open_log("clear.log")
        .map(Stdio::from)
        .unwrap_or_else(|_| Stdio::null());
    // this same binary, on the same service, the new one if it was replaced while running
    let mut command = std::process::Command::new(crate::update::own_exe()?);
    if let Some(conf) = conf {
        command.arg("--conf").arg(conf);
    }
    // signed in as this reef is
    if let Some(credentials) = credentials {
        command.arg("--credentials").arg(credentials);
    }
    command
        .args(order.args())
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(log)
        .process_group(0);
    // never waited on: it outlives the hook, which init reaps it for
    let child = command.spawn()?;
    drop(child);
    Ok(())
}

/// reef's own state directory, `reef` under `$XDG_STATE_HOME`, else under `~/.local/state`, as
/// the XDG spec places it
///
/// # Arguments
///
/// * `var` - Reads one environment variable, `XDG_STATE_HOME` or `HOME`
///
/// # Examples
///
/// ```
/// use reef::clear::state_dir;
///
/// let home = |name: &str| (name == "HOME").then(|| "/home/me".to_string());
/// assert_eq!(state_dir(home).unwrap().display().to_string(), "/home/me/.local/state/reef");
/// assert!(state_dir(|_| None).is_err());
/// ```
pub fn state_dir<F: Fn(&str) -> Option<String>>(var: F) -> anyhow::Result<PathBuf> {
    // a variable set to nothing is as good as unset
    let set = |name: &str| var(name).filter(|value| !value.is_empty());
    let state = match set("XDG_STATE_HOME") {
        Some(dir) => PathBuf::from(dir),
        None => {
            let home = set("HOME")
                .ok_or_else(|| anyhow::anyhow!("neither XDG_STATE_HOME nor HOME is set"))?;
            PathBuf::from(home).join(".local/state")
        }
    };
    Ok(state.join("reef"))
}

/// Opens one of reef's logs for appending, in its state directory, which is made if it isn't
/// there
///
/// # Arguments
///
/// * `name` - The log's file name, such as `clear.log`
pub(crate) fn open_log(name: &str) -> anyhow::Result<std::fs::File> {
    // this process's own state directory
    let dir = state_dir(|name| std::env::var(name).ok())?;
    std::fs::create_dir_all(&dir)?;
    Ok(OpenOptions::new()
        .create(true)
        .append(true)
        .open(dir.join(name))?)
}

/// Types into a zellij or tmux pane and reads its screen back
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Typist {
    /// A zellij pane, written to and read by zellij's actions
    Zellij {
        /// The zellij session the pane is in
        session: String,
        /// The pane's id
        pane: String,
    },
    /// A tmux pane, written to by `send-keys` and read by `capture-pane`
    Tmux {
        /// The server's socket, or empty for the default server
        server: String,
        /// The pane's id, such as `%3`
        pane: String,
    },
}

impl Typist {
    /// The typist for a pane, or `None` for a Claude Code process with no multiplexer
    ///
    /// # Arguments
    ///
    /// * `pane` - The pane the session runs in
    pub fn for_pane(pane: &Pane) -> Option<Typist> {
        // only a multiplexer's pane can be typed into
        match pane {
            Pane::Zellij { session, pane } => Some(Typist::Zellij {
                session: session.clone(),
                pane: pane.clone(),
            }),
            Pane::Tmux { server, pane } => Some(Typist::Tmux {
                server: server.clone(),
                pane: pane.clone(),
            }),
            Pane::Claude { .. } | Pane::Reef { .. } => None,
        }
    }

    /// The multiplexer's command, aimed at this pane's session or server
    ///
    /// # Arguments
    ///
    /// * `args` - What follows `zellij --session S action`, or `tmux [-S SOCKET]`
    fn command(&self, args: &[&str]) -> tokio::process::Command {
        // zellij's actions go by session, and tmux's commands by server
        let mut command = match self {
            Typist::Zellij { session, .. } => {
                let mut command = tokio::process::Command::new("zellij");
                command.args(["--session", session.as_str(), "action"]);
                command
            }
            Typist::Tmux { server, .. } => {
                let mut command = tokio::process::Command::new("tmux");
                if !server.is_empty() {
                    command.args(["-S", server.as_str()]);
                }
                command
            }
        };
        command.args(args).stdin(Stdio::null());
        command
    }

    /// Types text into the pane, as if from its keyboard, without pressing Enter
    ///
    /// # Arguments
    ///
    /// * `text` - What to type
    pub async fn text(&self, text: &str) -> anyhow::Result<()> {
        // as literal characters, never as key names
        let command = match self {
            Typist::Zellij { pane, .. } => {
                self.command(&["write-chars", "--pane-id", pane.as_str(), text])
            }
            Typist::Tmux { pane, .. } => {
                self.command(&["send-keys", "-t", pane.as_str(), "-l", text])
            }
        };
        ran(command).await.map(|_| ())
    }

    /// Presses Enter in the pane
    pub async fn enter(&self) -> anyhow::Result<()> {
        // a carriage return, which is what the Enter key sends
        let command = match self {
            Typist::Zellij { pane, .. } => {
                self.command(&["write", "--pane-id", pane.as_str(), "13"])
            }
            Typist::Tmux { pane, .. } => self.command(&["send-keys", "-t", pane.as_str(), "Enter"]),
        };
        ran(command).await.map(|_| ())
    }

    /// The pane's screen as it is drawn, with its colours, so faint text can be told apart
    pub async fn screen(&self) -> anyhow::Result<String> {
        // the visible screen to standard output, escape codes and all
        let command = match self {
            Typist::Zellij { pane, .. } => {
                self.command(&["dump-screen", "--pane-id", pane.as_str(), "--ansi"])
            }
            Typist::Tmux { pane, .. } => {
                self.command(&["capture-pane", "-p", "-e", "-t", pane.as_str()])
            }
        };
        let out = ran(command).await?;
        Ok(String::from_utf8_lossy(&out).into_owned())
    }
}

/// Runs a command to its end, failing with what it said if it fails
///
/// # Arguments
///
/// * `command` - The command
async fn ran(mut command: tokio::process::Command) -> anyhow::Result<Vec<u8>> {
    // its output kept, to return or to say why it failed
    let out = command
        .output()
        .await
        .map_err(|error| anyhow::anyhow!("running {command:?}: {error}"))?;
    if !out.status.success() {
        anyhow::bail!(
            "{command:?} failed: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        );
    }
    Ok(out.stdout)
}

/// What is typed in the input box of the Claude Code screen given, or `None` if no box is on it
///
/// The box is the last prompt line, `❯`, right under a rule, with what follows it up to the
/// rule that closes it. Text drawn faint is left out: it is Claude Code's own, a placeholder
/// or a suggested prompt, never the user's.
///
/// # Arguments
///
/// * `screen` - The screen, with its escape codes, as zellij's `dump-screen --ansi` or tmux's
///   `capture-pane -e` prints it
///
/// # Examples
///
/// ```
/// use reef::clear::input_box;
///
/// let rule = "─".repeat(40);
/// let suggested = format!("{rule}\n❯\u{a0}\x1b[2mcommit the change\x1b[0m\n{rule}\n");
/// assert_eq!(input_box(&suggested).as_deref(), Some(""));
/// let drafted = format!("{rule}\n❯\u{a0}half a thought\n{rule}\n");
/// assert_eq!(input_box(&drafted).as_deref(), Some("half a thought"));
/// assert_eq!(input_box("user@host:~/src$ "), None);
/// ```
pub fn input_box(screen: &str) -> Option<String> {
    seen(screen).input
}

/// What a pane's screen shows of Claude Code: what its input box holds, and what the footer
/// under the box says of a turn and of background work
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Seen {
    /// What the input box holds, or `None` if no box is on screen
    pub input: Option<String>,
    /// Whether the footer says `esc to interrupt`, as it does while a turn runs
    pub turn: bool,
    /// What the footer counts of background work, such as `1 shell, 1 monitor`, if any
    pub background: Option<String>,
}

impl Seen {
    /// A screen whose box holds this, or that shows no box, and whose footer says nothing
    ///
    /// # Arguments
    ///
    /// * `input` - What the box holds, or `None` for no box
    pub fn boxed(input: Option<&str>) -> Seen {
        Seen {
            input: input.map(str::to_string),
            ..Seen::default()
        }
    }
}

/// What the footer says while a turn runs
const INTERRUPT: &str = "esc to interrupt";

/// What the Claude Code screen given shows: its input box, and its footer's word of a turn
/// running and of background work, which Claude Code 2.1.332 counts between `·`s, as
/// `⏵⏵ auto mode on · 1 shell, 1 monitor · ← 1 agent · ↓ to manage`, with no `esc to
/// interrupt` unless a turn runs too (C155's probe)
///
/// # Arguments
///
/// * `screen` - The screen, with its escape codes, as zellij's `dump-screen --ansi` or tmux's
///   `capture-pane -e` prints it
///
/// # Examples
///
/// ```
/// use reef::clear::seen;
///
/// let rule = "─".repeat(40);
/// let screen = format!("{rule}\n❯\u{a0}\n{rule}\n  ⏵⏵ auto mode on · 1 shell · ← 1 agent\n");
/// let found = seen(&screen);
/// assert_eq!(found.input.as_deref(), Some(""));
/// assert_eq!(found.background.as_deref(), Some("1 shell"));
/// assert!(!found.turn);
/// ```
pub fn seen(screen: &str) -> Seen {
    // each line's text, and the part of it not drawn faint
    let lines: Vec<(String, String)> = screen.lines().map(styled).collect();
    // the box opens with the last prompt line right under a rule
    let Some(open) = (1..lines.len())
        .rev()
        .find(|&at| rule(&lines[at - 1].0) && lines[at].0.trim_start().starts_with(PROMPT))
    else {
        return Seen::default();
    };
    // and closes at the next rule
    let Some(close) = (open + 1..lines.len()).find(|&at| rule(&lines[at].0)) else {
        return Seen::default();
    };
    // what was typed: the prompt's sign dropped, each line's end trimmed
    let typed: Vec<&str> = lines[open..close]
        .iter()
        .enumerate()
        .map(|(at, (_, kept))| match at {
            0 => kept.trim_start().trim_start_matches(PROMPT),
            _ => kept.as_str(),
        })
        .map(str::trim_end)
        .collect();
    // the footer under the box: a turn's hint, and the parts counting background work
    let footer: Vec<&str> = lines[close + 1..]
        .iter()
        .map(|(text, _)| text.as_str())
        .collect();
    let turn = footer.iter().any(|line| line.contains(INTERRUPT));
    let counted: Vec<&str> = footer
        .iter()
        .flat_map(|line| line.split('·'))
        .map(str::trim)
        .filter(|part| counts_background(part))
        .collect();
    Seen {
        input: Some(typed.join("\n").trim().to_string()),
        turn,
        background: (!counted.is_empty()).then(|| counted.join(", ")),
    }
}

/// Whether a part of the footer counts background work: `1 shell`, `2 shells`, `1 monitor`, or
/// several such joined by commas, as `1 shell, 1 monitor`
///
/// # Arguments
///
/// * `part` - The part, between the footer's `·`s
fn counts_background(part: &str) -> bool {
    // each piece a count and the kind of work it counts
    let counts = |piece: &str| {
        let words: Vec<&str> = piece.split_whitespace().collect();
        matches!(
            words.as_slice(),
            [count, "shell" | "shells" | "monitor" | "monitors"]
                if !count.is_empty() && count.chars().all(|c| c.is_ascii_digit())
        )
    };
    !part.is_empty() && part.split(',').all(counts)
}

/// The sign Claude Code's input box starts with
const PROMPT: char = '❯';

/// Whether a line of text is one of the rules Claude Code draws above and below its input box
///
/// Once Claude Code names a session, it writes the name into the top rule's right end, as
/// `──── write-a-txt-file ─`, so a rule may hold a label between its dashes.
///
/// # Arguments
///
/// * `text` - The line's text, without its escape codes
fn rule(text: &str) -> bool {
    // a line of the box-drawing dash, end to end, around any label
    let text = text.trim();
    let dashes = text.chars().filter(|c| *c == '─').count();
    dashes >= 10 && text.starts_with('─') && text.ends_with('─')
}

/// A screen line's text without its escape codes, and the part of that text not drawn faint
///
/// # Arguments
///
/// * `line` - The line, escape codes and all
fn styled(line: &str) -> (String, String) {
    let mut text = String::new();
    let mut kept = String::new();
    let mut faint = false;
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        // a character drawn on screen, kept unless it is faint
        if c != '\x1b' {
            text.push(c);
            if !faint {
                kept.push(c);
            }
            continue;
        }
        match chars.next() {
            // a control sequence runs to its final byte, and SGR's sets how text is drawn
            Some('[') => {
                let mut params = String::new();
                for c in chars.by_ref() {
                    if ('@'..='~').contains(&c) {
                        if c == 'm' {
                            faint = sgr(&params, faint);
                        }
                        break;
                    }
                    params.push(c);
                }
            }
            // an operating system command runs to BEL or ST
            Some(']') => {
                while let Some(c) = chars.next() {
                    if c == '\x07' {
                        break;
                    }
                    if c == '\x1b' {
                        chars.next();
                        break;
                    }
                }
            }
            // any other escape is two characters long
            _ => {}
        }
    }
    (text, kept)
}

/// Whether text is drawn faint after an SGR sequence, given whether it was before
///
/// # Arguments
///
/// * `params` - The sequence's parameters, such as `38;2;153;153;153` or `2`
/// * `faint` - Whether text was faint before it
fn sgr(params: &str, mut faint: bool) -> bool {
    let codes: Vec<&str> = params.split(';').collect();
    let mut at = 0;
    while at < codes.len() {
        match codes[at] {
            // a reset, and normal intensity, end faint text
            "" | "0" | "22" => faint = false,
            // faint begins it
            "2" => faint = true,
            // a colour's own numbers are no codes of their own, so `38;2;…` isn't faint
            "38" | "48" | "58" => match codes.get(at + 1) {
                Some(&"5") => at += 2,
                Some(&"2") => at += 4,
                _ => {}
            },
            _ => {}
        }
        at += 1;
    }
    faint
}

/// What `claude agents --json` says of the interactive session a Claude Code process runs
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Agent {
    /// The session it runs now, which a clear changes
    pub session: String,
    /// Whether it waits on the user, rather than working through a turn
    pub idle: bool,
}

/// One entry `claude agents --json` lists, the parts reef reads
#[derive(Debug, Deserialize)]
struct Listed {
    /// The Claude Code process, which interactive sessions name
    #[serde(default)]
    pid: Option<u32>,
    /// `interactive`, or `background` for a session running on its own
    #[serde(default)]
    kind: Option<String>,
    /// The session's id
    #[serde(default, rename = "sessionId")]
    session_id: Option<String>,
    /// `idle` or `busy`, for an interactive session
    #[serde(default)]
    status: Option<String>,
}

/// The interactive session a Claude Code process runs, from what `claude agents --json`
/// printed, or `None` if the process runs none
///
/// # Arguments
///
/// * `listed` - What `claude agents --json` printed
/// * `pid` - The Claude Code process, `CLAUDE_PID`
///
/// # Examples
///
/// ```
/// use reef::clear::agent;
///
/// let listed = r#"[{"pid": 7, "kind": "interactive", "sessionId": "s1", "status": "idle"}]"#;
/// let found = agent(listed, 7).unwrap().unwrap();
/// assert_eq!((found.session.as_str(), found.idle), ("s1", true));
/// assert_eq!(agent(listed, 8).unwrap(), None);
/// ```
pub fn agent(listed: &str, pid: u32) -> anyhow::Result<Option<Agent>> {
    // every session Claude Code runs on this machine
    let listed: Vec<Listed> = serde_json::from_str(listed)
        .map_err(|error| anyhow::anyhow!("`claude agents --json` printed no list: {error}"))?;
    // the interactive one this process runs
    let found = listed
        .into_iter()
        .find(|entry| entry.pid == Some(pid) && entry.kind.as_deref() == Some("interactive"));
    Ok(found.and_then(|entry| {
        Some(Agent {
            session: entry.session_id?,
            idle: entry.status.as_deref() == Some("idle"),
        })
    }))
}

/// Asks Claude Code what session a process of it runs, and whether it is idle
///
/// # Arguments
///
/// * `pid` - The Claude Code process, `CLAUDE_PID`
pub(crate) async fn agent_of(pid: u32) -> anyhow::Result<Option<Agent>> {
    // the sessions Claude Code runs, as JSON for scripts
    let mut command = tokio::process::Command::new("claude");
    command.args(["agents", "--json"]).stdin(Stdio::null());
    let listed = ran(command).await?;
    agent(&String::from_utf8_lossy(&listed), pid)
}

/// What the injector waits on before it types into a session
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Watch {
    /// The node the loop must hold, or `None` for a loop holding none
    pub holds: Option<NodeName>,
    /// The node whose end the loop must have acted on last
    pub acted: Option<NodeName>,
    /// Whether a paused loop is still typed into
    pub paused: bool,
    /// The session typed into, which the Claude Code process must still run
    pub session: String,
    /// Whether the session was seen idle, so a turn after it is one reef didn't type
    pub idle_seen: bool,
}

impl Watch {
    /// Waits on a session, not seen idle yet, while the loop stands as an order says
    ///
    /// # Arguments
    ///
    /// * `order` - Where the loop must stand
    /// * `session` - The session to type into
    pub fn new(order: &Clear, session: String) -> Watch {
        Watch {
            holds: order.holds.clone(),
            acted: order.acted.clone(),
            paused: order.paused,
            session,
            idle_seen: false,
        }
    }

    /// The same watch, the session seen idle already, so any turn from now is one reef didn't
    /// type
    pub fn seen_idle(mut self) -> Watch {
        self.idle_seen = true;
        self
    }

    /// Says how the loop left where it had to stand
    fn moved(&self) -> String {
        match &self.holds {
            Some(node) => format!("the loop moved on from `{node}`"),
            None => "the loop took a node meanwhile".to_string(),
        }
    }
}

/// What the injector waits on, as its judge tells it apart (C155)
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Waiting {
    /// A turn runs: the footer says `esc to interrupt`, or nothing tells it from one
    Turn,
    /// Background shells or monitors run with no turn, the session busy, its box empty and its
    /// footer counting them, as `1 shell`
    Background(String),
    /// The input box holds a draft
    Draft,
    /// No input box is on screen, such as while a dialog is up
    NoBox,
}

impl Waiting {
    /// What its log calls it
    ///
    /// # Examples
    ///
    /// ```
    /// use reef::clear::Waiting;
    ///
    /// assert_eq!(Waiting::Background("1 shell".to_string()).said(), "background work (1 shell)");
    /// assert_eq!(Waiting::Draft.said(), "a draft in the input box");
    /// ```
    pub fn said(&self) -> String {
        match self {
            Waiting::Turn => "a turn running".to_string(),
            Waiting::Background(counted) => format!("background work ({counted})"),
            Waiting::Draft => "a draft in the input box".to_string(),
            Waiting::NoBox => "a screen with no input box, such as a dialog's".to_string(),
        }
    }
}

/// What the injector does next
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Step {
    /// Look again in a moment, waiting on this
    Wait(Waiting),
    /// Type now: the session is idle and its box empty
    Type,
    /// Step aside without typing, for this reason, the loop still between nodes, so the user
    /// carries on with `/clear` and `next`, or `! reef start`, and the loop says why
    Aside(String),
    /// End without typing, for this reason: the loop, the session or Claude Code moved on, so
    /// nothing waits on reef
    Quit(String),
}

/// Why the injector ended without typing
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Left {
    /// It stepped aside with the loop still between nodes, which the loop's state then says
    Aside(String),
    /// The loop, the session or Claude Code moved on
    Quit(String),
}

impl Left {
    /// Why it ended
    pub fn why(&self) -> &str {
        match self {
            Left::Aside(why) | Left::Quit(why) => why,
        }
    }
}

/// Why the injector steps aside once it has waited long enough on a wait, if it has: ten minutes
/// on a turn, a draft or a screen with no box, and never on background work, which it waits on
/// for as long as it runs, since clearing over it would leave its notification to start a turn
/// in the new session
///
/// # Arguments
///
/// * `waiting` - What it waits on
/// * `waited` - How long it has waited since it last saw background work, or since it started
///
/// # Examples
///
/// ```
/// use reef::clear::{Waiting, patience};
/// use std::time::Duration;
///
/// let hour = Duration::from_secs(3600);
/// assert_eq!(patience(&Waiting::Draft, hour).as_deref(), Some("waited 10 minutes on a draft in the input box"));
/// assert_eq!(patience(&Waiting::Background("1 shell".to_string()), hour), None);
/// assert_eq!(patience(&Waiting::Turn, Duration::from_secs(60)), None);
/// ```
pub fn patience(waiting: &Waiting, waited: Duration) -> Option<String> {
    match waiting {
        // background work ends by itself or is stopped
        Waiting::Background(_) => None,
        _ if waited >= PATIENCE => Some(format!(
            "waited {} minutes on {}",
            PATIENCE.as_secs() / 60,
            waiting.said()
        )),
        _ => None,
    }
}

/// What a busy session waits on, as its screen tells it: background work alone, with no turn
/// and an empty box; a draft beside background work; else a turn
///
/// # Arguments
///
/// * `seen` - What the screen shows
fn busy_on(seen: &Seen) -> Waiting {
    match (&seen.background, seen.turn, seen.input.as_deref()) {
        (Some(_), false, Some(input)) if !input.is_empty() => Waiting::Draft,
        (Some(counted), false, Some(_)) => Waiting::Background(counted.clone()),
        _ => Waiting::Turn,
    }
}

/// The edit that tells a pane's loop why reef stepped aside, from where the order says the loop
/// stood, so it is kept only while the loop still stands there
///
/// # Arguments
///
/// * `order` - Where the loop stood, as the injector was handed it or as its hold left it
/// * `why` - Why it stepped aside
///
/// # Examples
///
/// ```
/// use reef::clear::{Clear, aside_edit};
/// use reef_api::LoopEdit;
///
/// let done = "reef/central/C61".parse().unwrap();
/// let order = Clear::after("zellij:work:3".parse().unwrap(), "s1".to_string(), 4242, done);
/// let edit = aside_edit(&order, "waited 10 minutes on a turn running");
/// assert!(matches!(edit, LoopEdit::Aside { holds: Some(_), acted: Some(_), .. }));
/// ```
pub fn aside_edit(order: &Clear, why: &str) -> LoopEdit {
    LoopEdit::Aside {
        holds: order.holds.clone(),
        acted: order.acted.clone(),
        why: why.to_string(),
    }
}

/// Judges whether the injector types now, waits or steps aside, from where the pane's loop, the
/// Claude Code process and the input box stand
///
/// # Arguments
///
/// * `watch` - What it waits on, which records the session being seen idle
/// * `feeding` - The pane's loop, if it still has one
/// * `agent` - What the Claude Code process runs, if it still runs
/// * `seen` - What the pane's screen shows: its box and its footer
pub fn judge(
    watch: &mut Watch,
    feeding: Option<&Loop>,
    agent: Option<&Agent>,
    seen: &Seen,
) -> Step {
    // the loop must still stand as it was handed off: running, unless a paused one is typed
    // into, and holding and having acted on the nodes it did
    let Some(feeding) = feeding else {
        return Step::Quit("the pane's loop was stopped".to_string());
    };
    if feeding.state != LoopState::Running && !watch.paused {
        return Step::Quit("the loop was paused".to_string());
    }
    if feeding.node != watch.holds || feeding.acted != watch.acted {
        return Step::Quit(watch.moved());
    }
    // and Claude Code must still run the session typed into
    let Some(agent) = agent else {
        return Step::Quit("Claude Code no longer runs in the pane".to_string());
    };
    if agent.session != watch.session {
        return Step::Quit(format!("session {} was cleared already", watch.session));
    }
    // a turn after it was idle is one the user, or something else, started; before, it is the
    // last turn's own end, or background work it left running
    if !agent.idle {
        return match watch.idle_seen {
            true => Step::Aside("a turn started that reef didn't type".to_string()),
            false => Step::Wait(busy_on(seen)),
        };
    }
    watch.idle_seen = true;
    // typed only into an empty box, never over a draft or where no box is drawn
    match seen.input.as_deref() {
        Some("") => Step::Type,
        Some(_) => Step::Wait(Waiting::Draft),
        None => Step::Wait(Waiting::NoBox),
    }
}

/// Clears the session running in the pane, if the order says to, and asks for the next node,
/// once it is idle and its box empty, or steps aside, saying why; an order that waits first waits
/// for a node to be queued, and holds it for the loop
///
/// A step aside with the loop still between nodes is told to the loop too, so `reef loop ls` and
/// the sessions panel say why the next node didn't start (C155).
///
/// # Arguments
///
/// * `client` - The service's client
/// * `order` - Where to type, where the loop must stand, and whether to clear or wait first
/// * `log` - Where to say what it did
pub async fn run<W: Write>(client: &Client, order: &Clear, log: &mut W) -> anyhow::Result<()> {
    // only a multiplexer's pane can be typed into
    let Some(typist) = Typist::for_pane(&order.pane) else {
        anyhow::bail!(
            "{} is no zellij or tmux pane, so reef can't type into it",
            order.pane.describe()
        );
    };
    let mut order = order.clone();
    // a loop with nothing queued ready waits for a node first, holding it once one is ready
    let mut watch = Watch::new(&order, order.session.clone());
    if order.waits {
        let waiting = format!("waiting for a queued node for session {}", order.session);
        note(log, &order.pane, &waiting)?;
        match crate::wait::until_ready(client, &order, &typist, log).await? {
            // held for the loop, which must stand as the hold left it from now on
            Ready::Held(held) => {
                if let Some(node) = &held.node {
                    note(log, &order.pane, &format!("took `{node}` for the loop"))?;
                }
                order.holds = held.node;
                order.acted = held.acted;
            }
            // a round or a group, which next_task takes itself
            Ready::Ready(node) => {
                note(
                    log,
                    &order.pane,
                    &format!("`{node}` is ready, for next_task"),
                )?;
            }
            Ready::Left(left) => {
                let said = format!("stopped waiting: {}", left.why());
                return left_off(client, &order, log, &said, &left).await;
            }
        }
        // the session was idle with nothing typed just now, so any turn from here isn't reef's
        watch = Watch::new(&order, order.session.clone()).seen_idle();
    }
    let started = Instant::now();
    // its patience runs from the last look at background work, else from its start
    let mut since = started;
    if order.clears {
        // the session that stopped is cleared once it is idle with nothing typed
        note(
            log,
            &order.pane,
            &format!("clearing session {}", order.session),
        )?;
        let settled = settle(
            client,
            &order,
            &typist,
            &mut watch,
            (started, &mut since),
            log,
        );
        if let Some(left) = settled.await? {
            let said = format!("stepped aside before `/clear`: {}", left.why());
            return left_off(client, &order, log, &said, &left).await;
        }
        if !typed(&typist, "/clear").await? {
            let said = "the box held more than `/clear`, so Enter wasn't pressed";
            let left = Left::Aside(said.to_string());
            return left_off(client, &order, log, said, &left).await;
        }
        note(log, &order.pane, "typed `/clear`")?;
        // then the clear's new session, in the same process
        let Some(session) = cleared(&order).await? else {
            let said = "no new session followed `/clear`";
            let left = Left::Aside(said.to_string());
            return left_off(client, &order, log, said, &left).await;
        };
        watch = Watch::new(&order, session);
    }
    // which asks for the next node once it too is idle with nothing typed
    let session = watch.session.clone();
    let settled = settle(
        client,
        &order,
        &typist,
        &mut watch,
        (started, &mut since),
        log,
    );
    if let Some(left) = settled.await? {
        let said = format!("stepped aside before the kickoff: {}", left.why());
        return left_off(client, &order, log, &said, &left).await;
    }
    if !typed(&typist, KICKOFF).await? {
        let said = "the box held more than the kickoff, so Enter wasn't pressed";
        let left = Left::Aside(said.to_string());
        return left_off(client, &order, log, said, &left).await;
    }
    note(
        log,
        &order.pane,
        &format!("asked session {session} for the next node"),
    )?;
    Ok(())
}

/// Writes a line of what the injector did to its log, naming the pane it types into
///
/// # Arguments
///
/// * `log` - Where to say it
/// * `pane` - The pane
/// * `what` - What it did
pub(crate) fn note<W: Write>(log: &mut W, pane: &Pane, what: &str) -> anyhow::Result<()> {
    writeln!(log, "reef: {pane}: {what}")?;
    Ok(())
}

/// Says why the injector ended without typing, and tells the loop why it stepped aside, if it
/// did with the loop still between nodes; a service that can't keep that, such as one older than
/// C155, is said in the log
///
/// # Arguments
///
/// * `client` - The service's client
/// * `order` - Where the loop stood, as the injector was handed it or as its hold left it
/// * `log` - Where to say it
/// * `said` - What the log says of it
/// * `left` - Why it ended
async fn left_off<W: Write>(
    client: &Client,
    order: &Clear,
    log: &mut W,
    said: &str,
    left: &Left,
) -> anyhow::Result<()> {
    note(log, &order.pane, said)?;
    // only a step aside leaves the next node to the user
    let Left::Aside(why) = left else {
        return Ok(());
    };
    let edit = EditLoop {
        pane: order.pane.clone(),
        edit: aside_edit(order, why),
    };
    if let Err(error) = client.edit_loop(&edit).await {
        note(
            log,
            &order.pane,
            &format!("couldn't tell the loop why: {error:#}"),
        )?;
    }
    Ok(())
}

/// Waits until a session can be typed into, or says why it never will be, saying in the log
/// each time what it waits on changes
///
/// # Arguments
///
/// * `client` - The service's client
/// * `order` - Where to type, and after which node
/// * `typist` - Types into the pane and reads it
/// * `watch` - What it waits on
/// * `clock` - When the injector started, which its polling runs from, and when it last saw
///   background work, else that start, which its patience runs from
/// * `log` - Where to say what it waits on
async fn settle<W: Write>(
    client: &Client,
    order: &Clear,
    typist: &Typist,
    watch: &mut Watch,
    clock: (Instant, &mut Instant),
    log: &mut W,
) -> anyhow::Result<Option<Left>> {
    let (started, since) = clock;
    let mut last: Option<Waiting> = None;
    loop {
        // where the loop, the Claude Code process and the screen stand now
        let loops = client.loops().await?;
        let feeding = loops.iter().find(|feeding| feeding.pane == order.pane);
        let agent = agent_of(order.pid).await?;
        let shown = seen(&typist.screen().await?);
        let waiting = match judge(watch, feeding, agent.as_ref(), &shown) {
            Step::Type => return Ok(None),
            Step::Aside(why) => return Ok(Some(Left::Aside(why))),
            Step::Quit(why) => return Ok(Some(Left::Quit(why))),
            Step::Wait(waiting) => waiting,
        };
        // background work is waited on for as long as it runs, so patience runs from after it
        if matches!(waiting, Waiting::Background(_)) {
            *since = Instant::now();
        }
        // a turn, a draft or no box is waited on, though not for ever
        if let Some(why) = patience(&waiting, since.elapsed()) {
            return Ok(Some(Left::Aside(why)));
        }
        if last.as_ref() != Some(&waiting) {
            let what = format!("waiting on {} in session {}", waiting.said(), watch.session);
            note(log, &order.pane, &what)?;
            last = Some(waiting);
        }
        // often at first, then slowly while it waits on a draft or background work
        let poll = match started.elapsed() < QUICK {
            true => POLL,
            false => SLOW_POLL,
        };
        tokio::time::sleep(poll).await;
    }
}

/// Types a line into an empty box, then presses Enter only if the box reads as that line alone
///
/// Returns whether Enter was pressed.
///
/// # Arguments
///
/// * `typist` - Types into the pane and reads it
/// * `line` - What to type
async fn typed(typist: &Typist, line: &str) -> anyhow::Result<bool> {
    // the line, then a moment for the TUI to settle, since a slash opens its command menu
    typist.text(line).await?;
    tokio::time::sleep(SETTLE).await;
    // a key the user pressed meanwhile is theirs, so their line is never sent
    let input = input_box(&typist.screen().await?);
    if !input.is_some_and(|input| same_words(&input, line)) {
        return Ok(false);
    }
    typist.enter().await?;
    Ok(true)
}

/// Whether the box reads as a line, however a narrow pane wrapped it
///
/// # Arguments
///
/// * `input` - What the box holds
/// * `line` - What was typed
fn same_words(input: &str, line: &str) -> bool {
    // a wrap splits the line between words, so the words alone are compared
    input.split_whitespace().eq(line.split_whitespace())
}

/// Waits for the session a clear starts in the same Claude Code process, which has a new id
///
/// # Arguments
///
/// * `order` - The session cleared, and the process it ran in
async fn cleared(order: &Clear) -> anyhow::Result<Option<String>> {
    let started = Instant::now();
    loop {
        // the process's session, once it isn't the one cleared
        match agent_of(order.pid).await? {
            None => return Ok(None),
            Some(agent) if agent.session != order.session => return Ok(Some(agent.session)),
            Some(_) if started.elapsed() >= CLEARING => return Ok(None),
            Some(_) => tokio::time::sleep(POLL).await,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{
        Agent, Clear, Seen, Step, Waiting, Watch, agent, aside_edit, hand_off, input_box, judge,
        order, patience, same_words, seen, sgr,
    };
    use crate::task::Ending;
    use reef_api::{Loop, LoopEdit, LoopState, Pane};
    use reef_model::NodeName;
    use std::time::Duration;

    /// Names a node of `reef/central`
    ///
    /// # Arguments
    ///
    /// * `id` - The node's id
    fn named(id: &str) -> NodeName {
        format!("reef/central/{id}").parse().unwrap()
    }

    /// A running loop in a zellij pane, holding a node whose end it acted on
    ///
    /// # Arguments
    ///
    /// * `node` - The id of the node it holds and acted on
    fn between(node: &str) -> Loop {
        Loop {
            changed_by: reef_api::Author::default(),
            started_by: reef_api::Author::default(),
            pane: "zellij:work:3".parse::<Pane>().unwrap(),
            project: "reef".to_string(),
            plan: None,
            session: Some("s1".to_string()),
            node: Some(named(node)),
            acted: Some(named(node)),
            planned: None,
            auto: Vec::new(),
            state: LoopState::Running,
            version: 4,
            started_at: 1,
            width: 1,
            opens: true,
            pid: None,
            members: Vec::new(),
            aside: None,
        }
    }

    /// A screen whose box is empty and whose footer says nothing
    fn empty() -> Seen {
        Seen::boxed(Some(""))
    }

    /// An idle or busy session
    ///
    /// # Arguments
    ///
    /// * `session` - The session's id
    /// * `idle` - Whether it waits on the user
    fn running(session: &str, idle: bool) -> Agent {
        Agent {
            session: session.to_string(),
            idle,
        }
    }

    /// An older Stop's order once a node of `reef/central` is done and another is next, in a
    /// zellij pane
    ///
    /// # Arguments
    ///
    /// * `done` - The id of the node done
    fn after(done: &str) -> Clear {
        Clear::after(
            "zellij:work:3".parse().unwrap(),
            "s1".to_string(),
            4242,
            named(done),
        )
    }

    /// The box is read as Claude Code 2.1.330 draws it in zellij and in tmux: empty under a
    /// faint placeholder or suggestion, under a rule holding the session's name, a draft of one
    /// line or two, `/clear` with its menu open above it, and the last box after a clear's own
    /// line in the transcript
    #[test]
    fn the_box_is_read_from_zellij_and_tmux_screens() {
        // what each screen's box holds, as each multiplexer dumped it
        let screens = [
            (include_str!("clear/zellij-placeholder.ansi"), ""),
            (include_str!("clear/tmux-placeholder.ansi"), ""),
            (include_str!("clear/tmux-suggestion.ansi"), ""),
            (include_str!("clear/zellij-busy.ansi"), ""),
            (include_str!("clear/tmux-busy.ansi"), ""),
            (include_str!("clear/zellij-cleared.ansi"), ""),
            (include_str!("clear/zellij-named.ansi"), ""),
            (include_str!("clear/tmux-cleared.ansi"), ""),
            (include_str!("clear/zellij-draft.ansi"), "half a thought"),
            (include_str!("clear/tmux-draft.ansi"), "half a thought"),
            (
                include_str!("clear/zellij-draft-lines.ansi"),
                "half a thought\n  and a second line",
            ),
            (
                include_str!("clear/tmux-draft-lines.ansi"),
                "half a thought\n  and a second line",
            ),
            (include_str!("clear/zellij-clear-menu.ansi"), "/clear"),
            (include_str!("clear/tmux-clear-menu.ansi"), "/clear"),
        ];
        for (at, (screen, typed)) in screens.iter().enumerate() {
            assert_eq!(input_box(screen).as_deref(), Some(*typed), "screen {at}");
        }
    }

    /// A screen with no input box on it, a shell's or a dialog's, holds no box to type into
    #[test]
    fn a_screen_without_the_box_has_none() {
        // a shell once Claude Code has exited
        assert_eq!(input_box("user@host:~/src$ \n\n"), None);
        // the trust dialog, whose choice is a prompt line under no rule of its own
        let rule = "─".repeat(60);
        let dialog = format!(
            "{rule}\n Accessing workspace:\n /src/tui\n\n ❯ No, exit\n   Yes, I trust this \
             folder\n\n Enter to confirm · Esc to cancel\n"
        );
        assert_eq!(input_box(&dialog), None);
        // a box never closed by its rule is no box
        assert_eq!(input_box(&format!("{rule}\n❯ \n")), None);
        // nor is a line of dashes that a label ends, as a tool's output might draw
        let labelled = format!("{rule} notes\n❯ \n{rule}\n");
        assert_eq!(input_box(&labelled), None);
    }

    /// A colour's own numbers never read as faint, and a reset or normal intensity ends it
    #[test]
    fn only_sgr_two_is_faint() {
        // a truecolour or 256-colour grey isn't faint, though a 2 is among its numbers
        assert!(!sgr("38;2;153;153;153", false));
        assert!(!sgr("38;5;2", false));
        assert!(!sgr("48;2;2;2;2", false));
        // faint, alone or after other codes
        assert!(sgr("2", false));
        assert!(sgr("39;49;2", false));
        assert!(sgr("38;2;1;2;3;2", false));
        // and a reset or normal intensity ends it, as zellij writes before each run of text
        for ended in ["", "0", "22", "2;22"] {
            assert!(!sgr(ended, true), "{ended}");
        }
        // other codes leave it as it was
        assert!(sgr("39", true));
        assert!(!sgr("1", false));
    }

    /// The process's interactive session is found by its pid, and a background one by the same
    /// process is never it
    #[test]
    fn the_session_is_found_by_its_process() {
        // an interactive session busy, another idle, and a background session that has no pid
        let listed = r#"[
            {"id": "3c59e498", "kind": "background", "sessionId": "b1", "state": "blocked"},
            {"pid": 8700, "kind": "interactive", "sessionId": "s1", "status": "idle"},
            {"pid": 4242, "kind": "interactive", "sessionId": "s2", "status": "busy"}
        ]"#;
        assert_eq!(agent(listed, 8700).unwrap(), Some(running("s1", true)));
        assert_eq!(agent(listed, 4242).unwrap(), Some(running("s2", false)));
        // a process that runs no session, or isn't Claude Code's
        assert_eq!(agent(listed, 1).unwrap(), None);
        assert_eq!(agent("[]", 8700).unwrap(), None);
        // and output that isn't a list is an error
        assert!(agent("not json", 8700).is_err());
    }

    /// It waits while the session works through the turn that ended the node, and while the box
    /// holds a draft or isn't drawn, then types once the session is idle and the box empty
    #[test]
    fn it_types_only_into_an_idle_session_with_an_empty_box() {
        let feeding = between("C61");
        let mut watch = Watch::new(&after("C61"), "s1".to_string());
        // still busy, just after the Stop, is waited on as a turn
        let busy = running("s1", false);
        assert_eq!(
            judge(&mut watch, Some(&feeding), Some(&busy), &empty()),
            Step::Wait(Waiting::Turn)
        );
        assert!(!watch.idle_seen);
        // idle with a draft, or with no box drawn, is waited on too
        let idle = running("s1", true);
        for (input, waiting) in [
            (Some("half a thought"), Waiting::Draft),
            (Some("/cl"), Waiting::Draft),
            (None, Waiting::NoBox),
        ] {
            assert_eq!(
                judge(&mut watch, Some(&feeding), Some(&idle), &Seen::boxed(input)),
                Step::Wait(waiting),
                "{input:?}"
            );
        }
        assert!(watch.idle_seen);
        // idle with an empty box is typed into
        assert_eq!(
            judge(&mut watch, Some(&feeding), Some(&idle), &empty()),
            Step::Type
        );
    }

    /// It steps aside once the user sends a prompt of their own, the loop is paused, stopped or
    /// moved on, or the session is cleared or gone
    #[test]
    fn it_steps_aside_when_the_session_or_loop_moves_on() {
        let feeding = between("C61");
        let idle = running("s1", true);
        let quits = |watch: &mut Watch, feeding: Option<&Loop>, agent: Option<&Agent>| {
            matches!(judge(watch, feeding, agent, &empty()), Step::Quit(_))
        };
        // a turn once it was seen idle is the user's own prompt, which it steps aside for,
        // leaving the loop between nodes
        let mut watch = Watch::new(&after("C61"), "s1".to_string());
        judge(
            &mut watch,
            Some(&feeding),
            Some(&idle),
            &Seen::boxed(Some("a draft")),
        );
        assert_eq!(
            judge(
                &mut watch,
                Some(&feeding),
                Some(&running("s1", false)),
                &empty()
            ),
            Step::Aside("a turn started that reef didn't type".to_string())
        );
        // a loop stopped, paused, or holding another node
        let mut watch = Watch::new(&after("C61"), "s1".to_string());
        assert!(quits(&mut watch, None, Some(&idle)));
        let paused = Loop {
            state: LoopState::Paused,
            ..feeding.clone()
        };
        assert!(quits(&mut watch, Some(&paused), Some(&idle)));
        let took = Loop {
            node: Some(named("C60")),
            ..feeding.clone()
        };
        assert!(quits(&mut watch, Some(&took), Some(&idle)));
        let unacted = Loop {
            acted: Some(named("C41")),
            ..feeding.clone()
        };
        assert!(quits(&mut watch, Some(&unacted), Some(&idle)));
        // a session cleared already, by the user, or a Claude Code that exited
        assert!(quits(
            &mut watch,
            Some(&feeding),
            Some(&running("s2", true))
        ));
        assert!(quits(&mut watch, Some(&feeding), None));
    }

    /// The footer under the box says whether a turn runs and what background work it counts,
    /// as Claude Code 2.1.332 draws it in zellij and in tmux: a turn's `esc to interrupt`, a
    /// background shell's `1 shell`, a shell and a monitor's `1 shell, 1 monitor`, and an idle
    /// session's neither, its `← 1 agent` counting no background work
    #[test]
    fn the_footer_tells_a_turn_from_background_work() {
        // (screen, a turn, background work, what the box holds)
        let screens = [
            (include_str!("clear/zellij-busy.ansi"), true, None, ""),
            (include_str!("clear/tmux-busy.ansi"), true, None, ""),
            (
                include_str!("clear/tmux-background.ansi"),
                false,
                Some("1 shell"),
                "",
            ),
            (
                include_str!("clear/zellij-background.ansi"),
                false,
                Some("1 shell, 1 monitor"),
                "",
            ),
            (include_str!("clear/zellij-cleared.ansi"), false, None, ""),
            (include_str!("clear/tmux-cleared.ansi"), false, None, ""),
            (
                include_str!("clear/zellij-placeholder.ansi"),
                false,
                None,
                "",
            ),
            (
                include_str!("clear/tmux-draft.ansi"),
                false,
                None,
                "half a thought",
            ),
        ];
        for (at, (screen, turn, background, input)) in screens.iter().enumerate() {
            let found = seen(screen);
            assert_eq!(found.turn, *turn, "screen {at}");
            assert_eq!(found.background.as_deref(), *background, "screen {at}");
            assert_eq!(found.input.as_deref(), Some(*input), "screen {at}");
        }
        // a monitor's event starts a turn beside the background work, as the probe saw
        let rule = "─".repeat(40);
        let both = format!(
            "{rule}\n❯ \n{rule}\n  ⏵⏵ auto mode on · 1 monitor · esc to interrupt · ← 1 agent\n"
        );
        let found = seen(&both);
        assert!(found.turn);
        assert_eq!(found.background.as_deref(), Some("1 monitor"));
        // the count of a turn's line above the box, and parts that count no work, are no footer
        let above = format!(
            "✻ Cooked for 2s · 1 shell still running\n{rule}\n❯ \n{rule}\n  2 files · 3 tests\n"
        );
        assert_eq!(seen(&above).background, None);
        // and a screen with no box shows nothing
        assert_eq!(seen("user@host:~/src$ \n"), Seen::default());
    }

    /// The judge tells a running turn, background work alone and a draft apart while it waits
    /// on a busy session: background work only with no turn and an empty box, a draft beside it
    /// as a draft, and anything else busy as a turn
    #[test]
    fn the_judge_tells_its_waits_apart() {
        let feeding = between("C61");
        let busy = running("s1", false);
        let judged = |shown: &Seen| {
            let mut watch = Watch::new(&after("C61"), "s1".to_string());
            judge(&mut watch, Some(&feeding), Some(&busy), shown)
        };
        let background = |turn: bool, input: &str| Seen {
            input: Some(input.to_string()),
            turn,
            background: Some("1 shell".to_string()),
        };
        // the probe's own screens: a turn, then a shell left running
        assert_eq!(
            judged(&seen(include_str!("clear/tmux-busy.ansi"))),
            Step::Wait(Waiting::Turn)
        );
        assert_eq!(
            judged(&seen(include_str!("clear/tmux-background.ansi"))),
            Step::Wait(Waiting::Background("1 shell".to_string()))
        );
        assert_eq!(
            judged(&seen(include_str!("clear/zellij-background.ansi"))),
            Step::Wait(Waiting::Background("1 shell, 1 monitor".to_string()))
        );
        // a turn beside background work is a turn, and a draft beside it a draft
        assert_eq!(judged(&background(true, "")), Step::Wait(Waiting::Turn));
        assert_eq!(
            judged(&background(false, "half")),
            Step::Wait(Waiting::Draft)
        );
        // busy with no footer to go on, or no box, is a turn
        assert_eq!(judged(&empty()), Step::Wait(Waiting::Turn));
        assert_eq!(judged(&Seen::default()), Step::Wait(Waiting::Turn));
        // and none of them sees the session idle, so its end is still waited out
        let mut watch = Watch::new(&after("C61"), "s1".to_string());
        judge(
            &mut watch,
            Some(&feeding),
            Some(&busy),
            &background(false, ""),
        );
        assert!(!watch.idle_seen);
    }

    /// A step aside names the wait it gave up on, after ten minutes on a turn, a draft or a
    /// screen with no box, and never on background work; the loop is told the same words, from
    /// where the order says it stood
    #[test]
    fn a_step_aside_names_its_wait() {
        let ten = Duration::from_secs(600);
        let said = [
            (Waiting::Turn, "waited 10 minutes on a turn running"),
            (
                Waiting::Draft,
                "waited 10 minutes on a draft in the input box",
            ),
            (
                Waiting::NoBox,
                "waited 10 minutes on a screen with no input box, such as a dialog's",
            ),
        ];
        for (waiting, why) in said {
            assert_eq!(patience(&waiting, ten).as_deref(), Some(why));
            assert_eq!(patience(&waiting, ten - Duration::from_secs(1)), None);
        }
        // background work is waited on for as long as it runs
        let background = Waiting::Background("1 monitor".to_string());
        assert_eq!(patience(&background, ten * 6), None);
        assert_eq!(background.said(), "background work (1 monitor)");
        // the loop is told why from where it stood: holding C61 and having acted on its end
        let why = "waited 10 minutes on a draft in the input box";
        assert_eq!(
            aside_edit(&after("C61"), why),
            LoopEdit::Aside {
                holds: Some(named("C61")),
                acted: Some(named("C61")),
                why: why.to_string(),
            }
        );
    }

    /// A line wrapped by a narrow pane still reads as the line typed, and one with more in it
    /// doesn't
    #[test]
    fn a_wrapped_line_reads_as_typed() {
        let kickoff = "Take the next node from reef's loop with next_task";
        assert!(same_words(
            "Take the next node from reef's\n  loop with next_task",
            kickoff
        ));
        assert!(same_words("/clear", "/clear"));
        assert!(!same_words("half a thought/clear", "/clear"));
        assert!(!same_words("", "/clear"));
    }

    /// The injector is handed a node's end only when another is next, in a zellij or tmux pane,
    /// with the session and its Claude Code process named, and holds the next node before it
    /// clears, so the kickoff names the session for it
    #[test]
    fn only_a_next_node_in_a_typed_pane_is_cleared_after() {
        let done = named("C41");
        let next = Ending::Next {
            done: done.clone(),
            next: named("C61"),
            round: false,
        };
        let zellij: Pane = "zellij:work:3".parse().unwrap();
        let session = || Some("s1".to_string());
        // a zellij or tmux pane, its session and its process named, holds the next node, then
        // is cleared after the node done
        let after = order(&next, Some(&zellij), session(), Some(4242)).unwrap();
        assert_eq!(
            after,
            Clear::waiting(
                zellij.clone(),
                "s1".to_string(),
                4242,
                Some(done.clone()),
                Some(done.clone())
            )
        );
        assert!(after.waits && after.clears && !after.paused);
        let tmux: Pane = "tmux:/tmp/tmux-1000/default:%3".parse().unwrap();
        assert!(order(&next, Some(&tmux), session(), Some(4242)).is_some());
        // a Claude Code process with no multiplexer, or no pane, is the user's to clear
        let bare = Pane::Claude { pid: 4242 };
        assert_eq!(order(&next, Some(&bare), session(), Some(4242)), None);
        assert_eq!(order(&next, None, session(), Some(4242)), None);
        // as is a session or a process Claude Code didn't name
        assert_eq!(order(&next, Some(&zellij), None, Some(4242)), None);
        assert_eq!(
            order(&next, Some(&zellij), Some(" ".to_string()), Some(4242)),
            None
        );
        assert_eq!(order(&next, Some(&zellij), session(), None), None);
        // nothing queued ready waits for a node, then clears the session that worked this one
        let waits = order(
            &Ending::Finished(done.clone()),
            Some(&zellij),
            session(),
            Some(4242),
        )
        .unwrap();
        assert_eq!(
            waits,
            Clear::waiting(
                zellij.clone(),
                "s1".to_string(),
                4242,
                Some(done.clone()),
                Some(done.clone())
            )
        );
        assert!(waits.waits && waits.clears && !waits.paused);
        assert_eq!(
            order(
                &Ending::Finished(done.clone()),
                Some(&bare),
                session(),
                Some(4242)
            ),
            None
        );
        // and a pause, a group still worked or nothing to act on is typed nothing
        let waiting = Ending::Waiting {
            done: done.clone(),
            on: vec![named("C60")],
            member: false,
        };
        for ending in [Ending::Paused(done.clone()), waiting, Ending::Nothing] {
            assert_eq!(order(&ending, Some(&zellij), session(), Some(4242)), None);
        }
    }

    /// A loop that never worked a node waits with no `/clear`, and one a take left paused is
    /// typed into while it stays where the take left it
    #[test]
    fn a_new_or_paused_loop_is_typed_into_as_it_was_left() {
        let zellij: Pane = "zellij:work:3".parse().unwrap();
        let idle = running("s1", true);
        // a new loop holds none and acted on none, so its session isn't cleared first
        let fresh = Clear::waiting(zellij.clone(), "s1".to_string(), 4242, None, None);
        assert!(fresh.waits && !fresh.clears);
        let new = Loop {
            node: None,
            acted: None,
            ..between("C61")
        };
        let mut watch = Watch::new(&fresh, "s1".to_string());
        assert_eq!(
            judge(&mut watch, Some(&new), Some(&idle), &empty()),
            Step::Type
        );
        // once it holds a node it didn't, it moved on
        let mut watch = Watch::new(&fresh, "s1".to_string());
        assert_eq!(
            judge(&mut watch, Some(&between("C61")), Some(&idle), &empty()),
            Step::Quit("the loop took a node meanwhile".to_string())
        );
        // a take's paused loop, holding its one node, is typed into though paused
        let taken = Loop {
            node: Some(named("C70")),
            acted: None,
            state: LoopState::Paused,
            ..between("C61")
        };
        let kickoff = Clear::kickoff(zellij.clone(), "s1".to_string(), 4242, &taken, false);
        assert!(kickoff.paused && !kickoff.clears && !kickoff.waits);
        let mut watch = Watch::new(&kickoff, "s1".to_string());
        assert_eq!(
            judge(&mut watch, Some(&taken), Some(&idle), &empty()),
            Step::Type
        );
        // and so is it once a start sets it running, but not once it holds another node
        let running_again = Loop {
            state: LoopState::Running,
            ..taken.clone()
        };
        assert_eq!(
            judge(&mut watch, Some(&running_again), Some(&idle), &empty()),
            Step::Type
        );
        let other = Loop {
            node: Some(named("C71")),
            ..taken
        };
        assert_eq!(
            judge(&mut watch, Some(&other), Some(&idle), &empty()),
            Step::Quit("the loop moved on from `reef/central/C70`".to_string())
        );
        // a watch seen idle already takes the next busy look as a turn reef didn't type
        let mut watch = Watch::new(&after("C61"), "s1".to_string()).seen_idle();
        assert!(matches!(
            judge(
                &mut watch,
                Some(&between("C61")),
                Some(&running("s1", false)),
                &empty()
            ),
            Step::Aside(_)
        ));
    }

    /// Handing off starts the injector once where it can type, and says reef clears; where it
    /// can't, or the injector fails to start, it says `/clear`, then `next`, and why
    #[test]
    fn a_hand_off_says_who_clears() {
        let next = Ending::Next {
            done: named("C61"),
            next: named("C71"),
            round: false,
        };
        let zellij: Pane = "zellij:work:3".parse().unwrap();
        // a pane reef can type into starts the injector once, and says reef clears
        let mut started = Vec::new();
        let said = hand_off(
            &next,
            Some(&zellij),
            Some("s1".to_string()),
            Some(4242),
            |order| {
                started.push(order.clone());
                Ok(())
            },
        )
        .unwrap();
        assert_eq!(started.len(), 1);
        assert!(
            said.ends_with(
                "reef clears the context and asks for it once Claude is idle and the input box is \
                 empty"
            ),
            "{said}"
        );
        // an injector that fails to start leaves the clear to the user, saying why
        let said = hand_off(
            &next,
            Some(&zellij),
            Some("s1".to_string()),
            Some(4242),
            |_| anyhow::bail!("no such program"),
        )
        .unwrap();
        assert!(
            said.ends_with(
                "`/clear`, then say `next` (reef couldn't clear it itself: no such program)"
            ),
            "{said}"
        );
        // and nothing to act on starts nothing and says nothing
        let said = hand_off(
            &Ending::Nothing,
            Some(&zellij),
            Some("s1".to_string()),
            Some(4242),
            |_| unreachable!(),
        );
        assert_eq!(said, None);
    }
}
