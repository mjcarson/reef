//! bge-small-en-v1.5's three files, kept in shoal as objects and checked against pins (C178)
//!
//! - **Pinned:** a revision of the model's Hugging Face repo, and the SHA-256 of each of its
//!   files, so every read of them, from anywhere, is checked against what X8 measured, and a file
//!   that fails is refused.
//! - **Kept in shoal,** in a bucket of their own, the models', so every service over a cluster
//!   reads one copy and no host keeps them as files. Each file is cut into chunks of at most
//!   [`CHUNK`] bytes, each an object at `<repo>/<revision>/<file>/<n>`, since a pool with no
//!   devices to stripe across, as the in-process pool's, keeps every object inline in its rows,
//!   and the weights' 128 MiB would never fit one. A file is read back chunk by chunk until one
//!   isn't there, and checked whole, so a write cut off partway is only ever written again.
//! - **Fetched once.** A service that finds none in shoal reads them from the directory its
//!   config names, for a host with no network, or else downloads them from Hugging Face at the
//!   pinned revision, then keeps them in shoal for every later start.

use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::time::Duration;
use tracing::instrument;

use crate::backend::Backend;
use crate::store::Store;

/// The model's repo on Hugging Face
pub const REPO: &str = "BAAI/bge-small-en-v1.5";

/// The revision of its repo pinned, which X8 measured
pub const REVISION: &str = "5c38ec7c405ec4b44b94cc5a9bb96e735b38267a";

/// The model's name and revision, which each document's vectors are kept with
pub const MODEL: &str = "BAAI/bge-small-en-v1.5@5c38ec7c405e";

/// Its config, as the model's files name it
pub const CONFIG: &str = "config.json";

/// Its tokenizer, as the model's files name it
pub const TOKENIZER: &str = "tokenizer.json";

/// Its weights, as the model's files name it
pub const SAFETENSORS: &str = "model.safetensors";

/// Each file the model is built from, with the SHA-256 of its bytes at [`REVISION`]
pub const FILES: [(&str, &str); 3] = [
    (
        CONFIG,
        "094f8e891b932f2000c92cfc663bac4c62069f5d8af5b5278c4306aef3084750",
    ),
    (
        TOKENIZER,
        "d241a60d5e8f04cc1b2b3e9ef7a4921b27bf526d9f6050ab90f9267a1f9e5c66",
    ),
    (
        SAFETENSORS,
        "3c9f31665447c8911517620762200d2245a2518d6e7208acc78cd9db317e21ad",
    ),
];

/// The most bytes one object of a file holds, which a pool keeping every object inline must hold
pub const CHUNK: usize = 8 << 20;

/// How long one file's download may take, the weights' 128 MiB over a slow link included
const DOWNLOAD_WAIT: Duration = Duration::from_secs(30 * 60);

/// The model's three files' bytes, each checked against its pin
#[derive(Clone)]
pub struct Weights {
    /// Its config, as JSON
    pub config: Vec<u8>,
    /// Its tokenizer, as JSON
    pub tokenizer: Vec<u8>,
    /// Its weights, as safetensors
    pub model: Vec<u8>,
}

/// A file whose bytes aren't the pinned file's
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BadWeights {
    /// The file's name
    pub file: String,
    /// Where it was read from
    pub from: String,
    /// The SHA-256 its bytes have
    pub sha256: String,
}

impl std::fmt::Display for BadWeights {
    /// Says which file isn't the pinned one, and where it came from
    ///
    /// # Arguments
    ///
    /// * `f` - The formatter to write to
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{}'s {} from {} has SHA-256 {}, not the one pinned for revision {REVISION}",
            REPO, self.file, self.from, self.sha256
        )
    }
}

impl std::error::Error for BadWeights {}

/// Where the service took the model's files from as it loaded them
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Taken {
    /// Each from shoal, where an earlier start kept them
    Kept,
    /// Some from the directory the config names, then kept in shoal
    Imported,
    /// Some from Hugging Face, then kept in shoal
    Fetched,
}

/// The path one chunk of a file is kept at in the models' bucket
///
/// # Arguments
///
/// * `file` - The file's name, such as `model.safetensors`
/// * `chunk` - Which chunk of it, from 0
pub fn object_path(file: &str, chunk: usize) -> String {
    format!("{REPO}/{REVISION}/{file}/{chunk:04}")
}

