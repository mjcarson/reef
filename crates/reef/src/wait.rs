//! The waiter: a loop with nothing queued ready waits in the background for a node to be queued,
//! then holds it and asks the session for it, typing nothing until there is one
//!
//! ```text
//! reef hook clear --pane KEY --session ID --pid PID [--holds NODE] [--acted NODE] [--clear] --wait
//! ```
//!
//! - **Started where the injector is** ([`crate::clear::hand_off`]): by Stop, at every node's end
//!   with another next or nothing queued ready, and by `! reef start`, for a new loop or one
//!   between nodes, in a zellij or tmux pane. It is the injector itself, in waiting mode. A node
//!   queued already is held at its first look, once the session is idle, so the kickoff's prompt
//!   names the session for it (C137).
//! - **No tokens while it waits.** It runs outside Claude, in a process of its own. Nothing is
//!   typed and no turn starts until a node is held for the loop, and nothing in Claude polls.
//! - **Every ten seconds** it asks central reef what next_task would take ([`task::waited`]),
//!   only while the session is idle with nothing typed, and every half second until it first
//!   sees the session idle, so a start's own turn is waited out at once.
//! - **The node is held before anything is typed,** so a node another loop took first never
//!   starts a turn that finds nothing, and the kickoff names the session for it (C137). A round of
//!   a done node's comments is held too, for a loop one node wide, and next_task starts it again.
//!   A round or a group for a loop wider than one is left for next_task to take, since it merges
//!   the last group's members first and opens the next group's panes.
//! - **Never in the user's way.** It steps aside once a turn starts that it didn't type: a
//!   prompt or a reply in the session's transcript since it was seen idle, which catches a turn
//!   that came and went between two looks ([`turns_in`]). Claude Code writes other records there
//!   while idle, writes a turn's last records only once its Stop hooks have run, and rewrites the
//!   file to keep its metadata at its end, so only a prompt or a reply made after the session
//!   was seen idle counts. So does the session busy after it was seen idle, as `claude agents
//!   --json` says. After it steps aside, the loop says why, and `! reef start` waits again.
//! - **Background work the last turn left is waited out** (C155). A background shell or monitor
//!   keeps the session busy, so it is never seen idle meanwhile, and the turn its notification
//!   starts is still the last one's. It looks every two seconds once it has waited half a
//!   minute, and its log says what it waits on each time that changes.
//! - **It ends** once the loop is paused, stopped or holds another node, the session is cleared,
//!   a session it saw attached is detached, Claude Code exits, or a newer waiter for the same
//!   Claude Code process takes over its lock, `$XDG_STATE_HOME/reef/wait/<CLAUDE_PID>`
//!   ([`Lock`]). It never outlives its Claude Code process, and has no time limit of its own.

use reef_api::Loop;
use reef_model::NodeName;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::Duration;
use tokio::time::Instant;

use crate::clear::{self, Agent, Clear, Left, Seen, Step, Typist, Waiting, Watch, seen};
use crate::client::Client;
use crate::follow;
use crate::task::{self, Found};

/// How often it asks again once the session was seen idle
pub const WAIT: Duration = Duration::from_secs(10);

/// How often it looks until it first sees the session idle, for its first half minute
const QUICK: Duration = Duration::from_millis(500);

/// How long it looks quickly for the session idle, before it looks every two seconds, as it
/// does while background work the last turn left keeps the session busy (C155)
const QUICKLY_FOR: Duration = Duration::from_secs(30);

/// How long it looks for the session's transcript before it steps aside
const FINDING: Duration = Duration::from_secs(30);

/// What came of a wait
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ready {
    /// A queued node, or a round, was held for the loop, which stands as the hold left it
    Held(Box<Loop>),
    /// A node is ready that next_task takes itself: a wider loop's round, or a group's first
    Ready(NodeName),
    /// It stepped aside, or ended, without typing
    Left(Left),
}

/// What one look while it waits makes of where things stand
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Look {
    /// Look again later, waiting on the session as this
    Wait(Waiting),
    /// The session is idle with an empty box, so it asks what is ready
    Ready,
    /// Step aside, for this reason, the loop still between nodes
    Aside(String),
    /// End, for this reason: the loop, the session or Claude Code moved on
    Quit(String),
}

