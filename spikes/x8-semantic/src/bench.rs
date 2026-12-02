//! A model priced on a project's corpus: loading it, embedding the corpus, a query, an update,
//! and the memory it and its vectors hold, beside BM25's query on the same queries
//!
//! A whole corpus's embedding is timed over `build_rounds` rounds, `[median, lo, hi]`, or taken
//! from the run that cached its vectors where that is 0, since shoal's takes minutes. Queries
//! and updates are a few warm-up rounds then the timed rounds; a query's p50 and p99 pool every
//! query of every timed round.

use serde::Serialize;
use std::hint::black_box;
use std::path::Path;
use std::time::Instant;

use x7_search::bench::{percentile, spread};
use x7_search::docs::{Corpus, Kind};
use x7_search::inhouse::InHouse;
use x7_search::{Engine as _, LIMIT, live_bytes};

use crate::chunk::Chunker;
use crate::draw::chars;
use crate::hybrid::{K, fuse};
use crate::model::{ModelName, Role, chunk_tokenizer};
use crate::vectors::Vectors;
use crate::{DEPTH, mib, ms, peak_rss};

/// How many rounds each figure takes
#[derive(Debug, Clone, Serialize)]
pub struct Settings {
    /// Whole corpus embeddings timed, or 0 to take the cached run's
    pub build_rounds: usize,
    /// Query and update rounds run and thrown away first
    pub warmup: usize,
    /// Query and update rounds timed
    pub rounds: usize,
}

/// One model's figures on one corpus
#[derive(Debug, Clone, Serialize)]
pub struct Figures {
    /// The project
    pub project: String,
    /// The model
    pub model: ModelName,
    /// How many documents its corpus holds
    pub documents: usize,
    /// How many windows they are cut into
    pub windows: usize,
    /// How many dimensions each vector has
    pub dims: usize,
    /// How many queries each round runs
    pub queries: usize,
    /// The rounds
    pub settings: Settings,
    /// The model's files on disk
    pub disk_mib: f64,
    /// Loading the model from the cache
    pub load_ms: f64,
    /// The live heap the loaded model holds
    pub model_heap_mib: f64,
    /// The corpus's vectors, as f32
    pub vectors_mib: f64,
    /// Cutting and embedding the whole corpus, `[median, lo, hi]`
    pub build_ms: [f64; 3],
    /// The process's peak resident set by the end of a whole corpus's embedding
    pub build_peak_rss_mib: f64,
    /// BM25's query, its top 10, p50
    pub bm25_p50_ms: f64,
    /// BM25's query, its top 10, p99
    pub bm25_p99_ms: f64,
    /// Embedding a query alone, p50
    pub embed_query_p50_ms: f64,
    /// Embedding a query alone, p99
    pub embed_query_p99_ms: f64,
    /// A query embedded and its top 10 found, p50
    pub search_p50_ms: f64,
    /// A query embedded and its top 10 found, p99
    pub search_p99_ms: f64,
    /// BM25's top 100 and the model's fused into a top 10, p50
    pub hybrid_p50_ms: f64,
    /// BM25's top 100 and the model's fused into a top 10, p99
    pub hybrid_p99_ms: f64,
    /// One node cut, embedded and replaced, then searched for by its title, `[median, lo, hi]`
    pub update_ms: [f64; 3],
    /// How many windows that node is
    pub update_windows: usize,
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

/// Prices one model on one corpus
///
/// # Arguments
///
/// * `corpus` - The project's documents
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
    let docs = &corpus.documents;
    // the model loaded from the cache, its heap counted
    let before = live_bytes();
    let start = Instant::now();
    let model = name.load()?;
    let load_ms = ms(start);
    let model_heap_mib = mib(live_bytes().saturating_sub(before));
    let chunker = Chunker::load(&chunk_tokenizer()?)?;
    // the whole corpus embedded each round, or the cached run's
    let (mut vectors, build_ms, build_peak_rss_mib) = if settings.build_rounds > 0 {
        let mut times = Vec::with_capacity(settings.build_rounds);
        let mut last = None;
        for round in 0..settings.build_rounds {
            eprintln!("{}: embedding round {}", name.slug(), round + 1);
            let vectors = Vectors::build(name, model.as_ref(), &chunker, docs)?;
            times.push(vectors.header.build_ms);
            last = Some(vectors);
        }
        let vectors = last.ok_or_else(|| anyhow::anyhow!("no build round ran"))?;
        let peak = vectors.header.peak_rss_mib;
        (vectors, spread(&times), peak)
    } else {
        let vectors = Vectors::load(&Vectors::stem(dir, &corpus.project, name))?;
        let (time, peak) = (vectors.header.build_ms, vectors.header.peak_rss_mib);
        (vectors, [time; 3], peak)
    };
    let windows = vectors.windows();
    let vectors_mib = mib(vectors.bytes());
    // BM25's index, for its own query and the hybrid's
    let bm25 = InHouse::build(docs)?;
    eprintln!("{}: timing queries", name.slug());
    let (bm25_p50_ms, bm25_p99_ms) = time_queries(queries, settings, |query| {
        black_box(bm25.search(query, LIMIT)?);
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
        let lexical = bm25.search(query, DEPTH)?;
        let vector = model.embed(&one(query), Role::Query)?;
        let semantic = vectors.search(&vector, DEPTH);
        black_box(fuse(&[&lexical, &semantic], K, LIMIT));
        Ok(())
    })?;
    // the node of median length, given a new line each round, cut, embedded and replaced
    eprintln!("{}: timing updates", name.slug());
    let mut nodes: Vec<(usize, &x7_search::docs::Document)> = docs
        .iter()
        .enumerate()
        .filter(|(_, doc)| doc.kind == Kind::Node)
        .collect();
    nodes.sort_by_key(|(_, doc)| chars(doc));
    let (index, node) = *nodes
        .get(nodes.len() / 2)
        .ok_or_else(|| anyhow::anyhow!("the corpus has no node"))?;
    let mut times = Vec::with_capacity(settings.rounds);
    let mut update_windows = 0;
    for round in 0..settings.warmup + settings.rounds {
        let mut changed = node.clone();
        changed.body = format!("{}\nUpdated in round {round}.", node.body);
        // the replace, and a search for the node by its title
        let start = Instant::now();
        let chunks = chunker.chunk(index, &changed)?;
        let texts: Vec<String> = chunks.iter().map(|chunk| chunk.text.clone()).collect();
        let embedded = model.embed(&texts, Role::Passage)?;
        vectors.replace(&chunks, &embedded);
        let vector = model.embed(&one(&changed.title), Role::Query)?;
        black_box(vectors.search(&vector, LIMIT));
        let elapsed = ms(start);
        update_windows = chunks.len();
        if round >= settings.warmup {
            times.push(elapsed);
        }
    }
    Ok(Figures {
        project: corpus.project.clone(),
        model: name,
        documents: docs.len(),
        windows,
        dims: model.dims(),
        queries: queries.len(),
        settings: settings.clone(),
        disk_mib: mib(model.disk_bytes() as usize),
        load_ms,
        model_heap_mib,
        vectors_mib,
        build_ms,
        build_peak_rss_mib,
        bm25_p50_ms,
        bm25_p99_ms,
        embed_query_p50_ms,
        embed_query_p99_ms,
        search_p50_ms,
        search_p99_ms,
        hybrid_p50_ms,
        hybrid_p99_ms,
        update_ms: spread(&times),
        update_windows,
        peak_rss_mib: mib(peak_rss()?),
    })
}
