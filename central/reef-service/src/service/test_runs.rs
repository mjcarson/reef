//! Test runs: what each `reef test` reports of the tests it runs, kept for the app
//!
//! - **The service runs nothing.** A client runs `cargo test` on the user's own machine and
//!   reports each binary's counts and each failure here, and the app reads them.
//! - **Kept in memory while it runs,** as runners' sessions are. A client told its run is
//!   unknown, as after a restart, opens it again with everything it holds.
//! - **Kept in the store once it ends** (C108): a run on a node that ended is kept with the node,
//!   its failures named but their output left out, and each command's last finished run with its
//!   project. A project's commands are read back into memory on its first run after a restart,
//!   so the estimate outlives it.
//! - **Each test that ends is kept on the run's node** as that test's last result there, which
//!   a criterion naming the test shows.
//! - **Each change is a [`Change::TestRunChanged`]** to the run's project, naming the plan of the
//!   node its checkout is on, so the app reads the run again.
//! - **A project keeps its latest runs,** at most [`KEPT_RUNS`], letting go of the oldest that
//!   ended or went silent first, and the last finished run of each command, at most
//!   [`KEPT_COMMANDS`], which a later run of that command is estimated from.
//! - **Each run kept is estimated afresh** ([`TestRun::estimate`]) from its command's last
//!   finished run, so every open, report, read and listing says when it should end as of its
//!   client's last report.
//! - **A run that ended stays ended.** A report after its end keeps what it adds, but not a state
//!   that says it runs again.

use reef_api::test_run::{KEPT_FAILURES, RUN_ID_MAX};
use reef_api::{
    Author, Change, EndedTest, FailedTest, OpenRun, RunReport, TestResult, TestRun, cut_output,
    named_tests,
};
use reef_model::{NodeName, PlanName};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::{Mutex, PoisonError};
use tracing::instrument;

use super::Service;
use super::sessions::now_ms;
use crate::backend::Backend;
use crate::store::{NotRegistered, Unkeepable};

/// The most runs a project keeps, the oldest that ended let go past it
pub const KEPT_RUNS: usize = 32;

/// The most commands a project keeps a last finished run of, the oldest let go past it
pub const KEPT_COMMANDS: usize = 64;

/// A run this service doesn't hold: never opened, let go of, or opened before it restarted
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NoTestRun(pub String);

impl std::fmt::Display for NoTestRun {
    /// Says no run goes by the id, and how one opens
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "no test run `{}` is held: `reef test` opens one", self.0)
    }
}

impl std::error::Error for NoTestRun {}

/// The runs a service keeps: each by its id, and each project's last finished run of a command
#[derive(Debug, Default)]
struct Held {
    /// Each run kept, by its id
    runs: BTreeMap<String, TestRun>,
    /// The last finished run of each command, by its project and its command
    last: BTreeMap<(String, Vec<String>), TestRun>,
    /// The projects whose commands' last runs were read back from the store since this started
    loaded: BTreeSet<String>,
}

impl Held {
    /// Lets go of every run of a project's, and its commands' last runs, as it is removed, so a
    /// project registered later under the name reads its own back from the store (C79)
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    fn drop_project(&mut self, project: &str) {
        // its runs, its commands' last runs, and that they were read back
        self.runs.retain(|_, run| run.project != project);
        self.last.retain(|(of, _), _| of != project);
        self.loaded.remove(project);
    }

    /// Lets go of every run on a plan's nodes as it is removed, its project's commands' last runs
    /// kept, since they are the project's (C164)
    ///
    /// # Arguments
    ///
    /// * `plan` - The plan's full name
    fn drop_plan(&mut self, plan: &PlanName) {
        // its runs alone, by the plan of the node each checkout was on
        self.runs.retain(|_, run| {
            run.project != plan.project || run.plan.as_deref() != Some(plan.plan.as_str())
        });
    }

    /// Keeps a run, estimated from its command's last finished run, and as the last of its
    /// command too if it finished, then lets go of its project's oldest runs and commands past
    /// what a project keeps, giving it back as it is kept with the commands let go of
    ///
    /// # Arguments
    ///
    /// * `run` - The run as it now stands
    fn keep(&mut self, mut run: TestRun) -> (TestRun, Vec<Vec<String>>) {
        // when it should end, from the command's last run before this one finished
        let key = (run.project.clone(), run.command.clone());
        run.eta = run.estimate(self.last.get(&key));
        // a finished run's binaries' times are whole, and estimate its command's next run
        let mut dropped = Vec::new();
        if run.state.finished() {
            self.last.insert(key, run.clone());
            dropped = self.trim_last(&run.project);
        }
        let project = run.project.clone();
        self.runs.insert(run.id.clone(), run.clone());
        self.trim_runs(&project);
        (run, dropped)
    }

