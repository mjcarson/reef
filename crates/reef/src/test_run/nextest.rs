//! Reading a `cargo nextest run` as it comes: nextest's own lines saying how many tests it
//! starts, how each test's try ended and how long it took, what a failed one printed, and how the
//! run ended
//!
//! - **The run is one binary.** nextest runs every binary's tests at once and says only the run's
//!   total, in `Starting N tests across M binaries`, so the run reports one binary of that total,
//!   timed from that line to the summary, which the ETA's last time and rate then fit.
//! - **A test's last try is its result,** read from its status line with its time, such as
//!   `PASS [   0.002s] fixture tests::adds` or `TRY 2 FAIL [   0.002s] fixture tests::flaky`,
//!   so a test retried counts once. A failed try is held until the test tries again or the run
//!   ends, so no failure is told that a later try passed.
//! - **A failure's output is the blocks nextest shows under it,** `stdout ───` and `stderr ───`,
//!   up to the next line of nextest's own.
//! - **The summary has the last word,** its counts replacing those the status lines added up to,
//!   and the status lines it lists again after it left out.
//! - **A pty's lines can end by wrapping.** nextest's progress display pads each line it draws to
//!   the terminal's width rather than ending it, so through a pty the lines are split as a
//!   terminal shows them ([`Rows`]).

use reef_api::test_result::{EndedTest, NEXTEST_PACKAGE, TestOutcome};
use reef_api::test_run::{Binary, BinaryState, FailedTest, KEPT_FAILURES, RunState, cut_output};
use std::collections::HashMap;

use super::libtest::{Ending, Stream, waiting};

/// The package the run's one binary names
pub const PACKAGE: &str = NEXTEST_PACKAGE;

/// What the run's one binary runs, which names it across runs of a command
pub const TARGET: &str = "all binaries";

/// Where an escape sequence the rows are reading has got to
#[derive(Debug, Clone, Default, PartialEq, Eq)]
enum Escape {
    /// In no escape
    #[default]
    None,
    /// Just past an `ESC`
    Esc,
    /// In a control sequence, `ESC [`, with its parameters so far
    Csi(Vec<u8>),
    /// In a string, such as an operating system command's link, until a bell or `ESC \`
    String,
    /// Just past an `ESC` in a string, which ends it
    StringEsc,
    /// In a character set's designation, which takes one more byte
    Charset,
}

/// Splits what a terminal shows into lines as it comes: a line ends at a newline, where the
/// cursor moves to another row, or where it wraps past the terminal's width from a row its
/// padding filled, as nextest's progress display ends the lines it draws
///
/// A row filled to its last column with text, not padding, goes on into the next, as a long
/// test's name does. Each line comes as a terminal shows it: escapes left out, a row drawn
/// again after a carriage return drawn over, and its padding trimmed off.
#[derive(Debug, Default)]
pub struct Rows {
    /// The text of the line's earlier rows, which it wrapped from
    wrapped: String,
    /// The row the cursor is on, a character a column
    row: Vec<char>,
    /// The cursor's column in its row
    col: usize,
    /// Whether the cursor is past the row's last column, so the next character wraps
    wrapping: bool,
    /// Where an escape sequence has got to
    escape: Escape,
    /// The bytes of a character not yet whole
    utf8: Vec<u8>,
}

impl Rows {
    /// Takes a chunk of what a terminal is sent, returning each line it finished
    ///
    /// # Arguments
    ///
    /// * `bytes` - The chunk, as read
    /// * `width` - How many columns the terminal has, none for a width not known
    ///
    /// # Examples
    ///
    /// ```
    /// use reef::test_run::nextest::Rows;
    ///
    /// // a row padded to the terminal's width ends its line, and a long one wraps on
    /// let mut rows = Rows::default();
    /// let lines = rows.push(b"short     0123456789wrapped   \x1b[1A\r\x1b[2Kdrawn\n", 10);
    /// assert_eq!(lines, ["short", "0123456789wrapped", "drawn"]);
    /// ```
    pub fn push(&mut self, bytes: &[u8], width: usize) -> Vec<String> {
        // a width not known never wraps
        let width = match width {
            0 => usize::MAX,
            width => width,
        };
        let mut lines = Vec::new();
        for &byte in bytes {
            self.byte(byte, width, &mut lines);
        }
        lines
    }

    /// The last line, which the stream ended without ending, if it held one
    pub fn finish(&mut self) -> Option<String> {
        let line = self.end_line();
        (!line.is_empty()).then_some(line)
    }

