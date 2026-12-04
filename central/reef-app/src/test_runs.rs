//! Test runs on a plan's page: a project's runs read once and shared, each node's box drawing
//! its run's progress, and the runs on no node listed with the project's sessions
//!
//! - **Followed on the project's stream.** Each open and report of any of the project's runs
//!   bumps [`ProjectChanges::runs`], which reads the project's runs again, each failure's output
//!   left out. The Tests tab reads the one run it shows whole, again only when that run changes.
//! - **A silent run reads as gone once read again.** The service tells no change when a run's
//!   client stops reporting, so while a live run is held the runs are read again a little after
//!   the service would call it gone.
//! - **A box shows only a live run.** The newest run building or running on each node of the
//!   plan is drawn as a thin bar inside its box, which leaves its size, and the layout, as they
//!   were.
//! - **A run's end is read again once.** The Timeline, the Tests tab's kept runs and the
//!   criteria's results read what the store kept again when a run on their node ends
//!   ([`TestRuns::ended_on`]), not on each report.
//!
//! [`ProjectChanges::runs`]: crate::live::ProjectChanges::runs

use crate::calls;
use crate::canvas::dom;
use crate::side::when;
use dioxus::prelude::*;
use reef_api::test_run::RUN_GONE_AFTER_MS;
use reef_api::{RunState, TestOutcome, TestResult, TestRun, summed};
use std::cell::Cell;
use std::collections::HashMap;
use std::rc::Rc;

/// How long after reading runs that hold a live one to read them again, a little after the
/// service would call a run whose client went silent gone
const GONE_CHECK_MS: i32 = RUN_GONE_AFTER_MS as i32 + 5_000;

/// A project's test runs as the plan's page reads them, shared through context with the canvas,
/// the sidebar and the sessions panel
#[derive(Clone, Copy)]
pub struct TestRuns {
    /// The project's runs as last read, newest first, each failure's output left out
    pub listing: Resource<Result<Vec<TestRun>, ServerFnError>>,
    /// How many changes to them have come, the stream's first opening among them
    pub changes: ReadSignal<u64>,
    /// The plan the page shows, whose nodes' runs its boxes draw
    pub plan: ReadSignal<String>,
    /// The run the Tests tab shows, picked there, on the Timeline or by a criterion's result,
    /// else its node's newest
    pub picked: Signal<Option<String>>,
}

impl TestRuns {
    /// The runs held, newest first, none before the first read lands or if it failed
    pub fn held(&self) -> Vec<TestRun> {
        match &*self.listing.read() {
            Some(Ok(runs)) => runs.clone(),
            _ => Vec::new(),
        }
    }

    /// The runs on one of the plan's nodes, newest first
    ///
    /// # Arguments
    ///
    /// * `id` - The node's id
    pub fn on_node(&self, id: &str) -> Vec<TestRun> {
        // a node's id names it within its plan only
        let plan = self.plan.read().clone();
        self.held()
            .into_iter()
            .filter(|run| run.plan.as_deref() == Some(plan.as_str()))
            .filter(|run| run.node.as_deref() == Some(id))
            .collect()
    }

    /// The ids of the runs on one of the plan's nodes that ended, newest first, which changes
    /// only when another ends, so what a run's end changes is read again then alone
    ///
    /// # Arguments
    ///
    /// * `id` - The node's id
    pub fn ended_on(&self, id: &str) -> Vec<String> {
        self.on_node(id)
            .into_iter()
            .filter(|run| run.state.ended())
            .map(|run| run.id)
            .collect()
    }

    /// Picks a run for the Tests tab to show
    ///
    /// # Arguments
    ///
    /// * `run` - The run's id
    pub fn pick(&self, run: String) {
        let mut picked = self.picked;
        picked.set(Some(run));
    }

    /// The project's runs on no node, newest first, whatever plan they name
    pub fn on_no_node(&self) -> Vec<TestRun> {
        self.held()
            .into_iter()
            .filter(|run| run.node.is_none())
            .collect()
    }
}

