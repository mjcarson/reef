//! X11's spike: read a repo's `corpus` of items, `draw` the items queries are written for,
//! `check` the queries, `embed` a corpus with a model, `rank` every query on every engine, and
//! `bench` a model's costs

use clap::{Parser, Subcommand};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use x11_code::bench::{self, Settings};
use x11_code::chunk::Chunker;
use x11_code::corpus::Corpus;
use x11_code::draw;
use x11_code::model::{ModelName, chunk_tokenizer};
use x11_code::queries::Queries;
use x11_code::rank;
use x11_code::vectors::Vectors;
use x11_code::{PROJECTS, write};

/// The heap is counted, so a model's memory is the live bytes its load added
#[global_allocator]
static GLOBAL: x7_search::Counting = x7_search::Counting;

/// glibc's `M_TRIM_THRESHOLD`: the free bytes at the heap's top before it gives them back
const M_TRIM_THRESHOLD: i32 = -1;

/// glibc's `M_TOP_PAD`: the bytes the heap grows by beyond what a request needs
const M_TOP_PAD: i32 = -2;

/// glibc's `M_MMAP_THRESHOLD`: the size from which a request is mapped on its own
const M_MMAP_THRESHOLD: i32 = -3;

/// Tunes glibc's malloc for candle, as reef-serve's `main` does (C178), before any thread
///
/// candle allocates every op's output anew, and glibc maps each request past its threshold on
/// its own and unmaps it when freed, faulting its pages in again on the next op. A 32 MiB
/// threshold keeps those buffers on the heap, a trim threshold of `i32::MAX` keeps the heap from
/// shrinking under them, and a top pad of 256 MiB grows it in large steps. Threads keep glibc's
/// own arenas, as reef-serve's do.
fn tune_malloc() {
    for (param, value) in [
        (M_MMAP_THRESHOLD, 32 << 20),
        (M_TRIM_THRESHOLD, i32::MAX),
        (M_TOP_PAD, 256 << 20),
    ] {
        // SAFETY: no other thread runs yet, and mallopt only sets a parameter
        let took = unsafe { libc::mallopt(param, value) };
        if took != 1 {
            eprintln!("mallopt({param}, {value}) was refused");
        }
    }
}

/// X11's spike: a model for searching code, priced
#[derive(Parser)]
struct Args {
    /// What to do
    #[command(subcommand)]
    command: Command,
}

/// The spike's commands
#[derive(Subcommand)]
enum Command {
    /// Read every item of a repo at a commit, as reef's ingest reads it
    Corpus {
        /// The project, `reef` or `shoal`
        #[arg(long)]
        project: String,
        /// Its checkout
        #[arg(long)]
        repo: PathBuf,
        /// The commit to read
        #[arg(long)]
        rev: String,
        /// Where to write `<project>.json`
        #[arg(long, default_value = "corpus")]
        corpus: PathBuf,
    },
    /// Draw the items X11's queries are written for, at random
    Draw {
        /// The draw's seed
        #[arg(long, default_value_t = 11)]
        seed: u64,
        /// How many items of each project are asked about
        #[arg(long, default_value_t = 40)]
        asked: usize,
        /// How many spares to list after them
        #[arg(long, default_value_t = 20)]
        spares: usize,
        /// Where the corpora are, as `<project>.json`
        #[arg(long, default_value = "corpus")]
        corpus: PathBuf,
        /// Where to write the draw
        #[arg(long, default_value = "runs/drawn.md")]
        out: PathBuf,
        /// Write each drawn item's source here, to write its query from
        #[arg(long)]
        show: Option<PathBuf>,
    },
    /// Check that every query's answers are items of its project
    Check {
        /// The queries
        #[arg(long, default_value = "queries.toml")]
        queries: PathBuf,
        /// Where the corpora are, as `<project>.json`
        #[arg(long, default_value = "corpus")]
        corpus: PathBuf,
    },
    /// Cut a project's items into windows, embed each with a model, and cache the vectors
    Embed {
        /// The project, `reef` or `shoal`
        #[arg(long)]
        project: String,
        /// The model
        #[arg(long, value_enum)]
        model: ModelName,
        /// How many windows a forward pass embeds
        #[arg(long, default_value_t = 4)]
        batch: usize,
        /// Where the corpora are, as `<project>.json`
        #[arg(long, default_value = "corpus")]
        corpus: PathBuf,
        /// Where to cache the vectors
        #[arg(long, default_value = "vectors")]
        vectors: PathBuf,
    },
    /// Rank every query on BM25, each model and each hybrid, and write where each answer fell
    Rank {
        /// The queries
        #[arg(long, default_value = "queries.toml")]
        queries: PathBuf,
        /// Where the corpora are, as `<project>.json`
        #[arg(long, default_value = "corpus")]
        corpus: PathBuf,
        /// Where `embed` cached the vectors
        #[arg(long, default_value = "vectors")]
        vectors: PathBuf,
        /// The models to rank with, every one by default
        #[arg(long, value_enum, value_delimiter = ',')]
        models: Vec<ModelName>,
        /// Where to write the ranking, beside it its JSON
        #[arg(long, default_value = "runs/rank.md")]
        out: PathBuf,
    },
    /// Price a model on a project's code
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
        /// Where the corpora are, as `<project>.json`
        #[arg(long, default_value = "corpus")]
        corpus: PathBuf,
        /// Where `embed` cached the vectors
        #[arg(long, default_value = "vectors")]
        vectors: PathBuf,
        /// How many windows the rate is timed on
        #[arg(long, default_value_t = 512)]
        sample: usize,
        /// The sample's seed
        #[arg(long, default_value_t = 11)]
        seed: u64,
        /// How many windows a forward pass embeds
        #[arg(long, default_value_t = 4)]
        batch: usize,
        /// Rate rounds timed
        #[arg(long, default_value_t = 3)]
        rate_rounds: usize,
        /// Query rounds thrown away first
        #[arg(long, default_value_t = 3)]
        warmup: usize,
        /// Query rounds timed
        #[arg(long, default_value_t = 10)]
        rounds: usize,
        /// Where to write the figures, else `runs/bench-<project>-<model>.json`
        #[arg(long)]
        out: Option<PathBuf>,
    },
}

