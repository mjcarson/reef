//! A seeded sample of the replay's flags to judge by hand, each with its section and its item's
//! diff
//!
//! Each bin (F, T, S, M) gets up to 15 flags drawn at random, at most 2 from any one tie, so a
//! tie whose file changes often can't fill a bin. The margins of the two variants are drawn too:
//! flags the attributes alone raise, and signature flags a struct's private fields alone raise.
//! Then the strata the first draw split too finely get 10 more each, none drawn twice: signature
//! flags on types and constants, signature flags on fns, files and traits, and body flags on ties
//! that watch the body; the F bin, whose rate decides what a signature misses, 15 more; and 10
//! more of the type and constant flags the proposed fingerprints still raise. The private
//! fields' margin is drawn last.

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt::Write as _;
use std::path::Path;

use crate::docs;
use crate::git::Repo;
use crate::items::{Item, Kind};
use crate::replay::{Bin, Event, Replay, proposed_s};

/// The most flags drawn from a bin
pub const PER_BIN: usize = 15;

/// The most flags drawn from any one tie within a bin
pub const PER_TIE: usize = 2;

/// The most flags drawn from a variant's margin
pub const PER_MARGIN: usize = 8;

/// The most flags drawn again from a stratum
pub const PER_STRATUM: usize = 10;

/// Whether an item kind is a type or a constant, whose signature is its whole definition
///
/// # Arguments
///
/// * `kind` - The kind
pub fn is_type(kind: Kind) -> bool {
    matches!(
        kind,
        Kind::Struct | Kind::Enum | Kind::Union | Kind::Type | Kind::Const | Kind::Static
    )
}

/// One flag drawn
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Drawn {
    /// Its id: the tie's place and the commit's short id, such as `t123@1eff148`
    pub id: String,
    /// What it was drawn for: a bin's name, `attrs` or `pub`
    pub set: String,
    /// The event's place in the replay
    pub event: usize,
}

/// A flag's id
///
/// # Arguments
///
/// * `event` - The event
pub fn id_of(event: &Event) -> String {
    format!("t{}@{}", event.tie, &event.commit[..7])
}

/// An event's place in the replay, found by its address in the list
///
/// # Arguments
///
/// * `replay` - The replay
/// * `event` - One of its events
fn index_of(replay: &Replay, event: &Event) -> usize {
    (event as *const Event as usize - replay.events.as_ptr() as usize)
        / std::mem::size_of::<Event>()
}

/// A small seeded generator, splitmix64, so the sample is the same on every run
struct Rng(u64);

impl Rng {
    /// The next number
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    /// Shuffles a list in place
    ///
    /// # Arguments
    ///
    /// * `list` - The list
    fn shuffle<T>(&mut self, list: &mut [T]) {
        for at in (1..list.len()).rev() {
            let other = (self.next() % (at as u64 + 1)) as usize;
            list.swap(at, other);
        }
    }
}

/// Draws up to `count` of some events, at most [`PER_TIE`] from a tie
///
/// # Arguments
///
/// * `rng` - The generator
/// * `replay` - The replay
/// * `keep` - Which events may be drawn
/// * `count` - How many to draw
fn draw(rng: &mut Rng, replay: &Replay, keep: &dyn Fn(&Event) -> bool, count: usize) -> Vec<usize> {
    // the events that may be drawn, shuffled
    let mut pool: Vec<usize> = (0..replay.events.len())
        .filter(|at| keep(&replay.events[*at]))
        .collect();
    rng.shuffle(&mut pool);
    // taken in order, a tie at most twice
    let mut per_tie: HashMap<usize, usize> = HashMap::new();
    let mut drawn = Vec::new();
    for at in pool {
        let seen = per_tie.entry(replay.events[at].tie).or_default();
        if *seen >= PER_TIE {
            continue;
        }
        *seen += 1;
        drawn.push(at);
        if drawn.len() == count {
            break;
        }
    }
    drawn
}

