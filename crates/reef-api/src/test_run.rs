//! Test runs: how far a run of a repo's tests has got, as the client running them reports it,
//! kept by central reef for the app to draw beside the node its checkout is on
//!
//! - **The service runs nothing.** `reef test` runs `cargo test` on the user's own machine,
//!   reads its output, and reports each binary's counts and each failure here.
//! - **Kept in memory while it runs,** as a runner's session is, and a client whose service
//!   restarted opens its run again with everything it holds. A run that ended is kept in the
//!   store with its node, as is each command's last finished run.
//! - **Times are the client's, from the run's start.** A binary's start and end, and how long
//!   the run has gone, are milliseconds since the run started by the client's clock, so a host
//!   whose clock disagrees with the service's still times its binaries right.
//! - **Each binary is counted before it runs** where its tests could be listed, and guessed
//!   until its `running N tests` line where they couldn't, as doc tests can't.
//! - **A listing leaves out each failure's output,** which reading the run gives, so a project's
//!   runs read light.
//! - **A running run says when it should end** ([`Eta`]), from the last finished run of the same
//!   command: each binary still to run at its time there, and the running one at that time less
//!   its time so far, or at its rate so far where that says longer. A binary that run lacks, or
//!   a command with none, is estimated from the run's rate, and the estimate is marked rough.

use crate::test_result::EndedTest;
use crate::user::Author;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;

/// How long a run can go without a report before it reads as gone, in milliseconds
pub const RUN_GONE_AFTER_MS: u64 = 60_000;

/// The most characters of a failed test's output kept, its end kept since its panic is last
pub const OUTPUT_MAX: usize = 8_000;

/// The most failures a run keeps, the first ones, though every failure is counted
pub const KEPT_FAILURES: usize = 200;

/// The most characters a run's own id holds
pub const RUN_ID_MAX: usize = 64;

/// Where a test run stands, as its client last said, or gone if it stopped saying
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum RunState {
    /// cargo is building the tests, or listing them
    Building,
    /// The tests are running
    Running,
    /// Every test that ran passed
    Passed,
    /// A test failed
    Failed,
    /// It ended before its tests could say: the build failed, or the run was stopped
    Stopped,
    /// Its client hasn't reported in a minute
    Gone,
}

impl RunState {
    /// The state as a person reads it
    pub fn describe(self) -> &'static str {
        match self {
            RunState::Building => "building",
            RunState::Running => "running",
            RunState::Passed => "passed",
            RunState::Failed => "failed",
            RunState::Stopped => "stopped",
            RunState::Gone => "gone",
        }
    }

    /// Whether the run has ended, whatever its tests found
    pub fn ended(self) -> bool {
        matches!(
            self,
            RunState::Passed | RunState::Failed | RunState::Stopped
        )
    }

    /// Whether the run ended with its tests' verdict, so its binaries' times are whole
    pub fn finished(self) -> bool {
        matches!(self, RunState::Passed | RunState::Failed)
    }
}

/// Where one test binary of a run stands
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum BinaryState {
    /// cargo hasn't run it yet
    Waiting,
    /// Its tests are running
    Running,
    /// Its tests have all ended
    Done,
    /// cargo won't run it, since a binary before it failed without `--no-fail-fast`, or the run
    /// was stopped
    NotRun,
}

/// One test binary of a run: a crate's unit tests, an integration test, or its doc tests, or
/// for a run of nextest, which runs every binary's tests at once, the whole run
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Binary {
    /// The package it tests, as cargo names it, or `nextest` for a run of nextest
    pub package: String,
    /// What cargo runs it as, such as `unittests src/lib.rs`, `tests/scan.rs` or `doc-tests`,
    /// or `all binaries` for a run of nextest
    pub target: String,
    /// How many tests it holds
    pub total: u64,
    /// Whether its total is only a guess, from the last run, until its tests say how many
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub guessed: bool,
    /// How many of its tests passed
    #[serde(default)]
    pub passed: u64,
    /// How many failed
    #[serde(default)]
    pub failed: u64,
    /// How many were ignored
    #[serde(default)]
    pub ignored: u64,
    /// Where it stands
    pub state: BinaryState,
    /// When it started, in milliseconds since the run started
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub started_ms: Option<u64>,
    /// When it ended, in milliseconds since the run started
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ended_ms: Option<u64>,
}

