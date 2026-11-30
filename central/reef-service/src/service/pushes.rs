//! A remote project fetched on a push (C78): its push secret, and the deliveries its forge's
//! webhook signs with it
//!
//! - **A project keeps one secret, or none.** Making one replaces any made before, shown once,
//!   and removing it refuses every delivery after. Either is the user's who registered the
//!   project, or an admin's, so nobody else can break its forge's webhook.
//! - **A secret is written under the project's fetch lock**, so a fetch running meanwhile, which
//!   writes the same row, never meets a version it didn't read.
//! - **A delivery is judged before anything is said of the project.** A project that isn't
//!   registered, a local one, one with no secret and a delivery its secret didn't sign are all
//!   one refusal, [`Unsigned`], so a caller who isn't signed in can't tell which projects there
//!   are.
//! - **Any delivery the secret signed fetches the project**, a forge's ping and a push to a
//!   branch no plan follows included, as [`Service::fetch`] does, so every plan reads its
//!   branch's tip once its forge says something was pushed.

use reef_api::{Fetched, PushSecret, paths};
use tracing::instrument;

use super::{Asker, NotAllowed, NotSignedIn, Service};
use crate::backend::Backend;
use crate::push::{self, Signature};
use crate::store::NotRegistered;

/// A delivery to a push webhook that the project's push secret didn't sign, or for a project
/// that has none
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unsigned(pub String);

impl std::fmt::Display for Unsigned {
    /// Says the delivery wasn't signed with the project's push secret
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "this delivery to `{}`'s push webhook isn't signed with a push secret it keeps",
            self.0
        )
    }
}

impl std::error::Error for Unsigned {}

impl<B: Backend> Service<B> {
    /// Makes a remote project a new push secret, replacing any made before
    ///
    /// # Arguments
    ///
    /// * `name` - The project's name
    /// * `asker` - Who asks: the user who registered the project, or an admin
    #[instrument(name = "Service::make_push_secret", skip_all, err(Debug))]
    pub async fn make_push_secret(
        &self,
        name: &str,
        asker: Asker<'_>,
    ) -> anyhow::Result<PushSecret> {
        // a new secret, kept in place of the old if the asker may set it
        let secret = push::new_secret()?;
        self.set_push_secret(name, Some(secret.clone()), asker)
            .await
            .map(|before| match before {
                Some(before) => PushSecret::Made {
                    secret,
                    path: paths::push(name),
                    replaced: before.is_some(),
                },
                None => PushSecret::Local,
            })
    }

    /// Removes a remote project's push secret, so its webhook refuses every delivery
    ///
    /// # Arguments
    ///
    /// * `name` - The project's name
    /// * `asker` - Who asks: the user who registered the project, or an admin
    #[instrument(name = "Service::remove_push_secret", skip_all, err(Debug))]
    pub async fn remove_push_secret(
        &self,
        name: &str,
        asker: Asker<'_>,
    ) -> anyhow::Result<PushSecret> {
        // no secret, if the asker may take it away
        self.set_push_secret(name, None, asker)
            .await
            .map(|before| match before {
                Some(before) => PushSecret::Removed {
                    was_set: before.is_some(),
                },
                None => PushSecret::Local,
            })
    }

    /// Keeps a remote project's push secret, or none, and returns the one it kept before, or
    /// `None` for a local project, which keeps none
    ///
    /// # Arguments
    ///
    /// * `name` - The project's name
    /// * `secret` - Its new push secret, or `None` to keep none
    /// * `asker` - Who asks: the user who registered the project, or an admin
    #[instrument(name = "Service::set_push_secret", skip_all, err(Debug))]
    async fn set_push_secret(
        &self,
        name: &str,
        secret: Option<String>,
        asker: Asker<'_>,
    ) -> anyhow::Result<Option<Option<String>>> {
        // the project, and whether the asker may set its secret
        let project = self
            .store
            .project(name)
            .await?
            .ok_or_else(|| NotRegistered(name.to_string()))?;
        self.judge_registrant(name, asker, "push secret").await?;
        // a local project is never fetched, so it has no webhook to sign
        if project.remote.is_none() {
            return Ok(None);
        }
        // written under the fetch lock, over the row as it stands
        let lock = self.fetch_lock(name);
        let _fetching = lock.lock().await;
        let read = self.kept_remote(&project).await?;
        let before = read.kept.push_secret.clone();
        self.store.set_push_secret(&read, secret).await?;
        Ok(Some(before))
    }

    /// Checks the asker may set what a project's registrant sets, its push secret or its
    /// token: the user who registered it, or an admin
    ///
    /// # Arguments
    ///
    /// * `name` - The project's name
    /// * `asker` - Who asks
    /// * `what` - What they would set, such as `push secret`, for the message if they may not
    #[instrument(name = "Service::judge_registrant", skip(self, asker), err(Debug))]
    pub(super) async fn judge_registrant(
        &self,
        name: &str,
        asker: Asker<'_>,
        what: &str,
    ) -> anyhow::Result<()> {
        // nobody signed in must sign in first
        let Some(user) = asker.user else {
            return Err(NotSignedIn(format!("sign in to set `{name}`'s {what}")).into());
        };
        // an admin, as the stored rows say, may set any project's
        let users = self.store.users().await?;
        let stored = users.iter().find(|stored| stored.user.name == user.name);
        if stored.is_some_and(|stored| stored.user.admin) {
            return Ok(());
        }
        // and the user who registered it may set its own, not another user of the same name
        let registered = self.store.registered(name).await;
        let theirs = registered.is_some_and(|registered| {
            registered.author.user.as_deref() == Some(user.name.as_str())
                && registered.author.since == Some(user.created_at)
        });
        match theirs && stored.is_some() {
            true => Ok(()),
            false => Err(NotAllowed(format!(
                "only the user who registered `{name}`, or an admin of reef, may set its {what}"
            ))
            .into()),
        }
    }

    /// Fetches a remote project for a delivery to its push webhook that its push secret signed
    ///
    /// Refuses, as [`Unsigned`], a delivery for a project that isn't registered, is local or
    /// keeps no secret, and one the secret didn't sign, alike.
    ///
    /// # Arguments
    ///
    /// * `name` - The project's name, as the delivery's path names it
    /// * `signature` - How the delivery says it was signed, if it says
    /// * `body` - The delivery's body, as it was sent
    #[instrument(name = "Service::pushed", skip(self, signature, body), err(Debug))]
    pub async fn pushed(
        &self,
        name: &str,
        signature: Option<Signature>,
        body: &[u8],
    ) -> anyhow::Result<Fetched> {
        // the secret the project's remote keeps, if it is a remote project that keeps one
        let remotes = self.store.remotes().await?;
        let project = self.store.project(name).await?;
        let secret = project
            .filter(|project| project.remote.is_some())
            .and_then(|project| {
                remotes
                    .get(name)
                    .filter(|read| read.kept.clone == project.repo)
                    .and_then(|read| read.kept.push_secret.clone())
            });
        // a delivery it signed, else one refusal whatever was missing
        let signed = match (&secret, &signature) {
            (Some(secret), Some(signature)) => push::verify(secret, body, signature),
            _ => false,
        };
        if !signed {
            return Err(Unsigned(name.to_string()).into());
        }
        // then a fetch, as one asked for by hand
        self.fetch(name).await
    }
}
