//! A project's code's edges (C192): each file's edge set, kept once by its content's id, and
//! each commit's map of its files' sets, as the CLI's ingest sends them
//!
//! - **A set is kept once for its id and the resolver's version,** in one of the project's
//!   [`CODE_SHARDS`](crate::schema::CODE_SHARDS) partitions by the id's first byte, written over whatever its key holds, as
//!   a blob is. Asking which sets a project lacks reads their keys alone, through a projection.
//! - **A commit's edges are kept only once the commit and every set they name are,** so a
//!   commit's edges that read always have their sets. They are written over those kept before,
//!   so a newer resolver's replace an older one's.
//! - **Every row read is checked against its full key**, as code's are, and removed with its
//!   project.

use reef_api::code::{
    AddEdgeSets, CommitEdges, CommitEdgesAdded, EdgeSet, EdgesLacking, EdgesLacks,
};
use std::collections::{BTreeMap, BTreeSet};
use tracing::instrument;

use super::code::{check_id, code_shard};
use super::{Store, Unkeepable, bundles};
use crate::backend::{Backend, RowKey};
use crate::schema::{CodeCommitEdgesRow, CodeEdgesRow};

/// An edge set row's key: its id, then the resolver's version padded to sort as a number does
///
/// # Arguments
///
/// * `id` - The set's id
/// * `version` - The resolver's version
fn set_key(id: &str, version: u32) -> String {
    format!("{id}/{version:04}")
}

/// Refuses an id that isn't an edge set's: 64 lowercase hex digits
///
/// # Arguments
///
/// * `id` - The id
fn check_set(id: &str) -> anyhow::Result<()> {
    let hex = id
        .bytes()
        .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte));
    if !hex || id.len() != 64 {
        return Err(Unkeepable(format!("`{id}` is no edge set's id: one is 64 hex digits")).into());
    }
    Ok(())
}

impl<B: Backend> Store<B> {
    /// The edge sets among those named that a project keeps none of at a resolver's version,
    /// and whether it keeps the commit's edges at that version
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    /// * `lacks` - The resolver's version, the commit and its sets' ids
    #[instrument(name = "Store::edges_lacking", skip_all, err(Debug))]
    pub async fn edges_lacking(
        &self,
        project: &str,
        lacks: &EdgesLacks,
    ) -> anyhow::Result<EdgesLacking> {
        // each id must be a git object's or a set's
        check_id("commit", &lacks.commit)?;
        for set in &lacks.sets {
            check_set(set)?;
        }
        // the keys kept among those named, read by key alone from their shards
        let kept = self.kept_sets(project, &lacks.sets, lacks.version).await?;
        let sets: BTreeSet<String> = lacks
            .sets
            .iter()
            .filter(|set| !kept.contains(&set_key(set, lacks.version)))
            .cloned()
            .collect();
        // and the commit's edges, kept at this version or not
        let commit_known = self
            .commit_edges(project, &lacks.commit)
            .await?
            .is_some_and(|edges| edges.version == lacks.version);
        Ok(EdgesLacking {
            commit_known,
            sets: sets.into_iter().collect(),
        })
    }

    /// The keys a project keeps among some edge sets' at a resolver's version
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    /// * `sets` - The sets' ids
    /// * `version` - The resolver's version
    async fn kept_sets(
        &self,
        project: &str,
        sets: &[String],
        version: u32,
    ) -> anyhow::Result<BTreeSet<String>> {
        // nothing named is nothing kept
        if sets.is_empty() {
            return Ok(BTreeSet::new());
        }
        let keys: Vec<String> = sets.iter().map(|set| set_key(set, version)).collect();
        let shards: BTreeSet<u64> = sets.iter().map(|set| code_shard(set)).collect();
        let read = self
            .backend
            .code_edge_keys(project, shards.into_iter().collect(), Some(keys))
            .await?;
        // a key whose partition merely hashed the same is another project's, and left out
        Ok(read
            .into_iter()
            .filter(|key| key.project == project)
            .map(|key| key.key)
            .collect())
    }

    /// Keeps edge sets of a project's code, each over whatever its key holds, returning how
    /// many
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    /// * `add` - The resolver's version and the sets
    #[instrument(name = "Store::add_edge_sets", skip_all, err(Debug))]
    pub async fn add_edge_sets(&self, project: &str, add: &AddEdgeSets) -> anyhow::Result<usize> {
        // each set a row of its shard, its record the set as JSON
        let mut rows = Vec::with_capacity(add.sets.len());
        for set in &add.sets {
            check_set(&set.id)?;
            rows.push(CodeEdgesRow {
                project: project.to_string(),
                shard: code_shard(&set.id),
                key: set_key(&set.id, add.version),
                record: serde_json::to_string(set)?,
            });
        }
        // sent in bundles no frame outgrows
        let kept = rows.len();
        for bundle in bundles(rows, |row| row.key.len() + row.record.len()) {
            self.backend.write_code_edge_sets(bundle).await?;
        }
        Ok(kept)
    }

