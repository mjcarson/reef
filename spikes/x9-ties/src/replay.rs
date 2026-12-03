//! The repo's history replayed over the ties: at each commit, what each tie's item went through
//!
//! The walk goes from HEAD back to the root by first parents. Each tie starts at its item as
//! HEAD has it and follows it back: through git's renames of its file, and through a move of
//! the item itself, found by its body fingerprint or by its name. Where nothing on the parent's
//! side is the item, it was born there, and the tie is followed no further.
//!
//! Each commit whose parent holds a tie's item puts it in one bin:
//!
//! - **none**: its file didn't change
//! - **F**: its file changed, its tokens didn't
//! - **T**: its tokens changed, its signature didn't
//! - **S**: its signature changed
//! - **M**: it moved or was renamed
//! - **U**: a side of its file didn't parse, so only the file is known to have changed

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt::Write as _;
use std::path::Path;
use std::rc::Rc;

use crate::git::{Change, Commit, Repo};
use crate::items::{Item, Kind};
use crate::paths;

/// One tie, as `ties.toml` writes it
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Tie {
    /// The section it is in, such as `design/code-ties.md#fingerprints` or `note:schema-pins`
    pub doc: String,
    /// Its item as a `code:` link: its file, and its path in it
    pub item: String,
    /// The name the section wrote for it
    pub name: String,
    /// Whether it watches the item's body, not just its signature
    #[serde(default)]
    pub body: bool,
    /// The one variant or field of its type the section names, as `Edited::Promoted` names
    /// `Promoted`, if it names one
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub member: Option<String>,
}

/// `ties.toml`
#[derive(Debug, Deserialize)]
pub struct Ties {
    /// Every tie
    pub ties: Vec<Tie>,
}

impl Ties {
    /// Reads `ties.toml`
    ///
    /// # Arguments
    ///
    /// * `path` - Its path
    pub fn load(path: &Path) -> anyhow::Result<Self> {
        Ok(toml::from_str(&std::fs::read_to_string(path)?)?)
    }
}

/// Where a bin put a tie's item at a commit
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Bin {
    /// Its file changed, its tokens didn't
    F,
    /// Its tokens changed, its signature didn't
    T,
    /// Its signature changed
    S,
    /// It moved or was renamed
    M,
    /// A side of its file didn't parse
    U,
}

/// One side of an item: its file, its path in it and the file's blob
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Side {
    /// Its file
    pub file: String,
    /// Its path in the file
    pub path: String,
    /// The file's blob
    pub blob: String,
}

/// One commit that changed a tie's file, and what it did to the item
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Event {
    /// The tie, by its place in `ties.toml`
    pub tie: usize,
    /// The commit
    pub commit: String,
    /// Its subject
    pub subject: String,
    /// Which bin
    pub bin: Bin,
    /// Whether the signature with attributes moved
    pub attrs: bool,
    /// Whether the signature with only public fields moved
    pub public: bool,
    /// Whether the declaration without a constant's value moved
    #[serde(default)]
    pub decl: bool,
    /// Whether the member the tie names moved, came or went, for a tie that names one
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub member: Option<bool>,
    /// How a move was found: `body` or `name`
    pub moved_by: Option<String>,
    /// The item on the parent's side
    pub old: Side,
    /// The item on the commit's side
    pub new: Side,
}

/// What `replay` found, as `runs/replay.json` keeps it
#[derive(Debug, Serialize, Deserialize)]
pub struct Replay {
    /// The commits replayed, those with a parent
    pub commits: usize,
    /// The commit replayed from
    pub head: String,
    /// The ties
    pub ties: Vec<Tie>,
    /// Each tie's item kind
    pub kinds: Vec<Kind>,
    /// How many commits each tie's item was on the parent's side of
    pub exposure: Vec<usize>,
    /// How many ties were born within the history, rather than at its root
    pub born: usize,
    /// Every commit that changed a tie's file
    pub events: Vec<Event>,
}

/// Where a tie is followed: its item's file and path on the side being walked
#[derive(Debug, Clone)]
struct Track {
    /// Its file
    file: String,
    /// Its path in the file
    path: String,
}

