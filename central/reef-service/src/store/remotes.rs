//! The git remotes projects were registered by: a row each, in one constant partition
//!
//! - **A remote project is two rows.** Its [`ProjectRow`] keeps its clone's path where a local
//!   project keeps its repo's, and its [`RemoteRow`] keeps the URL, the branch, the clone's path
//!   again and the commit last fetched, as JSON. So projects needed no new field, and no fresh
//!   data directory.
//! - **The project's row is written last.** A registration writes its remote's row, then its
//!   project's `if_absent`, so one killed between the two leaves a remote no project lists. A
//!   project's remote is joined to it only if both name the same clone, so such a row never
//!   attaches to a later project of the same name, local or remote, and a later registration of
//!   that name writes over it.
//! - **One repo, one project.** A remote is refused if another project was registered by a URL
//!   with the same [`key`](crate::remote::key), under the lock every registration holds.
//! - **Each branch a plan follows is kept beside the registered one**, as a map in the same
//!   record, so a row written before plans followed branches reads back with none.
//! - **A fetch writes over the version read**, so two writers' fetches can't both land.
//! - **A push secret is kept in the same record** (C78), as it is, since a delivery's HMAC is
//!   checked with the secret itself. A fetch writes the record read back, so it keeps it, and
//!   [`KeptRemote::remote`] never shows it.
//! - **A personal access token is kept sealed in the same record** (C159), as a
//!   [`SealedToken`]: the service seals it under a key the store never holds
//!   ([`crate::seal`]), and [`KeptRemote::remote`] shows who set it and when, never the sealed
//!   bytes. A fetch keeps it as it keeps the push secret.
//! - **Every row is checked against its full key on read**, so a hash collision is caught rather
//!   than read as another project's remote.

use reef_api::{AddedProject, Author, Project, Remote, Tip, TokenShown};
use reef_model::PlanName;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use tracing::instrument;

use super::Store;
use crate::backend::{Backend, Expect, Written};
use crate::remote;
use crate::schema::{PROJECT_SUBJECT, PROJECTS, ProjectRow, REMOTES, RemoteRow};

/// A remote's record, as its row keeps it
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeptRemote {
    /// The URL the service fetches from
    pub url: String,
    /// The branch whose docs it reads
    pub branch: String,
    /// The clone's path on the service's host, which its project's row names too
    pub clone: PathBuf,
    /// The commit the branch was at when it was last fetched
    pub commit: String,
    /// When it was last fetched, in milliseconds since the Unix epoch
    pub fetched_at: u64,
    /// Each other branch a plan follows, where it was when it was last fetched
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub branches: BTreeMap<String, Tip>,
    /// The secret its forge's push webhook signs each delivery with, if one was made (C78),
    /// which no listing shows
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub push_secret: Option<String>,
    /// The personal access token the service fetches it with, sealed, if one was set (C159)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub token: Option<SealedToken>,
}

/// A remote's personal access token as its row keeps it: sealed under the service's key, which
/// the store never holds (C159)
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SealedToken {
    /// The username git sends it as
    pub user: String,
    /// The token, sealed for its project and URL, as hex of the nonce, ciphertext and tag
    pub sealed: String,
    /// The id of the key it was sealed under
    pub key: String,
    /// When it was set, in milliseconds since the Unix epoch
    pub set_at: u64,
    /// Who set it
    #[serde(default, skip_serializing_if = "Author::is_unknown")]
    pub set_by: Author,
}

impl std::fmt::Debug for SealedToken {
    /// Shows who it is sent as and who set it, leaving the sealed bytes out
    ///
    /// # Arguments
    ///
    /// * `f` - The formatter to write to
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SealedToken")
            .field("user", &self.user)
            .field("sealed", &"…")
            .field("key", &self.key)
            .field("set_at", &self.set_at)
            .field("set_by", &self.set_by)
            .finish()
    }
}

impl SealedToken {
    /// The token as the service shows it: who it is sent as, and who set it when
    pub fn shown(&self) -> TokenShown {
        TokenShown {
            user: self.user.clone(),
            set_at: self.set_at,
            set_by: self.set_by.clone(),
        }
    }
}

