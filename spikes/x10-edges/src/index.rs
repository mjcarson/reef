//! A repo's Rust code at one commit, read with tree-sitter: every file's facts, every item named
//! by its crate path and its link, and the maps resolution looks names up in
//!
//! A file's facts are kept by its blob, so an index after a commit parses only the blobs it
//! changed.

use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::rc::Rc;
use std::time::Instant;

use x9_ties::git::git;
use x9_ties::paths;

use crate::facts::{self, FileFacts, ItemKind, RawItem};

/// An item's index among all of a repo's items
pub type ItemId = usize;

/// One Rust file of the repo
#[derive(Debug, Clone)]
pub struct File {
    /// Its path from the repo's root
    pub path: String,
    /// Its blob
    pub blob: String,
    /// Its crate's name, `-` read as `_`
    pub krate: String,
    /// Its module's path in its crate, the crate's name first
    pub module: Vec<String>,
    /// What the parse found in it
    pub facts: Rc<FileFacts>,
    /// The id of its first item; the rest follow in order
    pub first_item: ItemId,
}

/// One item of the repo
#[derive(Debug, Clone)]
pub struct Item {
    /// The file it is in
    pub file: usize,
    /// Its index among its file's items
    pub local: usize,
    /// Its path in its crate, such as `reef::outline::rust::Rust::items`
    pub crate_path: Vec<String>,
    /// Its link, its file and its path in it, such as
    /// `crates/reef/src/outline/rust.rs::<Rust as Grammar>::items`
    pub link: String,
}

/// A repo's code at one commit
pub struct Index {
    /// Its files
    pub files: Vec<File>,
    /// Its items, file by file
    pub items: Vec<Item>,
    /// Its items by their names
    pub by_name: HashMap<String, Vec<ItemId>>,
    /// Its items by their links
    pub by_link: HashMap<String, ItemId>,
    /// Its files by their paths
    pub by_path: HashMap<String, usize>,
    /// Its crates' names
    pub crates: HashSet<String>,
}

/// How long building an index took
#[derive(Debug, Clone, Copy, Default)]
pub struct Timing {
    /// Milliseconds spent parsing
    pub parse_ms: f64,
    /// Milliseconds spent naming items and building the maps
    pub build_ms: f64,
    /// How many files were parsed, rather than taken from the cache
    pub parsed: usize,
}

/// Each blob's facts, parsed once
#[derive(Default)]
pub struct Cache {
    /// The facts by blob id
    pub facts: HashMap<String, Rc<FileFacts>>,
    /// Each file's crate name and directory, by its directory
    crates: HashMap<String, Option<(String, String)>>,
}

impl Cache {
    /// A file's crate name and directory, from the nearest `Cargo.toml` above it
    ///
    /// # Arguments
    ///
    /// * `root` - The repo's root
    /// * `file` - The file's path from the root
    fn crate_of(&mut self, root: &Path, file: &str) -> Option<(String, String)> {
        let dir = Path::new(file)
            .parent()
            .map(|dir| dir.to_string_lossy().into_owned())
            .unwrap_or_default();
        self.crates
            .entry(dir)
            .or_insert_with(|| paths::crate_of(root, file))
            .clone()
    }
}

/// The Rust files a repo's tree holds at a commit, with their blobs, under the prefixes given
///
/// # Arguments
///
/// * `root` - The repo's root
/// * `rev` - The commit
/// * `prefixes` - The directories to keep, or none for every file
pub fn tree_files(root: &Path, rev: &str, prefixes: &[String]) -> anyhow::Result<Vec<(String, String)>> {
    // git's listing of the tree, a line a file
    let listing = git(root, &["ls-tree", "-r", rev])?;
    let mut files = Vec::new();
    for line in listing.lines() {
        // `<mode> blob <id>\t<path>`
        let Some((meta, path)) = line.split_once('\t') else {
            continue;
        };
        let mut parts = meta.split_whitespace();
        let (_, kind, blob) = (parts.next(), parts.next(), parts.next());
        if kind != Some("blob") || !path.ends_with(".rs") {
            continue;
        }
        if !prefixes.is_empty() && !prefixes.iter().any(|prefix| path.starts_with(prefix.as_str())) {
            continue;
        }
        if let Some(blob) = blob {
            files.push((path.to_string(), blob.to_string()));
        }
    }
    Ok(files)
}

