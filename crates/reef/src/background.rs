//! Background work a session left running, read from its transcript: each background shell and
//! monitor it started and hasn't ended, which Stop asks Claude to stop at a loop's node's end
//!
//! - **Why it matters** (C155). A Bash command run with `run_in_background`, or a Monitor, still
//!   running after a turn ends keeps `claude agents --json` reading the session busy, its box
//!   empty and its footer counting `1 shell` or `1 monitor`. reef's injector waits for the
//!   session to be idle before it clears it for the next node, so the loop waits on that work.
//! - **Started** by a Bash call with `run_in_background`, or a Monitor call, and named by the
//!   call's result: `backgroundTaskId` or `taskId` in its record, else the id its text gives.
//! - **Ended** by a task notification with a status (`completed`, `failed`, `killed`, `stopped`),
//!   a TaskStop, or an older KillShell, naming it, or for a monitor by its timeout running out.
//!   A monitor's events are notifications with no status, which end nothing. A TaskStop leaves no
//!   notification of its own.
//! - **Read as Stop finds it.** A turn's tool calls and their results are in the transcript when
//!   its Stop hooks run, though its last reply isn't yet (C155's probe). Claude Code writes some
//!   records twice, so each task is listed once, and a line that isn't JSON, such as a last one
//!   cut off mid-write, counts for nothing. A subagent's records, marked as a sidechain, are
//!   its own.
//! - **Notifications from where Claude Code queues them**: a queued command, a `queue-operation`
//!   record, or a prompt of the session's own. A tool's output that happens to quote one, such
//!   as a transcript read with `cat`, ends nothing.

use reef_model::NodeName;
use serde_json::Value;
use std::collections::{HashMap, HashSet};

/// How long a monitor runs when its call names no timeout, as Claude Code's Monitor tool says
const MONITOR_TIMEOUT_MS: u64 = 300_000;

/// How many characters of a task's description, or command, are kept to name it by
const WHAT: usize = 60;

/// The tag Claude Code opens a task's notification with
const NOTIFICATION: &str = "<task-notification>";

/// What kind of background work a task is
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TaskKind {
    /// A Bash command run with `run_in_background`
    Shell,
    /// A Monitor, streaming a command's lines as events
    Monitor,
}

impl TaskKind {
    /// The word a person reads for it
    pub fn as_str(self) -> &'static str {
        match self {
            TaskKind::Shell => "shell",
            TaskKind::Monitor => "monitor",
        }
    }
}

/// A background task a session started and hasn't ended
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Task {
    /// The task's id, which TaskStop takes
    pub id: String,
    /// What kind of background work it is
    pub kind: TaskKind,
    /// What it runs: its description, else its command, cut short
    pub what: String,
}

impl Task {
    /// The task as a person reads it, by its kind, its id and what it runs
    ///
    /// # Examples
    ///
    /// ```
    /// use reef::background::{Task, TaskKind};
    ///
    /// let task = Task {
    ///     id: "b1x".to_string(),
    ///     kind: TaskKind::Shell,
    ///     what: "Run the tests".to_string(),
    /// };
    /// assert_eq!(task.described(), "the shell `b1x` (Run the tests)");
    /// ```
    pub fn described(&self) -> String {
        // what it runs only when the call said
        match self.what.is_empty() {
            true => format!("the {} `{}`", self.kind.as_str(), self.id),
            false => format!("the {} `{}` ({})", self.kind.as_str(), self.id, self.what),
        }
    }
}

/// What Stop tells Claude when it holds a done node's turn open for its background work: each
/// task, and to stop it or wait for it, then end the turn
///
/// # Arguments
///
/// * `node` - The node done
/// * `tasks` - The background work still running
///
/// # Examples
///
/// ```
/// use reef::background::{Task, TaskKind, held_open};
///
/// let node = "reef/central/C155".parse().unwrap();
/// let task = |id: &str, kind| Task { id: id.to_string(), kind, what: String::new() };
/// let tasks = [task("b1", TaskKind::Shell), task("b2", TaskKind::Monitor)];
/// let said = held_open(&node, &tasks);
/// assert!(said.starts_with("`reef/central/C155` is done, but background work this session started still runs: the shell `b1` and the monitor `b2`."));
/// assert!(said.ends_with("Stop each with TaskStop, or wait for it to end, then end the turn."));
/// ```
pub fn held_open(node: &NodeName, tasks: &[Task]) -> String {
    // each task by its kind, id and what it runs, as a list a person reads
    let named: Vec<String> = tasks.iter().map(Task::described).collect();
    let listed = match named.split_last() {
        Some((last, [])) => last.clone(),
        Some((last, rest)) => format!("{} and {last}", rest.join(", ")),
        None => String::new(),
    };
    format!(
        "`{node}` is done, but background work this session started still runs: {listed}. It \
         keeps Claude Code busy, so reef can't clear the session for the next node. Stop each \
         with TaskStop, or wait for it to end, then end the turn."
    )
}