impl Binary {
    /// How many of its tests have ended, passed, failed or ignored
    pub fn done(&self) -> u64 {
        self.passed + self.failed + self.ignored
    }

    /// How many of its tests are still to end, none once it is done or won't run
    pub fn left(&self) -> u64 {
        match self.state {
            BinaryState::Waiting | BinaryState::Running => self.total.saturating_sub(self.done()),
            BinaryState::Done | BinaryState::NotRun => 0,
        }
    }

    /// How many of its tests won't run, since cargo won't run it
    pub fn not_run(&self) -> u64 {
        match self.state {
            BinaryState::NotRun => self.total.saturating_sub(self.done()),
            _ => 0,
        }
    }

    /// How long it ran, in milliseconds, once it is done: none for one that died or never ran,
    /// whose time isn't whole
    pub fn ran_ms(&self) -> Option<u64> {
        match (self.state, self.started_ms, self.ended_ms) {
            (BinaryState::Done, Some(started), Some(ended)) => Some(ended.saturating_sub(started)),
            _ => None,
        }
    }

    /// The package and target that name it across runs of a command
    fn key(&self) -> (&str, &str) {
        (self.package.as_str(), self.target.as_str())
    }
}

/// When a run should end, as estimated while its tests run
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Eta {
    /// When it should end, in milliseconds since the run started by its client's clock
    pub ends_ms: u64,
    /// Whether it is only rough: the command has no finished run to go by, or a binary with
    /// tests left had no time in it, so a rate stood in
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub rough: bool,
}

/// How long a run's tests have taken, which estimates the tests it has no time for
#[derive(Debug, Clone, Copy)]
struct Rate {
    /// How long its binaries have run, in milliseconds
    ms: u64,
    /// How many tests ended in that time, never none
    tests: u64,
}

impl Rate {
    /// How long some tests should take at this rate, in milliseconds
    ///
    /// # Arguments
    ///
    /// * `tests` - How many tests
    fn take(self, tests: u64) -> u64 {
        // a rate is only made from tests that ended, so it never divides by none
        self.ms.saturating_mul(tests) / self.tests
    }
}

/// A test that failed, and what it said
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FailedTest {
    /// The binary it is in, by its place in the run's binaries
    pub binary: usize,
    /// The test's name, as libtest names it, such as `store::tests::a_key_reads_back`
    pub test: String,
    /// What it printed and how it panicked, its end kept past [`OUTPUT_MAX`] characters; empty
    /// in a listing
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub output: String,
}

/// One run of a repo's tests, as central reef keeps it
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TestRun {
    /// Its id, which its client named
    pub id: String,
    /// The project whose tests it runs
    pub project: String,
    /// The plan of the node its checkout is on, if one
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plan: Option<String>,
    /// The node its checkout is on, if one
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub node: Option<String>,
    /// The host it runs on
    pub host: String,
    /// The checkout it runs in
    pub cwd: PathBuf,
    /// The commit its checkout's HEAD was at as it started, if it has one: none for a run kept
    /// before runs recorded it (C196)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub commit: Option<String>,
    /// The command it runs, its program first, such as `["cargo", "test", "--workspace"]`
    pub command: Vec<String>,
    /// When it started, in milliseconds since the epoch by the service's clock
    pub started_at: u64,
    /// When its client last reported, in milliseconds since the epoch by the service's clock
    pub seen_at: u64,
    /// How long it had gone at its client's last report, in milliseconds: its length, once it
    /// ended
    pub elapsed_ms: u64,
    /// Where it stands
    pub state: RunState,
    /// Its test binaries, in the order cargo runs them
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub binaries: Vec<Binary>,
    /// Its failed tests, the first [`KEPT_FAILURES`] of them
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub failures: Vec<FailedTest>,
    /// Who started it: the user its client's token signs in
    #[serde(default, skip_serializing_if = "Author::is_unknown")]
    pub started_by: Author,
    /// When it should end, while its tests run, as of its client's last report
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub eta: Option<Eta>,
}

impl TestRun {
    /// The run as it reads at a time: gone once its client hasn't reported in a minute, unless
    /// it ended first
    ///
    /// # Arguments
    ///
    /// * `now` - The time, in milliseconds since the epoch
    pub fn at(mut self, now: u64) -> TestRun {
        // a run that ended said so, and one unheard from is gone, with no end to expect
        if !self.state.ended() && now.saturating_sub(self.seen_at) > RUN_GONE_AFTER_MS {
            self.state = RunState::Gone;
            self.eta = None;
        }
        self
    }

