//! The service's histories: who made each edit of a node, a page or a project's queue, what it
//! changed and when
//!
//! - **Read where the plan is listed.** A node's or a page's history is read from a listed plan
//!   of a registered project, whether or not the node or page is still in it, so a removed one
//!   still says who removed it. A queue's history is read from a registered project.
//! - **Newest first, a page at a time.** A page holds at most
//!   [`HISTORY_MAX`](reef_api::HISTORY_MAX) entries, and names the cursor onto the older ones
//!   when any are kept. An entry is kept once its write lands, so a write whose history failed
//!   to keep reads as a gap.
//! - **A plan's writes, each with what it changed** (C140). A plan's activity is read from a
//!   listed plan the same way, a page of its writes at a time, each naming what it changed of
//!   every node and page it wrote.
//! - **A plan's writes in a window, and counted** (C142). The timeline's filter reads a page of
//!   the writes within a window, and the calendar counts a plan's node changes by day or by hour
//!   over a window of days in the viewer's time zone, today being the server's clock's day there.
//! - **Every plan's activity filled in from its histories** (C143). reef-serve fills in each
//!   plan's writes from before C119 as it starts, one plan at a time, a plan whose fill-in fails
//!   leaving the rest to go on.

use reef_api::{
    ActivityCounts, ActivityPage, CountsQuery, HistoryPage, HistoryQuery, Worked, WorkedQuery,
};
use reef_model::{NodeName, PlanName};
use std::ops::Range;
use tracing::instrument;

use super::Service;
use super::sessions::now_ms;
use crate::backend::Backend;
use crate::store::{NotListed, NotRegistered};

/// What filling in every plan's activity from its histories came to (C143)
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Filled {
    /// Each plan that kept an entry, with how many it kept
    pub kept: Vec<(PlanName, usize)>,
    /// Each project whose plans couldn't be listed, or plan whose fill-in failed, with why
    pub failed: Vec<(String, String)>,
}

impl Filled {
    /// What it came to, a line a plan that kept an entry or failed, as a server says it
    pub fn lines(&self) -> Vec<String> {
        // each plan that kept any, then each failure
        let kept = self.kept.iter().map(|(plan, kept)| {
            format!("filled in {kept} of `{plan}`'s writes from before C119 from its histories")
        });
        let failed = self
            .failed
            .iter()
            .map(|(what, why)| format!("`{what}`'s activity wasn't filled in: {why}"));
        kept.chain(failed).collect()
    }
}

impl<B: Backend> Service<B> {
    /// Reads a page of a node's history, newest first, a node removed since included
    ///
    /// # Arguments
    ///
    /// * `node` - The node's full name
    /// * `query` - Which page to read
    #[instrument(name = "Service::node_history", skip_all, err(Debug))]
    pub async fn node_history(
        &self,
        node: &NodeName,
        query: &HistoryQuery,
    ) -> anyhow::Result<HistoryPage> {
        // refused if the project isn't registered, or its plan isn't listed
        self.listed(&node.plan).await?;
        self.store.node_history(node, query).await
    }

    /// Reads a page of a plan's writes, newest first, each with what it changed of each of its
    /// nodes and pages (C140)
    ///
    /// # Arguments
    ///
    /// * `plan` - The plan's full name
    /// * `query` - Which page to read
    #[instrument(name = "Service::plan_activity", skip_all, err(Debug))]
    pub async fn plan_activity(
        &self,
        plan: &PlanName,
        query: &HistoryQuery,
    ) -> anyhow::Result<ActivityPage> {
        // refused if the project isn't registered, or its plan isn't listed
        self.listed(plan).await?;
        self.store.plan_activity(plan, query).await
    }

    /// Reads a page of a plan's writes within a window, newest first, each with what it changed
    /// of each of its nodes and pages (C142)
    ///
    /// # Arguments
    ///
    /// * `plan` - The plan's full name
    /// * `query` - Which page to read
    /// * `window` - The window, in milliseconds since the epoch, its start in it and its end not
    #[instrument(name = "Service::plan_activity_within", skip_all, err(Debug))]
    pub async fn plan_activity_within(
        &self,
        plan: &PlanName,
        query: &HistoryQuery,
        window: Range<u64>,
    ) -> anyhow::Result<ActivityPage> {
        // refused if the project isn't registered, or its plan isn't listed
        self.listed(plan).await?;
        self.store.plan_activity_within(plan, query, window).await
    }

    /// Counts a plan's node changes by day or by hour over a window of days in a time zone,
    /// today being the day it is now there (C142)
    ///
    /// # Arguments
    ///
    /// * `plan` - The plan's full name
    /// * `query` - What to count by, in which zone, over which days
    #[instrument(name = "Service::plan_activity_counts", skip_all, err(Debug))]
    pub async fn plan_activity_counts(
        &self,
        plan: &PlanName,
        query: &CountsQuery,
    ) -> anyhow::Result<ActivityCounts> {
        // refused if the project isn't registered, or its plan isn't listed
        self.listed(plan).await?;
        self.store.plan_activity_counts(plan, query, now_ms()).await
    }

