//! The judged sample weighed against the replay: how often each stratum's flags were needed, and
//! what that makes of each trigger
//!
//! The replay's events fall into seven strata, each judged from its own draws:
//!
//! - **F**: the file changed, the item's tokens didn't
//! - **T-plain** and **T-body**: the tokens changed, the signature didn't, on a tie that watches
//!   the signature or the body
//! - **S-type-kept** and **S-type-dropped**: the signature of a type or constant changed, and the
//!   proposed fingerprints (a named member's own, a constant's value as its body) still flag it,
//!   or don't
//! - **S-fn**: the signature of anything else changed
//! - **M**: the item moved
//!
//! A stratum's needed flags are its count times its judged rate. A trigger flags some strata, so
//! its precision is their needed flags over their count, and its recall their needed flags over
//! every stratum's.

use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt::Write as _;
use std::path::Path;

use crate::replay::{Bin, Event, Replay, proposed_s};
use crate::sample::{Drawn, is_type};

/// One judged flag, as `judged.toml` writes it
#[derive(Debug, Deserialize)]
pub struct Judged {
    /// The flag's id, such as `t123@1eff148`
    pub id: String,
    /// Whether its section needed a look
    pub needed: bool,
    /// Why
    pub why: String,
}

/// `judged.toml`
#[derive(Debug, Deserialize)]
struct JudgedFile {
    /// Every judged flag
    judged: Vec<Judged>,
}

/// The strata, in the order the report gives them
pub const STRATA: [&str; 7] = [
    "F",
    "T-plain",
    "T-body",
    "S-type-kept",
    "S-type-dropped",
    "S-fn",
    "M",
];

/// The triggers weighed, each with the strata it flags
pub const WEIGHED: [(&str, &[&str]); 6] = [
    (
        "file",
        &[
            "F",
            "T-plain",
            "T-body",
            "S-type-kept",
            "S-type-dropped",
            "S-fn",
            "M",
        ],
    ),
    (
        "tokens",
        &[
            "T-plain",
            "T-body",
            "S-type-kept",
            "S-type-dropped",
            "S-fn",
            "M",
        ],
    ),
    ("signature", &["S-type-kept", "S-type-dropped", "S-fn", "M"]),
    (
        "default",
        &["T-body", "S-type-kept", "S-type-dropped", "S-fn", "M"],
    ),
    ("default, types by name", &["T-body", "S-fn", "M"]),
    ("proposed", &["T-body", "S-type-kept", "S-fn", "M"]),
];

/// The stratum an event falls in, or `None` for a file that didn't parse
///
/// # Arguments
///
/// * `replay` - The replay
/// * `event` - The event
pub fn stratum(replay: &Replay, event: &Event) -> Option<&'static str> {
    let body = replay.ties[event.tie].body;
    let typed = is_type(replay.kinds[event.tie]);
    match event.bin {
        Bin::F => Some("F"),
        Bin::T if body => Some("T-body"),
        Bin::T => Some("T-plain"),
        Bin::S if typed && (body || proposed_s(event)) => Some("S-type-kept"),
        Bin::S if typed => Some("S-type-dropped"),
        Bin::S => Some("S-fn"),
        Bin::M => Some("M"),
        Bin::U => None,
    }
}

/// The Wilson score interval of a rate, at 95%
///
/// # Arguments
///
/// * `needed` - How many were needed
/// * `judged` - How many were judged
pub fn wilson(needed: usize, judged: usize) -> (f64, f64) {
    if judged == 0 {
        return (0.0, 1.0);
    }
    let (k, n, z) = (needed as f64, judged as f64, 1.96_f64);
    let p = k / n;
    let denom = 1.0 + z * z / n;
    let center = (p + z * z / (2.0 * n)) / denom;
    let half = z * (p * (1.0 - p) / n + z * z / (4.0 * n * n)).sqrt() / denom;
    ((center - half).max(0.0), (center + half).min(1.0))
}

