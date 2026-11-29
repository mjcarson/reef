//! Each test's result: how a test ended in a run, kept on the node the run's checkout was on,
//! and the tests a criterion's `test:` names, matched against them
//!
//! - **A run reports every test that ends,** passed, failed or ignored, as an [`EndedTest`]
//!   since its last report, so a criterion named after the run still finds its test's result.
//! - **A node keeps each test's last result** ([`TestResult`]), by its package, target and
//!   name, so a later run of a test overwrites what an earlier one found.
//! - **A criterion's `test:` is read forgivingly** ([`named_tests`]): each `<path>.rs::<test>`
//!   in it, split on `;` and `,`, a trailing `(…)` note left out, and anything else, such as a
//!   browser check or free text, skipped.
//! - **A named test matches by its file** ([`NamedTest::matches`]): a `src/` file's module and
//!   test path exactly, a file directly in `tests/` by its target and test path, and a deeper
//!   `tests/` file, which a suite expands into modules of its own, by the test path's end.

use crate::test_run::Binary;
use serde::{Deserialize, Serialize};

/// The package `reef test --nextest` names its one binary, which runs every binary's tests
pub const NEXTEST_PACKAGE: &str = "nextest";

/// How a test ended
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum TestOutcome {
    /// It passed
    Passed,
    /// It failed
    Failed,
    /// It was ignored
    Ignored,
}

impl TestOutcome {
    /// The outcome as one lowercase word, as a class names it
    pub fn as_str(&self) -> &'static str {
        match self {
            TestOutcome::Passed => "passed",
            TestOutcome::Failed => "failed",
            TestOutcome::Ignored => "ignored",
        }
    }
}

/// A test that ended since a run's last report
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EndedTest {
    /// The binary it is in, by its place in the run's binaries
    pub binary: usize,
    /// The test's name, as libtest names it, or `<binary-id> <name>` as nextest does
    pub test: String,
    /// How it ended
    pub outcome: TestOutcome,
}

/// A test's last result on a node: which test, how it ended, and the run that found it
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TestResult {
    /// The package it tests, as cargo names it
    pub package: String,
    /// What runs it: cargo's target, such as `unittests src/lib.rs` or `tests/scan.rs`, or
    /// nextest's binary name after its package, such as `scan`, empty for a library's
    pub target: String,
    /// The test's name within its binary, such as `store::tests::a_key_reads_back`
    pub test: String,
    /// How it ended
    pub outcome: TestOutcome,
    /// The run that found it
    pub run: String,
    /// When that run told it, in milliseconds since the epoch
    pub at: u64,
}

impl TestResult {
    /// A test's result as a node keeps it, its package and target taken from its binary, or for
    /// nextest's one binary from the binary id its name starts with
    ///
    /// # Arguments
    ///
    /// * `binary` - The binary the run says it is in
    /// * `ended` - How it ended
    /// * `run` - The run's id
    /// * `at` - When the run told it, in milliseconds since the epoch
    ///
    /// # Examples
    ///
    /// ```
    /// use reef_api::test_result::{EndedTest, TestOutcome, TestResult};
    /// use reef_api::{Binary, BinaryState};
    ///
    /// let binary = Binary {
    ///     package: "nextest".to_string(),
    ///     target: "all binaries".to_string(),
    ///     total: 1,
    ///     guessed: false,
    ///     passed: 1,
    ///     failed: 0,
    ///     ignored: 0,
    ///     state: BinaryState::Done,
    ///     started_ms: None,
    ///     ended_ms: None,
    /// };
    /// let ended = EndedTest {
    ///     binary: 0,
    ///     test: "reef-service::api memory::a_case".to_string(),
    ///     outcome: TestOutcome::Passed,
    /// };
    /// let result = TestResult::new(&binary, &ended, "r-1", 7);
    /// assert_eq!(result.package, "reef-service");
    /// assert_eq!(result.target, "api");
    /// assert_eq!(result.test, "memory::a_case");
    /// ```
    pub fn new(binary: &Binary, ended: &EndedTest, run: &str, at: u64) -> TestResult {
        // nextest names each test after the binary it runs in, which says its package
        let (package, target, test) = match (binary.package.as_str(), ended.test.split_once(' ')) {
            (NEXTEST_PACKAGE, Some((id, test))) => {
                let (package, target) = id.split_once("::").unwrap_or((id, ""));
                (package.to_string(), target.to_string(), test.to_string())
            }
            _ => (
                binary.package.clone(),
                binary.target.clone(),
                ended.test.clone(),
            ),
        };
        TestResult {
            package,
            target,
            test,
            outcome: ended.outcome,
            run: run.to_string(),
            at,
        }
    }

