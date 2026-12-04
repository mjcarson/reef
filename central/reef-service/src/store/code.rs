//! A project's code (C186): each file's blob, each commit, and each branch's newest ingested
//! commit, as the CLI's ingest sends them
//!
//! - **A blob is kept once for its id and the walker's version,** in one of the project's
//!   [`CODE_SHARDS`] partitions by the id's first byte, written over whatever its key holds, since
//!   a blob's content never changes. Asking which blobs a project lacks reads their keys alone,
//!   through a projection, never their text.
//! - **A commit is kept only once every blob it names is,** at its version, so a commit that
//!   reads always has its files' items. It is written over one kept before, so a newer walker's
//!   ingest replaces an older one's.
//! - **A branch's newest is the commit ingested on it last,** written over whatever its row held,
//!   so a branch moved back by a reset reads its older commit once it is ingested again.
//! - **Every row read is checked against its full key**, so a partition hash collision is never
//!   the wrong project's code.
//! - **Removed with its project.** Every shard's blobs, commits, edge sets and commits' edges
//!   (C192), and the branches' rows, are found from the project's name.

use reef_api::code::{CodeLacking, CodeLacks, StoredCommit};
use reef_api::{AddCodeBlobs, AddCodeCommit, Author, CodeBlob, CodeCommitAdded, CodeHead};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use tracing::instrument;

use super::work::now_ms;
use super::{Store, Unkeepable, bundles};
use crate::backend::{Backend, RowKey};
use crate::schema::{CODE_SHARDS, CodeBlobRow, CodeBranchRow, CodeCommitRow};

/// What a branch's row keeps: its newest ingested commit, when and by whom
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct KeptBranch {
    /// The commit's id
    commit: String,
    /// When it was ingested, in milliseconds since the epoch
    at: u64,
    /// Who ingested it
    #[serde(default, skip_serializing_if = "Author::is_unknown")]
    author: Author,
}

/// A code object or a part of one the store was asked about that isn't kept, such as a commit
/// never ingested, or a file or an item a commit lacks
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NoCode(pub String);

impl std::fmt::Display for NoCode {
    /// Says what isn't kept
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for NoCode {}

/// Which of a project's partitions a blob or a commit is kept in, by its id's first byte
///
/// # Arguments
///
/// * `id` - The blob's or the commit's id, as hex digits
pub fn code_shard(id: &str) -> u64 {
    // the first two hex digits, which a checked id always has
    id.get(..2)
        .and_then(|first| u64::from_str_radix(first, 16).ok())
        .unwrap_or(0)
        % CODE_SHARDS
}

/// A blob row's key: its id, then the walker's version padded to sort as a number does
///
/// # Arguments
///
/// * `blob` - The blob's id
/// * `version` - The walker's version
fn blob_key(blob: &str, version: u32) -> String {
    format!("{blob}/{version:04}")
}

/// Refuses an id that isn't a git object's: 40 or 64 lowercase hex digits
///
/// # Arguments
///
/// * `what` - What the id names, for the refusal
/// * `id` - The id
pub(super) fn check_id(what: &str, id: &str) -> anyhow::Result<()> {
    let hex = id
        .bytes()
        .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte));
    if !hex || !matches!(id.len(), 40 | 64) {
        return Err(Unkeepable(format!(
            "`{id}` is no {what} id: one is 40 or 64 hex digits"
        ))
        .into());
    }
    Ok(())
}

