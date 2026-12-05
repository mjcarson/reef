//! A model priced on a project's code: loading it, embedding windows, a query and a search, and
//! the memory it and its vectors hold, with the whole repo's embedding from the cached run
//!
//! The rate a model embeds at is timed on a fixed sample of the project's windows, drawn by a
//! seed so every model embeds the same ones, over `rounds` rounds, `[median, lo, hi]`. Queries
//! are a few warm-up rounds then the timed rounds; a query's p50 and p99 pool every query of
//! every timed round. The whole repo's embedding, and the process's peak resident set by its
//! end, are the run that cached its vectors, since each takes minutes to hours.

use serde::Serialize;
use std::hint::black_box;
use std::path::Path;
use std::time::Instant;

use x7_search::LIMIT;
use x7_search::bench::{percentile, spread};
use x7_search::live_bytes;
use x8_semantic::model::Role;
use x8_semantic::{mib, ms, peak_rss};

use crate::DEPTH;
use crate::bm25::Words;
use crate::chunk::Chunker;
use crate::corpus::Corpus;
use crate::fuse::{K, fuse};
use crate::model::{ModelName, chunk_tokenizer};
use crate::vectors::{Vectors, sample};

/// How many rounds and windows each figure takes
#[derive(Debug, Clone, Serialize)]
pub struct Settings {
    /// How many windows the rate is timed on
    pub sample: usize,
    /// The sample's seed
    pub seed: u64,
    /// How many windows a forward pass embeds
    pub batch: usize,
    /// Rate rounds timed
    pub rate_rounds: usize,
    /// Query rounds run and thrown away first
    pub warmup: usize,
    /// Query rounds timed
    pub rounds: usize,
}

/// One model's figures on one project's code
#[derive(Debug, Clone, Serialize)]
pub struct Figures {
    /// The project
    pub project: String,
    /// The commit its code was read at
    pub commit: String,
    /// The model
    pub model: ModelName,
    /// How many items its code holds
    pub items: usize,
    /// How many windows they are cut into
    pub windows: usize,
    /// How many wordpieces the windows hold, by bge's tokenizer
    pub sample_wordpieces: usize,
    /// How many dimensions each vector has
    pub dims: usize,
    /// How many queries each round runs
    pub queries: usize,
    /// The rounds
    pub settings: Settings,
    /// How many threads the process could run on
    pub threads: usize,
    /// The model's files on disk
    pub disk_mib: f64,
    /// Loading the model from the cache
    pub load_ms: f64,
    /// The live heap the loaded model holds
    pub model_heap_mib: f64,
    /// The repo's vectors, as f32
    pub vectors_mib: f64,
    /// Windows embedded a second, over the sample, `[median, lo, hi]`
    pub windows_per_s: [f64; 3],
    /// Cutting the whole repo into windows, from the cached run
    pub cut_ms: f64,
    /// Embedding the whole repo's windows, from the cached run
    pub embed_ms: f64,
    /// The cached run's peak resident set, by the end of the whole repo's embedding
    pub embed_peak_rss_mib: f64,
    /// BM25's query, its top 10, p50
    pub bm25_p50_ms: f64,
    /// BM25's query, its top 10, p99
    pub bm25_p99_ms: f64,
    /// Embedding a query alone, p50
    pub embed_query_p50_ms: f64,
    /// Embedding a query alone, p99
    pub embed_query_p99_ms: f64,
    /// A query embedded and its top 10 items found, p50
    pub search_p50_ms: f64,
    /// A query embedded and its top 10 items found, p99
    pub search_p99_ms: f64,
    /// BM25's top 100 and the model's fused into a top 10, p50
    pub hybrid_p50_ms: f64,
    /// BM25's top 100 and the model's fused into a top 10, p99
    pub hybrid_p99_ms: f64,
    /// The process's peak resident set at the end
    pub peak_rss_mib: f64,
}

/// Times one query over every round, pooling every query of every timed round
///
/// # Arguments
///
/// * `queries` - The queries' text
/// * `settings` - The rounds
/// * `run` - One query, run
fn time_queries<F: FnMut(&str) -> anyhow::Result<()>>(
    queries: &[String],
    settings: &Settings,
    mut run: F,
) -> anyhow::Result<(f64, f64)> {
    let mut times = Vec::with_capacity(settings.rounds * queries.len());
    for round in 0..settings.warmup + settings.rounds {
        for query in queries {
            // each query alone, kept once warmed up
            let start = Instant::now();
            run(query)?;
            let elapsed = ms(start);
            if round >= settings.warmup {
                times.push(elapsed);
            }
        }
    }
    Ok((percentile(&times, 50.0), percentile(&times, 99.0)))
}