    /// The last segment of the test's name, which a named test's own last segment must equal
    pub fn leaf(&self) -> &str {
        leaf(&self.test)
    }
}

/// The last `::` segment of a test's path
///
/// # Arguments
///
/// * `path` - The test's path, such as `tests::a_key_reads_back`
fn leaf(path: &str) -> &str {
    path.rsplit("::").next().unwrap_or(path)
}

/// Whether two package names are the same, a dash and an underscore alike
///
/// # Arguments
///
/// * `a` - One name
/// * `b` - The other
fn same_package(a: &str, b: &str) -> bool {
    a.len() == b.len()
        && a.chars()
            .zip(b.chars())
            .all(|(a, b)| a == b || (matches!(a, '-' | '_') && matches!(b, '-' | '_')))
}

/// Where a named test's file sits in its package
#[derive(Debug, Clone, PartialEq, Eq)]
enum Place {
    /// Under `src/`, in the module its path names, empty for a crate's root
    Source(String),
    /// Directly in `tests/`, as the integration test of its file's stem
    Test(String),
    /// Deeper in `tests/`, such as a suite's cases that each test binary expands as its own
    Shared,
}

/// One test a criterion names: its file, and the test's path within it
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NamedTest {
    /// The test's file, as the criterion gives it, such as `crates/reef/src/task.rs`
    pub file: String,
    /// The test's path within the file, such as `tests::a_nodes_steps`
    pub path: String,
}

impl NamedTest {
    /// The last segment of the test's path, which a result's name ends with
    pub fn leaf(&self) -> &str {
        leaf(&self.path)
    }

    /// The package the file's path names: the directory before its `src/` or `tests/`, if any
    fn package(&self) -> Option<&str> {
        // the first `src` or `tests` directory, and the one before it
        let parts: Vec<&str> = self.file.split('/').collect();
        let at = parts
            .iter()
            .position(|part| matches!(*part, "src" | "tests"))?;
        at.checked_sub(1).map(|before| parts[before])
    }

    /// Where the file sits in its package, if under its `src/` or `tests/`
    fn place(&self) -> Option<Place> {
        // the parts after the first `src` or `tests` directory, the file's extension left out
        let file = self.file.strip_suffix(".rs")?;
        let parts: Vec<&str> = file.split('/').collect();
        let at = parts
            .iter()
            .position(|part| matches!(*part, "src" | "tests"))?;
        let rest = &parts[at + 1..];
        match parts[at] {
            "tests" => match rest {
                [stem] => Some(Place::Test(stem.to_string())),
                _ => Some(Place::Shared),
            },
            _ => {
                // a binary's own root, and a root or a `mod.rs`, name no module of their own
                let rest = match rest {
                    ["bin", _, rest @ ..] => rest,
                    rest => rest,
                };
                let module: Vec<&str> = match rest {
                    ["lib" | "main"] => Vec::new(),
                    [dirs @ .., "mod"] => dirs.to_vec(),
                    rest => rest.to_vec(),
                };
                Some(Place::Source(module.join("::")))
            }
        }
    }

    /// Whether a result is of this test
    ///
    /// # Arguments
    ///
    /// * `result` - The result
    ///
    /// # Examples
    ///
    /// ```
    /// use reef_api::test_result::{TestOutcome, TestResult, named_tests};
    ///
    /// let result = |package: &str, target: &str, test: &str| TestResult {
    ///     package: package.to_string(),
    ///     target: target.to_string(),
    ///     test: test.to_string(),
    ///     outcome: TestOutcome::Passed,
    ///     run: "r-1".to_string(),
    ///     at: 0,
    /// };
    /// let named = &named_tests("crates/reef-api/src/test_run.rs::tests::a_silent_run_is_gone")[0];
    /// let unit = result("reef-api", "unittests src/lib.rs", "test_run::tests::a_silent_run_is_gone");
    /// assert!(named.matches(&unit));
    /// assert!(!named.matches(&result("reef", "unittests src/lib.rs", "test_run::tests::a_silent_run_is_gone")));
    /// ```
    pub fn matches(&self, result: &TestResult) -> bool {
        // a package the path names is the result's
        if let Some(package) = self.package()
            && !same_package(package, &result.package)
        {
            return false;
        }
        match self.place() {
            // a source file's tests are in its module
            Some(Place::Source(module)) if module.is_empty() => result.test == self.path,
            Some(Place::Source(module)) => {
                result
                    .test
                    .strip_prefix(module.as_str())
                    .and_then(|rest| rest.strip_prefix("::"))
                    == Some(self.path.as_str())
            }
            // an integration test is its own binary
            Some(Place::Test(stem)) => {
                let cargo = format!("tests/{stem}.rs");
                (result.target == cargo || result.target == stem) && result.test == self.path
            }
            // a shared file's tests are in whatever module includes them
            Some(Place::Shared) | None => {
                result.test == self.path
                    || result
                        .test
                        .strip_suffix(self.path.as_str())
                        .is_some_and(|before| before.ends_with("::"))
            }
        }
    }
}

