//! A test run draws as the Tests tab and the sessions panel show it: how far it has got and when
//! it should end, each binary, and each failure with its output, and a criterion's tests as
//! their last results say they ended
//!
//! The `RunView`, `TestRunRow` and `CriterionTest` components are rendered natively and parsed,
//! so each check is of elements, classes and text, not of how the renderer escapes or closes its
//! tags.

use dioxus::prelude::*;
use reef_api::{
    Author, Binary, BinaryState, Eta, FailedTest, RunState, TestOutcome, TestResult, TestRun,
};
use reef_app::side::tests::{RunView, node_runs};
use reef_app::test_runs::{CriterionTest, TestRunRow};

/// One binary of a run
///
/// # Arguments
///
/// * `package` - The package it tests
/// * `target` - cargo's target for it
/// * `total` - How many tests it holds
/// * `ended` - How many passed and failed
/// * `state` - Where it stands
/// * `times` - When it started and ended, in milliseconds since the run started
fn binary(
    package: &str,
    target: &str,
    total: u64,
    ended: [u64; 2],
    state: BinaryState,
    times: (Option<u64>, Option<u64>),
) -> Binary {
    Binary {
        package: package.to_string(),
        target: target.to_string(),
        total,
        guessed: false,
        passed: ended[0],
        failed: ended[1],
        ignored: 0,
        state,
        started_ms: times.0,
        ended_ms: times.1,
    }
}

/// A run halfway: a crate's unit tests done with one failure, an integration test running, and
/// doc tests waiting, their total only guessed, a minute and a half in with two minutes left
fn halfway() -> TestRun {
    let mut docs = binary(
        "reef",
        "Doc-tests reef",
        5,
        [0, 0],
        BinaryState::Waiting,
        (None, None),
    );
    docs.guessed = true;
    TestRun {
        id: "r7-box".to_string(),
        project: "reef".to_string(),
        plan: Some("central".to_string()),
        node: Some("C105".to_string()),
        host: "box".to_string(),
        cwd: "/src/reef".into(),
        commit: None,
        command: ["cargo", "test", "--workspace"].map(String::from).to_vec(),
        started_at: 0,
        seen_at: 0,
        elapsed_ms: 90_000,
        state: RunState::Running,
        binaries: vec![
            binary(
                "reef-api",
                "unittests src/lib.rs",
                4,
                [3, 1],
                BinaryState::Done,
                (Some(0), Some(2_500)),
            ),
            binary(
                "reef",
                "tests/cli.rs",
                6,
                [2, 0],
                BinaryState::Running,
                (Some(3_000), None),
            ),
            docs,
        ],
        failures: vec![FailedTest {
            binary: 0,
            test: "test_run::tests::a_silent_run_is_gone".to_string(),
            output:
                "thread 'a_silent_run_is_gone' panicked at src/test_run.rs:9:5:\nassertion failed"
                    .to_string(),
        }],
        started_by: Author {
            user: Some("ada".to_string()),
            ..Author::default()
        },
        eta: Some(Eta {
            ends_ms: 210_000,
            rough: false,
        }),
    }
}

/// The text an element holds, its children's included
///
/// # Arguments
///
/// * `node` - The element
fn text(node: roxmltree::Node) -> String {
    node.descendants()
        .filter(|n| n.is_text())
        .filter_map(|n| n.text())
        .collect()
}

/// Rendered markup with each boolean attribute's value quoted, as an XML parser needs, since the
/// renderer writes a `details`' `open=true` bare, as a browser takes it
///
/// # Arguments
///
/// * `html` - The markup
fn quoted(html: String) -> String {
    html.replace(" open=true", " open=\"true\"")
}

/// The first element with a class, anywhere under a node
///
/// # Arguments
///
/// * `node` - Where to look
/// * `class` - One of its classes
fn by_class<'a, 'input>(
    node: roxmltree::Node<'a, 'input>,
    class: &str,
) -> Option<roxmltree::Node<'a, 'input>> {
    node.descendants().find(|n| {
        n.attribute("class")
            .is_some_and(|classes| classes.split_whitespace().any(|c| c == class))
    })
}

