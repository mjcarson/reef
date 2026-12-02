//! X8's spike: `draw` the answers new queries are written for, `embed` a corpus with a model,
//! `rank` every query on every engine, and `bench` a model's costs

use clap::{Parser, Subcommand};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use x7_search::docs::Corpus;
use x8_semantic::bench::{self, Settings};
use x8_semantic::chunk::{Chunker, text};
use x8_semantic::draw;
use x8_semantic::model::{ModelName, chunk_tokenizer};
use x8_semantic::queries::Queries;
use x8_semantic::rank;
use x8_semantic::vectors::Vectors;

/// The heap is counted, so a model's memory is the live bytes its load added
#[global_allocator]
static GLOBAL: x7_search::Counting = x7_search::Counting;

/// The projects X7's corpora hold
const PROJECTS: [&str; 2] = ["reef", "shoal"];

// glibc's malloc tuning, which `tune_malloc` sets
unsafe extern "C" {
    /// Sets one of glibc's malloc parameters, answering 1 where it took
    fn mallopt(param: i32, value: i32) -> i32;
}

/// glibc's `M_TRIM_THRESHOLD`: the free bytes at the heap's top before it gives them back
const M_TRIM_THRESHOLD: i32 = -1;

/// glibc's `M_TOP_PAD`: the bytes the heap grows by beyond what a request needs
const M_TOP_PAD: i32 = -2;

/// glibc's `M_MMAP_THRESHOLD`: the size from which a request is mapped on its own
const M_MMAP_THRESHOLD: i32 = -3;

/// glibc's `M_ARENA_MAX`: how many arenas threads share
const M_ARENA_MAX: i32 = -8;

/// Keeps freed tensors in the heap rather than mapping and faulting in fresh pages for each
///
/// candle allocates every op's output anew, and glibc maps each request past its threshold on
/// its own and unmaps it when freed, so bge spent 38% of its time in the kernel, faulting in
/// about 75 million pages over 128 windows. With the heap kept and one arena, that fell to
/// 126 thousand and bge-small embedded 1.7 times faster (`examples/batch.rs`). One arena slows
/// the tokenizer's threads tenfold, though, so only a bge model's runs are tuned: potion's are
/// mostly tokenizing.
///
/// # Arguments
///
/// * `model` - The model the command runs
fn tune_malloc(model: ModelName) {
    // potion runs with glibc's own settings
    if model == ModelName::Potion {
        return;
    }
    for (param, value) in [
        (M_MMAP_THRESHOLD, 32 << 20),
        (M_TRIM_THRESHOLD, i32::MAX),
        (M_TOP_PAD, 256 << 20),
        (M_ARENA_MAX, 1),
    ] {
        // SAFETY: mallopt only sets a parameter, before any other thread runs
        let took = unsafe { mallopt(param, value) };
        if took != 1 {
            eprintln!("mallopt({param}, {value}) was refused");
        }
    }
}

/// X8's spike: semantic search, tried
#[derive(Parser)]
struct Args {
    /// What to do
    #[command(subcommand)]
    command: Command,
}

/// The spike's commands
#[derive(Subcommand)]
enum Command {
    /// Draw the documents X8's queries are written for, at random by kind
    Draw {
        /// The draw's seed
        #[arg(long, default_value_t = 8)]
        seed: u64,
        /// How many documents of each project are asked about
        #[arg(long, default_value_t = 20)]
        per_project: usize,
        /// How many spares of each kind to list after them
        #[arg(long, default_value_t = 3)]
        spares: usize,
        /// Where X7's corpora are, as `<project>.json`
        #[arg(long, default_value = "../x7-search/corpus")]
        corpora: PathBuf,
        /// X7's queries, whose answers aren't drawn again
        #[arg(long, default_value = "../x7-search/queries.toml")]
        x7: PathBuf,
        /// Where to write the draw
        #[arg(long, default_value = "runs/drawn.md")]
        out: PathBuf,
        /// Print each drawn document's text, to write its query from
        #[arg(long)]
        show: bool,
    },
    /// Cut a project's corpus into windows, embed each with a model, and cache the vectors
    Embed {
        /// The project, `reef` or `shoal`
        #[arg(long)]
        project: String,
        /// The model
        #[arg(long, value_enum)]
        model: ModelName,
        /// Where X7's corpora are, as `<project>.json`
        #[arg(long, default_value = "../x7-search/corpus")]
        corpora: PathBuf,
        /// Where to cache the vectors
        #[arg(long, default_value = "vectors")]
        vectors: PathBuf,
    },
    /// Rank every query on BM25, each model and each hybrid, and write where each answer fell
    Rank {
        /// The queries
        #[arg(long, default_value = "queries.toml")]
        queries: PathBuf,
        /// Where X7's corpora are, as `<project>.json`
        #[arg(long, default_value = "../x7-search/corpus")]
        corpora: PathBuf,
        /// Where `embed` cached the vectors
        #[arg(long, default_value = "vectors")]
        vectors: PathBuf,
        /// Where to write the ranking, beside it its JSON
        #[arg(long, default_value = "runs/rank.md")]
        out: PathBuf,
    },
    /// Price a model on a project's corpus
    Bench {
        /// The project, `reef` or `shoal`
        #[arg(long)]
        project: String,
        /// The model
        #[arg(long, value_enum)]
        model: ModelName,
        /// The queries, the project's own timed
        #[arg(long, default_value = "queries.toml")]
        queries: PathBuf,
        /// Where X7's corpora are, as `<project>.json`
        #[arg(long, default_value = "../x7-search/corpus")]
        corpora: PathBuf,
        /// Where `embed` cached the vectors
        #[arg(long, default_value = "vectors")]
        vectors: PathBuf,
        /// Whole corpus embeddings timed, or 0 to take the cached run's
        #[arg(long, default_value_t = 3)]
        build_rounds: usize,
        /// Query and update rounds thrown away first
        #[arg(long, default_value_t = 3)]
        warmup: usize,
        /// Query and update rounds timed
        #[arg(long, default_value_t = 10)]
        rounds: usize,
        /// Where to write the figures, else `runs/bench-<project>-<model>.json`
        #[arg(long)]
        out: Option<PathBuf>,
    },
}