/// The tests a criterion's `test:` names: each `<path>.rs::<test>` in it, split on `;` and `,`,
/// a trailing note in parentheses left out, and anything else skipped
///
/// # Arguments
///
/// * `value` - The criterion's `test:`
///
/// # Examples
///
/// ```
/// use reef_api::test_result::named_tests;
///
/// let named = named_tests(
///     "crates/reef/src/cli.rs::tests::plan_ls; central/reef-app/check.py::c105_x, \
///      tests/scan.rs::dropped_client (run with -- --include-ignored)",
/// );
/// assert_eq!(named.len(), 2);
/// assert_eq!(named[0].file, "crates/reef/src/cli.rs");
/// assert_eq!(named[0].path, "tests::plan_ls");
/// assert_eq!(named[1].path, "dropped_client");
/// ```
pub fn named_tests(value: &str) -> Vec<NamedTest> {
    value
        .split([';', ','])
        .filter_map(|part| {
            // a note after the test, and the words around it, left out
            let part = part.split('(').next().unwrap_or(part).trim();
            let part = part.split_whitespace().next()?.trim_matches('`');
            let (file, path) = part.split_once("::")?;
            let path = path.trim_end_matches(['.', ':']);
            let named = file.ends_with(".rs")
                && !path.is_empty()
                && path
                    .split("::")
                    .all(|segment| !segment.is_empty() && segment.chars().all(is_ident));
            named.then(|| NamedTest {
                file: file.to_string(),
                path: path.to_string(),
            })
        })
        .collect()
}

