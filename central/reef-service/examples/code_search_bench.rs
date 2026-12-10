//! Measures code search in reef-service over X11's commits and queries: recall at 5, and a
//! search's latency (C206)
//!
//! ```sh
//! cargo run --release -p reef-service --example code_search_bench
//! cargo run --release -p reef-service --example code_search_bench -- --project reef --rounds 20
//! ```
//!
//! It reads this repo at `bd96cd5` and shoal (`~/projects/shoal`, or the checkout `--shoal`
//! names) at `dbfb82e2`, as X11's spike read them: each commit's files, their modules and their
//! blobs' items through reef's own ingest ([`reef::code::code_files`],
//! [`reef::code::read_blob`]). Each item is made a document by reef-service's own
//! [`file_documents`], indexed by its own [`Index::build_code`], cut into windows and embedded by
//! its own bge-small, read from the Hugging Face cache, or the directory `--model` names. Both
//! repos take about 45 minutes of CPU to embed from nothing, so each item's vectors are cached
//! under `central/target/bench/code-search` by the hash of its text, appended as they are
//! embedded, and a run again embeds only what changed. Then, over the index reef-serve would
//! hold, ranked by [`ranked`] as a search ranks:
//!
//! - **`code-recall-at-5`**: the share of X11's eighty queries (`spikes/x11-code/queries.toml`)
//!   any of whose answers is in the fused top 5, each query embedded as a search embeds it,
//!   beside BM25's alone, by project and by style;
//! - **`code-search-p99-ms`**: this repo's forty queries asked three warm-up rounds, then
//!   `--rounds` timed ones (10 by default), each the query embedded and its fused top 10 made
//!   with snippets, p50 and p99 pooled over every query and round, and shoal's the same.

use reef_api::SearchHit;
use reef_service::index::code::{file_documents, ranked};
use reef_service::index::documents::Document;
use reef_service::index::{Index, Vectors};
use reef_service::semantic::model::Bge;
use reef_service::semantic::weights::Weights;
use reef_service::semantic::{Embedder, text_hash};
use std::collections::{BTreeMap, HashMap};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// How many untimed rounds the latency runs first
const WARMUP: usize = 3;

/// How many hits each query asks for
const TOP: usize = 10;

/// How many windows are embedded at once, between progress lines and appends to the cache
const STEP: usize = 256;

/// Each project X11 searched, and the commit it read
const PROJECTS: [(&str, &str); 2] = [("reef", "bd96cd5"), ("shoal", "dbfb82e2")];

/// X11's queries
#[derive(serde::Deserialize)]
struct Queries {
    /// Each query
    query: Vec<Asked>,
}

/// One of X11's queries
#[derive(serde::Deserialize)]
struct Asked {
    /// The project it searches
    project: String,
    /// How it is worded: `doc` or `body`
    style: String,
    /// What it asks
    text: String,
    /// Every item that answers it, as the spike links them, with no `code:`
    expect: Vec<String>,
}

/// What the bench was told
struct Args {
    /// Timed rounds of the latency
    rounds: usize,
    /// The projects to run, `reef` and `shoal` unless one is named
    projects: Vec<String>,
    /// The directory bge-small's files are read from
    model: PathBuf,
    /// shoal's checkout
    shoal: PathBuf,
}

/// How many queries found an answer in the top 5, fused and by BM25 alone, of how many asked
#[derive(Default, Clone, Copy)]
struct Placed {
    /// Found by the fused search
    fused: usize,
    /// Found by BM25 alone
    bm25: usize,
    /// Asked
    asked: usize,
}

impl Placed {
    /// Adds another's counts to its own
    ///
    /// # Arguments
    ///
    /// * `other` - The other
    fn add(&mut self, other: Placed) {
        self.fused += other.fused;
        self.bm25 += other.bm25;
        self.asked += other.asked;
    }

    /// Its recall line: the fused share, then BM25's
    ///
    /// # Arguments
    ///
    /// * `group` - The queries it counts, which the line names
    fn line(&self, group: &str) -> String {
        let share = |found: usize| found as f64 / self.asked.max(1) as f64;
        format!(
            "code-recall-at-5 {group}: BM25 + bge-small {:.4} ({}), BM25 alone {:.4} ({}), of {}",
            share(self.fused),
            self.fused,
            share(self.bm25),
            self.bm25,
            self.asked
        )
    }
}

