//! The Tests tab: the node's test run as it goes, how many of its tests are done and left, when
//! it should end, each binary, and each failure with its output
//!
//! The project's runs are read once for the page ([`TestRuns`]), each failure's output left out,
//! so the tab reads the run it shows whole, and again only when that run changes, not on each
//! report of another.

use crate::calls;
use crate::test_runs::{TestRuns, counts, duration, eta_text, run_bar};
use dioxus::prelude::*;
use reef_api::{Binary, BinaryState, RunState, TestRun, test_run::KEPT_FAILURES};

/// The node's test runs: the one picked, else its newest, whole, and its others to pick
///
/// # Arguments
///
/// * `id` - The node's id
#[component]
pub fn Tests(id: ReadSignal<String>) -> Element {
    // the page's runs, which only a plan's page reads
    let runs = try_use_context::<TestRuns>();
    let mut picked = use_signal(|| None::<String>);
    // the node's runs, newest first
    let held = use_memo(move || match runs {
        Some(runs) => runs.on_node(&id()),
        None => Vec::new(),
    });
    // the run shown: the one picked while it is still held, else the newest
    let shown = use_memo(move || {
        let held = held.read();
        let picked = picked.read();
        picked
            .as_ref()
            .and_then(|picked| held.iter().find(|run| run.id == *picked))
            .or_else(|| held.first())
            .cloned()
    });
    // what says the shown run changed, so its whole read waits for that alone
    let changed = use_memo(move || {
        shown.read().as_ref().map(|run| {
            (
                run.id.clone(),
                run.elapsed_ms,
                run.state,
                run.failures.len(),
            )
        })
    });
    let whole = use_resource(move || async move {
        match changed() {
            Some((run, ..)) => Some(calls::test_run(run).await),
            None => None,
        }
    });
    let Some(listed) = shown() else {
        return rsx! {
            p { class: "reef-app-muted reef-app-runs-none",
                "No test run on this node since the service started. Run "
                code { "reef test" }
                " in its checkout to follow one here."
            }
        };
    };
    // the run read whole once its read has caught up with the listing, else as listed
    let full = match &*whole.read() {
        Some(Some(Ok(run))) if run.id == listed.id && run.elapsed_ms >= listed.elapsed_ms => {
            Some(run.clone())
        }
        _ => None,
    };
    let outputs = full.is_some();
    let run = full.unwrap_or(listed);
    // the node's other runs, to pick
    let others: Vec<TestRun> = held
        .read()
        .iter()
        .filter(|other| other.id != run.id)
        .cloned()
        .collect();
    rsx! {
        RunView { run, outputs }
        if !others.is_empty() {
            h3 { class: "reef-app-run-sub", "Other runs on this node" }
            ul { class: "reef-app-run-others",
                for other in others {
                    li { key: "{other.id}",
                        button {
                            class: "reef-app-run-pick",
                            "data-run": "{other.id}",
                            onclick: {
                                let id = other.id.clone();
                                move |_| picked.set(Some(id.clone()))
                            },
                            "{other.state.describe()} · {other.command_line()} · {other.host}"
                        }
                    }
                }
            }
        }
    }
}