/// The item at a path in a file's items, the file itself for the empty path
///
/// # Arguments
///
/// * `items` - The file's items
/// * `path` - The path
fn find<'a>(items: &'a [Item], path: &str) -> Option<&'a Item> {
    items.iter().find(|item| item.path == path)
}

/// The one item on the parent's side of a commit that a tie's item moved from, if one is: the
/// same kind and body fingerprint, or failing that the same kind and name, in an item that isn't
/// on the commit's side at its old place
///
/// # Arguments
///
/// * `repo` - The repo
/// * `changes` - The commit's changes
/// * `item` - The item on the commit's side
/// * `file` - Its file on the commit's side
fn moved_from(
    repo: &mut Repo,
    changes: &[Change],
    item: &Item,
    file: &str,
) -> anyhow::Result<Option<(Side, &'static str)>> {
    // every item that left the parent's side: on it, and not at the same place on the commit's
    let mut gone: Vec<(Side, Item)> = Vec::new();
    for change in changes {
        let (Some(old_path), Some(old_blob)) = (&change.old_path, &change.old_blob) else {
            continue;
        };
        let Some(old_items) = repo.items(old_blob)? else {
            continue;
        };
        let new_items = match &change.new_blob {
            Some(blob) => repo.items(blob)?,
            None => None,
        };
        let kept: BTreeSet<&str> = new_items
            .as_deref()
            .map(|items| items.iter().map(|item| item.path.as_str()).collect())
            .unwrap_or_default();
        for old in old_items.iter() {
            // a file only moves where it was deleted or renamed
            let left = if old.kind == Kind::File {
                change.new_path.as_deref() != Some(old_path.as_str())
            } else {
                !kept.contains(old.path.as_str())
            };
            if left && old.kind == item.kind {
                let side = Side {
                    file: old_path.clone(),
                    path: old.path.clone(),
                    blob: old_blob.clone(),
                };
                gone.push((side, old.clone()));
            }
        }
    }
    // the same body first, then the same name, each only if it is the one
    let by_body: Vec<&(Side, Item)> = gone
        .iter()
        .filter(|(_, old)| old.prints.body == item.prints.body)
        .collect();
    if by_body.len() == 1 {
        return Ok(Some((by_body[0].0.clone(), "body")));
    }
    let base = |path: &str| path.rsplit('/').next().unwrap_or_default().to_string();
    let by_name: Vec<&(Side, Item)> = gone
        .iter()
        .filter(|(side, old)| {
            if item.kind == Kind::File {
                // a file by its own name
                base(&side.file) == base(file)
            } else {
                old.name == item.name
            }
        })
        .collect();
    if by_name.len() == 1 {
        return Ok(Some((by_name[0].0.clone(), "name")));
    }
    Ok(None)
}

