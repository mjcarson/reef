//! C210's steps scored on X12's sample checked by hand (`spikes/x12-values/judged.toml`)
//!
//! X12 drew 96 units a repo by stratum, of this repo at 2587252 and of shoal at dbfb82e2, and
//! judged where each value goes by reading the code. This reads each commit as an ingest does,
//! each blob's items and values and the commit's edges, indexes it as the service does, and
//! asks the service's chains what each unit's value does at its call's slot:
//!
//! - **Into units.** A unit's claims are the steps the value's binding takes at the unit's call
//!   and slot. *Call* steps are those a value's graph draws solid, a call resolved to one fn and
//!   no receiver's; *maybe* steps count every step, a receiver's and each fn of a call several
//!   may answer. Steps are scored at the unit's own call, never through a trait's fn on to its
//!   impls', as X12 scored them.
//! - **Returns units.** Whether the fn gives the param back, against whether what it returns
//!   holds the param's value.
//!
//! Each stratum's units are weighed by its size over its draws, and each rate's interval is a
//! 95% Wilson interval over the weighted sample's effective size, as X12's `score` does.
//!
//! **The forms followed.** X12 left closures and structs built out for their faults, which C210
//! fixes, and follows them once their call steps are at least 90% precise on each repo claiming
//! any: so each stratum is scored first as though every form but a computed one were followed,
//! and [`FOLLOWED`] must hold closures and structs exactly where that rule says.
//!
//! It needs this repo's history and shoal's clone beside it (or at `REEF_X12_SHOAL`), so it is
//! opt-in: from `central/`, `reef test -p reef-service --release --test x12_sample -- --ignored`.
//! It writes `spikes/x12-values/runs/c210.md`.

use reef::code::{code_files, read_blob};
use reef::git::Checkout;
use reef::outline::{self, EdgeInputs, Grammar};
use reef_api::code::{CodeBlob, CodeEdge};
use reef_api::values::Form;
use reef_service::code_graph::values::FOLLOWED;
use reef_service::code_graph::{Binding, Index, Slot, Step};
use serde::Deserialize;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

/// The least precision a stratum's call steps must have on each repo claiming any to be
/// followed, as X12's rule fixed it
const FOLLOW_AT_LEAST: f64 = 0.90;

/// Every form a value is still itself in, as X12 read them, before the rule picks those followed
const CANDIDATES: &[Form] = &[
    Form::Plain,
    Form::Ref,
    Form::Clone,
    Form::Field,
    Form::Struct,
    Form::Closure,
];

/// The strata whose form the rule decides, with the form each holds the value in
const DECIDED: &[(&str, Form)] = &[("closure", Form::Closure), ("struct", Form::Struct)];

/// The into strata, in X12's order
const INTO: &[&str] = &[
    "plain",
    "ref-clone",
    "field",
    "struct",
    "through",
    "computed",
    "receiver",
    "receiver-not",
    "closure",
    "closure-not",
    "let",
    "let-not",
    "macro",
    "macro-not",
];

/// The returns strata
const RETURNS: &[&str] = &["returns-kept", "returns-computed"];

/// One judged unit, as `judged.toml` keeps it
#[derive(Debug, Clone, Deserialize)]
struct Judged {
    /// Its number in the sample
    n: usize,
    /// Where its value goes
    truth: String,
}

/// The judgments, as `judged.toml` keeps them
#[derive(Debug, Clone, Deserialize)]
struct JudgedFile {
    /// Every judged unit
    unit: Vec<Judged>,
}

/// One drawn unit, as `sample.json` keeps it
#[derive(Debug, Clone, Deserialize)]
struct Unit {
    /// Its number in the sample
    n: usize,
    /// Its stratum
    stratum: String,
    /// The file it is in
    path: String,
    /// The 0-based line of the call's name
    line: u32,
    /// The byte column of the call's name
    col: u32,
    /// The slot: `receiver` or `argument <k>`, 0-based; none for a returns unit
    slot: Option<String>,
    /// The value's name
    value: String,
    /// The 0-based line the value is bound on
    bound_line: u32,
    /// The fn it is in, by its link
    func: String,
    /// The param a returns unit asks about, by its index, `self` first
    param: Option<u32>,
}