impl KeptRemote {
    /// The remote as the service shows it, with its project, its token's sealed bytes left out
    pub fn remote(&self) -> Remote {
        Remote {
            url: self.url.clone(),
            branch: self.branch.clone(),
            commit: self.commit.clone(),
            fetched_at: self.fetched_at,
            branches: self.branches.clone(),
            token: self.token.as_ref().map(SealedToken::shown),
        }
    }
}

/// A remote as the store keeps one: its project, its record and the row's version
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredRemote {
    /// The name of the project it was registered for
    pub project: String,
    /// What it keeps
    pub kept: KeptRemote,
    /// The row's version, which a later write names
    pub version: u64,
}

/// A remote row read back, checked against the partition it was read from
///
/// # Arguments
///
/// * `row` - The row
fn read_remote(row: RemoteRow) -> anyhow::Result<StoredRemote> {
    // a row of another partition whose key hashed the same is a collision, not a remote
    anyhow::ensure!(
        row.list == REMOTES,
        "remote row `{}` of partition `{}` was stored where the remotes are: their partition \
         keys' hashes collide",
        row.project,
        row.list
    );
    // its project is its key, and the rest its record
    let kept: KeptRemote = serde_json::from_str(&row.record).map_err(|error| {
        anyhow::anyhow!(
            "project `{}`'s remote doesn't read as one: {error}",
            row.project
        )
    })?;
    Ok(StoredRemote {
        project: row.project,
        kept,
        version: row.version,
    })
}

/// The row that keeps a remote at a version
///
/// # Arguments
///
/// * `project` - The name of the project it is for
/// * `kept` - What it keeps
/// * `version` - The version it is written at
fn remote_row(project: &str, kept: &KeptRemote, version: u64) -> anyhow::Result<RemoteRow> {
    Ok(RemoteRow {
        list: REMOTES.to_string(),
        project: project.to_string(),
        version,
        record: serde_json::to_string(kept)?,
    })
}

impl<B: Backend> Store<B> {
    /// Reads every project's remote, by project, its project registered or not
    #[instrument(name = "Store::remotes", skip_all, err(Debug))]
    pub async fn remotes(&self) -> anyhow::Result<HashMap<String, StoredRemote>> {
        // every remote sits in the one listing partition
        let rows = self.backend.remotes().await?;
        rows.into_iter()
            .map(|row| read_remote(row).map(|stored| (stored.project.clone(), stored)))
            .collect()
    }

    /// Registers a project by its git remote, its clone already made and fetched
    ///
    /// Refuses a name another project has, or a repo another project was registered by, by its
    /// URL's key. The remote's row is written first and the project's last, so a registration
    /// killed between them lists no project.
    ///
    /// # Arguments
    ///
    /// * `name` - The project's name
    /// * `kept` - The remote, its clone and the commit fetched
    /// * `author` - Who registers it, which its history keeps once it is
    #[instrument(name = "Store::add_remote_project", skip_all, err(Debug))]
    pub async fn add_remote_project(
        &self,
        name: &str,
        kept: KeptRemote,
        author: &Author,
    ) -> anyhow::Result<AddedProject> {
        // a project's name keeps the rule every plan's full name holds it to
        PlanName::new(name, "plan")?;
        let clone = kept
            .clone
            .to_str()
            .ok_or_else(|| anyhow::anyhow!("{} is not a utf-8 path", kept.clone.display()))?
            .to_string();
        // one registration at a time, so the name or the repo can't be taken in between
        let _registering = self.projects.lock().await;
        let projects = self.projects().await?;
        if projects.iter().any(|project| project.name == name) {
            return Ok(AddedProject::NameTaken);
        }
        let wanted = remote::key(&kept.url);
        let taken = projects.into_iter().find(|project| {
            project
                .remote
                .as_ref()
                .is_some_and(|remote| wanted.is_some() && remote::key(&remote.url) == wanted)
        });
        if let Some(taken) = taken {
            return Ok(AddedProject::RepoTaken {
                project: taken.name,
            });
        }
        // the remote first, over one a registration killed partway left, if one did
        let orphan = self.remotes().await?.remove(name);
        let (version, expect) = match &orphan {
            Some(orphan) => (orphan.version + 1, Expect::Version(orphan.version)),
            None => (1, Expect::Absent),
        };
        let row = remote_row(name, &kept, version)?;
        if let Written::Refused(refusal) = self.backend.write_remote(row, expect).await? {
            anyhow::bail!(
                "project `{name}`'s remote was written by another process while it was \
                 registered here ({refusal:?})"
            );
        }
        // then the project, which lists it, only if no project of that name is
        let row = ProjectRow {
            list: PROJECTS.to_string(),
            name: name.to_string(),
            repo: clone,
        };
        Ok(match self.backend.insert_project(row).await? {
            Written::Applied => {
                // who registered it, kept in its history now that it is
                let registered = self
                    .keep_registered(name, PROJECT_SUBJECT.to_string(), author)
                    .await;
                AddedProject::Added(Project {
                    name: name.to_string(),
                    repo: kept.clone.clone(),
                    remote: Some(kept.remote()),
                    registered,
                })
            }
            Written::Refused(_) => AddedProject::NameTaken,
        })
    }

