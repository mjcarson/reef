//! C192's edges scored on X10's sample checked by hand (`spikes/x10-edges/judged.toml`)
//!
//! X10 drew 85 call sites a repo from strata, of this repo at 163dcb3 and of shoal at dbfb82e,
//! and judged each by reading the code. This resolves each clone's tree as an ingest does,
//! finds each judged site by its file, line and column, and weighs each stratum's sites by its
//! size over its draws, as `x10-edges score` does. A truth matches an edge by its file and its
//! plain name, `#n` left off, since X10 and an ingest tell repeated names apart alike but
//! number them from different places.
//!
//! It needs the clones `spikes/x10-edges/tools.sh` makes in `spikes/x10-edges/work/`, so it is
//! opt-in: `reef test -p reef --test x10_sample -- --ignored`.

use reef::git::Checkout;
use reef::outline::EdgeInputs;
use reef::outline::rust::edges::{Site, sites};
use reef_api::code::plain;
use serde::Deserialize;
use std::collections::{BTreeMap, HashMap};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

/// The words a truth may be instead of a link
const NOT_A_FN: &[&str] = &["external", "local", "ctor", "none"];

/// One judged site
#[derive(Debug, Clone, Deserialize)]
struct Judged {
    /// The site's number in its sample
    n: usize,
    /// What it calls
    truth: String,
}

/// The judgments, as `judged.toml` keeps them
#[derive(Debug, Clone, Deserialize)]
struct JudgedFile {
    /// Every judged site
    site: Vec<Judged>,
}

/// A drawn site's place, as `sample.json` keeps it
#[derive(Debug, Clone, Deserialize)]
struct Place {
    /// Its file
    file: String,
    /// Its 0-based line
    line: u32,
    /// Its byte column
    col: u32,
}

/// One drawn site
#[derive(Debug, Clone, Deserialize)]
struct Drawn {
    /// Its number
    n: usize,
    /// Its stratum
    stratum: String,
    /// Where it is
    site: Place,
}

/// A repo's sample, as `sample.json` keeps it
#[derive(Debug, Clone, Deserialize)]
struct Sample {
    /// Each stratum's size
    sizes: BTreeMap<String, usize>,
    /// The drawn sites
    drawn: Vec<Drawn>,
}

/// One way's weighted tallies
#[derive(Debug, Clone, Copy, Default)]
struct Tally {
    /// Edges made
    emitted: f64,
    /// Edges that were the truth
    right: f64,
    /// Sites that call a repo fn
    calls: f64,
    /// Sites whose fn was found
    found: f64,
}

impl Tally {
    /// Precision: the share of edges that were the truth
    fn precision(&self) -> f64 {
        self.right / self.emitted
    }

    /// Recall: the share of sites calling a repo fn whose fn was found
    fn recall(&self) -> f64 {
        self.found / self.calls
    }
}

/// A name as compared: its plain form, `#n` left off
///
/// # Arguments
///
/// * `name` - An item's name in its file
fn compared(name: &str) -> String {
    let plain = plain(name);
    match plain.rsplit_once('#') {
        Some((head, tail)) if tail.chars().all(|c| c.is_ascii_digit()) => head.to_string(),
        _ => plain,
    }
}

/// A truth's link split into its file and its compared name
///
/// # Arguments
///
/// * `truth` - The link, such as `crates/reef/src/client.rs::Client::edit_queue`
fn split(truth: &str) -> (String, String) {
    match truth.find(".rs::") {
        Some(at) => (truth[..at + 3].to_string(), compared(&truth[at + 5..])),
        None => (truth.to_string(), String::new()),
    }
}

/// Every call site of a clone's HEAD, resolved as an ingest resolves it, by its place
///
/// # Arguments
///
/// * `root` - The clone's root
fn resolve(root: &Path) -> HashMap<(String, u32, u32), Site> {
    let checkout = Checkout::open(root).expect("the clone opens");
    let head = checkout.head().unwrap().expect("the clone has a commit");
    let tree: BTreeMap<String, String> = checkout.files_at(&head).unwrap().into_iter().collect();
    let files = reef::code::code_files(&checkout, &tree);
    let parents = checkout.parents(&head).unwrap();
    let mut read = |blob: &str| checkout.blob(blob).ok();
    let found = sites(EdgeInputs {
        commit: &head,
        parents: &parents,
        files: &files,
        tree: &tree,
        read: &mut read,
    });
    found
        .into_iter()
        .map(|site| ((site.path.clone(), site.line, site.col), site))
        .collect()
}

