//! Each way's precision and recall on the judged sample, weighted by the strata's sizes
//!
//! A site's truth is the repo's fn it calls, or none. A way's edge at a site is right when it is
//! the truth; precision is the share of a way's edges that are right, and recall the share of
//! sites that call a repo fn whose fn the way found. Each stratum's sites stand for all of its
//! sites, so both are weighted by the stratum's size over its draws. The 95% intervals are
//! Wilson's, over the weighted sample's effective size (Kish's), so a stratum with no miss still
//! gets an interval as wide as its draws allow.
//!
//! A *near* figure also counts an edge to a trait's own fn where the truth is an impl's method of
//! that trait, or the other way round, which reach can still follow.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::Path;

use serde::Deserialize;

use crate::edges::WAYS;
use crate::sample::{Drawn, Sample, edges_of, near};

/// The words a truth may be instead of a link
const NOT_A_FN: &[&str] = &["external", "local", "ctor", "none"];

/// One judged site
#[derive(Debug, Clone, Deserialize)]
pub struct Judged {
    /// The site's number in its sample
    pub n: usize,
    /// What it calls
    pub truth: String,
    /// Why
    pub why: String,
}

/// The judgments, as `judged.toml` keeps them
#[derive(Debug, Clone, Deserialize)]
struct JudgedFile {
    /// Every judged site
    site: Vec<Judged>,
}

/// One way's tallies at one site
#[derive(Debug, Clone, Copy, Default)]
struct Tally {
    /// Edges it made
    emitted: f64,
    /// Edges that were the truth
    right: f64,
    /// Edges that were the truth or its trait's fn
    near: f64,
    /// Whether the site calls a repo fn
    calls: f64,
    /// Whether the way found it
    found: f64,
    /// Whether the way found it or its trait's fn
    found_near: f64,
}

impl Tally {
    /// Adds another tally, weighted
    ///
    /// # Arguments
    ///
    /// * `other` - The tally
    /// * `weight` - Its weight
    fn add(&mut self, other: &Tally, weight: f64) {
        self.emitted += other.emitted * weight;
        self.right += other.right * weight;
        self.near += other.near * weight;
        self.calls += other.calls * weight;
        self.found += other.found * weight;
        self.found_near += other.found_near * weight;
    }
}

/// A way's tally at a drawn site against its truth
///
/// # Arguments
///
/// * `one` - The drawn site
/// * `way` - The way
/// * `truth` - The site's truth
/// * `sample` - The sample, for the candidates' traits
fn tally(one: &Drawn, way: &str, truth: &str, sample: &Sample) -> Tally {
    let edges = edges_of(one, way);
    let calls = !NOT_A_FN.contains(&truth);
    let right = edges.iter().filter(|edge| *edge == truth).count() as f64;
    let near_count = if calls {
        edges
            .iter()
            .filter(|edge| near(edge, truth, &sample.items))
            .count() as f64
    } else {
        0.0
    };
    Tally {
        emitted: edges.len() as f64,
        right,
        near: near_count,
        calls: f64::from(u8::from(calls)),
        found: f64::from(u8::from(calls && right > 0.0)),
        found_near: f64::from(u8::from(calls && near_count > 0.0)),
    }
}

/// Precision and recall from a weighted tally, strict and near
///
/// # Arguments
///
/// * `total` - The tally
fn rates(total: &Tally) -> [f64; 4] {
    let share = |part: f64, whole: f64| if whole > 0.0 { part / whole } else { f64::NAN };
    [
        share(total.right, total.emitted),
        share(total.found, total.calls),
        share(total.near, total.emitted),
        share(total.found_near, total.calls),
    ]
}

/// The weighted tally of a way over some strata's sites, with each rate's effective sample size
///
/// # Arguments
///
/// * `strata` - Each stratum's size and its sites' tallies
fn effective(strata: &BTreeMap<String, (usize, Vec<Tally>)>) -> [f64; 4] {
    // each rate's units: a site's edges for precision, a calling site for recall
    let mut sums = [(0.0f64, 0.0f64); 4];
    for (size, sites) in strata.values() {
        if sites.is_empty() {
            continue;
        }
        let weight = *size as f64 / sites.len() as f64;
        for site in sites {
            let units = [site.emitted, site.calls, site.emitted, site.calls];
            for (at, unit) in units.iter().enumerate() {
                let u = weight * unit;
                sums[at].0 += u;
                sums[at].1 += u * u;
            }
        }
    }
    sums.map(|(sum, squares)| if squares > 0.0 { sum * sum / squares } else { 0.0 })
}

/// A rate's 95% Wilson interval over an effective sample size
///
/// # Arguments
///
/// * `rate` - The rate
/// * `n` - The effective sample size
fn wilson(rate: f64, n: f64) -> (f64, f64) {
    if !rate.is_finite() || n <= 0.0 {
        return (f64::NAN, f64::NAN);
    }
    let z = 1.96f64;
    let denominator = 1.0 + z * z / n;
    let centre = (rate + z * z / (2.0 * n)) / denominator;
    let half = z * (rate * (1.0 - rate) / n + z * z / (4.0 * n * n)).sqrt() / denominator;
    ((centre - half).max(0.0), (centre + half).min(1.0))
}

/// The weighted tally of a way over some strata's sites
///
/// # Arguments
///
/// * `strata` - Each stratum's size and its sites' tallies
fn weighted(strata: &BTreeMap<String, (usize, Vec<Tally>)>) -> Tally {
    let mut total = Tally::default();
    for (size, sites) in strata.values() {
        if sites.is_empty() {
            continue;
        }
        let weight = *size as f64 / sites.len() as f64;
        for site in sites {
            total.add(site, weight);
        }
    }
    total
}