/// Runs each project's figures
fn main() -> anyhow::Result<()> {
    // glibc's malloc tuned as reef-serve tunes it, before any thread starts
    // SAFETY: nothing has started a thread yet
    unsafe { reef_service::semantic::tune_malloc() };
    // and trimmed on reef-serve's timer, so its faults count the trims' too (C213)
    reef_service::malloc::keep_trimming(reef_service::malloc::TRIM_EVERY)?;
    let args = args(std::env::args().skip(1))?;
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let queries: Queries = toml::from_str(&std::fs::read_to_string(
        root.join("spikes/x11-code/queries.toml"),
    )?)?;
    // the model, from its checked files
    let started = Instant::now();
    let bge = Bge::load(Weights::from_dir(&args.model)?)?;
    println!("model loaded in {} ms", started.elapsed().as_millis());
    // each project's queries placed, and by style across them
    let mut by_group: BTreeMap<String, Placed> = BTreeMap::new();
    for (project, commit) in PROJECTS {
        if !args.projects.iter().any(|named| named == project) {
            continue;
        }
        let repo = match project {
            "reef" => root.clone(),
            _ => args.shoal.clone(),
        };
        for (group, placed) in run(&root, project, &repo, commit, &bge, &queries, args.rounds)? {
            by_group.entry(group).or_default().add(placed);
        }
    }
    let mut all = Placed::default();
    for (group, placed) in &by_group {
        if !group.contains(' ') {
            all.add(*placed);
        }
    }
    for (group, placed) in &by_group {
        println!("{}", placed.line(group));
    }
    println!("{}", all.line("all"));
    Ok(())
}

/// Reads one project's items at a commit through reef's ingest, as documents of reef-service's
/// code index, with how many files a grammar reads
///
/// # Arguments
///
/// * `repo` - The project's checkout
/// * `rev` - The commit, as a revision the checkout resolves
fn documents(repo: &Path, rev: &str) -> anyhow::Result<(Vec<Document>, usize)> {
    // the commit, then every file of its tree and the module each names
    let checkout = reef::git::Checkout::open(repo)?;
    let commit = checkout
        .commit(rev)?
        .ok_or_else(|| anyhow::anyhow!("{rev} names no commit in {}", repo.display()))?;
    let tree: BTreeMap<String, String> = checkout.files_at(&commit)?.into_iter().collect();
    let files = reef::code::code_files(&checkout, &tree);
    let mut docs = Vec::new();
    for file in &files {
        // each file through its grammar, as the ingest reads its blob, a file left unread skipped
        let Some(grammar) = reef::outline::grammar_for(&file.path) else {
            continue;
        };
        let blob = reef::code::read_blob(&checkout, grammar, &file.blob)?;
        if blob.unread.is_some() {
            continue;
        }
        let text = blob.text.unwrap_or_default();
        docs.extend(file_documents(&file.path, &file.module, &text, &blob.items));
    }
    Ok((docs, files.len()))
}

