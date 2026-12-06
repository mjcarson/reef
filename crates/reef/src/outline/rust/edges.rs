//! A commit's edges between its Rust items (C192): each file's facts kept in a cache by blob,
//! every reference resolved, or only those a commit could have changed, and each file's edges
//! out of its items built from what they resolved to
//!
//! - **Kept between ingests**, in the repo's git dir: each blob's facts, so a commit parses only
//!   its changed blobs, and each commit's resolution, so the next commit resolves again only
//!   what it could have changed.
//! - **What a commit could change.** Against its first parent's resolution, a commit's changed
//!   files are those whose blob or module changed, and their names are those of their items,
//!   fields, `use` lines and `mod` lines, before and after. A reference resolves again where its
//!   file changed, where a name it writes is one of those, or where one its item reads its
//!   types through is: its owner, trait, bounds, signature and locals. X10's rule, a callee's
//!   name, missed a field's type changed and a re-export moved.
//! - **Everything again** with no parent resolution kept, a manifest changed, or after 32
//!   commits resolved in part, so no drift outlives a few days.
//! - **Edges from outcomes.** A call left with one fn is a call edge, one left with several a
//!   maybe edge to each; a type, a struct built, a value or a ctor one item names is a use; an
//!   impl's trait and an impl's member as the trait's are implements; and each item contains
//!   what is declared in it, each file's module the modules of the files below it. An edge to an
//!   item declared in a body lands on the item around it, and an item's edges to itself are
//!   dropped.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::rc::Rc;

use reef_api::code::{CodeEdge, CodeFile, EDGES_VERSION, EdgeKind};
use serde::{Deserialize, Serialize};

use super::facts::{Facts, Recv, Ref, RefKind, TypeExpr};
use super::reach;
use super::resolve::{Index, IndexFile, ItemId, Outcome, Resolver};
use crate::outline::{EdgeInputs, Edges, FileEdges, edge_set};
use reef_api::outline::ItemKind;

/// The version of the facts the walk keeps for a blob, which keys their cache
pub const FACTS_VERSION: u32 = 1;

/// The version of a commit's resolution the cache keeps
const RESOLUTION_VERSION: u32 = 2;

/// How many commits in a row resolve in part before one resolves everything again
const CHAIN_MAX: u32 = 32;

/// How many commits' resolutions the cache keeps
const RESOLVED_KEPT: usize = 8;

/// The most text a blob's facts are read from, as a blob's text is kept
const TEXT_MAX: usize = reef_api::code::CODE_TEXT_MAX;

/// What one reference resolved to, kept for the next commit: the items, by their file among the
/// resolution's paths and their index among its facts' items
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
enum Kept {
    /// Nothing of the repo's
    None,
    /// The repo's items it names
    Items(Vec<(u32, u32)>),
    /// The tuple structs or variants a call built
    Ctor(Vec<(u32, u32)>),
}

/// One file's resolution
#[derive(Debug, Clone, Serialize, Deserialize)]
struct ResolvedFile {
    /// Its path
    path: String,
    /// Its blob
    blob: String,
    /// Its module path
    module: String,
    /// What each of its references resolved to, in the order its facts hold them
    kept: Vec<Kept>,
    /// Its edge set's id, if it has edges
    set: Option<String>,
    /// How many edges its set holds
    count: usize,
}

/// A commit's resolution, as the cache keeps it for its children
#[derive(Debug, Clone, Serialize, Deserialize)]
struct Resolution {
    /// The commit
    commit: String,
    /// Each manifest's path and blob, so a changed one resolves everything again
    manifests: Vec<(String, String)>,
    /// How many commits in a row up to this one resolved in part
    chain: u32,
    /// Each file's resolution, in path order
    files: Vec<ResolvedFile>,
}

/// The cache of a repo's Rust facts and resolutions, in its git dir
struct Cache {
    /// The directory, or none to keep nothing
    dir: Option<PathBuf>,
}

impl Cache {
    /// The path of a blob's facts
    ///
    /// # Arguments
    ///
    /// * `dir` - The cache's directory
    /// * `blob` - The blob's id
    fn facts_path(dir: &Path, blob: &str) -> PathBuf {
        let shard = blob.get(..2).unwrap_or("00");
        dir.join(format!("facts-v{FACTS_VERSION}"))
            .join(shard)
            .join(blob)
    }

    /// The directory of the commits' resolutions
    ///
    /// # Arguments
    ///
    /// * `dir` - The cache's directory
    fn resolved_dir(dir: &Path) -> PathBuf {
        dir.join(format!(
            "resolved-v{EDGES_VERSION}-{FACTS_VERSION}-{RESOLUTION_VERSION}"
        ))
    }

    /// A blob's facts kept, if the cache keeps them
    ///
    /// # Arguments
    ///
    /// * `blob` - The blob's id
    fn facts(&self, blob: &str) -> Option<Option<Facts>> {
        let dir = self.dir.as_ref()?;
        let bytes = std::fs::read(Self::facts_path(dir, blob)).ok()?;
        bincode::deserialize(&bytes).ok()
    }

    /// Keeps a blob's facts
    ///
    /// # Arguments
    ///
    /// * `blob` - The blob's id
    /// * `facts` - Its facts, or none if it doesn't parse
    fn keep_facts(&self, blob: &str, facts: &Option<Facts>) {
        if let Some(dir) = &self.dir
            && let Ok(bytes) = bincode::serialize(facts)
        {
            write_atomic(&Self::facts_path(dir, blob), &bytes);
        }
    }

    /// A commit's resolution kept, if the cache keeps it
    ///
    /// # Arguments
    ///
    /// * `commit` - The commit
    fn resolution(&self, commit: &str) -> Option<Resolution> {
        let dir = self.dir.as_ref()?;
        let bytes = std::fs::read(Self::resolved_dir(dir).join(commit)).ok()?;
        bincode::deserialize(&bytes).ok()
    }

    /// Keeps a commit's resolution, and lets go of all but the newest few
    ///
    /// # Arguments
    ///
    /// * `resolution` - The resolution
    fn keep_resolution(&self, resolution: &Resolution) {
        let Some(dir) = &self.dir else {
            return;
        };
        let resolved = Self::resolved_dir(dir);
        if let Ok(bytes) = bincode::serialize(resolution) {
            write_atomic(&resolved.join(&resolution.commit), &bytes);
        }
        // the newest kept, by when they were written
        let Ok(entries) = std::fs::read_dir(&resolved) else {
            return;
        };
        let mut kept: Vec<(std::time::SystemTime, PathBuf)> = entries
            .flatten()
            .filter_map(|entry| {
                let when = entry.metadata().ok()?.modified().ok()?;
                Some((when, entry.path()))
            })
            .collect();
        kept.sort_by_key(|entry| std::cmp::Reverse(entry.0));
        for (_, old) in kept.into_iter().skip(RESOLVED_KEPT) {
            let _ = std::fs::remove_file(old);
        }
    }

