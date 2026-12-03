//! What the ts ways cost after one commit: the last commits replayed, each one's changed blobs
//! parsed into a cache kept by blob, the index and the resolver built again, and the sites
//! resolved again, all of them or only those the commit could have changed
//!
//! A site a commit could have changed is one in a file it changed, or one whose callee's name is
//! the name of an item in a file it changed, before or after.

use std::collections::HashSet;
use std::fmt::Write as _;
use std::path::Path;
use std::time::Instant;

use x9_ties::git::{Repo, git};

use crate::index::{Cache, Index, tree_files};
use crate::resolve::{Mode, Resolver};

/// One commit's timings
struct Step {
    /// The commit, short
    commit: String,
    /// Its Rust files changed
    changed: usize,
    /// Blobs parsed, rather than taken from the cache
    parsed: usize,
    /// Milliseconds reading and parsing them
    parse_ms: f64,
    /// Milliseconds naming items and building the index's maps
    index_ms: f64,
    /// Milliseconds building the resolver's maps
    resolver_ms: f64,
    /// Milliseconds resolving every site, typed-unique
    all_ms: f64,
    /// The sites the commit could have changed
    affected: usize,
    /// Milliseconds resolving only those
    affected_ms: f64,
    /// Every site
    sites: usize,
}

/// Replays the last commits by first parents and writes `runs/<name>/update.md`
///
/// # Arguments
///
/// * `repo` - The repo
/// * `name` - Its name in the runs
/// * `prefixes` - The directories to keep, or none for every file
/// * `count` - How many commits to replay after the first
/// * `std_methods` - The method names std defines
/// * `out` - The runs' directory
pub fn run(
    repo: &mut Repo,
    name: &str,
    prefixes: &[String],
    count: usize,
    std_methods: HashSet<String>,
    out: &Path,
) -> anyhow::Result<()> {
    let root = repo.root.clone();
    // the commits, oldest first
    let listed = git(
        &root,
        &["rev-list", "--first-parent", "-n", &(count + 1).to_string(), "HEAD"],
    )?;
    let mut commits: Vec<String> = listed.lines().map(str::to_string).collect();
    commits.reverse();
    let mut cache = Cache::default();
    let mut steps = Vec::new();
    let mut before: Option<Vec<(String, String)>> = None;
    for commit in &commits {
        let files = tree_files(&root, commit, prefixes)?;
        // the files that changed since the commit before
        let old: HashSet<&(String, String)> = before.iter().flatten().collect();
        let new: HashSet<&(String, String)> = files.iter().collect();
        let changed_paths: HashSet<String> = old
            .symmetric_difference(&new)
            .map(|(path, _)| path.clone())
            .collect();
        let changed_blobs: Vec<String> = old
            .symmetric_difference(&new)
            .map(|(_, blob)| blob.clone())
            .collect();
        // parsed and indexed, the cache keeping every blob seen
        let (index, timing) = Index::build(&root, &files, &mut cache, &mut |blob| repo.text(blob))?;
        let started = Instant::now();
        let resolver = Resolver::new(&index, std_methods.clone());
        let resolver_ms = started.elapsed().as_secs_f64() * 1e3;
        // every site again
        let started = Instant::now();
        let mut sites = 0;
        for (at, file) in index.files.iter().enumerate() {
            for site in &file.facts.sites {
                let _ = resolver.site(at, site, true, Mode::Unique);
                sites += 1;
            }
        }
        let all_ms = started.elapsed().as_secs_f64() * 1e3;
        // only the sites the commit could have changed: in its files, or calling a name its
        // files' items have, on either side
        let started = Instant::now();
        let mut names: HashSet<&str> = HashSet::new();
        for blob in &changed_blobs {
            if let Some(facts) = cache.facts.get(blob) {
                names.extend(facts.items.iter().map(|item| item.name.as_str()));
            }
        }
        let mut affected = 0;
        for (at, file) in index.files.iter().enumerate() {
            let whole = changed_paths.contains(&file.path);
            for site in &file.facts.sites {
                let callee = site.path.last().map(String::as_str).unwrap_or_default();
                if whole || names.contains(callee) {
                    let _ = resolver.site(at, site, true, Mode::Unique);
                    affected += 1;
                }
            }
        }
        let affected_ms = started.elapsed().as_secs_f64() * 1e3;
        steps.push(Step {
            commit: commit[..10].to_string(),
            changed: if before.is_some() { changed_paths.len() } else { files.len() },
            parsed: timing.parsed,
            parse_ms: timing.parse_ms,
            index_ms: timing.build_ms,
            resolver_ms,
            all_ms,
            affected,
            affected_ms,
            sites,
        });
        before = Some(files);
    }
    // the table, the first row from nothing
    let mut md = String::new();
    let _ = writeln!(md, "# {name}: the ts ways after each commit\n");
    let _ = writeln!(
        md,
        "The first row builds from nothing; each after it parses only the blobs the commit \
         changed. Resolving is typed-unique's, every site or only those the commit could have \
         changed.\n"
    );
    let _ = writeln!(
        md,
        "| Commit | Rust files changed | Blobs parsed | Parse ms | Index ms | Resolver ms | Resolve all ms | Sites | Affected | Resolve affected ms | Update ms, all | Update ms, affected |"
    );
    let _ = writeln!(md, "|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|");
    for step in &steps {
        let base = step.parse_ms + step.index_ms + step.resolver_ms;
        let _ = writeln!(
            md,
            "| {} | {} | {} | {:.0} | {:.0} | {:.0} | {:.0} | {} | {} | {:.0} | {:.0} | {:.0} |",
            step.commit,
            step.changed,
            step.parsed,
            step.parse_ms,
            step.index_ms,
            step.resolver_ms,
            step.all_ms,
            step.sites,
            step.affected,
            step.affected_ms,
            base + step.all_ms,
            base + step.affected_ms
        );
    }
    let dir = out.join(name);
    std::fs::create_dir_all(&dir)?;
    std::fs::write(dir.join("update.md"), md)?;
    Ok(())
}