    /// Takes one byte
    ///
    /// # Arguments
    ///
    /// * `byte` - The byte
    /// * `width` - How many columns the terminal has
    /// * `lines` - The lines finished so far
    fn byte(&mut self, byte: u8, width: usize, lines: &mut Vec<String>) {
        match std::mem::take(&mut self.escape) {
            // an escape's next byte says what kind it is
            Escape::Esc => {
                self.escape = match byte {
                    b'[' => Escape::Csi(Vec::new()),
                    b']' | b'P' | b'X' | b'^' | b'_' => Escape::String,
                    b'(' | b')' | b'*' | b'+' | b'-' | b'.' | b'/' | b'#' | b'%' => Escape::Charset,
                    // any other escape is two bytes long
                    _ => Escape::None,
                };
            }
            // a control sequence ends at its final byte
            Escape::Csi(mut params) => match byte {
                0x40..=0x7e => self.control(&params, byte, lines),
                _ => {
                    params.push(byte);
                    self.escape = Escape::Csi(params);
                }
            },
            // a string ends at a bell, or at `ESC \`
            Escape::String => {
                self.escape = match byte {
                    0x07 => Escape::None,
                    0x1b => Escape::StringEsc,
                    _ => Escape::String,
                };
            }
            // the byte after an `ESC` in a string, and a character set's, end them
            Escape::StringEsc | Escape::Charset => {}
            // outside an escape, a byte is text or moves the cursor
            Escape::None => self.plain(byte, width, lines),
        }
    }

    /// Takes a byte outside any escape
    ///
    /// # Arguments
    ///
    /// * `byte` - The byte
    /// * `width` - How many columns the terminal has
    /// * `lines` - The lines finished so far
    fn plain(&mut self, byte: u8, width: usize, lines: &mut Vec<String>) {
        // a character's later bytes wait for the rest of it
        if !self.utf8.is_empty() || byte >= 0x80 {
            self.utf8.push(byte);
            match std::str::from_utf8(&self.utf8) {
                Ok(text) => {
                    let chars: Vec<char> = text.chars().collect();
                    self.utf8.clear();
                    for c in chars {
                        self.put(c, width, lines);
                    }
                }
                // a character can be four bytes long, and one longer is no character
                Err(error) if error.error_len().is_none() && self.utf8.len() < 4 => {}
                Err(_) => {
                    self.utf8.clear();
                    self.put(char::REPLACEMENT_CHARACTER, width, lines);
                }
            }
            return;
        }
        match byte {
            0x1b => self.escape = Escape::Esc,
            // a newline ends the line
            b'\n' => lines.push(self.end_line()),
            // a carriage return goes back to the row's start, to draw over it
            b'\r' => {
                self.col = 0;
                self.wrapping = false;
            }
            // a tab goes on to the next stop
            b'\t' => {
                let stop = (self.col / 8 + 1) * 8;
                while self.col < stop.min(width) {
                    self.put(' ', width, lines);
                }
            }
            // any other control character shows nothing
            byte if byte < 0x20 || byte == 0x7f => {}
            byte => self.put(char::from(byte), width, lines),
        }
    }

    /// Acts on a control sequence: a cursor moved to another row ends the line, and an erase
    /// clears what it erases
    ///
    /// # Arguments
    ///
    /// * `params` - Its parameters
    /// * `last` - Its final byte
    /// * `lines` - The lines finished so far
    fn control(&mut self, params: &[u8], last: u8, lines: &mut Vec<String>) {
        match last {
            // up, down, to another line, or to a place: the line is done, if it said anything
            b'A' | b'B' | b'E' | b'F' | b'H' | b'f' | b'd' => {
                let line = self.end_line();
                if !line.is_empty() {
                    lines.push(line);
                }
            }
            // erasing in the row: to its end, to the cursor, or all of it
            b'K' => match params {
                b"" | b"0" => self.row.truncate(self.col),
                b"1" => {
                    let upto = (self.col + 1).min(self.row.len());
                    self.row[..upto].fill(' ');
                }
                _ => self.row.clear(),
            },
            // colours and the rest show nothing
            _ => {}
        }
    }

    /// Draws a character at the cursor, wrapping first if the cursor is past the row's end
    ///
    /// # Arguments
    ///
    /// * `c` - The character
    /// * `width` - How many columns the terminal has
    /// * `lines` - The lines finished so far
    fn put(&mut self, c: char, width: usize, lines: &mut Vec<String>) {
        // a row its padding filled ended its line, and one its text filled goes on
        if self.wrapping {
            match self.row.last() {
                Some(' ') => lines.push(self.end_line()),
                _ => {
                    self.wrapped.extend(self.row.drain(..));
                    self.col = 0;
                }
            }
            self.wrapping = false;
        }
        // the character over what was there, or after it
        if self.col < self.row.len() {
            self.row[self.col] = c;
        } else {
            self.row.resize(self.col, ' ');
            self.row.push(c);
        }
        self.col += 1;
        if self.col >= width {
            self.wrapping = true;
        }
    }

    /// Ends the line, returning its text, its padding trimmed off
    fn end_line(&mut self) -> String {
        let mut line = std::mem::take(&mut self.wrapped);
        line.extend(self.row.drain(..));
        self.col = 0;
        self.wrapping = false;
        line.trim_end().to_string()
    }
}

