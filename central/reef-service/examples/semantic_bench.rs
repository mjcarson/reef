//! Measures search by meaning in reef-service over X8's corpora and queries: recall at 5, a
//! query's latency, and an update's (C178)
//!
//! ```sh
//! cargo run --release -p reef-service --example semantic_bench
//! cargo run --release -p reef-service --example semantic_bench -- --project reef --rounds 20
//! ```
//!
//! It reads X7's corpora as `x7-search fetch` wrote them (`spikes/x7-search/corpus`, which git
//! ignores), so X8's answers' links still resolve, and X8's sixty queries
//! (`spikes/x8-semantic/queries.toml`). Each document is made a document of reef-service's index,
//! cut into windows by reef-service's own cutter and embedded by its own bge-small, read from the
//! Hugging Face cache, or the directory `--model` names, each file checked against its pin.
//! Embedding shoal/scans takes about twenty minutes, so each document's vectors are cached under
//! `central/target/bench/semantic` by the hash of its text, and a run again embeds only what
//! changed. Then, over the index reef-serve would hold:
//!
//! - **`recall-at-5`**: the share of the sixty queries whose answer `query::fused` puts in its top
//!   5, each query embedded as a search embeds it, beside BM25's alone (`query::hits`), and each
//!   project's thirty alone;
//! - **`hybrid-search-ms`**, **`hybrid-search-shoal-ms`**: each project's thirty queries asked
//!   three warm-up rounds, then `--rounds` timed ones (10 by default), each the query embedded
//!   and its fused top 10 made with snippets, p50 and p99 pooled over every query and round;
//! - **`embed-update-ms`**: the corpus's node of median length given a new line, cut, embedded,
//!   swapped into the index and searched for by its title, three warm-up rounds then `--rounds`;
//! - the minor page faults the embedding took, from `/proc/self/stat`, which glibc's malloc
//!   tuned as reef-serve tunes it should keep low (note `candle-malloc`).

use reef_api::Wanted;
use reef_service::index::documents::{Document, Facets, Kind, Scope, Source};
use reef_service::index::{Bm25, Filter, Vectors, query};
use reef_service::semantic::model::Bge;
use reef_service::semantic::weights::Weights;
use reef_service::semantic::{Embedder, text_hash};
use std::collections::HashMap;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// How many untimed rounds each figure runs first
const WARMUP: usize = 3;

/// How many hits each timed query asks for
const TOP: usize = 10;

/// How many windows are embedded at once while a corpus is, between progress lines
const STEP: usize = 256;

/// A corpus as `x7-search fetch` wrote it
#[derive(serde::Deserialize)]
struct Corpus {
    /// Its project's name
    project: String,
    /// Each document
    documents: Vec<CorpusDoc>,
}

/// One document of a corpus
#[derive(serde::Deserialize)]
struct CorpusDoc {
    /// What a hit on it leads with
    link: String,
    /// What it is, in kebab case
    kind: String,
    /// Its title
    title: String,
    /// Its description
    description: String,
    /// Its body
    body: String,
}

/// X8's queries
#[derive(serde::Deserialize)]
struct Queries {
    /// Each query
    query: Vec<Asked>,
}

/// One of X8's queries
#[derive(serde::Deserialize)]
struct Asked {
    /// The project it searches
    project: String,
    /// What it asks
    text: String,
    /// The link of the one document that answers it
    expect: String,
}

/// What the bench was told
struct Args {
    /// Timed rounds of each figure
    rounds: usize,
    /// The projects to run, `reef` and `shoal` unless one is named
    projects: Vec<String>,
    /// The directory bge-small's files are read from
    model: PathBuf,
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
        root.join("spikes/x8-semantic/queries.toml"),
    )?)?;
    // the model, from its checked files
    let started = Instant::now();
    let bge = Bge::load(Weights::from_dir(&args.model)?)?;
    println!("model loaded in {} ms", started.elapsed().as_millis());
    let mut placed_all = (0usize, 0usize, 0usize);
    for project in &args.projects {
        let placed = run(&root, project, &bge, &queries, args.rounds)?;
        placed_all.0 += placed.0;
        placed_all.1 += placed.1;
        placed_all.2 += placed.2;
    }
    let (fused, bm25, asked) = placed_all;
    println!(
        "recall-at-5 over all {asked} queries: fused {:.4} ({fused}), BM25 alone {:.4} ({bm25})",
        fused as f64 / asked as f64,
        bm25 as f64 / asked as f64
    );
    Ok(())
}

