//! A project's coverage maps (C196): the items each test ran at a commit, as `reef test --map`
//! found them, kept for each branch's newest map
//!
//! - **A commit's rows are one range** of its project's partition: its own row, keyed by its id,
//!   then a row for each test, keyed by the id, the test's binary's id and its name.
//! - **Its own row is written last,** and says how many test rows it has, so a map written
//!   partway, or cut short, never reads as whole: it reads as none.
//! - **Each branch keeps its newest map.** Keeping one lets go of every other map its branch
//!   kept, a map of a detached HEAD standing for the branch none names.
//! - **Every row read is checked against its full key**, as code's are, and removed with its
//!   project.

use reef_api::Author;
use reef_api::code::{CoverageKept, CoverageMap, CoveredItem, KeptCoverage, MapAt, TestCoverage};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use tracing::instrument;

use super::code::check_id;
use super::{Store, bundles};
use crate::backend::{Backend, RowKey};
use crate::schema::{CodeCoverageRow, coverage_key, coverage_range};

/// A commit's own coverage row: how its map was made, when and by whom it was kept, and how
/// many test rows it has
#[derive(Debug, Serialize, Deserialize)]
struct CoverageHead {
    /// The version of how it was found
    version: u32,
    /// The branch it was made on, or none on a detached HEAD
    #[serde(default, skip_serializing_if = "Option::is_none")]
    branch: Option<String>,
    /// Whether its worktree had changes its commit lacks
    #[serde(default)]
    dirty: bool,
    /// The test run that made it, if one was told
    #[serde(default, skip_serializing_if = "Option::is_none")]
    run: Option<String>,
    /// When it was kept, in milliseconds since the epoch
    at: u64,
    /// Who kept it
    #[serde(default, skip_serializing_if = "Author::is_unknown")]
    author: Author,
    /// How many tests' rows it has
    tests: usize,
}

/// One test's coverage row: its own fn, and the items it ran by file
#[derive(Debug, Default, Serialize, Deserialize)]
struct TestRow {
    /// Its own fn's file and name, where it was found among what it ran
    #[serde(default, skip_serializing_if = "Option::is_none")]
    test_fn: Option<(String, String)>,
    /// The names of the items it ran, by their file
    #[serde(default)]
    ran: BTreeMap<String, Vec<String>>,
}

/// The commit a coverage row's key is of: what comes before its first newline, or all of it
///
/// # Arguments
///
/// * `key` - The row's key
fn commit_of(key: &str) -> &str {
    key.split('\n').next().unwrap_or_default()
}

