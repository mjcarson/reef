//! X9's spike: `candidates` suggests ties from the docs, `replay` replays history over the ties
//! kept, `sample` draws flags to judge, and `score` weighs the judgments

use clap::{Parser, Subcommand};
use std::path::PathBuf;

use x9_ties::candidates;
use x9_ties::git::Repo;
use x9_ties::{replay, sample, score};

/// X9's spike: which code changes stale a doc
#[derive(Parser)]
struct Args {
    /// The repo's root
    #[arg(long, default_value = "../..")]
    repo: PathBuf,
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
    /// Resolve every name of code the docs mention into tie candidates
    Candidates,
    /// Replay the history from a commit over the ties
    Replay {
        /// The ties
        #[arg(long, default_value = "ties.toml")]
        ties: PathBuf,
        /// The commit to replay back from; X9's judged sample was drawn from `1eff148`
        #[arg(long, default_value = "HEAD")]
        rev: String,
    },
    /// Draw a seeded sample of the replay's flags to judge
    Sample {
        /// The generator's seed
        #[arg(long, default_value_t = 9)]
        seed: u64,
    },
    /// Weigh the judged sample against the replay
    Score {
        /// The judgments
        #[arg(long, default_value = "judged.toml")]
        judged: PathBuf,
    },
}

/// Runs one of the spike's commands
fn main() -> anyhow::Result<()> {
    let args = Args::parse();
    // the repo, its blob reader started
    let mut repo = Repo::open(&args.repo.canonicalize()?)?;
    std::fs::create_dir_all(&args.out)?;
    match args.command {
        Command::Candidates => candidates::run(&mut repo, &args.out),
        Command::Replay { ties, rev } => replay::run(&mut repo, &ties, &rev, &args.out),
        Command::Sample { seed } => sample::run(&mut repo, &args.out, seed),
        Command::Score { judged } => score::run(&args.out, &judged),
    }
}
