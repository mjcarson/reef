//! A project's tests' reach (C195): each test fn's reach at the commits that are a branch's
//! newest, kept by the ingest that made them so
//!
//! - **A commit's rows are one range** of its project's partition: its own row, keyed by its id,
//!   then a row for each test fn, keyed by the id, the test's file and its name.
//! - **Its own row is written last,** and says how many test rows it has, so a reach written
//!   partway, or cut short, never reads as whole: it reads as none, and is walked again.
//! - **Only a branch's newest commit keeps its reach.** Letting the others go keeps a project's
//!   partition to a few commits'.
//! - **Every row read is checked against its full key**, as code's are, and removed with its
//!   project.

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use tracing::instrument;

use super::code::check_id;
use super::{Store, bundles};
use crate::backend::{Backend, RowKey};
use crate::code_graph::{KeptReach, TestReach};
use crate::schema::{CodeReachRow, reach_key, reach_range};

/// A commit's own reach row: the versions its reach was walked at, and how many test rows it has
#[derive(Debug, Serialize, Deserialize)]
struct ReachHead {
    /// The walk's version
    version: u32,
    /// The resolver's version of the edges it was walked over
    edges: u32,
    /// How many test fns' rows it has
    tests: usize,
}

/// The commit a reach row's key is of: what comes before its first newline, or all of it
///
/// # Arguments
///
/// * `key` - The row's key
fn commit_of(key: &str) -> &str {
    key.split('\n').next().unwrap_or_default()
}

impl<B: Backend> Store<B> {
    /// Keeps a commit's tests' reach over any kept for it before: its test fns' rows, then its
    /// own, dropping the rows of test fns it no longer has
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    /// * `sha` - The commit's id
    /// * `kept` - The commit's reach
    #[instrument(name = "Store::keep_reach", skip_all, err(Debug))]
    pub async fn keep_reach(
        &self,
        project: &str,
        sha: &str,
        kept: &KeptReach,
    ) -> anyhow::Result<()> {
        check_id("commit", sha)?;
        // its own row first goes, so nothing reads the reach as whole while it is written
        let (start, end) = reach_range(sha);
        let before: Vec<String> = self
            .backend
            .code_reach(project, (start, end))
            .await?
            .into_iter()
            .filter(|row| row.project == project && commit_of(&row.key) == sha)
            .map(|row| row.key)
            .collect();
        let own = reach_key(sha, None);
        if before.contains(&own) {
            let row = RowKey::CodeReach {
                project: project.to_string(),
                key: own.clone(),
            };
            self.backend.delete_rows(vec![row]).await?;
        }
        // each test fn's row, its record its reached items by file
        let mut rows = Vec::with_capacity(kept.tests.len());
        for test in &kept.tests {
            rows.push(CodeReachRow {
                project: project.to_string(),
                key: reach_key(sha, Some((&test.file, &test.name))),
                record: serde_json::to_string(&test.reached)?,
            });
        }
        // the rows of test fns it no longer has, dropped
        let written: BTreeSet<&str> = rows.iter().map(|row| row.key.as_str()).collect();
        let gone: Vec<RowKey> = before
            .iter()
            .filter(|key| **key != own && !written.contains(key.as_str()))
            .map(|key| RowKey::CodeReach {
                project: project.to_string(),
                key: key.clone(),
            })
            .collect();
        // sent in bundles no frame outgrows
        for bundle in bundles(rows, |row| row.key.len() + row.record.len()) {
            self.backend.write_code_reach(bundle).await?;
        }
        self.delete_all(gone).await?;
        // and last its own, saying how many it has
        let head = ReachHead {
            version: kept.version,
            edges: kept.edges,
            tests: kept.tests.len(),
        };
        let row = CodeReachRow {
            project: project.to_string(),
            key: own,
            record: serde_json::to_string(&head)?,
        };
        self.backend.write_code_reach(vec![row]).await
    }

    /// A commit's tests' reach, if it is kept whole: its own row there, and as many test rows
    /// as it says
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    /// * `sha` - The commit's id
    #[instrument(name = "Store::commit_reach", skip_all, err(Debug))]
    pub async fn commit_reach(
        &self,
        project: &str,
        sha: &str,
    ) -> anyhow::Result<Option<KeptReach>> {
        // the commit's range, its own row first, each row checked against its full key
        let rows: Vec<CodeReachRow> = self
            .backend
            .code_reach(project, reach_range(sha))
            .await?
            .into_iter()
            .filter(|row| row.project == project && commit_of(&row.key) == sha)
            .collect();
        let own = reach_key(sha, None);
        let Some(head) = rows.iter().find(|row| row.key == own) else {
            return Ok(None);
        };
        let head: ReachHead = serde_json::from_str(&head.record)?;
        // each test fn's row, its file and name from its key
        let mut tests = Vec::with_capacity(head.tests);
        for row in rows.iter().filter(|row| row.key != own) {
            let mut parts = row.key.splitn(3, '\n').skip(1);
            let (Some(file), Some(name)) = (parts.next(), parts.next()) else {
                continue;
            };
            let reached: BTreeMap<String, Vec<(String, u32)>> = serde_json::from_str(&row.record)?;
            tests.push(TestReach {
                file: file.to_string(),
                name: name.to_string(),
                reached,
            });
        }
        // a count short of its own row's is a reach cut short, read as none
        if tests.len() != head.tests {
            return Ok(None);
        }
        Ok(Some(KeptReach {
            version: head.version,
            edges: head.edges,
            tests,
        }))
    }

    /// Lets go of the reach of every commit of a project but those named, returning the commits
    /// let go of
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    /// * `keep` - The commits whose reach is kept
    #[instrument(name = "Store::let_go_reach", skip_all, err(Debug))]
    pub async fn let_go_reach(
        &self,
        project: &str,
        keep: &BTreeSet<String>,
    ) -> anyhow::Result<BTreeSet<String>> {
        // every row of a commit not kept, read by its key alone
        let mut gone = BTreeSet::new();
        let rows: Vec<RowKey> = self
            .backend
            .code_reach_keys(project)
            .await?
            .into_iter()
            .filter(|key| key.project == project && !keep.contains(commit_of(&key.key)))
            .map(|key| {
                gone.insert(commit_of(&key.key).to_string());
                RowKey::CodeReach {
                    project: key.project,
                    key: key.key,
                }
            })
            .collect();
        self.delete_all(rows).await?;
        Ok(gone)
    }

    /// The keys of every reach row of a project's code, for its removal
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    pub(super) async fn reach_keys(&self, project: &str) -> anyhow::Result<Vec<RowKey>> {
        // the project's partition, read by its keys alone, the project's own only
        let keys = self.backend.code_reach_keys(project).await?;
        Ok(keys
            .into_iter()
            .filter(|key| key.project == project)
            .map(|key| RowKey::CodeReach {
                project: key.project,
                key: key.key,
            })
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::commit_of;

    /// A row's commit is its key's first line, the commit's own row its key whole
    #[test]
    fn a_rows_commit_is_its_keys_first_line() {
        assert_eq!(commit_of("7a66"), "7a66");
        assert_eq!(commit_of("7a66\nsrc/lib.rs\ntests::works"), "7a66");
    }
}
