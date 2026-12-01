//! Each engine timed on a project's corpus: build, search, update and grep, with the memory its
//! index holds, and a sweep of build, memory and search over the corpus copied many times over
//!
//! Every figure is a few warm-up rounds then the timed rounds. A build, an update and a grep are
//! given as `[median, lo, hi]` over the timed rounds; a search pools every query of every timed
//! round and gives its p50 and p99.

use serde::Serialize;
use std::collections::BTreeMap;
use std::hint::black_box;
use std::time::Instant;

use crate::docs::{Corpus, Document, Kind};
use crate::queries::Pattern;
use crate::{Engine, LIMIT, live_bytes};

/// How many rounds each figure takes, and the sweep's sizes
#[derive(Debug, Clone, Serialize)]
pub struct Settings {
    /// Rounds run and thrown away first
    pub warmup: usize,
    /// Rounds timed
    pub rounds: usize,
    /// How many copies of the corpus each point of the sweep indexes, if it is swept
    pub sweep: Vec<usize>,
}

/// One point of the sweep
#[derive(Debug, Clone, Serialize)]
pub struct Point {
    /// How many copies of the corpus it indexed
    pub copies: usize,
    /// How many documents that is
    pub documents: usize,
    /// A build's time, `[median, lo, hi]`
    pub build_ms: [f64; 3],
    /// The live heap the index holds
    pub memory_mib: f64,
    /// A query's p50, pooled over the rounds
    pub search_p50_ms: f64,
    /// A query's p99, pooled over the rounds
    pub search_p99_ms: f64,
}

/// One engine's figures on one corpus
#[derive(Debug, Clone, Serialize)]
pub struct Figures {
    /// The engine
    pub engine: &'static str,
    /// A whole build's time, `[median, lo, hi]`
    pub build_ms: [f64; 3],
    /// A query's p50, pooled over the rounds
    pub search_p50_ms: f64,
    /// A query's p99, pooled over the rounds
    pub search_p99_ms: f64,
    /// One node's document replaced until the next search finds it, `[median, lo, hi]`
    pub update_ms: [f64; 3],
    /// One pattern grepped over every document, averaged over the patterns, `[median, lo, hi]`
    pub grep_ms: [f64; 3],
    /// Each pattern's count of matching lines
    pub grep_lines: Vec<usize>,
    /// The live heap the index holds after its build, the writer kept
    pub memory_mib: f64,
    /// The sweep's points, if it was swept
    pub sweep: Vec<Point>,
}

/// Every engine's figures on one corpus
#[derive(Debug, Clone, Serialize)]
pub struct Report {
    /// The project
    pub project: String,
    /// How many documents of each kind its corpus holds
    pub counts: BTreeMap<Kind, usize>,
    /// How many documents in all
    pub documents: usize,
    /// How many queries each search round runs
    pub queries: usize,
    /// The rounds
    pub settings: Settings,
    /// Each engine's figures
    pub engines: Vec<Figures>,
}

/// A median with the lowest and highest of a set of times
///
/// # Arguments
///
/// * `times` - The times, in milliseconds
pub fn spread(times: &[f64]) -> [f64; 3] {
    // sort them, then take the middle and both ends
    let mut sorted = times.to_vec();
    sorted.sort_by(f64::total_cmp);
    let n = sorted.len();
    let median = if n % 2 == 1 {
        sorted[n / 2]
    } else {
        (sorted[n / 2 - 1] + sorted[n / 2]) / 2.0
    };
    [median, sorted[0], sorted[n - 1]]
}

/// A percentile of a set of times, by nearest rank
///
/// # Arguments
///
/// * `times` - The times, in milliseconds
/// * `percent` - The percentile, such as 99
pub fn percentile(times: &[f64], percent: f64) -> f64 {
    // the value at the rank that percent of the sorted times reach
    let mut sorted = times.to_vec();
    sorted.sort_by(f64::total_cmp);
    let rank = ((percent / 100.0) * sorted.len() as f64).ceil() as usize;
    sorted[rank.clamp(1, sorted.len()) - 1]
}

/// Milliseconds since an instant
///
/// # Arguments
///
/// * `start` - When the timing started
fn ms(start: Instant) -> f64 {
    start.elapsed().as_secs_f64() * 1e3
}

