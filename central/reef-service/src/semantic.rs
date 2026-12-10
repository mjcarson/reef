//! Search by meaning: bge-small-en-v1.5 on candle, which embeds each document's windows and each
//! query, so a search finds what is asked in other words than its answer (C178)
//!
//! X8 found BM25 fused with bge-small's vectors put 0.850 of sixty agent-style queries' answers
//! in their top 5, where BM25 alone put 0.650, and lost none of BM25's. So a project's index
//! keeps a vector of each window of each document beside its BM25 ([`crate::index::vectors`]),
//! and a search fuses the two rankings ([`crate::index::fuse`]).
//!
//! - **The model is an [`Embedder`].** reef-serve's is [`model::Bge`], built from the weights
//!   [`weights`] reads from shoal, where every service over a cluster shares one copy; the tests
//!   give the service a toy of their own.
//! - **A document is cut into windows** ([`windows`]) of at most 510 wordpieces, as bge reads at
//!   most 512 with its `[CLS]` and `[SEP]`, each after the first led by its title, and it scores
//!   by its best window.
//! - **A document's vectors are known by a hash of its text** ([`text_hash`]) and the model's
//!   name, so a write that leaves a document's text as it was, such as a status set, embeds
//!   nothing, and vectors kept by another model are never read as this one's.
//! - **glibc's malloc is tuned** ([`tune_malloc`]) before a server's threads start, since candle
//!   allocates every op's output anew and glibc otherwise maps and unmaps each one, faulting its
//!   pages in again (note `candle-malloc`). Since the tuning stops glibc trimming, a server
//!   gives what it frees back on a timer ([`crate::malloc::keep_trimming`], C213).

pub mod model;
pub mod weights;
pub mod windows;

use sha2::{Digest, Sha256};

use crate::index::Document;

/// A model that embeds a document's windows and a query, each as one L2-normalised vector
pub trait Embedder: Send + Sync {
    /// The model's name and revision, kept with each document's vectors, so another model's
    /// are never read as this one's
    fn model(&self) -> &str;

    /// How many dimensions its vectors have
    fn dims(&self) -> usize;

    /// A document's windows, each a text the model embeds whole, its first window first
    ///
    /// # Arguments
    ///
    /// * `doc` - The document to cut
    fn windows(&self, doc: &Document) -> anyhow::Result<Vec<String>>;

    /// Each window's vector, one after another in one buffer
    ///
    /// # Arguments
    ///
    /// * `windows` - The windows to embed, as [`Embedder::windows`] cut them
    fn passages(&self, windows: &[String]) -> anyhow::Result<Vec<f32>>;

    /// A query's vector
    ///
    /// # Arguments
    ///
    /// * `text` - The query's words
    fn query(&self, text: &str) -> anyhow::Result<Vec<f32>>;
}

/// The hash a document's vectors are known by: the first 8 bytes of the SHA-256 of the model's
/// name and the text its windows are cut from
///
/// # Arguments
///
/// * `model` - The model's name and revision, as [`Embedder::model`] gives it
/// * `doc` - The document
pub fn text_hash(model: &str, doc: &Document) -> u64 {
    // the model's name, then a byte no name holds, then the text the windows are cut from
    let mut hasher = Sha256::new();
    hasher.update(model.as_bytes());
    hasher.update([0u8]);
    hasher.update(windows::text(doc).as_bytes());
    let digest = hasher.finalize();
    let mut first = [0u8; 8];
    first.copy_from_slice(&digest[..8]);
    u64::from_le_bytes(first)
}

/// The cosine of two normalised vectors, their dot product
///
/// # Arguments
///
/// * `a` - One vector
/// * `b` - The other, of as many dimensions
pub fn dot(a: &[f32], b: &[f32]) -> f32 {
    a.iter().zip(b).map(|(x, y)| x * y).sum()
}