/// A call that starts background work, read from its tool use, waiting for its result
#[derive(Debug, Clone)]
struct Call {
    /// What kind of background work it starts
    kind: TaskKind,
    /// What it runs, as the task is named by
    what: String,
    /// How long a monitor runs, as its call asked, in milliseconds
    timeout: Option<u64>,
    /// Whether a monitor runs until it is stopped, with no timeout
    persistent: bool,
}

/// A task started, with when a monitor's timeout runs out, if it has one
#[derive(Debug, Clone)]
struct Started {
    /// The task
    task: Task,
    /// When a monitor's timeout runs out, in milliseconds since the epoch
    expires: Option<u64>,
}

/// The background shells and monitors a transcript shows started and not ended, in the order
/// they were started
///
/// # Arguments
///
/// * `text` - The session's transcript, as read
/// * `now` - The time now, in milliseconds since the epoch, which a monitor's timeout runs out by
///
/// # Examples
///
/// ```
/// use reef::background::running;
///
/// let started = concat!(
///     r#"{"type":"assistant","message":{"content":[{"type":"tool_use","id":"t1","name":"Bash","#,
///     r#""input":{"command":"sleep 90","run_in_background":true}}]}}"#,
///     "\n",
///     r#"{"type":"user","toolUseResult":{"backgroundTaskId":"b1"},"message":{"content":"#,
///     r#"[{"type":"tool_result","tool_use_id":"t1","content":"Command running"}]}}"#,
///     "\n",
/// );
/// assert_eq!(running(started, 0)[0].id, "b1");
/// let stopped = format!(
///     "{started}{}\n",
///     r#"{"type":"assistant","message":{"content":[{"type":"tool_use","id":"t2","name":"TaskStop","input":{"task_id":"b1"}}]}}"#
/// );
/// assert!(running(&stopped, 0).is_empty());
/// ```
pub fn running(text: &str, now: u64) -> Vec<Task> {
    // each call that starts background work, by its tool use's id, until its result names it
    let mut calls: HashMap<String, Call> = HashMap::new();
    let mut started: Vec<Started> = Vec::new();
    let mut ended: HashSet<String> = HashSet::new();
    // each record a line, a subagent's left to it
    let records = text
        .lines()
        .filter_map(|line| serde_json::from_str::<Value>(line).ok())
        .filter(|record| record.get("isSidechain").and_then(Value::as_bool) != Some(true));
    for record in records {
        // the notifications Claude Code queued, each with a status ending its task
        for note in notifications(&record) {
            ended.extend(ends(note));
        }
        // then the tool calls and results the record holds
        let Some(parts) = record.pointer("/message/content").and_then(Value::as_array) else {
            continue;
        };
        for part in parts {
            match part.get("type").and_then(Value::as_str) {
                Some("tool_use") => used(part, &mut calls, &mut ended),
                Some("tool_result") => {
                    if let Some(begun) = result(&record, part, &calls) {
                        started.push(begun);
                    }
                }
                _ => {}
            }
        }
    }
    // each task once, unless it ended or its monitor's timeout ran out
    let mut listed = HashSet::new();
    started
        .into_iter()
        .filter(|begun| !ended.contains(&begun.task.id))
        .filter(|begun| begun.expires.is_none_or(|at| at > now))
        .filter(|begun| listed.insert(begun.task.id.clone()))
        .map(|begun| begun.task)
        .collect()
}