/// Whether a character can be in a Rust identifier, as a test's path segments are
///
/// # Arguments
///
/// * `c` - The character
fn is_ident(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// How a criterion's tests last ended, taken together: failed if any did, else passed if any
/// did, else ignored, and nothing with no result
///
/// # Arguments
///
/// * `results` - The last result of each test it names that ran
pub fn summed(results: &[TestResult]) -> Option<TestOutcome> {
    // the worst outcome stands for them all, an ignored test the least telling
    let outcomes = || results.iter().map(|result| result.outcome);
    if outcomes().any(|outcome| outcome == TestOutcome::Failed) {
        return Some(TestOutcome::Failed);
    }
    if outcomes().any(|outcome| outcome == TestOutcome::Passed) {
        return Some(TestOutcome::Passed);
    }
    outcomes().next()
}

#[cfg(test)]
mod tests {
    use super::{NamedTest, TestOutcome, TestResult, named_tests, summed};

    /// A result of a test, passed, in run `r-1`
    ///
    /// # Arguments
    ///
    /// * `package` - Its package
    /// * `target` - Its target
    /// * `test` - Its name
    fn result(package: &str, target: &str, test: &str) -> TestResult {
        TestResult {
            package: package.to_string(),
            target: target.to_string(),
            test: test.to_string(),
            outcome: TestOutcome::Passed,
            run: "r-1".to_string(),
            at: 0,
        }
    }

    /// The one test a criterion's `test:` names
    ///
    /// # Arguments
    ///
    /// * `value` - The criterion's `test:`
    fn one(value: &str) -> NamedTest {
        let mut named = named_tests(value);
        assert_eq!(named.len(), 1, "{value}");
        named.remove(0)
    }

    /// The plan's own criteria parse: lists, notes, browser checks and free text
    #[test]
    fn a_criterions_tests_are_read_from_what_it_says() {
        // a list split on semicolons, each test kept
        let named = named_tests(
            "crates/reef/src/cli.rs::tests::plan_ls_long_sums_up_each_plan; \
             central/reef-service/tests/cli.rs::project_add_and_plan_new_show_in_plan_ls",
        );
        let paths: Vec<&str> = named.iter().map(|named| named.path.as_str()).collect();
        assert_eq!(
            paths,
            [
                "tests::plan_ls_long_sums_up_each_plan",
                "project_add_and_plan_new_show_in_plan_ls"
            ]
        );
        // a note in parentheses, and the words after a test, left out
        let note = one(
            "central/reef-service/tests/test_runs.rs::nextest_runs_report_their_total_and_failures \
             (ignored without cargo-nextest; run with -- --include-ignored)",
        );
        assert_eq!(note.path, "nextest_runs_report_their_total_and_failures");
        let live = one(
            "crates/reef/src/task.rs::tests::a_nodes_steps_ask_for_a_reply_only_when_a_thread_wants_one; \
             live: in a scratch crate set up by `reef claude install`, headless Sonnet",
        );
        assert_eq!(live.file, "crates/reef/src/task.rs");
        // a browser check, a file alone and free text name no Rust test
        for value in [
            "central/reef-app/check.py::c105_the_tests_tab_follows_its_run",
            "central/reef-service/tests/store.rs",
            "mdbook build docs, and a summary-against-files comparison",
        ] {
            assert!(named_tests(value).is_empty(), "{value}");
        }
    }

    /// A source file's test is in its module, a `mod.rs` and a crate's root naming none
    #[test]
    fn a_source_files_test_is_in_its_module() {
        let unit = |test: &str| result("reef", "unittests src/lib.rs", test);
        // a module's own file
        let named = one("crates/reef/src/test_run/libtest.rs::tests::coloured_output");
        assert!(named.matches(&unit("test_run::libtest::tests::coloured_output")));
        assert!(!named.matches(&unit("test_run::nextest::tests::coloured_output")));
        assert!(!named.matches(&unit("tests::coloured_output")));
        // a module's `mod.rs`
        let named = one("crates/reef/src/test_run/mod.rs::tests::args_split");
        assert!(named.matches(&unit("test_run::tests::args_split")));
        // a crate's root, and a binary's
        let named = one("crates/reef/src/lib.rs::tests::root");
        assert!(named.matches(&unit("tests::root")));
        let named = one("crates/reef/src/bin/tool.rs::tests::root");
        assert!(named.matches(&result("reef", "unittests src/bin/tool.rs", "tests::root")));
        // another package's test of the same name isn't this one
        let named = one("crates/reef-api/src/test_run.rs::tests::a_silent_run_is_gone");
        assert!(named.matches(&result(
            "reef-api",
            "unittests src/lib.rs",
            "test_run::tests::a_silent_run_is_gone"
        )));
        assert!(!named.matches(&unit("test_run::tests::a_silent_run_is_gone")));
        // a path with no package, as the book's own example gives one
        let named = one("src/schema.rs::tests::fingerprint_is_pinned");
        assert!(named.matches(&result(
            "reef-service",
            "unittests src/lib.rs",
            "schema::tests::fingerprint_is_pinned"
        )));
    }

    /// An integration test is its own binary, by cargo's target or nextest's binary name
    #[test]
    fn an_integration_test_is_its_own_binary() {
        let named = one("crates/reef/tests/claude.rs::install_keeps_what_was_there");
        assert!(named.matches(&result(
            "reef",
            "tests/claude.rs",
            "install_keeps_what_was_there"
        )));
        assert!(named.matches(&result("reef", "claude", "install_keeps_what_was_there")));
        // the same name in another binary is another test
        assert!(!named.matches(&result(
            "reef",
            "tests/git.rs",
            "install_keeps_what_was_there"
        )));
        assert!(!named.matches(&result(
            "reef",
            "tests/claude.rs",
            "inner::install_keeps_what_was_there"
        )));
    }

    /// A suite's shared case runs in each module that expands it
    #[test]
    fn a_shared_case_runs_in_each_module_that_expands_it() {
        let named = one(
            "central/reef-service/tests/common/test_run_cases.rs::test_run_routes_answer_with_their_status",
        );
        for test in [
            "memory::test_run_routes_answer_with_their_status",
            "shoal::test_run_routes_answer_with_their_status",
        ] {
            assert!(
                named.matches(&result("reef-service", "tests/api.rs", test)),
                "{test}"
            );
        }
        // a name that only ends with the case's isn't it
        assert!(!named.matches(&result(
            "reef-service",
            "tests/api.rs",
            "memory::not_test_run_routes_answer_with_their_status"
        )));
        assert!(!named.matches(&result(
            "reef",
            "tests/api.rs",
            "memory::test_run_routes_answer_with_their_status"
        )));
    }

    /// A criterion's tests together: any failure stands, else any pass, else ignored
    #[test]
    fn a_criterions_tests_are_summed_by_their_worst() {
        let with = |outcomes: &[TestOutcome]| {
            let results: Vec<TestResult> = outcomes
                .iter()
                .map(|outcome| TestResult {
                    outcome: *outcome,
                    ..result("reef", "tests/a.rs", "a")
                })
                .collect();
            summed(&results)
        };
        assert_eq!(with(&[]), None);
        assert_eq!(with(&[TestOutcome::Ignored]), Some(TestOutcome::Ignored));
        assert_eq!(
            with(&[TestOutcome::Ignored, TestOutcome::Passed]),
            Some(TestOutcome::Passed)
        );
        assert_eq!(
            with(&[TestOutcome::Passed, TestOutcome::Failed]),
            Some(TestOutcome::Failed)
        );
    }
}