impl<B: Backend> Store<B> {
    /// The blobs among those named that a project's code keeps no items for at a walker's
    /// version, and whether it keeps the commit at that version
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    /// * `lacks` - The walker's version, the commit and its blobs
    #[instrument(name = "Store::code_lacking", skip_all, err(Debug))]
    pub async fn code_lacking(
        &self,
        project: &str,
        lacks: &CodeLacks,
    ) -> anyhow::Result<CodeLacking> {
        // each id must be a git object's
        check_id("commit", &lacks.commit)?;
        for blob in &lacks.blobs {
            check_id("blob", blob)?;
        }
        // the keys kept among those named, read by key alone from their shards
        let kept = self
            .kept_blobs(project, &lacks.blobs, lacks.version)
            .await?;
        let blobs = lacks
            .blobs
            .iter()
            .filter(|blob| !kept.contains(&blob_key(blob, lacks.version)))
            .cloned()
            .collect();
        // and the commit, kept at this version or not
        let commit_known = self
            .code_commit(project, &lacks.commit)
            .await?
            .is_some_and(|stored| stored.commit.version == lacks.version);
        Ok(CodeLacking {
            commit_known,
            blobs,
        })
    }

    /// The keys a project keeps among some blobs' at a walker's version
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    /// * `blobs` - The blobs' ids
    /// * `version` - The walker's version
    async fn kept_blobs(
        &self,
        project: &str,
        blobs: &[String],
        version: u32,
    ) -> anyhow::Result<BTreeSet<String>> {
        // nothing named is nothing kept
        if blobs.is_empty() {
            return Ok(BTreeSet::new());
        }
        let keys: Vec<String> = blobs.iter().map(|blob| blob_key(blob, version)).collect();
        let shards: BTreeSet<u64> = blobs.iter().map(|blob| code_shard(blob)).collect();
        let read = self
            .backend
            .code_blob_keys(project, shards.into_iter().collect(), Some(keys))
            .await?;
        // a key whose partition merely hashed the same is another project's, and left out
        Ok(read
            .into_iter()
            .filter(|key| key.project == project)
            .map(|key| key.key)
            .collect())
    }

    /// Keeps blobs of a project's code, each over whatever its key holds, returning how many
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    /// * `add` - The walker's version and the blobs
    #[instrument(name = "Store::add_code_blobs", skip_all, err(Debug))]
    pub async fn add_code_blobs(&self, project: &str, add: &AddCodeBlobs) -> anyhow::Result<usize> {
        // each blob a row of its shard, its record the blob as JSON
        let mut rows = Vec::with_capacity(add.blobs.len());
        for blob in &add.blobs {
            check_id("blob", &blob.id)?;
            rows.push(CodeBlobRow {
                project: project.to_string(),
                shard: code_shard(&blob.id),
                key: blob_key(&blob.id, add.version),
                record: serde_json::to_string(blob)?,
            });
        }
        // sent in bundles no frame outgrows
        let kept = rows.len();
        for bundle in bundles(rows, |row| row.key.len() + row.record.len()) {
            self.backend.write_code_blobs(bundle).await?;
        }
        Ok(kept)
    }

