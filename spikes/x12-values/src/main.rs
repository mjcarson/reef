//! X12's spike: count a repo's value facts (`stats`), look at a stratum's units with what the
//! facts say (`peek`), draw the sample to judge (`sample`), score it (`score`), and price the
//! facts (`price`)

use clap::{Parser, Subcommand};
use std::path::PathBuf;

use x12_values::chains::Chains;
use x12_values::repo::Repo;
use x12_values::sample::{self, Rng};

/// X12: a value followed through calls, priced
#[derive(Parser)]
struct Args {
    /// What to do
    #[command(subcommand)]
    command: Command,
}

/// Where a repo is read from
#[derive(clap::Args)]
struct At {
    /// The repo's name
    #[arg(long)]
    name: String,
    /// Its checkout
    #[arg(long)]
    repo: PathBuf,
    /// The commit
    #[arg(long)]
    rev: String,
}

/// The subcommands
#[derive(Subcommand)]
enum Command {
    /// Counts a repo's facts and how well its fns line up
    Stats {
        /// The repo
        #[command(flatten)]
        at: At,
    },
    /// Prints some of a stratum's units with what the facts say, to shape the rules
    Peek {
        /// The repo
        #[command(flatten)]
        at: At,
        /// The stratum
        #[arg(long)]
        stratum: String,
        /// How many units
        #[arg(long, default_value_t = 20)]
        count: usize,
        /// The seed
        #[arg(long, default_value_t = 1)]
        seed: u64,
    },
    /// Prints the links of a repo's fns whose link holds some text, to name a truth by
    Links {
        /// The repo
        #[command(flatten)]
        at: At,
        /// The text the link holds
        #[arg(long)]
        grep: String,
    },
    /// Draws the sample to judge: runs/<name>/sample.json and sample.md
    Sample {
        /// The repo
        #[command(flatten)]
        at: At,
        /// The first unit's number
        #[arg(long, default_value_t = 1)]
        first: usize,
    },
    /// Scores the judged sample: runs/score.md and runs/disagreements.md
    Score,
    /// Times the value walk on C204's ten files at 7a66983: runs/reef/c204.md
    C204 {
        /// reef's checkout
        #[arg(long)]
        repo: PathBuf,
    },
    /// Prices the facts: runs/<name>/price.md
    Price {
        /// The repo
        #[command(flatten)]
        at: At,
        /// How many first-parent commits before the pinned one are replayed
        #[arg(long, default_value_t = 10)]
        commits: usize,
    },
}

/// The spike's own directory, where `runs/` and `judged.toml` are
fn spike() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn main() -> anyhow::Result<()> {
    let args = Args::parse();
    let runs = spike().join("runs");
    match args.command {
        Command::Stats { at } => {
            // the repo, how long it took to read, and what the facts hold
            let started = std::time::Instant::now();
            let repo = Repo::load(&at.name, &at.repo, &at.rev)?;
            let loaded_in = started.elapsed();
            let chains = Chains::build(&repo);
            let misaligned = repo.sources.iter().filter(|source| !source.aligned).count();
            let count = |of: fn(&x12_values::values::FileValues) -> usize| -> usize {
                repo.sources.iter().map(|source| of(&source.values)).sum()
            };
            println!(
                "{} at {}: {} files ({} unread, {misaligned} not lined up), {} fns, {} calls, {} binders, {} sites, read in {loaded_in:?}",
                repo.name,
                repo.commit,
                repo.sources.len(),
                repo.unread,
                count(|values| values.fns.len()),
                count(|values| values.calls.len()),
                count(|values| values.binders.len()),
                repo.sites.len(),
            );
            let back: usize = chains.gives_back.values().map(|back| back.len()).sum();
            println!(
                "{} bindings read, {back} params given back, {} calls' results bound",
                chains.uses.len(),
                chains.results.len()
            );
            for (stratum, found) in sample::universe(&repo, &chains) {
                println!("  {stratum:>16} {}", found.len());
            }
        }
        Command::Peek {
            at,
            stratum,
            count,
            seed,
        } => {
            // a few of the stratum's units, the facts' claims shown
            let repo = Repo::load(&at.name, &at.repo, &at.rev)?;
            let chains = Chains::build(&repo);
            let strata = sample::universe(&repo, &chains);
            let found = strata.get(stratum.as_str()).cloned().unwrap_or_default();
            let mut rng = Rng(seed);
            for index in rng.pick(found.len(), count) {
                let unit = sample::unit(&repo, &chains, &found[index], &stratum, index);
                let source = repo
                    .sources
                    .iter()
                    .find(|source| source.path == unit.path)
                    .expect("its file");
                println!(
                    "{}:{} `{}` {:?} value `{}` via {:?} follows {} resolved {} claims {:?}\n    {}",
                    unit.path,
                    unit.line + 1,
                    unit.call,
                    unit.slot,
                    unit.value,
                    unit.via,
                    unit.follows,
                    unit.resolved,
                    unit.claims,
                    source.line(unit.line).trim()
                );
            }
        }
        Command::Links { at, grep } => {
            // every lined-up fn's link holding the text, with its params
            let repo = Repo::load(&at.name, &at.repo, &at.rev)?;
            let mut found: Vec<(&String, &(u32, u32))> = repo
                .link_of
                .iter()
                .filter(|(_, link)| link.contains(&grep))
                .map(|(key, link)| (link, key))
                .collect();
            found.sort();
            for (link, key) in found {
                let one = &repo.sources[key.0 as usize].values.fns[key.1 as usize];
                let params: Vec<String> = one
                    .params
                    .iter()
                    .map(|param| match param.is_self {
                        true => "self".to_string(),
                        false => param.names.join(","),
                    })
                    .collect();
                println!("{link} ({})", params.join(", "));
            }
        }
        Command::Sample { at, first } => {
            let repo = Repo::load(&at.name, &at.repo, &at.rev)?;
            let drawn = sample::draw(&repo, first, &runs)?;
            println!("{} units drawn from {}", drawn.units.len(), repo.name);
            for (stratum, size) in &drawn.sizes {
                println!("  {stratum:>16} {size}");
            }
        }
        Command::Score => x12_values::score::score(&spike())?,
        Command::C204 { repo } => x12_values::price::c204(&repo, &runs)?,
        Command::Price { at, commits } => {
            let repo = Repo::load(&at.name, &at.repo, &at.rev)?;
            x12_values::price::price(&repo, &at.repo, commits, &runs)?;
        }
    }
    Ok(())
}