/// Judges one look while it waits, from where the loop, the Claude Code process, the session's
/// transcript, its attachment and its box stand
///
/// # Arguments
///
/// * `watch` - What it waits on, which records the session being seen idle
/// * `feeding` - The pane's loop, if it still has one
/// * `agent` - What the Claude Code process runs, if it still runs
/// * `turned` - Whether the transcript holds a prompt or a reply made since the session was first
///   seen idle
/// * `detached` - Whether the session, once seen attached to central reef, is detached now
/// * `seen` - What the pane's screen shows: its box and its footer
///
/// # Examples
///
/// ```
/// use reef::clear::{Clear, Seen, Watch};
/// use reef::wait::{Look, judge};
///
/// let order = Clear::waiting("zellij:work:3".parse().unwrap(), "s1".to_string(), 7, None, None);
/// let mut watch = Watch::new(&order, "s1".to_string());
/// // a pane whose loop was stopped has nothing to wait for
/// let empty = Seen::boxed(Some(""));
/// assert!(matches!(judge(&mut watch, None, None, false, false, &empty), Look::Quit(_)));
/// ```
pub fn judge(
    watch: &mut Watch,
    feeding: Option<&Loop>,
    agent: Option<&Agent>,
    turned: bool,
    detached: bool,
    seen: &Seen,
) -> Look {
    // a session the user let go of from central reef is waited for no more
    if detached {
        return Look::Quit("the session was detached from central reef".to_string());
    }
    // a prompt or a reply since the session was seen idle is a turn reef didn't type, however
    // short; before that, it is the last turn's own end
    if turned && watch.idle_seen {
        return Look::Aside(
            "a prompt or a reply reef didn't type reached the session's transcript".to_string(),
        );
    }
    // the loop, the session and the screen, as the injector judges them before it types, a
    // busy look once the session was seen idle being a turn reef didn't type
    match clear::judge(watch, feeding, agent, seen) {
        Step::Type => Look::Ready,
        Step::Wait(waiting) => Look::Wait(waiting),
        Step::Aside(why) => Look::Aside(why),
        Step::Quit(why) => Look::Quit(why),
    }
}

/// When each prompt and reply in a Claude Code transcript was made, in milliseconds since the
/// epoch: a prompt, a `!` command's included, or a reply, never the bookkeeping Claude Code
/// writes while idle
///
/// Claude Code writes a turn's last records once its Stop hooks have run, after it reads as
/// idle, and rewrites the file to keep its metadata at its end, so a turn is told by when its
/// records were made, never by when they reached the file or where in it they are.
///
/// # Arguments
///
/// * `text` - The transcript as read, a line that doesn't read as a record counting for nothing
///
/// # Examples
///
/// ```
/// use reef::wait::turns_in;
///
/// let idle = "{\"type\":\"ai-title\"}\n{\"type\":\"system\",\"timestamp\":\"2026-11-28T20:25:50.659Z\"}\n";
/// assert!(turns_in(idle).is_empty());
/// let asked = format!("{idle}{{\"type\":\"user\",\"timestamp\":\"1970-01-01T00:00:01.500Z\"}}\n{{\"ty");
/// assert_eq!(turns_in(&asked), [1500]);
/// ```
pub fn turns_in(text: &str) -> Vec<u64> {
    // each record a line, a prompt or a reply kept by when it was made
    text.lines()
        .filter_map(|line| serde_json::from_str::<serde_json::Value>(line).ok())
        .filter(|entry| {
            entry
                .get("type")
                .and_then(serde_json::Value::as_str)
                .is_some_and(|kind| matches!(kind, "user" | "assistant"))
        })
        .filter_map(|entry| {
            entry
                .get("timestamp")
                .and_then(serde_json::Value::as_str)
                .and_then(millis)
        })
        .collect()
}