/// A rate and its interval as a cell
///
/// # Arguments
///
/// * `rate` - The rate
/// * `interval` - Its interval
fn cell(rate: f64, interval: (f64, f64)) -> String {
    if !rate.is_finite() {
        return "-".to_string();
    }
    format!(
        "{:.0}% ({:.0}-{:.0})",
        rate * 100.0,
        interval.0 * 100.0,
        interval.1 * 100.0
    )
}

/// Scores both repos' samples and writes `runs/score.md` and `runs/disagreements.md`
///
/// # Arguments
///
/// * `out` - The runs' directory
/// * `judged` - The judgments' file
pub fn run(out: &Path, judged: &Path) -> anyhow::Result<()> {
    let file: JudgedFile = toml::from_str(&std::fs::read_to_string(judged)?)?;
    let truths: BTreeMap<usize, Judged> = file
        .site
        .into_iter()
        .map(|one| (one.n, one))
        .collect();
    let mut md = String::new();
    let mut odd = String::new();
    let _ = writeln!(md, "# X10's scores\n");
    let _ = writeln!(
        md,
        "Precision is the share of a way's edges that are the site's truth, recall the share of \
         sites calling a repo fn whose fn the way found, each weighted by its stratum's size. \
         Intervals are 95% Wilson intervals over the weighted sample's effective size. *Near* also takes \
         a trait's own fn for an impl's method of it, or the reverse.\n"
    );
    let _ = writeln!(odd, "# Where a way and the truth disagree\n");
    for name in ["reef", "shoal"] {
        let sample: Sample =
            serde_json::from_slice(&std::fs::read(out.join(name).join("sample.json"))?)?;
        // how the judged sites split
        let mut kinds: BTreeMap<String, usize> = BTreeMap::new();
        for one in &sample.drawn {
            let truth = truths.get(&one.n).map(|j| j.truth.as_str()).unwrap_or("unjudged");
            let key = if NOT_A_FN.contains(&truth) || truth == "unjudged" {
                truth.to_string()
            } else {
                "a repo fn".to_string()
            };
            *kinds.entry(key).or_default() += 1;
        }
        let _ = writeln!(md, "## {name}\n");
        let split: Vec<String> = kinds.iter().map(|(k, v)| format!("{v} {k}")).collect();
        let _ = writeln!(md, "{} sites judged: {}.\n", sample.drawn.len(), split.join(", "));
        // each way, over every kind, then each kind alone
        for kind in ["all", "path", "method", "macro"] {
            let _ = writeln!(md, "### {} sites\n", kind);
            let _ = writeln!(
                md,
                "| Way | Precision | Recall | Near precision | Near recall |"
            );
            let _ = writeln!(md, "|---|---:|---:|---:|---:|");
            for way in WAYS {
                let mut strata: BTreeMap<String, (usize, Vec<Tally>)> = BTreeMap::new();
                for (key, size) in &sample.sizes {
                    if kind == "all" || key.starts_with(&format!("{kind}-")) {
                        strata.insert(key.clone(), (*size, Vec::new()));
                    }
                }
                for one in &sample.drawn {
                    let Some(judged) = truths.get(&one.n) else {
                        continue;
                    };
                    if let Some((_, sites)) = strata.get_mut(&one.stratum) {
                        sites.push(tally(one, way, &judged.truth, &sample));
                    }
                }
                let found = rates(&weighted(&strata));
                let sizes = effective(&strata);
                let spans: Vec<(f64, f64)> =
                    (0..4).map(|at| wilson(found[at], sizes[at])).collect();
                let _ = writeln!(
                    md,
                    "| {way} | {} | {} | {} | {} |",
                    cell(found[0], spans[0]),
                    cell(found[1], spans[1]),
                    cell(found[2], spans[2]),
                    cell(found[3], spans[3])
                );
            }
            let _ = writeln!(md);
        }
        // every site where scip or the typed and rustdoc ways missed the truth
        let _ = writeln!(odd, "## {name}\n");
        let _ = writeln!(odd, "| Site | Stratum | Truth | scip | typed-unique | rustdoc-unique |");
        let _ = writeln!(odd, "|---|---|---|---|---|---|");
        for one in &sample.drawn {
            let Some(judged) = truths.get(&one.n) else {
                continue;
            };
            let said = |way: &str| -> String {
                match one.site.said.get(way) {
                    Some(crate::edges::Said::Edges(found)) => found.join(", "),
                    Some(other) => format!("{other:?}").to_lowercase(),
                    None => "-".to_string(),
                }
            };
            let calls = !NOT_A_FN.contains(&judged.truth.as_str());
            let wrong = |way: &str| -> bool {
                let edges = edges_of(one, way);
                if calls {
                    !(edges.len() == 1 && edges[0] == judged.truth)
                } else {
                    !edges.is_empty()
                }
            };
            if wrong("scip") || wrong("typed-unique") || wrong("rustdoc-unique") {
                let _ = writeln!(
                    odd,
                    "| {} `{}` | {} | {} | {} | {} | {} |",
                    one.n,
                    one.site.key(),
                    one.stratum,
                    judged.truth,
                    said("scip"),
                    said("typed-unique"),
                    said("rustdoc-unique")
                );
            }
        }
        let _ = writeln!(odd);
    }
    std::fs::write(out.join("score.md"), md)?;
    std::fs::write(out.join("disagreements.md"), odd)?;
    Ok(())
}