/// A repo's sample, as `sample.json` keeps it
#[derive(Debug, Clone, Deserialize)]
struct Sample {
    /// Each stratum's size
    sizes: BTreeMap<String, usize>,
    /// The drawn units
    units: Vec<Unit>,
}

/// A unit's counts, or a sum of them weighted
#[derive(Debug, Clone, Copy, Default)]
struct Tally {
    /// Steps claimed
    emitted: f64,
    /// Steps claimed that are the truth
    right: f64,
    /// Units whose value becomes a repo fn's param, or a returns unit given back
    calls: f64,
    /// Those a step found
    found: f64,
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
        self.calls += other.calls * weight;
        self.found += other.found * weight;
    }

    /// Its precision, or NaN with nothing claimed
    fn precision(&self) -> f64 {
        share(self.right, self.emitted)
    }

    /// Its recall, or NaN with nothing to find
    fn recall(&self) -> f64 {
        share(self.found, self.calls)
    }
}

/// A part's share of a whole, or NaN of nothing
///
/// # Arguments
///
/// * `part` - The part
/// * `whole` - The whole
fn share(part: f64, whole: f64) -> f64 {
    if whole > 0.0 { part / whole } else { f64::NAN }
}

/// A rate's 95% Wilson interval over an effective sample size, as X12's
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

/// A pooled rate: its weighted value and its interval
#[derive(Debug, Clone, Copy)]
struct Rate {
    /// The rate
    value: f64,
    /// Its interval's low end
    low: f64,
    /// Its interval's high end
    high: f64,
}

impl Rate {
    /// The rate as a cell, `91% (79-97)`
    fn cell(&self) -> String {
        if !self.value.is_finite() {
            return "-".to_string();
        }
        format!(
            "{:.0}% ({:.0}-{:.0})",
            self.value * 100.0,
            self.low * 100.0,
            self.high * 100.0
        )
    }
}

/// Pools some strata's units, each weighed by its stratum's size over its draws, into a
/// precision and a recall with their intervals, as X12's `pool` does
///
/// # Arguments
///
/// * `strata` - Each stratum's size and its units' tallies
fn pool(strata: &[(usize, Vec<Tally>)]) -> (Rate, Rate) {
    let mut total = Tally::default();
    // each rate's units' weighted sums and sums of squares, for Kish's effective size
    let mut sums = [(0.0f64, 0.0f64); 2];
    for (size, tallies) in strata {
        if tallies.is_empty() {
            continue;
        }
        let weight = *size as f64 / tallies.len() as f64;
        for one in tallies {
            total.add(one, weight);
            for (at, unit) in [one.emitted, one.calls].iter().enumerate() {
                let weighed = weight * unit;
                sums[at].0 += weighed;
                sums[at].1 += weighed * weighed;
            }
        }
    }
    let effective = sums.map(|(sum, squares)| {
        if squares > 0.0 {
            sum * sum / squares
        } else {
            0.0
        }
    });
    let rate = |value: f64, n: f64| {
        let (low, high) = wilson(value, n);
        Rate { value, low, high }
    };
    (
        rate(total.precision(), effective[0]),
        rate(total.recall(), effective[1]),
    )
}

/// A raw count as a cell, `5/6`
///
/// # Arguments
///
/// * `part` - The part
/// * `whole` - The whole
fn count(part: f64, whole: f64) -> String {
    if whole == 0.0 {
        return "-".to_string();
    }
    format!("{part:.0}/{whole:.0}")
}