/// The newest live run on each of the plan's nodes, by the node's id, which the canvas draws on
/// its box
#[derive(Clone, Copy, PartialEq)]
pub struct BoxRuns(pub ReadSignal<HashMap<String, BoxRun>>);

/// A live run as its node's box draws it
#[derive(Debug, Clone, PartialEq)]
pub struct BoxRun {
    /// Where the run stands, building or running
    pub state: RunState,
    /// How many of its tests have ended
    pub done: u64,
    /// How many tests it holds
    pub total: u64,
    /// How many of its tests failed
    pub failed: u64,
    /// What the box's tooltip says of it
    pub title: String,
}

impl BoxRun {
    /// A run as its node's box draws it
    ///
    /// # Arguments
    ///
    /// * `run` - The run
    ///
    /// # Examples
    ///
    /// ```
    /// use reef_api::{RunState, TestRun};
    /// use reef_app::test_runs::BoxRun;
    ///
    /// let run = TestRun {
    ///     id: "r1".to_string(),
    ///     project: "reef".to_string(),
    ///     plan: Some("central".to_string()),
    ///     node: Some("C105".to_string()),
    ///     host: "box".to_string(),
    ///     cwd: "/src/reef".into(),
    ///     commit: None,
    ///     command: vec!["cargo".to_string(), "test".to_string()],
    ///     started_at: 0,
    ///     seen_at: 0,
    ///     elapsed_ms: 2_000,
    ///     state: RunState::Building,
    ///     binaries: Vec::new(),
    ///     failures: Vec::new(),
    ///     started_by: Default::default(),
    ///     eta: None,
    /// };
    /// let drawn = BoxRun::of(&run);
    /// assert_eq!(drawn.title, "Tests building: cargo test");
    /// assert_eq!(drawn.fraction(), 0.0);
    /// ```
    pub fn of(run: &TestRun) -> BoxRun {
        // what the tooltip says: the command while it builds, else how far its tests have got
        let title = match run.state {
            RunState::Building => format!("Tests building: {}", run.command_line()),
            _ => match eta_text(run) {
                Some(eta) => format!("Tests {}: {} · {eta}", run.state.describe(), counts(run)),
                None => format!("Tests {}: {}", run.state.describe(), counts(run)),
            },
        };
        BoxRun {
            state: run.state,
            done: run.done(),
            total: run.total(),
            failed: run.failed(),
            title,
        }
    }

    /// How much of the run's tests have ended, from 0 to 1, none while none are known
    pub fn fraction(&self) -> f64 {
        match self.total {
            0 => 0.0,
            total => (self.done as f64 / total as f64).min(1.0),
        }
    }
}

/// Reads a project's test runs, again after each change to them, and shares them with the page,
/// with the newest live run on each of the plan's nodes for its boxes
///
/// # Arguments
///
/// * `project` - The project
/// * `plan` - The plan the page shows
/// * `changes` - How many changes to the project's runs have come, from [`use_project_changes`]
///
/// [`use_project_changes`]: crate::live::use_project_changes
pub fn use_test_runs(
    project: ReadSignal<String>,
    plan: ReadSignal<String>,
    changes: ReadSignal<u64>,
) -> TestRuns {
    // read again after each change, and once a live run could have gone silent
    let mut again = use_signal(|| 0u64);
    let listing = use_resource(move || async move {
        let _ = changes();
        let _ = again();
        calls::test_runs(project()).await
    });
    // the timer that reads them again, kept outside any signal so the page's end can cancel it
    let timer = use_hook(|| Rc::new(Cell::new(None::<i32>)));
    let arming = timer.clone();
    use_effect(move || {
        // each read that lands starts the wait again, from its own time
        let live = matches!(&*listing.read(), Some(Ok(runs)) if runs.iter().any(TestRun::live));
        if let Some(pending) = arming.take() {
            dom::cancel(pending);
        }
        if live {
            arming.set(dom::later(GONE_CHECK_MS, move || {
                *again.write() += 1;
            }));
        }
    });
    // and none reads them once the page is left
    use_drop(move || {
        if let Some(pending) = timer.take() {
            dom::cancel(pending);
        }
    });
    // the newest live run on each of the plan's nodes, which changes only when one of them does
    let boxes = use_memo(move || {
        let plan = plan.read().clone();
        let mut boxes = HashMap::new();
        if let Some(Ok(runs)) = &*listing.read() {
            for run in runs.iter().filter(|run| run.live()) {
                if let (Some(on), Some(node)) = (run.plan.as_deref(), run.node.as_ref())
                    && on == plan
                {
                    // the listing is newest first, so the first run on a node is its newest
                    boxes.entry(node.clone()).or_insert_with(|| BoxRun::of(run));
                }
            }
        }
        boxes
    });
    use_context_provider(|| BoxRuns(boxes.into()));
    let picked = use_signal(|| None::<String>);
    use_context_provider(|| TestRuns {
        listing,
        changes,
        plan,
        picked,
    })
}