    /// Lets go of the facts of blobs no longer in the tree, once the cache holds twice its
    /// blobs
    ///
    /// # Arguments
    ///
    /// * `blobs` - The tree's blobs
    fn prune_facts(&self, blobs: &HashSet<&str>) {
        let Some(dir) = &self.dir else {
            return;
        };
        let facts = dir.join(format!("facts-v{FACTS_VERSION}"));
        let Ok(shards) = std::fs::read_dir(&facts) else {
            return;
        };
        let kept: Vec<PathBuf> = shards
            .flatten()
            .filter_map(|shard| std::fs::read_dir(shard.path()).ok())
            .flat_map(|entries| entries.flatten().map(|entry| entry.path()))
            .collect();
        if kept.len() <= blobs.len() * 2 + 64 {
            return;
        }
        for path in kept {
            let name = path
                .file_name()
                .and_then(|name| name.to_str())
                .unwrap_or("");
            if !blobs.contains(name) {
                let _ = std::fs::remove_file(path);
            }
        }
    }
}

/// Writes a file by a rename, so a reader never sees half of it
///
/// # Arguments
///
/// * `path` - The file
/// * `bytes` - What to write
fn write_atomic(path: &Path, bytes: &[u8]) {
    let Some(parent) = path.parent() else {
        return;
    };
    if std::fs::create_dir_all(parent).is_err() {
        return;
    }
    // a name of its own for each writer, then the rename
    let tmp = parent.join(format!(
        ".{}.{}",
        path.file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("tmp"),
        std::process::id()
    ));
    if std::fs::write(&tmp, bytes).is_ok() && std::fs::rename(&tmp, path).is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
}

/// A blob's facts: kept in the cache, or read and parsed, then kept
///
/// # Arguments
///
/// * `cache` - The cache
/// * `blob` - The blob's id
/// * `read` - Reads a blob by its id
/// * `parsed` - How many blobs were parsed, rather than taken from the cache
fn facts_of(
    cache: &Cache,
    blob: &str,
    read: &mut dyn FnMut(&str) -> Option<Vec<u8>>,
    parsed: &mut usize,
) -> Option<Facts> {
    if let Some(kept) = cache.facts(blob) {
        return kept;
    }
    *parsed += 1;
    // too large, not UTF-8 or not parsing, it has none
    let facts = read(blob)
        .filter(|bytes| bytes.len() <= TEXT_MAX)
        .and_then(|bytes| String::from_utf8(bytes).ok())
        .and_then(|text| super::facts_of(&text));
    cache.keep_facts(blob, &facts);
    facts
}

/// How many threads read and parse a commit's facts at most
const THREADS_MAX: usize = 8;

/// Maps each of some items on a few threads, keeping their order
///
/// # Arguments
///
/// * `items` - The items
/// * `map` - What each becomes
fn par_map<T: Sync, U: Send>(items: &[T], map: impl Fn(&T) -> U + Sync) -> Vec<U> {
    let threads = std::thread::available_parallelism()
        .map_or(1, |count| count.get())
        .clamp(1, THREADS_MAX);
    // a small batch isn't worth a thread
    if threads == 1 || items.len() < 32 {
        return items.iter().map(&map).collect();
    }
    let chunk = items.len().div_ceil(threads);
    std::thread::scope(|scope| {
        let handles: Vec<_> = items
            .chunks(chunk)
            .map(|part| scope.spawn(|| part.iter().map(&map).collect::<Vec<U>>()))
            .collect();
        handles
            .into_iter()
            .flat_map(|handle| handle.join().unwrap_or_default())
            .collect()
    })
}

/// Every file's facts: those the cache keeps read on a few threads, the rest read from their
/// blobs, parsed on a few threads, then kept
///
/// # Arguments
///
/// * `cache` - The cache
/// * `files` - The files
/// * `read` - Reads a blob by its id
/// * `parsed` - How many blobs were parsed, rather than taken from the cache
fn load_all(
    cache: &Cache,
    files: &[CodeFile],
    read: &mut dyn FnMut(&str) -> Option<Vec<u8>>,
    parsed: &mut usize,
) -> Vec<Option<Facts>> {
    // the cache's, each a blob's facts or none if it keeps nothing of it
    let mut found: Vec<Option<Option<Facts>>> = par_map(files, |file| cache.facts(&file.blob));
    // the rest read here, since a blob reader is this thread's alone, then parsed together
    let missing: Vec<usize> = (0..files.len()).filter(|at| found[*at].is_none()).collect();
    let texts: Vec<Option<String>> = missing
        .iter()
        .map(|at| {
            read(&files[*at].blob)
                .filter(|bytes| bytes.len() <= TEXT_MAX)
                .and_then(|bytes| String::from_utf8(bytes).ok())
        })
        .collect();
    let read_facts = par_map(&texts, |text| text.as_deref().and_then(super::facts_of));
    *parsed += missing.len();
    for (at, facts) in missing.into_iter().zip(read_facts) {
        cache.keep_facts(&files[at].blob, &facts);
        found[at] = Some(facts);
    }
    found.into_iter().map(Option::flatten).collect()
}

/// An item's key across two sides of a file: its kind, inline modules, owner and name, and its
/// place among the items of that key
type ItemKey = (ItemKind, Vec<String>, Option<String>, String, u32);

/// An item's key as it is counted, borrowed from its facts
type SeenKey<'a> = (ItemKind, &'a [String], Option<&'a str>, &'a str);

/// Each item's key, in the order a file's facts hold them
///
/// # Arguments
///
/// * `facts` - The file's facts
fn keys_of(facts: &Facts) -> Vec<ItemKey> {
    let mut seen: HashMap<SeenKey<'_>, u32> = HashMap::new();
    facts
        .items
        .iter()
        .map(|fact| {
            let count = seen
                .entry((
                    fact.kind,
                    fact.module.as_slice(),
                    fact.owner.as_deref(),
                    fact.name.as_str(),
                ))
                .or_default();
            *count += 1;
            (
                fact.kind,
                fact.module.clone(),
                fact.owner.clone(),
                fact.name.clone(),
                *count,
            )
        })
        .collect()
}

/// Whether an item reads the same to a resolver on both sides: its signature, fields, impl,
/// bounds and place in a trait
///
/// # Arguments
///
/// * `old` - The item before
/// * `new` - The item after
fn same_shape(old: &super::facts::Fact, new: &super::facts::Fact) -> bool {
    old.sig == new.sig
        && old.fields == new.fields
        && old.owner_written == new.owner_written
        && old.via == new.via
        && old.bounds == new.bounds
        && old.in_trait == new.in_trait
}

/// Adds an item's names, its own and its owner's, to a set
///
/// # Arguments
///
/// * `fact` - The item
/// * `names` - The names
fn add_names(fact: &super::facts::Fact, names: &mut HashSet<String>) {
    names.insert(fact.name.clone());
    if let Some(owner) = &fact.owner {
        names.insert(owner.clone());
    }
}