/// Bytes as mebibytes
///
/// # Arguments
///
/// * `bytes` - How many bytes
fn mib(bytes: usize) -> f64 {
    bytes as f64 / (1024.0 * 1024.0)
}

/// Times whole builds of an index
///
/// # Arguments
///
/// * `docs` - The documents to index
/// * `settings` - The rounds
fn time_builds<E: Engine>(docs: &[Document], settings: &Settings) -> anyhow::Result<[f64; 3]> {
    // build it again each round, its drop left out of the time
    let mut times = Vec::with_capacity(settings.rounds);
    for round in 0..settings.warmup + settings.rounds {
        let start = Instant::now();
        let index = E::build(docs)?;
        let elapsed = ms(start);
        drop(black_box(index));
        if round >= settings.warmup {
            times.push(elapsed);
        }
    }
    Ok(spread(&times))
}

/// Builds the index whose memory and queries are measured, with the live heap it added
///
/// # Arguments
///
/// * `docs` - The documents to index
fn measured_build<E: Engine>(docs: &[Document]) -> anyhow::Result<(E, f64)> {
    // the live heap before and after the build, the documents already loaded
    let before = live_bytes();
    let index = E::build(docs)?;
    let after = live_bytes();
    Ok((index, mib(after.saturating_sub(before))))
}

/// Times every query, every round, pooled: their p50 and p99
///
/// # Arguments
///
/// * `index` - The index to search
/// * `queries` - The queries' text
/// * `settings` - The rounds
fn time_searches<E: Engine>(
    index: &E,
    queries: &[String],
    settings: &Settings,
) -> anyhow::Result<(f64, f64)> {
    // each query alone, its hits kept from being optimized away
    let mut times = Vec::with_capacity(settings.rounds * queries.len());
    for round in 0..settings.warmup + settings.rounds {
        for query in queries {
            let start = Instant::now();
            let hits = index.search(query, LIMIT)?;
            let elapsed = ms(start);
            black_box(hits);
            if round >= settings.warmup {
                times.push(elapsed);
            }
        }
    }
    Ok((percentile(&times, 50.0), percentile(&times, 99.0)))
}

/// Times grep: each round, every pattern over every document, averaged over the patterns
///
/// # Arguments
///
/// * `index` - The index whose text is grepped
/// * `patterns` - The patterns
/// * `settings` - The rounds
fn time_greps<E: Engine>(
    index: &E,
    patterns: &[Pattern],
    settings: &Settings,
) -> anyhow::Result<([f64; 3], Vec<usize>)> {
    // each pattern's regex, built once, as a command would before it reads anything
    let regexes = patterns
        .iter()
        .map(Pattern::regex)
        .collect::<anyhow::Result<Vec<_>>>()?;
    let mut times = Vec::with_capacity(settings.rounds);
    let mut lines = Vec::new();
    for round in 0..settings.warmup + settings.rounds {
        // the time for every pattern, and each one's count of matching lines
        let start = Instant::now();
        let counts = regexes
            .iter()
            .map(|regex| index.grep(regex).map(|found| found.len()))
            .collect::<anyhow::Result<Vec<_>>>()?;
        let elapsed = ms(start) / regexes.len() as f64;
        if round >= settings.warmup {
            times.push(elapsed);
        }
        lines = counts;
    }
    Ok((spread(&times), lines))
}

/// Times replacing one node's document until the next search finds the change
///
/// # Arguments
///
/// * `index` - The index to change
/// * `docs` - The documents it holds
/// * `settings` - The rounds
fn time_updates<E: Engine>(
    index: &mut E,
    docs: &[Document],
    settings: &Settings,
) -> anyhow::Result<[f64; 3]> {
    // the first node's document, given a new word each round
    let node = docs
        .iter()
        .find(|doc| doc.kind == Kind::Node)
        .ok_or_else(|| anyhow::anyhow!("the corpus has no node"))?;
    let mut times = Vec::with_capacity(settings.rounds);
    for round in 0..settings.warmup + settings.rounds {
        let word = format!("zzupdated{round}");
        let mut changed = node.clone();
        changed.body = format!("{}\n{word}", node.body);
        // the replace, and the search that must find it
        let start = Instant::now();
        index.replace(changed)?;
        let hits = index.search(&word, LIMIT)?;
        let elapsed = ms(start);
        anyhow::ensure!(
            hits.first().is_some_and(|hit| hit.link == node.link),
            "{} didn't find `{word}` in {} after its update",
            E::NAME,
            node.link
        );
        if round >= settings.warmup {
            times.push(elapsed);
        }
    }
    Ok(spread(&times))
}

