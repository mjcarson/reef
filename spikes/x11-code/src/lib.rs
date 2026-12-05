//! X11's spike: code searched by words and by meaning, and each model priced
//!
//! Every item of a commit's Rust is read as reef's ingest reads it ([`corpus`]), and searched by
//! X7's in-house BM25 over its path, doc comments, head and source with words split at case
//! changes and underscores ([`bm25`], [`split`]), and by three embedding models over its whole
//! source cut into windows ([`chunk`], [`model`]): bge-small, which reef-serve runs already, and
//! two code-trained models, CodeRankEmbed and jina-embeddings-v2-base-code ([`jina`]). A
//! [`fuse`] joins BM25's ranking with a model's as knowledge search does. [`rank`] places each
//! judged query's answers on every engine, and [`bench`] prices each model.

pub mod bench;
pub mod bm25;
pub mod chunk;
pub mod corpus;
pub mod draw;
pub mod fuse;
pub mod jina;
pub mod model;
pub mod queries;
pub mod rank;
pub mod split;
pub mod vectors;

/// How many hits each engine's ranking keeps for fusing, as knowledge search keeps
pub const DEPTH: usize = 100;

/// The projects X11 searches
pub const PROJECTS: [&str; 2] = ["reef", "shoal"];

/// Writes a file, making its folder first
///
/// # Arguments
///
/// * `path` - Where to write it
/// * `contents` - What to write
pub fn write(path: &std::path::Path, contents: &str) -> anyhow::Result<()> {
    // the folder, then the file
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(path, contents)?;
    eprintln!("wrote {}", path.display());
    Ok(())
}