/// How a test ended, as its status line says
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    /// It passed, or passed leaking a handle
    Passed,
    /// It failed, timed out, or was ended by a signal
    Failed,
}

/// A test's last try, as its status line said
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TestEnd {
    /// The test as nextest names it: its binary's id, then its name, such as
    /// `fixture::more more_one`
    pub test: String,
    /// How it ended
    pub outcome: Outcome,
    /// How long its last try took, in milliseconds
    pub ms: u64,
    /// How many times it was tried
    pub tries: u32,
}

/// One of nextest's status lines: how a test's try ended, or what is said of a test as it runs
#[derive(Debug, Clone, PartialEq, Eq)]
struct Status<'a> {
    /// What it says, such as `PASS`, `FAIL`, `SLOW` or `SIGSEGV`
    word: &'a str,
    /// Which try it is, where the test is retried
    tried: Option<u32>,
    /// How long the test took, where the line says
    ms: Option<u64>,
    /// The test, its binary's id then its name
    test: &'a str,
}

impl Status<'_> {
    /// How the test ended, if the line says it ended
    fn outcome(&self) -> Option<Outcome> {
        match self.word {
            // a failure of any kind, a timeout, or a signal
            word if word.contains("FAIL") || word.starts_with("SIG") => Some(Outcome::Failed),
            "TIMEOUT" | "ABORT" => Some(Outcome::Failed),
            "PASS" | "LEAK" => Some(Outcome::Passed),
            // `SKIP`, `SLOW`, `RETRY` and the rest say nothing of how it ended
            _ => None,
        }
    }
}

/// Reads one of nextest's status lines, `[TRY n] WORD [ d.ddds] [(i/n)] <binary> <test>`, its
/// word right-aligned
///
/// # Arguments
///
/// * `line` - The line, as a terminal shows it
fn status(line: &str) -> Option<Status<'_>> {
    // the word, then the time in brackets
    let (head, rest) = line.trim_start().split_once(" [")?;
    let (time, rest) = rest.split_once("] ")?;
    // the try, where the test is retried
    let (tried, word) = match head.strip_prefix("TRY ") {
        Some(tried) => {
            let (count, word) = tried.split_once(' ')?;
            (Some(count.parse().ok()?), word)
        }
        None => (None, head),
    };
    // a word is nextest's capitals, such as `LEAK-FAIL` or `FLAKY 2/2`
    let first = word.split(' ').next().unwrap_or(word);
    let capitals = !first.is_empty() && first.chars().all(|c| c.is_ascii_uppercase() || c == '-');
    if !capitals {
        return None;
    }
    // the time, which a test still running is past, and a skipped one lacks
    let time = time.trim().trim_start_matches('>').trim();
    let ms = time
        .strip_suffix('s')
        .and_then(|seconds| seconds.parse::<f64>().ok())
        .map(|seconds| (seconds * 1000.0).round() as u64);
    // the counter, where nextest gives one, then the binary and the test
    let rest = match rest.strip_prefix('(') {
        Some(counted) => counted.split_once(") ")?.1,
        None => rest,
    };
    let test = rest.trim();
    test.contains(' ').then_some(Status {
        word,
        tried,
        ms,
        test,
    })
}

/// How many tests nextest starts, from its `Starting N tests across M binaries`
///
/// # Arguments
///
/// * `line` - The line, as a terminal shows it
fn starting(line: &str) -> Option<u64> {
    let rest = line.trim_start().strip_prefix("Starting ")?;
    let (count, rest) = rest.split_once(' ')?;
    match rest.starts_with("test") {
        true => count.parse().ok(),
        false => None,
    }
}

/// How many tests ran and passed, from nextest's `Summary [ d.ddds] R[/N] tests run: X passed…`
///
/// # Arguments
///
/// * `line` - The line, as a terminal shows it
fn summary(line: &str) -> Option<(u64, u64)> {
    let rest = line.trim_start().strip_prefix("Summary [")?;
    let (_, rest) = rest.split_once("] ")?;
    // `7 tests run:`, or `2/6 tests run:` for a run cancelled before its end
    let (ran, rest) = rest.split_once(' ')?;
    let ran = ran.split('/').next()?.parse().ok()?;
    let rest = rest
        .strip_prefix("tests run: ")
        .or_else(|| rest.strip_prefix("test run: "))?;
    let (passed, rest) = rest.split_once(' ')?;
    match rest.starts_with("passed") {
        true => Some((ran, passed.parse().ok()?)),
        false => None,
    }
}

/// Whether a line heads one of a failure's output blocks, such as `stdout ───`
///
/// # Arguments
///
/// * `line` - The line, as a terminal shows it
fn header(line: &str) -> bool {
    let trimmed = line.trim();
    ["stdout ─", "stderr ─", "output ─"]
        .iter()
        .any(|head| trimmed.starts_with(head))
        && trimmed.ends_with('─')
}