/// Replays the history from a commit over the ties, writing `runs/replay.json` and
/// `runs/replay.md`
///
/// # Arguments
///
/// * `repo` - The repo
/// * `ties_path` - `ties.toml`
/// * `rev` - The commit to replay back from, such as `HEAD` or `1eff148`
/// * `out` - The directory to write in
pub fn run(repo: &mut Repo, ties_path: &Path, rev: &str, out: &Path) -> anyhow::Result<()> {
    let ties = Ties::load(ties_path)?.ties;
    let commits = repo.commits(rev)?;
    let head = commits
        .first()
        .map(|commit| commit.sha.clone())
        .unwrap_or_default();
    // each tie's item at HEAD, or a list of those not there
    let mut tracks: Vec<Option<Track>> = Vec::new();
    let mut kinds = Vec::new();
    let mut missing = Vec::new();
    for tie in &ties {
        let (file, path) = paths::split_link(&tie.item);
        let blob = repo.blob_at(&head, file)?;
        let items = match &blob {
            Some(blob) => repo.items(blob)?,
            None => None,
        };
        match items.as_deref().and_then(|items| find(items, path)) {
            Some(item) => {
                kinds.push(item.kind);
                tracks.push(Some(Track {
                    file: file.to_string(),
                    path: path.to_string(),
                }));
            }
            None => missing.push(tie.item.clone()),
        }
    }
    anyhow::ensure!(missing.is_empty(), "not at HEAD: {missing:?}");
    let mut exposure = vec![0; ties.len()];
    let mut events = Vec::new();
    let mut born = 0;
    let mut replayed = 0;
    // each commit, newest first, against its parent
    for commit in &commits {
        if commit.parent.is_none() {
            continue;
        }
        replayed += 1;
        let changes = repo.changes(commit)?;
        let by_new: HashMap<&str, &Change> = changes
            .iter()
            .filter_map(|change| change.new_path.as_deref().map(|path| (path, change)))
            .collect();
        for (index, slot) in tracks.iter_mut().enumerate() {
            let Some(track) = slot.clone() else {
                continue;
            };
            // a file the commit didn't touch held the item on both sides
            let Some(change) = by_new.get(track.file.as_str()).copied() else {
                exposure[index] += 1;
                continue;
            };
            let member = ties[index].member.as_deref();
            let event = step(repo, commit, &changes, change, &track, index, member)?;
            match event {
                Some(event) => {
                    exposure[index] += 1;
                    *slot = Some(Track {
                        file: event.old.file.clone(),
                        path: event.old.path.clone(),
                    });
                    events.push(event);
                }
                None => {
                    // born here: nothing on the parent's side was it
                    born += 1;
                    *slot = None;
                }
            }
        }
    }
    let replay = Replay {
        commits: replayed,
        head,
        ties,
        kinds,
        exposure,
        born,
        events,
    };
    // every event, a line each, and the counts
    let mut json = String::from("{\n");
    writeln!(json, "  \"commits\": {},", replay.commits)?;
    writeln!(json, "  \"head\": {:?},", replay.head)?;
    writeln!(
        json,
        "  \"ties\": {},",
        serde_json::to_string(&replay.ties)?
    )?;
    writeln!(
        json,
        "  \"kinds\": {},",
        serde_json::to_string(&replay.kinds)?
    )?;
    writeln!(
        json,
        "  \"exposure\": {},",
        serde_json::to_string(&replay.exposure)?
    )?;
    writeln!(json, "  \"born\": {},", replay.born)?;
    writeln!(json, "  \"events\": [")?;
    let lines: Vec<String> = replay
        .events
        .iter()
        .map(|event| serde_json::to_string(event).map(|line| format!("    {line}")))
        .collect::<Result<_, _>>()?;
    writeln!(json, "{}", lines.join(",\n"))?;
    writeln!(json, "  ]\n}}")?;
    std::fs::write(out.join("replay.json"), json)?;
    std::fs::write(out.join("replay.md"), report(&replay)?)?;
    println!("{}", report(&replay)?);
    Ok(())
}