    /// The nodes of a plan a user's writes added, and those they took to done, within a span of
    /// days in a time zone, each in the order the plan lists them (C183)
    ///
    /// # Arguments
    ///
    /// * `plan` - The plan's full name
    /// * `query` - Whose writes, in which zone, over which days
    #[instrument(name = "Service::plan_worked", skip_all, err(Debug))]
    pub async fn plan_worked(
        &self,
        plan: &PlanName,
        query: &WorkedQuery,
    ) -> anyhow::Result<Worked> {
        // refused if the project isn't registered, or its plan isn't listed
        self.listed(plan).await?;
        self.store.plan_worked(plan, query).await
    }

    /// The users whose writes a plan's activity holds, by name, the newest writer first (C183)
    ///
    /// # Arguments
    ///
    /// * `plan` - The plan's full name
    #[instrument(name = "Service::plan_authors", skip_all, err(Debug))]
    pub async fn plan_authors(&self, plan: &PlanName) -> anyhow::Result<Vec<String>> {
        // refused if the project isn't registered, or its plan isn't listed
        self.listed(plan).await?;
        self.store.plan_authors(plan).await
    }

    /// Reads a page of one of a plan's own pages' history, newest first, a page taken out since
    /// included
    ///
    /// # Arguments
    ///
    /// * `plan` - The plan's full name
    /// * `path` - The page's path
    /// * `query` - Which page of its history to read
    #[instrument(name = "Service::page_history", skip_all, err(Debug))]
    pub async fn page_history(
        &self,
        plan: &PlanName,
        path: &str,
        query: &HistoryQuery,
    ) -> anyhow::Result<HistoryPage> {
        // refused if the project isn't registered, or its plan isn't listed
        self.listed(plan).await?;
        self.store.page_history(plan, path, query).await
    }

    /// Reads a page of a project's queue's history, newest first
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    /// * `query` - Which page to read
    #[instrument(name = "Service::queue_history", skip_all, err(Debug))]
    pub async fn queue_history(
        &self,
        project: &str,
        query: &HistoryQuery,
    ) -> anyhow::Result<HistoryPage> {
        // a project that isn't registered has no queue
        if self.store.project(project).await?.is_none() {
            return Err(NotRegistered(project.to_string()).into());
        }
        self.store.queue_history(project, query).await
    }

    /// Reads a page of one plan's queue's history, newest first
    ///
    /// # Arguments
    ///
    /// * `plan` - The plan's full name
    /// * `query` - Which page to read
    #[instrument(name = "Service::plan_queue_history", skip_all, err(Debug))]
    pub async fn plan_queue_history(
        &self,
        plan: &PlanName,
        query: &HistoryQuery,
    ) -> anyhow::Result<HistoryPage> {
        // a plan its project lists, of a project that is registered
        let plans = self.plans(&plan.project).await?;
        if !plans.iter().any(|info| info.name == *plan) {
            return Err(NotListed(plan.clone()).into());
        }
        self.store.plan_queue_history(plan, query).await
    }

    /// Reads a page of a project's loops' and sessions' history, newest first
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    /// * `query` - Which page to read
    #[instrument(name = "Service::loop_history", skip_all, err(Debug))]
    pub async fn loop_history(
        &self,
        project: &str,
        query: &HistoryQuery,
    ) -> anyhow::Result<HistoryPage> {
        // a project that isn't registered has no loops
        if self.store.project(project).await?.is_none() {
            return Err(NotRegistered(project.to_string()).into());
        }
        self.store.loop_history(project, query).await
    }

    /// Fills in every plan's activity from its nodes' and pages' histories, for its writes kept
    /// before C119, one plan at a time (C143)
    ///
    /// A project whose plans can't be listed, or a plan whose fill-in fails, is told of in what
    /// it answers, and the rest go on, so this never fails.
    #[instrument(name = "Service::fill_activity", skip_all)]
    pub async fn fill_activity(&self) -> Filled {
        let mut filled = Filled::default();
        // every registered project
        let projects = match self.store.projects().await {
            Ok(projects) => projects,
            Err(error) => {
                filled
                    .failed
                    .push(("every project".to_string(), format!("{error:#}")));
                return filled;
            }
        };
        for project in projects {
            // each plan it lists
            let plans = match self.store.plans(&project.name).await {
                Ok(plans) => plans,
                Err(error) => {
                    filled.failed.push((project.name, format!("{error:#}")));
                    continue;
                }
            };
            for info in plans {
                // each filled in, saying what it kept or why it failed
                match self.store.fill_activity(&info.name).await {
                    Ok(0) => {}
                    Ok(kept) => filled.kept.push((info.name, kept)),
                    Err(error) => filled
                        .failed
                        .push((info.name.to_string(), format!("{error:#}"))),
                }
            }
        }
        filled
    }
}