/// Builds one project's index, embedded, and prints its figures, answering how many of its
/// queries the fused search and BM25 alone put their answers in the top 5 of, and how many it
/// asked
///
/// # Arguments
///
/// * `root` - The repo's root
/// * `project` - The project
/// * `bge` - The model
/// * `queries` - X8's queries
/// * `rounds` - Timed rounds of each figure
fn run(
    root: &Path,
    project: &str,
    bge: &Bge,
    queries: &Queries,
    rounds: usize,
) -> anyhow::Result<(usize, usize, usize)> {
    // the corpus, as reef-service's documents, all of one plan's
    let path = root.join(format!("spikes/x7-search/corpus/{project}.json"));
    let corpus: Corpus = serde_json::from_slice(&std::fs::read(&path)?)?;
    let scope = Scope::Plan(corpus.project.clone());
    let docs: Vec<Document> = corpus
        .documents
        .into_iter()
        .map(|doc| document(&scope, doc))
        .collect::<anyhow::Result<_>>()?;
    println!("{project}: {} documents", docs.len());
    // every document's vectors, from the cache where its text is as it was
    let cache = root.join(format!("central/target/bench/semantic/{project}.bin"));
    let vectors = embed_all(bge, &docs, &cache)?;
    let index = Bm25::build(docs.clone());
    // the queries of this project, each placed by both searches
    let wanted = Wanted {
        limit: TOP,
        ..Wanted::default()
    };
    let every = Filter {
        plan: None,
        user: None,
        wanted: &wanted,
    };
    let asked: Vec<&Asked> = queries
        .query
        .iter()
        .filter(|asked| asked.project == project)
        .collect();
    let mut fused_in = 0;
    let mut bm25_in = 0;
    for query in &asked {
        let vector = bge.query(&query.text)?;
        let fused = query::fused(&index, &vectors, &query.text, &vector, &every);
        let words = query::hits(&index, &query.text, &every);
        let place = |hits: &[reef_api::SearchHit]| {
            hits.iter()
                .position(|hit| hit.link == query.expect)
                .map(|at| at + 1)
        };
        let (fused_at, words_at) = (place(&fused), place(&words));
        fused_in += usize::from(fused_at.is_some_and(|at| at <= 5));
        bm25_in += usize::from(words_at.is_some_and(|at| at <= 5));
        println!(
            "  {:>4} {:>4}  {}  ({})",
            fused_at.map_or("-".to_string(), |at| at.to_string()),
            words_at.map_or("-".to_string(), |at| at.to_string()),
            query.text,
            query.expect
        );
    }
    println!(
        "{project} recall-at-5: fused {:.4} ({fused_in} of {}), BM25 alone {:.4} ({bm25_in})",
        fused_in as f64 / asked.len() as f64,
        asked.len(),
        bm25_in as f64 / asked.len() as f64,
    );
    // each query embedded and its fused hits made, timed
    let mut timed = Vec::with_capacity(rounds * asked.len());
    let mut embedding = Vec::with_capacity(rounds * asked.len());
    for round in 0..WARMUP + rounds {
        for query in &asked {
            let started = Instant::now();
            let vector = bge.query(&query.text)?;
            let embedded = started.elapsed();
            let hits = query::fused(&index, &vectors, &query.text, &vector, &every);
            let took = started.elapsed();
            std::hint::black_box(&hits);
            if round >= WARMUP {
                timed.push(took);
                embedding.push(embedded);
            }
        }
    }
    let key = if project == "reef" {
        "hybrid-search"
    } else {
        "hybrid-search-shoal"
    };
    println!(
        "{key}-ms (a query embedded and its fused top {TOP}): {}",
        percentiles(&mut timed)
    );
    println!("  its embedding alone: {}", percentiles(&mut embedding));
    // the node of median length changed, embedded and swapped in, then searched for
    update(bge, &docs, &vectors, &index, rounds, project)?;
    Ok((fused_in, bm25_in, asked.len()))
}