/// Weighs the judgments and writes `runs/score.md`
///
/// # Arguments
///
/// * `out` - The directory the replay and sample are in, and the score is written to
/// * `judged_path` - `judged.toml`
pub fn run(out: &Path, judged_path: &Path) -> anyhow::Result<()> {
    let replay: Replay = serde_json::from_str(&std::fs::read_to_string(out.join("replay.json"))?)?;
    let drawn: Vec<Drawn> =
        serde_json::from_str(&std::fs::read_to_string(out.join("sample.json"))?)?;
    let judged: JudgedFile = toml::from_str(&std::fs::read_to_string(judged_path)?)?;
    let verdicts: HashMap<&str, bool> = judged
        .judged
        .iter()
        .map(|judged| (judged.id.as_str(), judged.needed))
        .collect();
    // every draw judged, and nothing judged that wasn't drawn
    let ids: BTreeSet<&str> = drawn.iter().map(|flag| flag.id.as_str()).collect();
    let unjudged: Vec<&str> = ids
        .iter()
        .filter(|id| !verdicts.contains_key(*id))
        .copied()
        .collect();
    let stray: Vec<&str> = verdicts
        .keys()
        .filter(|id| !ids.contains(*id))
        .copied()
        .collect();
    anyhow::ensure!(
        unjudged.is_empty() && stray.is_empty(),
        "unjudged {unjudged:?}, not drawn {stray:?}"
    );
    // each stratum's count, and its judged and needed draws; a margin's draws aren't uniform
    let mut count: BTreeMap<&str, usize> = BTreeMap::new();
    for event in &replay.events {
        if let Some(name) = stratum(&replay, event) {
            *count.entry(name).or_default() += 1;
        }
    }
    let mut rates: BTreeMap<&str, (usize, usize)> = BTreeMap::new();
    let mut margins: BTreeMap<&str, (usize, usize)> = BTreeMap::new();
    for flag in &drawn {
        let needed = verdicts[flag.id.as_str()];
        let slot = if matches!(flag.set.as_str(), "attrs" | "pub") {
            margins.entry(flag.set.as_str()).or_default()
        } else {
            let Some(name) = stratum(&replay, &replay.events[flag.event]) else {
                continue;
            };
            rates.entry(name).or_default()
        };
        slot.0 += 1;
        slot.1 += usize::from(needed);
    }
    let per100 = |value: f64| value * 100.0 / replay.commits as f64;
    let rate = |name: &str| {
        let (judged, needed) = rates.get(name).copied().unwrap_or_default();
        if judged == 0 {
            0.0
        } else {
            needed as f64 / judged as f64
        }
    };
    let mut text = String::from("# X9's score\n\n");
    let _ = writeln!(
        text,
        "{} flags judged over {} commits. A stratum's needed flags are its count times its judged rate.\n",
        verdicts.len(),
        replay.commits
    );
    // each stratum
    let _ = writeln!(
        text,
        "| Stratum | Flags | Per 100 commits | Judged | Needed | Rate | 95% interval | Needed flags |"
    );
    let _ = writeln!(text, "|---|---:|---:|---:|---:|---:|---|---:|");
    let mut total_needed = 0.0;
    for name in STRATA {
        let flags = count.get(name).copied().unwrap_or_default();
        let (judged, needed) = rates.get(name).copied().unwrap_or_default();
        let (lo, hi) = wilson(needed, judged);
        let estimate = flags as f64 * rate(name);
        total_needed += estimate;
        let _ = writeln!(
            text,
            "| {name} | {flags} | {:.1} | {judged} | {needed} | {:.0}% | {:.0}–{:.0}% | {:.0} |",
            per100(flags as f64),
            rate(name) * 100.0,
            lo * 100.0,
            hi * 100.0,
            estimate
        );
    }
    // each trigger: its flags by tie and by section, and what of them was needed
    let _ = writeln!(
        text,
        "\n| Trigger | Tie flags | Per 100 commits | Section flags per 100 | Precision | Needed per 100 | Recall |"
    );
    let _ = writeln!(text, "|---|---:|---:|---:|---:|---:|---:|");
    for (trigger, strata) in WEIGHED {
        let flagged: Vec<&Event> = replay
            .events
            .iter()
            .filter(|event| stratum(&replay, event).is_some_and(|name| strata.contains(&name)))
            .collect();
        let sections: BTreeSet<(&str, &str)> = flagged
            .iter()
            .map(|event| (replay.ties[event.tie].doc.as_str(), event.commit.as_str()))
            .collect();
        let needed: f64 = strata
            .iter()
            .map(|name| count.get(name).copied().unwrap_or_default() as f64 * rate(name))
            .sum();
        let _ = writeln!(
            text,
            "| {trigger} | {} | {:.1} | {:.1} | {:.0}% | {:.1} | {:.0}% |",
            flagged.len(),
            per100(flagged.len() as f64),
            per100(sections.len() as f64),
            needed * 100.0 / flagged.len().max(1) as f64,
            per100(needed),
            needed * 100.0 / total_needed.max(1.0)
        );
    }
    // the proposed fingerprints with a struct's private fields left out too: the flags they
    // drop are the private fields' margin, judged from its own draws
    let (pub_judged, pub_needed) = margins.get("pub").copied().unwrap_or_default();
    let pub_rate = if pub_judged == 0 {
        0.0
    } else {
        pub_needed as f64 / pub_judged as f64
    };
    let kept_private: Vec<&Event> = replay
        .events
        .iter()
        .filter(|event| stratum(&replay, event) == Some("S-type-kept") && !event.public)
        .collect();
    let proposed: Vec<&Event> = replay
        .events
        .iter()
        .filter(|event| {
            stratum(&replay, event)
                .is_some_and(|name| ["T-body", "S-type-kept", "S-fn", "M"].contains(&name))
        })
        .filter(|event| !(stratum(&replay, event) == Some("S-type-kept") && !event.public))
        .collect();
    let sections: BTreeSet<(&str, &str)> = proposed
        .iter()
        .map(|event| (replay.ties[event.tie].doc.as_str(), event.commit.as_str()))
        .collect();
    let needed: f64 = ["T-body", "S-type-kept", "S-fn", "M"]
        .iter()
        .map(|name| count.get(name).copied().unwrap_or_default() as f64 * rate(name))
        .sum::<f64>()
        - kept_private.len() as f64 * pub_rate.min(rate("S-type-kept"));
    let _ = writeln!(
        text,
        "| proposed, private fields out | {} | {:.1} | {:.1} | {:.0}% | {:.1} | {:.0}% |",
        proposed.len(),
        per100(proposed.len() as f64),
        per100(sections.len() as f64),
        needed * 100.0 / proposed.len().max(1) as f64,
        per100(needed),
        needed * 100.0 / total_needed.max(1.0)
    );
    // the variants' margins
    let _ = writeln!(
        text,
        "\nVariant margins, judged: {margins:?} (judged, needed)."
    );
    std::fs::write(out.join("score.md"), &text)?;
    println!("{text}");
    Ok(())
}