    /// When the run should end, while its tests run: each binary still to run at its time in
    /// the command's last finished run, and the running one at that time less its time so far,
    /// or at its own rate so far where that says longer
    ///
    /// A binary with tests left and no time in that run takes a rate, this run's so far else
    /// that run's, and makes the estimate rough, as having no run to go by does. A run that is
    /// building, or has ended, has none, nor does one with no rate yet where it needs one.
    ///
    /// # Arguments
    ///
    /// * `last` - The last finished run of the same command, if one is held
    ///
    /// # Examples
    ///
    /// ```
    /// use reef_api::{Binary, BinaryState, Eta, RunState, TestRun};
    ///
    /// let unit = Binary {
    ///     package: "reef".to_string(),
    ///     target: "unittests src/lib.rs".to_string(),
    ///     total: 4,
    ///     guessed: false,
    ///     passed: 1,
    ///     failed: 0,
    ///     ignored: 0,
    ///     state: BinaryState::Running,
    ///     started_ms: Some(0),
    ///     ended_ms: None,
    /// };
    /// let run = TestRun {
    ///     id: "r1".to_string(),
    ///     project: "reef".to_string(),
    ///     plan: None,
    ///     node: None,
    ///     host: "box".to_string(),
    ///     cwd: "/src/reef".into(),
    ///     commit: None,
    ///     command: vec!["cargo".to_string(), "test".to_string()],
    ///     started_at: 0,
    ///     seen_at: 0,
    ///     elapsed_ms: 1_000,
    ///     state: RunState::Running,
    ///     binaries: vec![unit],
    ///     failures: Vec::new(),
    ///     started_by: Default::default(),
    ///     eta: None,
    /// };
    /// // one test took a second, so the three left should take three more, roughly
    /// assert_eq!(run.estimate(None), Some(Eta { ends_ms: 4_000, rough: true }));
    /// ```
    pub fn estimate(&self, last: Option<&TestRun>) -> Option<Eta> {
        // only a run whose tests run has binaries timed as they go
        if self.state != RunState::Running {
            return None;
        }
        // each binary's whole time in the last run, by its package and target
        let times: HashMap<(&str, &str), u64> = last
            .into_iter()
            .flat_map(|last| &last.binaries)
            .filter_map(|binary| Some((binary.key(), binary.ran_ms()?)))
            .collect();
        // this run's rate so far, else the last run's, for binaries with no time of their own
        let rate = self.rate().or_else(|| last.and_then(TestRun::rate));
        // with no run to go by, the whole estimate is the rate's
        let mut rough = last.is_none();
        let mut left_ms = 0;
        for binary in &self.binaries {
            let last_ms = times.get(&binary.key()).copied();
            let left = match binary.state {
                // one still to run takes as long as it did, else as its tests do at the rate
                BinaryState::Waiting => match last_ms {
                    Some(ms) => ms,
                    None if binary.total == 0 => 0,
                    None => {
                        rough = true;
                        rate?.take(binary.total)
                    }
                },
                // the running one takes its last time less its time so far, or as long as its
                // own rate says where that is longer
                BinaryState::Running => {
                    let started = binary.started_ms.unwrap_or(self.elapsed_ms);
                    let so_far = self.elapsed_ms.saturating_sub(started);
                    let by_last = last_ms.map(|ms| ms.saturating_sub(so_far));
                    let by_own = (binary.done() > 0)
                        .then(|| so_far.saturating_mul(binary.left()) / binary.done());
                    match (by_last, by_own) {
                        (Some(by_last), Some(by_own)) => by_last.max(by_own),
                        (Some(by_last), None) => by_last,
                        (None, Some(by_own)) => {
                            rough |= binary.left() > 0;
                            by_own
                        }
                        (None, None) if binary.left() == 0 => 0,
                        (None, None) => {
                            rough = true;
                            rate?.take(binary.left())
                        }
                    }
                }
                // one that ended, or won't run, takes no more
                BinaryState::Done | BinaryState::NotRun => 0,
            };
            left_ms += left;
        }
        Some(Eta {
            ends_ms: self.elapsed_ms + left_ms,
            rough,
        })
    }