/// A UTC timestamp as Claude Code writes it, `2026-11-28T20:25:50.659Z`, in milliseconds since
/// the epoch, or `None` for one that doesn't read as that
///
/// # Arguments
///
/// * `stamp` - The timestamp
pub(crate) fn millis(stamp: &str) -> Option<u64> {
    // the date and the time of day, split at the `T`, a `Z` ending it
    let (date, time) = stamp.strip_suffix('Z')?.split_once('T')?;
    let mut parts = date.splitn(3, '-').map(|part| part.parse::<i64>().ok());
    let (year, month, day) = (parts.next()??, parts.next()??, parts.next()??);
    let mut clock = time.splitn(3, ':');
    let hours: u64 = clock.next()?.parse().ok()?;
    let minutes: u64 = clock.next()?.parse().ok()?;
    let seconds: f64 = clock.next()?.parse().ok()?;
    // days since the epoch, by the civil calendar
    let shifted = if month <= 2 { year - 1 } else { year };
    let era = shifted.div_euclid(400);
    let of_era = shifted - era * 400;
    let of_year = (153 * ((month + 9) % 12) + 2) / 5 + day - 1;
    let of_cycle = of_era * 365 + of_era / 4 - of_era / 100 + of_year;
    let days = u64::try_from(era * 146_097 + of_cycle - 719_468).ok()?;
    let whole = (days * 86_400 + hours * 3_600 + minutes * 60) * 1_000;
    Some(whole + (seconds * 1_000.0).round() as u64)
}

/// The one waiter of a Claude Code process: a file naming the waiter that took it last, so a
/// newer waiter takes over and the older one ends
#[derive(Debug)]
pub struct Lock {
    /// The file, named for the Claude Code process
    path: PathBuf,
    /// This waiter's own process
    me: u32,
}

impl Lock {
    /// Takes the lock of a Claude Code process's waiter from any waiter before it
    ///
    /// # Arguments
    ///
    /// * `dir` - The directory locks are kept in
    /// * `pid` - The Claude Code process waited on
    /// * `me` - This waiter's own process
    pub fn take(dir: &Path, pid: u32, me: u32) -> anyhow::Result<Lock> {
        // written whole, over any older waiter's
        std::fs::create_dir_all(dir)?;
        let path = dir.join(pid.to_string());
        std::fs::write(&path, me.to_string())?;
        Ok(Lock { path, me })
    }

    /// Whether this waiter still holds it, no newer one having taken it over
    pub fn ours(&self) -> bool {
        // a lock gone, or naming another waiter, is no longer this one's
        std::fs::read_to_string(&self.path)
            .is_ok_and(|held| held.trim().parse::<u32>().ok() == Some(self.me))
    }
}

impl Drop for Lock {
    /// Lets go of the lock if this waiter still holds it, leaving a newer waiter's alone
    fn drop(&mut self) {
        if self.ours() {
            let _ = std::fs::remove_file(&self.path);
        }
    }
}

