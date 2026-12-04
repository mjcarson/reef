//! The store suite's test run cases (C108), each generic over the backend so it runs against
//! shoal and the twin: a node's ended runs, a project's commands' last runs, and a node's tests'
//! last results, kept, let go of, and moved with their node

use reef_api::{Author, NOBODY, NodePut, Puts, RunState, TestOutcome, TestResult, TestRun};
use reef_model::{Diagnostic, PlanName};
use reef_service::store::{KEPT_NODE_RUNS, MoveProposal, MoveSet};

use super::{Fx, Reopen, node};

/// A run of the project's tests, on a node of a plan or on none
///
/// # Arguments
///
/// * `id` - Its id
/// * `on` - The plan and node its checkout is on, if one
/// * `started_at` - When it started
/// * `state` - Where it stands
fn run(id: &str, on: Option<(&str, &str)>, started_at: u64, state: RunState) -> TestRun {
    TestRun {
        id: id.to_string(),
        project: "reef".to_string(),
        plan: on.map(|(plan, _)| plan.to_string()),
        node: on.map(|(_, node)| node.to_string()),
        host: "box".to_string(),
        cwd: "/src/reef".into(),
        commit: None,
        command: ["cargo", "test", "--workspace"].map(String::from).to_vec(),
        started_at,
        seen_at: started_at + 10,
        elapsed_ms: 10,
        state,
        binaries: Vec::new(),
        failures: Vec::new(),
        started_by: Author::default(),
        eta: None,
    }
}

/// A test's result in the crate's unit tests
///
/// # Arguments
///
/// * `test` - The test's name
/// * `outcome` - How it ended
/// * `run` - The run that found it
fn result(test: &str, outcome: TestOutcome, run: &str) -> TestResult {
    TestResult {
        package: "reef".to_string(),
        target: "unittests src/lib.rs".to_string(),
        test: test.to_string(),
        outcome,
        run: run.to_string(),
        at: 1,
    }
}

/// A move's check that finds no problem
///
/// # Arguments
///
/// * `_proposal` - Both plans as they stand and as the move would leave them
async fn no_problems(_proposal: MoveProposal) -> anyhow::Result<Vec<Diagnostic>> {
    Ok(Vec::new())
}

/// A node keeps its latest runs that ended, newest first, a run kept again writing over itself,
/// and lets go of the oldest past what it keeps; each survives a restart
///
/// # Arguments
///
/// * `fx` - The store and its plan
pub async fn a_node_keeps_its_latest_ended_runs<B: Reopen>(fx: Fx<B>) -> anyhow::Result<()> {
    let node = fx.plan.node("A")?;
    // more runs than a node keeps, the first kept twice
    let on = Some(("central", "A"));
    fx.store
        .keep_node_run(&node, &run("r-0", on, 0, RunState::Failed))
        .await?;
    for n in 0..=KEPT_NODE_RUNS as u64 + 1 {
        fx.store
            .keep_node_run(&node, &run(&format!("r-{n}"), on, n, RunState::Passed))
            .await?;
    }
    // restarted, the newest it keeps read back, newest first
    let fx = fx.reopen().await?;
    let runs = fx.store.node_runs(&node).await?;
    assert_eq!(runs.len(), KEPT_NODE_RUNS);
    let newest = KEPT_NODE_RUNS as u64 + 1;
    assert_eq!(runs[0].id, format!("r-{newest}"));
    assert_eq!(runs[KEPT_NODE_RUNS - 1].id, "r-2");
    assert!(runs.iter().all(|run| run.state == RunState::Passed));
    // another node keeps none of them
    assert!(fx.store.node_runs(&fx.plan.node("B")?).await?.is_empty());
    Ok(())
}

/// A project keeps the last finished run of each command, a later one writing over it, until
/// the service lets go of the command
///
/// # Arguments
///
/// * `fx` - The store and its plan
pub async fn a_projects_commands_last_runs_are_kept_until_let_go<B: Reopen>(
    fx: Fx<B>,
) -> anyhow::Result<()> {
    // two runs of one command, and one of another
    fx.store
        .keep_command_run(&run("a-1", None, 1, RunState::Passed))
        .await?;
    fx.store
        .keep_command_run(&run("a-2", None, 2, RunState::Failed))
        .await?;
    let mut other = run("b-1", Some(("central", "A")), 3, RunState::Passed);
    other.command = ["cargo", "test", "-p", "b"].map(String::from).to_vec();
    fx.store.keep_command_run(&other).await?;
    // restarted, each command's last run read back
    let fx = fx.reopen().await?;
    let mut kept: Vec<String> = fx
        .store
        .command_runs("reef")
        .await?
        .into_iter()
        .map(|run| run.id)
        .collect();
    kept.sort();
    assert_eq!(kept, ["a-2", "b-1"]);
    // the command let go of is gone, the other kept
    fx.store
        .drop_command_runs("reef", std::slice::from_ref(&other.command))
        .await?;
    let kept: Vec<String> = fx
        .store
        .command_runs("reef")
        .await?
        .into_iter()
        .map(|run| run.id)
        .collect();
    assert_eq!(kept, ["a-2"]);
    Ok(())
}

