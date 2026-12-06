//! Prices X12's value facts: their size beside reef's own facts, the time they add to a
//! commit's ingest, and how far a chain reaches
//!
//! - **Size:** each file's value facts in bincode, as the ingest's blob cache keeps reef's facts,
//!   beside those facts; and the steps a commit's calls make, each a call's slot into a fn's param.
//! - **Time:** the value walk over the whole repo's trees, parsed apart, against `facts_of`'s
//!   parse and walk; then the first-parent commits before the pinned one, each its changed Rust
//!   blobs walked; and the steps, every binding's uses and every fn's params given back, built
//!   over the whole repo, the most a commit would ever do again.
//! - **Reach:** from every param and every binder's name, the fns a chain reaches at most 8 calls
//!   deep, call steps alone and with maybe steps, and the time a chain takes.

use std::collections::{BTreeMap, HashSet};
use std::fmt::Write as _;
use std::path::Path;
use std::time::Instant;

use reef::git::Checkout;
use serde::Serialize;

use crate::chains::{Chains, Slot, Use};
use crate::repo::{Binding, Repo};
use crate::values;

/// A read as C210 would keep it: its local by its index among the file's locals (`u32::MAX` for
/// `self`), its form, and the call it is read through by the call's index and slot
type LeanRead = (u32, u8, Option<(u32, u8, u8, u8)>);

/// One file's value facts as C210 would keep them: each fn's params as their locals and its
/// returns' reads, each call's receiver's and arguments' reads, and each binder's reads and the
/// call its value is the result of
type LeanFile = (
    Vec<(Vec<Vec<u32>>, Vec<LeanRead>)>,
    Vec<(Vec<LeanRead>, Vec<Vec<LeanRead>>)>,
    Vec<(u32, Vec<LeanRead>, Option<u32>)>,
);

/// How many rounds a whole-repo timing takes, its median kept
const ROUNDS: usize = 5;

/// How many calls deep a chain goes
const DEPTH: u32 = 8;

/// A spread of figures: the median, the least and the most
#[derive(Debug, Clone, Copy, Serialize)]
pub struct Spread {
    /// The median
    pub median: f64,
    /// The least
    pub lo: f64,
    /// The most
    pub hi: f64,
}

impl Spread {
    /// The spread of some figures
    ///
    /// # Arguments
    ///
    /// * `figures` - The figures
    fn of(mut figures: Vec<f64>) -> Spread {
        figures.sort_by(f64::total_cmp);
        let at = |share: f64| -> f64 {
            if figures.is_empty() {
                return f64::NAN;
            }
            let index = ((figures.len() - 1) as f64 * share).round() as usize;
            figures[index]
        };
        Spread {
            median: at(0.5),
            lo: figures.first().copied().unwrap_or(f64::NAN),
            hi: figures.last().copied().unwrap_or(f64::NAN),
        }
    }

    /// The spread as `[median, lo, hi]`
    fn cell(&self, digits: usize) -> String {
        format!(
            "{:.digits$} ({:.digits$} to {:.digits$})",
            self.median, self.lo, self.hi
        )
    }
}

/// A percentile of some figures, sorted
///
/// # Arguments
///
/// * `sorted` - The figures, sorted
/// * `share` - The percentile, as a share
fn percentile(sorted: &[f64], share: f64) -> f64 {
    if sorted.is_empty() {
        return f64::NAN;
    }
    let index = ((sorted.len() - 1) as f64 * share).round() as usize;
    sorted[index]
}

/// One commit replayed
#[derive(Debug, Clone, Serialize)]
pub struct Replayed {
    /// The commit
    pub commit: String,
    /// How many Rust blobs it changed
    pub files: usize,
    /// Their parse and reef's facts walk, in ms
    pub facts_ms: f64,
    /// Their parse alone, in ms
    pub parse_ms: f64,
    /// Their value walk, over the trees already parsed, in ms
    pub values_ms: f64,
    /// Their value facts encoded and decoded as the cache would, in ms
    pub cache_ms: f64,
}