/// Reads a tool use: a call that starts background work, kept until its result names its task,
/// or a TaskStop or KillShell, which ends the task it names
///
/// # Arguments
///
/// * `part` - The tool use, a part of an assistant record's content
/// * `calls` - The calls that start background work, by their tool use's id
/// * `ended` - The tasks ended
fn used(part: &Value, calls: &mut HashMap<String, Call>, ended: &mut HashSet<String>) {
    let name = part.get("name").and_then(Value::as_str).unwrap_or_default();
    let input = part.get("input").unwrap_or(&Value::Null);
    let text = |key: &str| input.get(key).and_then(Value::as_str);
    let kind = match name {
        // a stop names the task it ends, by either key a version of it took
        "TaskStop" | "KillShell" => {
            if let Some(id) = text("task_id").or_else(|| text("shell_id")) {
                ended.insert(id.to_string());
            }
            return;
        }
        "Bash" if input.get("run_in_background").and_then(Value::as_bool) == Some(true) => {
            TaskKind::Shell
        }
        "Monitor" => TaskKind::Monitor,
        _ => return,
    };
    let Some(id) = part.get("id").and_then(Value::as_str) else {
        return;
    };
    // named by what it says it does, else by what it runs
    let what = text("description")
        .or_else(|| text("command"))
        .map(cut)
        .unwrap_or_default();
    let call = Call {
        kind,
        what,
        timeout: input.get("timeout_ms").and_then(Value::as_u64),
        persistent: input.get("persistent").and_then(Value::as_bool) == Some(true),
    };
    calls.insert(id.to_string(), call);
}

/// The task a call's result names as started, if the result is one of a call that starts
/// background work and it started
///
/// # Arguments
///
/// * `record` - The record holding the result, whose `toolUseResult` names the task
/// * `part` - The result, a part of the record's content
/// * `calls` - The calls that start background work, by their tool use's id
fn result(record: &Value, part: &Value, calls: &HashMap<String, Call>) -> Option<Started> {
    let call = calls.get(part.get("tool_use_id")?.as_str()?)?;
    // a call refused, or one that failed, started nothing
    if part.get("is_error").and_then(Value::as_bool) == Some(true) {
        return None;
    }
    // the task's id from the result's own record, else from its text
    let kept = record.get("toolUseResult");
    let key = match call.kind {
        TaskKind::Shell => "backgroundTaskId",
        TaskKind::Monitor => "taskId",
    };
    let id = kept
        .and_then(|kept| kept.get(key))
        .and_then(Value::as_str)
        .map(str::to_string)
        .or_else(|| id_in(&said(part), call.kind))?;
    // a monitor runs until its timeout, from when it started, unless it runs until stopped
    let persistent = call.persistent
        || kept
            .and_then(|kept| kept.get("persistent"))
            .and_then(Value::as_bool)
            == Some(true);
    let expires = match (call.kind, persistent) {
        (TaskKind::Monitor, false) => {
            let timeout = kept
                .and_then(|kept| kept.get("timeoutMs"))
                .and_then(Value::as_u64)
                .or(call.timeout)
                .unwrap_or(MONITOR_TIMEOUT_MS);
            let at = record
                .get("timestamp")
                .and_then(Value::as_str)
                .and_then(crate::wait::millis);
            at.map(|at| at + timeout)
        }
        _ => None,
    };
    Some(Started {
        task: Task {
            id,
            kind: call.kind,
            what: call.what.clone(),
        },
        expires,
    })
}

/// What a tool's result says, its text parts joined
///
/// # Arguments
///
/// * `part` - The result
fn said(part: &Value) -> String {
    match part.get("content") {
        Some(Value::String(text)) => text.clone(),
        Some(Value::Array(parts)) => parts
            .iter()
            .filter_map(|part| part.get("text").and_then(Value::as_str))
            .collect::<Vec<_>>()
            .join("\n"),
        _ => String::new(),
    }
}

