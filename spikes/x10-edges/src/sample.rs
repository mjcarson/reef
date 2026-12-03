//! A seeded, stratified sample of a repo's call sites to judge by hand, written blind
//!
//! Sites fall in strata by their kind and by who claims an edge there:
//!
//! - **a**: scip makes an edge to one of the repo's fns
//! - **n**: scip has no occurrence at the site, so it can't say
//! - **b**: scip says the callee is outside the repo, a local or a ctor, but another way makes an
//!   edge
//! - **c**: no way makes one
//!
//! `runs/<name>/sample.json` keeps each drawn site with every way's outcome and the strata's
//! sizes, and `runs/<name>/sample.md` shows each site for judging: its lines, its caller and every
//! fn of the repo with its callee's name, never which way said what.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::edges::{Edges, Said, Site};
use crate::facts::SiteKind;

/// How many sites each stratum draws, by kind and claim
const DRAWS: &[(SiteKind, char, usize)] = &[
    (SiteKind::Path, 'a', 16),
    (SiteKind::Method, 'a', 16),
    (SiteKind::Macro, 'a', 10),
    (SiteKind::Path, 'n', 4),
    (SiteKind::Method, 'n', 4),
    (SiteKind::Macro, 'n', 4),
    (SiteKind::Path, 'b', 8),
    (SiteKind::Method, 'b', 8),
    (SiteKind::Macro, 'b', 6),
    (SiteKind::Path, 'c', 3),
    (SiteKind::Method, 'c', 3),
    (SiteKind::Macro, 'c', 3),
];

/// A fn the judge may pick, with its first line
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Candidate {
    /// Its link
    pub link: String,
    /// Whether it is a trait's own fn
    pub in_trait: bool,
    /// The trait or type that owns it
    pub owner: Option<String>,
    /// The trait its impl implements, by its last name
    pub via: Option<String>,
}

/// One drawn site
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Drawn {
    /// Its number in the sample, from 1 across both repos' files
    pub n: usize,
    /// Its stratum, such as `method-a`
    pub stratum: String,
    /// The site, with every way's outcome
    pub site: Site,
}

/// What `sample` writes
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Sample {
    /// The repo's name
    pub name: String,
    /// Each stratum's size
    pub sizes: BTreeMap<String, usize>,
    /// The drawn sites
    pub drawn: Vec<Drawn>,
    /// Every fn a drawn site's callee's name or a way's edge names, by link
    pub items: BTreeMap<String, Candidate>,
}

/// A small seeded generator, splitmix64
pub struct Rng(pub u64);

impl Rng {
    /// The next number
    pub fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    /// A number below a bound
    ///
    /// # Arguments
    ///
    /// * `bound` - The bound
    pub fn below(&mut self, bound: usize) -> usize {
        (self.next() % bound as u64) as usize
    }
}

/// A site's stratum
///
/// # Arguments
///
/// * `site` - The site
pub fn stratum(site: &Site) -> String {
    let scip = site.said.get("scip");
    let any = site.said.values().any(|said| !said.edges().is_empty());
    let claim = match (scip, any) {
        (Some(Said::Edges(_)), _) => 'a',
        (Some(Said::None), _) => 'n',
        (_, true) => 'b',
        (_, false) => 'c',
    };
    format!("{}-{claim}", site.kind.name())
}

/// Draws the sample and writes it
///
/// # Arguments
///
/// * `root` - The repo's root, for the sites' lines
/// * `name` - The repo's name in the runs
/// * `out` - The runs' directory
/// * `seed` - The generator's seed
/// * `first` - The number the first drawn site takes
pub fn run(root: &Path, name: &str, out: &Path, seed: u64, first: usize) -> anyhow::Result<()> {
    let dir = out.join(name);
    let edges: Edges = serde_json::from_slice(&std::fs::read(dir.join("edges.json"))?)?;
    // the sites by stratum
    let mut strata: BTreeMap<String, Vec<&Site>> = BTreeMap::new();
    for site in &edges.sites {
        strata.entry(stratum(site)).or_default().push(site);
    }
    let sizes: BTreeMap<String, usize> = strata
        .iter()
        .map(|(key, sites)| (key.clone(), sites.len()))
        .collect();
    // each stratum's draws, without repeats
    let mut rng = Rng(seed);
    let mut drawn = Vec::new();
    for (kind, claim, count) in DRAWS {
        let key = format!("{}-{claim}", kind.name());
        let Some(sites) = strata.get(&key) else {
            continue;
        };
        let mut left: Vec<&Site> = sites.clone();
        for _ in 0..(*count).min(left.len()) {
            let at = rng.below(left.len());
            let site = left.swap_remove(at);
            drawn.push(Drawn {
                n: first + drawn.len(),
                stratum: key.clone(),
                site: site.clone(),
            });
        }
    }
    // the fns of each drawn callee's name, and every edge a way made
    let by_name = names(root, &edges)?;
    let mut items = BTreeMap::new();
    for one in &drawn {
        let callee = one.site.path.last().cloned().unwrap_or_default();
        for candidate in by_name.get(&callee).into_iter().flatten() {
            items.insert(candidate.link.clone(), candidate.clone());
        }
        for said in one.site.said.values() {
            for edge in said.edges() {
                if !items.contains_key(edge)
                    && let Some(candidate) = by_name
                        .values()
                        .flatten()
                        .find(|candidate| &candidate.link == edge)
                {
                    items.insert(edge.clone(), candidate.clone());
                }
            }
        }
    }
    let sample = Sample {
        name: name.to_string(),
        sizes,
        drawn,
        items,
    };
    std::fs::write(dir.join("sample.json"), serde_json::to_vec_pretty(&sample)?)?;
    std::fs::write(dir.join("sample.md"), blind(root, &sample, &by_name)?)?;
    Ok(())
}