impl Index {
    /// Builds the index of a tree's files, parsing only the blobs the cache lacks
    ///
    /// # Arguments
    ///
    /// * `root` - The repo's root
    /// * `files` - Each file's path and blob
    /// * `cache` - The facts parsed already
    /// * `read` - Reads a blob's text
    pub fn build(
        root: &Path,
        files: &[(String, String)],
        cache: &mut Cache,
        read: &mut dyn FnMut(&str) -> anyhow::Result<Option<String>>,
    ) -> anyhow::Result<(Index, Timing)> {
        let mut timing = Timing::default();
        // parse each blob the cache lacks
        let started = Instant::now();
        for (_, blob) in files {
            if cache.facts.contains_key(blob) {
                continue;
            }
            let text = read(blob)?.unwrap_or_default();
            cache
                .facts
                .insert(blob.clone(), Rc::new(facts::read(&text)));
            timing.parsed += 1;
        }
        timing.parse_ms = started.elapsed().as_secs_f64() * 1e3;
        // name each file's items in its crate
        let started = Instant::now();
        let mut index = Index {
            files: Vec::new(),
            items: Vec::new(),
            by_name: HashMap::new(),
            by_link: HashMap::new(),
            by_path: HashMap::new(),
            crates: HashSet::new(),
        };
        for (path, blob) in files {
            let Some((krate, crate_dir)) = cache.crate_of(root, path) else {
                continue;
            };
            let module = paths::module_path(&crate_dir, &krate, path);
            index.crates.insert(module[0].clone());
            index.crates.insert(krate.clone());
            let facts = cache.facts[blob].clone();
            let file = index.files.len();
            let first_item = index.items.len();
            let mut seen: HashMap<String, u32> = HashMap::new();
            for (local, raw) in facts.items.iter().enumerate() {
                let crate_path = crate_path(&module, raw);
                // a second item at the same link is told apart by its order
                let mut link = format!("{path}::{}", link_path(raw));
                let count = seen.entry(link.clone()).or_default();
                if *count > 0 {
                    link = format!("{link}#{count}");
                }
                *count += 1;
                let id = index.items.len();
                index.by_name.entry(raw.name.clone()).or_default().push(id);
                index.by_link.insert(link.clone(), id);
                index.items.push(Item {
                    file,
                    local,
                    crate_path,
                    link,
                });
            }
            index.by_path.insert(path.clone(), file);
            index.files.push(File {
                path: path.clone(),
                blob: blob.clone(),
                krate,
                module,
                facts,
                first_item,
            });
        }
        timing.build_ms = started.elapsed().as_secs_f64() * 1e3;
        Ok((index, timing))
    }

    /// An item's facts
    ///
    /// # Arguments
    ///
    /// * `id` - The item
    pub fn raw(&self, id: ItemId) -> &RawItem {
        let item = &self.items[id];
        &self.files[item.file].facts.items[item.local]
    }

    /// The id of a file's item by its index among the file's items
    ///
    /// # Arguments
    ///
    /// * `file` - The file
    /// * `local` - The item's index in it
    pub fn item_of(&self, file: usize, local: usize) -> ItemId {
        self.files[file].first_item + local
    }

    /// The innermost item of a file whose name is on a line, preferring a fn
    ///
    /// # Arguments
    ///
    /// * `file` - The file
    /// * `line` - The 0-based line of the item's name
    pub fn item_named_at(&self, file: usize, line: u32) -> Option<ItemId> {
        let facts = &self.files[file].facts;
        let mut found = None;
        for (local, raw) in facts.items.iter().enumerate() {
            if raw.name_line == line {
                found = Some(self.item_of(file, local));
                if raw.kind == ItemKind::Fn {
                    break;
                }
            }
        }
        found
    }

    /// The module path, crate name first, that a file's inline modules give a scope
    ///
    /// # Arguments
    ///
    /// * `file` - The file
    /// * `inline` - The inline modules within it
    pub fn module_of(&self, file: usize, inline: &[String]) -> Vec<String> {
        let mut module = self.files[file].module.clone();
        module.extend(inline.iter().cloned());
        module
    }
}

/// An item's path in its crate: its file's module, its inline modules, its owner and its name
///
/// # Arguments
///
/// * `module` - Its file's module path
/// * `raw` - The item
fn crate_path(module: &[String], raw: &RawItem) -> Vec<String> {
    let mut path = module.to_vec();
    path.extend(raw.module.iter().cloned());
    if let Some(owner) = &raw.owner {
        path.push(owner.clone());
    }
    path.push(raw.name.clone());
    path
}

/// An item's path within its file, as a link writes it: `<T as Trait>::m` for a trait's method
/// on a type, `T::m` for an inherent one or a trait's own
///
/// # Arguments
///
/// * `raw` - The item
fn link_path(raw: &RawItem) -> String {
    let mut parts: Vec<String> = raw.module.clone();
    match (&raw.owner, &raw.via) {
        (Some(owner), Some(via)) => parts.push(format!("<{owner} as {}>", via.join("::"))),
        (Some(owner), None) => parts.push(owner.clone()),
        (None, _) => {}
    }
    parts.push(raw.name.clone());
    parts.join("::")
}
