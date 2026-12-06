//! Scores X12's judged sample: each stratum's steps against the truths judged by hand, then the
//! choice rule fixed before the figures, and the targets it gives C210
//!
//! **Into steps.** A unit's steps are the facts' claims: each fn its call resolves to, as the
//! param the slot becomes. *Call* steps are a call resolved to one fn, as C192's call edges;
//! *maybe* steps count a call resolved to several, each. Precision is the share of steps that are
//! the truth, recall the share of units whose value becomes a repo fn's param that a step finds.
//!
//! **Returns.** A returns unit is a fn's param its return points name: the facts say whether the
//! fn gives it back, and the truth whether what it returns holds the param's value.
//!
//! Each stratum's units are weighed by its size over its draws, as X10's sites were, and each
//! rate's interval is a 95% Wilson interval over the weighted sample's effective size (Kish's).
//!
//! **The rule, fixed before the figures:** a stratum C210 follows is one whose call steps are at
//! least 90% precise on each repo whose sample claims any. One under that is left out, or drawn as
//! maybe steps if its recall gain is large: 15 points on a repo, as X10's rule made a hybrid of a
//! way that far ahead. C210's targets are the followed strata's pooled precision, and the recall
//! of the followed and maybe-drawn strata together, per repo, each rounded down to 5 points.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::sample::{STRATA, Sample, Unit};

/// The repos scored, each with its sample under `runs/<name>/`
const REPOS: &[&str] = &["reef", "shoal"];

/// The least precision a stratum's call steps must have on each repo for C210 to follow it
const FOLLOW_AT_LEAST: f64 = 0.90;

/// The recall a left-out stratum must add on a repo to be drawn as maybe steps, X10's 15 points
const MAYBE_GAIN: f64 = 0.15;

/// The judgments, as `judged.toml` keeps them
#[derive(Debug, Clone, Deserialize)]
struct JudgedFile {
    /// Every judged unit
    unit: Vec<Judged>,
}

/// One judged unit
#[derive(Debug, Clone, Deserialize)]
struct Judged {
    /// Its number in the sample
    n: usize,
    /// Where its value goes
    truth: String,
    /// Why, as read from the code
    why: String,
}

/// What a truth says
#[derive(Debug, Clone, PartialEq, Eq)]
enum Truth {
    /// The value becomes a repo fn's param, by the fn's link and the param's index
    Param(String, u32),
    /// It goes only outside the repo
    External,
    /// The slot holds something computed from it
    None,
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
    fn parse(text: &str) -> anyhow::Result<Truth> {
        // a word, else a link and its param's index
        Ok(match text {
            "external" => Truth::External,
            "none" => Truth::None,
            "yes" => Truth::Yes,
            "no" => Truth::No,
            _ => {
                let (link, index) = text
                    .rsplit_once('@')
                    .ok_or_else(|| anyhow::anyhow!("{text} is no truth"))?;
                Truth::Param(link.to_string(), index.parse()?)
            }
        })
    }
}

/// A unit's counts, or a sum of them weighted
#[derive(Debug, Clone, Copy, Default, Serialize)]
pub struct Tally {
    /// Steps claimed
    pub emitted: f64,
    /// Steps claimed that are the truth
    pub right: f64,
    /// Units whose value becomes a repo fn's param, or a returns unit given back
    pub calls: f64,
    /// Those a step found
    pub found: f64,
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

/// One unit scored
struct Scored<'a> {
    /// The unit
    unit: &'a Unit,
    /// Its truth
    truth: Truth,
    /// Why, as judged
    why: String,
    /// Its call steps' counts
    call: Tally,
    /// Its maybe steps' counts
    maybe: Tally,
}