/// The task id a result's text gives: `with ID: <id>.` for a background shell, `(task <id>,`
/// for a monitor
///
/// # Arguments
///
/// * `text` - The result's text
/// * `kind` - What kind of background work the call started
fn id_in(text: &str, kind: TaskKind) -> Option<String> {
    let after = match kind {
        TaskKind::Shell => "with ID: ",
        TaskKind::Monitor => "(task ",
    };
    let (_, rest) = text.split_once(after)?;
    let id: String = rest
        .chars()
        .take_while(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-')
        .collect();
    (!id.is_empty()).then_some(id)
}

/// The notifications a record holds where Claude Code queues them: a queued command's prompt, a
/// `queue-operation` record's content, or a prompt's text
///
/// # Arguments
///
/// * `record` - The record
fn notifications(record: &Value) -> Vec<&str> {
    let kind = record
        .get("type")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let found: Vec<&str> = match kind {
        "queue-operation" => record
            .get("content")
            .and_then(Value::as_str)
            .into_iter()
            .collect(),
        "attachment" => record
            .pointer("/attachment/prompt")
            .and_then(Value::as_str)
            .into_iter()
            .collect(),
        // a prompt, or its text parts, but never a tool's result, which may quote anything
        "user" => match record.pointer("/message/content") {
            Some(Value::String(text)) => vec![text.as_str()],
            Some(Value::Array(parts)) => parts
                .iter()
                .filter(|part| part.get("type").and_then(Value::as_str) == Some("text"))
                .filter_map(|part| part.get("text").and_then(Value::as_str))
                .collect(),
            _ => Vec::new(),
        },
        _ => Vec::new(),
    };
    found
        .into_iter()
        .filter(|text| text.contains(NOTIFICATION))
        .collect()
}

/// The tasks a text's notifications end: each naming its task and a status, a monitor's event
/// having none
///
/// # Arguments
///
/// * `text` - Text holding one or more notifications
fn ends(text: &str) -> Vec<String> {
    text.split(NOTIFICATION)
        .skip(1)
        .map(|note| note.split("</task-notification>").next().unwrap_or(note))
        .filter(|note| tagged(note, "status").is_some())
        .filter_map(|note| tagged(note, "task-id"))
        .map(str::to_string)
        .collect()
}

/// What a notification's tag holds, trimmed, if it has the tag and it holds anything
///
/// # Arguments
///
/// * `note` - The notification's text
/// * `tag` - The tag's name, such as `task-id`
fn tagged<'a>(note: &'a str, tag: &str) -> Option<&'a str> {
    let (_, rest) = note.split_once(&format!("<{tag}>"))?;
    let (held, _) = rest.split_once(&format!("</{tag}>"))?;
    let held = held.trim();
    (!held.is_empty()).then_some(held)
}

/// A task's description or command, on one line and cut short
///
/// # Arguments
///
/// * `text` - The description or command
fn cut(text: &str) -> String {
    // one line, its runs of space as one
    let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
    match line.chars().count() > WHAT {
        true => format!("{}…", line.chars().take(WHAT).collect::<String>()),
        false => line,
    }
}

#[cfg(test)]
mod tests {
    use super::{Task, TaskKind, running};

    /// The live probe's transcript: a background `sleep 240` and a monitor started, the shell
    /// stopped, the monitor's events, the monitor stopped, then a background `sleep 8` ended by
    /// its notification
    const LIVE: &str = include_str!("background/live.jsonl");

    /// A time after the whole probe, before its monitor's ten minutes ran out
    const AFTER: u64 = 1_796_023_990_000;

    /// The probe's transcript up to the reply that ends with this word, as Stop read it once
    /// that turn's tool calls were in it
    ///
    /// # Arguments
    ///
    /// * `word` - The reply's one word
    fn upto(word: &str) -> String {
        let marker = format!("\"text\": \"{word}\"");
        let lines: Vec<&str> = LIVE.lines().collect();
        let at = lines
            .iter()
            .position(|line| line.contains(&marker))
            .unwrap_or_else(|| panic!("no reply `{word}` in the probe"));
        lines[..at].join("\n")
    }

    /// The ids of the tasks running
    ///
    /// # Arguments
    ///
    /// * `text` - The transcript
    /// * `now` - The time now
    fn ids(text: &str, now: u64) -> Vec<String> {
        running(text, now).into_iter().map(|task| task.id).collect()
    }

    /// Each background shell and monitor is running from its result until a notification with a
    /// status, a TaskStop or its timeout ends it, a monitor's events ending nothing
    #[test]
    fn the_scan_finds_what_runs_until_it_ends() {
        // both started: the shell by its record, the monitor by its own
        let both = running(&upto("started"), AFTER);
        assert_eq!(
            both,
            vec![
                Task {
                    id: "bunk9i5c3".to_string(),
                    kind: TaskKind::Shell,
                    what: "Sleep 240 seconds in background".to_string(),
                },
                Task {
                    id: "bjupc8kw5".to_string(),
                    kind: TaskKind::Monitor,
                    what: "probe ticks".to_string(),
                },
            ]
        );
        // the shell stopped, the monitor left
        assert_eq!(ids(&upto("stopped"), AFTER), ["bjupc8kw5"]);
        // the monitor's events, each a notification with no status, end nothing
        let ticked = upto("done");
        assert!(ticked.matches("Monitor event").count() >= 3);
        let before_its_stop: String = ticked
            .lines()
            .take_while(|line| {
                !line.contains("\"name\": \"TaskStop\", \"input\": {\"task_id\": \"bjupc8kw5\"")
            })
            .collect::<Vec<_>>()
            .join("\n");
        assert_eq!(ids(&before_its_stop, AFTER), ["bjupc8kw5"]);
        // its TaskStop ends it
        assert!(ids(&ticked, AFTER).is_empty());
        // a later shell runs until its notification says it completed
        assert_eq!(ids(&upto("waiting"), AFTER), ["bhzre2dex"]);
        assert!(ids(LIVE, AFTER).is_empty());
    }

