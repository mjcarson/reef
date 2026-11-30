//! A remote project's personal access token (C159): set, removed, and opened for each fetch
//!
//! - **A token is the registrant's, or an admin's, to set**, as a push secret is
//!   ([`Service::judge_registrant`]), so nobody else can point a project at a repo their own
//!   token reaches, or break its fetches.
//! - **A token reaches its repo before it is kept.** Setting one first lists the remote's
//!   branches with it, outside the fetch lock, so a wrong token, or one for another repo, is
//!   refused with git's own message, which never holds the token.
//! - **It goes only where it is safe to send**: an https remote, or a plain http one on this
//!   host ([`remote::fits_token`]). Any other is refused before git runs.
//! - **It is kept sealed** under the service's key ([`crate::seal`]), for its project and URL,
//!   written under the project's fetch lock over the row as it stands, so a fetch running
//!   meanwhile never meets a version it didn't read.
//! - **A token that won't open fails the fetch, saying why.** One sealed under a key this service
//!   doesn't have, from a key lost or replaced, or one whose row was changed, is set again with
//!   `reef project token`.

use reef_api::{NewToken, TokenSet};
use std::sync::Arc;
use tracing::instrument;

use super::remotes::now_ms;
use super::{Asker, Service};
use crate::backend::Backend;
use crate::remote::{self, BadRemote, Credential, FetchFailed};
use crate::seal::{self, TokenKey};
use crate::store::{NotRegistered, SealedToken, StoredRemote};

/// The longest token, or username, a remote project keeps
const TOKEN_MAX: usize = 4096;

impl<B: Backend> Service<B> {
    /// Seals remote projects' tokens under a key, or keeps no tokens
    ///
    /// # Arguments
    ///
    /// * `key` - The key tokens are sealed under, or `None` to refuse every token
    pub fn sealing_with(mut self, key: Option<Arc<TokenKey>>) -> Self {
        self.sealing = key;
        self
    }

    /// Sets a remote project's personal access token, once it reaches the project's repo,
    /// replacing any set before
    ///
    /// # Arguments
    ///
    /// * `name` - The project's name
    /// * `token` - The token, and the username to send it as
    /// * `asker` - Who asks: the user who registered the project, or an admin
    #[instrument(name = "Service::set_token", skip_all, err(Debug))]
    pub async fn set_token(
        &self,
        name: &str,
        token: &NewToken,
        asker: Asker<'_>,
    ) -> anyhow::Result<TokenSet> {
        // the project, and whether the asker may set its token
        let project = self
            .store
            .project(name)
            .await?
            .ok_or_else(|| NotRegistered(name.to_string()))?;
        self.judge_registrant(name, asker, "token").await?;
        // a local project is never fetched, so it has nothing to send a token to
        let Some(shown) = &project.remote else {
            return Ok(TokenSet::Local);
        };
        // a token that can be sent, to a remote it may go to, and a key to seal it under
        let credential = credential_of(token)?;
        remote::fits_token(&shown.url)?;
        let key = self.token_key()?;
        // one that reaches the repo, asked outside the fetch lock so no fetch waits on it
        reaches(&shown.url, &credential).await?;
        // kept under the fetch lock, over the row as it stands
        let lock = self.fetch_lock(name);
        let _fetching = lock.lock().await;
        let read = self.kept_remote(&project).await?;
        let replaced = read.kept.token.is_some();
        let sealed = sealed(&key, name, &read.kept.url, &credential, asker)?;
        self.store.set_token(&read, Some(sealed)).await?;
        Ok(TokenSet::Set { replaced })
    }

    /// Removes a remote project's personal access token, so it is fetched as the service's own
    /// account again
    ///
    /// # Arguments
    ///
    /// * `name` - The project's name
    /// * `asker` - Who asks: the user who registered the project, or an admin
    #[instrument(name = "Service::remove_token", skip_all, err(Debug))]
    pub async fn remove_token(&self, name: &str, asker: Asker<'_>) -> anyhow::Result<TokenSet> {
        // the project, and whether the asker may take its token away
        let project = self
            .store
            .project(name)
            .await?
            .ok_or_else(|| NotRegistered(name.to_string()))?;
        self.judge_registrant(name, asker, "token").await?;
        if project.remote.is_none() {
            return Ok(TokenSet::Local);
        }
        // written under the fetch lock, over the row as it stands, if there is one to remove
        let lock = self.fetch_lock(name);
        let _fetching = lock.lock().await;
        let read = self.kept_remote(&project).await?;
        let was_set = read.kept.token.is_some();
        if was_set {
            self.store.set_token(&read, None).await?;
        }
        Ok(TokenSet::Removed { was_set })
    }

    /// Whether the asker may manage a project as its registrant does: set its push secret and
    /// its token
    ///
    /// # Arguments
    ///
    /// * `name` - The project's name
    /// * `asker` - Who asks
    #[instrument(name = "Service::may_manage", skip(self, asker))]
    pub async fn may_manage(&self, name: &str, asker: Asker<'_>) -> bool {
        // the same judgement a write would get, a failure to read the users refusing it
        self.judge_registrant(name, asker, "token").await.is_ok()
    }