    /// Takes a project's commands' last runs the store kept, once, each only where memory holds
    /// none newer, and among the project's runs too, so a listing after a restart has them
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    /// * `kept` - Its commands' last runs, as the store kept them
    fn load(&mut self, project: &str, kept: Vec<TestRun>) {
        // read once a process, what memory holds having come since
        if !self.loaded.insert(project.to_string()) {
            return;
        }
        for run in kept {
            if run.project != project {
                continue;
            }
            let key = (run.project.clone(), run.command.clone());
            self.last.entry(key).or_insert_with(|| run.clone());
            self.runs.entry(run.id.clone()).or_insert(run);
        }
        self.trim_last(project);
        self.trim_runs(project);
    }

    /// Lets go of a project's oldest runs that ended or went silent while it keeps more than
    /// [`KEPT_RUNS`], never one that is live
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    fn trim_runs(&mut self, project: &str) {
        let now = now_ms();
        loop {
            // the project's runs, and the oldest of them that no client still runs
            let mine = self.runs.values().filter(|run| run.project == project);
            if mine.clone().count() <= KEPT_RUNS {
                return;
            }
            let oldest = mine
                .filter(|run| !TestRun::clone(run).at(now).live())
                .min_by_key(|run| (run.started_at, run.id.clone()))
                .map(|run| run.id.clone());
            match oldest {
                Some(id) => self.runs.remove(&id),
                None => return,
            };
        }
    }

    /// Lets go of the oldest finished runs a project keeps for its commands while it keeps more
    /// than [`KEPT_COMMANDS`], giving back the commands let go of
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    fn trim_last(&mut self, project: &str) -> Vec<Vec<String>> {
        let mut dropped = Vec::new();
        loop {
            // the project's commands, and the one whose last run ended longest ago
            let mine = self.last.iter().filter(|((owner, _), _)| owner == project);
            if mine.clone().count() <= KEPT_COMMANDS {
                return dropped;
            }
            let oldest = mine
                .min_by_key(|(_, run)| run.started_at + run.elapsed_ms)
                .map(|(key, _)| key.clone());
            match oldest {
                Some(key) => {
                    self.last.remove(&key);
                    dropped.push(key.1);
                }
                None => return dropped,
            };
        }
    }
}

/// The test runs clients report, kept in memory
#[derive(Debug, Default)]
pub struct TestRuns {
    /// The runs kept, and each project's last finished run of a command
    held: Mutex<Held>,
}

impl TestRuns {
    /// Lets go of every run of a project's and its commands' last runs, as it is removed, so a
    /// later report of one is refused rather than kept (C79)
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    pub(super) fn drop_project(&self, project: &str) {
        self.with(|held| held.drop_project(project));
    }

    /// Lets go of every run on a plan's nodes as it is removed, so a later report of one is
    /// refused rather than kept (C164)
    ///
    /// # Arguments
    ///
    /// * `plan` - The plan's full name
    pub(super) fn drop_plan(&self, plan: &PlanName) {
        self.with(|held| held.drop_plan(plan));
    }

    /// Runs a closure on the runs held, under their lock
    ///
    /// # Arguments
    ///
    /// * `f` - What to do with them
    fn with<T>(&self, f: impl FnOnce(&mut Held) -> T) -> T {
        // a lock poisoned by a panic still holds the runs, which stay as they were
        let mut held = self.held.lock().unwrap_or_else(PoisonError::into_inner);
        f(&mut held)
    }
}

/// Refuses an id that can't name a run: one that isn't 1 to [`RUN_ID_MAX`] lowercase letters,
/// digits and dashes, which a path segment holds as it is
///
/// # Arguments
///
/// * `id` - The id the client named
fn check_run_id(id: &str) -> Result<(), Unkeepable> {
    // lowercase letters, digits and dashes alone
    let safe = id
        .chars()
        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-');
    if id.is_empty() || id.len() > RUN_ID_MAX || !safe {
        return Err(Unkeepable(format!(
            "`{id}` can't name a test run: use 1 to {RUN_ID_MAX} lowercase letters, digits and \
             dashes"
        )));
    }
    Ok(())
}