/// A unit's counts, its call steps alone or its maybe steps too
///
/// # Arguments
///
/// * `unit` - The unit
/// * `truth` - Its truth
/// * `maybe` - Whether a call resolved to several fns steps into each
fn tally(unit: &Unit, truth: &Truth, maybe: bool) -> Tally {
    // a returns unit: given back or not
    if unit.slot.is_none() {
        let yes = *truth == Truth::Yes;
        return Tally {
            emitted: f64::from(u8::from(unit.follows)),
            right: f64::from(u8::from(unit.follows && yes)),
            calls: f64::from(u8::from(yes)),
            found: f64::from(u8::from(unit.follows && yes)),
        };
    }
    // an into unit: its steps, a maybe call's only if they count
    let claims: Vec<&(String, u32)> = if maybe || unit.resolved == 1 {
        unit.claims.iter().collect()
    } else {
        Vec::new()
    };
    let right = claims
        .iter()
        .filter(|(link, index)| *truth == Truth::Param(link.clone(), *index))
        .count() as f64;
    let calls = matches!(truth, Truth::Param(..));
    Tally {
        emitted: claims.len() as f64,
        right,
        calls: f64::from(u8::from(calls)),
        found: f64::from(u8::from(calls && right > 0.0)),
    }
}

/// Why the facts and a unit's truth disagree, if they do, with its maybe steps counted
///
/// # Arguments
///
/// * `scored` - The unit scored
fn disagreement(scored: &Scored) -> Option<&'static str> {
    let unit = scored.unit;
    // a returns unit
    if unit.slot.is_none() {
        return match (&scored.truth, unit.follows) {
            (Truth::Yes, false) => Some("given back, unread"),
            (Truth::No, true) => Some("said given back, but computed"),
            _ => None,
        };
    }
    match &scored.truth {
        Truth::Param(link, _) => {
            if scored.maybe.found > 0.0 {
                return (scored.maybe.emitted > scored.maybe.right)
                    .then_some("found, beside wrong maybe steps");
            }
            if !unit.follows {
                return Some("missed: its form isn't followed");
            }
            if unit.claims.is_empty() {
                return Some("missed: followed, but no step");
            }
            if unit.claims.iter().any(|(claimed, _)| claimed == link) {
                return Some("missed: the wrong param");
            }
            Some("missed: the wrong callee")
        }
        Truth::External if !unit.claims.is_empty() => Some("a step where the call leaves the repo"),
        Truth::None if !unit.claims.is_empty() => Some("a step where the slot holds something computed"),
        _ => None,
    }
}