/// Prices one model on one project's code
///
/// # Arguments
///
/// * `corpus` - The project's items
/// * `queries` - The project's queries' text
/// * `name` - The model
/// * `dir` - The folder `embed` cached vectors in
/// * `settings` - The rounds
pub fn run(
    corpus: &Corpus,
    queries: &[String],
    name: ModelName,
    dir: &Path,
    settings: &Settings,
) -> anyhow::Result<Figures> {
    // the model loaded from the cache, its heap counted
    let before = live_bytes();
    let start = Instant::now();
    let model = name.load(settings.batch)?;
    let load_ms = ms(start);
    let model_heap_mib = mib(live_bytes().saturating_sub(before));
    // the repo's windows, and the sample every model embeds
    let chunker = Chunker::load(&chunk_tokenizer()?)?;
    let chunks = chunker.chunks(&corpus.items)?;
    let drawn = sample(&chunks, settings.sample, settings.seed);
    let texts: Vec<String> = drawn.iter().map(|chunk| chunk.text.clone()).collect();
    let sample_wordpieces = texts
        .iter()
        .map(|text| chunker.count(text))
        .sum::<anyhow::Result<usize>>()?;
    // the rate, a whole pass over the sample each round
    let mut rates = Vec::with_capacity(settings.rate_rounds);
    for round in 0..settings.rate_rounds {
        let start = Instant::now();
        black_box(model.embed(&texts, Role::Passage)?);
        let secs = ms(start) / 1e3;
        eprintln!(
            "{}: round {} embedded {} windows in {secs:.1} s",
            name.slug(),
            round + 1,
            texts.len()
        );
        rates.push(texts.len() as f64 / secs);
    }
    // the cached run's whole repo, and its vectors for searching
    let vectors = Vectors::load(&Vectors::stem(dir, &corpus.project, name))?;
    anyhow::ensure!(
        vectors.header.commit == corpus.commit && vectors.windows() == chunks.len(),
        "{}'s {} vectors aren't of its corpus; embed it again",
        corpus.project,
        name.slug()
    );
    // BM25's index, for its own query and the hybrid's
    let words = Words::build(&corpus.items)?;
    eprintln!("{}: timing queries", name.slug());
    let (bm25_p50_ms, bm25_p99_ms) = time_queries(queries, settings, |query| {
        black_box(words.search(query, LIMIT)?);
        Ok(())
    })?;
    let one = |query: &str| vec![query.to_string()];
    let (embed_query_p50_ms, embed_query_p99_ms) = time_queries(queries, settings, |query| {
        black_box(model.embed(&one(query), Role::Query)?);
        Ok(())
    })?;
    let (search_p50_ms, search_p99_ms) = time_queries(queries, settings, |query| {
        let vector = model.embed(&one(query), Role::Query)?;
        black_box(vectors.search(&vector, LIMIT));
        Ok(())
    })?;
    let (hybrid_p50_ms, hybrid_p99_ms) = time_queries(queries, settings, |query| {
        let lexical = words.search(query, DEPTH)?;
        let vector = model.embed(&one(query), Role::Query)?;
        let semantic = vectors.search(&vector, DEPTH);
        black_box(fuse(&[&lexical, &semantic], K, LIMIT));
        Ok(())
    })?;
    Ok(Figures {
        project: corpus.project.clone(),
        commit: corpus.commit.clone(),
        model: name,
        items: corpus.items.len(),
        windows: chunks.len(),
        sample_wordpieces,
        dims: model.dims(),
        queries: queries.len(),
        settings: settings.clone(),
        threads: vectors.header.threads,
        disk_mib: mib(model.disk_bytes() as usize),
        load_ms,
        model_heap_mib,
        vectors_mib: mib(vectors.bytes()),
        windows_per_s: spread(&rates),
        cut_ms: vectors.header.cut_ms,
        embed_ms: vectors.header.embed_ms,
        embed_peak_rss_mib: vectors.header.peak_rss_mib,
        bm25_p50_ms,
        bm25_p99_ms,
        embed_query_p50_ms,
        embed_query_p99_ms,
        search_p50_ms,
        search_p99_ms,
        hybrid_p50_ms,
        hybrid_p99_ms,
        peak_rss_mib: mib(peak_rss()?),
    })
}
