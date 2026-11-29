//! Removing a project, which only an admin may, with its plans and everything else it keeps
//! (C79)
//!
//! - **Judged before anything is said of it.** Nobody signed in is asked to sign in, and a user
//!   who isn't an admin is refused, whether the project exists or not.
//! - **No fetch runs in its clone while it goes.** The removal holds the project's fetch lock,
//!   so it waits for a fetch under way, and one asked for after finds the project gone.
//! - **What the service holds of it in memory goes too**: its test runs and its commands' last
//!   runs, so a later report of one is refused rather than written back, and its runners'
//!   sessions, each runner's wait for an order woken to find its session gone.
//! - **The admins' log keeps who removed it**, since its own history went with it, and every
//!   follower of the project or of a plan of it hears that it went.

use reef_api::{Change, ProjectRemoved};
use tracing::instrument;

use super::Service;
use super::users::{Asker, is_admin};
use crate::backend::Backend;

impl<B: Backend> Service<B> {
    /// Removes a project with its plans and everything else it keeps, and a remote project's
    /// clone with it, which only an admin may
    ///
    /// A removal killed partway leaves the project listed, and removing it again finishes it.
    ///
    /// # Arguments
    ///
    /// * `asker` - Who asks
    /// * `name` - The project's name
    #[instrument(name = "Service::remove_project", skip_all, err(Debug))]
    pub async fn remove_project(
        &self,
        asker: Asker<'_>,
        name: &str,
    ) -> anyhow::Result<ProjectRemoved> {
        // an admin's to do, judged before anything is said of whether it exists
        is_admin(&self.store.users().await?, asker, "remove a project")?;
        // no fetch of its clone while it goes, one under way let finish first
        let lock = self.fetch_lock(name);
        let _fetching = lock.lock().await;
        // its test runs let go of first, so a report of one is refused rather than kept again
        self.test_runs.drop_project(name);
        let Some(removed) = self
            .store
            .remove_project(name, self.clones.as_deref())
            .await?
        else {
            return Ok(ProjectRemoved::NoSuchProject);
        };
        // its runners' sessions with it, then who removed it, then everyone following it told
        let sessions = self.sessions.drop_project(name);
        tracing::info!(
            project = name,
            plans = removed.plans.len(),
            nodes = removed.nodes,
            sessions,
            "removed a project"
        );
        self.store
            .keep_project_removed(&asker.author(), &removed)
            .await;
        self.publish(Change::ProjectRemoved {
            project: name.to_string(),
        });
        Ok(ProjectRemoved::Removed(removed))
    }
}