/// A node keeps each test's last result, a later result writing over an earlier one, and reads
/// those of one last path segment alone
///
/// # Arguments
///
/// * `fx` - The store and its plan
pub async fn a_node_keeps_each_tests_last_result<B: Reopen>(fx: Fx<B>) -> anyhow::Result<()> {
    let node = fx.plan.node("A")?;
    // a test that failed and then passed, told in one batch and then another
    let first = vec![
        result("tests::flaky", TestOutcome::Failed, "r-1"),
        result("tests::flaky", TestOutcome::Passed, "r-1"),
        result("store::tests::flaky", TestOutcome::Failed, "r-1"),
        result("tests::other", TestOutcome::Ignored, "r-1"),
    ];
    fx.store.keep_test_results(&node, first).await?;
    let later = vec![result("tests::other", TestOutcome::Passed, "r-2")];
    fx.store.keep_test_results(&node, later).await?;
    // restarted, each test's last result read back
    let fx = fx.reopen().await?;
    let all = fx.store.test_results(&node, None).await?;
    let mut seen: Vec<(&str, TestOutcome, &str)> = all
        .iter()
        .map(|result| (result.test.as_str(), result.outcome, result.run.as_str()))
        .collect();
    seen.sort();
    assert_eq!(
        seen,
        [
            ("store::tests::flaky", TestOutcome::Failed, "r-1"),
            ("tests::flaky", TestOutcome::Passed, "r-1"),
            ("tests::other", TestOutcome::Passed, "r-2"),
        ]
    );
    // one segment's results alone, however their names begin
    let flaky = fx.store.test_results(&node, Some("flaky")).await?;
    let mut names: Vec<&str> = flaky.iter().map(|result| result.test.as_str()).collect();
    names.sort();
    assert_eq!(names, ["store::tests::flaky", "tests::flaky"]);
    assert!(fx.store.test_results(&node, Some("flak")).await?.is_empty());
    Ok(())
}

/// A node moved to another plan takes its test runs, naming its new plan, and its tests'
/// results, and leaves none behind
///
/// # Arguments
///
/// * `fx` - The store and its plan
pub async fn a_moved_node_takes_its_test_runs<B: Reopen>(fx: Fx<B>) -> anyhow::Result<()> {
    // `central`'s A, with a run and a result, and `side` beside it
    let side = PlanName::new("reef", "side")?;
    fx.store.add_plan(&side, &NOBODY).await?;
    let puts = Puts::new(vec![NodePut::new(node("A", 0), None)]);
    fx.store
        .batch_checked(&fx.plan, puts, &NOBODY, |_| async { Ok(Vec::new()) })
        .await?;
    let here = fx.plan.node("A")?;
    fx.store
        .keep_node_run(
            &here,
            &run("r-1", Some(("central", "A")), 1, RunState::Failed),
        )
        .await?;
    let results = vec![result("tests::fails", TestOutcome::Failed, "r-1")];
    fx.store.keep_test_results(&here, results).await?;
    // moved to `side`
    let ids = ["A".to_string()];
    let moved = fx
        .store
        .move_nodes(&fx.plan, &side, &ids, None, &NOBODY, no_problems)
        .await?;
    assert!(matches!(moved, MoveSet::Applied { .. }), "{moved:?}");
    // its run and result are under its new name, the run naming its new plan
    let there = side.node("A")?;
    let runs = fx.store.node_runs(&there).await?;
    let kept: Vec<(&str, Option<&str>)> = runs
        .iter()
        .map(|run| (run.id.as_str(), run.plan.as_deref()))
        .collect();
    assert_eq!(kept, [("r-1", Some("side"))]);
    let results = fx.store.test_results(&there, Some("fails")).await?;
    assert_eq!(results.len(), 1);
    // and none is left under its old one
    assert!(fx.store.node_runs(&here).await?.is_empty());
    assert!(fx.store.test_results(&here, None).await?.is_empty());
    Ok(())
}