/// A commit of a repo, read as an ingest reads it: each Rust blob's items and values and the
/// commit's edges, resolved with no cache, and indexed as the service indexes it, with the
/// paths of the files an ingest leaves unread, too large or not parsing
///
/// # Arguments
///
/// * `root` - The repo's directory
/// * `sha` - The commit's full id
fn indexed(root: &Path, sha: &str) -> (Index, HashSet<String>) {
    let checkout = Checkout::open(root).expect("the repo opens");
    // the commit's tree, and the files a grammar reads with their modules
    let tree: BTreeMap<String, String> = checkout
        .files_at(sha)
        .expect("the commit is in the repo")
        .into_iter()
        .collect();
    let files = code_files(&checkout, &tree);
    // each blob read as an ingest reads it, its values among its items
    let mut blobs: HashMap<String, CodeBlob> = HashMap::new();
    for file in &files {
        if blobs.contains_key(&file.blob) {
            continue;
        }
        let grammar = outline::grammar_for(&file.path).expect("a grammar reads it");
        let blob = read_blob(&checkout, grammar, &file.blob).expect("the blob reads");
        blobs.insert(file.blob.clone(), blob);
    }
    // the commit's edges, every reference resolved
    let mut read = |blob: &str| checkout.blob(blob).ok();
    let edges = outline::rust::Rust
        .edges(
            EdgeInputs {
                commit: sha,
                parents: &[],
                files: &files,
                tree: &tree,
                read: &mut read,
            },
            None,
        )
        .expect("the edges resolve");
    let ends: Vec<(String, CodeEdge)> = edges
        .files
        .into_iter()
        .flat_map(|file| {
            let path = file.path;
            file.edges
                .unwrap_or_default()
                .into_iter()
                .map(move |edge| (path.clone(), edge))
        })
        .collect();
    let refs = || {
        ends.iter().map(|(path, edge)| {
            (
                path.as_str(),
                edge.from.as_str(),
                edge.kind,
                edge.path.as_str(),
                edge.to.as_str(),
            )
        })
    };
    // indexed as the service indexes it, with each call's lines and sites
    let index = Index::build(&files, &blobs, refs())
        .with_call_lines(refs().zip(ends.iter().map(|(_, edge)| edge.lines.as_slice())))
        .with_call_sites(refs().zip(ends.iter().map(|(_, edge)| edge.sites.as_slice())));
    // and the files it keeps no items of
    let unread = files
        .iter()
        .filter(|file| blobs[&file.blob].unread.is_some())
        .map(|file| file.path.clone())
        .collect();
    (index, unread)
}

/// What a truth says
#[derive(Debug, Clone, PartialEq, Eq)]
enum Truth {
    /// The value becomes a repo fn's param, by the fn's link and the param's index
    Param(String, u32),
    /// It goes elsewhere: outside the repo, or nowhere as itself
    Not,
    /// What the fn returns holds the param's value
    Yes,
    /// It doesn't
    No,
}

impl Truth {
    /// Reads a truth as `judged.toml` writes it
    ///
    /// # Arguments
    ///
    /// * `text` - The truth
    fn parse(text: &str) -> Truth {
        match text {
            "external" | "none" => Truth::Not,
            "yes" => Truth::Yes,
            "no" => Truth::No,
            _ => {
                let (link, index) = text.rsplit_once('@').expect("a link and a param");
                Truth::Param(link.to_string(), index.parse().expect("a param's index"))
            }
        }
    }
}

/// What C210 claims at one unit
#[derive(Debug, Clone, Default)]
struct Claims {
    /// For an into unit, its steps: each fn's link, the param's index, and whether it is a
    /// maybe step
    steps: Vec<(String, u32, bool)>,
    /// For a returns unit, whether the fn gives the param back
    given_back: bool,
    /// Why nothing could be claimed, where the unit couldn't be found in the facts
    lost: Option<String>,
}