/// Adds failures to those a run keeps, each output cut, up to [`KEPT_FAILURES`]
///
/// # Arguments
///
/// * `kept` - The failures the run keeps
/// * `failures` - The failures to add, oldest first
fn add_failures(kept: &mut Vec<FailedTest>, failures: Vec<FailedTest>) {
    // the first failures are kept, and the rest only counted by their binaries
    let room = KEPT_FAILURES.saturating_sub(kept.len());
    kept.extend(failures.into_iter().take(room).map(|mut failure| {
        failure.output = cut_output(&failure.output);
        failure
    }));
}

/// The plan a run names as a change names it, if it names one
///
/// # Arguments
///
/// * `run` - The run
fn run_plan(run: &TestRun) -> Option<PlanName> {
    // a plan that was checked on its open has a name that parses
    run.plan
        .as_deref()
        .and_then(|plan| PlanName::new(&run.project, plan).ok())
}

/// The node a run's checkout is on, if it names one
///
/// # Arguments
///
/// * `run` - The run
fn run_node(run: &TestRun) -> Option<NodeName> {
    // a node that was checked on its open has a name that parses
    let node = run.node.as_deref()?;
    run_plan(run)?.node(node).ok()
}

impl<B: Backend> Service<B> {
    /// Opens a test run, or opens it again with what its client holds after this service
    /// restarted, replacing whatever was held under its id
    ///
    /// # Arguments
    ///
    /// * `open` - The run's id, project, node, host, checkout and command, and what it holds
    /// * `author` - Who opens it, from the caller's token
    #[instrument(name = "Service::open_test_run", skip_all, err(Debug))]
    pub async fn open_test_run(&self, open: OpenRun, author: &Author) -> anyhow::Result<TestRun> {
        // an id a path segment holds, and a command to run
        check_run_id(&open.id)?;
        if open.command.is_empty() {
            return Err(Unkeepable("a test run names the command it runs".to_string()).into());
        }
        // a registered project, a plan it lists if one is named, and a node in that plan
        match (&open.plan, &open.node) {
            (Some(plan), node) => {
                let plan = PlanName::new(&open.project, plan)?;
                self.listed(&plan).await?;
                if let Some(node) = node
                    && self.store.get(&plan, node).await?.is_none()
                {
                    return Err(Unkeepable(format!("`{node}` is not a node of `{plan}`")).into());
                }
            }
            (None, Some(node)) => {
                return Err(Unkeepable(format!("node `{node}` is named with no plan")).into());
            }
            (None, None) if self.store.project(&open.project).await?.is_none() => {
                return Err(NotRegistered(open.project.clone()).into());
            }
            (None, None) => {}
        }
        // started as long ago as its client says, by this service's clock
        let now = now_ms();
        let mut run = TestRun {
            id: open.id,
            project: open.project,
            plan: open.plan,
            node: open.node,
            host: open.host,
            cwd: open.cwd,
            commit: open.commit,
            command: open.command,
            started_at: now.saturating_sub(open.elapsed_ms),
            seen_at: now,
            elapsed_ms: open.elapsed_ms,
            state: open.state,
            binaries: open.binaries,
            failures: Vec::new(),
            started_by: author.clone(),
            eta: None,
        };
        add_failures(&mut run.failures, open.failures);
        // kept afresh, whatever was held under its id before, and estimated from its command's
        // last run, which the store kept if this service restarted since
        self.load_test_runs(&run.project).await;
        let (run, dropped) = self.test_runs.with(|held| held.keep(run));
        self.store_test_run(&run, &dropped, &open.ended).await;
        self.publish(Change::TestRunChanged {
            project: run.project.clone(),
            run: run.id.clone(),
            plan: run_plan(&run),
        });
        Ok(run)
    }