    /// Keeps a commit's edges once the commit and every set they name are kept, over any kept
    /// before
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    /// * `sha` - The commit's id
    /// * `edges` - The resolver's version and each file's set
    #[instrument(name = "Store::add_commit_edges", skip_all, err(Debug))]
    pub async fn add_commit_edges(
        &self,
        project: &str,
        sha: &str,
        edges: &CommitEdges,
    ) -> anyhow::Result<CommitEdgesAdded> {
        check_id("commit", sha)?;
        // the commit must be kept, and every file named one of its
        let Some(commit) = self.code_commit(project, sha).await? else {
            return Err(Unkeepable(format!(
                "commit {sha} isn't ingested in project `{project}`: send it first"
            ))
            .into());
        };
        let paths: BTreeSet<&str> = commit
            .commit
            .files
            .iter()
            .map(|file| file.path.as_str())
            .collect();
        if let Some(stray) = edges
            .files
            .keys()
            .find(|path| !paths.contains(path.as_str()))
        {
            return Err(Unkeepable(format!(
                "commit {sha} has no file `{stray}` a grammar reads"
            ))
            .into());
        }
        // and every set it names kept at its version
        let lacks = EdgesLacks {
            version: edges.version,
            commit: sha.to_string(),
            sets: edges
                .files
                .values()
                .cloned()
                .collect::<BTreeSet<String>>()
                .into_iter()
                .collect(),
        };
        let lacking = self.edges_lacking(project, &lacks).await?;
        if let Some(first) = lacking.sets.first() {
            return Err(Unkeepable(format!(
                "commit {sha}'s edges name {} sets project `{project}` doesn't keep, such as \
                 {first}: send them first",
                lacking.sets.len()
            ))
            .into());
        }
        let row = CodeCommitEdgesRow {
            project: project.to_string(),
            shard: code_shard(sha),
            sha: sha.to_string(),
            record: serde_json::to_string(edges)?,
        };
        self.backend.write_code_commit_edges(row).await?;
        Ok(CommitEdgesAdded {
            commit: sha.to_string(),
            files: edges.files.len(),
        })
    }

    /// A commit's edges, if they are kept
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    /// * `sha` - The commit's id
    #[instrument(name = "Store::commit_edges", skip_all, err(Debug))]
    pub async fn commit_edges(
        &self,
        project: &str,
        sha: &str,
    ) -> anyhow::Result<Option<CommitEdges>> {
        // a row whose partition merely hashed the same is another project's, and none of this
        let row = self
            .backend
            .code_commit_edges(project, code_shard(sha), sha)
            .await?
            .filter(|row| row.project == project && row.sha == sha);
        row.map(|row| Ok(serde_json::from_str(&row.record)?))
            .transpose()
    }

    /// Many edge sets of a project's code at a resolver's version, those kept, each shard read
    /// once
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    /// * `sets` - The sets' ids
    /// * `version` - The resolver's version
    #[instrument(name = "Store::edge_sets", skip_all, err(Debug))]
    pub async fn edge_sets(
        &self,
        project: &str,
        sets: &[String],
        version: u32,
    ) -> anyhow::Result<Vec<EdgeSet>> {
        // each set's key, by the shard it is in
        let mut shards: BTreeMap<u64, Vec<String>> = BTreeMap::new();
        for set in sets {
            shards
                .entry(code_shard(set))
                .or_default()
                .push(set_key(set, version));
        }
        // each shard read once, each row checked against its full key
        let mut found = Vec::with_capacity(sets.len());
        for (shard, keys) in shards {
            let wanted: BTreeSet<String> = keys.iter().cloned().collect();
            for row in self.backend.code_edge_sets(project, shard, keys).await? {
                if row.project == project && wanted.contains(&row.key) {
                    found.push(serde_json::from_str(&row.record)?);
                }
            }
        }
        Ok(found)
    }

    /// The keys of every edges row of a project's code in one shard, for its removal
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    /// * `shard` - The shard
    pub(super) async fn edges_keys(
        &self,
        project: &str,
        shard: u64,
    ) -> anyhow::Result<Vec<RowKey>> {
        let mut keys = Vec::new();
        // the shard's sets and commits' edges, read by their keys alone, the project's own only
        let sets = self
            .backend
            .code_edge_keys(project, vec![shard], None)
            .await?;
        keys.extend(
            sets.into_iter()
                .filter(|key| key.project == project)
                .map(|key| RowKey::CodeEdges {
                    project: key.project,
                    shard: key.shard,
                    key: key.key,
                }),
        );
        let commits = self.backend.code_commit_edge_keys(project, shard).await?;
        keys.extend(
            commits
                .into_iter()
                .filter(|key| key.project == project)
                .map(|key| RowKey::CodeCommitEdges {
                    project: key.project,
                    shard: key.shard,
                    sha: key.sha,
                }),
        );
        Ok(keys)
    }
}

#[cfg(test)]
mod tests {
    use super::{check_set, set_key};

    /// A set's key sorts its versions as numbers, and an id that is no set's is refused
    #[test]
    fn a_set_is_keyed_by_its_id_and_version() {
        assert_eq!(set_key("7a66", 1), "7a66/0001");
        assert!(check_set(&"a".repeat(64)).is_ok());
        assert!(check_set(&"a".repeat(40)).is_err());
        assert!(check_set(&"G".repeat(64)).is_err());
    }
}