/// Waits until something is ready for the pane's loop, holding a queued node for it, or until
/// it must step aside, saying why, and saying in the log each time what it waits on the session
/// for changes
///
/// # Arguments
///
/// * `client` - The service's client
/// * `order` - The injector's order: the pane, session and process, and where the loop stands
/// * `typist` - Reads the pane's screen
/// * `log` - Where to say what it waits on
pub async fn until_ready<W: Write>(
    client: &Client,
    order: &Clear,
    typist: &Typist,
    log: &mut W,
) -> anyhow::Result<Ready> {
    let var = |name: &str| std::env::var(name).ok();
    // the only waiter of this Claude Code process, a newer one taking over
    let dir = clear::state_dir(var)?.join("wait");
    let lock = Lock::take(&dir, order.pid, std::process::id())?;
    // the follower's inbox, which says whether the session is attached
    let inbox = follow::inbox_of(var, order.pid).ok();
    let started = Instant::now();
    let mut watch = Watch::new(order, order.session.clone());
    let mut transcript: Option<PathBuf> = None;
    let mut idle_at: Option<u64> = None;
    let mut attached = false;
    let mut last: Option<Waiting> = None;
    let quit = |why: &str| Ok(Ready::Left(Left::Quit(why.to_string())));
    loop {
        // a Claude Code process gone, or a newer waiter, ends it
        if !follow::alive(order.pid) {
            return quit("Claude Code exited");
        }
        if !lock.ours() {
            return quit("a newer waiter took over");
        }
        // the session's transcript, once it is found
        if transcript.is_none() {
            match follow::transcript_of(&order.session, var) {
                Some(path) => transcript = Some(path),
                None if started.elapsed() >= FINDING => {
                    return Ok(Ready::Left(Left::Aside(
                        "the session's transcript wasn't found, so a turn of the user's couldn't \
                         be told from reef's"
                            .to_string(),
                    )));
                }
                None => {}
            }
        }
        // where the loop, the Claude Code process, the session's attachment and the box stand
        let loops = client.loops().await?;
        let feeding = loops.iter().find(|feeding| feeding.pane == order.pane);
        let agent = clear::agent_of(order.pid).await?;
        let looked = crate::run::now_ms();
        // then when its prompts and replies were made, read whole, a file mid-rewrite counting
        // what it holds, and read after the session's state, so a turn that ended between the
        // two is in it
        let turns = match &transcript {
            Some(path) => turns_in(&std::fs::read_to_string(path).unwrap_or_default()),
            None => Vec::new(),
        };
        let held = inbox
            .as_deref()
            .is_some_and(|inbox| follow::holder(inbox).is_some());
        attached |= held;
        let shown = seen(&typist.screen().await?);
        // a prompt or a reply made since the session was first seen idle is a turn reef didn't
        // type
        let turned = idle_at.is_some_and(|idle| turns.iter().any(|made| *made > idle));
        let look = judge(
            &mut watch,
            feeding,
            agent.as_ref(),
            turned,
            attached && !held,
            &shown,
        );
        // when the session was first seen idle, which a turn of the user's comes after
        if watch.idle_seen && idle_at.is_none() {
            idle_at = Some(looked);
        }
        match look {
            Look::Aside(why) => return Ok(Ready::Left(Left::Aside(why))),
            Look::Quit(why) => return Ok(Ready::Left(Left::Quit(why))),
            // each change of what it waits on the session for said once, such as background
            // work the last turn left running
            Look::Wait(waiting) => {
                if last.as_ref() != Some(&waiting) {
                    let what =
                        format!("waiting on {} in session {}", waiting.said(), order.session);
                    clear::note(log, &order.pane, &what)?;
                    last = Some(waiting);
                }
            }
            // idle with nothing typed: what next_task would take now, held if it holds one
            Look::Ready => {
                if let Some(feeding) = feeding
                    && let Some(found) = task::waited(client, feeding, &loops).await?
                {
                    return Ok(match found {
                        Found::Held(held) => Ready::Held(held),
                        Found::Ready(node) => Ready::Ready(node),
                    });
                }
            }
        }
        // quickly until the session is first seen idle, slower once it has stayed busy half a
        // minute, then every ten seconds
        let pause = match (watch.idle_seen, started.elapsed() < QUICKLY_FOR) {
            (true, _) => WAIT,
            (false, true) => QUICK,
            (false, false) => clear::SLOW_POLL,
        };
        tokio::time::sleep(pause).await;
    }
}