    /// Takes a run's report: where it and each binary stand, and the failures since its last
    ///
    /// # Arguments
    ///
    /// * `id` - The run's id
    /// * `report` - What its client reports
    #[instrument(name = "Service::report_test_run", skip_all, err(Debug))]
    pub async fn report_test_run(&self, id: &str, report: RunReport) -> anyhow::Result<TestRun> {
        // the run as its client now says, an end it reached kept
        let ended = report.ended;
        let (run, dropped) = self.test_runs.with(|held| {
            let mut run = held
                .runs
                .get(id)
                .cloned()
                .ok_or_else(|| NoTestRun(id.to_string()))?;
            if !run.state.ended() {
                run.state = report.state;
            }
            run.elapsed_ms = run.elapsed_ms.max(report.elapsed_ms);
            run.binaries = report.binaries;
            add_failures(&mut run.failures, report.failures);
            run.seen_at = now_ms();
            Ok::<_, NoTestRun>(held.keep(run))
        })?;
        self.store_test_run(&run, &dropped, &ended).await;
        self.publish(Change::TestRunChanged {
            project: run.project.clone(),
            run: run.id.clone(),
            plan: run_plan(&run),
        });
        Ok(run)
    }

    /// A test run as it stands, gone if its client went silent
    ///
    /// # Arguments
    ///
    /// * `id` - The run's id
    #[instrument(name = "Service::test_run", skip_all, err(Debug))]
    pub async fn test_run(&self, id: &str) -> anyhow::Result<TestRun> {
        let now = now_ms();
        let run = self.test_runs.with(|held| {
            held.runs
                .get(id)
                .map(|run| run.clone().at(now))
                .ok_or_else(|| NoTestRun(id.to_string()))
        })?;
        Ok(run)
    }

    /// Lists a project's test runs, newest first, each gone if its client went silent and each
    /// failure's output left out
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    #[instrument(name = "Service::project_test_runs", skip_all, err(Debug))]
    pub async fn project_test_runs(&self, project: &str) -> anyhow::Result<Vec<TestRun>> {
        // a project that isn't registered has no runs
        if self.store.project(project).await?.is_none() {
            return Err(NotRegistered(project.to_string()).into());
        }
        // what it kept before a restart, once
        self.load_test_runs(project).await;
        let now = now_ms();
        let mut runs: Vec<TestRun> = self.test_runs.with(|held| {
            held.runs
                .values()
                .filter(|run| run.project == project)
                .map(|run| run.clone().at(now).listed())
                .collect()
        });
        runs.sort_by(|a, b| (b.started_at, &b.id).cmp(&(a.started_at, &a.id)));
        Ok(runs)
    }

    /// The last run of a command in a project that finished with its tests' verdict, if this
    /// service holds one or its store kept one
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    /// * `command` - The command, its program first
    pub async fn last_test_run(&self, project: &str, command: &[String]) -> Option<TestRun> {
        // kept apart from the runs, so letting go of a run keeps what it estimates
        self.load_test_runs(project).await;
        let key = (project.to_string(), command.to_vec());
        self.test_runs.with(|held| held.last.get(&key).cloned())
    }

    /// A node's test runs, newest first: those it holds and those its store kept that ended,
    /// each gone if its client went silent and each failure's output left out
    ///
    /// # Arguments
    ///
    /// * `node` - The node's full name
    #[instrument(name = "Service::node_test_runs", skip_all, err(Debug))]
    pub async fn node_test_runs(&self, node: &NodeName) -> anyhow::Result<Vec<TestRun>> {
        // those that ended, as kept
        let mut runs: BTreeMap<String, TestRun> = self
            .store
            .node_runs(node)
            .await?
            .into_iter()
            .map(|run| (run.id.clone(), run))
            .collect();
        // and those held, as they now stand, over what was kept of them
        let now = now_ms();
        let held: Vec<TestRun> = self.test_runs.with(|held| {
            held.runs
                .values()
                .filter(|run| run_node(run).as_ref() == Some(node))
                .map(|run| run.clone().at(now).listed())
                .collect()
        });
        for run in held {
            runs.insert(run.id.clone(), run);
        }
        let mut runs: Vec<TestRun> = runs.into_values().collect();
        runs.sort_by(|a, b| (b.started_at, &b.id).cmp(&(a.started_at, &a.id)));
        Ok(runs)
    }