/// The binding a unit's value is: the local of its name its slot reads, as the walk told the read
/// its local by scope, else the local of its name in its fn bound on its line, its param of that
/// name, or the one of that name, for a value its slot reads only through a `let`
///
/// # Arguments
///
/// * `index` - The repo, indexed
/// * `unit` - The unit
/// * `call` - The unit's call, by its index among its file's calls, and its slot
fn binding_of(
    index: &Index,
    unit: &Unit,
    call: Option<(usize, Slot)>,
) -> Result<(Binding, u32), String> {
    let chains = index.chains();
    let func = index
        .item_by_id(&unit.func)
        .ok_or_else(|| format!("no fn {}", unit.func))?;
    let (file, at) = chains
        .values_of(func)
        .ok_or_else(|| format!("no values for {}", unit.func))?;
    let values = &index.file_values(file).values;
    // the read of its name in its slot, told its local by scope
    if let Some((call, slot)) = call {
        let one = &values.calls[call];
        let reads = match slot {
            Slot::Recv => one.recv.as_slice(),
            Slot::Arg(arg) => one.args.get(arg as usize).map_or(&[][..], Vec::as_slice),
        };
        if let Some(read) = reads
            .iter()
            .find(|read| values.locals[read.local as usize].name == unit.value)
        {
            return Ok((
                Binding {
                    file,
                    local: read.local,
                },
                func as u32,
            ));
        }
    }
    let params: Vec<u32> = values.fns[at as usize]
        .params
        .iter()
        .flatten()
        .copied()
        .collect();
    let named: Vec<u32> = values
        .locals
        .iter()
        .enumerate()
        .filter(|(_, local)| local.func == at && local.name == unit.value)
        .map(|(local, _)| local as u32)
        .collect();
    // the one bound on its line, else its param of that name, else the one of that name
    let local = named
        .iter()
        .find(|local| values.locals[**local as usize].line == unit.bound_line + 1)
        .or_else(|| named.iter().find(|local| params.contains(local)))
        .or_else(|| (named.len() == 1).then(|| &named[0]))
        .ok_or_else(|| format!("no one {} in {}", unit.value, unit.func))?;
    Ok((
        Binding {
            file,
            local: *local,
        },
        func as u32,
    ))
}

/// What C210 claims at a unit, were a call step to follow a value held in some forms
///
/// # Arguments
///
/// * `index` - The repo, indexed
/// * `unit` - The unit
/// * `forms` - The forms a call step follows
fn claims(index: &Index, unit: &Unit, forms: &[Form]) -> Claims {
    let chains = index.chains();
    // a returns unit: whether its fn gives its param back
    let Some(slot) = &unit.slot else {
        let given_back = index
            .item_by_id(&unit.func)
            .zip(unit.param)
            .is_some_and(|(func, param)| chains.gives_back(func, param));
        return Claims {
            given_back,
            ..Claims::default()
        };
    };
    let slot = match slot.strip_prefix("argument ") {
        Some(arg) => Slot::Arg(arg.parse().expect("an argument's position")),
        None => Slot::Recv,
    };
    // the unit's call among its file's, by its name's place
    let lost = |lost: String| Claims {
        lost: Some(lost),
        ..Claims::default()
    };
    let Some(&file) = index
        .item_by_id(&unit.func)
        .and_then(|func| index.chains().values_of(func))
        .map(|(file, _)| file)
        .as_ref()
    else {
        return lost(format!("no fn with values {}", unit.func));
    };
    let values = &index.file_values(file).values;
    let Some(call) = values
        .calls
        .iter()
        .position(|call| (call.line, call.col) == (unit.line + 1, unit.col))
    else {
        return lost(format!("no call at {}:{}", unit.line + 1, unit.col));
    };
    // and the binding its value is
    let (binding, _) = match binding_of(index, unit, Some((call, slot))) {
        Ok(found) => found,
        Err(why) => return lost(why),
    };
    // the steps the binding takes there
    let steps = chains
        .steps_held(index, binding, forms)
        .into_iter()
        .filter(|step: &Step| step.call == call as u32 && step.slot == slot)
        .map(|step| (index.items[step.to].id(), step.param, step.maybe))
        .collect();
    Claims {
        steps,
        ..Claims::default()
    }
}