/// A running run shows its state and command, how many are done and left, when it should end,
/// a row for each binary, and each failure with the binary it ran in and its output
#[test]
fn a_runs_view_shows_counts_eta_binaries_and_failures() {
    // the view of a run read whole, rendered and parsed
    let html = quoted(dioxus_ssr::render_element(rsx! {
        RunView { run: halfway(), outputs: true }
    }));
    let doc = roxmltree::Document::parse(&html).unwrap_or_else(|e| panic!("{e}: {html}"));
    let root = doc.root_element();
    assert_eq!(root.attribute("class"), Some("reef-app-run"));
    assert_eq!(root.attribute("data-run"), Some("r7-box"));
    // where it stands, what runs and who started it
    let state = by_class(root, "reef-app-run-state").expect("a state");
    assert_eq!(
        state.attribute("class"),
        Some("reef-app-run-state s-running")
    );
    assert_eq!(text(state), "running");
    let where_ = text(by_class(root, "reef-app-run-where").expect("a place"));
    assert_eq!(where_, "on box in /src/reef, started by ada");
    assert_eq!(
        text(by_class(root, "reef-app-run-command").expect("a command")),
        "cargo test --workspace"
    );
    // how far it has got, the doc tests' total only a guess, and when it should end
    assert_eq!(
        text(by_class(root, "reef-app-run-counts").expect("counts")),
        "6 of about 15 done, 9 left, 1 failed"
    );
    assert_eq!(
        text(by_class(root, "reef-app-run-timing").expect("timing")),
        "1 min 30 s so far, ends in about 2 min"
    );
    let bar = by_class(root, "reef-app-run-bar").expect("a bar");
    assert_eq!(bar.attribute("aria-valuenow"), Some("6"));
    assert_eq!(bar.attribute("aria-valuemax"), Some("15"));
    // a row for each binary, the failed one marked, the running one timed so far
    let rows: Vec<roxmltree::Node> = root
        .descendants()
        .filter(|n| n.has_tag_name("tr") && n.attribute("data-binary").is_some())
        .collect();
    assert_eq!(rows.len(), 3, "{html}");
    let cells = |row: roxmltree::Node| -> Vec<String> {
        row.children()
            .filter(|n| n.has_tag_name("td"))
            .map(text)
            .collect()
    };
    assert_eq!(rows[0].attribute("class"), Some("s-done failing"));
    assert_eq!(
        cells(rows[0]),
        [
            "reef-api unittests src/lib.rs",
            "done",
            "4 of 4, 1 failed",
            "2.5 s"
        ]
    );
    assert_eq!(rows[1].attribute("class"), Some("s-running"));
    assert_eq!(
        cells(rows[1]),
        [
            "reef tests/cli.rs",
            "running",
            "2 of 6",
            "1 min 27 s so far"
        ]
    );
    assert_eq!(
        cells(rows[2]),
        ["reef Doc-tests reef", "waiting", "0 of ~5", ""]
    );
    // and its failure, open, with the binary it ran in and what it printed
    let failure = by_class(root, "reef-app-run-failure").expect("a failure");
    assert_eq!(failure.attribute("open"), Some("true"));
    let summary = text(
        failure
            .children()
            .find(|n| n.has_tag_name("summary"))
            .expect("a summary"),
    );
    assert_eq!(
        summary,
        "test_run::tests::a_silent_run_is_gone in reef-api unittests src/lib.rs"
    );
    let output = text(by_class(failure, "reef-app-run-output").expect("its output"));
    assert!(
        output.contains("panicked at src/test_run.rs:9:5"),
        "{output}"
    );
    // a run only listed says its output is still to read
    let html = dioxus_ssr::render_element(rsx! {
        RunView { run: halfway(), outputs: false }
    });
    assert!(html.contains("Reading its output…"), "{html}");
    assert!(!html.contains("reef-app-run-output"), "{html}");
}

/// A run that ended says how long it took and has no estimate, and one that failed more than it
/// keeps says how many more
#[test]
fn an_ended_run_says_how_long_it_took() {
    // every binary done, three tests failed and one kept
    let mut run = halfway();
    run.state = RunState::Failed;
    run.elapsed_ms = 185_000;
    run.eta = None;
    for binary in &mut run.binaries {
        binary.state = BinaryState::Done;
        binary.passed = binary.total - binary.failed;
        binary.guessed = false;
    }
    run.binaries[1].failed = 2;
    run.binaries[1].passed = 4;
    let html = quoted(dioxus_ssr::render_element(rsx! {
        RunView { run, outputs: true }
    }));
    let doc = roxmltree::Document::parse(&html).unwrap_or_else(|e| panic!("{e}: {html}"));
    let root = doc.root_element();
    assert_eq!(
        text(by_class(root, "reef-app-run-state").expect("a state")),
        "failed"
    );
    assert_eq!(
        text(by_class(root, "reef-app-run-counts").expect("counts")),
        "15 of 15 done, 3 failed"
    );
    assert_eq!(
        text(by_class(root, "reef-app-run-timing").expect("timing")),
        "Took 3 min 5 s"
    );
    assert!(
        text(root).contains("2 more failed. A run keeps its first 200 failures."),
        "{html}"
    );
}

/// A run on no node draws as a row of the sessions panel, to read: its host, checkout and state,
/// its command, how far it has got and when it should end, and who started it
#[test]
fn a_run_on_no_node_draws_as_a_row() {
    // a run on no node, as the panel lists it
    let mut run = halfway();
    run.plan = None;
    run.node = None;
    run.failures[0].output.clear();
    let html = dioxus_ssr::render_element(rsx! {
        TestRunRow { run }
    });
    let doc = roxmltree::Document::parse(&html).unwrap_or_else(|e| panic!("{e}: {html}"));
    let root = doc.root_element();
    assert_eq!(root.tag_name().name(), "li");
    assert_eq!(root.attribute("class"), Some("reef-app-test-run"));
    assert_eq!(root.attribute("data-run"), Some("r7-box"));
    // where it runs and stands, what runs, how far and who started it
    let said = text(root);
    for part in [
        "box",
        "reef",
        "running",
        "cargo test --workspace",
        "6 of about 15 done, 9 left, 1 failed · ends in about 2 min",
        "Started by ada",
    ] {
        assert!(said.contains(part), "{part} in {said}");
    }
    assert_eq!(
        by_class(root, "reef-app-runner-where").and_then(|n| n.attribute("title")),
        Some("/src/reef")
    );
    // and nothing that acts on it
    assert!(
        !root.descendants().any(|n| n.has_tag_name("button")),
        "{html}"
    );
}