/// What one commit that changed a tie's file did to its item, or `None` if the item was born
/// there
///
/// # Arguments
///
/// * `repo` - The repo
/// * `commit` - The commit
/// * `changes` - All of its changes
/// * `change` - Its change to the tie's file
/// * `track` - Where the tie's item is on the commit's side
/// * `tie` - The tie's place in `ties.toml`
/// * `member` - The member of its type the tie names, if it names one
fn step(
    repo: &mut Repo,
    commit: &Commit,
    changes: &[Change],
    change: &Change,
    track: &Track,
    tie: usize,
    member: Option<&str>,
) -> anyhow::Result<Option<Event>> {
    let new_blob = change.new_blob.clone().unwrap_or_default();
    let new_side = Side {
        file: track.file.clone(),
        path: track.path.clone(),
        blob: new_blob.clone(),
    };
    let event = |bin, attrs, public, moved_by: Option<&str>, old: Side| Event {
        tie,
        commit: commit.sha.clone(),
        subject: commit.subject.clone(),
        bin,
        attrs,
        public,
        decl: true,
        member: None,
        moved_by: moved_by.map(str::to_string),
        old,
        new: new_side.clone(),
    };
    // the item on the commit's side, or only its file's change if it doesn't parse
    let new_items: Option<Rc<Vec<Item>>> = repo.items(&new_blob)?;
    let Some(new_items) = new_items else {
        let old = Side {
            file: change
                .old_path
                .clone()
                .unwrap_or_else(|| track.file.clone()),
            path: track.path.clone(),
            blob: change.old_blob.clone().unwrap_or_default(),
        };
        return Ok(Some(event(Bin::U, false, false, None, old)));
    };
    let Some(item) = find(&new_items, &track.path).cloned() else {
        anyhow::bail!("{} lost {} at {}", commit.sha, track.path, track.file);
    };
    // the same file on the parent's side, renamed or not
    if let (Some(old_path), Some(old_blob)) = (&change.old_path, &change.old_blob) {
        let Some(old_items) = repo.items(old_blob)? else {
            let old = Side {
                file: old_path.clone(),
                path: track.path.clone(),
                blob: old_blob.clone(),
            };
            return Ok(Some(event(Bin::U, false, false, None, old)));
        };
        if let Some(old) = find(&old_items, &track.path) {
            // a renamed file breaks the tie's link, so it is a move whatever the item did
            if change.status == 'R' {
                let old = Side {
                    file: old_path.clone(),
                    path: track.path.clone(),
                    blob: old_blob.clone(),
                };
                return Ok(Some(event(Bin::M, true, true, Some("rename"), old)));
            }
            // the item on both sides: which fingerprint moved
            let (a, b) = (old.prints, item.prints);
            let bin = if a.sig != b.sig {
                Bin::S
            } else if a.body != b.body {
                Bin::T
            } else {
                Bin::F
            };
            let old_side = Side {
                file: old_path.clone(),
                path: track.path.clone(),
                blob: old_blob.clone(),
            };
            let mut found = event(
                bin,
                a.sig_attrs != b.sig_attrs,
                a.sig_pub != b.sig_pub,
                None,
                old_side,
            );
            found.decl = a.decl != b.decl;
            // the named member's tokens on each side, a member that came or went counted as moved
            found.member = member.map(|name| {
                let of = |item: &Item| {
                    item.members
                        .iter()
                        .find(|(n, _)| n == name)
                        .map(|(_, hash)| *hash)
                };
                of(old) != of(&item)
            });
            return Ok(Some(found));
        }
    }
    // not at its place: moved from somewhere the commit changed, or born
    Ok(moved_from(repo, changes, &item, &track.file)?
        .map(|(old, how)| event(Bin::M, true, true, Some(how), old)))
}

/// Whether a trigger flags a tie at an event
///
/// # Arguments
///
/// * `trigger` - The trigger's name
/// * `event` - The event
/// * `body` - Whether the tie watches the body, for the default
pub fn flags(trigger: &str, event: &Event, body: bool) -> bool {
    match (trigger, event.bin) {
        // every trigger flags a move, and a file that doesn't parse is known only as a file
        (_, Bin::M) => true,
        ("file", _) => true,
        (_, Bin::U) => false,
        ("tokens", bin) => bin != Bin::F,
        ("signature", bin) => bin == Bin::S,
        ("default", bin) => bin == Bin::S || (body && bin == Bin::T),
        ("sig+attrs", bin) => bin == Bin::S || event.attrs,
        ("sig-pub", _) => event.public,
        ("proposed", Bin::S) => body || proposed_s(event),
        ("proposed", bin) => body && bin == Bin::T,
        _ => false,
    }
}

/// Whether the proposed fingerprints flag a signature change: a tie naming a member only when
/// that member moved, and a constant or static only when its declaration did, its value being its
/// body
///
/// # Arguments
///
/// * `event` - An event in the S bin
pub fn proposed_s(event: &Event) -> bool {
    match event.member {
        Some(changed) => changed,
        None => event.decl,
    }
}

/// Every trigger the report counts, in order
pub const TRIGGERS: [&str; 7] = [
    "file",
    "tokens",
    "signature",
    "default",
    "sig+attrs",
    "sig-pub",
    "proposed",
];