/// A unit's counts, its call steps alone or its maybe steps too
///
/// # Arguments
///
/// * `claims` - What C210 claims there
/// * `truth` - The unit's truth
/// * `returns` - Whether it is a returns unit
/// * `maybe` - Whether maybe steps count
fn tally(claims: &Claims, truth: &Truth, returns: bool, maybe: bool) -> Tally {
    // a returns unit: given back or not
    if returns {
        let yes = *truth == Truth::Yes;
        let follows = claims.given_back;
        return Tally {
            emitted: f64::from(u8::from(follows)),
            right: f64::from(u8::from(follows && yes)),
            calls: f64::from(u8::from(yes)),
            found: f64::from(u8::from(follows && yes)),
        };
    }
    // an into unit: its steps, its maybe steps only if they count
    let steps: Vec<&(String, u32, bool)> = claims
        .steps
        .iter()
        .filter(|(_, _, is_maybe)| maybe || !is_maybe)
        .collect();
    let right = steps
        .iter()
        .filter(|(link, param, _)| *truth == Truth::Param(link.clone(), *param))
        .count() as f64;
    let calls = matches!(truth, Truth::Param(..));
    Tally {
        emitted: steps.len() as f64,
        right,
        calls: f64::from(u8::from(calls)),
        found: f64::from(u8::from(calls && right > 0.0)),
    }
}

/// One repo's units, each with its truth and what C210 claims, under every candidate form and
/// under the forms followed
struct Scored {
    /// The repo's name
    name: &'static str,
    /// Its sample
    sample: Sample,
    /// Each unit's truth, and its claims under the candidates and under [`FOLLOWED`]
    units: Vec<(Truth, Claims, Claims)>,
    /// The files an ingest leaves unread, too large or not parsing, whose values it keeps none of
    unread: HashSet<String>,
}

impl Scored {
    /// A stratum's size and its units' tallies
    ///
    /// # Arguments
    ///
    /// * `stratum` - The stratum
    /// * `candidates` - Whether to count the claims under every candidate form
    /// * `maybe` - Whether maybe steps count
    fn stratum(&self, stratum: &str, candidates: bool, maybe: bool) -> (usize, Vec<Tally>) {
        let returns = RETURNS.contains(&stratum);
        let tallies = self
            .sample
            .units
            .iter()
            .zip(&self.units)
            .filter(|(unit, _)| unit.stratum == stratum)
            .map(|(_, (truth, every, followed))| {
                let claims = if candidates { every } else { followed };
                tally(claims, truth, returns, maybe)
            })
            .collect();
        (
            self.sample.sizes.get(stratum).copied().unwrap_or(0),
            tallies,
        )
    }

    /// Some strata pooled
    ///
    /// # Arguments
    ///
    /// * `strata` - The strata
    /// * `candidates` - Whether to count the claims under every candidate form
    /// * `maybe` - Whether maybe steps count
    fn pooled(&self, strata: &[&str], candidates: bool, maybe: bool) -> (Rate, Rate) {
        let tallies: Vec<(usize, Vec<Tally>)> = strata
            .iter()
            .map(|stratum| self.stratum(stratum, candidates, maybe))
            .collect();
        pool(&tallies)
    }

    /// A stratum's raw counts, `right/claimed` and `found/to find`
    ///
    /// # Arguments
    ///
    /// * `stratum` - The stratum
    /// * `candidates` - Whether to count the claims under every candidate form
    /// * `maybe` - Whether maybe steps count
    fn raw(&self, stratum: &str, candidates: bool, maybe: bool) -> Tally {
        let (_, tallies) = self.stratum(stratum, candidates, maybe);
        let mut sum = Tally::default();
        for one in &tallies {
            sum.add(one, 1.0);
        }
        sum
    }
}

/// Reads and scores one repo's sample
///
/// # Arguments
///
/// * `spike` - The spike's directory
/// * `name` - The repo's name in the runs
/// * `root` - The repo's directory
/// * `sha` - The commit it was drawn at
/// * `truths` - Every judgment, by its unit's number
fn scored(
    spike: &Path,
    name: &'static str,
    root: &Path,
    sha: &str,
    truths: &HashMap<usize, String>,
) -> Scored {
    let sample: Sample = serde_json::from_str(
        &std::fs::read_to_string(spike.join("runs").join(name).join("sample.json")).unwrap(),
    )
    .unwrap();
    let (index, unread) = indexed(root, sha);
    let units = sample
        .units
        .iter()
        .map(|unit| {
            let truth = Truth::parse(&truths[&unit.n]);
            (
                truth,
                claims(&index, unit, CANDIDATES),
                claims(&index, unit, FOLLOWED),
            )
        })
        .collect();
    Scored {
        name,
        sample,
        units,
        unread,
    }
}