/// How far a run's tests have got, as a person reads it
///
/// # Arguments
///
/// * `run` - The run
///
/// # Examples
///
/// ```
/// use reef_api::{Binary, BinaryState, RunState, TestRun};
/// use reef_app::test_runs::counts;
///
/// let binary = |total, passed, failed, state| Binary {
///     package: "reef".to_string(),
///     target: "unittests src/lib.rs".to_string(),
///     total,
///     guessed: false,
///     passed,
///     failed,
///     ignored: 0,
///     state,
///     started_ms: Some(0),
///     ended_ms: None,
/// };
/// let mut run = TestRun {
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
///     elapsed_ms: 2_000,
///     state: RunState::Running,
///     binaries: vec![binary(4, 3, 1, BinaryState::Done), binary(6, 1, 0, BinaryState::Running)],
///     failures: Vec::new(),
///     started_by: Default::default(),
///     eta: None,
/// };
/// assert_eq!(counts(&run), "5 of 10 done, 5 left, 1 failed");
/// // a total only guessed is said to be one
/// run.binaries[1].guessed = true;
/// assert_eq!(counts(&run), "5 of about 10 done, 5 left, 1 failed");
/// ```
pub fn counts(run: &TestRun) -> String {
    // a binary still to run whose total is only a guess makes the run's a guess too
    let guessed = run
        .binaries
        .iter()
        .any(|binary| binary.guessed && binary.left() > 0);
    let total = match guessed {
        true => format!("about {}", run.total()),
        false => run.total().to_string(),
    };
    let mut said = format!("{} of {total} done", run.done());
    // then what is left, and each count that isn't none
    for (count, what) in [
        (run.left(), "left"),
        (run.failed(), "failed"),
        (run.ignored(), "ignored"),
        (run.not_run(), "not run"),
    ] {
        if count > 0 {
            said.push_str(&format!(", {count} {what}"));
        }
    }
    said
}