/// The names a file's change gives, which a reference elsewhere may resolve through: each item
/// added, removed or reshaped, with its owner, and each name a `use` or `mod` line added or
/// removed brings in; and, for a file on both sides, where each item before is after
///
/// # Arguments
///
/// * `old` - The file's facts before, if it was there
/// * `new` - Its facts after, if it is there
/// * `names` - Where the names go
fn diff_names(
    old: Option<&Facts>,
    new: Option<&Facts>,
    names: &mut HashSet<String>,
) -> Option<Vec<Option<u32>>> {
    let empty = Facts::default();
    let (before, after) = (old.unwrap_or(&empty), new.unwrap_or(&empty));
    // each item by its key, on each side
    let (old_keys, new_keys) = (keys_of(before), keys_of(after));
    let new_at: HashMap<&ItemKey, usize> = new_keys
        .iter()
        .enumerate()
        .map(|(at, key)| (key, at))
        .collect();
    let old_at: HashMap<&ItemKey, usize> = old_keys
        .iter()
        .enumerate()
        .map(|(at, key)| (key, at))
        .collect();
    // an item gone or reshaped names itself, and where each before is after
    let mut remap = Vec::with_capacity(old_keys.len());
    for (at, key) in old_keys.iter().enumerate() {
        let fact = &before.items[at];
        match new_at.get(key) {
            Some(found) => {
                if !same_shape(fact, &after.items[*found]) {
                    add_names(fact, names);
                }
                remap.push(Some(*found as u32));
            }
            None => {
                add_names(fact, names);
                remap.push(None);
            }
        }
    }
    // an item new names itself
    for (at, key) in new_keys.iter().enumerate() {
        if !old_at.contains_key(key) {
            add_names(&after.items[at], names);
        }
    }
    // a `use` or `mod` line on one side alone names what it brings in
    let old_uses: HashSet<&super::facts::UseDecl> = before.uses.iter().collect();
    let new_uses: HashSet<&super::facts::UseDecl> = after.uses.iter().collect();
    for used in old_uses.symmetric_difference(&new_uses) {
        names.insert(used.alias.clone());
    }
    let old_mods: HashSet<&String> = before.mods.iter().collect();
    let new_mods: HashSet<&String> = after.mods.iter().collect();
    names.extend(
        old_mods
            .symmetric_difference(&new_mods)
            .map(|name| (*name).clone()),
    );
    (old.is_some() && new.is_some()).then_some(remap)
}

/// Whether any name a type writes is one of a set
///
/// # Arguments
///
/// * `ty` - The type
/// * `names` - The names
fn type_hits(ty: &TypeExpr, names: &HashSet<String>) -> bool {
    match ty {
        TypeExpr::Path(path, args) => {
            path.iter().any(|part| names.contains(part))
                || args.iter().any(|arg| type_hits(arg, names))
        }
        TypeExpr::Ref(inner) | TypeExpr::Elem(inner, _) => type_hits(inner, names),
        TypeExpr::Bounds(traits) => traits.iter().flatten().any(|part| names.contains(part)),
        TypeExpr::Tuple(elements) => elements.iter().any(|one| type_hits(one, names)),
        TypeExpr::Other => false,
    }
}

/// Whether any name a value writes is one of a set
///
/// # Arguments
///
/// * `recv` - The value
/// * `names` - The names
fn recv_hits(recv: &Recv, names: &HashSet<String>) -> bool {
    match recv {
        Recv::SelfValue | Recv::Unknown => false,
        Recv::Var(name) => names.contains(name),
        Recv::Field(inner, name) | Recv::MethodCall(inner, name) => {
            names.contains(name) || recv_hits(inner, names)
        }
        Recv::PathCall(path) | Recv::Struct(path) => path.iter().any(|part| names.contains(part)),
        Recv::Try(inner) | Recv::Elem(inner, _) => recv_hits(inner, names),
    }
}

/// Which of a file's items read their types through a name of a set: their owner, trait,
/// bounds, signature or locals
///
/// # Arguments
///
/// * `facts` - The file's facts
/// * `names` - The names
fn items_hit(facts: &Facts, names: &HashSet<String>) -> Vec<bool> {
    let mut hit: Vec<bool> = facts
        .items
        .iter()
        .map(|fact| {
            fact.owner
                .as_ref()
                .is_some_and(|owner| names.contains(owner))
                || fact
                    .owner_written
                    .as_ref()
                    .is_some_and(|ty| type_hits(ty, names))
                || fact.via.iter().flatten().any(|part| names.contains(part))
                || fact
                    .bounds
                    .iter()
                    .flat_map(|(_, traits)| traits.iter().flatten())
                    .any(|part| names.contains(part))
                || fact.sig.as_ref().is_some_and(|sig| {
                    sig.ret.as_ref().is_some_and(|ret| type_hits(ret, names))
                        || sig
                            .bounds
                            .iter()
                            .flat_map(|(_, traits)| traits.iter().flatten())
                            .any(|part| names.contains(part))
                })
        })
        .collect();
    // a local's type or value is its fn's to read
    for local in &facts.locals {
        let reads = local.ty.as_ref().is_some_and(|ty| type_hits(ty, names))
            || local
                .value
                .as_ref()
                .is_some_and(|value| recv_hits(value, names));
        if reads && let Some(one) = hit.get_mut(local.from as usize) {
            *one = true;
        }
    }
    hit
}

/// Whether a reference writes a name of a set
///
/// # Arguments
///
/// * `one` - The reference
/// * `names` - The names
fn ref_hits(one: &Ref, names: &HashSet<String>) -> bool {
    one.path.iter().any(|part| names.contains(part))
        || one.recv.as_ref().is_some_and(|recv| recv_hits(recv, names))
}

/// What a file holds as the index reads it, with its blob and its facts
struct Loaded {
    /// The file
    file: CodeFile,
    /// Its facts, none if it doesn't parse
    facts: Rc<Facts>,
}