/// Builds one project's code index, embedded, and prints its figures, answering how many of
/// its queries each search placed in the top 5, by the project and by its style
///
/// # Arguments
///
/// * `root` - This repo's root
/// * `project` - The project
/// * `repo` - Its checkout
/// * `commit` - The commit X11 read
/// * `bge` - The model
/// * `queries` - X11's queries
/// * `rounds` - Timed rounds of the latency
fn run(
    root: &Path,
    project: &str,
    repo: &Path,
    commit: &str,
    bge: &Bge,
    queries: &Queries,
    rounds: usize,
) -> anyhow::Result<Vec<(String, Placed)>> {
    // its items, as the service's documents of them
    let started = Instant::now();
    let (docs, files) = documents(repo, commit)?;
    println!(
        "{project} at {commit}: {files} files, {} items, read in {} ms",
        docs.len(),
        started.elapsed().as_millis()
    );
    // every item's vectors, from the cache where its text is as it was
    let cache = root.join(format!("central/target/bench/code-search/{project}.bin"));
    let vectors = embed_all(bge, &docs, &cache)?;
    let started = Instant::now();
    let mut index = Index::build_code(docs);
    println!("  indexed in {} ms", started.elapsed().as_millis());
    index.load(vectors, Vec::new(), Vec::new());
    // the queries of this project, each placed by both searches
    let asked: Vec<&Asked> = queries
        .query
        .iter()
        .filter(|asked| asked.project == project)
        .collect();
    let mut groups: BTreeMap<String, Placed> = BTreeMap::new();
    for query in &asked {
        let vector = bge.query(&query.text)?;
        let fused = ranked(&index, &query.text, Some(&vector), TOP);
        let words = ranked(&index, &query.text, None, TOP);
        let place = |hits: &[SearchHit]| {
            hits.iter()
                .position(|hit| {
                    query
                        .expect
                        .iter()
                        .any(|expect| hit.link == format!("code:{expect}"))
                })
                .map(|at| at + 1)
        };
        let (fused_at, words_at) = (place(&fused), place(&words));
        let placed = Placed {
            fused: usize::from(fused_at.is_some_and(|at| at <= 5)),
            bm25: usize::from(words_at.is_some_and(|at| at <= 5)),
            asked: 1,
        };
        for group in [project.to_string(), format!("{project} {}", query.style)] {
            groups.entry(group).or_default().add(placed);
        }
        groups
            .entry(format!("style {}", query.style))
            .or_default()
            .add(placed);
        println!(
            "  {:>4} {:>4}  {}  ({})",
            fused_at.map_or("-".to_string(), |at| at.to_string()),
            words_at.map_or("-".to_string(), |at| at.to_string()),
            query.text,
            query.expect[0]
        );
    }
    // each query embedded and its fused hits made with snippets, timed
    let mut timed = Vec::with_capacity(rounds * asked.len());
    let mut embedding = Vec::with_capacity(rounds * asked.len());
    let mut words = Vec::with_capacity(rounds * asked.len());
    for round in 0..WARMUP + rounds {
        for query in &asked {
            let started = Instant::now();
            let vector = bge.query(&query.text)?;
            let embedded = started.elapsed();
            let hits = ranked(&index, &query.text, Some(&vector), TOP);
            let took = started.elapsed();
            std::hint::black_box(&hits);
            let lexical = Instant::now();
            std::hint::black_box(ranked(&index, &query.text, None, TOP));
            let lexical = lexical.elapsed();
            if round >= WARMUP {
                timed.push(took);
                embedding.push(embedded);
                words.push(lexical);
            }
        }
    }
    let key = match project {
        "reef" => "code-search",
        _ => "code-search-shoal",
    };
    println!(
        "{key}-ms (a query embedded and its fused top {TOP} with snippets): {}",
        percentiles(&mut timed)
    );
    println!("  its embedding alone: {}", percentiles(&mut embedding));
    println!("  BM25's alone: {}", percentiles(&mut words));
    Ok(groups.into_iter().collect())
}

/// Every item's vectors, from the cache where an item's text is as it was, else embedded and
/// appended to the cache as each step of windows is
///
/// # Arguments
///
/// * `bge` - The model
/// * `docs` - The items' documents
/// * `cache` - The cache's file
fn embed_all(bge: &Bge, docs: &[Document], cache: &Path) -> anyhow::Result<Vectors> {
    let model = bge.model();
    let mut kept = read_cache(cache);
    // what isn't cached, cut into windows, each text once
    let started = Instant::now();
    let mut missing: Vec<(u64, Vec<String>)> = Vec::new();
    let mut seen = std::collections::HashSet::new();
    let mut windows_all = 0;
    for doc in docs {
        let hash = text_hash(model, doc);
        let windows = bge.windows(doc)?;
        windows_all += windows.len();
        if !kept.contains_key(&hash) && seen.insert(hash) {
            missing.push((hash, windows));
        }
    }
    let windows: usize = missing.iter().map(|(_, windows)| windows.len()).sum();
    println!(
        "  {windows_all} windows cut in {} ms; {} items' texts to embed in {windows} windows",
        started.elapsed().as_millis(),
        missing.len()
    );
    if !missing.is_empty() {
        // embedded a step of whole items at a time, each step appended to the cache
        if let Some(dir) = cache.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let mut out = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(cache)?;
        let started = Instant::now();
        let mut done = 0;
        let mut at = 0;
        while at < missing.len() {
            // the next items, up to a step of windows, at least one
            let mut end = at;
            let mut count = 0;
            while end < missing.len() && (end == at || count + missing[end].1.len() <= STEP) {
                count += missing[end].1.len();
                end += 1;
            }
            let flat: Vec<String> = missing[at..end]
                .iter()
                .flat_map(|(_, windows)| windows.iter().cloned())
                .collect();
            let embedded = bge.passages(&flat)?;
            // each item's share, kept and appended
            let dims = bge.dims();
            let mut offset = 0;
            let mut bytes = Vec::new();
            for (hash, windows) in &missing[at..end] {
                let floats = embedded[offset * dims..(offset + windows.len()) * dims].to_vec();
                offset += windows.len();
                bytes.extend_from_slice(&hash.to_le_bytes());
                bytes.extend_from_slice(&(floats.len() as u32).to_le_bytes());
                for float in &floats {
                    bytes.extend_from_slice(&float.to_le_bytes());
                }
                kept.insert(*hash, floats);
            }
            out.write_all(&bytes)?;
            out.flush()?;
            done += flat.len();
            at = end;
            eprintln!(
                "  embedded {done} of {windows} windows, {:.0} s",
                started.elapsed().as_secs_f64()
            );
        }
        let took = started.elapsed();
        println!(
            "  embedded {windows} windows in {:.1} s ({:.1} a second)",
            took.as_secs_f64(),
            windows as f64 / took.as_secs_f64()
        );
    }
    // the index's vectors, each item's under its key
    let mut vectors = Vectors::new(bge.dims());
    for doc in docs {
        let hash = text_hash(model, doc);
        vectors.insert((doc.scope.clone(), doc.link.clone()), hash, &kept[&hash]);
    }
    println!(
        "  {} items' {} windows, {:.1} MiB",
        vectors.len(),
        vectors.windows(),
        (vectors.windows() * bge.dims() * 4) as f64 / (1024.0 * 1024.0)
    );
    Ok(vectors)
}

