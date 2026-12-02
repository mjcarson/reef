//! How fast bge embeds reef's longest windows at each batch size, to pick the batch the runs use
//!
//! It leaves glibc's malloc as it is, so run it with `MALLOC_MMAP_THRESHOLD_=33554432
//! MALLOC_TRIM_THRESHOLD_=2147483647 MALLOC_TOP_PAD_=268435456 MALLOC_ARENA_MAX=1` in the
//! environment to time what the spike's own commands run with.

use std::time::Instant;

use x7_search::docs::Corpus;
use x8_semantic::chunk::Chunker;
use x8_semantic::model::{ModelName, Role, chunk_tokenizer};

/// Times bge over the 128 longest windows of reef/central at each batch size asked for
///
/// Usage: `batch <bge-small|bge-base> <BATCH>...`, every size of both models by default.
fn main() -> anyhow::Result<()> {
    // the model and sizes asked for, else all of them
    let args: Vec<String> = std::env::args().skip(1).collect();
    let names = match args.first().map(String::as_str) {
        Some("bge-small") => vec![ModelName::BgeSmall],
        Some("bge-base") => vec![ModelName::BgeBase],
        _ => vec![ModelName::BgeSmall, ModelName::BgeBase],
    };
    let sizes: Vec<usize> = args
        .iter()
        .skip(1)
        .filter_map(|arg| arg.parse().ok())
        .collect();
    let sizes = if sizes.is_empty() {
        vec![1, 4, 8, 16, 32]
    } else {
        sizes
    };
    // reef's windows, the longest first
    let corpus = Corpus::load(std::path::Path::new("../x7-search/corpus/reef.json"))?;
    let chunker = Chunker::load(&chunk_tokenizer()?)?;
    let mut texts: Vec<String> = chunker
        .chunks(&corpus.documents)?
        .into_iter()
        .map(|chunk| chunk.text)
        .collect();
    texts.sort_by_key(|text| std::cmp::Reverse(text.len()));
    texts.truncate(128);
    for name in names {
        for &batch in &sizes {
            // one pass over them at this batch size
            let model = name.load_batched(batch)?;
            let start = Instant::now();
            model.embed(&texts, Role::Passage)?;
            let secs = start.elapsed().as_secs_f64();
            println!(
                "{} batch {batch:>2}: {:.2} s, {:.1} windows/s",
                name.slug(),
                secs,
                texts.len() as f64 / secs
            );
        }
    }
    Ok(())
}
