//! The service's coverage maps (C196): what `reef test --map` found each test ran at a commit,
//! kept for each branch's newest map, and read back
//!
//! - **The service runs nothing.** The CLI ran the tests under coverage in its own checkout and
//!   placed what each ran in the items its worktree reads, so a map is kept as it is sent.
//! - **A map whose places point past its items is refused** whole, rather than kept short.

use reef_api::Author;
use reef_api::code::{CoverageKept, CoverageMap, KeptCoverage};
use tracing::instrument;

use super::Service;
use super::sessions::now_ms;
use crate::backend::Backend;
use crate::store::Unkeepable;

impl<B: Backend> Service<B> {
    /// Keeps a commit's coverage map, letting go of the map its branch kept before
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    /// * `sha` - The commit's id
    /// * `map` - The map
    /// * `author` - Who keeps it
    #[instrument(name = "Service::keep_coverage", skip_all, err(Debug))]
    pub async fn keep_coverage(
        &self,
        project: &str,
        sha: &str,
        map: &CoverageMap,
        author: &Author,
    ) -> anyhow::Result<CoverageKept> {
        // refused if the project isn't registered, or a test names an item the map lacks
        self.project_named(project).await?;
        let items = map.items.len();
        let outside = map.tests.iter().find(|test| {
            test.test_fn
                .iter()
                .chain(&test.ran)
                .any(|place| *place as usize >= items)
        });
        if let Some(test) = outside {
            return Err(Unkeepable(format!(
                "test `{} {}` names an item past the map's {items}",
                test.binary, test.test
            ))
            .into());
        }
        self.store
            .keep_coverage(project, sha, map, now_ms(), author)
            .await
    }

    /// A commit's coverage map, or `None` if none is kept whole
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    /// * `sha` - The commit's id
    #[instrument(name = "Service::commit_coverage", skip_all, err(Debug))]
    pub async fn commit_coverage(
        &self,
        project: &str,
        sha: &str,
    ) -> anyhow::Result<Option<KeptCoverage>> {
        // refused if the project isn't registered
        self.project_named(project).await?;
        self.store.commit_coverage(project, sha).await
    }
}