#[cfg(all(target_os = "linux", target_env = "gnu"))]
unsafe extern "C" {
    /// Sets one of glibc's malloc parameters, answering 1 where it took
    fn mallopt(param: i32, value: i32) -> i32;
}

/// glibc's parameter for the size past which a request is mapped on its own
#[cfg(all(target_os = "linux", target_env = "gnu"))]
const M_MMAP_THRESHOLD: i32 = -3;

/// glibc's parameter for how much free memory at the heap's top it keeps before trimming
#[cfg(all(target_os = "linux", target_env = "gnu"))]
const M_TRIM_THRESHOLD: i32 = -1;

/// glibc's parameter for how much more than asked it grows the heap by
#[cfg(all(target_os = "linux", target_env = "gnu"))]
const M_TOP_PAD: i32 = -2;

/// How much more than asked [`tune_malloc`] has glibc grow the heap by, and so how much free
/// memory at the main heap's top a trim keeps ([`crate::malloc::trim`])
pub const TOP_PAD: usize = 256 << 20;

/// Tunes glibc's malloc for candle, before any thread of the process starts
///
/// candle allocates every op's output tensor anew. glibc maps any request past its threshold on
/// its own and unmaps it when freed, so the next op faults every page in again: on X8, bge spent
/// 38% of its time in the kernel. A 32 MiB threshold keeps those buffers on the heap, a trim
/// threshold of `i32::MAX` keeps the heap from shrinking under them, and a top pad of 256 MiB
/// grows it in large steps. X8 also kept glibc to one arena, but that slows every other
/// thread's allocations, so a server leaves it.
///
/// With no trim threshold, no arena ever gives back what it frees, so a server that tunes it
/// also trims on a timer ([`crate::malloc::keep_trimming`]).
///
/// # Safety
///
/// glibc's `mallopt` isn't safe while another thread allocates, so it must be called before the
/// process starts any thread.
pub unsafe fn tune_malloc() {
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    for (param, value) in [
        (M_MMAP_THRESHOLD, 32 << 20),
        (M_TRIM_THRESHOLD, i32::MAX),
        (M_TOP_PAD, TOP_PAD as i32),
    ] {
        // SAFETY: the caller has started no thread, and mallopt only sets a parameter
        let took = unsafe { mallopt(param, value) };
        if took != 1 {
            eprintln!("reef: glibc refused mallopt({param}, {value})");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{text_hash, windows};
    use crate::index::documents::{Document, Facets, Kind, Scope, Source};

    /// A note's document in a plan's scope
    ///
    /// # Arguments
    ///
    /// * `body` - Its body
    fn note(body: &str) -> Document {
        Document {
            scope: Scope::Plan("central".to_string()),
            source: Source::Note("n".to_string()),
            link: "note:n".to_string(),
            kind: Kind::Note,
            title: "n".to_string(),
            description: String::new(),
            body: body.to_string(),
            facets: Facets::default(),
        }
    }

    /// A document's hash moves with its text and its model, and with nothing else
    #[test]
    fn a_hash_moves_with_the_text_and_the_model() {
        // the same text by the same model, though its facets differ
        let mut doc = note("kept as argon2 hashes");
        let hash = text_hash("bge", &doc);
        doc.facets.note_type = Some("gotcha".to_string());
        assert_eq!(text_hash("bge", &doc), hash);
        // another text, or another model
        assert_ne!(text_hash("bge", &note("kept as bcrypt hashes")), hash);
        assert_ne!(text_hash("potion", &doc), hash);
    }

    /// A knowledge document's text and hash are as they were before code was searched, so no
    /// kept vector is embedded again (C206): the hash is SHA-256's of the model, a zero byte and
    /// the text, worked out apart from this code
    #[test]
    fn a_knowledge_hash_is_pinned() {
        let doc = note("kept as argon2 hashes");
        assert_eq!(windows::text(&doc), "n\nkept as argon2 hashes");
        assert_eq!(text_hash("bge", &doc), 11502479980131991887);
    }
}