/// A corpus's document as a document of reef-service's index
///
/// # Arguments
///
/// * `scope` - The plan's scope every document is kept under
/// * `doc` - The corpus's document
fn document(scope: &Scope, doc: CorpusDoc) -> anyhow::Result<Document> {
    let kind = match doc.kind.as_str() {
        "node" => Kind::Node,
        "section" => Kind::Section,
        "choice" => Kind::Choice,
        "decision" => Kind::Decision,
        "note" => Kind::Note,
        other => anyhow::bail!("a document of kind `{other}`"),
    };
    Ok(Document {
        scope: scope.clone(),
        // each its own source, as only its link names it
        source: Source::Node(doc.link.clone()),
        link: doc.link,
        kind,
        title: doc.title,
        description: doc.description,
        body: doc.body,
        facets: Facets::default(),
    })
}

/// Every document's vectors, from the cache where a document's text is as it was, else embedded
/// and the cache written again
///
/// # Arguments
///
/// * `bge` - The model
/// * `docs` - The documents
/// * `cache` - The cache's file
fn embed_all(bge: &Bge, docs: &[Document], cache: &Path) -> anyhow::Result<Vectors> {
    let model = bge.model();
    let mut kept = read_cache(cache);
    // what isn't cached, cut into windows
    let mut missing = Vec::new();
    for doc in docs {
        let hash = text_hash(model, doc);
        if !kept.contains_key(&hash) {
            missing.push((hash, bge.windows(doc)?));
        }
    }
    let windows: usize = missing.iter().map(|(_, windows)| windows.len()).sum();
    println!(
        "  {} documents cached, {} to embed in {windows} windows",
        docs.len() - missing.len(),
        missing.len()
    );
    if !missing.is_empty() {
        // embedded a step of windows at a time, its faults and time counted
        let faults = minor_faults();
        let started = Instant::now();
        let flat: Vec<String> = missing
            .iter()
            .flat_map(|(_, windows)| windows.iter().cloned())
            .collect();
        let mut out = Vec::with_capacity(flat.len() * bge.dims());
        for (at, step) in flat.chunks(STEP).enumerate() {
            out.extend(bge.passages(step)?);
            eprintln!(
                "  embedded {} of {} windows, {:.0} s",
                (at * STEP + step.len()),
                flat.len(),
                started.elapsed().as_secs_f64()
            );
        }
        let took = started.elapsed();
        let faulted = minor_faults().saturating_sub(faults);
        println!(
            "  embedded {} windows in {:.1} s ({:.1} a second), {faulted} minor faults ({:.0} a \
             window)",
            flat.len(),
            took.as_secs_f64(),
            flat.len() as f64 / took.as_secs_f64(),
            faulted as f64 / flat.len() as f64
        );
        // each document's share, then the cache written again
        let dims = bge.dims();
        let mut at = 0;
        for (hash, windows) in &missing {
            let count = windows.len();
            kept.insert(*hash, out[at * dims..(at + count) * dims].to_vec());
            at += count;
        }
        write_cache(cache, &kept)?;
    }
    // the index's vectors, each document's under its key
    let mut vectors = Vectors::new(bge.dims());
    for doc in docs {
        let hash = text_hash(model, doc);
        vectors.insert((doc.scope.clone(), doc.link.clone()), hash, &kept[&hash]);
    }
    println!(
        "  {} documents' {} windows, {:.1} MiB",
        vectors.len(),
        vectors.windows(),
        (vectors.windows() * bge.dims() * 4) as f64 / (1024.0 * 1024.0)
    );
    Ok(vectors)
}

