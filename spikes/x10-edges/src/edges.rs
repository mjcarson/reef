//! Every call site of a repo at HEAD with each way's outcome, written to `runs/<name>/edges.json`,
//! and the counts per kind and way to `runs/<name>/sites.md`

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::time::Instant;

use serde::{Deserialize, Serialize};
use x9_ties::git::Repo;

use crate::facts::SiteKind;
use crate::index::{Cache, Index, tree_files};
use crate::resolve::{Mode, Outcome, Resolver};
use crate::rustdoc::Rustdoc;
use crate::scip::Scip;

/// The ways, in the order the reports print them
pub const WAYS: &[&str] = &[
    "names-unique",
    "names-all",
    "typed-unique",
    "typed-all",
    "rustdoc-unique",
    "rustdoc-all",
    "scip",
];

/// One way's outcome at a site, with its edges by their items' links
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Said {
    /// Edges to these fns
    Edges(Vec<String>),
    /// A tuple struct or variant built
    Ctor,
    /// Something outside the repo
    External,
    /// A closure or fn value
    Local,
    /// Nothing found
    None,
}

impl Said {
    /// The outcome as its links say it
    ///
    /// # Arguments
    ///
    /// * `index` - The repo's code
    /// * `outcome` - The outcome
    pub fn of(index: &Index, outcome: Outcome) -> Said {
        match outcome {
            Outcome::Edges(found) => Said::Edges(
                found
                    .into_iter()
                    .map(|id| index.items[id].link.clone())
                    .collect(),
            ),
            Outcome::Ctor => Said::Ctor,
            Outcome::External => Said::External,
            Outcome::Local => Said::Local,
            Outcome::None => Said::None,
        }
    }

    /// The edges it makes
    pub fn edges(&self) -> &[String] {
        match self {
            Said::Edges(found) => found,
            _ => &[],
        }
    }
}

/// One call site, with what each way says of it
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Site {
    /// Its file's path from the repo's root
    pub file: String,
    /// The 0-based line of its callee's name
    pub line: u32,
    /// The byte column of its callee's name
    pub col: u32,
    /// What kind of call it is
    pub kind: SiteKind,
    /// The path as written
    pub path: Vec<String>,
    /// Its caller's link
    pub caller: String,
    /// Each way's outcome, by the way's name
    pub said: BTreeMap<String, Said>,
}

impl Site {
    /// The site's key, `file:line:col` with the line 1-based as an editor shows it
    pub fn key(&self) -> String {
        format!("{}:{}:{}", self.file, self.line + 1, self.col + 1)
    }
}

/// Everything `edges` writes
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Edges {
    /// The repo's name
    pub name: String,
    /// The commit read
    pub commit: String,
    /// Every site
    pub sites: Vec<Site>,
}

/// The inputs `edges` reads beside the repo
pub struct Inputs {
    /// The SCIP indexes, each with its project's root from the repo's root
    pub scip: Vec<(PathBuf, String)>,
    /// The directories of rustdoc's JSON, each with its workspace's root from the repo's root
    pub rustdoc: Vec<(PathBuf, String)>,
    /// The directories to keep, or none for every file
    pub prefixes: Vec<String>,
    /// The method names std defines
    pub std_methods: std::collections::HashSet<String>,
}