impl<B: Backend> Store<B> {
    /// Keeps a commit's coverage map over any kept for it before: its tests' rows, then its own,
    /// dropping the rows of tests it no longer has, then lets go of every other map its branch
    /// kept
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    /// * `sha` - The commit's id
    /// * `map` - The map
    /// * `at` - When it is kept, in milliseconds since the epoch
    /// * `author` - Who keeps it
    #[instrument(name = "Store::keep_coverage", skip_all, err(Debug))]
    pub async fn keep_coverage(
        &self,
        project: &str,
        sha: &str,
        map: &CoverageMap,
        at: u64,
        author: &Author,
    ) -> anyhow::Result<CoverageKept> {
        check_id("commit", sha)?;
        // its own row first goes, so nothing reads the map as whole while it is written
        let before: Vec<String> = self
            .backend
            .code_coverage(project, coverage_range(sha))
            .await?
            .into_iter()
            .filter(|row| row.project == project && commit_of(&row.key) == sha)
            .map(|row| row.key)
            .collect();
        let own = coverage_key(sha, None);
        if before.contains(&own) {
            let row = RowKey::CodeCoverage {
                project: project.to_string(),
                key: own.clone(),
            };
            self.backend.delete_rows(vec![row]).await?;
        }
        // each test's row, its items by file, a test sent twice kept once
        let mut tests: BTreeMap<String, TestRow> = BTreeMap::new();
        let mut items = BTreeSet::new();
        for test in &map.tests {
            let (test_fn, ran) = map.items_of(test);
            let row = tests
                .entry(coverage_key(sha, Some((&test.binary, &test.test))))
                .or_default();
            row.test_fn = test_fn.map(|item| (item.file.clone(), item.name.clone()));
            row.ran.clear();
            for item in ran {
                row.ran
                    .entry(item.file.clone())
                    .or_default()
                    .push(item.name.clone());
                items.insert(item);
            }
        }
        let mut rows = Vec::with_capacity(tests.len());
        for (key, row) in &tests {
            rows.push(CodeCoverageRow {
                project: project.to_string(),
                key: key.clone(),
                record: serde_json::to_string(row)?,
            });
        }
        // the rows of tests it no longer has, dropped
        let gone: Vec<RowKey> = before
            .iter()
            .filter(|key| **key != own && !tests.contains_key(key.as_str()))
            .map(|key| RowKey::CodeCoverage {
                project: project.to_string(),
                key: key.clone(),
            })
            .collect();
        // sent in bundles no frame outgrows
        for bundle in bundles(rows, |row| row.key.len() + row.record.len()) {
            self.backend.write_code_coverage(bundle).await?;
        }
        self.delete_all(gone).await?;
        // and last its own, saying how many it has
        let head = CoverageHead {
            version: map.version,
            branch: map.branch.clone(),
            dirty: map.dirty,
            run: map.run.clone(),
            at,
            author: author.clone(),
            tests: tests.len(),
        };
        let row = CodeCoverageRow {
            project: project.to_string(),
            key: own,
            record: serde_json::to_string(&head)?,
        };
        self.backend.write_code_coverage(vec![row]).await?;
        // then its branch's other maps let go of
        self.let_go_coverage(project, sha, map.branch.as_deref())
            .await?;
        Ok(CoverageKept {
            commit: sha.to_string(),
            tests: tests.len(),
            items: items.len(),
        })
    }

    /// A commit's coverage map, if it is kept whole: its own row there, and as many test rows
    /// as it says
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    /// * `sha` - The commit's id
    #[instrument(name = "Store::commit_coverage", skip_all, err(Debug))]
    pub async fn commit_coverage(
        &self,
        project: &str,
        sha: &str,
    ) -> anyhow::Result<Option<KeptCoverage>> {
        // the commit's range, its own row first, each row checked against its full key
        let rows: Vec<CodeCoverageRow> = self
            .backend
            .code_coverage(project, coverage_range(sha))
            .await?
            .into_iter()
            .filter(|row| row.project == project && commit_of(&row.key) == sha)
            .collect();
        let own = coverage_key(sha, None);
        let Some(head) = rows.iter().find(|row| row.key == own) else {
            return Ok(None);
        };
        let head: CoverageHead = serde_json::from_str(&head.record)?;
        // each test's row, its binary and name from its key, its items placed in one table
        let mut items: Vec<CoveredItem> = Vec::new();
        let mut places: HashMap<CoveredItem, u32> = HashMap::new();
        let mut place = |file: &str, name: &str| -> u32 {
            let item = CoveredItem {
                file: file.to_string(),
                name: name.to_string(),
            };
            *places.entry(item.clone()).or_insert_with(|| {
                items.push(item);
                (items.len() - 1) as u32
            })
        };
        let mut tests = Vec::with_capacity(head.tests);
        for row in rows.iter().filter(|row| row.key != own) {
            let mut parts = row.key.splitn(3, '\n').skip(1);
            let (Some(binary), Some(test)) = (parts.next(), parts.next()) else {
                continue;
            };
            let kept: TestRow = serde_json::from_str(&row.record)?;
            let mut ran = Vec::new();
            for (file, names) in &kept.ran {
                ran.extend(names.iter().map(|name| place(file, name)));
            }
            let test_fn = kept.test_fn.as_ref().map(|(file, name)| place(file, name));
            tests.push(TestCoverage {
                binary: binary.to_string(),
                test: test.to_string(),
                test_fn,
                ran,
            });
        }
        // a count short of its own row's is a map cut short, read as none
        if tests.len() != head.tests {
            return Ok(None);
        }
        Ok(Some(KeptCoverage {
            commit: sha.to_string(),
            at: head.at,
            author: head.author,
            map: CoverageMap {
                version: head.version,
                branch: head.branch,
                dirty: head.dirty,
                run: head.run,
                items,
                tests,
            },
        }))
    }