/// A line diff of two texts: each line marked ` `, `-` or `+`
///
/// # Arguments
///
/// * `old` - The old lines
/// * `new` - The new lines
pub fn diff<'a>(old: &[&'a str], new: &[&'a str]) -> Vec<(char, &'a str)> {
    // the lines both share at the start and the end
    let head = old.iter().zip(new).take_while(|(a, b)| a == b).count();
    let tail = old[head..]
        .iter()
        .rev()
        .zip(new[head..].iter().rev())
        .take_while(|(a, b)| a == b)
        .count();
    let (a, b) = (&old[head..old.len() - tail], &new[head..new.len() - tail]);
    let mut out: Vec<(char, &str)> = old[..head].iter().map(|line| (' ', *line)).collect();
    if a.len() * b.len() > 4_000_000 {
        // too large to align: all out, then all in
        out.extend(a.iter().map(|line| ('-', *line)));
        out.extend(b.iter().map(|line| ('+', *line)));
    } else {
        // the longest common subsequence, then walked from the start
        let mut lcs = vec![vec![0u32; b.len() + 1]; a.len() + 1];
        for i in (0..a.len()).rev() {
            for j in (0..b.len()).rev() {
                lcs[i][j] = if a[i] == b[j] {
                    lcs[i + 1][j + 1] + 1
                } else {
                    lcs[i + 1][j].max(lcs[i][j + 1])
                };
            }
        }
        let (mut i, mut j) = (0, 0);
        while i < a.len() || j < b.len() {
            if i < a.len() && j < b.len() && a[i] == b[j] {
                out.push((' ', a[i]));
                i += 1;
                j += 1;
            } else if j < b.len() && (i == a.len() || lcs[i][j + 1] >= lcs[i + 1][j]) {
                out.push(('+', b[j]));
                j += 1;
            } else {
                out.push(('-', a[i]));
                i += 1;
            }
        }
    }
    out.extend(old[old.len() - tail..].iter().map(|line| (' ', *line)));
    out
}

/// A diff rendered with three lines of context, the rest elided, at most `max` lines
///
/// # Arguments
///
/// * `lines` - The diff
/// * `max` - The most lines rendered
pub fn render(lines: &[(char, &str)], max: usize) -> String {
    // the lines within three of a change
    let near: BTreeSet<usize> = lines
        .iter()
        .enumerate()
        .filter(|(_, (mark, _))| *mark != ' ')
        .flat_map(|(at, _)| at.saturating_sub(3)..(at + 4).min(lines.len()))
        .collect();
    let mut out = String::new();
    let mut last = None;
    let mut shown = 0;
    for at in near {
        if shown == max {
            out.push_str("… (cut)\n");
            break;
        }
        if last.is_some_and(|last| at > last + 1) {
            out.push_str("…\n");
        }
        let (mark, line) = lines[at];
        let _ = writeln!(out, "{mark}{line}");
        last = Some(at);
        shown += 1;
    }
    if out.is_empty() {
        out.push_str("(the item's text is the same on both sides)\n");
    }
    out
}

/// The lines of an item's source, from its file's blob
///
/// # Arguments
///
/// * `repo` - The repo
/// * `blob` - The file's blob
/// * `path` - The item's path in the file
fn source(repo: &mut Repo, blob: &str, path: &str) -> anyhow::Result<(String, Option<Item>)> {
    let text = repo.text(blob)?.unwrap_or_default();
    let item = repo
        .items(blob)?
        .and_then(|items| items.iter().find(|item| item.path == path).cloned());
    let Some(found) = &item else {
        return Ok((String::new(), None));
    };
    // the item's own lines, its attributes and doc comments included
    let (start, end) = found.lines;
    let lines: Vec<&str> = text
        .lines()
        .skip(start as usize - 1)
        .take((end - start + 1) as usize)
        .collect();
    Ok((lines.join("\n"), item))
}

