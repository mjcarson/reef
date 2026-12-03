//! X10's spike: `edges` resolves every call site each way, `sample` draws sites to judge,
//! `score` weighs the judgments, and `update` times a commit's update

use clap::{Parser, Subcommand};
use std::path::PathBuf;

use x9_ties::git::Repo;
use x10_edges::edges::{self, Inputs};

/// X10's spike: a Rust code graph's edges, priced
#[derive(Parser)]
struct Args {
    /// Where the runs are written
    #[arg(long, default_value = "runs")]
    out: PathBuf,
    /// What to do
    #[command(subcommand)]
    command: Command,
}

/// The spike's commands
#[derive(Subcommand)]
enum Command {
    /// Resolve every call site of a repo at HEAD, each way
    Edges {
        /// The repo's root
        #[arg(long)]
        repo: PathBuf,
        /// Its name in the runs
        #[arg(long)]
        name: String,
        /// A directory to keep, such as `crates/`; none keeps every file
        #[arg(long)]
        prefix: Vec<String>,
        /// A SCIP index, as `<file>=<project root from the repo's root>`
        #[arg(long)]
        scip: Vec<String>,
        /// A directory of rustdoc's JSON, as `<dir>=<workspace root from the repo's root>`
        #[arg(long)]
        rustdoc: Vec<String>,
    },
    /// Draw a seeded, stratified sample of a repo's sites to judge, written blind
    Sample {
        /// The repo's root
        #[arg(long)]
        repo: PathBuf,
        /// Its name in the runs
        #[arg(long)]
        name: String,
        /// The generator's seed
        #[arg(long, default_value_t = 10)]
        seed: u64,
        /// The number the first drawn site takes
        #[arg(long, default_value_t = 1)]
        first: usize,
    },
    /// Score each way's precision and recall on the judged sample
    Score {
        /// The judgments
        #[arg(long, default_value = "judged.toml")]
        judged: PathBuf,
    },
    /// Replay the last commits through the ts ways, timing each one's update
    Update {
        /// The repo's root
        #[arg(long)]
        repo: PathBuf,
        /// Its name in the runs
        #[arg(long)]
        name: String,
        /// A directory to keep, such as `crates/`; none keeps every file
        #[arg(long)]
        prefix: Vec<String>,
        /// How many commits to replay after the first
        #[arg(long, default_value_t = 5)]
        commits: usize,
    },
    /// Write the method names std defines, from the sysroot's sources
    StdNames {
        /// The sysroot's `lib/rustlib/src/rust/library`
        #[arg(long)]
        library: PathBuf,
    },
    /// Print the SCIP symbol at a position and every definition it has
    Probe {
        /// A SCIP index, as `<file>=<project root from the repo's root>`
        #[arg(long)]
        scip: Vec<String>,
        /// The file's path from the repo's root
        #[arg(long)]
        path: String,
        /// The 1-based line
        #[arg(long)]
        line: u32,
        /// The 1-based byte column
        #[arg(long)]
        col: u32,
    },
}

/// Splits `<path>=<prefix>` into its path and prefix
///
/// # Arguments
///
/// * `arg` - The argument
fn split(arg: &str) -> (PathBuf, String) {
    match arg.split_once('=') {
        Some((path, prefix)) => (PathBuf::from(path), prefix.to_string()),
        None => (PathBuf::from(arg), String::new()),
    }
}

/// Runs one of the spike's commands
fn main() -> anyhow::Result<()> {
    let args = Args::parse();
    std::fs::create_dir_all(&args.out)?;
    match args.command {
        Command::Edges {
            repo,
            name,
            prefix,
            scip,
            rustdoc,
        } => {
            // the repo, its blob reader started
            let mut repo = Repo::open(&repo.canonicalize()?)?;
            let inputs = Inputs {
                scip: scip.iter().map(|arg| split(arg)).collect(),
                rustdoc: rustdoc.iter().map(|arg| split(arg)).collect(),
                prefixes: prefix,
                std_methods: std::fs::read_to_string(args.out.join("std-methods.txt"))
                    .unwrap_or_default()
                    .lines()
                    .map(str::to_string)
                    .collect(),
            };
            edges::run(&mut repo, &name, &inputs, &args.out)
        }
        Command::Sample {
            repo,
            name,
            seed,
            first,
        } => x10_edges::sample::run(&repo.canonicalize()?, &name, &args.out, seed, first),
        Command::Update {
            repo,
            name,
            prefix,
            commits,
        } => {
            let mut repo = Repo::open(&repo.canonicalize()?)?;
            let std_methods = std::fs::read_to_string(args.out.join("std-methods.txt"))
                .unwrap_or_default()
                .lines()
                .map(str::to_string)
                .collect();
            x10_edges::update::run(&mut repo, &name, &prefix, commits, std_methods, &args.out)
        }
        Command::Score { judged } => x10_edges::score::run(&args.out, &judged),
        Command::StdNames { library } => {
            let names = x10_edges::stdnames::read(&library)?;
            let mut text = String::new();
            for name in &names {
                text.push_str(name);
                text.push('\n');
            }
            std::fs::write(args.out.join("std-methods.txt"), text)?;
            println!("{} names", names.len());
            Ok(())
        }
        Command::Probe {
            scip,
            path,
            line,
            col,
        } => {
            // the indexes merged, then the symbol at the position
            let mut merged = x10_edges::scip::Scip::default();
            for arg in &scip {
                let (file, prefix) = split(arg);
                merged.load(&file, &prefix)?;
            }
            let symbol = merged.symbol_at(&path, line - 1, col - 1).cloned();
            println!("symbol: {symbol:?}");
            if let Some(symbol) = symbol {
                for (def_path, def_line) in merged.definitions(&symbol) {
                    println!("  defined at {def_path}:{}", def_line + 1);
                }
            }
            println!("symbols defined more than once: {}", merged.shared());
            Ok(())
        }
    }
}