/// What `price` finds for a repo
#[derive(Debug, Clone, Serialize)]
pub struct Priced {
    /// The repo
    pub name: String,
    /// The commit
    pub commit: String,
    /// Its Rust files read
    pub files: usize,
    /// Of them, those whose fns didn't line up with reef's facts
    pub misaligned: usize,
    /// reef's facts' bytes, in bincode
    pub facts_bytes: usize,
    /// The value facts' bytes, in bincode
    pub values_bytes: usize,
    /// The value facts' bytes as C210 would keep them, in bincode
    pub lean_bytes: usize,
    /// The steps the repo's calls make: call steps, and maybe steps too
    pub steps: (usize, usize),
    /// The steps' bytes, each its call, slot, fn and param as five integers, in bincode
    pub steps_bytes: usize,
    /// The whole repo's parse and reef's walk, in ms
    pub facts_ms: Spread,
    /// The whole repo's parse alone, in ms
    pub parse_ms: Spread,
    /// The whole repo's value walk over its trees, in ms
    pub values_ms: Spread,
    /// Every binding's uses and every fn's params given back, built over the whole repo, in ms
    pub chains_ms: Spread,
    /// Each commit replayed
    pub replayed: Vec<Replayed>,
    /// How many chains were walked
    pub starts: usize,
    /// The fns a chain reached, call steps alone: p50, p99, max
    pub reach_call: (f64, f64, f64),
    /// The fns a chain reached with maybe steps: p50, p99, max
    pub reach_maybe: (f64, f64, f64),
    /// A chain's time with maybe steps, in ms: p50, p99, max
    pub chain_ms: (f64, f64, f64),
}

/// Times a closure over some rounds, in ms each
///
/// # Arguments
///
/// * `rounds` - How many rounds
/// * `run` - The closure
fn timed(rounds: usize, mut run: impl FnMut()) -> Spread {
    let mut figures = Vec::with_capacity(rounds);
    for _ in 0..rounds {
        let started = Instant::now();
        run();
        figures.push(started.elapsed().as_secs_f64() * 1e3);
    }
    Spread::of(figures)
}