/// Resolves a commit's edges between its Rust items
///
/// # Arguments
///
/// * `inputs` - The commit, its files, its manifests and how to read its blobs
/// * `cache_dir` - Where facts and resolutions are kept between ingests, if anywhere
pub fn edges(inputs: EdgeInputs<'_>, cache_dir: Option<&Path>) -> anyhow::Result<Edges> {
    let EdgeInputs {
        commit,
        parents,
        files,
        tree,
        read,
    } = inputs;
    // a manifest names a package and its dependencies
    let manifests: BTreeMap<&String, &String> = tree
        .iter()
        .filter(|(path, _)| *path == "Cargo.toml" || path.ends_with("/Cargo.toml"))
        .collect();
    let cache = Cache {
        dir: cache_dir.map(Path::to_path_buf),
    };
    let mut parsed = 0;
    // each file's facts, from the cache or parsed
    let loaded: Vec<Loaded> = load_all(&cache, files, read, &mut parsed)
        .into_iter()
        .zip(files)
        .map(|(facts, file)| Loaded {
            file: file.clone(),
            facts: Rc::new(facts.unwrap_or_default()),
        })
        .collect();
    // each manifest's text, and each file's crate and what it can use
    let mut texts: BTreeMap<String, String> = BTreeMap::new();
    let mut manifest_keys: Vec<(String, String)> = Vec::new();
    for (path, blob) in &manifests {
        manifest_keys.push(((*path).clone(), (*blob).clone()));
        if let Some(text) = read(blob).and_then(|bytes| String::from_utf8(bytes).ok()) {
            texts.insert((*path).clone(), text);
        }
    }
    let modules: Vec<(String, String)> = loaded
        .iter()
        .map(|one| (one.file.path.clone(), one.file.module.clone()))
        .collect();
    let crates = reach::crates(&modules, &texts);
    // the parent's resolution, if the cache keeps it and its manifests are these
    let before = parents
        .first()
        .and_then(|parent| cache.resolution(parent))
        .filter(|before| before.manifests == manifest_keys && before.chain < CHAIN_MAX);
    // the index and the resolver over every file
    let index = Index::build(
        loaded
            .iter()
            .map(|one| IndexFile {
                path: one.file.path.clone(),
                module: one.file.module.clone(),
                krate: crates.of.get(&one.file.path).copied().unwrap_or(0),
                facts: one.facts.clone(),
            })
            .collect(),
        crates.reach,
    );
    let resolver = Resolver::new(&index);
    // what changed since the parent, and the names it changed
    let plan = before
        .as_ref()
        .map(|before| changes(before, &loaded, &cache, read, &mut parsed));
    // resolve each file's references, or keep the parent's where nothing they read changed
    let paths: Vec<&str> = loaded.iter().map(|one| one.file.path.as_str()).collect();
    let by_path: HashMap<&str, u32> = paths
        .iter()
        .enumerate()
        .map(|(at, path)| (*path, at as u32))
        .collect();
    let mut resolved_files = Vec::with_capacity(loaded.len());
    let mut outcomes: Vec<Vec<Kept>> = Vec::with_capacity(loaded.len());
    let (mut refs, mut resolved) = (0, 0);
    let mut dirty: Vec<bool> = Vec::with_capacity(loaded.len());
    for (at, one) in loaded.iter().enumerate() {
        let facts = &one.facts;
        refs += facts.refs.len();
        // the parent's outcomes for this file, if it is unchanged since
        let kept_before = match (&plan, &before) {
            (Some(plan), Some(before)) if !plan.changed.contains(&one.file.path) => plan
                .before_files
                .get(&one.file.path)
                .map(|found| (&before.files[*found], plan)),
            _ => None,
        };
        let mut file_kept = Vec::with_capacity(facts.refs.len());
        let mut file_dirty = kept_before.is_none();
        let hit = kept_before
            .as_ref()
            .map(|(_, plan)| items_hit(facts, &plan.names));
        for (number, one_ref) in facts.refs.iter().enumerate() {
            // the parent's outcome stands where nothing the reference reads changed
            if let (Some((before_file, plan)), Some(hit)) = (&kept_before, &hit)
                && !hit.get(one_ref.from as usize).copied().unwrap_or(true)
                && !ref_hits(one_ref, &plan.names)
                && let Some(old) = before_file.kept.get(number)
                && let Some(moved) = carry(old, plan, &by_path)
            {
                file_kept.push(moved);
                continue;
            }
            resolved += 1;
            let outcome = keep(&resolver.reference(at, one_ref), &index);
            // a file whose outcomes all stand keeps its edge set
            if let Some((before_file, plan)) = &kept_before {
                let old = before_file
                    .kept
                    .get(number)
                    .and_then(|old| carry(old, plan, &by_path));
                if old.as_ref() != Some(&outcome) {
                    file_dirty = true;
                }
            }
            file_kept.push(outcome);
        }
        // and none of whose targets is in a changed file, whose names may have moved
        if let Some(plan) = &plan
            && !file_dirty
        {
            file_dirty = file_kept
                .iter()
                .any(|kept| targets_changed(kept, &paths, &plan.changed));
        }
        let parent_moved = plan
            .as_ref()
            .is_some_and(|plan| plan.parents.contains(&one.file.module));
        dirty.push(file_dirty || parent_moved);
        outcomes.push(file_kept);
    }
    // each file's edges out, its set's id the parent's where nothing in it changed
    let children = child_modules(&loaded);
    let mut out = Vec::with_capacity(loaded.len());
    for (at, one) in loaded.iter().enumerate() {
        // a clean file keeps its parent's set, which needn't be built again
        let old = match (&plan, &before) {
            (Some(plan), Some(before)) if !dirty[at] => plan
                .before_files
                .get(&one.file.path)
                .map(|found| &before.files[*found]),
            _ => None,
        };
        let (set, count, edges) = match old {
            Some(old) => (old.set.clone(), old.count, None),
            None => {
                let edges = file_edges(at, &loaded, &outcomes[at], &children);
                match edges.is_empty() {
                    true => (None, 0, None),
                    false => {
                        let set = edge_set(edges);
                        (Some(set.id), set.edges.len(), Some(set.edges))
                    }
                }
            }
        };
        resolved_files.push(ResolvedFile {
            path: one.file.path.clone(),
            blob: one.file.blob.clone(),
            module: one.file.module.clone(),
            kept: std::mem::take(&mut outcomes[at]),
            set: set.clone(),
            count,
        });
        if let Some(id) = set {
            out.push(FileEdges {
                path: one.file.path.clone(),
                id,
                count,
                edges,
            });
        }
    }
    // kept for the next commit, with the cache pruned to this tree
    let whole = plan.is_none();
    cache.keep_resolution(&Resolution {
        commit: commit.to_string(),
        manifests: manifest_keys,
        chain: if whole {
            0
        } else {
            before.as_ref().map_or(0, |before| before.chain + 1)
        },
        files: resolved_files,
    });
    let blobs: HashSet<&str> = files.iter().map(|file| file.blob.as_str()).collect();
    cache.prune_facts(&blobs);
    Ok(Edges {
        files: out,
        refs,
        resolved,
        parsed,
        whole,
    })
}

/// What changed since a parent's resolution
struct Changes {
    /// The paths of the files whose blob or module changed, or that are new
    changed: HashSet<String>,
    /// The names the changed files' changes give
    names: HashSet<String>,
    /// The parent's files by their paths, by their index in its resolution
    before_files: HashMap<String, usize>,
    /// The parent's paths, by their index in its resolution, for its outcomes' targets
    before_paths: Vec<String>,
    /// The module paths that gained or lost a file's module below them
    parents: HashSet<String>,
    /// Where each item of a changed file before is after, by the file's path, for a file whose
    /// module stands
    remap: HashMap<String, Vec<Option<u32>>>,
}