#[cfg(test)]
mod tests {
    use super::{Lock, Look, judge, turns_in};
    use crate::clear::{Agent, Clear, Seen, Waiting, Watch};
    use reef_api::{Loop, LoopState, Pane};
    use reef_model::NodeName;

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
            pid: Some(4242),
            members: Vec::new(),
            aside: None,
        }
    }

    /// An idle or busy session
    ///
    /// # Arguments
    ///
    /// * `idle` - Whether it waits on the user
    fn session(idle: bool) -> Agent {
        Agent {
            session: "s1".to_string(),
            idle,
        }
    }

    /// The watch a waiter keeps for a loop whose node is done and acted on
    ///
    /// # Arguments
    ///
    /// * `done` - The id of the node done
    fn watching(done: &str) -> Watch {
        let order = Clear::waiting(
            "zellij:work:3".parse().unwrap(),
            "s1".to_string(),
            4242,
            Some(named(done)),
            Some(named(done)),
        );
        Watch::new(&order, "s1".to_string())
    }

    /// It waits out the turn that ended the node, a prompt in it included, then asks what is
    /// ready once the session is idle with nothing typed
    #[test]
    fn it_asks_once_the_session_is_idle_and_empty() {
        let feeding = between("C61");
        let mut watch = watching("C61");
        // the last turn's own end, its reply in the transcript, is waited out
        assert_eq!(
            judge(
                &mut watch,
                Some(&feeding),
                Some(&session(false)),
                true,
                false,
                &Seen::boxed(Some(""))
            ),
            Look::Wait(Waiting::Turn)
        );
        // the first idle look reads the end of that turn too, and asks
        assert_eq!(
            judge(
                &mut watch,
                Some(&feeding),
                Some(&session(true)),
                true,
                false,
                &Seen::boxed(Some(""))
            ),
            Look::Ready
        );
        // a draft, or no box drawn, is waited on
        for (input, waiting) in [
            (Some("half a thought"), Waiting::Draft),
            (None, Waiting::NoBox),
        ] {
            assert_eq!(
                judge(
                    &mut watch,
                    Some(&feeding),
                    Some(&session(true)),
                    false,
                    false,
                    &Seen::boxed(input)
                ),
                Look::Wait(waiting),
                "{input:?}"
            );
        }
        // and an empty box again is asked for
        assert_eq!(
            judge(
                &mut watch,
                Some(&feeding),
                Some(&session(true)),
                false,
                false,
                &Seen::boxed(Some(""))
            ),
            Look::Ready
        );
    }

    /// Once the session was seen idle, a turn it didn't type ends the wait, even one that came
    /// and went between two looks, and so does a detach, a stop, a pause or a clear
    #[test]
    fn it_steps_aside_for_the_user_and_ends_with_the_loop() {
        let feeding = between("C61");
        // a turn of the user's is stepped aside for, the loop left between nodes
        fn asides(
            watch: &mut Watch,
            feeding: Option<&Loop>,
            agent: Option<&Agent>,
            turned: bool,
            detached: bool,
        ) -> bool {
            let empty = Seen::boxed(Some(""));
            let look = judge(watch, feeding, agent, turned, detached, &empty);
            matches!(look, Look::Aside(_))
        }
        // and the rest end it, the loop, the session or Claude Code having moved on
        fn quits(
            watch: &mut Watch,
            feeding: Option<&Loop>,
            agent: Option<&Agent>,
            turned: bool,
            detached: bool,
        ) -> bool {
            let empty = Seen::boxed(Some(""));
            let look = judge(watch, feeding, agent, turned, detached, &empty);
            matches!(look, Look::Quit(_))
        }
        // seen idle, then a prompt and its reply in the transcript, the session idle again
        let mut watch = watching("C61");
        judge(
            &mut watch,
            Some(&feeding),
            Some(&session(true)),
            false,
            false,
            &Seen::boxed(Some("x")),
        );
        assert!(asides(
            &mut watch,
            Some(&feeding),
            Some(&session(true)),
            true,
            false
        ));
        // seen idle, then busy
        let mut watch = watching("C61");
        judge(
            &mut watch,
            Some(&feeding),
            Some(&session(true)),
            false,
            false,
            &Seen::boxed(Some("x")),
        );
        assert!(asides(
            &mut watch,
            Some(&feeding),
            Some(&session(false)),
            false,
            false
        ));
        // a session detached, a loop stopped or paused, or one holding another node
        let mut watch = watching("C61");
        assert!(quits(
            &mut watch,
            Some(&feeding),
            Some(&session(true)),
            false,
            true
        ));
        assert!(quits(&mut watch, None, Some(&session(true)), false, false));
        let paused = Loop {
            state: LoopState::Paused,
            ..feeding.clone()
        };
        assert!(quits(
            &mut watch,
            Some(&paused),
            Some(&session(true)),
            false,
            false
        ));
        let took = Loop {
            node: Some(named("C62")),
            ..feeding.clone()
        };
        assert!(quits(
            &mut watch,
            Some(&took),
            Some(&session(true)),
            false,
            false
        ));
        // a session cleared, or a Claude Code gone
        let cleared = Agent {
            session: "s2".to_string(),
            idle: true,
        };
        assert!(quits(
            &mut watch,
            Some(&feeding),
            Some(&cleared),
            false,
            false
        ));
        assert!(quits(&mut watch, Some(&feeding), None, false, false));
    }

    /// Background work the last turn left keeps the session busy, and is waited on as such for
    /// as long as it runs, the session never seen idle meanwhile, so the turn its end starts is
    /// still the last one's, never the user's
    #[test]
    fn background_work_is_waited_on_until_it_ends() {
        let feeding = between("C61");
        let mut watch = watching("C61");
        let left_running = crate::clear::seen(include_str!("clear/tmux-background.ansi"));
        // busy on a background shell, with a prompt of its own in the transcript, is a wait
        for _ in 0..3 {
            assert_eq!(
                judge(
                    &mut watch,
                    Some(&feeding),
                    Some(&session(false)),
                    true,
                    false,
                    &left_running
                ),
                Look::Wait(Waiting::Background("1 shell".to_string()))
            );
        }
        assert!(!watch.idle_seen);
        // its notification's turn, then idle with an empty box, asks what is ready
        let turn = Seen::boxed(Some(""));
        assert_eq!(
            judge(
                &mut watch,
                Some(&feeding),
                Some(&session(false)),
                true,
                false,
                &turn
            ),
            Look::Wait(Waiting::Turn)
        );
        assert_eq!(
            judge(
                &mut watch,
                Some(&feeding),
                Some(&session(true)),
                true,
                false,
                &turn
            ),
            Look::Ready
        );
    }

    /// Only a prompt or a reply is a turn, by when it was made, never what Claude Code writes
    /// while idle, a line that isn't JSON, or a last line cut off mid-write
    #[test]
    fn only_prompts_and_replies_are_turns() {
        let records = |kinds: &[(&str, &str)]| -> String {
            kinds
                .iter()
                .map(|(kind, at)| format!("{{\"type\":\"{kind}\",\"timestamp\":\"{at}\"}}\n"))
                .collect()
        };
        let at = "2026-11-28T20:25:50.659Z";
        assert!(turns_in("").is_empty());
        let idle = records(&[("bridge-session", at), ("system", at), ("attachment", at)]);
        assert!(turns_in(&idle).is_empty());
        assert!(turns_in("not json\n").is_empty());
        // C135's live check's records: its last reply, then a prompt a second later
        let turn = records(&[("assistant", at), ("user", "2026-11-28T20:25:51.700Z")]);
        let found = turns_in(&format!("{turn}{{\"type\":\"user\",\"time"));
        assert_eq!(found, [1_795_897_550_659, 1_795_897_551_700]);
        // the same records, rewritten with metadata moved to the end, hold no later turn
        let rewritten = format!(
            "{turn}{}",
            records(&[("ai-title", at), ("last-prompt", at)])
        );
        assert_eq!(turns_in(&rewritten), found);
        // and dates past a leap day, a year's end and the epoch read as the calendar has them
        let days = records(&[
            ("user", "1970-01-01T00:00:00.000Z"),
            ("user", "2024-03-01T00:00:00.000Z"),
            ("user", "2025-12-31T23:59:59.999Z"),
        ]);
        assert_eq!(turns_in(&days), [0, 1_709_251_200_000, 1_767_225_599_999]);
    }

    /// A newer waiter of the same Claude Code process takes the lock over, and the older one
    /// leaves it alone when it ends
    #[test]
    fn a_newer_waiter_takes_the_lock_over() {
        let dir = std::env::temp_dir().join(format!("reef-wait-lock-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        // the first waiter holds it until a second takes it
        let first = Lock::take(&dir, 4242, 100).unwrap();
        assert!(first.ours());
        let second = Lock::take(&dir, 4242, 200).unwrap();
        assert!(!first.ours());
        assert!(second.ours());
        // another process's waiter is another lock
        let other = Lock::take(&dir, 8700, 300).unwrap();
        assert!(other.ours() && second.ours());
        // the older one ending leaves the newer one's, which removes it as it ends
        drop(first);
        assert!(second.ours());
        drop(second);
        assert!(!dir.join("4242").exists());
        drop(other);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