/// Scores one repo's judged sites, the call edges alone and with the maybe edges, and says
/// each site an edge got wrong or missed
///
/// # Arguments
///
/// * `spike` - The spike's directory
/// * `name` - The repo's name in the runs and in `work/`
/// * `judged` - Every judgment, by its site's number
/// * `report` - Where the misses are written
fn score(
    spike: &Path,
    name: &str,
    judged: &HashMap<usize, String>,
    report: &mut String,
) -> (Tally, Tally) {
    let sample: Sample = serde_json::from_str(
        &std::fs::read_to_string(spike.join("runs").join(name).join("sample.json")).unwrap(),
    )
    .unwrap();
    let resolved = resolve(&spike.join("work").join(name));
    // each stratum's draws, so each site stands for its stratum's share
    let mut draws: HashMap<&str, usize> = HashMap::new();
    for one in &sample.drawn {
        *draws.entry(one.stratum.as_str()).or_default() += 1;
    }
    let (mut calls, mut maybe) = (Tally::default(), Tally::default());
    for one in &sample.drawn {
        let Some(truth) = judged.get(&one.n) else {
            continue;
        };
        let weight = sample.sizes[&one.stratum] as f64 / draws[one.stratum.as_str()] as f64;
        let key = (one.site.file.clone(), one.site.line, one.site.col);
        let targets: Vec<(String, String)> = resolved
            .get(&key)
            .map(|site| {
                site.targets
                    .iter()
                    .map(|(path, name)| (path.clone(), compared(name)))
                    .collect()
            })
            .unwrap_or_default();
        let is_call = !NOT_A_FN.contains(&truth.as_str());
        let truth_key = split(truth);
        // the call edge alone, then every edge left
        let one_fn: Vec<(String, String)> = if targets.len() == 1 {
            targets.clone()
        } else {
            Vec::new()
        };
        for (edges, tally) in [(&one_fn, &mut calls), (&targets, &mut maybe)] {
            let right = edges.iter().filter(|edge| **edge == truth_key).count() as f64;
            tally.emitted += weight * edges.len() as f64;
            tally.right += weight * right;
            if is_call {
                tally.calls += weight;
                if right > 0.0 {
                    tally.found += weight;
                }
            }
        }
        // a wrong edge or a missed call is worth reading
        let wrong = !one_fn.is_empty() && one_fn[0] != truth_key;
        let missed = is_call && !targets.contains(&truth_key);
        if wrong || missed || (!resolved.contains_key(&key)) {
            let _ = writeln!(
                report,
                "- {name} #{} {}:{}:{} ({}): truth `{truth}`, edges {:?}{}",
                one.n,
                one.site.file,
                one.site.line + 1,
                one.site.col + 1,
                one.stratum,
                targets,
                if resolved.contains_key(&key) {
                    ""
                } else {
                    ", no site found there"
                }
            );
        }
    }
    (calls, maybe)
}

/// The edges meet X10's targets on its sample checked by hand: call edges at least 95%
/// precise on both repos, finding at least 90% of this repo's calls and 80% of shoal's, and with
/// the maybe edges at least 95% of each
#[test]
#[ignore = "needs X10's clones in spikes/x10-edges/work"]
fn the_edges_meet_x10s_targets() {
    let spike: PathBuf = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../spikes/x10-edges");
    let judged: JudgedFile =
        toml::from_str(&std::fs::read_to_string(spike.join("judged.toml")).unwrap()).unwrap();
    let judged: HashMap<usize, String> = judged
        .site
        .into_iter()
        .map(|one| (one.n, one.truth))
        .collect();
    let mut misses = String::new();
    let mut table = String::from(
        "| Repo | Call edges: precision | Recall | With maybe edges: precision | Recall |\n\
         |---|---:|---:|---:|---:|\n",
    );
    let mut scored = Vec::new();
    for (name, recall_target) in [("reef", 0.90), ("shoal", 0.80)] {
        let (calls, maybe) = score(&spike, name, &judged, &mut misses);
        let _ = writeln!(
            table,
            "| {name} | {:.0}% | {:.0}% | {:.0}% | {:.0}% |",
            calls.precision() * 100.0,
            calls.recall() * 100.0,
            maybe.precision() * 100.0,
            maybe.recall() * 100.0
        );
        scored.push((name, recall_target, calls, maybe));
    }
    // the figures and each miss, beside X10's own scores
    let text = format!(
        "# C192's edges on X10's sample\n\n\
         `crates/reef/tests/x10_sample.rs` resolves each clone's HEAD as an ingest does and \
         weighs each judged site by its stratum's size over its draws, as `x10-edges score` \
         does. A call edge is a site left with one fn; with the maybe edges, every fn left.\n\n\
         {table}\n## Sites an edge got wrong or missed\n\n{misses}"
    );
    std::fs::write(spike.join("runs").join("c192.md"), &text).unwrap();
    println!("{text}");
    for (name, recall_target, calls, maybe) in scored {
        assert!(calls.precision() >= 0.95, "{name}'s call edges: {text}");
        assert!(
            calls.recall() >= recall_target,
            "{name}'s call edges: {text}"
        );
        assert!(maybe.recall() >= 0.95, "{name}'s maybe edges: {text}");
    }
}