/// Times one node changed until a search finds it: cut, embedded, swapped in, searched for
///
/// # Arguments
///
/// * `bge` - The model
/// * `docs` - The documents
/// * `vectors` - Their vectors, copied for the rounds to change
/// * `index` - Their BM25, copied for the rounds to change
/// * `rounds` - Timed rounds
/// * `project` - The project, which names its figure
fn update(
    bge: &Bge,
    docs: &[Document],
    vectors: &Vectors,
    index: &Bm25,
    rounds: usize,
    project: &str,
) -> anyhow::Result<()> {
    // the node of median length
    let mut nodes: Vec<&Document> = docs.iter().filter(|doc| doc.kind == Kind::Node).collect();
    nodes.sort_by_key(|doc| doc.fields().iter().map(|field| field.len()).sum::<usize>());
    let Some(node) = nodes.get(nodes.len() / 2) else {
        return Ok(());
    };
    let mut vectors = vectors.clone();
    let mut index = Bm25::build(index.documents().cloned());
    let wanted = Wanted {
        limit: TOP,
        ..Wanted::default()
    };
    let every = Filter {
        plan: None,
        user: None,
        wanted: &wanted,
    };
    let mut took = Vec::with_capacity(rounds);
    for round in 0..WARMUP + rounds {
        let mut changed = (*node).clone();
        changed
            .body
            .push_str(&format!("\nUpdated in round {round}.\n"));
        let started = Instant::now();
        // cut and embedded, then swapped into both, then searched for by its title
        let windows = bge.windows(&changed)?;
        let embedded = bge.passages(&windows)?;
        let key = (changed.scope.clone(), changed.link.clone());
        vectors.insert(key, text_hash(bge.model(), &changed), &embedded);
        let (scope, source) = (changed.scope.clone(), changed.source.clone());
        let title = changed.title.clone();
        index.replace_source(&scope, &source, vec![changed]);
        let vector = bge.query(&title)?;
        let hits = query::fused(&index, &vectors, &title, &vector, &every);
        let elapsed = started.elapsed();
        anyhow::ensure!(
            hits.iter().any(|hit| hit.link == node.link),
            "the changed node wasn't found by its title"
        );
        if round >= WARMUP {
            took.push(elapsed);
        }
    }
    let key = if project == "reef" {
        "embed-update-ms"
    } else {
        "embed-update-shoal-ms"
    };
    println!(
        "{key} (one node changed until a search finds it): {}",
        spread(&mut took)
    );
    Ok(())
}

/// Reads the cache: each text hash's vectors, or none if there is no cache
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

/// Writes the cache: each text hash's vectors
///
/// # Arguments
///
/// * `path` - The cache's file
/// * `kept` - Each text hash's vectors
fn write_cache(path: &Path, kept: &HashMap<u64, Vec<f32>>) -> anyhow::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let mut out = std::io::BufWriter::new(std::fs::File::create(path)?);
    for (hash, floats) in kept {
        out.write_all(&hash.to_le_bytes())?;
        out.write_all(&(floats.len() as u32).to_le_bytes())?;
        for float in floats {
            out.write_all(&float.to_le_bytes())?;
        }
    }
    out.flush()?;
    Ok(())
}

/// This process's minor page faults so far, from `/proc/self/stat`, or 0 where it can't be read
fn minor_faults() -> u64 {
    // the tenth field, after the command's parenthesised name
    std::fs::read_to_string("/proc/self/stat")
        .ok()
        .and_then(|stat| {
            let after = stat.rsplit_once(')')?.1;
            after.split_whitespace().nth(7)?.parse().ok()
        })
        .unwrap_or(0)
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

/// The median, lowest and highest of some times, in ms
///
/// # Arguments
///
/// * `times` - The times, sorted here
fn spread(times: &mut [Duration]) -> String {
    times.sort();
    let ms = |time: &Duration| time.as_secs_f64() * 1000.0;
    format!(
        "[{:.2}, {:.2}, {:.2}]",
        ms(&times[times.len() / 2]),
        ms(&times[0]),
        ms(&times[times.len() - 1])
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
    while let Some(arg) = args.next() {
        let value = args
            .next()
            .ok_or_else(|| anyhow::anyhow!("`{arg}` needs a value"))?;
        match arg.as_str() {
            "--rounds" => rounds = value.parse()?,
            "--project" => projects = vec![value],
            "--model" => model = Some(PathBuf::from(value)),
            _ => anyhow::bail!(
                "unknown argument `{arg}`: usage: semantic_bench [--rounds N] [--project NAME] \
                 [--model DIR]"
            ),
        }
    }
    let model = model.ok_or_else(|| anyhow::anyhow!("no Hugging Face cache: name --model"))?;
    Ok(Args {
        rounds: rounds.max(1),
        projects,
        model,
    })
}