/// Reads one project's corpus
///
/// # Arguments
///
/// * `corpora` - Where the corpora are
/// * `project` - The project
fn corpus(corpora: &Path, project: &str) -> anyhow::Result<Corpus> {
    Corpus::load(&corpora.join(format!("{project}.json")))
}

/// Reads every project's corpus
///
/// # Arguments
///
/// * `corpora` - Where the corpora are
fn all_corpora(corpora: &Path) -> anyhow::Result<BTreeMap<String, Corpus>> {
    PROJECTS
        .iter()
        .map(|project| Ok((project.to_string(), corpus(corpora, project)?)))
        .collect()
}

/// Writes a file, making its folder first
///
/// # Arguments
///
/// * `path` - Where to write it
/// * `contents` - What to write
fn write(path: &Path, contents: &str) -> anyhow::Result<()> {
    // the folder, then the file
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(path, contents)?;
    eprintln!("wrote {}", path.display());
    Ok(())
}

/// Runs the command asked for
fn main() -> anyhow::Result<()> {
    match Args::parse().command {
        Command::Draw {
            seed,
            per_project,
            spares,
            corpora,
            x7,
            out,
            show,
        } => {
            // X7's answers, which no new query may want
            let taken: BTreeSet<String> = x7_search::queries::Queries::load(&x7)?
                .query
                .into_iter()
                .map(|query| query.expect)
                .collect();
            let mut markdown = format!(
                "# X8: the answers drawn\n\nDrawn by `x8-semantic draw --seed {seed}` from X7's \
                 corpora: {per_project} documents of each project, as many of each kind as \
                 divide them evenly, of at least {} characters, none an X7 query wants. Each \
                 query is written from its document before any engine runs; a document no agent \
                 would ask for is replaced by its kind's next spare.\n\n",
                draw::MIN_CHARS
            );
            for project in PROJECTS {
                // each kind's documents in their drawn order
                let corpus = corpus(&corpora, project)?;
                let kinds = draw::draw(&corpus, &taken, seed);
                let each = per_project / kinds.len().max(1);
                markdown.push_str(&draw::markdown(project, &kinds, each, spares));
                if show {
                    // each one's text, to write its query from
                    for (kind, docs) in &kinds {
                        for doc in docs.iter().take(each + spares) {
                            let text = text(doc);
                            let cut: String = text.chars().take(1200).collect();
                            println!("===== {project} {kind:?} `{}`\n{cut}\n", doc.link);
                        }
                    }
                }
            }
            write(&out, &markdown)?;
        }
        Command::Embed {
            project,
            model,
            corpora,
            vectors,
        } => {
            // malloc tuned for the model before anything allocates much
            tune_malloc(model);
            // the corpus embedded by the model, then cached
            let corpus = corpus(&corpora, &project)?;
            let chunker = Chunker::load(&chunk_tokenizer()?)?;
            let embedder = model.load()?;
            let built = Vectors::build(model, embedder.as_ref(), &chunker, &corpus.documents)?;
            eprintln!(
                "{}: {} windows in {:.1} s, peak RSS {:.0} MiB",
                model.slug(),
                built.windows(),
                built.header.build_ms / 1e3,
                built.header.peak_rss_mib
            );
            built.save(&Vectors::stem(&vectors, &project, model))?;
        }
        Command::Rank {
            queries,
            corpora,
            vectors,
            out,
        } => {
            // every query placed on every engine
            let queries = Queries::load(&queries)?;
            let corpora = all_corpora(&corpora)?;
            queries.check(&corpora)?;
            let placed = rank::rank(&queries, &corpora, &vectors)?;
            let scores = rank::scores(&queries, &placed);
            // the tables, and the places and tops as JSON beside them
            write(&out, &rank::markdown(&queries, &placed, &scores))?;
            let json = serde_json::json!({ "placed": placed, "scores": scores });
            write(
                &out.with_extension("json"),
                &serde_json::to_string_pretty(&json)?,
            )?;
            for score in scores.iter().filter(|score| score.group == "all") {
                println!(
                    "{:<20} recall@5 {:.3}  MRR@10 {:.3}  ({}/{} in the top 5)",
                    score.engine,
                    score.recall_at_5,
                    score.mrr_at_10,
                    score.hits_at_5,
                    score.queries
                );
            }
        }
        Command::Bench {
            project,
            model,
            queries,
            corpora,
            vectors,
            build_rounds,
            warmup,
            rounds,
            out,
        } => {
            // malloc tuned for the model before anything allocates much
            tune_malloc(model);
            // the project's queries, timed on the model
            let texts: Vec<String> = Queries::load(&queries)?
                .of(&project)
                .map(|query| query.text.clone())
                .collect();
            let corpus = corpus(&corpora, &project)?;
            let settings = Settings {
                build_rounds,
                warmup,
                rounds,
            };
            let figures = bench::run(&corpus, &texts, model, &vectors, &settings)?;
            let out = out.unwrap_or_else(|| {
                PathBuf::from(format!("runs/bench-{project}-{}.json", model.slug()))
            });
            let json = serde_json::to_string_pretty(&figures)?;
            println!("{json}");
            write(&out, &json)?;
        }
    }
    Ok(())
}