/// Whether a line is nextest's own, which ends a failure's output: a status line, a rule, its
/// progress display, its start, its summary, or its cancelling
///
/// # Arguments
///
/// * `line` - The line, as a terminal shows it
fn own(line: &str) -> bool {
    let trimmed = line.trim();
    let rule = !trimmed.is_empty() && trimmed.chars().all(|c| c == '─');
    rule || drawn(trimmed)
        || status(line).is_some()
        || starting(line).is_some()
        || summary(line).is_some()
        || trimmed.starts_with("Cancelling ")
        || trimmed == "Cancelling"
}

/// Whether a line is one of nextest's progress display's: its bar, `Running [ 00:00:01] …`, or
/// a running test's, `[ 00:00:01] <binary> <test>`
///
/// # Arguments
///
/// * `trimmed` - The line, as a terminal shows it, its spaces trimmed
fn drawn(trimmed: &str) -> bool {
    let rest = trimmed.strip_prefix("Running ").unwrap_or(trimmed);
    // a time, such as `[ 00:00:01]`, two digits a part
    let Some((time, _)) = rest.strip_prefix('[').and_then(|rest| rest.split_once(']')) else {
        return false;
    };
    let parts: Vec<&str> = time.trim().split(':').collect();
    parts.len() == 3
        && parts
            .iter()
            .all(|part| part.len() == 2 && part.chars().all(|c| c.is_ascii_digit()))
}

/// Whether nextest said the run failed
///
/// # Arguments
///
/// * `line` - The line, as a terminal shows it
fn said_failed(line: &str) -> bool {
    line.trim_start().starts_with("error: test run failed")
}

/// A failed test whose output nextest shows under its status line
#[derive(Debug, Clone)]
struct Failing {
    /// The test, its binary's id then its name
    test: String,
    /// Whether it was one try of a test retried, so a later try may pass
    tried: bool,
    /// Its output's lines so far, from its first block's header on
    lines: Vec<String>,
}

impl Failing {
    /// Its output: its blocks, their headers among them, blank lines at either end left off and
    /// the indent they share taken out
    fn output(&self) -> String {
        // the lines between the first and the last that say anything
        let said = |line: &&String| !line.trim().is_empty();
        let first = self.lines.iter().position(|line| said(&line));
        let last = self.lines.iter().rposition(|line| said(&line));
        let (Some(first), Some(last)) = (first, last) else {
            return String::new();
        };
        let lines = &self.lines[first..=last];
        // less the indent every line that says anything starts with
        let indent = lines
            .iter()
            .filter(said)
            .map(|line| line.len() - line.trim_start_matches(' ').len())
            .min()
            .unwrap_or(0);
        lines
            .iter()
            .map(|line| line.get(indent..).unwrap_or("").trim_end())
            .collect::<Vec<_>>()
            .join("\n")
    }
}

/// What a nextest run's output has said: the run as one binary, each test's last try, its
/// failures, and where it stands
#[derive(Debug, Clone)]
pub struct Tally {
    /// The run as one binary, once nextest says how many tests it starts
    binary: Option<Binary>,
    /// Its failures, the first [`KEPT_FAILURES`] of them, each output cut
    failures: Vec<FailedTest>,
    /// Where it stands
    state: RunState,
    /// Each test's last try, in the order each first ended
    tests: Vec<TestEnd>,
    /// Each try of a test, in the order it ended, so the last of a test's is its result
    ended: Vec<EndedTest>,
    /// Where each test's last try is among them, by the test
    places: HashMap<String, usize>,
    /// The failed test whose output nextest is showing, if one is
    failing: Option<Failing>,
    /// Failed tries, each held until its test tries again or the run ends
    held: Vec<Failing>,
    /// Whether the summary came, after which a status line only says again how a test ended
    summarized: bool,
    /// Whether nextest said the run failed
    said_failed: bool,
}

impl Default for Tally {
    /// A run that is building, its total not yet known
    fn default() -> Tally {
        Tally {
            binary: None,
            failures: Vec::new(),
            state: RunState::Building,
            tests: Vec::new(),
            ended: Vec::new(),
            places: HashMap::new(),
            failing: None,
            held: Vec::new(),
            summarized: false,
            said_failed: false,
        }
    }
}

impl Tally {
    /// Where the run stands
    pub fn state(&self) -> RunState {
        self.state
    }

    /// Its one binary, once nextest says how many tests it starts
    pub fn binaries(&self) -> Vec<Binary> {
        self.binary.iter().cloned().collect()
    }

    /// Its failures so far, oldest first
    pub fn failures(&self) -> &[FailedTest] {
        &self.failures
    }

    /// Each test's last try so far, in the order each first ended
    pub fn tests(&self) -> &[TestEnd] {
        &self.tests
    }

    /// Each try of a test so far, oldest first, a test's later try after its earlier
    pub fn ended(&self) -> &[EndedTest] {
        &self.ended
    }