/// One engine's figures on a corpus
///
/// # Arguments
///
/// * `corpus` - The project's documents
/// * `queries` - The queries' text
/// * `patterns` - The grep patterns
/// * `settings` - The rounds, and the sweep's sizes
pub fn run<E: Engine>(
    corpus: &Corpus,
    queries: &[String],
    patterns: &[Pattern],
    settings: &Settings,
) -> anyhow::Result<Figures> {
    let docs = &corpus.documents;
    // whole builds, then the index the rest is measured on
    eprintln!("{}: building {} documents", E::NAME, docs.len());
    let build_ms = time_builds::<E>(docs, settings)?;
    let (mut index, memory_mib) = measured_build::<E>(docs)?;
    // queries and grep, then updates, which change the index
    eprintln!("{}: searching and grepping", E::NAME);
    let (search_p50_ms, search_p99_ms) = time_searches(&index, queries, settings)?;
    let (grep_ms, grep_lines) = time_greps(&index, patterns, settings)?;
    let update_ms = time_updates(&mut index, docs, settings)?;
    drop(index);
    // the sweep: the corpus copied over, built, measured and searched at each size
    let mut sweep = Vec::new();
    for &copies in &settings.sweep {
        let copied = corpus.copied(copies);
        eprintln!(
            "{}: sweep ×{copies}, {} documents",
            E::NAME,
            copied.documents.len()
        );
        let build_ms = time_builds::<E>(&copied.documents, settings)?;
        let (index, memory_mib) = measured_build::<E>(&copied.documents)?;
        let (search_p50_ms, search_p99_ms) = time_searches(&index, queries, settings)?;
        sweep.push(Point {
            copies,
            documents: copied.documents.len(),
            build_ms,
            memory_mib,
            search_p50_ms,
            search_p99_ms,
        });
    }
    Ok(Figures {
        engine: E::NAME,
        build_ms,
        search_p50_ms,
        search_p99_ms,
        update_ms,
        grep_ms,
        grep_lines,
        memory_mib,
        sweep,
    })
}

/// How one figure of an engine's is printed in the report's table
type Cell = Box<dyn Fn(&Figures) -> String>;

/// Prints a report as a table, a row for each figure and a column for each engine
///
/// # Arguments
///
/// * `report` - The report to print
pub fn print(report: &Report) {
    // what was measured
    println!(
        "{}: {} documents {:?}, {} queries, {} warm-up + {} rounds",
        report.project,
        report.documents,
        report.counts,
        report.queries,
        report.settings.warmup,
        report.settings.rounds
    );
    let spread = |s: [f64; 3]| format!("{:.3} [{:.3}, {:.3}]", s[0], s[1], s[2]);
    // a row for each figure
    let rows: Vec<(&str, Cell)> = vec![
        ("build ms", Box::new(move |f| spread(f.build_ms))),
        (
            "search p50 ms",
            Box::new(|f| format!("{:.4}", f.search_p50_ms)),
        ),
        (
            "search p99 ms",
            Box::new(|f| format!("{:.4}", f.search_p99_ms)),
        ),
        ("update ms", Box::new(move |f| spread(f.update_ms))),
        ("grep ms", Box::new(move |f| spread(f.grep_ms))),
        ("grep lines", Box::new(|f| format!("{:?}", f.grep_lines))),
        ("memory MiB", Box::new(|f| format!("{:.2}", f.memory_mib))),
    ];
    print!("{:<16}", "");
    for figures in &report.engines {
        print!("{:<34}", figures.engine);
    }
    println!();
    for (name, cell) in rows {
        print!("{name:<16}");
        for figures in &report.engines {
            print!("{:<34}", cell(figures));
        }
        println!();
    }
    // the sweep's points, an engine at a time
    for figures in &report.engines {
        for point in &figures.sweep {
            println!(
                "{} ×{} ({} docs): build {}, memory {:.2} MiB, search p50 {:.4} p99 {:.4}",
                figures.engine,
                point.copies,
                point.documents,
                spread(point.build_ms),
                point.memory_mib,
                point.search_p50_ms,
                point.search_p99_ms
            );
        }
    }
}