/// When a running run should end, as a person reads it, if it has an estimate
///
/// The time left is from the client's last report, which comes at least every 15 seconds, so
/// neither the browser's clock nor the server's is needed.
///
/// # Arguments
///
/// * `run` - The run
///
/// # Examples
///
/// ```
/// use reef_api::{Eta, RunState, TestRun};
/// use reef_app::test_runs::eta_text;
///
/// let mut run = TestRun {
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
///     elapsed_ms: 60_000,
///     state: RunState::Running,
///     binaries: Vec::new(),
///     failures: Vec::new(),
///     started_by: Default::default(),
///     eta: None,
/// };
/// assert_eq!(eta_text(&run), None);
/// run.eta = Some(Eta { ends_ms: 240_000, rough: false });
/// assert_eq!(eta_text(&run).as_deref(), Some("ends in about 3 min"));
/// run.eta = Some(Eta { ends_ms: 102_000, rough: true });
/// assert_eq!(eta_text(&run).as_deref(), Some("ends in about 42 s, by its rate so far"));
/// run.eta = Some(Eta { ends_ms: 60_500, rough: false });
/// assert_eq!(eta_text(&run).as_deref(), Some("ends any moment"));
/// ```
pub fn eta_text(run: &TestRun) -> Option<String> {
    // only a running run is estimated
    let eta = run.eta.as_ref()?;
    let left = eta.ends_ms.saturating_sub(run.elapsed_ms);
    // whole seconds under a minute, whole minutes under an hour, else hours and minutes
    let mut said = match left {
        0..1_000 => "ends any moment".to_string(),
        1_000..60_000 => format!("ends in about {} s", left / 1_000),
        60_000..3_600_000 => format!("ends in about {} min", (left + 30_000) / 60_000),
        _ => {
            let minutes = (left + 30_000) / 60_000;
            format!("ends in about {} h {} min", minutes / 60, minutes % 60)
        }
    };
    // and whether it is only the run's rate that says so, with no earlier run to go by
    if eta.rough {
        said.push_str(", by its rate so far");
    }
    Some(said)
}

/// How long something took, in milliseconds, as a person reads it
///
/// # Arguments
///
/// * `ms` - How long, in milliseconds
///
/// # Examples
///
/// ```
/// use reef_app::test_runs::duration;
///
/// assert_eq!(duration(4_230), "4.2 s");
/// assert_eq!(duration(42_900), "42 s");
/// assert_eq!(duration(185_000), "3 min 5 s");
/// assert_eq!(duration(180_000), "3 min");
/// assert_eq!(duration(3_720_000), "1 h 2 min");
/// ```
pub fn duration(ms: u64) -> String {
    match ms {
        // a tenth of a second under ten seconds, whole seconds under a minute
        0..10_000 => format!("{:.1} s", ms as f64 / 1_000.0),
        10_000..60_000 => format!("{} s", ms / 1_000),
        // minutes and seconds under an hour, else hours and minutes
        60_000..3_600_000 => match (ms / 60_000, ms % 60_000 / 1_000) {
            (minutes, 0) => format!("{minutes} min"),
            (minutes, seconds) => format!("{minutes} min {seconds} s"),
        },
        _ => match (ms / 3_600_000, ms % 3_600_000 / 60_000) {
            (hours, 0) => format!("{hours} h"),
            (hours, minutes) => format!("{hours} h {minutes} min"),
        },
    }
}

/// A run's progress as a bar: its tests that ended, those that failed apart, out of its total
///
/// # Arguments
///
/// * `run` - The run
pub fn run_bar(run: &TestRun) -> Element {
    // each part's share of the bar, as a percentage
    let total = run.total().max(1) as f64;
    let failed = run.failed() as f64 / total * 100.0;
    let ended = (run.done() as f64 / total * 100.0 - failed).max(0.0);
    let state = run.state.describe();
    rsx! {
        div {
            class: "reef-app-run-bar s-{state}",
            role: "progressbar",
            "aria-valuemin": "0",
            "aria-valuemax": "{run.total()}",
            "aria-valuenow": "{run.done()}",
            span { class: "ended", style: "width: {ended:.1}%" }
            span { class: "failed", style: "width: {failed:.1}%" }
        }
    }
}

/// A run on no node in the sessions panel, its live ones first and those that ended folded
/// away, nothing outside a plan's page
#[component]
pub fn TestRunList() -> Element {
    // the page's runs, those on no node only, since a node's show on its box and its Tests tab
    let Some(runs) = try_use_context::<TestRuns>() else {
        return rsx! {};
    };
    let (live, ended): (Vec<TestRun>, Vec<TestRun>) =
        runs.on_no_node().into_iter().partition(TestRun::live);
    rsx! {
        if !live.is_empty() {
            h3 { class: "reef-app-sessions-sub", "Test runs" }
            ul { class: "reef-app-test-runs",
                for run in live {
                    TestRunRow { key: "{run.id}", run }
                }
            }
        }
        if !ended.is_empty() {
            details { class: "reef-app-ended reef-app-runs-ended",
                summary { "Ended runs ({ended.len()})" }
                ul { class: "reef-app-test-runs",
                    for run in ended {
                        TestRunRow { key: "{run.id}", run }
                    }
                }
            }
        }
    }
}

