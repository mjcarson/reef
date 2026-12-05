//! What `reef test --affected` reads (C197): which maps stand for a checkout's commit, and the
//! tests that reach a change's items by reach
//!
//! - **The service picks no tests.** The CLI diffs its own checkout, so it alone knows a
//!   worktree's changes; the service says which maps it keeps and reads reach for the items.
//! - **A commit's own maps first,** else its branches' newest, in the order the CLI names them,
//!   so a commit the post-commit hook never ingested still reads its branch's.
//! - **Reach is read from the commit's index,** kept by its ingest or walked as it is read, as
//!   the code graph's panel reads it.

use std::collections::BTreeSet;

use reef_api::code::{CodeMaps, CoveredItem, MapAt, MapsQuery, ReachingQuery, TestsReaching};
use tracing::instrument;

use super::Service;
use crate::backend::Backend;

impl<B: Backend> Service<B> {
    /// The maps that stand for a commit: its reach where it is ingested, else its first
    /// branch's newest ingested commit's, and the coverage map kept at it, else its first
    /// branch's with one
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    /// * `query` - The commit, and the branches whose maps stand in, in order
    #[instrument(name = "Service::code_maps", skip_all, err(Debug))]
    pub async fn code_maps(&self, project: &str, query: &MapsQuery) -> anyhow::Result<CodeMaps> {
        // refused if the project isn't registered
        self.project_named(project).await?;
        // reach: the commit's own where it is ingested
        let mut reach = None;
        if let Some(sha) = &query.commit
            && let Some(commit) = self.store.code_commit(project, sha).await?
        {
            reach = Some(MapAt {
                commit: commit.commit.sha.clone(),
                branch: None,
                dirty: false,
                at: commit.at,
                tests: 0,
            });
        }
        // else the newest ingested on the first branch that has one
        if reach.is_none() {
            for branch in query.branches.iter().flatten() {
                if let Some(head) = self.store.code_head(project, branch).await? {
                    reach = Some(MapAt {
                        commit: head.commit.commit.sha.clone(),
                        branch: Some(head.branch),
                        dirty: false,
                        at: head.at,
                        tests: 0,
                    });
                    break;
                }
            }
        }
        // coverage: the map at the commit, else the first branch's with one
        let heads = self.store.coverage_heads(project).await?;
        let at_commit = query
            .commit
            .as_ref()
            .and_then(|sha| heads.iter().find(|head| &head.commit == sha));
        let coverage = at_commit
            .or_else(|| {
                query
                    .branches
                    .iter()
                    .find_map(|branch| heads.iter().find(|head| &head.branch == branch))
            })
            .cloned();
        Ok(CodeMaps { reach, coverage })
    }

    /// The tests that reach any of a set of items at an ingested commit, by its tests' reach,
    /// with every test fn of the commit, or `None` if the commit isn't ingested
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    /// * `sha` - The commit's id
    /// * `query` - The items, each by its file and name
    #[instrument(name = "Service::tests_reaching", skip_all, err(Debug))]
    pub async fn tests_reaching(
        &self,
        project: &str,
        sha: &str,
        query: &ReachingQuery,
    ) -> anyhow::Result<Option<TestsReaching>> {
        // refused if the project isn't registered, and none for a commit never ingested
        self.project_named(project).await?;
        let Some(commit) = self.store.code_commit(project, sha).await? else {
            return Ok(None);
        };
        // the commit indexed, its reach kept or walked
        let index = self.code_index(project, &commit).await?;
        // every test fn, by its file then its name, each by its place in the list
        let mut fns: Vec<usize> = (0..index.items.len())
            .filter(|&at| index.items[at].test)
            .collect();
        fns.sort_by(|&a, &b| {
            let (a, b) = (&index.items[a], &index.items[b]);
            (&a.file, &a.item.name).cmp(&(&b.file, &b.item.name))
        });
        let tests: Vec<CoveredItem> = fns
            .iter()
            .map(|&at| CoveredItem {
                file: index.items[at].file.clone(),
                name: index.items[at].item.name.clone(),
            })
            .collect();
        // each item the commit holds, and the tests that reach it
        let mut found = 0;
        let mut reached: BTreeSet<usize> = BTreeSet::new();
        for item in &query.items {
            let Some(at) = index.find(&item.file, &item.name) else {
                continue;
            };
            found += 1;
            reached.extend(index.tests_reaching(at).iter().map(|&(test, _)| test));
            // a test fn asked about reaches itself
            if index.items[at].test {
                reached.insert(at);
            }
        }
        // each by its place among the test fns
        let reaching = fns
            .iter()
            .enumerate()
            .filter(|(_, at)| reached.contains(at))
            .map(|(place, _)| place as u32)
            .collect();
        Ok(Some(TestsReaching {
            commit: sha.to_string(),
            tests,
            reaching,
            found,
        }))
    }
}