    /// Reads one line of the run's output
    ///
    /// # Arguments
    ///
    /// * `stream` - Where it came from
    /// * `line` - The line, as a terminal shows it
    /// * `at` - When it came, in milliseconds since the run started
    pub fn line(&mut self, stream: Stream, line: &str, at: u64) {
        // nextest says everything on standard error, so standard output is only what a test
        // printed uncaptured
        if stream == Stream::Out {
            return;
        }
        // after the summary, only whether the run failed is news
        if self.summarized {
            self.said_failed |= said_failed(line);
            return;
        }
        // a failure's output, from its first block's header until a line of nextest's own
        if let Some(failing) = &mut self.failing {
            let in_block = !failing.lines.is_empty();
            if header(line) || (in_block && !own(line)) {
                failing.lines.push(line.to_string());
                return;
            }
            self.close_failing();
        }
        // nextest's start, a test's try, and its summary
        if let Some(total) = starting(line) {
            self.start(total, at);
            return;
        }
        if let Some(status) = status(line) {
            self.status(&status);
            return;
        }
        if let Some((ran, passed)) = summary(line) {
            self.summarize(ran, passed, at);
            return;
        }
        self.said_failed |= said_failed(line);
    }

    /// Ends the run as nextest ended: the failures it holds told, the binary ended if no summary
    /// ended it, and the run's state as it ended
    ///
    /// # Arguments
    ///
    /// * `ending` - How nextest ended
    /// * `at` - When, in milliseconds since the run started
    pub fn end(&mut self, ending: Ending, at: u64) {
        // what a summary would have ended
        if !self.summarized {
            self.close_failing();
            self.keep_held();
            self.end_binary(at);
        }
        let failed = self.said_failed || self.binary.as_ref().is_some_and(|run| run.failed > 0);
        self.state = match (ending.passed, ending.interrupted, failed) {
            (true, _, _) => RunState::Passed,
            (false, true, _) => RunState::Stopped,
            (false, false, true) => RunState::Failed,
            (false, false, false) => RunState::Stopped,
        };
    }

    /// Starts the run's one binary, of as many tests as nextest starts
    ///
    /// # Arguments
    ///
    /// * `total` - How many
    /// * `at` - When, in milliseconds since the run started
    fn start(&mut self, total: u64, at: u64) {
        let mut binary = waiting(PACKAGE, TARGET, total, false);
        binary.state = BinaryState::Running;
        binary.started_ms = Some(at);
        self.binary = Some(binary);
        self.state = RunState::Running;
    }

    /// Reads a status line: a try that ended counts as the test's last, and a failure's output
    /// follows it
    ///
    /// # Arguments
    ///
    /// * `status` - The line
    fn status(&mut self, status: &Status<'_>) {
        // a test tried again lets go of its failed try held
        if status.tried.is_some() {
            self.held.retain(|held| held.test != status.test);
        }
        let Some(outcome) = status.outcome() else {
            return;
        };
        let tries = status.tried.unwrap_or(1);
        self.record(status.test, outcome, status.ms.unwrap_or(0), tries);
        // its output comes under a failure's line
        if outcome == Outcome::Failed {
            self.failing = Some(Failing {
                test: status.test.to_string(),
                tried: status.tried.is_some(),
                lines: Vec::new(),
            });
        }
    }

    /// Notes a test's last try, counting it in place of any earlier try's
    ///
    /// # Arguments
    ///
    /// * `test` - The test
    /// * `outcome` - How it ended
    /// * `ms` - How long it took
    /// * `tries` - Which try it was
    fn record(&mut self, test: &str, outcome: Outcome, ms: u64, tries: u32) {
        // every try is told in turn, so a later one stands as the test's result
        self.ended.push(EndedTest {
            binary: 0,
            test: test.to_string(),
            outcome: match outcome {
                Outcome::Passed => TestOutcome::Passed,
                Outcome::Failed => TestOutcome::Failed,
            },
        });
        let ended = TestEnd {
            test: test.to_string(),
            outcome,
            ms,
            tries,
        };
        // an earlier try is no longer counted
        let earlier = match self.places.get(test) {
            Some(&place) => Some(std::mem::replace(&mut self.tests[place], ended)),
            None => {
                self.places.insert(test.to_string(), self.tests.len());
                self.tests.push(ended);
                None
            }
        };
        let Some(binary) = &mut self.binary else {
            return;
        };
        if let Some(earlier) = earlier {
            match earlier.outcome {
                Outcome::Passed => binary.passed = binary.passed.saturating_sub(1),
                Outcome::Failed => binary.failed = binary.failed.saturating_sub(1),
            }
        }
        match outcome {
            Outcome::Passed => binary.passed += 1,
            Outcome::Failed => binary.failed += 1,
        }
        binary.total = binary.total.max(binary.done());
    }

    /// Ends the failure whose output was being read: told, or held if a later try may pass
    fn close_failing(&mut self) {
        let Some(failing) = self.failing.take() else {
            return;
        };
        match failing.tried {
            true => self.held.push(failing),
            false => self.keep(&failing),
        }
    }

