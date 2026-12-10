//! What the service lets go of once nothing uses it (C214): the sessions past their bound, and
//! the branches' code indexes no search has used for a while
//!
//! - **Swept on a timer.** A server runs [`Service::let_go_unused_every`] beside its routes, which
//!   sweeps every [`LET_GO_EVERY`], so a server nobody asks anything of still lets go.
//! - **Each session let go is a [`Change::SessionChanged`]**, so the app reads its project's
//!   sessions again and finds it gone.
//! - **What a sweep let go of is logged,** once it let go of anything.

use reef_api::Change;
use std::time::Duration;
use tokio::time::MissedTickBehavior;
use tracing::{info, instrument};

use super::Service;
use super::sessions::now_ms;
use crate::backend::Backend;

/// How often a server sweeps for what nothing uses
pub const LET_GO_EVERY: Duration = Duration::from_secs(60);

/// What one sweep let go of
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct LetGo {
    /// Each session let go, by its project and id
    pub sessions: Vec<(String, String)>,
    /// Each branch's code index let go, by its project and branch
    pub code_indexes: Vec<(String, String)>,
}

impl LetGo {
    /// Whether the sweep let go of nothing
    pub fn is_empty(&self) -> bool {
        self.sessions.is_empty() && self.code_indexes.is_empty()
    }
}

impl<B: Backend> Service<B> {
    /// Lets go of what nothing uses as of a time: each session past its bound, and each
    /// branch's code index no search has used for a while
    ///
    /// # Arguments
    ///
    /// * `now` - The time, in milliseconds since the epoch
    #[instrument(name = "Service::let_go_unused", skip_all)]
    pub fn let_go_unused(&self, now: u64) -> LetGo {
        // the sessions, each told to the change stream so the app finds it gone
        let sessions = self.sessions.let_go_idle(now);
        for (project, session) in &sessions {
            self.publish(Change::SessionChanged {
                project: project.clone(),
                session: session.clone(),
            });
        }
        // and the code indexes, whose memory goes once the last request holding one is done
        let code_indexes = self.code_search.let_go_unused(now);
        LetGo {
            sessions,
            code_indexes,
        }
    }

    /// Lets go of what nothing uses every [`LET_GO_EVERY`], never returning, as a server runs
    /// it beside its routes
    pub async fn let_go_unused_every(&self) {
        // a slow sweep delays the next rather than bunching them up
        let mut every = tokio::time::interval(LET_GO_EVERY);
        every.set_missed_tick_behavior(MissedTickBehavior::Delay);
        loop {
            every.tick().await;
            let gone = self.let_go_unused(now_ms());
            // said only when it let go of something, so an idle server's sweeps say nothing
            if !gone.is_empty() {
                info!(
                    sessions = gone.sessions.len(),
                    code_indexes = ?gone.code_indexes,
                    "let go of what nothing used"
                );
            }
        }
    }
}