    /// Keeps what a fetch found, over the version its remote was read at
    ///
    /// # Arguments
    ///
    /// * `read` - The remote as it was read before the fetch
    /// * `commit` - The commit the branch it was registered by is at now
    /// * `branches` - Each other branch a plan follows, where it is now: one that couldn't be
    ///   fetched is left where it was last fetched, and one no plan follows any more is let go
    /// * `at` - When it was fetched, in milliseconds since the Unix epoch
    #[instrument(name = "Store::fetched", skip_all, err(Debug))]
    pub async fn fetched(
        &self,
        read: &StoredRemote,
        commit: &str,
        branches: BTreeMap<String, Tip>,
        at: u64,
    ) -> anyhow::Result<StoredRemote> {
        // the same remote at its new commits, its secret and token as they were
        let mut kept = read.kept.clone();
        kept.commit = commit.to_string();
        kept.fetched_at = at;
        kept.branches = branches;
        self.write_over(read, kept, "it was fetched").await
    }

    /// Keeps a remote's new push secret, or none, over the version its remote was read at
    ///
    /// # Arguments
    ///
    /// * `read` - The remote as it was read
    /// * `secret` - Its new push secret, or `None` to keep none
    #[instrument(name = "Store::set_push_secret", skip_all, err(Debug))]
    pub async fn set_push_secret(
        &self,
        read: &StoredRemote,
        secret: Option<String>,
    ) -> anyhow::Result<StoredRemote> {
        // the same remote with its new secret
        let mut kept = read.kept.clone();
        kept.push_secret = secret;
        self.write_over(read, kept, "its push secret was set").await
    }

    /// Keeps a remote's new personal access token, sealed, or none, over the version its remote
    /// was read at (C159)
    ///
    /// # Arguments
    ///
    /// * `read` - The remote as it was read
    /// * `token` - Its new token, sealed, or `None` to keep none
    #[instrument(name = "Store::set_token", skip_all, err(Debug))]
    pub async fn set_token(
        &self,
        read: &StoredRemote,
        token: Option<SealedToken>,
    ) -> anyhow::Result<StoredRemote> {
        // the same remote with its new token
        let mut kept = read.kept.clone();
        kept.token = token;
        self.write_over(read, kept, "its token was set").await
    }

    /// Writes a remote's record a version on, only over the version it was read at, so a write
    /// elsewhere since isn't written over
    ///
    /// # Arguments
    ///
    /// * `read` - The remote as it was read
    /// * `kept` - What it keeps now
    /// * `while_` - What was being done, for the message if another write got there first
    #[instrument(name = "Store::write_over", skip_all, err(Debug))]
    async fn write_over(
        &self,
        read: &StoredRemote,
        kept: KeptRemote,
        while_: &str,
    ) -> anyhow::Result<StoredRemote> {
        // a version on from the one read
        let row = remote_row(&read.project, &kept, read.version + 1)?;
        if let Written::Refused(refusal) = self
            .backend
            .write_remote(row, Expect::Version(read.version))
            .await?
        {
            anyhow::bail!(
                "project `{}`'s remote was written by another process while {while_} \
                 ({refusal:?})",
                read.project
            );
        }
        Ok(StoredRemote {
            project: read.project.clone(),
            kept,
            version: read.version + 1,
        })
    }
}