/// What changed between a parent's resolution and a commit's files
///
/// # Arguments
///
/// * `before` - The parent's resolution
/// * `loaded` - The commit's files, with their facts
/// * `cache` - The cache, for the old blobs' facts
/// * `read` - Reads a blob by its id
/// * `parsed` - How many blobs were parsed
fn changes(
    before: &Resolution,
    loaded: &[Loaded],
    cache: &Cache,
    read: &mut dyn FnMut(&str) -> Option<Vec<u8>>,
    parsed: &mut usize,
) -> Changes {
    let before_files: HashMap<String, usize> = before
        .files
        .iter()
        .enumerate()
        .map(|(at, file)| (file.path.clone(), at))
        .collect();
    let mut changes = Changes {
        changed: HashSet::new(),
        names: HashSet::new(),
        before_paths: before.files.iter().map(|file| file.path.clone()).collect(),
        before_files,
        parents: HashSet::new(),
        remap: HashMap::new(),
    };
    let mut seen: HashSet<&str> = HashSet::new();
    // each file new or changed, by what its change gives
    for one in loaded {
        seen.insert(one.file.path.as_str());
        let old = changes
            .before_files
            .get(&one.file.path)
            .map(|at| &before.files[*at]);
        let same =
            old.is_some_and(|old| old.blob == one.file.blob && old.module == one.file.module);
        if same {
            continue;
        }
        changes.changed.insert(one.file.path.clone());
        match old {
            // a file whose module stands names only what its change gives
            Some(old) if old.module == one.file.module => {
                let facts = facts_of(cache, &old.blob, read, parsed);
                if let Some(remap) =
                    diff_names(facts.as_ref(), Some(&one.facts), &mut changes.names)
                {
                    changes.remap.insert(one.file.path.clone(), remap);
                }
            }
            // one new, or moved to another module, names everything it holds, on both sides
            _ => {
                diff_names(None, Some(&one.facts), &mut changes.names);
                add_module(&one.file.module, &mut changes);
                if let Some(old) = old {
                    if let Some(facts) = facts_of(cache, &old.blob, read, parsed) {
                        diff_names(Some(&facts), None, &mut changes.names);
                    }
                    add_module(&old.module, &mut changes);
                }
            }
        }
    }
    // and each file gone, everything it held
    for old in &before.files {
        if seen.contains(old.path.as_str()) {
            continue;
        }
        if let Some(facts) = facts_of(cache, &old.blob, read, parsed) {
            diff_names(Some(&facts), None, &mut changes.names);
        }
        add_module(&old.module, &mut changes);
    }
    changes.names.remove("");
    changes
}

/// Adds a changed file's module: its last name to the names, and its parent to the modules
/// whose children changed
///
/// # Arguments
///
/// * `module` - The module path
/// * `changes` - What changed
fn add_module(module: &str, changes: &mut Changes) {
    match module.rsplit_once("::") {
        Some((parent, last)) => {
            changes.names.insert(last.to_string());
            changes.parents.insert(parent.to_string());
        }
        None => {
            changes.names.insert(module.to_string());
        }
    }
}

/// A parent's outcome carried to this commit, its targets found by their files' paths and, in
/// a changed file, by their keys, or `None` if one is gone
///
/// # Arguments
///
/// * `old` - The parent's outcome
/// * `changes` - What changed since the parent
/// * `by_path` - This commit's files' indexes, by path
fn carry(old: &Kept, changes: &Changes, by_path: &HashMap<&str, u32>) -> Option<Kept> {
    let moved = |targets: &[(u32, u32)]| -> Option<Vec<(u32, u32)>> {
        targets
            .iter()
            .map(|(file, local)| {
                let path = changes.before_paths.get(*file as usize)?;
                // an item of a changed file is where it is now, if it is still there
                let local = if changes.changed.contains(path) {
                    changes
                        .remap
                        .get(path)?
                        .get(*local as usize)
                        .copied()
                        .flatten()?
                } else {
                    *local
                };
                Some((*by_path.get(path.as_str())?, local))
            })
            .collect()
    };
    match old {
        Kept::None => Some(Kept::None),
        Kept::Items(targets) => Some(Kept::Items(moved(targets)?)),
        Kept::Ctor(targets) => Some(Kept::Ctor(moved(targets)?)),
    }
}

/// Whether an outcome names an item of a changed file
///
/// # Arguments
///
/// * `kept` - The outcome
/// * `paths` - This commit's paths, by index
/// * `changed` - The changed files' paths
fn targets_changed(kept: &Kept, paths: &[&str], changed: &HashSet<String>) -> bool {
    match kept {
        Kept::None => false,
        Kept::Items(targets) | Kept::Ctor(targets) => targets.iter().any(|(file, _)| {
            paths
                .get(*file as usize)
                .is_some_and(|path| changed.contains(*path))
        }),
    }
}

/// An outcome as it is kept: its items by their file's index and their own in it
///
/// # Arguments
///
/// * `outcome` - The outcome
/// * `index` - The commit's code
fn keep(outcome: &Outcome, index: &Index) -> Kept {
    let targets = |found: &[ItemId]| -> Vec<(u32, u32)> {
        found
            .iter()
            .map(|id| {
                let item = &index.items[*id];
                (item.file as u32, item.local as u32)
            })
            .collect()
    };
    match outcome {
        Outcome::Items(found) => Kept::Items(targets(found)),
        Outcome::Ctor(found) => Kept::Ctor(targets(found)),
        Outcome::External | Outcome::Local | Outcome::None => Kept::None,
    }
}

/// Each module path's files' modules directly below it, by the parent module path
///
/// # Arguments
///
/// * `loaded` - The commit's files
fn child_modules(loaded: &[Loaded]) -> HashMap<&str, Vec<usize>> {
    // each module's file, preferring one that mounts the child with a `mod` line
    let mut children: HashMap<&str, Vec<usize>> = HashMap::new();
    for (at, one) in loaded.iter().enumerate() {
        if let Some((parent, _)) = one.file.module.rsplit_once("::") {
            children.entry(parent).or_default().push(at);
        }
    }
    children
}

/// One file's edges out of its items, sorted, each item's edges to itself left out
///
/// # Arguments
///
/// * `at` - The file's index
/// * `loaded` - The commit's files
/// * `kept` - What each of its references resolved to
/// * `children` - Each module path's files' modules below it
fn file_edges(
    at: usize,
    loaded: &[Loaded],
    kept: &[Kept],
    children: &HashMap<&str, Vec<usize>>,
) -> Vec<CodeEdge> {
    let one = &loaded[at];
    let facts = &one.facts;
    // each edge's lines and a call's sites, by its ends and kind
    let mut found: BTreeMap<(String, EdgeKind, String, String), Lines> = BTreeMap::new();
    let name_of = |file: usize, local: u32| -> Option<(String, String)> {
        let target = &loaded[file];
        let fact = target.facts.items.get(local as usize)?;
        let name = target.facts.names.get(fact.home as usize)?;
        Some((target.file.path.clone(), name.clone()))
    };
    // what each reference resolved to, as the edge its kind makes
    for (one_ref, outcome) in facts.refs.iter().zip(kept) {
        let Some(from) = facts
            .items
            .get(one_ref.from as usize)
            .and_then(|fact| facts.names.get(fact.home as usize))
        else {
            continue;
        };
        let (kind, targets): (EdgeKind, &[(u32, u32)]) = match (one_ref.kind, outcome) {
            (_, Kept::None) => continue,
            (kind, Kept::Items(targets)) if kind.is_call() => match targets.len() {
                1 => (EdgeKind::Calls, targets),
                _ => (EdgeKind::Maybe, targets),
            },
            (_, Kept::Ctor(targets))
            | (RefKind::Type | RefKind::Struct | RefKind::Value, Kept::Items(targets)) => {
                if targets.len() != 1 {
                    continue;
                }
                (EdgeKind::Uses, targets)
            }
            (RefKind::Trait | RefKind::Member, Kept::Items(targets)) => {
                if targets.len() != 1 {
                    continue;
                }
                (EdgeKind::Implements, targets)
            }
            _ => continue,
        };
        for (file, local) in targets {
            let Some((path, to)) = name_of(*file as usize, *local) else {
                continue;
            };
            // an item's edge to itself says nothing
            if path == one.file.path && &to == from {
                continue;
            }
            let lines = found.entry((from.clone(), kind, path, to)).or_default();
            lines.0.insert(one_ref.line + 1);
            // a call keeps each site, which a blob's values key their calls by (C210)
            if matches!(kind, EdgeKind::Calls | EdgeKind::Maybe) {
                lines.1.insert((one_ref.line + 1, one_ref.col));
            }
        }
    }
    // each of its items contains what is declared in it
    for fact in &facts.items {
        let (Some(code), Some(parent)) = (fact.code, fact.parent) else {
            continue;
        };
        if code == parent {
            continue;
        }
        if let (Some(from), Some(to)) = (
            facts.names.get(parent as usize),
            facts.names.get(code as usize),
        ) {
            found.insert(
                (
                    from.clone(),
                    EdgeKind::Contains,
                    one.file.path.clone(),
                    to.clone(),
                ),
                Lines::default(),
            );
        }
    }
    // and its module the modules of the files below it, if it is their parent's file
    if !facts.names.is_empty()
        && let Some(below) = children.get(one.file.module.as_str())
    {
        for child in below {
            if mounts(at, *child, loaded) {
                found.insert(
                    (
                        String::new(),
                        EdgeKind::Contains,
                        loaded[*child].file.path.clone(),
                        String::new(),
                    ),
                    Lines::default(),
                );
            }
        }
    }
    found
        .into_iter()
        .map(|((from, kind, path, to), (lines, sites))| CodeEdge {
            from,
            kind,
            path,
            to,
            lines: lines.into_iter().collect(),
            sites: sites.into_iter().collect(),
        })
        .collect()
}