    /// Each coverage map a project keeps, as its own row says it was made, in no set order
    /// (C197)
    ///
    /// Each branch keeps its newest map alone, so the maps are about one a branch.
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    #[instrument(name = "Store::coverage_heads", skip_all, err(Debug))]
    pub async fn coverage_heads(&self, project: &str) -> anyhow::Result<Vec<MapAt>> {
        // the project's rows by their keys alone, the commits' own rows among them
        let owns: BTreeSet<String> = self
            .backend
            .code_coverage_keys(project)
            .await?
            .into_iter()
            .filter(|key| key.project == project && !key.key.contains('\n'))
            .map(|key| key.key)
            .collect();
        // each own row read, one a commit, as it says the map was made
        let mut heads = Vec::with_capacity(owns.len());
        for own in owns {
            let row = self
                .backend
                .code_coverage(project, (own.clone(), format!("{own}\u{1}")))
                .await?
                .into_iter()
                .find(|row| row.project == project && row.key == own);
            let Some(row) = row else {
                continue;
            };
            let head: CoverageHead = serde_json::from_str(&row.record)?;
            heads.push(MapAt {
                commit: own,
                branch: head.branch,
                dirty: head.dirty,
                at: head.at,
                tests: head.tests,
            });
        }
        Ok(heads)
    }

    /// Lets go of every map of a project that a branch kept, but one commit's, returning the
    /// commits let go of
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    /// * `keep` - The commit whose map is kept
    /// * `branch` - The branch, or none for maps made on a detached HEAD
    #[instrument(name = "Store::let_go_coverage", skip_all, err(Debug))]
    pub async fn let_go_coverage(
        &self,
        project: &str,
        keep: &str,
        branch: Option<&str>,
    ) -> anyhow::Result<BTreeSet<String>> {
        // every row of the project, read by its key alone, grouped by its commit
        let mut commits: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for key in self.backend.code_coverage_keys(project).await? {
            if key.project == project && commit_of(&key.key) != keep {
                commits
                    .entry(commit_of(&key.key).to_string())
                    .or_default()
                    .push(key.key);
            }
        }
        // each other commit whose own row names the branch goes, every row of it
        let mut gone = BTreeSet::new();
        let mut rows = Vec::new();
        for (sha, keys) in commits {
            let own = coverage_key(&sha, None);
            let head = self
                .backend
                .code_coverage(project, (own.clone(), format!("{own}\u{1}")))
                .await?
                .into_iter()
                .find(|row| row.project == project && row.key == own);
            // a map whose own row is gone was cut short, and goes too
            let theirs = match head {
                Some(row) => serde_json::from_str::<CoverageHead>(&row.record)
                    .map(|head| head.branch.as_deref() == branch)
                    .unwrap_or(true),
                None => true,
            };
            if theirs {
                gone.insert(sha);
                rows.extend(keys.into_iter().map(|key| RowKey::CodeCoverage {
                    project: project.to_string(),
                    key,
                }));
            }
        }
        self.delete_all(rows).await?;
        Ok(gone)
    }

    /// The keys of every coverage row of a project's code, for its removal
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    pub(super) async fn coverage_keys(&self, project: &str) -> anyhow::Result<Vec<RowKey>> {
        // the project's partition, read by its keys alone, the project's own only
        let keys = self.backend.code_coverage_keys(project).await?;
        Ok(keys
            .into_iter()
            .filter(|key| key.project == project)
            .map(|key| RowKey::CodeCoverage {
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
        assert_eq!(commit_of("7a66\nfixture\ntests::adds"), "7a66");
    }
}