/// The other items of a file whose tokens a commit changed, added or removed, for a flag whose
/// own item didn't change
///
/// # Arguments
///
/// * `repo` - The repo
/// * `event` - The event
fn others(repo: &mut Repo, event: &Event) -> anyhow::Result<Vec<String>> {
    let old = repo.items(&event.old.blob)?.unwrap_or_default();
    let new = repo.items(&event.new.blob)?.unwrap_or_default();
    let before: BTreeMap<&str, u64> = old
        .iter()
        .map(|item| (item.path.as_str(), item.prints.body))
        .collect();
    let after: BTreeMap<&str, u64> = new
        .iter()
        .map(|item| (item.path.as_str(), item.prints.body))
        .collect();
    let mut found = Vec::new();
    // the file's own module is every item, so it is left out
    for (path, body) in &after {
        match before.get(path) {
            _ if path.is_empty() => {}
            None => found.push(format!("+{path}")),
            Some(old) if old != body => found.push(format!("~{path}")),
            _ => {}
        }
    }
    for path in before.keys() {
        if !path.is_empty() && !after.contains_key(path) {
            found.push(format!("-{path}"));
        }
    }
    Ok(found)
}

/// A section's text around the first line naming its tie's item, at most 16 lines
///
/// # Arguments
///
/// * `root` - The repo's root
/// * `doc` - The section's doc and anchor
/// * `name` - The name it wrote
fn section_text(root: &Path, doc: &str, name: &str) -> anyhow::Result<String> {
    let base = doc.split('#').next().unwrap_or_default();
    let text = std::fs::read_to_string(root.join(docs::file_of(base)))?;
    let section = docs::sections(base, &text)
        .into_iter()
        .find(|section| section.doc == doc);
    let Some(section) = section else {
        return Ok(format!("(no section {doc})"));
    };
    // a window of 16 lines from a little above the first line that names it
    let at = section
        .lines
        .iter()
        .position(|line| line.contains(name))
        .unwrap_or(0);
    let start = at
        .saturating_sub(4)
        .min(section.lines.len().saturating_sub(16));
    let lines: Vec<&str> = section
        .lines
        .iter()
        .skip(start)
        .take(16)
        .map(String::as_str)
        .collect();
    Ok(lines.join("\n"))
}