/// An edge's 1-based lines, and a call's sites: each call's name's 1-based line and column
type Lines = (BTreeSet<u32>, BTreeSet<(u32, u32)>);

/// Whether a file's module is the one a child file's module sits in: its `mod` line mounts it,
/// or no other file of the parent's module path does and this one is the library's or first
///
/// # Arguments
///
/// * `parent` - The parent file's index
/// * `child` - The child file's index
/// * `loaded` - The commit's files
fn mounts(parent: usize, child: usize, loaded: &[Loaded]) -> bool {
    let parent_file = &loaded[parent];
    let child_file = &loaded[child];
    if parent_file.facts.names.is_empty() || child_file.facts.names.is_empty() {
        return false;
    }
    let last = child_file
        .file
        .module
        .rsplit_once("::")
        .map_or("", |(_, last)| last);
    // a `mod` line mounts it
    if parent_file.facts.mods.iter().any(|name| name == last) {
        return true;
    }
    // else the one file of that module path that mounts it, or the first if none does
    let same: Vec<usize> = loaded
        .iter()
        .enumerate()
        .filter(|(_, other)| {
            other.file.module == parent_file.file.module && !other.facts.names.is_empty()
        })
        .map(|(at, _)| at)
        .collect();
    if same
        .iter()
        .any(|other| loaded[*other].facts.mods.iter().any(|name| name == last))
    {
        return false;
    }
    same.first() == Some(&parent)
}

/// One call site and what it resolved to, as X10's judged sample scores a resolver
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Site {
    /// Its file's path
    pub path: String,
    /// The 0-based line of its callee's name
    pub line: u32,
    /// The byte column of its callee's name in that line
    pub col: u32,
    /// What kind of call it is
    pub kind: RefKind,
    /// The fns it may call, each by its file's path and its name there
    pub targets: Vec<(String, String)>,
}