    /// Keeps a commit of a project's code once every blob it names is kept at its version, and
    /// makes it its branch's newest if it names one
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    /// * `add` - The commit's code and its branch
    /// * `author` - Who ingested it
    #[instrument(name = "Store::add_code_commit", skip_all, err(Debug))]
    pub async fn add_code_commit(
        &self,
        project: &str,
        add: AddCodeCommit,
        author: Author,
    ) -> anyhow::Result<CodeCommitAdded> {
        let AddCodeCommit { commit, branch } = add;
        // the commit's ids must be git objects', and every blob it names kept
        check_id("commit", &commit.sha)?;
        for parent in &commit.parents {
            check_id("commit", parent)?;
        }
        let blobs: BTreeSet<String> = commit.files.iter().map(|file| file.blob.clone()).collect();
        let lacks = CodeLacks {
            version: commit.version,
            commit: commit.sha.clone(),
            blobs: blobs.into_iter().collect(),
        };
        let lacking = self.code_lacking(project, &lacks).await?;
        if let Some(first) = lacking.blobs.first() {
            return Err(Unkeepable(format!(
                "commit {} names {} blobs project `{project}` keeps no items for, such as {first}: \
                 send them first",
                commit.sha,
                lacking.blobs.len()
            ))
            .into());
        }
        // a commit kept already at its version keeps when it was first ingested
        let at = now_ms();
        let stored = match self.code_commit(project, &commit.sha).await? {
            Some(stored) if stored.commit == commit => stored,
            _ => {
                let stored = StoredCommit {
                    commit,
                    at,
                    author: author.clone(),
                };
                let row = CodeCommitRow {
                    project: project.to_string(),
                    shard: code_shard(&stored.commit.sha),
                    sha: stored.commit.sha.clone(),
                    record: serde_json::to_string(&stored)?,
                };
                self.backend.write_code_commit(row).await?;
                stored
            }
        };
        // then its branch's newest, which the latest ingest on it wins
        let head = match branch {
            Some(branch) => {
                let kept = KeptBranch {
                    commit: stored.commit.sha.clone(),
                    at,
                    author: author.clone(),
                };
                let row = CodeBranchRow {
                    project: project.to_string(),
                    branch: branch.clone(),
                    record: serde_json::to_string(&kept)?,
                };
                self.backend.write_code_branch(row).await?;
                Some(CodeHead {
                    branch,
                    at,
                    author,
                    commit: stored.clone(),
                })
            }
            None => None,
        };
        Ok(CodeCommitAdded {
            commit: stored,
            head,
        })
    }

    /// One commit of a project's code, if it is kept
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    /// * `sha` - The commit's id
    #[instrument(name = "Store::code_commit", skip_all, err(Debug))]
    pub async fn code_commit(
        &self,
        project: &str,
        sha: &str,
    ) -> anyhow::Result<Option<StoredCommit>> {
        // a row whose partition merely hashed the same is another project's, and none of this
        let row = self
            .backend
            .code_commit(project, code_shard(sha), sha)
            .await?
            .filter(|row| row.project == project && row.sha == sha);
        row.map(|row| Ok(serde_json::from_str(&row.record)?))
            .transpose()
    }

    /// The commits that are the newest ingested on one or more of a project's branches (C195)
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    #[instrument(name = "Store::code_heads", skip_all, err(Debug))]
    pub async fn code_heads(&self, project: &str) -> anyhow::Result<BTreeSet<String>> {
        // every branch's row, checked against its project, each naming its newest commit
        let mut heads = BTreeSet::new();
        for row in self.backend.code_branches(project, None).await? {
            if row.project != project {
                continue;
            }
            let kept: KeptBranch = serde_json::from_str(&row.record)?;
            heads.insert(kept.commit);
        }
        Ok(heads)
    }

    /// The newest commit ingested on one of a project's branches, if one is
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    /// * `branch` - The branch, without `refs/heads/`
    #[instrument(name = "Store::code_head", skip_all, err(Debug))]
    pub async fn code_head(&self, project: &str, branch: &str) -> anyhow::Result<Option<CodeHead>> {
        // the branch's row, checked against its full key
        let row = self
            .backend
            .code_branches(project, Some(branch))
            .await?
            .into_iter()
            .find(|row| row.project == project && row.branch == branch);
        let Some(row) = row else {
            return Ok(None);
        };
        let kept: KeptBranch = serde_json::from_str(&row.record)?;
        // and the commit it names, which is kept before any branch names it
        let Some(commit) = self.code_commit(project, &kept.commit).await? else {
            return Ok(None);
        };
        Ok(Some(CodeHead {
            branch: row.branch,
            at: kept.at,
            author: kept.author,
            commit,
        }))
    }

    /// One blob of a project's code at a walker's version, if it is kept
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    /// * `blob` - The blob's id
    /// * `version` - The walker's version
    #[instrument(name = "Store::code_blob", skip_all, err(Debug))]
    pub async fn code_blob(
        &self,
        project: &str,
        blob: &str,
        version: u32,
    ) -> anyhow::Result<Option<CodeBlob>> {
        // the one key, checked against its full key
        let key = blob_key(blob, version);
        let row = self
            .backend
            .code_blobs(project, code_shard(blob), vec![key.clone()])
            .await?
            .into_iter()
            .find(|row| row.project == project && row.key == key);
        row.map(|row| Ok(serde_json::from_str(&row.record)?))
            .transpose()
    }