/// Prices a repo's value facts, writing `runs/<name>/price.md` and `price.json`
///
/// # Arguments
///
/// * `repo` - The repo, read at its pinned commit
/// * `dir` - Its checkout, for the commits before the pinned one
/// * `commits` - How many first-parent commits before the pinned one are replayed
/// * `out` - The runs' directory
pub fn price(repo: &Repo, dir: &Path, commits: usize, out: &Path) -> anyhow::Result<()> {
    // the size of each kind of fact, as the blob cache keeps reef's
    let mut facts_bytes = 0;
    let mut values_bytes = 0;
    for source in &repo.sources {
        facts_bytes += bincode::serialize(&source.facts)?.len();
        values_bytes += bincode::serialize(&source.values)?.len();
    }
    let misaligned = repo.sources.iter().filter(|source| !source.aligned).count();
    let mut lean_bytes = 0;
    for file in 0..repo.sources.len() {
        lean_bytes += bincode::serialize(&lean(repo, file as u32))?.len();
    }
    // the whole repo's parse and walks, each timed apart
    let texts: Vec<&str> = repo.sources.iter().map(|source| source.text.as_str()).collect();
    let facts_ms = timed(ROUNDS, || {
        for text in &texts {
            std::hint::black_box(reef::outline::rust::facts_of(text));
        }
    });
    let parse_ms = timed(ROUNDS, || {
        for text in &texts {
            std::hint::black_box(values::parse(text));
        }
    });
    let trees: Vec<_> = texts.iter().map(|text| values::parse(text)).collect();
    let values_ms = timed(ROUNDS, || {
        for (tree, text) in trees.iter().zip(&texts) {
            if let Some(tree) = tree {
                std::hint::black_box(values::read_tree(tree.root_node(), text));
            }
        }
    });
    drop(trees);
    // the steps over the whole repo, built again each round
    let chains_ms = timed(ROUNDS, || {
        let chains = Chains::build(repo);
        std::hint::black_box(count_steps(&chains));
    });
    let chains = Chains::build(repo);
    let (steps, call_steps, maybe_steps) = count_steps(&chains);
    let steps_bytes = bincode::serialize(&steps)?.len();
    // the commits before the pinned one, each its changed Rust blobs walked
    let replayed = replay(dir, &repo.commit, commits)?;
    // every chain, from every param and every binder's name
    let mut starts: Vec<Binding> = Vec::new();
    for bindings in chains.params.values() {
        starts.extend(bindings.iter().flatten().copied());
    }
    for bindings in chains.bound.values() {
        starts.extend(bindings.iter().copied());
    }
    let starts: Vec<Binding> = starts.into_iter().collect::<HashSet<_>>().into_iter().collect();
    let mut reach_call = Vec::with_capacity(starts.len());
    let mut reach_maybe = Vec::with_capacity(starts.len());
    let mut chain_ms = Vec::with_capacity(starts.len());
    for start in &starts {
        reach_call.push(chains.chain(*start, DEPTH, false).len() as f64);
        let started = Instant::now();
        let reached = chains.chain(*start, DEPTH, true);
        chain_ms.push(started.elapsed().as_secs_f64() * 1e3);
        reach_maybe.push(reached.len() as f64);
    }
    let triple = |mut figures: Vec<f64>| {
        figures.sort_by(f64::total_cmp);
        (
            percentile(&figures, 0.5),
            percentile(&figures, 0.99),
            figures.last().copied().unwrap_or(f64::NAN),
        )
    };
    let priced = Priced {
        name: repo.name.clone(),
        commit: repo.commit.clone(),
        files: repo.sources.len(),
        misaligned,
        facts_bytes,
        values_bytes,
        lean_bytes,
        steps: (call_steps, maybe_steps),
        steps_bytes,
        facts_ms,
        parse_ms,
        values_ms,
        chains_ms,
        replayed,
        starts: starts.len(),
        reach_call: triple(reach_call),
        reach_maybe: triple(reach_maybe),
        chain_ms: triple(chain_ms),
    };
    let dir = out.join(&repo.name);
    crate::write(&dir.join("price.json"), serde_json::to_vec_pretty(&priced)?)?;
    let md = render(&priced);
    crate::write(&dir.join("price.md"), &md)?;
    print!("{md}");
    Ok(())
}

/// One file's value facts as C210 would keep them, each read named by its local's index
///
/// # Arguments
///
/// * `repo` - The repo
/// * `file` - The file
fn lean(repo: &Repo, file: u32) -> LeanFile {
    let source = &repo.sources[file as usize];
    // a read by its local's index, its form and the call it is read through
    let read = |one: &values::Read| -> LeanRead {
        let local = match repo.binding_at(file, &one.name, one.byte) {
            Some(Binding::Local(_, at)) => at,
            _ => u32::MAX,
        };
        let via = one.via.and_then(|via| {
            let call = *source.call_at.get(&(via.line, via.col))?;
            let slot = via.slot.map_or(0, |arg| arg as u8 + 1);
            Some((call, slot, via.inner as u8, via.outer as u8))
        });
        (local, one.form as u8, via)
    };
    let reads = |list: &[values::Read]| -> Vec<LeanRead> { list.iter().map(read).collect() };
    // each fn's params as their locals, by name at its body's start
    let fns = source
        .values
        .fns
        .iter()
        .map(|one| {
            let body = one.body.map_or(0, |(start, _)| start);
            let params = one
                .params
                .iter()
                .map(|param| {
                    param
                        .names
                        .iter()
                        .filter_map(|name| match repo.binding_at(file, name, body) {
                            Some(Binding::Local(_, at)) => Some(at),
                            _ => None,
                        })
                        .collect()
                })
                .collect();
            (params, reads(&one.returns))
        })
        .collect();
    let calls = source
        .values
        .calls
        .iter()
        .map(|call| (reads(&call.recv), call.args.iter().map(|arg| reads(arg)).collect()))
        .collect();
    let binders = source
        .values
        .binders
        .iter()
        .map(|binder| {
            let result = binder
                .result_of
                .and_then(|place| source.call_at.get(&place).copied());
            (binder.at, reads(&binder.reads), result)
        })
        .collect();
    (fns, calls, binders)
}