/// Draws the sample and writes `runs/sample.json` and `runs/sample.md`
///
/// # Arguments
///
/// * `repo` - The repo
/// * `out` - The directory the replay is in, and the sample is written to
/// * `seed` - The generator's seed
pub fn run(repo: &mut Repo, out: &Path, seed: u64) -> anyhow::Result<()> {
    let replay: Replay = serde_json::from_str(&std::fs::read_to_string(out.join("replay.json"))?)?;
    let mut rng = Rng(seed);
    let mut drawn: Vec<Drawn> = Vec::new();
    // each bin's draw
    for bin in [Bin::F, Bin::T, Bin::S, Bin::M] {
        for at in draw(&mut rng, &replay, &|event| event.bin == bin, PER_BIN) {
            drawn.push(Drawn {
                id: id_of(&replay.events[at]),
                set: format!("{bin:?}"),
                event: at,
            });
        }
    }
    // each variant's margin: flags only it raises, or only it drops
    let attrs = |event: &Event| matches!(event.bin, Bin::F | Bin::T) && event.attrs;
    let public = |event: &Event| event.bin == Bin::S && !event.public;
    for (set, keep) in [("attrs", &attrs as &dyn Fn(&Event) -> bool)] {
        for at in draw(&mut rng, &replay, keep, PER_MARGIN) {
            drawn.push(Drawn {
                id: id_of(&replay.events[at]),
                set: set.to_string(),
                event: at,
            });
        }
    }
    // the strata drawn again, leaving out what was drawn already
    let taken: BTreeSet<usize> = drawn.iter().map(|flag| flag.event).collect();
    let kind_of = |event: &Event| replay.kinds[event.tie];
    let s_type = |event: &Event| {
        event.bin == Bin::S && is_type(kind_of(event)) && !taken.contains(&index_of(&replay, event))
    };
    let s_fn = |event: &Event| {
        event.bin == Bin::S
            && !is_type(kind_of(event))
            && !taken.contains(&index_of(&replay, event))
    };
    let t_body = |event: &Event| {
        event.bin == Bin::T
            && replay.ties[event.tie].body
            && !taken.contains(&index_of(&replay, event))
    };
    let f_more = |event: &Event| event.bin == Bin::F && !taken.contains(&index_of(&replay, event));
    let s_kept = |event: &Event| {
        let body = replay.ties[event.tie].body;
        s_type(event) && (body || proposed_s(event))
    };
    let strata: [(&str, &dyn Fn(&Event) -> bool, usize); 5] = [
        ("S-type", &s_type, PER_STRATUM),
        ("S-fn", &s_fn, PER_STRATUM),
        ("T-body", &t_body, PER_STRATUM),
        ("F-more", &f_more, PER_BIN),
        ("S-kept", &s_kept, PER_STRATUM),
    ];
    for (set, keep, count) in strata {
        for at in draw(&mut rng, &replay, keep, count) {
            drawn.push(Drawn {
                id: id_of(&replay.events[at]),
                set: set.to_string(),
                event: at,
            });
        }
    }
    // the private fields' margin last, so the draws before it stand as they were judged
    for at in draw(&mut rng, &replay, &public, PER_MARGIN) {
        drawn.push(Drawn {
            id: id_of(&replay.events[at]),
            set: "pub".to_string(),
            event: at,
        });
    }
    std::fs::write(
        out.join("sample.json"),
        serde_json::to_string_pretty(&drawn)?,
    )?;
    // each flag with its section and its item's diff
    let root = repo.root.clone();
    let mut text = String::from("# X9's sample, to judge by hand\n\n");
    let _ = writeln!(
        text,
        "Seed {seed}: up to {PER_BIN} flags a bin, {PER_TIE} a tie, and {PER_MARGIN} from each variant's margin.\n"
    );
    for flag in &drawn {
        let event = &replay.events[flag.event];
        let tie = &replay.ties[event.tie];
        let kind = replay.kinds[event.tie];
        let _ = writeln!(text, "## {} ({}, {:?})\n", flag.id, flag.set, event.bin);
        let _ = writeln!(text, "- section: `{}`", tie.doc);
        let _ = writeln!(
            text,
            "- item: `{}` ({}{})",
            tie.item,
            kind.name(),
            if tie.body { ", watches the body" } else { "" }
        );
        let _ = writeln!(text, "- commit: `{}` {}", &event.commit[..7], event.subject);
        if let Some(how) = &event.moved_by {
            let _ = writeln!(
                text,
                "- moved by {how}, from `{}::{}`",
                event.old.file, event.old.path
            );
        }
        let _ = writeln!(
            text,
            "\n```markdown\n{}\n```\n",
            section_text(&root, &tie.doc, &tie.name)?
        );
        // the item's own diff, old side to new
        let (old, _) = source(repo, &event.old.blob, &event.old.path)?;
        let (new, _) = source(repo, &event.new.blob, &event.new.path)?;
        let old_lines: Vec<&str> = old.lines().collect();
        let new_lines: Vec<&str> = new.lines().collect();
        let _ = writeln!(
            text,
            "```diff\n{}```\n",
            render(&diff(&old_lines, &new_lines), 80)
        );
        // what else the commit changed in the file, for a flag whose item kept its tokens
        if event.bin == Bin::F {
            let changed = others(repo, event)?;
            let shown: Vec<&String> = changed.iter().take(12).collect();
            let more = changed.len().saturating_sub(12);
            let _ = writeln!(
                text,
                "Other items changed in the file: {shown:?}{}\n",
                if more > 0 {
                    format!(" and {more} more")
                } else {
                    String::new()
                }
            );
        }
    }
    std::fs::write(out.join("sample.md"), text)?;
    println!("{} flags drawn", drawn.len());
    Ok(())
}