/// One test run as a row of the sessions panel, to read: its host, checkout and state, its
/// command, how far it has got and when it should end, and who started it
///
/// # Arguments
///
/// * `run` - The run
#[component]
pub fn TestRunRow(run: TestRun) -> Element {
    // the checkout by its last part, the whole path on hover
    let place = run
        .cwd
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| run.cwd.display().to_string());
    let path = run.cwd.display().to_string();
    let state = run.state.describe();
    let command = run.command_line();
    // how far it has got, and when it should end, or how long it took
    let progress = match run.state {
        RunState::Building => "Building".to_string(),
        _ => counts(&run),
    };
    let timing = match run.state {
        RunState::Running => eta_text(&run),
        _ if run.state.ended() => Some(format!("took {}", duration(run.elapsed_ms))),
        _ => None,
    };
    let who = run
        .started_by
        .describe()
        .map(|who| format!("Started by {who}"));
    rsx! {
        li { class: "reef-app-test-run", "data-run": "{run.id}",
            div { class: "reef-app-runner-top",
                strong { "{run.host}" }
                span { class: "reef-app-runner-where", title: "{path}", "{place}" }
                span { class: "reef-app-run-state s-{state}", "{state}" }
            }
            code { class: "reef-app-run-command", "{command}" }
            {run_bar(&run)}
            div { class: "reef-app-run-counts",
                "{progress}"
                if let Some(timing) = timing {
                    " · {timing}"
                }
            }
            if let Some(who) = who {
                div { class: "reef-app-runner-who", "{who}" }
            }
        }
    }
}

/// How the tests a criterion names last ended on its node: passed, failed or ignored, how many
/// tests it names that ran, and when, a click opening the run that decided it (C108)
///
/// # Arguments
///
/// * `results` - The last result of each test it names that ran
/// * `on_run` - Opens a run, by its id
#[component]
pub fn CriterionTest(results: Vec<TestResult>, on_run: Option<EventHandler<String>>) -> Element {
    // the worst outcome stands for them all
    let Some(outcome) = summed(&results) else {
        return rsx! {};
    };
    let mark = match outcome {
        TestOutcome::Passed => "✓",
        TestOutcome::Failed => "✗",
        TestOutcome::Ignored => "–",
    };
    let word = outcome.as_str();
    // the run that decided it: a failure's, else the latest
    let decided = results
        .iter()
        .filter(|result| result.outcome == outcome)
        .max_by_key(|result| result.at)
        .cloned();
    let latest = results.iter().map(|result| result.at).max().unwrap_or(0);
    let tests = match results.len() {
        1 => String::new(),
        n => format!(" · {n} tests"),
    };
    // each test, how it ended and in which run, on hover
    let title = results
        .iter()
        .map(|result| {
            format!(
                "{} {} {}: {} in run {}",
                result.package,
                result.target,
                result.test,
                result.outcome.as_str(),
                result.run
            )
        })
        .collect::<Vec<String>>()
        .join("\n");
    let said = format!("{mark} last run {word}{tests} · {}", when(latest));
    match (on_run, decided) {
        (Some(open), Some(decided)) => rsx! {
            button {
                class: "reef-acc-test t-{word}",
                r#type: "button",
                title: "{title}",
                "data-run": "{decided.run}",
                onclick: move |_| open.call(decided.run.clone()),
                "{said}"
            }
        },
        _ => rsx! {
            div { class: "reef-acc-test t-{word}", title: "{title}", "{said}" }
        },
    }
}
