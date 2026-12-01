//! A user's preferences: read and set by the user alone, kept in their own row
//!
//! - **Your own, and nobody else's.** A caller reads and sets only the preferences of the user
//!   their token signs in, so one user's preferences never change how reef works for another.
//!   There is no name to give, so there is none to give wrongly.
//! - **Only keys reef knows,** each with a value it takes ([`preference::check`]), and an
//!   override only for a registered project or a plan it lists. Anything else is refused with
//!   what it takes, and nothing is written.
//! - **Each change names its author** (C89). It keeps who set it and when, and an entry in the
//!   users' log, as every other act on a user does. Setting a value a preference holds already,
//!   or clearing one never set, writes nothing and logs nothing.
//! - **Set for everyone working a project or a plan by an admin** (C151). Only an admin sets or
//!   clears one, judged before anything is said of the project or plan, and only for a project
//!   or a plan, never everything. Every caller reads them all beside their own, with who set
//!   each, and the change is kept in the admins' log.
//! - **Read at a node's start.** The loops' store reads the holder's preferences fresh from their
//!   row at every hold ([`Store::edit_loop`](crate::store::Store::edit_loop)), so nothing here
//!   is cached.

use reef_api::preference;
use reef_api::{Preference, Preferences, Scope, SetPreference, UserAct};
use reef_model::PlanName;
use tracing::instrument;

use super::Service;
use super::users::{Asker, NoUser, is_admin, signed_in_user};
use crate::backend::Backend;
use crate::store::{NotRegistered, Unkeepable};

impl<B: Backend> Service<B> {
    /// Every preference the caller set, their own and each override, and every one set for
    /// everyone working a project or a plan
    ///
    /// # Arguments
    ///
    /// * `asker` - Who asks, whose preferences they are
    #[instrument(name = "Service::preferences", skip_all, err(Debug))]
    pub async fn preferences(&self, asker: Asker<'_>) -> anyhow::Result<Preferences> {
        // only the user signed in has preferences to read
        let me = signed_in_user(asker, "read your preferences")?;
        let mut preferences = self.store.preferences(&me.name).await?;
        // and everyone's beside them, so whatever reads them picks a plan's mode as a hold does
        preferences.everyone = self.everyones_preferences().await?;
        Ok(preferences)
    }

    /// Every preference set for everyone working a project or a plan, project by project
    #[instrument(name = "Service::everyones_preferences", skip_all, err(Debug))]
    async fn everyones_preferences(&self) -> anyhow::Result<Vec<Preference>> {
        let mut everyone = Vec::new();
        // each registered project's, its every plan's then each plan's
        for project in self.store.projects().await? {
            everyone.extend(self.store.everyones_preferences(&project.name).await?);
        }
        Ok(everyone)
    }

    /// Sets one of the caller's preferences, or clears it, or as an admin one for everyone
    /// working a project or a plan, returning every preference they set as it now stands, and
    /// every one set for everyone
    ///
    /// # Arguments
    ///
    /// * `asker` - Who asks, whose preference it is
    /// * `set` - The key, its value or `None` to clear it, where it is set and whether for
    ///   everyone working there
    #[instrument(name = "Service::set_preference", skip_all, err(Debug))]
    pub async fn set_preference(
        &self,
        asker: Asker<'_>,
        set: SetPreference,
    ) -> anyhow::Result<Preferences> {
        // one for everyone working a project or a plan is an admin's to set
        if set.everyone {
            return self.set_everyones_preference(asker, set).await;
        }
        // only the user signed in sets their own
        let me = signed_in_user(asker, "set your preferences")?;
        // a key reef knows, a value it takes, and a project or plan that is there
        preference::check(&set.key, set.value.as_deref()).map_err(Unkeepable)?;
        self.scope_is_there(&set.scope).await?;
        let author = asker.author();
        let Some((preferences, changed)) =
            self.store.set_preference(&me.name, &set, &author).await?
        else {
            // removed since their token was looked up
            return Err(NoUser(me.name.clone()).into());
        };
        // kept in the users' log, unless nothing changed
        if changed {
            let preferred = UserAct::Preferred {
                key: set.key,
                value: set.value,
                scope: set.scope,
            };
            self.store.keep_user_act(&author, &me.name, preferred).await;
        }
        // with everyone's beside them, as a read answers
        Ok(Preferences {
            everyone: self.everyones_preferences().await?,
            ..preferences
        })
    }

    /// Sets a preference for everyone working a project or a plan, or clears it, as an admin,
    /// returning the admin's own preferences and every one set for everyone as they now stand
    ///
    /// # Arguments
    ///
    /// * `asker` - Who asks, who must be an admin
    /// * `set` - The key, its value or `None` to clear it, and the project or plan it is set for
    #[instrument(name = "Service::set_everyones_preference", skip_all, err(Debug))]
    async fn set_everyones_preference(
        &self,
        asker: Asker<'_>,
        set: SetPreference,
    ) -> anyhow::Result<Preferences> {
        // an admin, as the stored rows say, judged before anything is said of the project or plan
        let users = self.store.users().await?;
        is_admin(
            &users,
            asker,
            "set a preference for everyone working a project or a plan",
        )?;
        // a key reef knows, a value it takes, and a project or plan, never everything
        preference::check(&set.key, set.value.as_deref()).map_err(Unkeepable)?;
        if set.scope == Scope::Own {
            return Err(Unkeepable(
                "a preference for everyone is set for a project or a plan: name one".to_string(),
            )
            .into());
        }
        // that is there
        self.scope_is_there(&set.scope).await?;
        let written = self
            .store
            .set_everyones_preference(&set, &asker.author())
            .await?;
        if written.is_none() {
            // removed since it was looked for, which a second look says
            self.scope_is_there(&set.scope).await?;
            anyhow::bail!(
                "{} was removed while `{}` was set for it",
                set.scope,
                set.key
            );
        }
        // the admin's own, and everyone's as they now stand
        self.preferences(asker).await
    }

    /// Refuses an override for a project that isn't registered, or a plan it doesn't list
    ///
    /// # Arguments
    ///
    /// * `scope` - Where a preference is set
    async fn scope_is_there(&self, scope: &Scope) -> anyhow::Result<()> {
        match scope {
            // the user's own is set for everything there is
            Scope::Own => Ok(()),
            // a project that is registered
            Scope::Project { project } => match self.store.project(project).await? {
                Some(_) => Ok(()),
                None => Err(NotRegistered(project.clone()).into()),
            },
            // a plan its project lists, both named as names may be
            Scope::Plan { project, plan } => {
                let plan =
                    PlanName::new(project, plan).map_err(|error| Unkeepable(error.to_string()))?;
                self.listed(&plan).await
            }
        }
    }
}