    /// A monitor ends once its timeout runs out from when it started, unless it is persistent
    #[test]
    fn a_monitor_ends_with_its_timeout() {
        // started at 07:32:16.899 for ten minutes
        let started = upto("stopped");
        let expires = 1_796_023_936_899 + 600_000;
        assert_eq!(ids(&started, expires - 1), ["bjupc8kw5"]);
        assert!(ids(&started, expires).is_empty());
        // the same monitor asked to run until it is stopped runs on
        let persistent = started.replace(
            "\"timeout_ms\": 600000",
            "\"timeout_ms\": 600000, \"persistent\": true",
        );
        assert_eq!(ids(&persistent, expires + 1), ["bjupc8kw5"]);
    }

    /// A task named only by its result's text is found, a call that failed starts nothing, a
    /// killed notification or a KillShell ends a task, and a subagent's records, a tool's output
    /// quoting a notification, and lines that aren't JSON count for nothing
    #[test]
    fn every_record_is_read_as_claude_code_writes_it() {
        let call = |id: &str, name: &str, input: &str| {
            format!(
                "{{\"type\":\"assistant\",\"message\":{{\"content\":[{{\"type\":\"tool_use\",\
                 \"id\":\"{id}\",\"name\":\"{name}\",\"input\":{input}}}]}}}}\n"
            )
        };
        let answer = |id: &str, text: &str, error: bool| {
            format!(
                "{{\"type\":\"user\",\"message\":{{\"content\":[{{\"type\":\"tool_result\",\
                 \"tool_use_id\":\"{id}\",\"is_error\":{error},\"content\":[{{\"type\":\"text\",\
                 \"text\":\"{text}\"}}]}}]}}}}\n"
            )
        };
        let note = |id: &str, status: &str| {
            format!(
                "{{\"type\":\"queue-operation\",\"operation\":\"enqueue\",\"content\":\
                 \"<task-notification>\\n<task-id>{id}</task-id>\\n<status>{status}</status>\\n\
                 </task-notification>\"}}\n"
            )
        };
        let shell = "{\"command\":\"tail -f log\",\"run_in_background\":true}";
        let monitor =
            "{\"command\":\"while true; do date; sleep 5; done\",\"description\":\"dates\"}";
        // named by text alone, the shell's and the monitor's own way
        let mut text = call("t1", "Bash", shell);
        text += &answer(
            "t1",
            "Command running in background with ID: b11. Output is",
            false,
        );
        text += &call("t2", "Monitor", monitor);
        text += &answer("t2", "Monitor started (task b22, expires in 5m", false);
        // a call that failed, and one not run in the background
        text += &call("t3", "Bash", shell);
        text += &answer("t3", "Permission denied", true);
        text += &call("t4", "Bash", "{\"command\":\"ls\"}");
        text += &answer("t4", "Command running in background with ID: b44.", false);
        // a subagent's own shell, and a tool's output quoting a notification of b11
        let sidechain = call(
            "t5",
            "Bash",
            "{\"command\":\"sleep 9\",\"run_in_background\":true}",
        );
        text += &sidechain.replacen('{', "{\"isSidechain\":true,", 1);
        text += &answer("t5", "Command running in background with ID: b55.", false);
        let quoted = concat!(
            "<task-notification><task-id>b11</task-id><status>completed</status>",
            "</task-notification>"
        );
        text += &answer("t9", quoted, false);
        text += "not json\n";
        let found = running(&text, 0);
        assert_eq!(
            found.iter().map(Task::described).collect::<Vec<_>>(),
            ["the shell `b11` (tail -f log)", "the monitor `b22` (dates)"]
        );
        // a killed notification ends the shell, and an older KillShell the monitor
        let ended = format!(
            "{text}{}{}",
            note("b11", "killed"),
            call("t6", "KillShell", "{\"shell_id\":\"b22\"}")
        );
        assert!(running(&ended, 0).is_empty());
        // and a long command is named by its start, on one line
        let long = format!(
            "{{\"command\":\"{}\\n  done\",\"run_in_background\":true}}",
            "x ".repeat(40)
        );
        let named = running(
            &format!(
                "{}{}",
                call("t7", "Bash", &long),
                answer("t7", "with ID: b77.", false)
            ),
            0,
        );
        assert_eq!(named[0].what.chars().count(), 61, "{named:?}");
        assert!(named[0].what.ends_with('…'));
    }
}