/// One test run, as the Tests tab shows it: its state and command, how far it has got and when
/// it should end, each binary, and each failure, with its output once the run is read whole
///
/// # Arguments
///
/// * `run` - The run
/// * `outputs` - Whether it was read whole, so each failure holds its output, rather than listed
#[component]
pub fn RunView(run: TestRun, outputs: bool) -> Element {
    let state = run.state.describe();
    let command = run.command_line();
    let place = format!("on {} in {}", run.host, run.cwd.display());
    let who = run.started_by.describe();
    // how far it has got, then how long it has run and when it should end, or took
    let progress = match run.state {
        RunState::Building => "Building the tests".to_string(),
        _ => counts(&run),
    };
    let ran = duration(run.elapsed_ms);
    let timing = match run.state {
        RunState::Building => format!("{ran} so far"),
        RunState::Running => match eta_text(&run) {
            Some(eta) => format!("{ran} so far, {eta}"),
            None => format!("{ran} so far, no estimate until a test ends"),
        },
        RunState::Gone => format!("Unheard from for a minute, after {ran}"),
        _ => format!("Took {ran}"),
    };
    // each binary's row, and each failure with the binary it ran in
    let binaries: Vec<BinaryRow> = run
        .binaries
        .iter()
        .enumerate()
        .map(|(i, binary)| BinaryRow::of(i, binary, run.elapsed_ms))
        .collect();
    let failures: Vec<(String, String, String)> = run
        .failures
        .iter()
        .map(|failure| {
            let binary = run
                .binaries
                .get(failure.binary)
                .map(|binary| format!("{} {}", binary.package, binary.target))
                .unwrap_or_default();
            (failure.test.clone(), binary, failure.output.clone())
        })
        .collect();
    // the failures a run counts beyond those it keeps
    let unkept = run.failed().saturating_sub(run.failures.len() as u64);
    rsx! {
        div { class: "reef-app-run", "data-run": "{run.id}",
            div { class: "reef-app-run-head",
                span { class: "reef-app-run-state s-{state}", "{state}" }
                code { class: "reef-app-run-command", "{command}" }
            }
            div { class: "reef-app-run-where",
                "{place}"
                if let Some(who) = who {
                    ", started by {who}"
                }
            }
            {run_bar(&run)}
            div { class: "reef-app-run-counts", "{progress}" }
            div { class: "reef-app-run-timing", "{timing}" }
            if !failures.is_empty() || unkept > 0 {
                h3 { class: "reef-app-run-sub", "Failures" }
                for (k , (test , binary , output)) in failures.into_iter().enumerate() {
                    details {
                        key: "{test}",
                        class: "reef-app-run-failure",
                        open: k == 0,
                        summary {
                            code { "{test}" }
                            if !binary.is_empty() {
                                span { class: "reef-app-run-target", " in {binary}" }
                            }
                        }
                        if !outputs {
                            p { class: "reef-app-muted", "Reading its output…" }
                        } else if output.is_empty() {
                            p { class: "reef-app-muted", "It printed nothing." }
                        } else {
                            pre { class: "reef-app-run-output", "{output}" }
                        }
                    }
                }
                if unkept > 0 {
                    p { class: "reef-app-muted",
                        "{unkept} more failed. A run keeps its first {KEPT_FAILURES} failures."
                    }
                }
            }
            if !binaries.is_empty() {
                h3 { class: "reef-app-run-sub", "Binaries" }
                table { class: "reef-app-run-binaries",
                    thead {
                        tr {
                            th { "Binary" }
                            th { "State" }
                            th { "Tests" }
                            th { "Time" }
                        }
                    }
                    tbody {
                        for row in binaries {
                            tr {
                                key: "{row.index}",
                                class: "{row.class}",
                                "data-binary": "{row.index}",
                                td {
                                    span { class: "reef-app-run-package", "{row.package}" }
                                    " "
                                    span { class: "reef-app-run-target", "{row.target}" }
                                }
                                td { "{row.state}" }
                                td { class: "n", "{row.tests}" }
                                td { class: "n", "{row.time}" }
                            }
                        }
                    }
                }
            }
        }
    }
}

/// One binary of a run, as the Tests tab's table shows it
struct BinaryRow {
    /// Its place in the run, which a failure names it by
    index: usize,
    /// Its row's classes: its state, and whether a test of it failed
    class: String,
    /// The package it tests
    package: String,
    /// cargo's target for it
    target: String,
    /// Where it stands, as a person reads it
    state: &'static str,
    /// How many of its tests ended, of how many, and how many failed or were ignored
    tests: String,
    /// How long it ran, or has run so far
    time: String,
}

impl BinaryRow {
    /// A binary as its row shows it
    ///
    /// # Arguments
    ///
    /// * `index` - Its place in the run
    /// * `binary` - The binary
    /// * `elapsed_ms` - How long the run has gone, which a running binary's time so far is from
    fn of(index: usize, binary: &Binary, elapsed_ms: u64) -> BinaryRow {
        // its state, as a class and in words
        let (key, state) = match binary.state {
            BinaryState::Waiting => ("waiting", "waiting"),
            BinaryState::Running => ("running", "running"),
            BinaryState::Done => ("done", "done"),
            BinaryState::NotRun => ("not-run", "not run"),
        };
        let class = match binary.failed {
            0 => format!("s-{key}"),
            _ => format!("s-{key} failing"),
        };
        // its tests that ended of its total, a guessed total said to be one
        let total = match binary.guessed {
            true => format!("~{}", binary.total),
            false => binary.total.to_string(),
        };
        let mut tests = format!("{} of {total}", binary.done());
        for (count, what) in [(binary.failed, "failed"), (binary.ignored, "ignored")] {
            if count > 0 {
                tests.push_str(&format!(", {count} {what}"));
            }
        }
        // how long it ran once done, or has run while it runs
        let time = match (binary.ran_ms(), binary.state, binary.started_ms) {
            (Some(ran), ..) => duration(ran),
            (None, BinaryState::Running, Some(started)) => {
                format!("{} so far", duration(elapsed_ms.saturating_sub(started)))
            }
            _ => String::new(),
        };
        BinaryRow {
            index,
            class,
            package: binary.package.clone(),
            target: binary.target.clone(),
            state,
            tests,
            time,
        }
    }
}