/// A test's result on a node, in the crate's unit tests
///
/// # Arguments
///
/// * `test` - The test's name
/// * `outcome` - How it ended
/// * `run` - The run that found it
/// * `at` - When that run told it
fn result(test: &str, outcome: TestOutcome, run: &str, at: u64) -> TestResult {
    TestResult {
        package: "reef".to_string(),
        target: "tests/api.rs".to_string(),
        test: test.to_string(),
        outcome,
        run: run.to_string(),
        at,
    }
}

/// A criterion's tests' chip that opens its run, as the Details tab's does, its handler made
/// inside the runtime that draws it
///
/// # Arguments
///
/// * `results` - The last result of each test it names that ran
#[component]
fn Picking(results: Vec<TestResult>) -> Element {
    rsx! {
        CriterionTest { results, on_run: move |_| {} }
    }
}

/// A criterion whose tests ran says how they last ended, the worst standing for them all, how
/// many ran and when, and opens the run that decided it; one whose tests never ran says nothing
#[test]
fn a_criterions_tests_say_how_they_last_ended() {
    // two of a suite's tests, one failing in the later run
    let results = vec![
        result(
            "memory::a_case",
            TestOutcome::Passed,
            "r-2",
            1_764_400_000_000,
        ),
        result(
            "shoal::a_case",
            TestOutcome::Failed,
            "r-1",
            1_764_390_000_000,
        ),
    ];
    let html = dioxus_ssr::render_element(rsx! {
        Picking { results }
    });
    let doc = roxmltree::Document::parse(&html).expect("the chip is well-formed");
    let chip = doc.root_element();
    assert_eq!(chip.tag_name().name(), "button");
    assert_eq!(chip.attribute("class"), Some("reef-acc-test t-failed"));
    assert_eq!(chip.attribute("data-run"), Some("r-1"));
    assert_eq!(
        text(chip),
        "✗ last run failed · 2 tests · 2025-11-29 07:06 UTC"
    );
    let title = chip.attribute("title").unwrap_or_default();
    assert!(
        title.contains("reef tests/api.rs shoal::a_case: failed in run r-1"),
        "{title}"
    );
    // a pass alone, with nothing to open, is text
    let results = vec![result("tests::a", TestOutcome::Passed, "r-3", 0)];
    let html = dioxus_ssr::render_element(rsx! {
        CriterionTest { results }
    });
    let doc = roxmltree::Document::parse(&html).expect("the chip is well-formed");
    let chip = doc.root_element();
    assert_eq!(chip.tag_name().name(), "div");
    assert_eq!(chip.attribute("class"), Some("reef-acc-test t-passed"));
    assert_eq!(text(chip), "✓ last run passed · 1970-01-01 00:00 UTC");
    // and none says nothing
    let html = dioxus_ssr::render_element(rsx! {
        CriterionTest { results: Vec::new() }
    });
    assert!(html.is_empty(), "{html}");
}

/// The Tests tab lists a node's runs newest first, a run the page holds standing over what the
/// store kept of it, and one only the store kept says its output isn't kept
#[test]
fn a_nodes_kept_runs_list_with_those_held() {
    // a run held as it now stands, the store's older copy of it, and one only the store kept
    let mut held = halfway();
    held.id = "r-2".to_string();
    held.started_at = 20;
    let mut old_copy = held.clone();
    old_copy.elapsed_ms = 1;
    let mut kept = halfway();
    kept.id = "r-1".to_string();
    kept.started_at = 10;
    kept.state = RunState::Failed;
    let runs = node_runs(vec![held.clone()], vec![old_copy, kept.clone()]);
    let ids: Vec<(&str, u64)> = runs
        .iter()
        .map(|run| (run.id.as_str(), run.elapsed_ms))
        .collect();
    assert_eq!(ids, [("r-2", held.elapsed_ms), ("r-1", kept.elapsed_ms)]);
    // the store's run, its failure named but its output not kept
    let mut listed = kept.listed();
    listed.state = RunState::Failed;
    let html = quoted(dioxus_ssr::render_element(rsx! {
        RunView { run: listed, outputs: false, stored: true }
    }));
    let doc = roxmltree::Document::parse(&html).expect("the view is well-formed");
    let note = by_class(doc.root(), "reef-app-run-stored").map(text);
    assert_eq!(
        note.as_deref(),
        Some("Its output isn't kept once the service lets go of the run.")
    );
}