/// Every step the repo's calls make, each its call's file and index, its slot (0 for the
/// receiver, an argument's position plus 1 else), and its fn's file, index and param; with how
/// many are call steps and how many maybe steps
///
/// # Arguments
///
/// * `chains` - What the facts say of its values
fn count_steps(chains: &Chains) -> (Vec<(u32, u32, u32, u32, u32, u32)>, usize, usize) {
    let mut steps = Vec::new();
    let (mut call_steps, mut maybe_steps) = (0, 0);
    // each slot some binding is read in as the value
    let mut slots: BTreeMap<(u32, u32), Vec<Slot>> = BTreeMap::new();
    for (binding, uses) in &chains.uses {
        for (used, form, via) in uses {
            if !chains.passes(binding.file(), *form, *via) {
                continue;
            }
            let (call, slot) = match used {
                Use::Arg(call, arg) => (*call, Slot::Arg(*arg)),
                Use::Recv(call) => (*call, Slot::Recv),
                _ => continue,
            };
            let list = slots.entry((binding.file(), call)).or_default();
            if !list.contains(&slot) {
                list.push(slot);
            }
        }
    }
    // each such slot's steps into the fns its call resolves to
    for ((file, call), list) in &slots {
        for slot in list {
            let found = chains.steps_at(*file, *call, *slot);
            let maybe = found.len() > 1;
            for (target, index) in found {
                let slot = match slot {
                    Slot::Recv => 0,
                    Slot::Arg(arg) => arg + 1,
                };
                steps.push((*file, *call, slot, target.0, target.1, index));
                if maybe {
                    maybe_steps += 1;
                } else {
                    call_steps += 1;
                }
            }
        }
    }
    (steps, call_steps, maybe_steps)
}

/// Replays the first-parent commits before a commit: each one's changed Rust blobs parsed, then
/// reef's facts and the value walk timed apart, and the value facts sent through the cache's
/// encoding
///
/// # Arguments
///
/// * `dir` - The checkout
/// * `head` - The pinned commit
/// * `count` - How many commits
fn replay(dir: &Path, head: &str, count: usize) -> anyhow::Result<Vec<Replayed>> {
    let checkout = Checkout::open(dir)?;
    // the commits, newest first, each with its first parent
    let mut commits = Vec::new();
    let mut at = head.to_string();
    while commits.len() < count {
        let Some(parent) = checkout.parents(&at)?.into_iter().next() else {
            break;
        };
        commits.push((at.clone(), parent.clone()));
        at = parent;
    }
    let mut replayed = Vec::new();
    for (commit, parent) in commits {
        // the Rust blobs it added or changed
        let now: BTreeMap<String, String> = checkout.files_at(&commit)?.into_iter().collect();
        let before: BTreeMap<String, String> = checkout.files_at(&parent)?.into_iter().collect();
        let texts: Vec<String> = now
            .iter()
            .filter(|(path, blob)| path.ends_with(".rs") && before.get(*path) != Some(*blob))
            .filter_map(|(_, blob)| String::from_utf8(checkout.blob(blob).ok()?).ok())
            .collect();
        // reef's facts, then the parse alone, then the value walk over the trees
        let facts_ms = timed(ROUNDS, || {
            for text in &texts {
                std::hint::black_box(reef::outline::rust::facts_of(text));
            }
        })
        .median;
        let parse_ms = timed(ROUNDS, || {
            for text in &texts {
                std::hint::black_box(values::parse(text));
            }
        })
        .median;
        let trees: Vec<_> = texts.iter().map(|text| values::parse(text)).collect();
        let mut walked = Vec::new();
        let values_ms = timed(ROUNDS, || {
            walked.clear();
            for (tree, text) in trees.iter().zip(&texts) {
                if let Some(tree) = tree {
                    walked.push(values::read_tree(tree.root_node(), text));
                }
            }
        })
        .median;
        // the cache's encoding and decoding of what was walked
        let cache_ms = timed(ROUNDS, || {
            for one in &walked {
                let bytes = bincode::serialize(one).expect("encoded");
                let back: values::FileValues = bincode::deserialize(&bytes).expect("decoded");
                std::hint::black_box(back);
            }
        })
        .median;
        replayed.push(Replayed {
            commit: commit[..10].to_string(),
            files: texts.len(),
            facts_ms,
            parse_ms,
            values_ms,
            cache_ms,
        });
    }
    Ok(replayed)
}