/// A file as shoal keeps it, its chunks read in turn until one isn't there, or `None` if it keeps
/// none of it
///
/// # Arguments
///
/// * `store` - The store whose models' bucket keeps it
/// * `file` - The file's name
async fn kept<B: Backend>(store: &Store<B>, file: &str) -> anyhow::Result<Option<Vec<u8>>> {
    let mut bytes = Vec::new();
    let mut chunk = 0;
    // each chunk in turn, until the first that isn't there
    while let Some(read) = store.model_object(&object_path(file, chunk)).await? {
        bytes.extend_from_slice(&read);
        chunk += 1;
    }
    Ok((chunk > 0).then_some(bytes))
}

/// Keeps a file in shoal, a chunk an object, over whatever its paths held
///
/// # Arguments
///
/// * `store` - The store whose models' bucket keeps it
/// * `file` - The file's name
/// * `bytes` - Its bytes, checked
async fn keep<B: Backend>(store: &Store<B>, file: &str, bytes: &[u8]) -> anyhow::Result<()> {
    for (chunk, part) in bytes.chunks(CHUNK).enumerate() {
        store
            .keep_model_object(&object_path(file, chunk), part, "application/octet-stream")
            .await?;
    }
    Ok(())
}

/// The SHA-256 of some bytes, in lowercase hex
///
/// # Arguments
///
/// * `bytes` - The bytes
fn sha256(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// Checks a file's bytes against its pin, refusing any other bytes
///
/// # Arguments
///
/// * `file` - The file's name
/// * `bytes` - Its bytes
/// * `from` - Where they were read from, which a refusal names
pub fn check(file: &str, bytes: &[u8], from: &str) -> Result<(), BadWeights> {
    // its pin, which every file the model is built from has
    let pinned = FILES
        .iter()
        .find(|(name, _)| *name == file)
        .map(|(_, pin)| *pin);
    let sha256 = sha256(bytes);
    if pinned == Some(sha256.as_str()) {
        return Ok(());
    }
    Err(BadWeights {
        file: file.to_string(),
        from: from.to_string(),
        sha256,
    })
}

impl Weights {
    /// The model's files from one directory, such as a Hugging Face snapshot's, each checked
    ///
    /// # Arguments
    ///
    /// * `dir` - The directory holding all three
    pub fn from_dir(dir: &Path) -> anyhow::Result<Weights> {
        // each file read whole and checked against its pin
        let read = |file: &str| -> anyhow::Result<Vec<u8>> {
            let path = dir.join(file);
            let bytes = std::fs::read(&path)
                .map_err(|error| anyhow::anyhow!("reading {}: {error}", path.display()))?;
            check(file, &bytes, &path.display().to_string())?;
            Ok(bytes)
        };
        Ok(Weights {
            config: read(CONFIG)?,
            tokenizer: read(TOKENIZER)?,
            model: read(SAFETENSORS)?,
        })
    }

    /// Where the Hugging Face cache keeps the pinned revision's snapshot, as X8's spike left it:
    /// under `$HF_HOME`, else `~/.cache/huggingface`
    pub fn hugging_face_cache() -> Option<PathBuf> {
        // the hub's own home, else the user's cache
        let home = std::env::var_os("HF_HOME").map(PathBuf::from).or_else(|| {
            std::env::var_os("HOME").map(|home| Path::new(&home).join(".cache/huggingface"))
        })?;
        let repo = format!("models--{}", REPO.replace('/', "--"));
        Some(home.join("hub").join(repo).join("snapshots").join(REVISION))
    }

    /// The model's files from shoal, or, for each it lacks, from the directory named or else
    /// from Hugging Face, each checked and the ones read from elsewhere kept in shoal
    ///
    /// A copy in shoal that fails its check is read again from elsewhere and written over.
    ///
    /// # Arguments
    ///
    /// * `store` - The store whose models' bucket keeps them
    /// * `dir` - The directory to import from, rather than Hugging Face, if the config names one
    #[instrument(name = "Weights::load", skip_all, err(Debug))]
    pub async fn load<B: Backend>(
        store: &Store<B>,
        dir: Option<&Path>,
    ) -> anyhow::Result<(Weights, Taken)> {
        let mut taken = Taken::Kept;
        let mut files = Vec::with_capacity(FILES.len());
        for (file, _) in FILES {
            // shoal's copy, if it holds one that checks
            if let Some(bytes) = kept(store, file).await? {
                match check(file, &bytes, "shoal") {
                    Ok(()) => {
                        files.push(bytes);
                        continue;
                    }
                    Err(error) => tracing::warn!(%error, "reading the model's file again"),
                }
            }
            // else the directory's, or Hugging Face's, checked and kept in shoal
            let bytes = match dir {
                Some(dir) => {
                    taken = Taken::Imported;
                    let at = dir.join(file);
                    let bytes = tokio::fs::read(&at)
                        .await
                        .map_err(|error| anyhow::anyhow!("reading {}: {error}", at.display()))?;
                    check(file, &bytes, &at.display().to_string())?;
                    bytes
                }
                None => {
                    if taken == Taken::Kept {
                        taken = Taken::Fetched;
                    }
                    fetch(file).await?
                }
            };
            keep(store, file, &bytes).await?;
            files.push(bytes);
        }
        let mut files = files.into_iter();
        let mut next = || files.next().expect("one file read for each pinned");
        let weights = Weights {
            config: next(),
            tokenizer: next(),
            model: next(),
        };
        Ok((weights, taken))
    }
}

/// Downloads one file from Hugging Face at the pinned revision, checked
///
/// # Arguments
///
/// * `file` - The file's name
#[instrument(name = "weights::fetch", skip_all, fields(file = %file), err(Debug))]
async fn fetch(file: &str) -> anyhow::Result<Vec<u8>> {
    // the pinned revision's file, through whatever redirect Hugging Face sends
    let url = format!("https://huggingface.co/{REPO}/resolve/{REVISION}/{file}");
    let client = reqwest::Client::builder().timeout(DOWNLOAD_WAIT).build()?;
    let bytes = client
        .get(&url)
        .send()
        .await?
        .error_for_status()?
        .bytes()
        .await?;
    check(file, &bytes, &url)?;
    Ok(bytes.to_vec())
}

#[cfg(test)]
mod tests {
    use super::{CHUNK, CONFIG, SAFETENSORS, Taken, Weights, check, object_path};
    use crate::store::Store;

    /// A file is checked against its pin, and any other bytes, or a file not pinned, are refused
    #[test]
    fn a_file_is_checked_against_its_pin() {
        // bytes that aren't the config's, and a name with no pin
        let refused = check(CONFIG, b"{}", "here").unwrap_err();
        assert_eq!(refused.file, CONFIG);
        assert!(refused.to_string().contains("not the one pinned"));
        assert!(check("other.json", b"{}", "here").is_err());
        assert!(object_path(SAFETENSORS, 3).starts_with("BAAI/bge-small-en-v1.5/5c38ec7c"));
        assert!(object_path(SAFETENSORS, 3).ends_with("/model.safetensors/0003"));
    }

    /// Files imported from a directory that fail their pins are refused and never kept, and
    /// ones kept in shoal, a chunk an object, are read back from it without the directory
    #[tokio::test]
    async fn weights_are_kept_in_shoal_only_once_checked() {
        let store = Store::memory();
        // a directory whose config isn't the pinned one
        let dir = std::env::temp_dir().join(format!("reef-weights-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(CONFIG), b"{}").unwrap();
        let refused = Weights::load(&store, Some(&dir)).await.err().unwrap();
        assert!(
            refused.to_string().contains("not the one pinned"),
            "{refused:#}"
        );
        assert!(
            store
                .model_object(&object_path(CONFIG, 0))
                .await
                .unwrap()
                .is_none()
        );
        std::fs::remove_dir_all(&dir).unwrap();
        // the real files, where the Hugging Face cache holds them, imported then read back
        let Some(cache) = Weights::hugging_face_cache().filter(|cache| cache.exists()) else {
            return;
        };
        let (imported, taken) = Weights::load(&store, Some(&cache)).await.unwrap();
        assert_eq!(taken, Taken::Imported);
        let missing = std::path::Path::new("/nonexistent");
        let (kept, taken) = Weights::load(&store, Some(missing)).await.unwrap();
        assert_eq!(taken, Taken::Kept);
        assert_eq!(kept.config, imported.config);
        assert_eq!(kept.model.len(), imported.model.len());
        // the weights kept as chunks no bigger than an inline object, the last one short
        let chunks = imported.model.len().div_ceil(CHUNK);
        assert!(chunks > 1);
        let last = store
            .model_object(&object_path(SAFETENSORS, chunks - 1))
            .await
            .unwrap()
            .unwrap();
        assert!(!last.is_empty() && last.len() <= CHUNK);
        let past = object_path(SAFETENSORS, chunks);
        assert!(store.model_object(&past).await.unwrap().is_none());
    }
}
