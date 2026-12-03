//! The ties X9's docs suggest: each name of code they mention, resolved against HEAD's items
//!
//! Its output is only a start. Each candidate is read in its section by hand and kept, dropped
//! or settled, and what is kept is `ties.toml`.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::path::Path;

use crate::docs::{self, Mention};
use crate::git::{Repo, git};
use crate::items::Kind;
use crate::paths;

/// One item of HEAD, as names are matched to it
#[derive(Debug, Clone)]
pub struct Indexed {
    /// Its file
    pub file: String,
    /// Its path within the file
    pub path: String,
    /// Its kind
    pub kind: Kind,
    /// Its crate path's segments, such as `reef`, `outline`, `rust`, `Rust`, `items`
    pub full: Vec<String>,
}

impl Indexed {
    /// Its `code:` link, its file and its path in it
    pub fn link(&self) -> String {
        if self.path.is_empty() {
            self.file.clone()
        } else {
            format!("{}::{}", self.file, self.path)
        }
    }
}

/// What a mention resolved to
#[derive(Debug)]
pub enum Resolved {
    /// Not a name of code, such as a command or a plain word
    Skipped,
    /// No item has it
    Unknown,
    /// Exactly one item, and how it was found
    One(Indexed, &'static str),
    /// Several items
    Many(Vec<Indexed>),
}

/// Every item of every Rust file at HEAD in `crates/`, `central/` and `xtask/`
///
/// # Arguments
///
/// * `repo` - The repo
pub fn index(repo: &mut Repo) -> anyhow::Result<Vec<Indexed>> {
    // each tracked Rust file and its blob at HEAD
    let listing = git(
        &repo.root,
        &["ls-tree", "-r", "HEAD", "--", "crates", "central", "xtask"],
    )?;
    let root = repo.root.clone();
    let mut found = Vec::new();
    for line in listing.lines() {
        let Some((meta, file)) = line.split_once('\t') else {
            continue;
        };
        if !file.ends_with(".rs") {
            continue;
        }
        let blob = meta
            .split_whitespace()
            .nth(2)
            .unwrap_or_default()
            .to_string();
        // a file outside any crate has no crate path
        let Some((crate_name, crate_dir)) = paths::crate_of(&root, file) else {
            continue;
        };
        let module = paths::module_path(&crate_dir, &crate_name, file);
        let Some(items) = repo.items(&blob)? else {
            continue;
        };
        for item in items.iter() {
            // an impl block is named by its type, which is the type's own tie
            if item.kind == Kind::Impl {
                continue;
            }
            let mut full = module.clone();
            full.extend(paths::segments(&item.plain));
            found.push(Indexed {
                file: file.to_string(),
                path: item.path.clone(),
                kind: item.kind,
                full,
            });
        }
    }
    Ok(found)
}

/// A name as written, cleaned to a path: its call parentheses, generics, macro bang and
/// leading `crate::` taken off
///
/// # Arguments
///
/// * `name` - The name
fn clean(name: &str) -> (String, bool) {
    let mut name = name
        .trim()
        .trim_start_matches('&')
        .trim_start_matches("mut ")
        .to_string();
    // a call's parentheses say it is a fn
    let called = name.contains('(');
    if let Some(at) = name.find('(') {
        name.truncate(at);
    }
    // generics after a name are dropped, a `<T as Trait>::m` kept
    if !name.starts_with('<') {
        let mut out = String::new();
        let mut depth = 0;
        for c in name.chars() {
            match c {
                '<' => depth += 1,
                '>' if depth > 0 => depth -= 1,
                _ if depth == 0 => out.push(c),
                _ => {}
            }
        }
        name = out;
    }
    let name = name
        .trim_end_matches('!')
        .trim_end_matches("::")
        .to_string();
    let name = ["crate::", "self::", "super::"]
        .iter()
        .fold(name, |name, lead| {
            name.strip_prefix(lead).map(str::to_string).unwrap_or(name)
        });
    (name, called)
}

/// Whether a cleaned name is a Rust path
///
/// # Arguments
///
/// * `name` - The name
fn is_path(name: &str) -> bool {
    let plain = match name.find(">::") {
        Some(at) if name.starts_with('<') => &name[at + 3..],
        _ => name,
    };
    !plain.is_empty()
        && plain.split("::").all(|part| {
            let mut chars = part.chars();
            chars
                .next()
                .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
                && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
        })
}

/// Whether a one-segment name is likely code rather than a word or a command: CamelCase,
/// ALL_CAPS, snake_case with an underscore, or written as a call
///
/// # Arguments
///
/// * `name` - The name
/// * `called` - Whether it was written with parentheses
fn is_code_word(name: &str, called: bool) -> bool {
    let upper = name.chars().next().is_some_and(|c| c.is_ascii_uppercase());
    let lower = name.chars().any(|c| c.is_ascii_lowercase());
    // CamelCase or ALL_CAPS
    if upper && (lower || name.len() > 1) {
        return true;
    }
    called || name.contains('_')
}

/// Resolves a file path as written, `./` and `../` taken off, to the one file or directory
/// module it ends
///
/// # Arguments
///
/// * `written` - The path as written
/// * `files` - Every indexed file
fn resolve_file(written: &str, files: &BTreeSet<String>) -> Vec<String> {
    let mut path = written.trim();
    while let Some(rest) = path.strip_prefix("../").or_else(|| path.strip_prefix("./")) {
        path = rest;
    }
    let path = path.trim_end_matches('/');
    // a file, or a directory's module file
    let tries: Vec<String> = if path.ends_with(".rs") {
        vec![path.to_string()]
    } else {
        ["mod.rs", "lib.rs", "src/lib.rs", "src/main.rs"]
            .iter()
            .map(|file| format!("{path}/{file}"))
            .collect()
    };
    for try_path in tries {
        let ends = format!("/{try_path}");
        let hits: Vec<String> = files
            .iter()
            .filter(|file| **file == try_path || file.ends_with(&ends))
            .cloned()
            .collect();
        if !hits.is_empty() {
            return hits;
        }
    }
    Vec::new()
}

/// Resolves one mention against HEAD's items
///
/// # Arguments
///
/// * `name` - The name as written
/// * `index` - HEAD's items
/// * `files` - HEAD's Rust files
pub fn resolve(name: &str, index: &[Indexed], files: &BTreeSet<String>) -> Resolved {
    let written = name.trim();
    // a path to a file, perhaps with an item after it
    if written.contains('/') || written.ends_with(".rs") {
        if written.contains(' ') {
            return Resolved::Skipped;
        }
        let (file, inner) = paths::split_link(written);
        let hits = resolve_file(file, files);
        let wanted: Vec<Indexed> = hits
            .iter()
            .flat_map(|hit| {
                index.iter().filter(move |item| {
                    item.file == *hit
                        && (item.path == inner || (inner.is_empty() && item.kind == Kind::File))
                })
            })
            .cloned()
            .collect();
        return match wanted.len() {
            0 if hits.is_empty() => Resolved::Unknown,
            0 => Resolved::Unknown,
            1 => Resolved::One(wanted[0].clone(), "file"),
            _ => Resolved::Many(wanted),
        };
    }
    // a Rust path, if it looks like one
    let (cleaned, called) = clean(written);
    if !is_path(&cleaned) {
        return Resolved::Skipped;
    }
    let segments = paths::segments(&cleaned);
    if segments.len() == 1 && !is_code_word(&segments[0], called) {
        return Resolved::Skipped;
    }
    let found = |segments: &[String]| -> Vec<Indexed> {
        index
            .iter()
            .filter(|item| item.kind != Kind::File && paths::matches(segments, &item.full))
            .cloned()
            .collect()
    };
    let hits = found(&segments);
    match hits.len() {
        1 => return Resolved::One(hits[0].clone(), "path"),
        n if n > 1 => return Resolved::Many(hits),
        _ => {}
    }
    // a variant or a field is its type's
    if segments.len() > 1 {
        let owner = found(&segments[..segments.len() - 1]);
        let types: Vec<Indexed> = owner
            .into_iter()
            .filter(|item| matches!(item.kind, Kind::Enum | Kind::Struct))
            .collect();
        if types.len() == 1 {
            return Resolved::One(types[0].clone(), "member");
        }
    }
    Resolved::Unknown
}

/// A line shortened to `max` characters
///
/// # Arguments
///
/// * `line` - The line
/// * `max` - The most characters kept
fn short(line: &str, max: usize) -> String {
    let line = line.trim();
    if line.chars().count() <= max {
        line.to_string()
    } else {
        format!("{}…", line.chars().take(max).collect::<String>())
    }
}

/// Writes the candidates of every doc X9 reads to `runs/candidates.toml`, and the names that
/// resolved to nothing to `runs/unresolved.txt`
///
/// # Arguments
///
/// * `repo` - The repo
/// * `out` - The directory to write them in
pub fn run(repo: &mut Repo, out: &Path) -> anyhow::Result<()> {
    // HEAD's items and files
    let index = index(repo)?;
    let files: BTreeSet<String> = index.iter().map(|item| item.file.clone()).collect();
    // every mention of every section of every doc
    let mut mentions: Vec<Mention> = Vec::new();
    for (file, doc) in docs::doc_files(&repo.root)? {
        let text = std::fs::read_to_string(repo.root.join(&file))?;
        for section in docs::sections(&doc, &text) {
            mentions.extend(docs::mentions(&section));
        }
    }
    // each mention resolved, one tie per section and item
    let mut ties: BTreeMap<(String, String), (Indexed, &'static str, String, String)> =
        BTreeMap::new();
    let mut many: BTreeMap<(String, String), (Vec<Indexed>, String)> = BTreeMap::new();
    let mut unknown: BTreeMap<String, u32> = BTreeMap::new();
    let mut skipped = 0;
    for mention in &mentions {
        match resolve(&mention.name, &index, &files) {
            Resolved::Skipped => skipped += 1,
            Resolved::Unknown => *unknown.entry(mention.name.clone()).or_default() += 1,
            Resolved::One(item, how) => {
                ties.entry((mention.doc.clone(), item.link())).or_insert((
                    item,
                    how,
                    mention.name.clone(),
                    mention.line.clone(),
                ));
            }
            Resolved::Many(items) => {
                many.entry((mention.doc.clone(), mention.name.clone()))
                    .or_insert((items, mention.line.clone()));
            }
        }
    }
    // the candidates, a line each, with what they matched and the line they are on
    let mut text = String::new();
    writeln!(
        text,
        "# X9's tie candidates, resolved against HEAD's items by `x9-ties candidates`"
    )?;
    writeln!(
        text,
        "# {} mentions: {} not code, {} unresolved, {} ambiguous, {} ties",
        mentions.len(),
        skipped,
        unknown.values().sum::<u32>(),
        many.len(),
        ties.len()
    )?;
    writeln!(text, "ties = [")?;
    for ((doc, link), (item, how, name, line)) in &ties {
        writeln!(
            text,
            "  {{ doc = {doc:?}, item = {link:?}, name = {name:?} }}, # {} by {how} | {}",
            item.kind.name(),
            short(line, 100)
        )?;
    }
    writeln!(text, "]")?;
    writeln!(text, "\n# Ambiguous: each name and the items it could be")?;
    for ((doc, name), (items, line)) in &many {
        writeln!(text, "# {doc} `{name}` | {}", short(line, 100))?;
        for item in items.iter().take(8) {
            writeln!(text, "#   {} ({})", item.link(), item.kind.name())?;
        }
        if items.len() > 8 {
            writeln!(text, "#   … {} more", items.len() - 8)?;
        }
    }
    std::fs::write(out.join("candidates.toml"), text)?;
    // the names nothing had, most mentioned first
    let mut unknown: Vec<(String, u32)> = unknown.into_iter().collect();
    unknown.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    let listing: String = unknown
        .iter()
        .map(|(name, count)| format!("{count}\t{name}\n"))
        .collect();
    std::fs::write(out.join("unresolved.txt"), listing)?;
    println!(
        "{} mentions: {} not code, {} unresolved, {} ambiguous, {} ties",
        mentions.len(),
        skipped,
        unknown.iter().map(|(_, count)| count).sum::<u32>(),
        many.len(),
        ties.len()
    );
    Ok(())
}