/// The ten files C204 timed one-commit ingests by, each at `7a66983` (the ingest-timing note)
pub const C204_FILES: &[&str] = &[
    "crates/reef/src/cli.rs",
    "central/reef-service/src/api.rs",
    "crates/reef/src/outline/rust.rs",
    "crates/reef/src/client.rs",
    "crates/reef-model/src/lib.rs",
    "crates/reef-api/src/lib.rs",
    "central/reef-service/src/store.rs",
    "crates/reef/src/git.rs",
    "crates/reef-render/src/book.rs",
    "central/reef-service/src/service.rs",
];

/// Times reef's facts and the value walk on each of C204's ten files at `7a66983`, as a
/// one-commit ingest parses one of them, writing `runs/reef/c204.md`
///
/// # Arguments
///
/// * `dir` - reef's checkout
/// * `out` - The runs' directory
pub fn c204(dir: &Path, out: &Path) -> anyhow::Result<()> {
    let checkout = Checkout::open(dir)?;
    let commit = checkout
        .commit("7a66983")?
        .ok_or_else(|| anyhow::anyhow!("7a66983 names no commit"))?;
    let tree: BTreeMap<String, String> = checkout.files_at(&commit)?.into_iter().collect();
    let mut md = String::from(
        "# C204's ten files at `7a66983`\n\nEach file's parse and reef's facts walk, and the value walk over the tree \
         parsed already, with its cache encoding, the median of 5 rounds in ms.\n\n| File | Parse and facts | Value walk and cache | Added |\n|---|---:|---:|---:|\n",
    );
    let mut added = Vec::new();
    for path in C204_FILES {
        let blob = tree
            .get(*path)
            .ok_or_else(|| anyhow::anyhow!("{path} isn't at 7a66983"))?;
        let text = String::from_utf8(checkout.blob(blob)?)?;
        // reef's facts, then the value walk and its cache encoding
        let facts_ms = timed(ROUNDS, || {
            std::hint::black_box(reef::outline::rust::facts_of(&text));
        })
        .median;
        let tree = values::parse(&text).ok_or_else(|| anyhow::anyhow!("{path} doesn't parse"))?;
        let values_ms = timed(ROUNDS, || {
            let found = values::read_tree(tree.root_node(), &text);
            let bytes = bincode::serialize(&found).expect("encoded");
            let back: values::FileValues = bincode::deserialize(&bytes).expect("decoded");
            std::hint::black_box(back);
        })
        .median;
        added.push(values_ms);
        let _ = writeln!(
            md,
            "| `{path}` | {facts_ms:.2} | {values_ms:.2} | {:.0}% |",
            values_ms * 100.0 / facts_ms
        );
    }
    let spread = Spread::of(added);
    let _ = writeln!(md, "\nThe value walk and cache added {} ms a file.", spread.cell(2));
    crate::write(&out.join("reef").join("c204.md"), &md)?;
    print!("{md}");
    Ok(())
}

