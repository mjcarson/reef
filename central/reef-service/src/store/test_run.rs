//! Test runs kept past the service's memory (C108): each node's runs that ended, each project's
//! last finished run of a command, and each node's tests' last results
//!
//! - **A node's runs that ended,** each its listing's summary, every failure's name kept and its
//!   output left out, under its id, so a run opened again after a restart writes over its own.
//!   A node keeps its latest [`KEPT_NODE_RUNS`], the oldest let go past them.
//! - **A project's last finished run of each command,** which a later run of the command is
//!   estimated from, so the estimate outlives a restart. The service lets go of the command whose
//!   run ended longest ago past what it keeps, and the store with it.
//! - **A node's tests' last results,** each test's latest outcome on the node's checkout, keyed
//!   by its last path segment first, so the results a criterion's test could be are one range.

use reef_api::{TestResult, TestRun};
use reef_model::NodeName;
use tracing::instrument;

use super::{NotRegistered, Store, bundles};
use crate::backend::{Backend, RowKey};
use crate::schema::{TestCommandRow, TestResultRow, TestRunRow, test_result_key};

/// The most runs that ended a node keeps, the oldest let go past it
pub const KEPT_NODE_RUNS: usize = 64;

/// A node's name within its project, as its rows' partition names it
///
/// # Arguments
///
/// * `node` - The node's full name
fn node_key(node: &NodeName) -> String {
    format!("{}/{}", node.plan.plan, node.id)
}

/// A command as its row's sort key: a JSON array, so no two commands share one
///
/// # Arguments
///
/// * `command` - The command, its program first
fn command_key(command: &[String]) -> anyhow::Result<String> {
    Ok(serde_json::to_string(command)?)
}

/// Reads a run's row back as the run it keeps
///
/// # Arguments
///
/// * `record` - The row's record
/// * `whose` - What the row is of, for an error
fn decode_run(record: &str, whose: &str) -> anyhow::Result<TestRun> {
    serde_json::from_str(record).map_err(|error| anyhow::anyhow!("test run of {whose}: {error}"))
}

impl<B: Backend> Store<B> {
    /// Keeps a run that ended on its node, over what it kept of the run before, and lets go of
    /// the node's oldest runs past [`KEPT_NODE_RUNS`]
    ///
    /// # Arguments
    ///
    /// * `node` - The node its checkout is on
    /// * `run` - The run, which a listing's summary of is kept
    #[instrument(name = "Store::keep_node_run", skip_all, err(Debug))]
    pub async fn keep_node_run(&self, node: &NodeName, run: &TestRun) -> anyhow::Result<()> {
        // only while its plan is listed, under a lock a removal of it or its project holds
        let _read = self.reading(&node.plan).await;
        self.plan_row(&node.plan).await?;
        // its summary under its own id, in its node's partition
        let key = node_key(node);
        let row = TestRunRow {
            project: node.plan.project.clone(),
            node: key.clone(),
            run: run.id.clone(),
            record: serde_json::to_string(&run.clone().listed())?,
        };
        self.backend.write_test_run(row).await?;
        // the oldest past what a node keeps let go of
        let runs = self.node_runs(node).await?;
        let gone: Vec<RowKey> = runs
            .into_iter()
            .skip(KEPT_NODE_RUNS)
            .map(|run| RowKey::TestRun {
                project: node.plan.project.clone(),
                node: key.clone(),
                run: run.id,
            })
            .collect();
        self.backend.delete_rows(gone).await
    }

    /// A node's runs that ended, newest first
    ///
    /// # Arguments
    ///
    /// * `node` - The node's full name
    #[instrument(name = "Store::node_runs", skip_all, err(Debug))]
    pub async fn node_runs(&self, node: &NodeName) -> anyhow::Result<Vec<TestRun>> {
        // the node's partition, every row decoded, newest first
        let rows = self
            .backend
            .test_runs(&node.plan.project, &node_key(node))
            .await?;
        let mut runs = rows
            .iter()
            .map(|row| decode_run(&row.record, &format!("`{node}`")))
            .collect::<anyhow::Result<Vec<TestRun>>>()?;
        runs.sort_by(|a, b| (b.started_at, &b.id).cmp(&(a.started_at, &a.id)));
        Ok(runs)
    }

