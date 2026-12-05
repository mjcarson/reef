//! Each document's vectors, kept so a restart embeds only what changed since, and the model's
//! files, kept as objects (C178)
//!
//! - **A row a document,** in its scope's partitions: a plan's own under its project and plan, the
//!   project's under its project and `""`, and a user's own under `""` and the user, as their
//!   notes are. A scope's rows are spread over [`VECTOR_SHARDS`] partitions by a hash of the link,
//!   so none is read as more than a frame holds, and the scope is read a shard at a time.
//! - **Written over whatever its key holds,** with no version: it names the model and the hash of
//!   the text it was embedded from, which the service judges a row by, so a stale one is only
//!   ever embedded again, never trusted.
//! - **Removed with its scope.** A plan's removal takes its plan's rows, a project's its plans'
//!   and its own, and a user's their own.
//! - **Code's rows are kept by text hash** (C206), under the project and [`CODE_VECTORS`], which
//!   no plan's name can be, each linked by its hash, so an item's text is embedded once for every
//!   commit and branch that holds it. A project's removal takes them too.
//! - **The model's files are objects** in a bucket of their own, the models', each file cut into
//!   chunks a pool that keeps every object inline holds.

use sha2::{Digest, Sha256};
use tracing::instrument;

use super::{Store, bundles};
use crate::backend::{Backend, RowKey};
use crate::schema::{VECTOR_SHARDS, VectorRow};

/// The scope a project's code's vectors are kept under, which no plan's name can be, since a
/// plan's name starts with a letter or a digit (C206)
pub const CODE_VECTORS: &str = "#code";

/// Which of a scope's partitions a document's vectors are kept in, by a hash of its link
///
/// # Arguments
///
/// * `link` - The document's link
pub fn vector_shard(link: &str) -> u64 {
    // the first 8 bytes of the link's SHA-256, spread over the shards
    let digest = Sha256::digest(link.as_bytes());
    let mut first = [0u8; 8];
    first.copy_from_slice(&digest[..8]);
    u64::from_le_bytes(first) % VECTOR_SHARDS
}

/// How many bytes a vector row sends, its vectors and its keys
///
/// # Arguments
///
/// * `row` - The row
fn row_bytes(row: &VectorRow) -> usize {
    row.vectors.len() * size_of::<f32>()
        + row.project.len()
        + row.scope.len()
        + row.link.len()
        + row.model.len()
}

impl<B: Backend> Store<B> {
    /// Every document's vectors kept in a scope, each shard's in link order
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name, or `""` for a user's own
    /// * `scope` - The plan's name, `""` for the project's own, or the user's name
    #[instrument(name = "Store::vectors", skip_all, err(Debug))]
    pub async fn vectors(&self, project: &str, scope: &str) -> anyhow::Result<Vec<VectorRow>> {
        let mut rows = Vec::new();
        for shard in 0..VECTOR_SHARDS {
            // a row whose partition key merely hashed the same is another scope's, and left out
            let read = self.backend.vectors(project, scope, shard, None).await?;
            rows.extend(
                read.into_iter()
                    .filter(|row| row.project == project && row.scope == scope),
            );
        }
        Ok(rows)
    }

    /// One document's vectors, if kept
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name, or `""` for a user's own
    /// * `scope` - The plan's name, `""` for the project's own, or the user's name
    /// * `link` - The document's link
    #[instrument(name = "Store::vector", skip_all, err(Debug))]
    pub async fn vector(
        &self,
        project: &str,
        scope: &str,
        link: &str,
    ) -> anyhow::Result<Option<VectorRow>> {
        // its own shard's row of its link, if it is truly this scope's
        let read = self
            .backend
            .vectors(project, scope, vector_shard(link), Some(link))
            .await?;
        Ok(read
            .into_iter()
            .find(|row| row.project == project && row.scope == scope && row.link == link))
    }

    /// Keeps documents' vectors, each over whatever its key held, in bundles a frame holds
    ///
    /// # Arguments
    ///
    /// * `rows` - The rows to keep, each with its shard set
    #[instrument(name = "Store::keep_vectors", skip_all, err(Debug))]
    pub async fn keep_vectors(&self, rows: Vec<VectorRow>) -> anyhow::Result<()> {
        for bundle in bundles(rows, row_bytes) {
            self.backend.write_vectors(bundle).await?;
        }
        Ok(())
    }