/// The figures as `price.md` shows them
///
/// # Arguments
///
/// * `priced` - The figures
fn render(priced: &Priced) -> String {
    let mut md = String::new();
    let mib = |bytes: usize| bytes as f64 / (1 << 20) as f64;
    let _ = writeln!(
        md,
        "# {}'s value facts, priced at `{}`\n\n{} Rust files, {} not lined up with reef's facts. Times are \
         the median of {ROUNDS} rounds, with the least and the most, on one thread of this machine.\n",
        priced.name, priced.commit, priced.files, priced.misaligned
    );
    let _ = writeln!(md, "## Size\n\n| | |\n|---|---:|");
    let _ = writeln!(md, "| reef's facts, bincode | {:.2} MiB |", mib(priced.facts_bytes));
    let _ = writeln!(
        md,
        "| The value facts, bincode | {:.2} MiB ({:.0}% of reef's) |",
        mib(priced.values_bytes),
        priced.values_bytes as f64 * 100.0 / priced.facts_bytes as f64
    );
    let _ = writeln!(
        md,
        "| The value facts as C210 would keep them, bincode | {:.2} MiB ({:.0}% of reef's) |",
        mib(priced.lean_bytes),
        priced.lean_bytes as f64 * 100.0 / priced.facts_bytes as f64
    );
    let _ = writeln!(
        md,
        "| Steps: call, maybe | {}, {} |",
        priced.steps.0, priced.steps.1
    );
    let _ = writeln!(md, "| The steps, bincode | {:.2} MiB |", mib(priced.steps_bytes));
    let _ = writeln!(md, "\n## The whole repo\n\n| | ms |\n|---|---:|");
    let _ = writeln!(md, "| Parse and reef's facts walk | {} |", priced.facts_ms.cell(1));
    let _ = writeln!(md, "| Parse alone | {} |", priced.parse_ms.cell(1));
    let _ = writeln!(md, "| The value walk, parsed already | {} |", priced.values_ms.cell(1));
    let _ = writeln!(
        md,
        "| Every binding's uses, every fn's params given back, every step | {} |",
        priced.chains_ms.cell(1)
    );
    let _ = writeln!(
        md,
        "\n## A commit\n\n| Commit | Rust blobs changed | Parse and facts, ms | Parse, ms | Value walk, ms | Cache, ms |\n|---|---:|---:|---:|---:|---:|"
    );
    for one in &priced.replayed {
        let _ = writeln!(
            md,
            "| `{}` | {} | {:.2} | {:.2} | {:.2} | {:.3} |",
            one.commit, one.files, one.facts_ms, one.parse_ms, one.values_ms, one.cache_ms
        );
    }
    let walks = Spread::of(priced.replayed.iter().map(|one| one.values_ms + one.cache_ms).collect());
    let _ = writeln!(
        md,
        "\nA commit's value walk and cache: {} ms. With every step built again over the whole repo, \
         at most {:.1} ms more.",
        walks.cell(2),
        priced.chains_ms.hi
    );
    let _ = writeln!(
        md,
        "\n## Reach\n\nFrom each of {} starts, every param and every binder's name, at most {DEPTH} calls deep:\n\n| | p50 | p99 | max |\n|---|---:|---:|---:|",
        priced.starts
    );
    let _ = writeln!(
        md,
        "| Fns reached, call steps | {:.0} | {:.0} | {:.0} |",
        priced.reach_call.0, priced.reach_call.1, priced.reach_call.2
    );
    let _ = writeln!(
        md,
        "| Fns reached, maybe steps too | {:.0} | {:.0} | {:.0} |",
        priced.reach_maybe.0, priced.reach_maybe.1, priced.reach_maybe.2
    );
    let _ = writeln!(
        md,
        "| A chain's walk, maybe steps too, ms | {:.3} | {:.3} | {:.1} |",
        priced.chain_ms.0, priced.chain_ms.1, priced.chain_ms.2
    );
    md
}