/// Builds every site's outcomes and writes them
///
/// # Arguments
///
/// * `repo` - The repo
/// * `name` - Its name in the runs
/// * `inputs` - The tools' outputs and the files to keep
/// * `out` - The runs' directory
pub fn run(repo: &mut Repo, name: &str, inputs: &Inputs, out: &Path) -> anyhow::Result<()> {
    let root = repo.root.clone();
    let commit = x9_ties::git::git(&root, &["rev-parse", "HEAD"])?.trim().to_string();
    let files = tree_files(&root, "HEAD", &inputs.prefixes)?;
    // the parse, timed from nothing
    let started = Instant::now();
    let mut cache = Cache::default();
    let (index, timing) = Index::build(&root, &files, &mut cache, &mut |blob| repo.text(blob))?;
    let resolver = Resolver::new(&index, inputs.std_methods.clone());
    let built = started.elapsed().as_secs_f64() * 1e3;
    // the indexes the tools wrote, timed as reading them is part of their cost
    let started = Instant::now();
    let mut scip = Scip::default();
    for (file, prefix) in &inputs.scip {
        scip.load(file, prefix)?;
    }
    let scip_load = started.elapsed().as_secs_f64() * 1e3;
    let started = Instant::now();
    let mut rustdoc = Rustdoc::default();
    for (dir, prefix) in &inputs.rustdoc {
        rustdoc.load(dir, prefix, &root)?;
    }
    let rustdoc_ready = rustdoc.link(&index);
    let rustdoc_load = started.elapsed().as_secs_f64() * 1e3;
    // each site, as each way sees it
    let mut sites = Vec::new();
    let mut ts_ms = [0.0f64; 4];
    let mut rd_ms = 0.0f64;
    for (file_id, file) in index.files.iter().enumerate() {
        for raw in &file.facts.sites {
            let mut said = BTreeMap::new();
            for (at, (way, typed, mode)) in [
                ("names-unique", false, Mode::Unique),
                ("names-all", false, Mode::All),
                ("typed-unique", true, Mode::Unique),
                ("typed-all", true, Mode::All),
            ]
            .into_iter()
            .enumerate()
            {
                let started = Instant::now();
                let outcome = resolver.site(file_id, raw, typed, mode);
                ts_ms[at] += started.elapsed().as_secs_f64() * 1e3;
                said.insert(way.to_string(), Said::of(&index, outcome));
            }
            if rustdoc_ready {
                for (way, mode) in [("rustdoc-unique", Mode::Unique), ("rustdoc-all", Mode::All)] {
                    let started = Instant::now();
                    let outcome = rustdoc.site(&resolver, file_id, raw, mode);
                    rd_ms += started.elapsed().as_secs_f64() * 1e3;
                    said.insert(way.to_string(), Said::of(&index, outcome));
                }
            }
            if !inputs.scip.is_empty() {
                let outcome = scip.site(&index, &file.path, raw.line, raw.col);
                said.insert("scip".to_string(), Said::of(&index, outcome));
            }
            let caller = index.item_of(file_id, raw.caller);
            sites.push(Site {
                file: file.path.clone(),
                line: raw.line,
                col: raw.col,
                kind: raw.kind,
                path: raw.path.clone(),
                caller: index.items[caller].link.clone(),
                said,
            });
        }
    }
    // the counts
    let dir = out.join(name);
    std::fs::create_dir_all(&dir)?;
    let mut report = report(name, &commit, &index, &sites, &scip, &rustdoc, built, &timing, ts_ms, rd_ms);
    report.push_str(&format!(
        "Reading the tools' output: SCIP's indexes {scip_load:.0} ms, rustdoc's JSON with its items tied to the index's {rustdoc_load:.0} ms.\n"
    ));
    std::fs::write(dir.join("sites.md"), report)?;
    let edges = Edges {
        name: name.to_string(),
        commit,
        sites,
    };
    std::fs::write(dir.join("edges.json"), serde_json::to_vec(&edges)?)?;
    Ok(())
}