    /// Drops documents' vectors, a row not kept dropping nothing
    ///
    /// # Arguments
    ///
    /// * `keys` - Each row's project, scope and link
    #[instrument(name = "Store::drop_vectors", skip_all, err(Debug))]
    pub async fn drop_vectors(&self, keys: Vec<(String, String, String)>) -> anyhow::Result<()> {
        let rows = keys
            .into_iter()
            .map(|(project, scope, link)| RowKey::Vector {
                shard: vector_shard(&link),
                project,
                scope,
                link,
            })
            .collect();
        self.delete_all(rows).await
    }

    /// The keys of every row of a scope's vectors, which its removal deletes
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name, or `""` for a user's own
    /// * `scope` - The plan's name, `""` for the project's own, or the user's name
    pub(super) async fn vector_keys(
        &self,
        project: &str,
        scope: &str,
    ) -> anyhow::Result<Vec<RowKey>> {
        // each row the scope's shards truly hold
        Ok(self
            .vectors(project, scope)
            .await?
            .into_iter()
            .map(|row| RowKey::Vector {
                project: row.project,
                scope: row.scope,
                shard: row.shard,
                link: row.link,
            })
            .collect())
    }

    /// An object of the models' bucket, or `None` if none is kept at its path
    ///
    /// # Arguments
    ///
    /// * `path` - The object's path
    #[instrument(name = "Store::model_object", skip(self), err(Debug))]
    pub async fn model_object(&self, path: &str) -> anyhow::Result<Option<Vec<u8>>> {
        self.backend.get_model_object(path).await
    }

    /// Keeps an object in the models' bucket, over any kept at its path
    ///
    /// # Arguments
    ///
    /// * `path` - The object's path
    /// * `bytes` - Its bytes
    /// * `content_type` - What it is
    #[instrument(name = "Store::keep_model_object", skip(self, bytes), err(Debug))]
    pub async fn keep_model_object(
        &self,
        path: &str,
        bytes: &[u8],
        content_type: &str,
    ) -> anyhow::Result<()> {
        self.backend
            .put_model_object(path, bytes, content_type)
            .await
    }
}

#[cfg(test)]
mod tests {
    use super::vector_shard;
    use crate::schema::{VECTOR_SHARDS, VectorRow};
    use crate::store::Store;

    /// A vector row of a plan's
    ///
    /// # Arguments
    ///
    /// * `link` - Its document's link
    fn row(link: &str) -> VectorRow {
        VectorRow {
            project: "reef".to_string(),
            scope: "central".to_string(),
            shard: vector_shard(link),
            link: link.to_string(),
            model: "toy".to_string(),
            hash: 7,
            vectors: vec![1.0, 0.0],
        }
    }

    /// Kept vectors are read back by scope and by link, a scope's spread over its shards, and
    /// dropped ones are gone
    #[tokio::test]
    async fn vectors_are_kept_read_and_dropped() -> anyhow::Result<()> {
        let store = Store::memory();
        // forty documents, over more than one shard
        let rows: Vec<VectorRow> = (0..40).map(|i| row(&format!("node:C{i}"))).collect();
        let shards: std::collections::BTreeSet<u64> = rows.iter().map(|row| row.shard).collect();
        assert!(shards.len() > 1 && shards.iter().all(|shard| *shard < VECTOR_SHARDS));
        store.keep_vectors(rows).await?;
        assert_eq!(store.vectors("reef", "central").await?.len(), 40);
        assert!(store.vectors("reef", "").await?.is_empty());
        // one by its link, then dropped
        assert_eq!(
            store.vector("reef", "central", "node:C3").await?,
            Some(row("node:C3"))
        );
        let key = (
            "reef".to_string(),
            "central".to_string(),
            "node:C3".to_string(),
        );
        store.drop_vectors(vec![key]).await?;
        assert_eq!(store.vector("reef", "central", "node:C3").await?, None);
        assert_eq!(store.vectors("reef", "central").await?.len(), 39);
        Ok(())
    }
}