/// Reads every project's corpus
///
/// # Arguments
///
/// * `dir` - Where the corpora are
fn all_corpora(dir: &Path) -> anyhow::Result<BTreeMap<String, Corpus>> {
    PROJECTS
        .iter()
        .map(|project| Ok((project.to_string(), Corpus::of(dir, project)?)))
        .collect()
}

/// Runs the command asked for
fn main() -> anyhow::Result<()> {
    // malloc tuned for candle before anything allocates much or any thread starts
    tune_malloc();
    match Args::parse().command {
        Command::Corpus {
            project,
            repo,
            rev,
            corpus,
        } => {
            // every item at the commit, then what it holds
            let read = Corpus::read(&project, &repo, &rev)?;
            let mut kinds: BTreeMap<&str, usize> = BTreeMap::new();
            for item in &read.items {
                *kinds.entry(item.kind.as_str()).or_default() += 1;
            }
            let chunker = Chunker::load(&chunk_tokenizer()?)?;
            let windows = chunker.chunks(&read.items)?;
            let lines: usize = read.items.iter().map(|item| item.lines).sum();
            println!(
                "{project} at {}: {} files, {} unread, {} items over {lines} lines, {} windows",
                read.commit,
                read.files,
                read.unread.len(),
                read.items.len(),
                windows.len()
            );
            println!("by kind: {kinds:?}");
            for (path, why) in &read.unread {
                println!("unread: {path} ({why})");
            }
            write(
                &corpus.join(format!("{project}.json")),
                &serde_json::to_string(&read)?,
            )?;
        }
        Command::Draw {
            seed,
            asked,
            spares,
            corpus,
            out,
            show,
        } => {
            // each project's draw, and each drawn item's source where asked
            let mut markdown = format!(
                "# X11: the items drawn\n\nDrawn by `x11-code draw --seed {seed}`: {asked} items \
                 of each project, at random among fns, types, traits, constants, statics, type \
                 aliases and macros of at least {} lines of their own. Each query is written from \
                 its item before any engine runs, its style alternating from `doc` to `body`; an \
                 item no agent would search for is replaced by the next spare.\n\n",
                draw::MIN_LINES
            );
            let mut shown = String::new();
            for project in PROJECTS {
                let read = Corpus::of(&corpus, project)?;
                let drawn = draw::draw(&read, seed);
                markdown.push_str(&draw::markdown(&read, &drawn, asked, spares));
                for (at, item) in drawn.iter().take(asked + spares).enumerate() {
                    shown.push_str(&format!(
                        "===== {project} #{} {} `{}`\n{}\n{}\n\n",
                        at + 1,
                        if at < asked { draw::style(at) } else { "spare" },
                        item.link,
                        item.path,
                        item.source
                    ));
                }
            }
            write(&out, &markdown)?;
            if let Some(show) = show {
                write(&show, &shown)?;
            }
        }
        Command::Check { queries, corpus } => {
            // every answer an item of its project
            let queries = Queries::load(&queries)?;
            queries.check(&all_corpora(&corpus)?)?;
            println!("{} queries, every answer an item", queries.query.len());
        }
        Command::Embed {
            project,
            model,
            batch,
            corpus,
            vectors,
        } => {
            // the corpus embedded by the model, then cached
            let read = Corpus::of(&corpus, &project)?;
            let chunker = Chunker::load(&chunk_tokenizer()?)?;
            let embedder = model.load(batch)?;
            let built = Vectors::build(
                model,
                embedder.as_ref(),
                &chunker,
                &read.commit,
                &read.items,
            )?;
            eprintln!(
                "{}: {} windows in {:.1} s, peak RSS {:.0} MiB",
                model.slug(),
                built.windows(),
                built.header.embed_ms / 1e3,
                built.header.peak_rss_mib
            );
            built.save(&Vectors::stem(&vectors, &project, model))?;
        }
        Command::Rank {
            queries,
            corpus,
            vectors,
            models,
            out,
        } => {
            // every query placed on every engine
            let queries = Queries::load(&queries)?;
            let corpora = all_corpora(&corpus)?;
            queries.check(&corpora)?;
            let models = if models.is_empty() {
                ModelName::ALL.to_vec()
            } else {
                models
            };
            let placed = rank::rank(&queries, &corpora, &vectors, &models)?;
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
                    "{:<22} recall@5 {:.3}  MRR@10 {:.3}  ({}/{} in the top 5, +{} -{} p {:.4})",
                    score.engine,
                    score.recall_at_5,
                    score.mrr_at_10,
                    score.hits_at_5,
                    score.queries,
                    score.gains,
                    score.losses,
                    score.p
                );
            }
        }
        Command::Bench {
            project,
            model,
            queries,
            corpus,
            vectors,
            sample,
            seed,
            batch,
            rate_rounds,
            warmup,
            rounds,
            out,
        } => {
            // the project's queries, timed on the model
            let texts: Vec<String> = Queries::load(&queries)?
                .of(&project)
                .map(|query| query.text.clone())
                .collect();
            let read = Corpus::of(&corpus, &project)?;
            let settings = Settings {
                sample,
                seed,
                batch,
                rate_rounds,
                warmup,
                rounds,
            };
            let figures = bench::run(&read, &texts, model, &vectors, &settings)?;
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