/// Every fn of the repo by its name, with what a judge needs of it
///
/// # Arguments
///
/// * `root` - The repo's root
/// * `edges` - The sites, for the commit they were read at
fn names(root: &Path, edges: &Edges) -> anyhow::Result<BTreeMap<String, Vec<Candidate>>> {
    // the index again, at the commit the sites were read at
    let mut repo = x9_ties::git::Repo::open(root)?;
    let files = crate::index::tree_files(root, &edges.commit, &prefixes(edges))?;
    let mut cache = crate::index::Cache::default();
    let (index, _) =
        crate::index::Index::build(root, &files, &mut cache, &mut |blob| repo.text(blob))?;
    let mut by_name: BTreeMap<String, Vec<Candidate>> = BTreeMap::new();
    for (id, item) in index.items.iter().enumerate() {
        let raw = index.raw(id);
        if raw.kind != crate::facts::ItemKind::Fn {
            continue;
        }
        by_name.entry(raw.name.clone()).or_default().push(Candidate {
            link: item.link.clone(),
            in_trait: raw.in_trait,
            owner: raw.owner.clone(),
            via: raw.via.as_ref().and_then(|via| via.last().cloned()),
        });
    }
    Ok(by_name)
}

/// The directories the sites' files were kept from
///
/// # Arguments
///
/// * `edges` - The sites
fn prefixes(edges: &Edges) -> Vec<String> {
    match edges.name.as_str() {
        "reef" => vec!["crates/".into(), "central/".into(), "xtask/".into()],
        _ => Vec::new(),
    }
}

/// The sample as markdown, each site with its lines and its callee's namesakes, blind to the ways
///
/// # Arguments
///
/// * `root` - The repo's root
/// * `sample` - The sample
/// * `by_name` - Every fn by its name
fn blind(
    root: &Path,
    sample: &Sample,
    by_name: &BTreeMap<String, Vec<Candidate>>,
) -> anyhow::Result<String> {
    let mut md = String::new();
    let _ = writeln!(md, "# {}'s sample, blind\n", sample.name);
    let _ = writeln!(
        md,
        "Each site's truth is one of: the link of the repo's fn it calls (an impl's method where the \
         receiver's type is known, the trait's own fn where it is generic or `dyn`), `external`, \
         `local` (a closure or fn value), `ctor` (a tuple struct or variant built) or `none` (not a \
         call).\n"
    );
    // the drawn sites in number order, which is no stratum's order once judged
    let mut order: Vec<&Drawn> = sample.drawn.iter().collect();
    let mut rng = Rng(order.len() as u64);
    for at in (1..order.len()).rev() {
        let other = rng.below(at + 1);
        order.swap(at, other);
    }
    for one in order {
        let site = &one.site;
        let text = std::fs::read_to_string(root.join(&site.file)).unwrap_or_default();
        let lines: Vec<&str> = text.lines().collect();
        let line = site.line as usize;
        let _ = writeln!(
            md,
            "## {}. `{}` ({}), {}\n",
            one.n,
            site.path.join("::"),
            site.kind.name(),
            site.key()
        );
        let _ = writeln!(md, "Caller: `{}`\n", site.caller);
        let _ = writeln!(md, "```rust");
        for at in line.saturating_sub(5)..(line + 3).min(lines.len()) {
            let mark = if at == line { ">" } else { " " };
            let _ = writeln!(md, "{mark}{:>6} {}", at + 1, lines[at]);
        }
        let _ = writeln!(md, "```\n");
        let callee = site.path.last().cloned().unwrap_or_default();
        let candidates = by_name.get(&callee).map(Vec::as_slice).unwrap_or_default();
        if candidates.is_empty() {
            let _ = writeln!(md, "No fn of the repo is named `{callee}`.\n");
        } else {
            let _ = writeln!(md, "The repo's fns named `{callee}` ({}):\n", candidates.len());
            for candidate in candidates.iter().take(25) {
                let _ = writeln!(md, "- `{}`", candidate.link);
            }
            if candidates.len() > 25 {
                let _ = writeln!(md, "- and {} more", candidates.len() - 25);
            }
            let _ = writeln!(md);
        }
    }
    Ok(md)
}

/// Whether a way's edge is right for a truth, strictly or at the trait's level
///
/// # Arguments
///
/// * `edge` - The edge's link
/// * `truth` - The truth's link
/// * `items` - The candidates, for their traits
pub fn near(edge: &str, truth: &str, items: &BTreeMap<String, Candidate>) -> bool {
    if edge == truth {
        return true;
    }
    // a trait's own fn for an impl's method of it, or the other way round
    let (Some(edge), Some(truth)) = (items.get(edge), items.get(truth)) else {
        return false;
    };
    let name = |link: &str| link.rsplit("::").next().unwrap_or_default().to_string();
    if name(&edge.link) != name(&truth.link) {
        return false;
    }
    match (edge.in_trait, truth.in_trait) {
        (true, false) => truth.via.is_some() && truth.via == edge.owner,
        (false, true) => edge.via.is_some() && edge.via == truth.owner,
        _ => false,
    }
}

/// The edges a way made at a drawn site
///
/// # Arguments
///
/// * `one` - The drawn site
/// * `way` - The way
pub fn edges_of<'a>(one: &'a Drawn, way: &str) -> &'a [String] {
    one.site.said.get(way).map(Said::edges).unwrap_or_default()
}