    /// Many blobs of a project's code at a walker's version, those kept, each shard read once
    /// (C188)
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    /// * `blobs` - The blobs' ids
    /// * `version` - The walker's version
    #[instrument(name = "Store::code_blobs", skip_all, err(Debug))]
    pub async fn code_blobs(
        &self,
        project: &str,
        blobs: &[String],
        version: u32,
    ) -> anyhow::Result<Vec<CodeBlob>> {
        // each blob's key, by the shard it is in
        let mut shards: BTreeMap<u64, Vec<String>> = BTreeMap::new();
        for blob in blobs {
            shards
                .entry(code_shard(blob))
                .or_default()
                .push(blob_key(blob, version));
        }
        // each shard read once, each row checked against its full key
        let mut found = Vec::with_capacity(blobs.len());
        for (shard, keys) in shards {
            let wanted: BTreeSet<String> = keys.iter().cloned().collect();
            for row in self.backend.code_blobs(project, shard, keys).await? {
                if row.project == project && wanted.contains(&row.key) {
                    found.push(serde_json::from_str(&row.record)?);
                }
            }
        }
        Ok(found)
    }

    /// The keys of every row of a project's code: each shard's blobs and commits, and its
    /// branches', for its removal
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    pub(super) async fn code_keys(&self, project: &str) -> anyhow::Result<Vec<RowKey>> {
        let mut keys = Vec::new();
        // each shard's blobs and commits, read by their keys alone, the project's own only
        for shard in 0..CODE_SHARDS {
            let blobs = self
                .backend
                .code_blob_keys(project, vec![shard], None)
                .await?;
            keys.extend(
                blobs
                    .into_iter()
                    .filter(|key| key.project == project)
                    .map(|key| RowKey::CodeBlob {
                        project: key.project,
                        shard: key.shard,
                        key: key.key,
                    }),
            );
            let commits = self.backend.code_commit_keys(project, shard).await?;
            keys.extend(
                commits
                    .into_iter()
                    .filter(|key| key.project == project)
                    .map(|key| RowKey::CodeCommit {
                        project: key.project,
                        shard: key.shard,
                        sha: key.sha,
                    }),
            );
            // and its edge sets and commits' edges (C192)
            keys.extend(self.edges_keys(project, shard).await?);
        }
        // and its branches' newest commits' tests' reach (C195)
        keys.extend(self.reach_keys(project).await?);
        // and its branches' newest coverage maps (C196)
        keys.extend(self.coverage_keys(project).await?);
        // and every branch's newest
        let branches = self.backend.code_branches(project, None).await?;
        keys.extend(
            branches
                .into_iter()
                .filter(|row| row.project == project)
                .map(|row| RowKey::CodeBranch {
                    project: row.project,
                    branch: row.branch,
                }),
        );
        Ok(keys)
    }
}

#[cfg(test)]
mod tests {
    use super::{blob_key, check_id, code_shard};

    /// A blob's shard is its id's first byte, and its key sorts its versions as numbers
    #[test]
    fn ids_name_their_shard_and_key() {
        assert_eq!(code_shard("00ab"), 0);
        assert_eq!(code_shard("ff00"), 255);
        assert_eq!(code_shard("7a66983b"), 0x7a);
        assert_eq!(blob_key("7a66", 1), "7a66/0001");
        // and an id that is no git object's is refused
        assert!(check_id("blob", &"a".repeat(40)).is_ok());
        assert!(check_id("blob", &"A".repeat(40)).is_err());
        assert!(check_id("blob", "7a66").is_err());
        assert!(check_id("blob", &"g".repeat(40)).is_err());
    }
}