/// The counts per kind and way, as markdown
#[allow(clippy::too_many_arguments)]
fn report(
    name: &str,
    commit: &str,
    index: &Index,
    sites: &[Site],
    scip: &Scip,
    rustdoc: &Rustdoc,
    built: f64,
    timing: &crate::index::Timing,
    ts_ms: [f64; 4],
    rd_ms: f64,
) -> String {
    let mut md = String::new();
    let _ = writeln!(md, "# {name}'s call sites at {}\n", &commit[..commit.len().min(10)]);
    let errors = index.files.iter().filter(|file| file.facts.has_error).count();
    let outside: usize = index.files.iter().map(|file| file.facts.outside).sum();
    let lines: usize = index
        .files
        .iter()
        .map(|file| file.facts.items.first().map(|_| 0).unwrap_or(0))
        .sum();
    let _ = lines;
    let _ = writeln!(
        md,
        "{} files ({} with a parse error), {} items, {} sites, {} more outside any fn.\n",
        index.files.len(),
        errors,
        index.items.len(),
        sites.len(),
        outside
    );
    let _ = writeln!(
        md,
        "The parse from nothing: {:.0} ms parsing, {:.0} ms naming, {:.0} ms with the resolver's maps.\n",
        timing.parse_ms, timing.build_ms, built
    );
    let _ = writeln!(
        md,
        "Resolving every site: names-unique {:.0} ms, names-all {:.0} ms, typed-unique {:.0} ms, typed-all {:.0} ms, rustdoc both modes {:.0} ms.\n",
        ts_ms[0], ts_ms[1], ts_ms[2], ts_ms[3], rd_ms
    );
    let _ = writeln!(
        md,
        "SCIP: {} documents ({} not in UTF-8 columns). rustdoc: {}.\n",
        scip.documents,
        scip.not_utf8,
        rustdoc.summary()
    );
    // per kind, per way: sites with an edge, edges, and each other outcome
    for kind in [SiteKind::Path, SiteKind::Method, SiteKind::Macro] {
        let of_kind: Vec<&Site> = sites.iter().filter(|site| site.kind == kind).collect();
        let _ = writeln!(md, "## {} sites: {}\n", kind.name(), of_kind.len());
        let _ = writeln!(
            md,
            "| Way | Sites with an edge | Edges | Ctor | External | Local | None |"
        );
        let _ = writeln!(md, "|---|---:|---:|---:|---:|---:|---:|");
        for way in WAYS {
            let mut counts = [0usize; 6];
            for site in &of_kind {
                match site.said.get(*way) {
                    Some(Said::Edges(found)) => {
                        counts[0] += 1;
                        counts[1] += found.len();
                    }
                    Some(Said::Ctor) => counts[2] += 1,
                    Some(Said::External) => counts[3] += 1,
                    Some(Said::Local) => counts[4] += 1,
                    Some(Said::None) => counts[5] += 1,
                    None => {}
                }
            }
            let _ = writeln!(
                md,
                "| {way} | {} | {} | {} | {} | {} | {} |",
                counts[0], counts[1], counts[2], counts[3], counts[4], counts[5]
            );
        }
        let _ = writeln!(md);
        // how far each way agrees with scip, a check on the resolvers and no truth
        if of_kind.iter().any(|site| site.said.contains_key("scip")) {
            let _ = writeln!(
                md,
                "| Way | Of scip's edges, found | Of its edges, scip's | Of its edges, where scip found none |"
            );
            let _ = writeln!(md, "|---|---:|---:|---:|");
            for way in WAYS.iter().filter(|way| **way != "scip") {
                let (mut scip_edges, mut found, mut edges, mut agreed, mut lone) = (0, 0, 0, 0, 0);
                for site in &of_kind {
                    let scip = site.said.get("scip").map(Said::edges).unwrap_or_default();
                    let mine = site.said.get(*way).map(Said::edges).unwrap_or_default();
                    scip_edges += scip.len();
                    found += scip.iter().filter(|edge| mine.contains(edge)).count();
                    edges += mine.len();
                    agreed += mine.iter().filter(|edge| scip.contains(edge)).count();
                    if scip.is_empty() {
                        lone += mine.len();
                    }
                }
                let share = |part: usize, whole: usize| {
                    if whole == 0 {
                        "-".to_string()
                    } else {
                        format!("{:.0}%", 100.0 * part as f64 / whole as f64)
                    }
                };
                let _ = writeln!(
                    md,
                    "| {way} | {} | {} | {} |",
                    share(found, scip_edges),
                    share(agreed, edges),
                    share(lone, edges)
                );
            }
            let _ = writeln!(md);
        }
    }
    md
}
