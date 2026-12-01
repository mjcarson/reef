//! X7's spike: `fetch` a project's corpus from central reef, `bench` each engine on it, and
//! `rank` the queries with known answers on both

use clap::{Parser, Subcommand};
use std::collections::BTreeMap;
use std::path::PathBuf;

use x7_search::bench::{self, Report, Settings};
use x7_search::docs::Corpus;
use x7_search::inhouse::InHouse;
use x7_search::queries::Queries;
use x7_search::rank;

/// The heap is counted, so an index's memory is the live bytes its build added
#[global_allocator]
static GLOBAL: x7_search::Counting = x7_search::Counting;

/// X7's spike: search over a project's text, priced
#[derive(Parser)]
struct Args {
    /// What to do
    #[command(subcommand)]
    command: Command,
}

/// The spike's commands
#[derive(Subcommand)]
enum Command {
    /// Read a project's nodes, pages and decisions from central reef into a corpus
    #[cfg(feature = "fetch")]
    Fetch {
        /// The project, such as `reef` or `shoal`
        #[arg(long)]
        project: String,
        /// A directory of Claude Code memory files to read as notes
        #[arg(long)]
        notes: Option<PathBuf>,
        /// Where to write it, else `corpus/<project>.json`
        #[arg(long)]
        out: Option<PathBuf>,
    },
    /// Time each engine's build, search, update, grep and memory on a corpus
    Bench {
        /// The corpus `fetch` wrote
        #[arg(long)]
        corpus: PathBuf,
        /// The queries and grep patterns
        #[arg(long, default_value = "queries.toml")]
        queries: PathBuf,
        /// Rounds thrown away first
        #[arg(long, default_value_t = 3)]
        warmup: usize,
        /// Rounds timed
        #[arg(long, default_value_t = 10)]
        rounds: usize,
        /// Copies of the corpus to sweep build, memory and search over, such as `1,4,16`
        #[arg(long, value_delimiter = ',')]
        sweep: Vec<usize>,
        /// Where to write the figures as JSON
        #[arg(long)]
        out: Option<PathBuf>,
    },
    /// Rank every query on both engines and write where each answer fell
    Rank {
        /// The queries
        #[arg(long, default_value = "queries.toml")]
        queries: PathBuf,
        /// Where the corpora are, as `<project>.json`
        #[arg(long, default_value = "corpus")]
        corpora: PathBuf,
        /// Where to write the ranking
        #[arg(long, default_value = "runs/rank.md")]
        out: PathBuf,
    },
}

/// Runs the command asked for
fn main() -> anyhow::Result<()> {
    match Args::parse().command {
        #[cfg(feature = "fetch")]
        Command::Fetch {
            project,
            notes,
            out,
        } => {
            // read it, write it, and say how much of each kind it holds
            let corpus = x7_search::fetch::fetch(&project, notes.as_deref())?;
            let out = out.unwrap_or_else(|| PathBuf::from(format!("corpus/{project}.json")));
            corpus.save(&out)?;
            println!(
                "{project}: {} documents {:?}, written to {}",
                corpus.documents.len(),
                corpus.counts(),
                out.display()
            );
        }
        Command::Bench {
            corpus,
            queries,
            warmup,
            rounds,
            sweep,
            out,
        } => {
            // every query's text, whichever project it asks of, and the grep patterns
            let corpus = Corpus::load(&corpus)?;
            let queries = Queries::load(&queries)?;
            let texts: Vec<String> = queries.query.iter().map(|q| q.text.clone()).collect();
            let settings = Settings {
                warmup,
                rounds,
                sweep,
            };
            // each engine in turn, tantivy where it is built in
            #[cfg_attr(not(feature = "tantivy"), allow(unused_mut))]
            let mut engines = vec![bench::run::<InHouse>(
                &corpus,
                &texts,
                &queries.grep,
                &settings,
            )?];
            #[cfg(feature = "tantivy")]
            engines.push(bench::run::<x7_search::tantivy_engine::Tantivy>(
                &corpus,
                &texts,
                &queries.grep,
                &settings,
            )?);
            // both must grep the same lines
            anyhow::ensure!(
                engines
                    .windows(2)
                    .all(|w| w[0].grep_lines == w[1].grep_lines),
                "the engines grepped different lines"
            );
            let report = Report {
                project: corpus.project.clone(),
                counts: corpus.counts(),
                documents: corpus.documents.len(),
                queries: texts.len(),
                settings,
                engines,
            };
            bench::print(&report);
            if let Some(out) = out {
                std::fs::write(&out, serde_json::to_string_pretty(&report)?)?;
            }
        }
        Command::Rank {
            queries,
            corpora,
            out,
        } => {
            // each project's corpus, which must hold each of its queries' answers
            let queries = Queries::load(&queries)?;
            let mut loaded = BTreeMap::new();
            for query in &queries.query {
                if !loaded.contains_key(&query.project) {
                    let path = corpora.join(format!("{}.json", query.project));
                    loaded.insert(query.project.clone(), Corpus::load(&path)?);
                }
            }
            rank::check(&queries, &loaded)?;
            // each engine's places, tantivy's where it is built in
            #[cfg_attr(not(feature = "tantivy"), allow(unused_mut))]
            let mut ranked = vec![rank::rank::<InHouse>(&queries.query, &loaded)?];
            #[cfg(feature = "tantivy")]
            ranked.push(rank::rank::<x7_search::tantivy_engine::Tantivy>(
                &queries.query,
                &loaded,
            )?);
            // what led each query, for reading the misses
            for (i, query) in queries.query.iter().enumerate() {
                println!("{:>2} {} → {}", i + 1, query.text, query.expect);
                for engine in &ranked {
                    println!(
                        "     {:<14} {:?} top {:?}",
                        engine.engine, engine.places[i], engine.tops[i]
                    );
                }
            }
            for engine in &ranked {
                let (mrr, at5) = rank::summary(engine);
                println!("{}: MRR@10 {mrr:.3}, hits@5 {at5}", engine.engine);
            }
            // the ranking as markdown
            if let Some(dir) = out.parent() {
                std::fs::create_dir_all(dir)?;
            }
            std::fs::write(&out, rank::markdown(&queries.query, &ranked))?;
        }
    }
    Ok(())
}