    /// The last results on a node of the tests each criterion's `test:` names, by that `test:`,
    /// those with none left out
    ///
    /// # Arguments
    ///
    /// * `node` - The node's full name
    /// * `tests` - Its criteria's `test:` values
    #[instrument(name = "Service::criterion_results", skip_all, err(Debug))]
    pub async fn criterion_results(
        &self,
        node: &NodeName,
        tests: &[String],
    ) -> anyhow::Result<BTreeMap<String, Vec<TestResult>>> {
        // each segment's results read once, however many criteria name it
        let mut read: HashMap<String, Vec<TestResult>> = HashMap::new();
        let mut found = BTreeMap::new();
        for value in tests {
            let mut results: Vec<TestResult> = Vec::new();
            for named in named_tests(value) {
                if !read.contains_key(named.leaf()) {
                    let rows = self.store.test_results(node, Some(named.leaf())).await?;
                    read.insert(named.leaf().to_string(), rows);
                }
                // each result of the named test, once however many parts name it
                for result in &read[named.leaf()] {
                    let same = |kept: &TestResult| {
                        (&kept.package, &kept.target, &kept.test)
                            == (&result.package, &result.target, &result.test)
                    };
                    if named.matches(result) && !results.iter().any(same) {
                        results.push(result.clone());
                    }
                }
            }
            if !results.is_empty() {
                found.insert(value.clone(), results);
            }
        }
        Ok(found)
    }

    /// Reads a project's commands' last runs back from the store on its first run since this
    /// service started, a failed read said and tried again on the next
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    #[instrument(name = "Service::load_test_runs", skip_all)]
    async fn load_test_runs(&self, project: &str) {
        // once a process
        if self.test_runs.with(|held| held.loaded.contains(project)) {
            return;
        }
        match self.store.command_runs(project).await {
            Ok(kept) => self.test_runs.with(|held| held.load(project, kept)),
            Err(error) => {
                tracing::warn!("`{project}`'s kept test runs weren't read back: {error:#}");
            }
        }
    }