/// C210's steps meet its targets on X12's sample checked by hand: call steps at least 95%
/// precise on both repos, finding at least 45% of this repo's values and 40% of shoal's, at
/// least 60% of each with the receivers' maybe steps, and a return giving its param back at
/// least 95% precisely; closures and structs built followed exactly where they meet 90%
#[test]
#[ignore = "needs this repo's history and shoal's clone at dbfb82e2"]
fn c210s_steps_meet_x12s_targets() {
    let reef_root: PathBuf = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let spike = reef_root.join("spikes/x12-values");
    let shoal_root = std::env::var_os("REEF_X12_SHOAL")
        .map(PathBuf::from)
        .unwrap_or_else(|| reef_root.join("../shoal"));
    let judged: JudgedFile =
        toml::from_str(&std::fs::read_to_string(spike.join("judged.toml")).unwrap()).unwrap();
    let truths: HashMap<usize, String> = judged
        .unit
        .into_iter()
        .map(|one| (one.n, one.truth))
        .collect();
    // each repo read at the commit X12 drew it at
    let repos = [
        scored(
            &spike,
            "reef",
            &reef_root,
            "2587252147492104715aa8e86efcf74c02d453b2",
            &truths,
        ),
        scored(
            &spike,
            "shoal",
            &shoal_root,
            "dbfb82e25b8143aa8a6e3e8748022c5194990e5f",
            &truths,
        ),
    ];
    let mut md = String::from(
        "# C210's steps on X12's sample\n\n\
         `central/reef-service/tests/x12_sample.rs` reads each commit as an ingest does, indexes it \
         as the service does, and asks the service's chains what each judged unit's value does at \
         its call's slot. *Call* steps are those a value's graph draws solid; *maybe* steps count a \
         receiver's and each fn of a call several may answer. Counts are raw, `right/claimed` and \
         `found/to find`; pooled rates weigh each stratum's units by its size over its draws, with \
         95% Wilson intervals over the effective sample size, as X12's `score` does.\n\n\
         ## By stratum, every form but a computed one followed\n\n\
         | Stratum | reef: call P, maybe P, call R, maybe R | shoal: call P, maybe P, call R, maybe R |\n\
         |---|---|---|\n",
    );
    for stratum in INTO.iter().chain(RETURNS) {
        let cells: Vec<String> = repos
            .iter()
            .map(|repo| {
                let call = repo.raw(stratum, true, false);
                let maybe = repo.raw(stratum, true, true);
                format!(
                    "{}, {}, {}, {}",
                    count(call.right, call.emitted),
                    count(maybe.right, maybe.emitted),
                    count(call.found, call.calls),
                    count(maybe.found, maybe.calls)
                )
            })
            .collect();
        let _ = writeln!(md, "| {stratum} | {} | {} |", cells[0], cells[1]);
    }
    // the rule: closures and structs followed where their call steps are 90% precise on each
    // repo claiming any
    let _ = writeln!(
        md,
        "\n## The rule\n\nA stratum is followed if its call steps are at least 90% precise on each \
         repo whose sample claims any.\n\n| Stratum | Call steps right | Verdict |\n|---|---|---|"
    );
    let mut verdicts = Vec::new();
    for (stratum, form) in DECIDED {
        let mut claimed = false;
        let mut holds = true;
        let mut cells = Vec::new();
        for repo in &repos {
            let sum = repo.raw(stratum, true, false);
            if sum.emitted > 0.0 {
                claimed = true;
                holds &= sum.precision() >= FOLLOW_AT_LEAST;
            }
            cells.push(format!("{} {}", repo.name, count(sum.right, sum.emitted)));
        }
        let follows = claimed && holds;
        verdicts.push((*stratum, *form, follows));
        let _ = writeln!(
            md,
            "| {stratum} | {} | {} |",
            cells.join(", "),
            if follows { "followed" } else { "left out" }
        );
    }
    // the targets, with the forms followed
    let _ = writeln!(
        md,
        "\n## Pooled, as C210 follows\n\nFollowed: {}.\n\n\
         | | reef precision | reef recall | shoal precision | shoal recall |\n|---|---:|---:|---:|---:|",
        FOLLOWED
            .iter()
            .map(|form| format!("{form:?}").to_lowercase())
            .collect::<Vec<String>>()
            .join(", ")
    );
    let mut figures = Vec::new();
    for repo in &repos {
        let call = repo.pooled(INTO, false, false);
        let maybe = repo.pooled(INTO, false, true);
        let returns = repo.pooled(RETURNS, false, false);
        figures.push((call, maybe, returns));
    }
    for (label, pick) in [
        ("Call steps", 0usize),
        ("With the maybe steps", 1),
        ("A param given back by a return", 2),
    ] {
        let cells: Vec<String> = figures
            .iter()
            .flat_map(|(call, maybe, returns)| {
                let (p, r) = [call, maybe, returns][pick];
                [p.cell(), r.cell()]
            })
            .collect();
        let _ = writeln!(md, "| {label} | {} |", cells.join(" | "));
    }
    // every unit in a file an ingest reads, as none past the most text a blob keeps is
    let unread: Vec<String> = repos
        .iter()
        .flat_map(|repo| {
            repo.sample
                .units
                .iter()
                .filter(|unit| repo.unread.contains(&unit.path))
                .map(move |unit| format!("{} #{} {}", repo.name, unit.n, unit.path))
        })
        .collect();
    let _ = writeln!(
        md,
        "\nEvery unit is in a file an ingest reads: none is past the {} KiB of text a blob keeps \
         since C210 (1024 KiB before, which left 12 of shoal's units in \
         `shoal/tests/cluster_fixture.rs` unread), nor fails to parse.",
        reef_api::code::CODE_TEXT_MAX / 1024
    );
    // and each unit C210 got wrong or missed, to read
    let _ = writeln!(md, "\n## Where the steps and the truth disagree\n");
    for repo in &repos {
        for (unit, (truth, _, followed)) in repo.sample.units.iter().zip(&repo.units) {
            let returns = unit.slot.is_none();
            let maybe = tally(followed, truth, returns, true);
            let wrong = maybe.emitted > maybe.right;
            let missed = maybe.calls > maybe.found;
            if !wrong && !missed && followed.lost.is_none() {
                continue;
            }
            let _ = writeln!(
                md,
                "- {} #{} {} `{}:{}` `{}` {}: truth {:?}; claimed {:?}{}",
                repo.name,
                unit.n,
                unit.stratum,
                unit.path,
                unit.line + 1,
                unit.value,
                unit.slot.as_deref().unwrap_or("returned"),
                truth,
                followed.steps,
                followed
                    .lost
                    .as_ref()
                    .map(|lost| format!(" ({lost})"))
                    .unwrap_or_default()
            );
        }
    }
    std::fs::write(spike.join("runs/c210.md"), &md).unwrap();
    println!("{md}");
    // every unit's file read, as an ingest reads it
    assert!(
        unread.is_empty(),
        "units in files an ingest leaves unread: {unread:?}"
    );
    // the forms followed are those the rule picks
    for (stratum, form, follows) in &verdicts {
        assert_eq!(
            FOLLOWED.contains(form),
            *follows,
            "{stratum}: FOLLOWED must hold {form:?} exactly where the rule follows it"
        );
    }
    // and the targets met
    for ((name, recall), (call, maybe, returns)) in
        [("reef", 0.45), ("shoal", 0.40)].iter().zip(&figures)
    {
        assert!(call.0.value >= 0.95, "{name}'s call steps' precision");
        assert!(call.1.value >= *recall, "{name}'s call steps' recall");
        assert!(
            maybe.1.value >= 0.60,
            "{name}'s recall with the maybe steps"
        );
        assert!(returns.0.value >= 0.95, "{name}'s give-backs' precision");
    }
}
