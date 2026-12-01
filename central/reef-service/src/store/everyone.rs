//! The preferences an admin sets for everyone working a project or one plan of it (C151)
//!
//! - **A row for a project's every plan and one for each plan,** in the project's partition of
//!   [`EveryonePreferencesRow`], sorted by plan, the project's every plan's under [`EVERY_PLAN`].
//!   Each row keeps every preference set there, so one is set or cleared by one write.
//! - **Written under the registrations' lock,** which a project's or a plan's removal holds
//!   throughout, so the project and plan are checked as listed under it and nothing is written
//!   back into one going. Each write is over the version read, `if_absent` for a first.
//! - **Kept in the admins' log.** A change is an entry in the users' subject, beside the acts on
//!   users and the removals of projects and plans, so `reef user log` and the account page say
//!   who made it.
//! - **Gone with their project or plan.** A removal deletes the rows with its plans' other
//!   settings, its branches and docs ([`removing`](super::removing)).

use reef_api::{Author, Edited, Preference, Preferences, Scope, SetPreference};
use serde::{Deserialize, Serialize};
use tracing::instrument;

use super::Store;
use super::history::Pending;
use super::work::now_ms;
use crate::backend::{Backend, Expect, Written};
use crate::schema::{EVERY_PLAN, EveryonePreferencesRow, SERVER_PROJECT, USERS_SUBJECT};

/// What a row of the preferences set for everyone keeps, as JSON
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct Kept {
    /// Every preference set there for everyone, by key
    #[serde(default)]
    set: Vec<Preference>,
}

/// The project a scope names, and the plan its row is kept under within it, or `None` for a
/// user's own, which is never set for everyone
///
/// # Arguments
///
/// * `scope` - Where a preference is set
fn row_of(scope: &Scope) -> Option<(&str, &str)> {
    match scope {
        Scope::Own => None,
        // a project's every plan, under the name no plan has
        Scope::Project { project } => Some((project, EVERY_PLAN)),
        Scope::Plan { project, plan } => Some((project, plan)),
    }
}

/// Reads what a row keeps
///
/// # Arguments
///
/// * `row` - The row
fn kept_of(row: &EveryonePreferencesRow) -> anyhow::Result<Kept> {
    serde_json::from_str(&row.record).map_err(|error| {
        anyhow::anyhow!(
            "the preferences for everyone working `{}/{}` don't read as JSON: {error}",
            row.project,
            row.plan
        )
    })
}

impl<B: Backend> Store<B> {
    /// Every preference an admin set for everyone working a project or one of its plans, the
    /// project's every plan's first, then each plan's by name
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    #[instrument(name = "Store::everyones_preferences", skip_all, err(Debug))]
    pub async fn everyones_preferences(&self, project: &str) -> anyhow::Result<Vec<Preference>> {
        // the project's own partition
        let rows = self.backend.everyone_preferences(project).await?;
        let mut set = Vec::new();
        for row in rows {
            // a row of another project whose key hashed the same is a collision, not its own
            anyhow::ensure!(
                row.project == project,
                "the preferences for everyone working `{}` were stored where `{project}`'s are: \
                 their partition keys' hashes collide",
                row.project
            );
            set.extend(kept_of(&row)?.set);
        }
        Ok(set)
    }

    /// A user's preferences for work in a project: their own, read fresh from their row, and
    /// those set for everyone working the project or its plans
    ///
    /// # Arguments
    ///
    /// * `user` - The user's name, or `None` for nobody, who has none of their own
    /// * `project` - The project the work is in
    #[instrument(name = "Store::preferences_in", skip_all, err(Debug))]
    pub async fn preferences_in(
        &self,
        user: Option<&str>,
        project: &str,
    ) -> anyhow::Result<Preferences> {
        // the user's own, then everyone's beside them
        let mut preferences = match user {
            Some(name) => self.preferences(name).await?,
            None => Preferences::default(),
        };
        preferences.everyone = self.everyones_preferences(project).await?;
        Ok(preferences)
    }

    /// Sets a preference for everyone working a project or a plan, or clears it, answering
    /// every preference set for everyone working the project as they now stand and whether
    /// anything changed, or `None` where the project isn't registered or the plan isn't listed
    ///
    /// Whoever may set it, and the key and value, are judged before this is called. It is
    /// written under the registrations' lock, over the version read, and a change is kept in the
    /// admins' log.
    ///
    /// # Arguments
    ///
    /// * `set` - What to set or clear, and the project or plan it is set for
    /// * `author` - Who sets it
    #[instrument(name = "Store::set_everyones_preference", skip_all, err(Debug))]
    pub async fn set_everyones_preference(
        &self,
        set: &SetPreference,
        author: &Author,
    ) -> anyhow::Result<Option<(Vec<Preference>, bool)>> {
        // a project or a plan, never a user's own
        let Some((project, plan)) = row_of(&set.scope) else {
            anyhow::bail!("a preference for everyone is set for a project or a plan");
        };
        // one registration or removal at a time, so the project and plan stay listed until it
        // is written
        let _registering = self.projects.lock().await;
        if self.project(project).await?.is_none() {
            return Ok(None);
        }
        if plan != EVERY_PLAN
            && !self
                .plan_rows_of(project)
                .await?
                .iter()
                .any(|row| row.name == plan)
        {
            return Ok(None);
        }
        // the row as it stands, if there is one
        let stored = self
            .backend
            .everyone_preferences(project)
            .await?
            .into_iter()
            .find(|row| row.project == project && row.plan == plan);
        let kept = match &stored {
            Some(row) => kept_of(row)?,
            None => Kept::default(),
        };
        // set or cleared among everyone's, and a set to what it holds, or a clear of one never
        // set, writes nothing
        let mut preferences = Preferences {
            set: Vec::new(),
            everyone: kept.set,
        };
        let for_everyone = SetPreference {
            everyone: true,
            ..set.clone()
        };
        if !preferences.apply(&for_everyone, now_ms(), author) {
            return Ok(Some((self.everyones_preferences(project).await?, false)));
        }
        // written over the version read, or where none is yet
        let (version, expect) = match &stored {
            Some(row) => (row.version + 1, Expect::Version(row.version)),
            None => (1, Expect::Absent),
        };
        let kept = Kept {
            set: preferences.everyone,
        };
        let row = EveryonePreferencesRow {
            project: project.to_string(),
            plan: plan.to_string(),
            version,
            record: serde_json::to_string(&kept)?,
        };
        match self.backend.write_everyone_preferences(row, expect).await? {
            Written::Applied => (),
            // every write takes the registrations' lock, so this is another process's
            Written::Refused(refusal) => anyhow::bail!(
                "`{}` wasn't set for everyone working {}: {refusal:?}",
                set.key,
                set.scope
            ),
        }
        // kept in the admins' log, beside the acts on users
        let pending = Pending {
            subject: USERS_SUBJECT.to_string(),
            version: None,
            edits: vec![Edited::PreferredForEveryone {
                key: set.key.clone(),
                value: set.value.clone(),
                scope: set.scope.clone(),
            }],
            went_done: false,
        };
        self.keep_edits(SERVER_PROJECT, author, false, vec![pending])
            .await;
        Ok(Some((self.everyones_preferences(project).await?, true)))
    }
}