    /// The token a remote's row keeps, opened, to fetch it with, or `None` if it keeps none
    ///
    /// A token sealed under a key this service doesn't have, or one that doesn't open under the
    /// key it names, fails as a fetch would, saying to set it again.
    ///
    /// # Arguments
    ///
    /// * `read` - The remote as its row keeps it
    #[instrument(name = "Service::credential", skip_all, err(Debug))]
    pub(super) fn credential(
        &self,
        read: &StoredRemote,
    ) -> Result<Option<Credential>, FetchFailed> {
        // no token, no credential: the service's own account fetches it
        let Some(token) = &read.kept.token else {
            return Ok(None);
        };
        // the key it was sealed under, if this service has it
        let key = match &self.sealing {
            Some(key) if key.id() == token.key => key,
            _ => {
                return Err(FetchFailed(format!(
                    "`{}`'s token was sealed under key {}, which this service doesn't have: set \
                     it again with `reef project token`",
                    read.project, token.key
                )));
            }
        };
        // opened for this project's URL alone
        let aad = seal::aad(&read.project, &read.kept.url);
        let opened = key.open(&token.sealed, &aad).map_err(|_| {
            FetchFailed(format!(
                "`{}`'s token doesn't open under key {}, which sealed it, so its row was changed: \
                 set it again with `reef project token`",
                read.project, token.key
            ))
        })?;
        Ok(Some(Credential {
            user: token.user.clone(),
            token: opened,
        }))
    }

    /// The key tokens are sealed under, refused as a bad remote if this service keeps none
    pub(super) fn token_key(&self) -> Result<Arc<TokenKey>, BadRemote> {
        self.sealing.clone().ok_or_else(|| {
            BadRemote(
                "this service keeps no key to seal a token under, so it takes no tokens: set \
                 `remotes.token_key` in its config"
                    .to_string(),
            )
        })
    }
}

/// The credential a request's token is sent as, refused as a bad remote if it can't be sent
///
/// # Arguments
///
/// * `token` - The token, and the username to send it as
#[instrument(name = "tokens::credential_of", skip_all, err(Debug))]
pub(super) fn credential_of(token: &NewToken) -> Result<Credential, BadRemote> {
    // the token as given, which a file read for it may have left whitespace around
    let text = token.token.trim();
    if text.is_empty() {
        return Err(BadRemote("a token can't be empty".to_string()));
    }
    if text.len() > TOKEN_MAX || text.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return Err(BadRemote(format!(
            "a token is at most {TOKEN_MAX} bytes, with no space or control character in it"
        )));
    }
    // the username named, or the one GitHub and GitLab take with any personal token
    let user = match token.user.as_deref().map(str::trim) {
        None | Some("") => remote::DEFAULT_TOKEN_USER.to_string(),
        Some(user)
            if user.len() > TOKEN_MAX
                || user.contains(':')
                || user.chars().any(|c| c.is_control() || c.is_whitespace()) =>
        {
            return Err(BadRemote(format!(
                "`{user}` can't be sent as a token's username: it holds a `:`, a space or a \
                 control character"
            )));
        }
        Some(user) => user.to_string(),
    };
    Ok(Credential {
        user,
        token: text.to_string(),
    })
}

/// Sealed for a project's remote under a key, with who set it and when
///
/// # Arguments
///
/// * `key` - The key to seal it under
/// * `project` - The project's name
/// * `url` - Its remote's URL
/// * `credential` - The token, and the username it is sent as
/// * `asker` - Who set it
#[instrument(name = "tokens::sealed", skip_all, err(Debug))]
pub(super) fn sealed(
    key: &TokenKey,
    project: &str,
    url: &str,
    credential: &Credential,
    asker: Asker<'_>,
) -> anyhow::Result<SealedToken> {
    // sealed for this project's URL, so it opens for no other
    let sealed = key.seal(&credential.token, &seal::aad(project, url))?;
    Ok(SealedToken {
        user: credential.user.clone(),
        sealed,
        key: key.id().to_string(),
        set_at: now_ms(),
        set_by: asker.author(),
    })
}

/// Checks a token reaches a remote, by listing its branches with it
///
/// # Arguments
///
/// * `url` - The remote's URL
/// * `credential` - The token
#[instrument(name = "tokens::reaches", skip_all, err(Debug))]
async fn reaches(url: &str, credential: &Credential) -> anyhow::Result<()> {
    // git's failure says what the remote said, and never the token
    match remote::heads(url, Some(credential)).await {
        Ok(_) => Ok(()),
        Err(error) => match error.downcast::<FetchFailed>() {
            Ok(FetchFailed(said)) => Err(FetchFailed(format!(
                "the token doesn't reach {url}, so it wasn't kept: {said}"
            ))
            .into()),
            Err(error) => Err(error),
        },
    }
}
