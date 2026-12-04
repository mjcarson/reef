//! C192's incremental edges replayed over this repo's own history: each commit's update from
//! its parent's resolution must read the same as resolving the commit from nothing
//!
//! It resolves each of the last commits by first parents twice, once from its parent's kept
//! resolution and once with nothing kept, and compares every file's edge set. It takes a while,
//! so it is opt-in: `reef test -p reef --release --test edges_history -- --ignored --nocapture`.
//! `REEF_EDGES_COMMITS` sets how many commits it replays, 30 by default.

use reef::git::Checkout;
use reef::outline::{EdgeInputs, Edges, grammars};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Instant;

/// One commit's edges, each file's set's id by its path, and how long resolving them took
///
/// # Arguments
///
/// * `checkout` - The checkout the commit is in
/// * `commit` - The commit's id
/// * `cache` - The cache's directory, or none to resolve from nothing
fn resolve(checkout: &Checkout, commit: &str, cache: Option<&Path>) -> (Edges, f64) {
    let started = Instant::now();
    let tree: BTreeMap<String, String> = checkout.files_at(commit).unwrap().into_iter().collect();
    let files = reef::code::code_files(checkout, &tree);
    let parents = checkout.parents(commit).unwrap();
    let mut read = |blob: &str| checkout.blob(blob).ok();
    // Rust's grammar, the only one that resolves edges
    let grammar = grammars()
        .iter()
        .find(|grammar| grammar.name() == "rust")
        .unwrap();
    let edges = grammar
        .edges(
            EdgeInputs {
                commit,
                parents: &parents,
                files: &files,
                tree: &tree,
                read: &mut read,
            },
            cache,
        )
        .unwrap();
    (edges, started.elapsed().as_secs_f64() * 1e3)
}

/// Each file's set's id, by its path
///
/// # Arguments
///
/// * `edges` - A commit's edges
fn ids(edges: &Edges) -> BTreeMap<String, String> {
    edges
        .files
        .iter()
        .map(|file| (file.path.clone(), file.id.clone()))
        .collect()
}

/// Each commit's update from its parent's resolution reads as resolving it from nothing, over
/// this repo's last commits
#[test]
#[ignore = "replays this repo's history, resolving each commit twice"]
fn incremental_edges_match_a_whole_resolve_over_this_repos_history() {
    let root: PathBuf = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let count: usize = std::env::var("REEF_EDGES_COMMITS")
        .ok()
        .and_then(|count| count.parse().ok())
        .unwrap_or(30);
    // the commits by first parents, oldest first
    let listed = Command::new("git")
        .arg("-C")
        .arg(&root)
        .args([
            "rev-list",
            "--first-parent",
            "-n",
            &(count + 1).to_string(),
            "HEAD",
        ])
        .output()
        .unwrap();
    let mut commits: Vec<String> = String::from_utf8(listed.stdout)
        .unwrap()
        .lines()
        .map(str::to_string)
        .collect();
    commits.reverse();
    let checkout = Checkout::open(&root).unwrap();
    let cache = std::env::temp_dir().join(format!("reef-edges-history-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&cache);
    // the first from nothing into the cache, then each from its parent's
    let (first, ms) = resolve(&checkout, &commits[0], Some(&cache));
    println!(
        "{} from nothing: {:.0} ms, {} refs, {} parsed",
        &commits[0][..10],
        ms,
        first.refs,
        first.parsed
    );
    let mut mismatched = Vec::new();
    for commit in &commits[1..] {
        let (update, update_ms) = resolve(&checkout, commit, Some(&cache));
        let (whole, _) = resolve(&checkout, commit, None);
        let (got, want) = (ids(&update), ids(&whole));
        let differ: Vec<&String> = want
            .keys()
            .chain(got.keys())
            .filter(|path| got.get(*path) != want.get(*path))
            .collect();
        println!(
            "{}: {:.0} ms, {} of {} refs resolved, {} parsed, whole {}, {} files differ",
            &commit[..10],
            update_ms,
            update.resolved,
            update.refs,
            update.parsed,
            update.whole,
            differ.len()
        );
        if !differ.is_empty() {
            mismatched.push(format!("{}: {:?}", &commit[..10], differ));
        }
    }
    if std::env::var_os("REEF_EDGES_KEEP").is_none() {
        let _ = std::fs::remove_dir_all(&cache);
    }
    assert!(mismatched.is_empty(), "{mismatched:#?}");
}
