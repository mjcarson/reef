//! Keeping each test fn's reach (C195): walked once a commit's edges are put, after the ingest
//! has its answer, and kept for each branch's newest commit
//!
//! - **Kept after the ingest answers.** The route that puts a commit's edges counts a keep as
//!   pending ([`Service::reach_pending`]), then keeps its reach in a task of its own, so the
//!   post-commit hook waits on none of it. [`Service::reach_settled`] waits for every keep
//!   pending.
//! - **Only a branch's newest commit keeps its reach,** and keeping one lets go of every commit's
//!   that is no branch's newest any more, so a project keeps a few commits'.
//! - **One keep at a time for each project,** so letting go never races a keep of another
//!   commit.
//! - **Walked with the commit's index,** which the code graph reads too, so a keep warms the
//!   graph and the panel of the commit an ingest just made newest.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Instant;
use tokio::sync::watch;
use tracing::{info, instrument};

use super::Service;
use crate::backend::Backend;
use crate::code_graph::{KeptReach, REACH_VERSION};
use crate::store::NoCode;

/// What keeping reach holds between ingests: each project's lock, and how many keeps are still
/// pending or running
#[derive(Debug)]
pub(crate) struct ReachKeeping {
    /// Each project's lock, held while its reach is kept or let go of
    locks: Mutex<HashMap<String, Arc<tokio::sync::Mutex<()>>>>,
    /// How many keeps are pending or running, which [`Service::reach_settled`] waits on
    pending: watch::Sender<usize>,
}

impl Default for ReachKeeping {
    /// No lock taken yet, and no keep pending
    fn default() -> Self {
        ReachKeeping {
            locks: Mutex::new(HashMap::new()),
            pending: watch::Sender::new(0),
        }
    }
}

impl ReachKeeping {
    /// A project's lock, made the first time it is asked for
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    fn lock_of(&self, project: &str) -> Arc<tokio::sync::Mutex<()>> {
        self.locks
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .entry(project.to_string())
            .or_default()
            .clone()
    }
}

/// One keep of a commit's reach, counted as pending until it is dropped
#[derive(Debug)]
pub struct PendingReach {
    /// The count it is one of
    pending: watch::Sender<usize>,
}

impl Drop for PendingReach {
    /// Counts the keep as no longer pending
    fn drop(&mut self) {
        self.pending
            .send_modify(|pending| *pending = pending.saturating_sub(1));
    }
}

/// What a keep of a commit's reach kept: how many test fns, and the items they reach in all
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReachKept {
    /// The test fns whose reach it kept
    pub tests: usize,
    /// The items they reach in all, an item counted once for each test reaching it
    pub pairs: usize,
}

impl<B: Backend> Service<B> {
    /// Counts a keep of reach as pending until the guard it answers is dropped, so
    /// [`Service::reach_settled`] waits for it; taken before the keep's task is started
    pub fn reach_pending(&self) -> PendingReach {
        self.reach.pending.send_modify(|pending| *pending += 1);
        PendingReach {
            pending: self.reach.pending.clone(),
        }
    }

    /// Waits until no keep of reach is pending or running
    pub async fn reach_settled(&self) {
        let mut pending = self.reach.pending.subscribe();
        // the sender lives as long as the service, so the wait ends only when none is pending
        let _ = pending.wait_for(|pending| *pending == 0).await;
    }

    /// Keeps a commit's tests' reach if it is a branch's newest, walked from its index, then
    /// lets go of the reach of every commit that is no branch's newest, answering what it kept,
    /// or `None` if it kept nothing
    ///
    /// A reach kept already at this walk's and the commit's edges' versions is kept as it is.
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    /// * `sha` - The commit's id
    #[instrument(name = "Service::keep_reach", skip_all, fields(project = %project, sha = %sha), err(Debug))]
    pub async fn keep_reach(&self, project: &str, sha: &str) -> anyhow::Result<Option<ReachKept>> {
        // one keep at a time for each project
        let lock = self.reach.lock_of(project);
        let _held = lock.lock().await;
        let started = Instant::now();
        // only a branch's newest commit keeps its reach
        let heads = self.store.code_heads(project).await?;
        let kept = match heads.contains(sha) {
            true => self.walk_and_keep(project, sha).await?,
            false => None,
        };
        // and the reach of every commit no branch has as its newest goes
        let gone = self.store.let_go_reach(project, &heads).await?;
        if let Some(kept) = kept {
            info!(
                tests = kept.tests,
                pairs = kept.pairs,
                let_go = gone.len(),
                ms = started.elapsed().as_millis() as u64,
                "kept a commit's tests' reach"
            );
        }
        Ok(kept)
    }

    /// Walks a commit's tests' reach from its index and keeps it, unless it is kept already at
    /// this walk's and its edges' versions
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    /// * `sha` - The commit's id
    async fn walk_and_keep(&self, project: &str, sha: &str) -> anyhow::Result<Option<ReachKept>> {
        // the commit, and its edges' version, which a commit with none has no reach to keep
        let commit = self.store.code_commit(project, sha).await?.ok_or_else(|| {
            NoCode(format!(
                "commit {sha} isn't ingested in project `{project}`"
            ))
        })?;
        let modules: HashMap<String, String> = commit
            .commit
            .files
            .iter()
            .map(|file| (file.path.clone(), file.module.clone()))
            .collect();
        let edges = match self.graph(project, sha, &modules).await {
            Ok(graph) => graph.version(),
            Err(error) if error.is::<NoCode>() => return Ok(None),
            Err(error) => return Err(error),
        };
        // its index, whose reach is read from the store if kept there, else walked
        let index = self.code_index(project, &commit).await?;
        // and what its values do, built off the hook, so a value's first graph needn't (C210)
        let built = index.clone();
        tokio::task::spawn_blocking(move || {
            built.chains();
        })
        .await?;
        let reach = index.reach();
        let kept = ReachKept {
            tests: reach.tests(),
            pairs: reach.pairs(),
        };
        if reach.kept_at() == Some(edges) {
            return Ok(Some(kept));
        }
        let kept_reach = KeptReach {
            version: REACH_VERSION,
            edges,
            tests: reach.kept(&index),
        };
        self.store.keep_reach(project, sha, &kept_reach).await?;
        Ok(Some(kept))
    }
}