    /// Tells each failed try still held, since no later try came
    fn keep_held(&mut self) {
        for failing in std::mem::take(&mut self.held) {
            self.keep(&failing);
        }
    }

    /// Keeps a failure, up to the most a run keeps, its output cut
    ///
    /// # Arguments
    ///
    /// * `failing` - The failure
    fn keep(&mut self, failing: &Failing) {
        if self.failures.len() < KEPT_FAILURES {
            self.failures.push(FailedTest {
                binary: 0,
                test: failing.test.clone(),
                output: cut_output(&failing.output()),
            });
        }
    }

    /// Reads the summary, whose counts have the last word, ending the binary
    ///
    /// # Arguments
    ///
    /// * `ran` - How many tests ran
    /// * `passed` - How many of them passed
    /// * `at` - When, in milliseconds since the run started
    fn summarize(&mut self, ran: u64, passed: u64, at: u64) {
        self.close_failing();
        self.keep_held();
        if let Some(binary) = &mut self.binary {
            binary.passed = passed;
            binary.failed = ran.saturating_sub(passed);
            binary.total = binary.total.max(ran);
        }
        self.end_binary(at);
        self.summarized = true;
    }

    /// Ends the binary if it runs: done if every test it started ended, else not run, as one
    /// cancelled after a failure is
    ///
    /// # Arguments
    ///
    /// * `at` - When, in milliseconds since the run started
    fn end_binary(&mut self, at: u64) {
        let Some(binary) = &mut self.binary else {
            return;
        };
        if binary.state != BinaryState::Running {
            return;
        }
        binary.ended_ms = Some(at);
        binary.state = match binary.done() < binary.total {
            true => BinaryState::NotRun,
            false => BinaryState::Done,
        };
    }
}

#[cfg(test)]
mod tests {
    use super::{Outcome, Rows, Tally, TestEnd, status};
    use crate::test_run::libtest::{Ending, Lines, Stream, visible};
    use reef_api::test_result::TestOutcome;
    use reef_api::test_run::{BinaryState, RunState};

    /// A real `cargo nextest run --color always --no-fail-fast -E 'not test(flaky)'` of cargo-nextest
    /// 0.9.152, through an 80-column pty with its progress display: five quick tests that pass,
    /// one whose name wraps past the edge, one that prints and fails, and one that takes half a
    /// second, across a lib and an integration test, with one ignored and one filtered out
    const PTY: &[u8] = include_bytes!("fixtures/nextest.ansi");

    /// The same crate's run with `--retries 1`, through a pipe: a flaky test that passes on its
    /// second try, and one that fails both
    const RETRIES: &[u8] = include_bytes!("fixtures/nextest-retries.txt");

    /// Its run with one thread and fail-fast, through a pipe, cancelled after its first failure
    const CANCELLED: &[u8] = include_bytes!("fixtures/nextest-cancelled.txt");

    /// The columns the pty fixture was drawn at
    const PTY_WIDTH: usize = 80;

    /// How a run ends when nextest exits with a failure
    const FAILED: Ending = Ending {
        passed: false,
        interrupted: false,
    };

    /// Reads a whole output through a pty, a chunk at a time as a pty hands them over
    ///
    /// # Arguments
    ///
    /// * `tally` - The run
    /// * `output` - The output
    /// * `chunk` - How many bytes each read takes
    fn read_pty(tally: &mut Tally, output: &[u8], chunk: usize) {
        let mut rows = Rows::default();
        for (at, bytes) in output.chunks(chunk).enumerate() {
            for line in rows.push(bytes, PTY_WIDTH) {
                tally.line(Stream::Both, &line, at as u64);
            }
        }
        if let Some(line) = rows.finish() {
            tally.line(Stream::Both, &line, 99_999);
        }
    }

    /// Reads a whole output through a pipe, its lines as standard error's
    ///
    /// # Arguments
    ///
    /// * `tally` - The run
    /// * `output` - The output
    fn read_pipe(tally: &mut Tally, output: &[u8]) {
        let mut lines = Lines::default();
        for (at, line) in lines.push(output).into_iter().enumerate() {
            tally.line(Stream::Err, &visible(&line), at as u64);
        }
    }

