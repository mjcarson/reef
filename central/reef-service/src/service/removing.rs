//! Removing a project, which only an admin may, with its plans and everything else it keeps
//! (C79), or one plan of a project, with everything it keeps (C164)
//!
//! - **Judged before anything is said of it.** Nobody signed in is asked to sign in, and a user
//!   who isn't an admin is refused, whether the project exists or not.
//! - **No fetch runs in its clone while it goes.** The removal holds the project's fetch lock,
//!   so it waits for a fetch under way, and one asked for after finds the project gone.
//! - **What the service holds of it in memory goes too**: its test runs and its commands' last
//!   runs, so a later report of one is refused rather than written back, and its runners'
//!   sessions, each runner's wait for an order woken to find its session gone.
//! - **A plan's removal lets go of what memory holds of it alone**: the runs on its nodes, and the
//!   sessions of the loops held to it, which went with it. Its project's commands' last runs stay,
//!   as their rows do.
//! - **The admins' log keeps who removed it**, since its own history went with it, and every
//!   follower of the project, or of a plan of it, hears that it went.

use reef_api::{Change, PlanRemoved, ProjectRemoved};
use reef_model::PlanName;
use tracing::instrument;

use super::Service;
use super::knowledge::Touched;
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
        // its index dropped with it, then everyone following it told
        self.touched(Touched::ProjectGone(name)).await;
        self.publish(Change::ProjectRemoved {
            project: name.to_string(),
        });
        Ok(ProjectRemoved::Removed(removed))
    }

    /// Removes one plan of a project with everything it keeps, which only an admin may (C164)
    ///
    /// A removal killed partway leaves the plan listed, and removing it again finishes it. A
    /// loop over every plan of its project that holds one of its nodes refuses it, naming its
    /// pane.
    ///
    /// # Arguments
    ///
    /// * `asker` - Who asks
    /// * `plan` - The plan's full name
    #[instrument(name = "Service::remove_plan", skip_all, err(Debug))]
    pub async fn remove_plan(
        &self,
        asker: Asker<'_>,
        plan: &PlanName,
    ) -> anyhow::Result<PlanRemoved> {
        // an admin's to do, judged before anything is said of whether it exists
        is_admin(&self.store.users().await?, asker, "remove a plan")?;
        let removal = self.store.remove_plan(plan).await?;
        let PlanRemoved::Removed(removed) = &removal.removed else {
            return Ok(removal.removed);
        };
        // the runs on its nodes and its loops' sessions with it, then who removed it, then
        // everyone following it told
        self.test_runs.drop_plan(plan);
        let sessions = self.sessions.drop_panes(&plan.project, &removal.panes);
        tracing::info!(
            plan = %plan,
            nodes = removed.nodes,
            loops = removal.panes.len(),
            sessions,
            "removed a plan"
        );
        self.store.keep_plan_removed(&asker.author(), removed).await;
        // its documents taken out of its project's index, then everyone following it told
        self.touched(Touched::PlanGone(plan)).await;
        self.publish(Change::PlanRemoved { plan: plan.clone() });
        Ok(removal.removed)
    }
}