/// Reads the cache: each text hash's vectors, or none if there is no cache, a torn last entry
/// left out
///
/// # Arguments
///
/// * `path` - The cache's file
fn read_cache(path: &Path) -> HashMap<u64, Vec<f32>> {
    let mut kept = HashMap::new();
    let Ok(mut file) = std::fs::File::open(path) else {
        return kept;
    };
    let mut bytes = Vec::new();
    if file.read_to_end(&mut bytes).is_err() {
        return kept;
    }
    // each entry: its hash, its count of floats, then the floats, all little-endian
    let mut at = 0;
    while at + 12 <= bytes.len() {
        let hash = u64::from_le_bytes(bytes[at..at + 8].try_into().expect("8 bytes"));
        let count =
            u32::from_le_bytes(bytes[at + 8..at + 12].try_into().expect("4 bytes")) as usize;
        at += 12;
        if at + count * 4 > bytes.len() {
            break;
        }
        let floats = bytes[at..at + count * 4]
            .as_chunks::<4>()
            .0
            .iter()
            .map(|four| f32::from_le_bytes(*four))
            .collect();
        kept.insert(hash, floats);
        at += count * 4;
    }
    kept
}

/// The p50 and p99 of some times, in ms, by the nearest rank, as X8 took them
///
/// # Arguments
///
/// * `times` - The times, sorted here
fn percentiles(times: &mut [Duration]) -> String {
    times.sort();
    let at = |p: f64| {
        let rank = ((p / 100.0) * times.len() as f64).ceil() as usize;
        times[rank.clamp(1, times.len()) - 1].as_secs_f64() * 1000.0
    };
    format!(
        "p50 {:.3}, p99 {:.3} over {}",
        at(50.0),
        at(99.0),
        times.len()
    )
}

/// Reads the bench's arguments
///
/// # Arguments
///
/// * `args` - The arguments after the program's name
fn args(mut args: impl Iterator<Item = String>) -> anyhow::Result<Args> {
    let mut rounds = 10;
    let mut projects = vec!["reef".to_string(), "shoal".to_string()];
    let mut model = Weights::hugging_face_cache();
    let mut shoal = std::env::var_os("HOME")
        .map(|home| PathBuf::from(home).join("projects/shoal"))
        .unwrap_or_else(|| PathBuf::from("../shoal"));
    while let Some(arg) = args.next() {
        let value = args
            .next()
            .ok_or_else(|| anyhow::anyhow!("`{arg}` needs a value"))?;
        match arg.as_str() {
            "--rounds" => rounds = value.parse()?,
            "--project" => projects = vec![value],
            "--model" => model = Some(PathBuf::from(value)),
            "--shoal" => shoal = PathBuf::from(value),
            _ => anyhow::bail!(
                "unknown argument `{arg}`: usage: code_search_bench [--rounds N] \
                 [--project NAME] [--model DIR] [--shoal DIR]"
            ),
        }
    }
    let model = model.ok_or_else(|| anyhow::anyhow!("no Hugging Face cache: name --model"))?;
    Ok(Args {
        rounds: rounds.max(1),
        projects,
        model,
        shoal,
    })
}