    /// Keeps a finished run as its project's last of its command
    ///
    /// # Arguments
    ///
    /// * `run` - The run, which a listing's summary of is kept
    #[instrument(name = "Store::keep_command_run", skip_all, err(Debug))]
    pub async fn keep_command_run(&self, run: &TestRun) -> anyhow::Result<()> {
        // only while its project is registered, under a lock a removal of it holds
        let lock = self.work_lock(&run.project);
        let _work = lock.lock().await;
        if self.project(&run.project).await?.is_none() {
            return Err(NotRegistered(run.project.clone()).into());
        }
        // under its command, in its project's partition
        let row = TestCommandRow {
            project: run.project.clone(),
            command: command_key(&run.command)?,
            record: serde_json::to_string(&run.clone().listed())?,
        };
        self.backend.write_test_command(row).await
    }

    /// Lets go of a project's last runs of some commands
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    /// * `commands` - The commands, each its program first
    #[instrument(name = "Store::drop_command_runs", skip_all, err(Debug))]
    pub async fn drop_command_runs(
        &self,
        project: &str,
        commands: &[Vec<String>],
    ) -> anyhow::Result<()> {
        // each by its full key
        let rows = commands
            .iter()
            .map(|command| {
                Ok(RowKey::TestCommand {
                    project: project.to_string(),
                    command: command_key(command)?,
                })
            })
            .collect::<anyhow::Result<Vec<RowKey>>>()?;
        self.backend.delete_rows(rows).await
    }

    /// A project's last finished run of each command it keeps
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    #[instrument(name = "Store::command_runs", skip_all, err(Debug))]
    pub async fn command_runs(&self, project: &str) -> anyhow::Result<Vec<TestRun>> {
        // the project's partition, every row decoded
        let rows = self.backend.test_commands(project).await?;
        rows.iter()
            .map(|row| decode_run(&row.record, &format!("`{}` in `{project}`", row.command)))
            .collect()
    }

    /// Keeps tests' results on a node, each over the last result of its test, the later of two of
    /// one test standing
    ///
    /// # Arguments
    ///
    /// * `node` - The node the run's checkout is on
    /// * `results` - The results, oldest first
    #[instrument(name = "Store::keep_test_results", skip_all, err(Debug))]
    pub async fn keep_test_results(
        &self,
        node: &NodeName,
        results: Vec<TestResult>,
    ) -> anyhow::Result<()> {
        // only while its plan is listed, under a lock a removal of it or its project holds
        let _read = self.reading(&node.plan).await;
        self.plan_row(&node.plan).await?;
        // a row each, a test told twice kept by its later result
        let key = node_key(node);
        let mut rows: Vec<TestResultRow> = Vec::with_capacity(results.len());
        let mut places = std::collections::HashMap::new();
        for result in results {
            let sort =
                test_result_key(result.leaf(), &result.package, &result.target, &result.test);
            let row = TestResultRow {
                project: node.plan.project.clone(),
                node: key.clone(),
                key: sort.clone(),
                record: serde_json::to_string(&result)?,
            };
            match places.get(&sort) {
                Some(&place) => rows[place] = row,
                None => {
                    places.insert(sort, rows.len());
                    rows.push(row);
                }
            }
        }
        // in bundles a write holds
        for bundle in bundles(rows, |row| row.key.len() + row.record.len()) {
            self.backend.write_test_results(bundle).await?;
        }
        Ok(())
    }

    /// A node's tests' last results, those whose last path segment is one alone if it is named
    ///
    /// # Arguments
    ///
    /// * `node` - The node's full name
    /// * `leaf` - The tests' last path segment, or `None` for every result
    #[instrument(name = "Store::test_results", skip_all, err(Debug))]
    pub async fn test_results(
        &self,
        node: &NodeName,
        leaf: Option<&str>,
    ) -> anyhow::Result<Vec<TestResult>> {
        // the node's partition, or the range of it the segment's results sit in
        let rows = self
            .backend
            .test_results(&node.plan.project, &node_key(node), leaf)
            .await?;
        rows.iter()
            .map(|row| {
                serde_json::from_str(&row.record)
                    .map_err(|error| anyhow::anyhow!("test result of `{node}`: {error}"))
            })
            .collect()
    }
}