/// The replay's counts as markdown
///
/// # Arguments
///
/// * `replay` - The replay
pub fn report(replay: &Replay) -> anyhow::Result<String> {
    let mut text = String::new();
    let per100 = |count: usize| count as f64 * 100.0 / replay.commits as f64;
    let sections: BTreeSet<&str> = replay.ties.iter().map(|tie| tie.doc.as_str()).collect();
    let exposure: usize = replay.exposure.iter().sum();
    writeln!(text, "# X9's replay\n")?;
    writeln!(
        text,
        "{} ties in {} sections, replayed over {} commits from `{}` by first parents. Their items \
         were on the parent's side of {} tie-commits; {} were born within the history.\n",
        replay.ties.len(),
        sections.len(),
        replay.commits,
        &replay.head[..12],
        exposure,
        replay.born
    )?;
    // each bin's count
    let mut bins: BTreeMap<Bin, usize> = BTreeMap::new();
    for event in &replay.events {
        *bins.entry(event.bin).or_default() += 1;
    }
    writeln!(
        text,
        "| Bin | Events | Per 100 commits | Share of tie-commits |"
    )?;
    writeln!(text, "|---|---:|---:|---:|")?;
    for (bin, count) in &bins {
        writeln!(
            text,
            "| {bin:?} | {count} | {:.1} | {:.2}% |",
            per100(*count),
            *count as f64 * 100.0 / exposure as f64
        )?;
    }
    // each trigger's flags, by tie and by section
    writeln!(
        text,
        "\n| Trigger | Tie flags | Per 100 commits | Section flags | Per 100 commits | Ties ever flagged |"
    )?;
    writeln!(text, "|---|---:|---:|---:|---:|---:|")?;
    for trigger in TRIGGERS {
        let flagged: Vec<&Event> = replay
            .events
            .iter()
            .filter(|event| flags(trigger, event, replay.ties[event.tie].body))
            .collect();
        let by_section: BTreeSet<(&str, &str)> = flagged
            .iter()
            .map(|event| (replay.ties[event.tie].doc.as_str(), event.commit.as_str()))
            .collect();
        let ever: BTreeSet<usize> = flagged.iter().map(|event| event.tie).collect();
        writeln!(
            text,
            "| {trigger} | {} | {:.1} | {} | {:.1} | {} |",
            flagged.len(),
            per100(flagged.len()),
            by_section.len(),
            per100(by_section.len()),
            ever.len()
        )?;
    }
    // each kind's ties and bins
    writeln!(text, "\n| Kind | Ties | Tie-commits | F | T | S | M | U |")?;
    writeln!(text, "|---|---:|---:|---:|---:|---:|---:|---:|")?;
    let mut kinds: BTreeMap<Kind, (usize, usize, BTreeMap<Bin, usize>)> = BTreeMap::new();
    for (index, kind) in replay.kinds.iter().enumerate() {
        let entry = kinds.entry(*kind).or_default();
        entry.0 += 1;
        entry.1 += replay.exposure[index];
    }
    for event in &replay.events {
        *kinds
            .entry(replay.kinds[event.tie])
            .or_default()
            .2
            .entry(event.bin)
            .or_default() += 1;
    }
    for (kind, (count, exposed, bins)) in &kinds {
        let bin = |b| bins.get(&b).copied().unwrap_or_default();
        writeln!(
            text,
            "| {} | {count} | {exposed} | {} | {} | {} | {} | {} |",
            kind.name(),
            bin(Bin::F),
            bin(Bin::T),
            bin(Bin::S),
            bin(Bin::M),
            bin(Bin::U)
        )?;
    }
    // how the moves were found
    let mut moved: BTreeMap<&str, usize> = BTreeMap::new();
    for event in &replay.events {
        if let Some(how) = &event.moved_by {
            *moved.entry(how.as_str()).or_default() += 1;
        }
    }
    writeln!(text, "\nMoves found by: {moved:?}")?;
    // the ties that watch the body, and how their bins fell
    let body_ties = replay.ties.iter().filter(|tie| tie.body).count();
    let mut body_bins: BTreeMap<Bin, usize> = BTreeMap::new();
    for event in replay
        .events
        .iter()
        .filter(|event| replay.ties[event.tie].body)
    {
        *body_bins.entry(event.bin).or_default() += 1;
    }
    writeln!(
        text,
        "\n{body_ties} ties watch the body; their events: {body_bins:?}"
    )?;
    Ok(text)
}