/// Every call site of a commit's Rust files and the fns each resolved to, parsing every blob
/// and keeping nothing, as X10's sample is scored
///
/// # Arguments
///
/// * `inputs` - The commit, its files, its tree and how to read its blobs
pub fn sites(inputs: EdgeInputs<'_>) -> Vec<Site> {
    let EdgeInputs {
        files, tree, read, ..
    } = inputs;
    // every file's facts, parsed
    let loaded: Vec<Loaded> = files
        .iter()
        .map(|file| {
            let facts = read(&file.blob)
                .and_then(|bytes| String::from_utf8(bytes).ok())
                .and_then(|text| super::facts_of(&text))
                .unwrap_or_default();
            Loaded {
                file: file.clone(),
                facts: Rc::new(facts),
            }
        })
        .collect();
    // the crates from the manifests, then the index and the resolver
    let texts: BTreeMap<String, String> = tree
        .iter()
        .filter(|(path, _)| *path == "Cargo.toml" || path.ends_with("/Cargo.toml"))
        .filter_map(|(path, blob)| {
            let text = String::from_utf8(read(blob)?).ok()?;
            Some((path.clone(), text))
        })
        .collect();
    let modules: Vec<(String, String)> = loaded
        .iter()
        .map(|one| (one.file.path.clone(), one.file.module.clone()))
        .collect();
    let crates = reach::crates(&modules, &texts);
    let index = Index::build(
        loaded
            .iter()
            .map(|one| IndexFile {
                path: one.file.path.clone(),
                module: one.file.module.clone(),
                krate: crates.of.get(&one.file.path).copied().unwrap_or(0),
                facts: one.facts.clone(),
            })
            .collect(),
        crates.reach,
    );
    let resolver = Resolver::new(&index);
    // each call and the fns it resolved to, by the items edges land on
    let mut found = Vec::new();
    for (at, one) in loaded.iter().enumerate() {
        for one_ref in one
            .facts
            .refs
            .iter()
            .filter(|one_ref| one_ref.kind.is_call())
        {
            let targets = match resolver.reference(at, one_ref) {
                Outcome::Items(items) => items
                    .into_iter()
                    .filter_map(|id| {
                        let item = &index.items[id];
                        let target = &loaded[item.file];
                        let fact = target.facts.items.get(item.local)?;
                        let name = target.facts.names.get(fact.home as usize)?;
                        Some((target.file.path.clone(), name.clone()))
                    })
                    .collect(),
                _ => Vec::new(),
            };
            found.push(Site {
                path: one.file.path.clone(),
                line: one_ref.line,
                col: one_ref.col,
                kind: one_ref.kind,
                targets,
            });
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::{Edges, edges};
    use crate::outline::EdgeInputs;
    use reef_api::code::{CodeEdge, CodeFile, EdgeKind};
    use std::collections::{BTreeMap, BTreeSet, HashMap};
    use std::path::{Path, PathBuf};

    /// A commit of a repo held in memory: its tree, each file's blob by its path, and the blobs
    #[derive(Clone, Default)]
    struct Repo {
        /// Each file's text, by its path
        files: BTreeMap<String, String>,
    }

    impl Repo {
        /// A repo of files, each a path and its text
        ///
        /// # Arguments
        ///
        /// * `files` - The files
        fn of(files: &[(&str, &str)]) -> Self {
            Repo {
                files: files
                    .iter()
                    .map(|(path, text)| (path.to_string(), text.to_string()))
                    .collect(),
            }
        }

        /// The repo with a file written, or added
        ///
        /// # Arguments
        ///
        /// * `path` - The file's path
        /// * `text` - Its text
        fn with(&self, path: &str, text: &str) -> Self {
            let mut next = self.clone();
            next.files.insert(path.to_string(), text.to_string());
            next
        }

        /// The repo with a file gone
        ///
        /// # Arguments
        ///
        /// * `path` - The file's path
        fn without(&self, path: &str) -> Self {
            let mut next = self.clone();
            next.files.remove(path);
            next
        }

        /// A blob's id: its text's SHA-1-sized hash
        ///
        /// # Arguments
        ///
        /// * `text` - The blob's text
        fn blob(text: &str) -> String {
            use sha2::{Digest, Sha256};
            let digest = Sha256::digest(text.as_bytes());
            digest[..20]
                .iter()
                .map(|byte| format!("{byte:02x}"))
                .collect()
        }

        /// Resolves the commit's edges, its parent named, keeping what it read in a cache if one
        /// is given
        ///
        /// # Arguments
        ///
        /// * `commit` - The commit's id
        /// * `parent` - Its parent's id, if it has one
        /// * `cache` - The cache's directory, if any
        fn edges(&self, commit: &str, parent: Option<&str>, cache: Option<&Path>) -> Edges {
            // the tree and its blobs
            let tree: BTreeMap<String, String> = self
                .files
                .iter()
                .map(|(path, text)| (path.clone(), Repo::blob(text)))
                .collect();
            let blobs: HashMap<String, Vec<u8>> = self
                .files
                .values()
                .map(|text| (Repo::blob(text), text.as_bytes().to_vec()))
                .collect();
            // each Rust file with its module, as an ingest names them
            let paths: Vec<String> = tree.keys().cloned().collect();
            let mut read_path =
                |path: &str| self.files.get(path).map(|text| text.as_bytes().to_vec());
            let modules = super::super::modules::modules(&paths, &mut read_path);
            let files: Vec<CodeFile> = tree
                .iter()
                .filter(|(path, _)| path.ends_with(".rs"))
                .map(|(path, blob)| CodeFile {
                    path: path.clone(),
                    blob: blob.clone(),
                    module: modules.get(path).cloned().unwrap_or_default(),
                })
                .collect();
            let parents: Vec<String> = parent.map(str::to_string).into_iter().collect();
            let mut read = |blob: &str| blobs.get(blob).cloned();
            edges(
                EdgeInputs {
                    commit,
                    parents: &parents,
                    files: &files,
                    tree: &tree,
                    read: &mut read,
                },
                cache,
            )
            .unwrap()
        }
    }

    /// Every edge of a commit, as `file::from kind file::to`, sorted
    ///
    /// # Arguments
    ///
    /// * `found` - The commit's edges
    fn listed(found: &Edges) -> BTreeSet<String> {
        found
            .files
            .iter()
            .flat_map(|file| {
                file.edges.iter().flatten().map(move |edge: &CodeEdge| {
                    format!(
                        "{}::{} {:?} {}::{}",
                        file.path, edge.from, edge.kind, edge.path, edge.to
                    )
                })
            })
            .collect()
    }

    /// A directory of its own under the system's temporary one, empty
    ///
    /// # Arguments
    ///
    /// * `name` - The test's name
    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("reef-edges-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// The workspace the tests resolve: a library `a` depending on `c`, and `b`, which `a`
    /// doesn't depend on
    fn workspace() -> Repo {
        Repo::of(&[
            (
                "Cargo.toml",
                "[workspace]\nmembers = [\"a\", \"b\", \"c\"]\n",
            ),
            (
                "a/Cargo.toml",
                "[package]\nname = \"a\"\n[dependencies]\nc = { path = \"../c\" }\n",
            ),
            ("b/Cargo.toml", "[package]\nname = \"b\"\n"),
            ("c/Cargo.toml", "[package]\nname = \"c\"\n"),
            (
                "a/src/lib.rs",
                "\
mod store;
pub mod grammar;

use axum::extract::State;
use crate::store::Store;

/// The entries
pub fn entries(n: u32) -> Vec<u32> {
    vec![n]
}

/// A `let`'s own value can't see it, a closure's param is a local, and patterns take types
pub fn run(store: Store) {
    let entries = entries(1);
    let call = |x: u32| x;
    call(2);
    let (_, pair): (u32, Store) = (1, Store::new());
    pair.read();
    helper();
    c::Tool::make();
    let _ = entries;
}

/// A tuple-struct param binds its inner type
pub fn handler(State(store): State<Store>) {
    store.read();
}
",
            ),
            (
                "a/src/store.rs",
                "\
use crate::grammar::Grammar;

/// What a store holds
pub struct Cache;

impl Cache {
    /// Gets
    pub fn get(&self) {}
}

/// A store
pub struct Store {
    /// Its cache
    pub cache: Cache,
}

impl Store {
    /// A new store
    pub fn new() -> Self {
        Store { cache: Cache }
    }

    /// Reads through its cache
    pub fn read(&self) {
        self.cache.get();
    }
}

impl Grammar for Store {
    fn items(&self) {}
}

/// Two types with a method of one name
pub struct A;
/// The other
pub struct B;

impl A {
    /// The one
    pub fn frobnicate(&self) {}
}

impl B {
    /// The other
    pub fn frobnicate(&self) {}
}

/// An untyped receiver's call may be either's
pub fn either(items: Vec<A>) {
    for item in items {
        item.frobnicate();
    }
}

/// A generic's call is its trait's
pub fn generic<G: Grammar>(grammar: &G) {
    grammar.items();
}
",
            ),
            (
                "a/src/grammar.rs",
                "/// A grammar\npub trait Grammar {\n    /// Its items\n    fn items(&self);\n}\n",
            ),
            (
                "b/src/lib.rs",
                "/// Out of `a`'s reach\npub fn helper() {}\n",
            ),
            (
                "c/src/lib.rs",
                "\
mod inner {
    /// A tool
    pub struct Tool;

    impl Tool {
        /// Makes one
        pub fn make() {}
    }
}

pub use inner::Tool;
",
            ),
        ])
    }

    /// Calls resolve by names and receivers' types, with X10's faults fixed, a call left with
    /// several fns is a maybe edge to each, and contains, uses and implements are kept
    #[test]
    fn edges_are_resolved_by_names_and_types() {
        let found = listed(&workspace().edges("c1", None, None));
        let has = |edge: &str| assert!(found.contains(edge), "no `{edge}` among {found:#?}");
        let lacks = |edge: &str| assert!(!found.contains(edge), "`{edge}` among {found:#?}");
        // a `let`'s value calls the fn of its name, and a closure's param is a local
        has("a/src/lib.rs::run Calls a/src/lib.rs::entries");
        // a tuple and a tuple struct's names take their types, and so does a field's
        has("a/src/lib.rs::run Calls a/src/store.rs::Store::read");
        has("a/src/lib.rs::handler Calls a/src/store.rs::Store::read");
        has("a/src/store.rs::Store::read Calls a/src/store.rs::Cache::get");
        // a re-export is followed, and a crate `a` doesn't depend on is out of reach
        has("a/src/lib.rs::run Calls c/src/lib.rs::inner::Tool::make");
        lacks("a/src/lib.rs::run Calls b/src/lib.rs::helper");
        // an untyped receiver's call is a maybe edge to each fn left, a generic's its trait's
        has("a/src/store.rs::either Maybe a/src/store.rs::A::frobnicate");
        has("a/src/store.rs::either Maybe a/src/store.rs::B::frobnicate");
        has("a/src/store.rs::generic Calls a/src/grammar.rs::Grammar::items");
        // a field uses its type, a fn its param's, a struct built its own
        has("a/src/store.rs::Store::cache Uses a/src/store.rs::Cache");
        has("a/src/lib.rs::run Uses a/src/store.rs::Store");
        has("a/src/store.rs::Store::new Uses a/src/store.rs::Store");
        // an impl implements its trait, and its member the trait's
        has("a/src/store.rs::impl Grammar for Store Implements a/src/grammar.rs::Grammar");
        has(
            "a/src/store.rs::<Store as Grammar>::items Implements a/src/grammar.rs::Grammar::items",
        );
        // a module contains its items, a type its fields, an impl its members, and a file's
        // module the modules below it
        has("a/src/store.rs:: Contains a/src/store.rs::Store");
        has("a/src/store.rs::Store Contains a/src/store.rs::Store::cache");
        has("a/src/store.rs::impl Store Contains a/src/store.rs::Store::read");
        has("a/src/lib.rs:: Contains a/src/store.rs::");
    }

    /// Each file's facts name the items an ingest names, in the same tree, each once
    #[test]
    fn facts_name_the_items_an_ingest_names() {
        for text in [
            include_str!("code.rs"),
            include_str!("facts.rs"),
            include_str!("resolve.rs"),
            include_str!("edges.rs"),
            include_str!("../rust.rs"),
            include_str!("../mod.rs"),
            include_str!("../../code.rs"),
        ] {
            let items = super::super::code::code(text).unwrap();
            let facts = super::super::facts_of(text).unwrap();
            // each item's name, and one fact a file's item
            assert_eq!(
                facts.names,
                items
                    .iter()
                    .map(|item| item.name.clone())
                    .collect::<Vec<_>>()
            );
            let mut seen = vec![0; items.len()];
            for fact in &facts.items {
                if let Some(code) = fact.code {
                    seen[code as usize] += 1;
                    assert_eq!(fact.home, code);
                    assert_eq!(fact.kind, items[code as usize].kind);
                }
            }
            assert!(seen.iter().all(|count| *count == 1), "{seen:?}");
        }
    }

    /// A commit resolves again only what it could have changed, and reads the same as resolving
    /// everything: a fn renamed, a field's type changed, an impl added, a re-export moved, a
    /// file renamed, and a manifest changed
    #[test]
    fn a_commit_updates_the_edges_as_a_whole_resolve_would() {
        let cache = scratch("incremental");
        let first = workspace();
        let store = first.files["a/src/store.rs"].clone();
        let steps = [
            // the fn called renamed
            first.with(
                "a/src/lib.rs",
                &first.files["a/src/lib.rs"].replace("entries", "listing"),
            ),
            // a field's type changed to another with a method of the name
            first.with(
                "a/src/store.rs",
                &(store
                    .replace("pub cache: Cache,", "pub cache: Other,")
                    .replace("Store { cache: Cache }", "Store { cache: Other }")
                    + "\n/// Another cache\npub struct Other;\n\nimpl Other {\n    /// Gets\n    pub fn get(&self) {}\n}\n"),
            ),
            // a trait implemented for a type
            first.with(
                "a/src/grammar.rs",
                "/// A grammar\npub trait Grammar {\n    /// Its items\n    fn items(&self);\n}\n\nimpl Grammar for crate::store::A {\n    fn items(&self) {}\n}\n",
            ),
            // the re-export moved to another module
            first.with(
                "c/src/lib.rs",
                "mod other {\n    /// A tool\n    pub struct Tool;\n\n    impl Tool {\n        /// Makes one\n        pub fn make() {}\n    }\n}\n\npub use other::Tool;\n",
            ),
            // a file renamed, its module with it
            first
                .without("a/src/grammar.rs")
                .with(
                    "a/src/grammars.rs",
                    &first.files["a/src/grammar.rs"],
                )
                .with(
                    "a/src/lib.rs",
                    &first.files["a/src/lib.rs"].replace("pub mod grammar;", "pub mod grammars;"),
                )
                .with(
                    "a/src/store.rs",
                    &store.replace("crate::grammar::Grammar", "crate::grammars::Grammar"),
                ),
            // and a manifest changed, which resolves everything again
            first.with(
                "a/Cargo.toml",
                "[package]\nname = \"a\"\n[dependencies]\nc = { path = \"../c\" }\nb = { path = \"../b\" }\n",
            ),
        ];
        // the first commit resolves everything, kept for the next
        let base = first.edges("c0", None, Some(&cache));
        assert!(base.whole);
        for (at, step) in steps.iter().enumerate() {
            // each step from the first commit, against a whole resolve of the same tree
            let commit = format!("c{}", at + 1);
            let update = step.edges(&commit, Some("c0"), Some(&cache));
            let whole = step.edges(&commit, None, None);
            // each file's set the same by its id, which is its content's, and those built alike
            let ids = |found: &Edges| -> BTreeMap<String, (String, usize)> {
                found
                    .files
                    .iter()
                    .map(|file| (file.path.clone(), (file.id.clone(), file.count)))
                    .collect()
            };
            assert_eq!(ids(&update), ids(&whole), "step {}", at + 1);
            for file in update.files.iter().filter(|file| file.edges.is_some()) {
                let built = whole
                    .files
                    .iter()
                    .find(|other| other.path == file.path)
                    .unwrap();
                assert_eq!(file.edges, built.edges, "step {}: {}", at + 1, file.path);
            }
            // and only what the step could have changed is resolved again, but for a manifest
            if at + 1 < steps.len() {
                assert!(!update.whole, "step {}", at + 1);
                assert!(update.resolved < update.refs, "step {}", at + 1);
            } else {
                assert!(update.whole);
            }
            assert!(
                update.parsed <= 4,
                "step {}: {} parsed",
                at + 1,
                update.parsed
            );
        }
        // a field's new type's method is the one called now
        let changed = listed(&steps[1].edges("c2", Some("c0"), Some(&cache)));
        assert!(changed.contains("a/src/store.rs::Store::read Calls a/src/store.rs::Other::get"));
        let _ = std::fs::remove_dir_all(&cache);
    }

    /// Edges sets differ by kind alone where their ends are the same
    #[test]
    fn a_maybe_edge_is_no_call_edge() {
        let found = workspace().edges("c1", None, None);
        let kinds: BTreeSet<EdgeKind> = found
            .files
            .iter()
            .flat_map(|file| file.edges.iter().flatten().map(|edge| edge.kind))
            .collect();
        assert_eq!(kinds.len(), 5, "{kinds:?}");
    }
}