    /// Keeps what a run's open or report says that outlives this service: the tests that ended,
    /// on its node, the run itself once it ended there, and its command's last run once it
    /// finished, letting go of the commands memory let go of
    ///
    /// The run stands in memory whatever the store says, so a write that fails is said, not
    /// answered: a report is told as best it can be, as its client tells it.
    ///
    /// # Arguments
    ///
    /// * `run` - The run, as kept in memory
    /// * `dropped` - The commands whose last runs memory let go of
    /// * `ended` - The tests the open or report says ended
    #[instrument(name = "Service::store_test_run", skip_all)]
    async fn store_test_run(&self, run: &TestRun, dropped: &[Vec<String>], ended: &[EndedTest]) {
        if let Some(node) = run_node(run) {
            // each test's result on its node, from the binary the run says it is in
            if !ended.is_empty() {
                let now = now_ms();
                let results: Vec<TestResult> = ended
                    .iter()
                    .filter_map(|ended| {
                        let binary = run.binaries.get(ended.binary)?;
                        Some(TestResult::new(binary, ended, &run.id, now))
                    })
                    .collect();
                if let Err(error) = self.store.keep_test_results(&node, results).await {
                    tracing::warn!("`{}`'s test results weren't kept: {error:#}", run.id);
                }
            }
            // and the run itself, once it ended
            if run.state.ended()
                && let Err(error) = self.store.keep_node_run(&node, run).await
            {
                tracing::warn!("test run `{}` wasn't kept on `{node}`: {error:#}", run.id);
            }
        }
        // a finished run is its command's last, which a restart reads back
        if run.state.finished()
            && let Err(error) = self.store.keep_command_run(run).await
        {
            tracing::warn!(
                "test run `{}` wasn't kept for its command: {error:#}",
                run.id
            );
        }
        if !dropped.is_empty()
            && let Err(error) = self.store.drop_command_runs(&run.project, dropped).await
        {
            tracing::warn!(
                "`{}`'s old commands weren't let go of: {error:#}",
                run.project
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Held, KEPT_COMMANDS, KEPT_RUNS};
    use reef_api::{Author, RunState, TestRun};

    /// A run of a command, started at a time and standing somewhere
    ///
    /// # Arguments
    ///
    /// * `id` - Its id
    /// * `command` - The command's last argument
    /// * `started_at` - When it started
    /// * `state` - Where it stands
    fn run(id: &str, command: &str, started_at: u64, state: RunState) -> TestRun {
        TestRun {
            id: id.to_string(),
            project: "reef".to_string(),
            plan: None,
            node: None,
            host: "box".to_string(),
            cwd: "/src/reef".into(),
            commit: None,
            command: vec!["cargo".to_string(), "test".to_string(), command.to_string()],
            started_at,
            seen_at: super::now_ms(),
            elapsed_ms: 10,
            state,
            binaries: Vec::new(),
            failures: Vec::new(),
            started_by: Author::default(),
            eta: None,
        }
    }

    /// A project keeps the last finished run of each command, a stopped run kept apart from it
    #[test]
    fn a_project_keeps_each_commands_last_finished_run() {
        let mut held = Held::default();
        // two runs of one command finish, and a third of it is stopped
        held.keep(run("a1", "-p=a", 1, RunState::Passed));
        held.keep(run("a2", "-p=a", 2, RunState::Failed));
        held.keep(run("a3", "-p=a", 3, RunState::Stopped));
        // a run of another command is still running
        held.keep(run("b1", "-p=b", 4, RunState::Running));
        let key = |arg: &str| {
            let command = ["cargo", "test", arg].map(String::from).to_vec();
            ("reef".to_string(), command)
        };
        // the command's last finished run is the failed one, and the other has none yet
        assert_eq!(
            held.last.get(&key("-p=a")).map(|r| r.id.as_str()),
            Some("a2")
        );
        assert!(!held.last.contains_key(&key("-p=b")));
        assert_eq!(held.runs.len(), 4);
    }

    /// A project lets go of its oldest ended runs past what it keeps, never a live one, and of
    /// its oldest commands
    #[test]
    fn a_project_lets_go_of_its_oldest_ended_runs() {
        let mut held = Held::default();
        // the oldest run is still running, and the rest ended
        held.keep(run("live", "-p=0", 0, RunState::Running));
        for n in 1..=KEPT_RUNS as u64 + 1 {
            held.keep(run(
                &format!("r{n}"),
                &format!("-p={n}"),
                n,
                RunState::Passed,
            ));
        }
        // the live one stays, and the oldest that ended is let go
        assert_eq!(held.runs.len(), KEPT_RUNS);
        assert!(held.runs.contains_key("live"));
        assert!(!held.runs.contains_key("r1") && !held.runs.contains_key("r2"));
        // every command finished once, and the oldest past what a project keeps are let go
        for n in KEPT_RUNS as u64 + 2..=KEPT_COMMANDS as u64 + 2 {
            held.keep(run(
                &format!("r{n}"),
                &format!("-p={n}"),
                n,
                RunState::Passed,
            ));
        }
        assert_eq!(held.last.len(), KEPT_COMMANDS);
        let oldest = held.last.values().map(|run| run.started_at).min();
        assert_eq!(oldest, Some(3));
    }

    /// The commands a kept run's finish lets go of are given back, so the store lets go of them
    /// too
    #[test]
    fn a_finished_run_gives_back_the_commands_let_go_of() {
        let mut held = Held::default();
        for n in 1..=KEPT_COMMANDS as u64 {
            let (_, dropped) = held.keep(run(
                &format!("r{n}"),
                &format!("-p={n}"),
                n,
                RunState::Passed,
            ));
            assert!(dropped.is_empty());
        }
        // one more command lets go of the one whose run ended longest ago
        let (_, dropped) = held.keep(run("new", "-p=new", 1_000, RunState::Passed));
        let oldest = ["cargo", "test", "-p=1"].map(String::from).to_vec();
        assert_eq!(dropped, vec![oldest]);
        // a running run lets go of nothing
        let (_, dropped) = held.keep(run("live", "-p=live", 1_001, RunState::Running));
        assert!(dropped.is_empty());
    }

    /// A project's kept commands are read back once, each only where memory holds none newer,
    /// and listed among its runs
    #[test]
    fn kept_commands_are_read_back_once_under_what_memory_holds() {
        let mut held = Held::default();
        // a run that finished since the restart is newer than what the store kept of its command
        held.keep(run("newer", "-p=a", 50, RunState::Passed));
        held.load(
            "reef",
            vec![
                run("kept-a", "-p=a", 10, RunState::Passed),
                run("kept-b", "-p=b", 20, RunState::Failed),
            ],
        );
        let last = |held: &Held, arg: &str| {
            let command = ["cargo", "test", arg].map(String::from).to_vec();
            held.last
                .get(&("reef".to_string(), command))
                .map(|run| run.id.clone())
        };
        assert_eq!(last(&held, "-p=a").as_deref(), Some("newer"));
        assert_eq!(last(&held, "-p=b").as_deref(), Some("kept-b"));
        assert!(held.runs.contains_key("kept-b"));
        // a second read changes nothing
        held.load("reef", vec![run("again", "-p=c", 30, RunState::Passed)]);
        assert_eq!(last(&held, "-p=c"), None);
    }
}
