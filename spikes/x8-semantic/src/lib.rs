//! X8's spike: a project's knowledge searched by embeddings and by a BM25 hybrid, against BM25
//!
//! It indexes X7's corpora (`spikes/x7-search/corpus`) as X7 did, with X7's in-house BM25
//! ([`x7_search::inhouse::InHouse`]), and beside it with three embedding models: model2vec's
//! static `potion-retrieval-32M`, and `bge-small-en-v1.5` and `bge-base-en-v1.5` on candle. Each
//! document is cut into [`chunk`]s a model embeds whole, and scored by its best chunk. A
//! [`hybrid`] fuses BM25's ranking with a model's by Reciprocal Rank Fusion. [`rank`] places
//! each query's answer on every engine, and [`bench`] prices each model: embedding a corpus, a
//! query, an update, its memory.

pub mod bench;
pub mod chunk;
pub mod draw;
pub mod hybrid;
pub mod model;
pub mod queries;
pub mod rank;
pub mod vectors;

/// How many hits each engine's ranking keeps for fusing
pub const DEPTH: usize = 100;

/// Milliseconds since an instant
///
/// # Arguments
///
/// * `start` - When the timing started
pub fn ms(start: std::time::Instant) -> f64 {
    start.elapsed().as_secs_f64() * 1e3
}

/// Bytes as mebibytes
///
/// # Arguments
///
/// * `bytes` - How many bytes
pub fn mib(bytes: usize) -> f64 {
    bytes as f64 / (1024.0 * 1024.0)
}

/// This process's peak resident set so far, in bytes, from `/proc/self/status`'s `VmHWM`
pub fn peak_rss() -> anyhow::Result<usize> {
    // the line `VmHWM:   12345 kB`
    let status = std::fs::read_to_string("/proc/self/status")?;
    let line = status
        .lines()
        .find(|line| line.starts_with("VmHWM:"))
        .ok_or_else(|| anyhow::anyhow!("/proc/self/status has no VmHWM"))?;
    let kib: usize = line
        .split_whitespace()
        .nth(1)
        .ok_or_else(|| anyhow::anyhow!("VmHWM has no figure: {line}"))?
        .parse()?;
    Ok(kib * 1024)
}