    /// A test's last try, as the tally holds it
    ///
    /// # Arguments
    ///
    /// * `tally` - The run
    /// * `test` - The test, its binary's id then its name
    fn ended<'a>(tally: &'a Tally, test: &str) -> &'a TestEnd {
        tally
            .tests()
            .iter()
            .find(|ended| ended.test == test)
            .unwrap_or_else(|| panic!("{test} ended: {:#?}", tally.tests()))
    }

    /// nextest's output, through a pty with its progress display, is read into each test's
    /// result, time and failure output, the run one binary of the total it starts
    #[test]
    fn output_reads_into_results_times_and_failures() {
        let mut tally = Tally::default();
        read_pty(&mut tally, PTY, 37);
        tally.end(FAILED, 100_000);
        // the run as one binary of the seven tests nextest started, each one ended
        let binaries = tally.binaries();
        assert_eq!(binaries.len(), 1);
        let run = &binaries[0];
        assert_eq!(
            (run.total, run.passed, run.failed, run.ignored, run.guessed),
            (7, 6, 1, 0, false)
        );
        assert_eq!(run.state, BinaryState::Done);
        assert!(run.ran_ms().is_some());
        // each test's result and time, the one whose name wrapped past the edge among them
        assert_eq!(tally.tests().len(), 7);
        let slow = ended(&tally, "fixture::more more_slow");
        assert_eq!(
            (slow.outcome, slow.ms, slow.tries),
            (Outcome::Passed, 502, 1)
        );
        let long =
            "fixture tests::a_test_whose_name_runs_on_past_the_edge_of_an_eighty_column_terminal";
        assert_eq!(ended(&tally, long).outcome, Outcome::Passed);
        let fails = ended(&tally, "fixture tests::prints_then_fails");
        assert_eq!((fails.outcome, fails.ms), (Outcome::Failed, 2));
        // the one failure, once though the summary names it again, with its stdout and its
        // panic, no colour, and none of the progress display drawn after it
        let failures = tally.failures();
        assert_eq!(failures.len(), 1);
        assert_eq!(failures[0].binary, 0);
        assert_eq!(failures[0].test, "fixture tests::prints_then_fails");
        let output = &failures[0].output;
        assert!(
            output.starts_with("stdout ───\n\n  running 1 test\n  about to fail"),
            "{output}"
        );
        assert!(output.contains("stderr ───"));
        assert!(output.contains("assertion `left == right` failed: one and one"));
        assert!(output.ends_with("to display a backtrace"), "{output}");
        assert!(!output.contains('\x1b') && !output.contains("00:00:00"));
        assert_eq!(tally.state(), RunState::Failed);
    }

    /// A retried test counts once, by its last try: a flaky one passes, and one that failed both
    /// tries is one failure, with its last try's output, told only once no try is left
    #[test]
    fn retried_tests_count_once_by_their_last_try() {
        let mut tally = Tally::default();
        read_pipe(&mut tally, RETRIES);
        let flaky = ended(&tally, "fixture tests::flaky");
        assert_eq!((flaky.outcome, flaky.tries), (Outcome::Passed, 2));
        let fails = ended(&tally, "fixture tests::prints_then_fails");
        assert_eq!((fails.outcome, fails.tries), (Outcome::Failed, 2));
        let run = &tally.binaries()[0];
        assert_eq!((run.total, run.passed, run.failed), (3, 2, 1));
        assert_eq!(run.state, BinaryState::Done);
        // one failure, its output its second try's, whose thread is its own
        let failures = tally.failures();
        assert_eq!(failures.len(), 1);
        assert_eq!(failures[0].test, "fixture tests::prints_then_fails");
        assert!(
            failures[0].output.contains("(3677542) panicked"),
            "{}",
            failures[0].output
        );
        tally.end(FAILED, 100);
        assert_eq!(tally.state(), RunState::Failed);
        // every try is told, so the flaky test's last, its pass, stands as its result
        let last = |test: &str| {
            tally
                .ended()
                .iter()
                .rev()
                .find(|ended| ended.test == test)
                .map(|ended| (ended.binary, ended.outcome))
        };
        assert_eq!(last("fixture tests::flaky"), Some((0, TestOutcome::Passed)));
        assert_eq!(
            last("fixture tests::prints_then_fails"),
            Some((0, TestOutcome::Failed))
        );
        let tries = |test: &str| {
            tally
                .ended()
                .iter()
                .filter(|ended| ended.test == test)
                .count()
        };
        assert_eq!(tries("fixture tests::flaky"), 2);
    }

    /// A failed try is held while a later try may pass, and counted failed until one does
    #[test]
    fn a_failed_try_is_held_until_the_test_tries_again() {
        let mut tally = Tally::default();
        for line in [
            "    Starting 1 test across 1 binary",
            "  TRY 1 FAIL [   0.002s] (───) fixture tests::flaky",
            "  stdout ───",
            "    flaked",
            "        SLOW [>  60.000s] fixture tests::other",
        ] {
            tally.line(Stream::Err, line, 1);
        }
        assert_eq!(tally.binaries()[0].failed, 1);
        assert!(tally.failures().is_empty());
        tally.line(
            Stream::Err,
            "  TRY 2 PASS [   0.002s] (1/1) fixture tests::flaky",
            2,
        );
        let run = &tally.binaries()[0];
        assert_eq!((run.passed, run.failed), (1, 0));
        tally.end(FAILED, 3);
        assert!(tally.failures().is_empty());
    }

    /// The run's total is known once nextest starts, before any test ends, and only standard
    /// error is nextest's
    #[test]
    fn the_total_is_known_once_nextest_starts() {
        let mut tally = Tally::default();
        tally.line(Stream::Err, "   Compiling fixture v0.1.0 (/src/fixture)", 1);
        assert_eq!(tally.state(), RunState::Building);
        assert!(tally.binaries().is_empty());
        tally.line(
            Stream::Err,
            "    Starting 7 tests across 2 binaries (2 tests skipped)",
            5,
        );
        assert_eq!(tally.state(), RunState::Running);
        let run = &tally.binaries()[0];
        assert_eq!((run.total, run.done(), run.started_ms), (7, 0, Some(5)));
        assert_eq!(run.state, BinaryState::Running);
        // what a test printed uncaptured is the test's own
        tally.line(
            Stream::Out,
            "        PASS [   0.002s] fixture tests::adds",
            6,
        );
        assert_eq!(tally.binaries()[0].done(), 0);
    }

    /// A run fail-fast cancelled leaves the tests it never ran not run, and its failure's output
    /// ends where nextest says it is cancelling
    #[test]
    fn a_cancelled_run_leaves_its_other_tests_not_run() {
        let mut tally = Tally::default();
        read_pipe(&mut tally, CANCELLED);
        tally.end(FAILED, 100);
        let run = &tally.binaries()[0];
        assert_eq!((run.total, run.passed, run.failed), (6, 1, 1));
        assert_eq!((run.state, run.not_run()), (BinaryState::NotRun, 4));
        let failures = tally.failures();
        assert_eq!(failures.len(), 1);
        assert!(failures[0].output.ends_with("to display a backtrace"));
        assert!(!failures[0].output.contains("Cancelling"));
        assert_eq!(tally.state(), RunState::Failed);
    }

    /// A status line names its word, try, time and test, and no other line of nextest's reads as
    /// one
    #[test]
    fn status_lines_parse_and_nothing_else_does() {
        let pass = status("        PASS [   0.002s] (1/3) fixture tests::adds").unwrap();
        assert_eq!(
            (pass.word, pass.tried, pass.ms, pass.test),
            ("PASS", None, Some(2), "fixture tests::adds")
        );
        assert_eq!(pass.outcome(), Some(Outcome::Passed));
        let tried = status("  TRY 1 FAIL [   0.002s] (───) fixture tests::flaky").unwrap();
        assert_eq!((tried.word, tried.tried), ("FAIL", Some(1)));
        assert_eq!(tried.outcome(), Some(Outcome::Failed));
        // a signal and a timeout fail, while a slow or skipped test hasn't ended
        for word in ["SIGSEGV", "TIMEOUT", "LEAK-FAIL"] {
            let line = format!("{word:>12} [   1.000s] fixture tests::x");
            assert_eq!(
                status(&line).unwrap().outcome(),
                Some(Outcome::Failed),
                "{word}"
            );
        }
        let slow = status("        SLOW [>  60.000s] fixture tests::slow").unwrap();
        assert_eq!((slow.ms, slow.outcome()), (Some(60_000), None));
        let skip = status("        SKIP [         ] fixture tests::ignored").unwrap();
        assert_eq!((skip.ms, skip.outcome()), (None, None));
        // the progress display, the summary, nextest's start and libtest's lines aren't
        for line in [
            "     Running [ 00:00:00] ███▌ 6/7: 1 running, 5 passed, 1 failed, 2 skipped",
            "             [ 00:00:00] fixture::more more_slow",
            "     Summary [   0.503s] 7 tests run: 6 passed, 1 failed, 2 skipped",
            "    Starting 7 tests across 2 binaries (2 tests skipped)",
            "test tests::adds ... ok",
        ] {
            assert_eq!(status(line), None, "{line}");
        }
    }

    /// Rows split where a terminal wraps a padded row, join a row its text filled to the next,
    /// and read alike whatever chunks they come in
    #[test]
    fn rows_split_where_a_terminal_would() {
        let drawn: &[u8] = "\x1b[32;1mPASS\x1b[0m a    \
            0123456789wrapped   \
            ─█\x1b]8;;https://x\x1b\\link\x1b]8;;\x1b\\     \
            \x1b[2A\r\x1b[2Kbar\r\x1b[Kover\r\n\
            tab\there\n"
            .as_bytes();
        let expected = [
            "PASS a",
            "0123456789wrapped",
            "─█link",
            "over",
            "tab     here",
        ];
        // whole, then a byte at a time, which splits characters and escapes
        let mut rows = Rows::default();
        assert_eq!(rows.push(drawn, 10), expected);
        assert_eq!(rows.finish(), None);
        let mut rows = Rows::default();
        let mut lines = Vec::new();
        for byte in drawn {
            lines.extend(rows.push(std::slice::from_ref(byte), 10));
        }
        assert_eq!(lines, expected);
        // a width not known wraps nowhere
        let mut rows = Rows::default();
        assert_eq!(rows.push(b"0123456789abc", 0), Vec::<String>::new());
        assert_eq!(rows.finish().as_deref(), Some("0123456789abc"));
    }
}