    /// How long its tests have taken: the time each binary that started ran, the running one
    /// until the last report, over the tests that ended, none before one ends
    fn rate(&self) -> Option<Rate> {
        // every binary that started has run, until it ended or until now
        let ms = self
            .binaries
            .iter()
            .filter_map(|binary| {
                let started = binary.started_ms?;
                let ended = binary.ended_ms.unwrap_or(self.elapsed_ms);
                Some(ended.saturating_sub(started))
            })
            .sum();
        let tests = self.done();
        (tests > 0).then_some(Rate { ms, tests })
    }

    /// Whether its client is still running it
    pub fn live(&self) -> bool {
        !self.state.ended() && self.state != RunState::Gone
    }

    /// How many tests it holds, across its binaries
    pub fn total(&self) -> u64 {
        self.binaries.iter().map(|binary| binary.total).sum()
    }

    /// How many of its tests have ended
    pub fn done(&self) -> u64 {
        self.binaries.iter().map(Binary::done).sum()
    }

    /// How many of its tests passed
    pub fn passed(&self) -> u64 {
        self.binaries.iter().map(|binary| binary.passed).sum()
    }

    /// How many of its tests failed, those whose failure isn't kept among them
    pub fn failed(&self) -> u64 {
        self.binaries.iter().map(|binary| binary.failed).sum()
    }

    /// How many of its tests were ignored
    pub fn ignored(&self) -> u64 {
        self.binaries.iter().map(|binary| binary.ignored).sum()
    }

    /// How many of its tests are still to end
    pub fn left(&self) -> u64 {
        self.binaries.iter().map(Binary::left).sum()
    }

    /// How many of its tests won't run, since cargo won't run their binaries
    pub fn not_run(&self) -> u64 {
        self.binaries.iter().map(Binary::not_run).sum()
    }

    /// The command as a shell would read it, an argument with a space or a quote in it quoted
    pub fn command_line(&self) -> String {
        command_line(&self.command)
    }

    /// The run as a listing gives it, each failure's output left out
    pub fn listed(mut self) -> TestRun {
        // the outputs are what make a run heavy, and reading the run gives them
        for failure in &mut self.failures {
            failure.output.clear();
        }
        self
    }
}

/// A client opening a run, or opening it again with what it holds after its service restarted
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OpenRun {
    /// The run's id, which its client names: lowercase letters, digits and dashes, at most
    /// [`RUN_ID_MAX`]
    pub id: String,
    /// The project whose tests it runs
    pub project: String,
    /// The plan of the node its checkout is on, if one
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plan: Option<String>,
    /// The node its checkout is on, if one, which needs its plan
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub node: Option<String>,
    /// The host it runs on
    pub host: String,
    /// The checkout it runs in
    pub cwd: PathBuf,
    /// The commit its checkout's HEAD is at, if it has one
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub commit: Option<String>,
    /// The command it runs, its program first
    pub command: Vec<String>,
    /// How long it has gone, in milliseconds: 0 on its first open
    #[serde(default)]
    pub elapsed_ms: u64,
    /// Where it stands
    pub state: RunState,
    /// Its test binaries as they stand, empty until they are listed
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub binaries: Vec<Binary>,
    /// The failures it holds, empty on its first open
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub failures: Vec<FailedTest>,
    /// The tests that ended, every one it holds, empty on its first open
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ended: Vec<EndedTest>,
}

/// What a run's client reports: where the run and each binary stand, and the failures since its
/// last report
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RunReport {
    /// How long the run has gone, in milliseconds
    pub elapsed_ms: u64,
    /// Where it stands
    pub state: RunState,
    /// Its test binaries as they stand, every one, a binary found since added at the end
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub binaries: Vec<Binary>,
    /// The failures since its last report
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub failures: Vec<FailedTest>,
    /// The tests that ended since its last report, passed, failed or ignored
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ended: Vec<EndedTest>,
}