/// A rate's 95% Wilson interval over an effective sample size, as X10's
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
#[derive(Debug, Clone, Copy, Serialize)]
pub struct Rate {
    /// The rate
    pub value: f64,
    /// Its interval's low end
    pub low: f64,
    /// Its interval's high end
    pub high: f64,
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
/// precision and a recall with their intervals
///
/// # Arguments
///
/// * `strata` - Each stratum's size and its units' tallies
fn pool(strata: &[(usize, Vec<Tally>)]) -> (Rate, Rate, Tally) {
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
    let effective = sums.map(|(sum, squares)| if squares > 0.0 { sum * sum / squares } else { 0.0 });
    let rate = |value: f64, n: f64| {
        let (low, high) = wilson(value, n);
        Rate { value, low, high }
    };
    (
        rate(total.precision(), effective[0]),
        rate(total.recall(), effective[1]),
        total,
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

/// The figures `score` finds, kept for the write-up
#[derive(Debug, Clone, Serialize)]
pub struct Figures {
    /// The strata C210 follows by the rule
    pub followed: Vec<String>,
    /// The strata left out but drawn as maybe steps, for their recall
    pub maybe_drawn: Vec<String>,
    /// Per repo: the call steps' precision and recall over the followed strata
    pub call: BTreeMap<String, (Rate, Rate)>,
    /// Per repo: the maybe steps' precision and recall over the followed and maybe-drawn strata
    pub maybe: BTreeMap<String, (Rate, Rate)>,
    /// Per repo: the facts as they stand, every stratum's steps, call and maybe
    pub as_read: BTreeMap<String, [(Rate, Rate); 2]>,
    /// Per repo: given back, precision and recall
    pub returns: BTreeMap<String, (Rate, Rate)>,
}

/// Scores the judged sample, writing `runs/score.md`, `runs/score.json` and
/// `runs/disagreements.md`
///
/// # Arguments
///
/// * `spike` - The spike's directory
pub fn score(spike: &Path) -> anyhow::Result<()> {
    let runs = spike.join("runs");
    // the truths by unit number
    let judged: JudgedFile = toml::from_str(&std::fs::read_to_string(spike.join("judged.toml"))?)?;
    let truths: BTreeMap<usize, (Truth, String)> = judged
        .unit
        .iter()
        .map(|one| Ok((one.n, (Truth::parse(&one.truth)?, one.why.clone()))))
        .collect::<anyhow::Result<_>>()?;
    // each repo's sample, each unit scored
    let mut samples = Vec::new();
    for name in REPOS {
        let sample: Sample =
            serde_json::from_slice(&std::fs::read(runs.join(name).join("sample.json"))?)?;
        samples.push(sample);
    }
    let mut scored: BTreeMap<(&str, &str), Vec<Scored>> = BTreeMap::new();
    for sample in &samples {
        for unit in &sample.units {
            let (truth, why) = truths
                .get(&unit.n)
                .cloned()
                .ok_or_else(|| anyhow::anyhow!("unit {} isn't judged", unit.n))?;
            let one = Scored {
                unit,
                call: tally(unit, &truth, false),
                maybe: tally(unit, &truth, true),
                truth,
                why,
            };
            scored
                .entry((sample.name.as_str(), unit.stratum.as_str()))
                .or_default()
                .push(one);
        }
    }
    let size = |repo: &str, stratum: &str| -> usize {
        samples
            .iter()
            .find(|sample| sample.name == repo)
            .and_then(|sample| sample.sizes.get(stratum).copied())
            .unwrap_or(0)
    };
    let into: Vec<&str> = STRATA
        .iter()
        .copied()
        .filter(|stratum| !stratum.starts_with("returns"))
        .collect();
    // the rule: each into stratum's call steps at least 90% precise on each repo claiming any
    let mut followed = Vec::new();
    let mut rule_lines = Vec::new();
    for stratum in &into {
        let mut verdict = Vec::new();
        let mut claimed = false;
        let mut holds = true;
        for repo in REPOS {
            let units = scored.get(&(*repo, *stratum)).map(Vec::as_slice).unwrap_or(&[]);
            let mut sum = Tally::default();
            for one in units {
                sum.add(&one.call, 1.0);
            }
            if sum.emitted > 0.0 {
                claimed = true;
                holds &= sum.precision() >= FOLLOW_AT_LEAST;
            }
            verdict.push(format!("{repo} {}", count(sum.right, sum.emitted)));
        }
        let follows = claimed && holds;
        if follows {
            followed.push(stratum.to_string());
        }
        rule_lines.push(format!(
            "| {stratum} | {} | {} |",
            verdict.join(", "),
            match (claimed, follows) {
                (false, _) => "no step claimed",
                (true, true) => "followed",
                (true, false) => "left out",
            }
        ));
    }
    // a repo's into units' tallies by stratum, the steps of strata not kept dropped
    let tallies = |repo: &str, maybe: bool, kept: Option<&[String]>| -> Vec<(usize, Vec<Tally>)> {
        into.iter()
            .map(|stratum| {
                let units = scored.get(&(repo, *stratum)).map(Vec::as_slice).unwrap_or(&[]);
                let keep = kept.is_none_or(|kept| kept.iter().any(|one| one == stratum));
                let list = units
                    .iter()
                    .map(|one| {
                        let mut tally = if maybe { one.maybe } else { one.call };
                        if !keep {
                            tally.emitted = 0.0;
                            tally.right = 0.0;
                            tally.found = 0.0;
                        }
                        tally
                    })
                    .collect();
                (size(repo, stratum), list)
            })
            .collect()
    };
    // each left-out stratum's recall gain over the followed alone, drawn as maybe steps if large
    let mut maybe_drawn = Vec::new();
    let mut gain_lines = Vec::new();
    for stratum in &into {
        let claims = rule_lines
            .iter()
            .any(|line| line.starts_with(&format!("| {stratum} |")) && line.ends_with("left out |"));
        if !claims {
            continue;
        }
        let mut with = followed.clone();
        with.push(stratum.to_string());
        let mut gains = Vec::new();
        let mut large = false;
        for repo in REPOS {
            let (_, before, _) = pool(&tallies(repo, true, Some(&followed)));
            let (_, after, _) = pool(&tallies(repo, true, Some(&with)));
            let gain = after.value - before.value;
            large |= gain >= MAYBE_GAIN;
            gains.push(format!("{repo} {:+.0}", gain * 100.0));
        }
        if large {
            maybe_drawn.push(stratum.to_string());
        }
        gain_lines.push(format!(
            "| {stratum} | {} | {} |",
            gains.join(", "),
            if large { "drawn as maybe steps" } else { "left out" }
        ));
    }
    let mut drawn = followed.clone();
    drawn.extend(maybe_drawn.iter().cloned());
    let mut figures = Figures {
        followed: followed.clone(),
        maybe_drawn: maybe_drawn.clone(),
        call: BTreeMap::new(),
        maybe: BTreeMap::new(),
        as_read: BTreeMap::new(),
        returns: BTreeMap::new(),
    };
    for repo in REPOS {
        let (p, r, _) = pool(&tallies(repo, false, Some(&followed)));
        figures.call.insert(repo.to_string(), (p, r));
        let (p, r, _) = pool(&tallies(repo, true, Some(&drawn)));
        figures.maybe.insert(repo.to_string(), (p, r));
        let (pc, rc, _) = pool(&tallies(repo, false, None));
        let (pm, rm, _) = pool(&tallies(repo, true, None));
        figures.as_read.insert(repo.to_string(), [(pc, rc), (pm, rm)]);
        let returns: Vec<(usize, Vec<Tally>)> = ["returns-kept", "returns-computed"]
            .iter()
            .map(|stratum| {
                let units = scored.get(&(*repo, *stratum)).map(Vec::as_slice).unwrap_or(&[]);
                (size(repo, stratum), units.iter().map(|one| one.call).collect())
            })
            .collect();
        let (p, r, _) = pool(&returns);
        figures.returns.insert(repo.to_string(), (p, r));
    }
    // the write-up: each stratum's raw counts, then the rule, then the pooled figures
    let mut md = String::new();
    let _ = writeln!(
        md,
        "# X12's sample, scored\n\nA step is a value passed in a call's slot, into the param it becomes: \
         *call* steps are a call C192 resolves to one fn, *maybe* steps count each fn of one resolved \
         to several. Counts are raw, `right/claimed` for precision and `found/to find` for recall. \
         Pooled rates weigh each stratum's units by its size over its draws, with 95% Wilson intervals \
         over the effective sample size.\n"
    );
    let _ = writeln!(md, "## By stratum\n");
    let _ = writeln!(
        md,
        "| Stratum | reef: size, drawn | reef: call P, maybe P, call R, maybe R | shoal: size, drawn | shoal: call P, maybe P, call R, maybe R |\n|---|---:|---|---:|---|"
    );
    for stratum in STRATA {
        let mut row = format!("| {stratum} |");
        for repo in REPOS {
            let units = scored.get(&(*repo, *stratum)).map(Vec::as_slice).unwrap_or(&[]);
            let (mut call, mut maybe) = (Tally::default(), Tally::default());
            for one in units {
                call.add(&one.call, 1.0);
                maybe.add(&one.maybe, 1.0);
            }
            let _ = write!(
                row,
                " {}, {} | {}, {}, {}, {} |",
                size(repo, stratum),
                units.len(),
                count(call.right, call.emitted),
                count(maybe.right, maybe.emitted),
                count(call.found, call.calls),
                count(maybe.found, maybe.calls)
            );
        }
        let _ = writeln!(md, "{row}");
    }
    let _ = writeln!(
        md,
        "\n## The rule\n\nA stratum is followed if its call steps are at least {:.0}% precise on each repo \
         whose sample claims any.\n\n| Stratum | Call steps right | Verdict |\n|---|---|---|",
        FOLLOW_AT_LEAST * 100.0
    );
    for line in &rule_lines {
        let _ = writeln!(md, "{line}");
    }
    let _ = writeln!(
        md,
        "\nFollowed: {}.\n\nA stratum left out is drawn as maybe steps if it adds at least {:.0} points of recall, \
         maybe steps counted, on a repo:\n\n| Stratum | Recall gained | Verdict |\n|---|---|---|",
        followed.join(", "),
        MAYBE_GAIN * 100.0
    );
    for line in &gain_lines {
        let _ = writeln!(md, "{line}");
    }
    let _ = writeln!(
        md,
        "\nDrawn as maybe steps: {}.\n\n## Pooled\n\n| | reef precision | reef recall | shoal precision | shoal recall |\n|---|---:|---:|---:|---:|",
        if maybe_drawn.is_empty() { "none".to_string() } else { maybe_drawn.join(", ") }
    );
    let line = |label: &str, rates: [&(Rate, Rate); 2]| {
        format!(
            "| {label} | {} | {} | {} | {} |",
            rates[0].0.cell(),
            rates[0].1.cell(),
            rates[1].0.cell(),
            rates[1].1.cell()
        )
    };
    let _ = writeln!(
        md,
        "{}",
        line(
            "Every stratum's call steps, as read",
            [&figures.as_read["reef"][0], &figures.as_read["shoal"][0]]
        )
    );
    let _ = writeln!(
        md,
        "{}",
        line(
            "Every stratum's maybe steps, as read",
            [&figures.as_read["reef"][1], &figures.as_read["shoal"][1]]
        )
    );
    let _ = writeln!(
        md,
        "{}",
        line("The followed strata's call steps", [&figures.call["reef"], &figures.call["shoal"]])
    );
    let _ = writeln!(
        md,
        "{}",
        line(
            "Every step of the followed and maybe-drawn strata, maybe edges too",
            [&figures.maybe["reef"], &figures.maybe["shoal"]]
        )
    );
    let _ = writeln!(
        md,
        "{}",
        line("Given back by a return", [&figures.returns["reef"], &figures.returns["shoal"]])
    );
    // C210's targets, each rounded down to 5 points, and a precision of 100% set at 95% as X10
    // set C192's, since one miss in a sample this size moves it several points
    let floor5 = |rate: &Rate| ((rate.value * 100.0 / 5.0).floor() * 5.0).min(95.0);
    let _ = writeln!(
        md,
        "\n## C210's targets\n\nEach rounded down to 5 points: the followed strata's call steps at least {:.0}% \
         precise on reef and {:.0}% found, and {:.0}% precise on shoal and {:.0}% found; with the maybe-drawn \
         strata's maybe steps, {:.0}% and {:.0}% found. A return gives its param back at least {:.0}% and \
         {:.0}% precisely.",
        floor5(&figures.call["reef"].0),
        floor5(&figures.call["reef"].1),
        floor5(&figures.call["shoal"].0),
        floor5(&figures.call["shoal"].1),
        floor5(&figures.maybe["reef"].1),
        floor5(&figures.maybe["shoal"].1),
        floor5(&figures.returns["reef"].0),
        floor5(&figures.returns["shoal"].0),
    );
    crate::write(&runs.join("score.md"), md)?;
    crate::write(&runs.join("score.json"), serde_json::to_vec_pretty(&figures)?)?;
    // every disagreement, by cause
    let mut odd = String::new();
    let _ = writeln!(odd, "# Where the facts and the truth disagree\n");
    let mut causes: BTreeMap<&str, usize> = BTreeMap::new();
    for ((repo, stratum), units) in &scored {
        for one in units {
            let Some(cause) = disagreement(one) else {
                continue;
            };
            *causes.entry(cause).or_default() += 1;
            let _ = writeln!(
                odd,
                "- **{}** {repo} {stratum}, `{}:{}` `{}` {}: {cause}. Truth {:?} ({}); claimed {:?}, resolved to {}.",
                one.unit.n,
                one.unit.path,
                one.unit.line + 1,
                one.unit.value,
                one.unit.slot.as_deref().unwrap_or("returned"),
                one.truth,
                one.why,
                one.unit.claims,
                one.unit.resolved
            );
        }
    }
    let _ = writeln!(odd, "\n## By cause\n");
    for (cause, n) in &causes {
        let _ = writeln!(odd, "- {cause}: {n}");
    }
    crate::write(&runs.join("disagreements.md"), odd)?;
    print!("{}", std::fs::read_to_string(runs.join("score.md"))?);
    Ok(())
}