/// A command as a shell would read it, an argument with a space or a quote in it quoted
///
/// # Arguments
///
/// * `command` - The command, its program first
///
/// # Examples
///
/// ```
/// use reef_api::test_run::command_line;
///
/// let command = ["cargo", "test", "it's"].map(String::from);
/// assert_eq!(command_line(&command), r"cargo test 'it'\''s'");
/// ```
pub fn command_line(command: &[String]) -> String {
    command
        .iter()
        .map(|arg| {
            // a plain argument reads as it is, and any other is single-quoted
            let plain = !arg.is_empty()
                && arg
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || "-_./=:,+@%".contains(c));
            match plain {
                true => arg.clone(),
                false => format!("'{}'", arg.replace('\'', r"'\''")),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Cuts a failed test's output to at most [`OUTPUT_MAX`] characters, keeping its end, where its
/// panic is, and saying how much was left out
///
/// # Arguments
///
/// * `output` - The output
///
/// # Examples
///
/// ```
/// use reef_api::test_run::cut_output;
///
/// assert_eq!(cut_output("short"), "short");
/// let cut = cut_output(&format!("{}panicked", "x".repeat(9000)));
/// assert!(cut.starts_with("(1008 characters before) …") && cut.ends_with("panicked"));
/// ```
pub fn cut_output(output: &str) -> String {
    // most outputs are short, and kept whole
    let count = output.chars().count();
    if count <= OUTPUT_MAX {
        return output.to_string();
    }
    let kept: String = output.chars().skip(count - OUTPUT_MAX).collect();
    format!("({} characters before) …{kept}", count - OUTPUT_MAX)
}

#[cfg(test)]
mod tests {
    use super::{Binary, BinaryState, Eta, FailedTest, RunState, TestRun};
    use serde_json::json;

    /// A binary standing somewhere, with its counts
    ///
    /// # Arguments
    ///
    /// * `state` - Where it stands
    /// * `total` - How many tests it holds
    /// * `counts` - How many passed, failed and were ignored
    fn binary(state: BinaryState, total: u64, counts: [u64; 3]) -> Binary {
        Binary {
            package: "reef".to_string(),
            target: "unittests src/lib.rs".to_string(),
            total,
            guessed: false,
            passed: counts[0],
            failed: counts[1],
            ignored: counts[2],
            state,
            started_ms: None,
            ended_ms: None,
        }
    }

    /// A run of three binaries, one done, one running and one cargo won't run, last heard from
    /// at a time
    ///
    /// # Arguments
    ///
    /// * `seen_at` - When its client last reported
    /// * `state` - Where it stands
    fn run(seen_at: u64, state: RunState) -> TestRun {
        TestRun {
            id: "r1".to_string(),
            project: "reef".to_string(),
            plan: Some("central".to_string()),
            node: Some("C102".to_string()),
            host: "box".to_string(),
            cwd: "/src/reef".into(),
            commit: Some("25005a6b622ab3416e7a9c4e24b807d577624cf0".to_string()),
            command: vec!["cargo".to_string(), "test".to_string()],
            started_at: 0,
            seen_at,
            elapsed_ms: 0,
            state,
            binaries: vec![
                binary(BinaryState::Done, 4, [3, 1, 0]),
                binary(BinaryState::Running, 10, [5, 0, 1]),
                binary(BinaryState::NotRun, 7, [0, 0, 0]),
            ],
            failures: vec![FailedTest {
                binary: 0,
                test: "tests::fails".to_string(),
                output: "panicked".to_string(),
            }],
            started_by: crate::user::Author::default(),
            eta: None,
        }
    }

    /// A binary of a target standing somewhere, with its counts and times
    ///
    /// # Arguments
    ///
    /// * `target` - What cargo runs it as
    /// * `state` - Where it stands
    /// * `total` - How many tests it holds
    /// * `counts` - How many passed, failed and were ignored
    /// * `times` - When it started and ended, in milliseconds since the run started
    fn timed(
        target: &str,
        state: BinaryState,
        total: u64,
        counts: [u64; 3],
        times: (Option<u64>, Option<u64>),
    ) -> Binary {
        Binary {
            target: target.to_string(),
            started_ms: times.0,
            ended_ms: times.1,
            ..binary(state, total, counts)
        }
    }

    /// A run of some binaries, standing somewhere, as long as it has gone
    ///
    /// # Arguments
    ///
    /// * `state` - Where it stands
    /// * `elapsed_ms` - How long it has gone
    /// * `binaries` - Its binaries
    fn timed_run(state: RunState, elapsed_ms: u64, binaries: Vec<Binary>) -> TestRun {
        TestRun {
            elapsed_ms,
            binaries,
            failures: Vec::new(),
            ..run(0, state)
        }
    }

    /// The command's last finished run: its unit tests took a second, its integration tests
    /// five, and its doc tests a fifth of one
    fn last() -> TestRun {
        timed_run(
            RunState::Passed,
            7_000,
            vec![
                timed(
                    "unittests src/lib.rs",
                    BinaryState::Done,
                    4,
                    [4, 0, 0],
                    (Some(100), Some(1_100)),
                ),
                timed(
                    "tests/scan.rs",
                    BinaryState::Done,
                    4,
                    [4, 0, 0],
                    (Some(1_100), Some(6_100)),
                ),
                timed(
                    "doc-tests",
                    BinaryState::Done,
                    2,
                    [2, 0, 0],
                    (Some(6_100), Some(6_300)),
                ),
            ],
        )
    }

    /// The command's next run three seconds in: its unit tests done, its integration tests two
    /// seconds into their run with some done, and its doc tests waiting
    ///
    /// # Arguments
    ///
    /// * `scan_done` - How many of the integration tests' four are done
    fn now(scan_done: u64) -> TestRun {
        timed_run(
            RunState::Running,
            3_000,
            vec![
                timed(
                    "unittests src/lib.rs",
                    BinaryState::Done,
                    4,
                    [4, 0, 0],
                    (Some(100), Some(1_000)),
                ),
                timed(
                    "tests/scan.rs",
                    BinaryState::Running,
                    4,
                    [scan_done, 0, 0],
                    (Some(1_000), None),
                ),
                timed(
                    "doc-tests",
                    BinaryState::Waiting,
                    2,
                    [0, 0, 0],
                    (None, None),
                ),
            ],
        )
    }

    /// A run counts its binaries' tests: done, left, and those cargo won't run
    #[test]
    fn a_run_counts_its_binaries() {
        let run = run(0, RunState::Running);
        assert_eq!(run.total(), 21);
        assert_eq!(run.done(), 10);
        assert_eq!((run.passed(), run.failed(), run.ignored()), (8, 1, 1));
        // the running binary's four are left, and the last binary's seven won't run
        assert_eq!(run.left(), 4);
        assert_eq!(run.not_run(), 7);
    }

    /// A run unheard from for a minute reads as gone, unless it ended
    #[test]
    fn a_silent_run_is_gone() {
        // heard from within the minute, it stands as it said
        let running = run(1_000, RunState::Running);
        assert_eq!(running.clone().at(61_000).state, RunState::Running);
        assert!(running.clone().at(61_000).live());
        // a minute and a moment later, it is gone, with no end to expect
        let mut running = running;
        running.eta = Some(Eta {
            ends_ms: 9_000,
            rough: false,
        });
        assert_eq!(
            running.clone().at(61_000).eta.map(|eta| eta.ends_ms),
            Some(9_000)
        );
        let gone = running.at(61_001);
        assert_eq!((gone.state, gone.eta), (RunState::Gone, None));
        // and one that ended stays as it ended
        let failed = run(1_000, RunState::Failed);
        assert_eq!(failed.clone().at(99_000).state, RunState::Failed);
        assert!(!failed.live());
    }

    /// A listing leaves each failure's output out, and the wire takes the shape written
    #[test]
    fn a_listing_reads_light() {
        let listed = run(0, RunState::Failed).listed();
        assert_eq!(listed.failures[0].output, "");
        let wire = serde_json::to_value(&listed).unwrap();
        assert_eq!(
            wire["failures"],
            json!([{"binary": 0, "test": "tests::fails"}])
        );
        assert_eq!(wire["state"], "failed");
        assert_eq!(wire["binaries"][2]["state"], "not-run");
        assert_eq!(serde_json::from_value::<TestRun>(wire).unwrap(), listed);
    }

    /// A run kept before runs recorded their commit reads back with none, and one kept since
    /// with its own
    #[test]
    fn a_run_kept_before_commits_reads_with_none() {
        // the run as the wire took it, its commit left out as a run kept before C196 has it
        let mut wire = serde_json::to_value(run(0, RunState::Passed)).unwrap();
        assert_eq!(wire["commit"], "25005a6b622ab3416e7a9c4e24b807d577624cf0");
        wire.as_object_mut().unwrap().remove("commit");
        let old: TestRun = serde_json::from_value(wire).unwrap();
        assert_eq!(old.commit, None);
        // and none is left out of what is written
        let written = serde_json::to_value(&old).unwrap();
        assert!(written.get("commit").is_none(), "{written}");
    }

    /// A run of a command run before is estimated from that run's binaries' times: the waiting
    /// ones at their last times, and the running one at its last time less its time so far, or
    /// at its own rate where that says longer
    #[test]
    fn a_run_is_estimated_from_its_commands_last_run() {
        let last = last();
        // the integration tests have three seconds left of their five, and the doc tests a
        // fifth of one, which their three of four done at that rate don't outrun
        let eta = now(3).estimate(Some(&last));
        assert_eq!(
            eta,
            Some(Eta {
                ends_ms: 3_000 + 3_000 + 200,
                rough: false
            })
        );
        // with one of four done in two seconds, their own rate says six more, which wins
        let eta = now(1).estimate(Some(&last));
        assert_eq!(
            eta,
            Some(Eta {
                ends_ms: 3_000 + 6_000 + 200,
                rough: false
            })
        );
        // a binary past its last time takes what its own rate says it has left
        let mut over = now(3);
        over.elapsed_ms = 8_000;
        let eta = over.estimate(Some(&last)).unwrap();
        assert_eq!(eta.ends_ms, 8_000 + 7_000 / 3 + 200);
        // a run that is building, or has ended, says none
        let building = timed_run(RunState::Building, 3_000, now(3).binaries);
        assert_eq!(building.estimate(Some(&last)), None);
        assert_eq!(last.estimate(Some(&last)), None);
    }

    /// A command with no earlier run is estimated from its rate alone, the running binary at its
    /// own and the rest at the run's, and marked rough; with no test ended there is none
    #[test]
    fn a_first_run_is_estimated_from_its_rate_and_marked_rough() {
        // the integration tests' one in two seconds leaves six for their other three, and the
        // run's five tests in 2.9 seconds of binaries leave about 1.2 for the doc tests' two
        let eta = now(1).estimate(None);
        assert_eq!(
            eta,
            Some(Eta {
                ends_ms: 3_000 + 6_000 + (900 + 2_000) * 2 / 5,
                rough: true
            })
        );
        // even once nothing is left to run, it was never estimated from a run
        let ended = timed_run(
            RunState::Running,
            3_000,
            vec![timed(
                "tests/scan.rs",
                BinaryState::Done,
                4,
                [4, 0, 0],
                (Some(0), Some(3_000)),
            )],
        );
        assert_eq!(
            ended.estimate(None),
            Some(Eta {
                ends_ms: 3_000,
                rough: true
            })
        );
        // the first binary just started, with no test ended, says nothing yet
        let started = timed_run(
            RunState::Running,
            500,
            vec![timed(
                "tests/scan.rs",
                BinaryState::Running,
                4,
                [0, 0, 0],
                (Some(100), None),
            )],
        );
        assert_eq!(started.estimate(None), None);
    }

    /// A binary new since the command's last run, and the running one where that run's ended
    /// without a whole time, are estimated from a rate, which makes the estimate rough
    #[test]
    fn a_binary_new_since_the_last_run_is_estimated_from_its_rate() {
        let last = last();
        // a new integration test waits after the doc tests, with three tests
        let mut grown = now(3);
        grown.binaries.push(timed(
            "tests/new.rs",
            BinaryState::Waiting,
            3,
            [0, 0, 0],
            (None, None),
        ));
        // this run's seven tests in 2.9 seconds of binaries give its three
        let eta = grown.estimate(Some(&last));
        assert_eq!(
            eta,
            Some(Eta {
                ends_ms: 3_000 + 3_000 + 200 + 2_900 * 3 / 7,
                rough: true
            })
        );
        // with none of this run's tests ended, the last run's ten in 6.2 seconds stand in
        let mut cold = grown.clone();
        cold.binaries[0].passed = 0;
        cold.binaries[1].passed = 0;
        let eta = cold.estimate(Some(&last)).unwrap();
        assert_eq!(eta.ends_ms, 3_000 + 3_000 + 200 + 6_200 * 3 / 10);
        assert!(eta.rough);
        // a binary that ran last time but died has no whole time, so its rate stands in
        let mut died = last.clone();
        died.binaries[1].state = BinaryState::NotRun;
        let eta = now(3).estimate(Some(&died)).unwrap();
        assert_eq!(eta.ends_ms, 3_000 + 2_000 / 3 + 200);
        assert!(eta.rough);
    }
}
