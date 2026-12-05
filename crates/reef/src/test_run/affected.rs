//! `reef test --affected`: only the tests a change needs (C197)
//!
//! ```text
//! reef test --affected[=BASE] [ARGS]...   # cargo nextest run [ARGS]... -E <the tests it needs>
//! ```
//!
//! - **What changed, since a base,** is read from git: the base named after `=`, else the start
//!   of the node the checkout is on, carried forward as `reef link changed` reads it, else HEAD.
//!   The worktree's side is its snapshot, untracked files included, since cargo builds them.
//! - **Each changed line names its innermost item** on its side: a removed line the base's, an
//!   added line the worktree's. Blank lines and `//` comments name none. A field or a variant
//!   names its type too, since reach holds types; a line an impl, a trait or a module holds
//!   itself, such as its head or a `use`, widens to every item it holds.
//! - **Two maps choose the tests.** Reach, kept by central for each ingested commit, and the
//!   coverage map `reef test --map` kept. Each is read against what changed since its own commit
//!   as well as since the base, so an older map runs more, never fewer, and its age is said.
//! - **A test always runs** if its own fn changed or is new, or no map knows it. A changed file
//!   no map speaks for, or a changed macro's definition, whose expansions no map sees, runs its
//!   package's tests and its dependents', and a cargo file the whole suite. A file outside every
//!   package the run builds is left out.
//! - **It runs under nextest,** which lists the tests first, the user's filters applied, then
//!   runs those chosen by one filterset, each named by its binary's id and its name.

use reef_api::Project;
use reef_api::code::{
    CodeItem, CoveredItem, KeptCoverage, MapAt, MapsQuery, ReachingQuery, TestsReaching,
};
use reef_api::revision::{FileDiff, LineKind};
use reef_api::test_result::NamedTest;
use reef_model::code::ItemKind;
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::io::Write;
use std::path::Path;
use std::process::Stdio;

use super::Tests;
use super::cargo::{self, Args};
use super::map::{innermost, nextest_result};
use crate::capture;
use crate::cli;
use crate::client::Client;
use crate::conf::Conf;
use crate::git::Checkout;
use crate::outline::grammar_for;

/// The names of cargo's own files, any of which a build reads whole, so a change to one runs
/// the whole suite
const CARGO_FILES: &[&str] = &[
    "Cargo.toml",
    "Cargo.lock",
    "rust-toolchain",
    "rust-toolchain.toml",
];

/// The longest filterset a run is given: Linux takes no one argument longer than 128 KiB
const FILTERSET_MAX: usize = 100 * 1024;

/// What a change is read since: a tree, and how it is named
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Base {
    /// The tree or commit, by its full id
    pub tree: String,
    /// How it is named, such as `C197's start (aefcc7d)`
    pub label: String,
}

/// What a changed file no map speaks for runs
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum Fallback {
    /// The whole suite, and why
    Whole(String),
    /// A package's tests and its dependents', by the package's name
    Package(String),
}

/// A side of a changed file: its path, and its text if a grammar reads it
#[derive(Debug, Clone, Copy)]
pub struct Side<'a> {
    /// Its path from the checkout's root
    pub path: &'a str,
    /// Its text
    pub text: &'a str,
}

/// What changed between two trees, as the maps read it
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Changes {
    /// Each item changed, by its file and name on either side
    pub items: BTreeSet<CoveredItem>,
    /// Each fn changed or new on the worktree's side, so a changed or new test runs
    pub fns: BTreeSet<CoveredItem>,
    /// Each changed file no map speaks for, and what it runs
    pub unmapped: BTreeMap<String, Fallback>,
    /// Each file changed, by its path on either side
    pub files: BTreeSet<String>,
    /// Each macro whose definition changed, by its file and name, whose expansions no map sees
    pub macros: BTreeSet<CoveredItem>,
}

impl Changes {
    /// What changed between two trees: each changed line's item, and each file no map speaks
    /// for
    ///
    /// # Arguments
    ///
    /// * `checkout` - The checkout both trees are in
    /// * `from` - The tree or commit the change starts from, its full id
    /// * `to` - The tree or commit it ends at, its full id
    /// * `packages` - The packages the run builds, which say what an unmapped file runs
    pub fn between(
        checkout: &Checkout,
        from: &str,
        to: &str,
        packages: &Packages,
    ) -> anyhow::Result<Changes> {
        let mut changes = Changes::default();
        for diff in checkout.diff(from, to)? {
            changes.add_diff(checkout, &diff, packages)?;
        }
        changes.fall_back_macros(packages);
        Ok(changes)
    }

    /// Falls each changed macro's definition back to its package, since a macro is expanded
    /// only in its own crate and the crates that depend on it; one outside every package the
    /// run builds is left out
    ///
    /// # Arguments
    ///
    /// * `packages` - The packages the run builds
    pub fn fall_back_macros(&mut self, packages: &Packages) {
        for item in &self.macros {
            if let Some(package) = packages.package_of(&item.file) {
                self.unmapped
                    .entry(item.file.clone())
                    .or_insert_with(|| Fallback::Package(package.to_string()));
            }
        }
    }

    /// Adds one file's diff: its paths, any fallback either names, and the items its changed
    /// lines name
    ///
    /// # Arguments
    ///
    /// * `checkout` - The checkout the file's blobs are in
    /// * `diff` - The file's diff
    /// * `packages` - The packages the run builds
    fn add_diff(
        &mut self,
        checkout: &Checkout,
        diff: &FileDiff,
        packages: &Packages,
    ) -> anyhow::Result<()> {
        // each path it is under, and what any of them falls back to
        let paths: Vec<&str> = diff
            .old_path
            .iter()
            .chain(&diff.new_path)
            .map(String::as_str)
            .collect();
        for path in &paths {
            self.files.insert(path.to_string());
            if let Some(fallback) = packages.fallback(path) {
                self.unmapped.insert(path.to_string(), fallback);
            }
        }
        // each side's text, where a grammar reads it
        let text =
            |path: &Option<String>, blob: &Option<String>| -> anyhow::Result<Option<String>> {
                match (path, blob) {
                    (Some(path), Some(blob)) if grammar_for(path).is_some() => {
                        Ok(String::from_utf8(checkout.blob(blob)?).ok())
                    }
                    _ => Ok(None),
                }
            };
        let old = text(&diff.old_path, &diff.old_id)?;
        let new = text(&diff.new_path, &diff.new_id)?;
        if old.is_none() && new.is_none() {
            return Ok(());
        }
        // the lines changed, every line of each side where git kept no hunks
        let (removed, added) = match diff.hunks.is_empty() || diff.too_large {
            true => (every_line(old.as_deref()), every_line(new.as_deref())),
            false => changed_lines(diff),
        };
        self.add_lines(
            side_of(&diff.old_path, &old),
            side_of(&diff.new_path, &new),
            &removed,
            &added,
        );
        Ok(())
    }

    /// Adds the items a file's changed lines name on each side
    ///
    /// # Arguments
    ///
    /// * `old` - The base's side, if the base has the file and a grammar reads it
    /// * `new` - The worktree's side, likewise
    /// * `removed` - The base's lines removed, 1-based
    /// * `added` - The worktree's lines added, 1-based
    pub fn add_lines(
        &mut self,
        old: Option<Side<'_>>,
        new: Option<Side<'_>>,
        removed: &[u32],
        added: &[u32],
    ) {
        // the base's side, then the worktree's, whose fns are the changed tests' too
        for (side, lines, worktree) in [(old, removed, false), (new, added, true)] {
            let Some(side) = side else {
                continue;
            };
            let Some(items) = grammar_for(side.path).and_then(|grammar| grammar.code(side.text))
            else {
                continue;
            };
            for line in lines {
                if let Some(item) = innermost(&items, *line) {
                    self.add_item(side, &items, item, worktree);
                }
            }
        }
    }

    /// Adds one item a changed line names, with its type for a field or a variant, every item
    /// it holds for a line an impl, a trait or a module holds itself, and a macro's definition
    /// as one whose expansions no map sees
    ///
    /// # Arguments
    ///
    /// * `side` - The side the line is on
    /// * `items` - Its file's items on that side
    /// * `item` - The innermost item holding the line
    /// * `worktree` - Whether the side is the worktree's
    fn add_item(&mut self, side: Side<'_>, items: &[CodeItem], item: &CodeItem, worktree: bool) {
        self.insert(side.path, item, worktree);
        match item.kind {
            // a field or a variant changes its type, which reach holds
            ItemKind::Field | ItemKind::Variant => {
                let owner = items
                    .iter()
                    .filter(|owner| {
                        matches!(
                            owner.kind,
                            ItemKind::Struct | ItemKind::Enum | ItemKind::Union
                        ) && owner.span.start <= item.span.start
                            && owner.span.end >= item.span.end
                    })
                    .min_by_key(|owner| owner.span.end - owner.span.start);
                if let Some(owner) = owner {
                    self.insert(side.path, owner, worktree);
                }
            }
            // a line of a holder's own changes every item it holds
            ItemKind::Impl | ItemKind::Trait | ItemKind::Mod => {
                self.insert_held(side.path, items, item, worktree);
            }
            // what a macro writes no map sees
            ItemKind::Macro if defines_macro(side.text, item) => {
                self.macros.insert(CoveredItem {
                    file: side.path.to_string(),
                    name: item.name.clone(),
                });
            }
            _ if item.name.is_empty() => self.insert_held(side.path, items, item, worktree),
            _ => {}
        }
    }

    /// Adds every item a holder's span holds, the holder left out
    ///
    /// # Arguments
    ///
    /// * `path` - The file's path on the side
    /// * `items` - Its file's items on that side
    /// * `holder` - The holder
    /// * `worktree` - Whether the side is the worktree's
    fn insert_held(&mut self, path: &str, items: &[CodeItem], holder: &CodeItem, worktree: bool) {
        for held in items {
            let inside = held.span.start >= holder.span.start && held.span.end <= holder.span.end;
            if inside && held.name != holder.name {
                self.insert(path, held, worktree);
            }
        }
    }

    /// Adds one item, and a fn on the worktree's side as a changed or new test's
    ///
    /// # Arguments
    ///
    /// * `path` - The file's path on the side
    /// * `item` - The item
    /// * `worktree` - Whether the side is the worktree's
    fn insert(&mut self, path: &str, item: &CodeItem, worktree: bool) {
        let named = CoveredItem {
            file: path.to_string(),
            name: item.name.clone(),
        };
        if worktree && item.kind == ItemKind::Fn {
            self.fns.insert(named.clone());
        }
        self.items.insert(named);
    }

    /// Adds every change of another's
    ///
    /// # Arguments
    ///
    /// * `other` - The other changes
    pub fn extend(&mut self, other: &Changes) {
        self.items.extend(other.items.iter().cloned());
        self.fns.extend(other.fns.iter().cloned());
        self.files.extend(other.files.iter().cloned());
        self.macros.extend(other.macros.iter().cloned());
        for (path, fallback) in &other.unmapped {
            self.unmapped.insert(path.clone(), fallback.clone());
        }
    }

    /// Whether nothing a test could notice changed: no item, and no file no map speaks for
    pub fn is_empty(&self) -> bool {
        self.items.is_empty() && self.unmapped.is_empty()
    }

    /// Why the whole suite runs, if a change calls for it
    pub fn whole(&self) -> Option<&str> {
        self.unmapped.values().find_map(|fallback| match fallback {
            Fallback::Whole(why) => Some(why.as_str()),
            Fallback::Package(_) => None,
        })
    }

    /// The packages whose tests a changed file no map speaks for runs, with its dependents'
    pub fn fallback_packages(&self) -> BTreeSet<&str> {
        self.unmapped
            .values()
            .filter_map(|fallback| match fallback {
                Fallback::Package(package) => Some(package.as_str()),
                Fallback::Whole(_) => None,
            })
            .collect()
    }
}

/// A side of a changed file, where it has a path and a text a grammar reads
///
/// # Arguments
///
/// * `path` - Its path on the side, if the side has it
/// * `text` - Its text, if a grammar reads it
fn side_of<'a>(path: &'a Option<String>, text: &'a Option<String>) -> Option<Side<'a>> {
    Some(Side {
        path: path.as_deref()?,
        text: text.as_deref()?,
    })
}

/// The lines a diff removed and added, by their numbers on their own sides, blank lines and
/// `//` comments left out, since no test notices them
///
/// # Arguments
///
/// * `diff` - The file's diff
fn changed_lines(diff: &FileDiff) -> (Vec<u32>, Vec<u32>) {
    let mut removed = Vec::new();
    let mut added = Vec::new();
    for line in diff.hunks.iter().flat_map(|hunk| &hunk.lines) {
        // a blank line or a comment changes nothing a test runs
        let text = line.text.trim();
        if text.is_empty() || text.starts_with("//") {
            continue;
        }
        match line.kind {
            LineKind::Removed => removed.extend(line.old),
            LineKind::Added => added.extend(line.new),
            LineKind::Context => {}
        }
    }
    (removed, added)
}

/// Every line of a text, by its number, none for no text
///
/// # Arguments
///
/// * `text` - The text, if there is one
fn every_line(text: Option<&str>) -> Vec<u32> {
    let lines = text.map_or(0, |text| text.lines().count());
    (1..=lines as u32).collect()
}

/// Whether an item is a macro's definition, `macro_rules!`, rather than a macro called where an
/// item goes
///
/// # Arguments
///
/// * `text` - The item's file's text
/// * `item` - The item, a macro
fn defines_macro(text: &str, item: &CodeItem) -> bool {
    // its first line past its attributes and doc comments
    text.lines()
        .skip(item.span.start.saturating_sub(1) as usize)
        .take((item.span.end + 1).saturating_sub(item.span.start) as usize)
        .map(str::trim)
        .find(|line| !line.is_empty() && !line.starts_with("//") && !line.starts_with("#["))
        .is_some_and(|line| line.starts_with("macro_rules!"))
}

/// The packages a run builds that live in the checkout, and which of them depend on which, from
/// `cargo metadata`
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Packages {
    /// The workspace's root, from the checkout's root, empty for the checkout's own
    pub root: String,
    /// Each package's directory from the checkout's root, and its name, the deepest first
    pub dirs: Vec<(String, String)>,
    /// Each package's dependents, itself among them, every kind of dependency followed through
    pub dependents: BTreeMap<String, BTreeSet<String>>,
    /// The workspace's members, whose tests a run of it runs
    pub members: BTreeSet<String>,
}

/// The fields of `cargo metadata` the packages are read from
#[derive(Debug, Deserialize)]
struct Metadata {
    /// Every package of the build
    packages: Vec<MetadataPackage>,
    /// How they depend on each other, where cargo resolved it
    #[serde(default)]
    resolve: Option<Resolve>,
    /// The workspace's root
    workspace_root: String,
    /// The ids of the workspace's members
    #[serde(default)]
    workspace_members: Vec<String>,
}

/// One package of `cargo metadata`
#[derive(Debug, Deserialize)]
struct MetadataPackage {
    /// Its name
    name: String,
    /// Its id, which the resolve names it by
    id: String,
    /// Its manifest's path
    manifest_path: String,
    /// Where it comes from, none for a path's
    #[serde(default)]
    source: Option<String>,
}

/// `cargo metadata`'s resolve
#[derive(Debug, Deserialize)]
struct Resolve {
    /// Each package's dependencies
    nodes: Vec<ResolveNode>,
}

/// One package's dependencies in the resolve
#[derive(Debug, Deserialize)]
struct ResolveNode {
    /// The package's id
    id: String,
    /// The ids of its dependencies, of any kind
    #[serde(default)]
    dependencies: Vec<String>,
}

impl Packages {
    /// The packages a command line's build has in the checkout, read with `cargo metadata`
    ///
    /// # Arguments
    ///
    /// * `args` - The command line, whose toolchain and manifest are cargo's
    /// * `cwd` - The working directory
    /// * `root` - The checkout's root
    pub async fn read(args: &Args, cwd: &Path, root: &Path) -> anyhow::Result<Packages> {
        // cargo's metadata, resolved, for the manifest the command line names, if one
        let mut command = tokio::process::Command::new(cargo::program(args));
        command
            .args(&args.toolchain)
            .args(["metadata", "--format-version", "1"])
            .current_dir(cwd)
            .stdin(Stdio::null());
        if let Some(manifest) = args.value("--manifest-path") {
            command.arg("--manifest-path").arg(manifest);
        }
        let output = command
            .output()
            .await
            .map_err(|error| anyhow::anyhow!("running cargo metadata: {error}"))?;
        anyhow::ensure!(
            output.status.success(),
            "cargo metadata failed: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        );
        Packages::from_metadata(&output.stdout, root)
    }

    /// The packages of `cargo metadata`'s output that live in a checkout
    ///
    /// # Arguments
    ///
    /// * `json` - cargo's output
    /// * `root` - The checkout's root
    pub fn from_metadata(json: &[u8], root: &Path) -> anyhow::Result<Packages> {
        let metadata: Metadata = serde_json::from_slice(json)?;
        // a path from the checkout's root, none for one outside it
        let canonical = root.canonicalize().unwrap_or_else(|_| root.to_path_buf());
        let inside = |path: &Path| -> Option<String> {
            let path = path
                .strip_prefix(root)
                .or_else(|_| path.strip_prefix(&canonical));
            Some(path.ok()?.to_string_lossy().into_owned())
        };
        let root_dir = inside(Path::new(&metadata.workspace_root)).unwrap_or_default();
        // each package of a path in the checkout, by its directory
        let mut names: HashMap<&str, &str> = HashMap::new();
        let mut dirs = Vec::new();
        for package in &metadata.packages {
            let manifest = Path::new(&package.manifest_path);
            let dir = manifest.parent().and_then(inside);
            if let (None, Some(dir)) = (&package.source, dir) {
                names.insert(&package.id, &package.name);
                dirs.push((dir, package.name.clone()));
            }
        }
        dirs.sort_by(|a, b| b.0.len().cmp(&a.0.len()).then(a.0.cmp(&b.0)));
        // who depends on whom among them, then each package's dependents through every step
        let mut direct: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
        for node in metadata.resolve.iter().flat_map(|resolve| &resolve.nodes) {
            let Some(dependent) = names.get(node.id.as_str()) else {
                continue;
            };
            for dependency in &node.dependencies {
                if let Some(dependency) = names.get(dependency.as_str()) {
                    direct.entry(dependency).or_default().insert(dependent);
                }
            }
        }
        let mut dependents = BTreeMap::new();
        for name in names.values() {
            let mut found: BTreeSet<String> = BTreeSet::new();
            let mut queue = vec![*name];
            while let Some(next) = queue.pop() {
                if found.insert(next.to_string()) {
                    queue.extend(direct.get(next).into_iter().flatten().copied());
                }
            }
            dependents.insert(name.to_string(), found);
        }
        let members = metadata
            .workspace_members
            .iter()
            .filter_map(|id| names.get(id.as_str()))
            .map(|name| name.to_string())
            .collect();
        Ok(Packages {
            root: root_dir,
            dirs,
            dependents,
            members,
        })
    }

    /// The package a path is in, the deepest whose directory holds it
    ///
    /// # Arguments
    ///
    /// * `path` - The path, from the checkout's root
    pub fn package_of(&self, path: &str) -> Option<&str> {
        self.dirs
            .iter()
            .find(|(dir, _)| holds(dir, path))
            .map(|(_, name)| name.as_str())
    }

    /// What a changed file runs where no map speaks for it, or `None` where a map does, or it
    /// is outside every package the run builds
    ///
    /// # Arguments
    ///
    /// * `path` - The file's path, from the checkout's root
    pub fn fallback(&self, path: &str) -> Option<Fallback> {
        let (dir, name) = path.rsplit_once('/').unwrap_or(("", path));
        // a cargo file of the workspace, of a package or of a directory above them, runs all
        let cargo_dir = match dir.rsplit_once('/') {
            _ if dir == ".cargo" => Some(""),
            Some((above, ".cargo")) => Some(above),
            _ if CARGO_FILES.contains(&name) => Some(dir),
            _ => None,
        };
        if let Some(cargo_dir) = cargo_dir {
            // cargo reads only its workspace root's lock file
            let reaches = match name {
                "Cargo.lock" => cargo_dir == self.root,
                _ => {
                    holds(cargo_dir, &self.root)
                        || self
                            .dirs
                            .iter()
                            .any(|(package, _)| holds(cargo_dir, package))
                }
            };
            return reaches.then(|| Fallback::Whole(format!("{path} changed")));
        }
        // a file of no package the run builds is left out
        let package = self.package_of(path)?;
        // a package's code the maps speak for, but for its build script
        let mapped = grammar_for(path).is_some() && name != "build.rs";
        (!mapped).then(|| Fallback::Package(package.to_string()))
    }
}

/// Whether a directory holds a path, the checkout's root, empty, holding every path
///
/// # Arguments
///
/// * `dir` - The directory, from the checkout's root
/// * `path` - The path, from the checkout's root
fn holds(dir: &str, path: &str) -> bool {
    dir.is_empty()
        || path == dir
        || path
            .strip_prefix(dir)
            .is_some_and(|rest| rest.starts_with('/'))
}

/// One test nextest lists, which its filters match
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Listed {
    /// Its binary's id, such as `reef-service::cli`
    pub binary: String,
    /// Its package's name
    pub package: String,
    /// Its name in its binary
    pub test: String,
}

/// What nextest lists: the tests its filters match, and the binaries some test of which they
/// left out
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Listing {
    /// The tests the filters match
    pub tests: Vec<Listed>,
    /// The binaries some test of which the filters left out, other than for being ignored
    pub filtered: BTreeSet<String>,
}

/// `cargo nextest list --message-format json`'s output, as far as a listing needs
#[derive(Debug, Deserialize)]
struct NextestList {
    /// Each binary's tests, by its id
    #[serde(rename = "rust-suites", default)]
    suites: BTreeMap<String, NextestSuite>,
}

/// One binary of nextest's listing
#[derive(Debug, Deserialize)]
struct NextestSuite {
    /// Its package's name
    #[serde(rename = "package-name")]
    package: String,
    /// Its tests, by their names
    #[serde(default)]
    testcases: BTreeMap<String, NextestCase>,
}

/// One test of nextest's listing
#[derive(Debug, Deserialize)]
struct NextestCase {
    /// Whether the filters match it
    #[serde(rename = "filter-match")]
    filter: NextestMatch,
}

/// Whether nextest's filters match a test, and why not
#[derive(Debug, Deserialize)]
struct NextestMatch {
    /// `matches` or `mismatch`
    status: String,
    /// Why not, such as `ignored`
    #[serde(default)]
    reason: Option<String>,
}

impl Listing {
    /// Reads nextest's JSON listing
    ///
    /// # Arguments
    ///
    /// * `json` - What `cargo nextest list --message-format json` wrote
    pub fn read(json: &[u8]) -> anyhow::Result<Listing> {
        let list: NextestList = serde_json::from_slice(json)
            .map_err(|error| anyhow::anyhow!("reading nextest's listing: {error}"))?;
        let mut listing = Listing::default();
        for (binary, suite) in list.suites {
            for (test, case) in suite.testcases {
                // a test the filters match, else its binary noted where they left it out
                if case.filter.status == "matches" {
                    listing.tests.push(Listed {
                        binary: binary.clone(),
                        package: suite.package.clone(),
                        test,
                    });
                } else if case.filter.reason.as_deref() != Some("ignored") {
                    listing.filtered.insert(binary.clone());
                }
            }
        }
        Ok(listing)
    }

    /// Lists what a command line's nextest run would run, building its tests, cargo's output
    /// shown as it builds
    ///
    /// # Arguments
    ///
    /// * `args` - The command line
    /// * `cwd` - The working directory
    pub async fn list(args: &Args, cwd: &Path) -> anyhow::Result<Listing> {
        // nextest's listing, its build shown on standard error as it goes
        let output = tokio::process::Command::new(cargo::program(args))
            .args(args.nextest_list_args())
            .current_dir(cwd)
            .stdin(Stdio::null())
            .stderr(Stdio::inherit())
            .output()
            .await
            .map_err(|error| anyhow::anyhow!("running cargo nextest list: {error}"))?;
        anyhow::ensure!(
            output.status.success(),
            "cargo nextest list failed, so no test can be chosen"
        );
        Listing::read(&output.stdout)
    }
}

/// What reach knows: every test fn of its commit, and those that reach a change
#[derive(Debug, Clone, Default)]
pub struct ReachKnown {
    /// Every test fn, by its file and name
    pub fns: Vec<NamedTest>,
    /// Those that reach a change, by their places in `fns`
    pub reaching: BTreeSet<usize>,
}

impl ReachKnown {
    /// What reach answered
    ///
    /// # Arguments
    ///
    /// * `reaching` - The tests reaching the change, as central reef read them
    pub fn of(reaching: &TestsReaching) -> ReachKnown {
        ReachKnown {
            fns: reaching
                .tests
                .iter()
                .map(|test| NamedTest {
                    file: test.file.clone(),
                    path: test.name.clone(),
                })
                .collect(),
            reaching: reaching.reaching.iter().map(|at| *at as usize).collect(),
        }
    }
}

/// What a coverage map knows: every test it holds, and those whose items meet a change
#[derive(Debug, Clone, Default)]
pub struct CoverageKnown {
    /// Every test it holds, by its binary's id and its name
    pub tests: HashSet<(String, String)>,
    /// Those that ran an item that changed, or are one
    pub hit: HashSet<(String, String)>,
}

impl CoverageKnown {
    /// What a coverage map says of a change
    ///
    /// # Arguments
    ///
    /// * `kept` - The map
    /// * `changes` - What changed since its commit and since the base
    pub fn of(kept: &KeptCoverage, changes: &Changes) -> CoverageKnown {
        let mut known = CoverageKnown::default();
        for test in &kept.map.tests {
            let key = (test.binary.clone(), test.test.clone());
            // a test hit if its own fn or an item it ran changed
            let (own, ran) = kept.map.items_of(test);
            if own
                .into_iter()
                .chain(ran)
                .any(|item| changes.items.contains(item))
            {
                known.hit.insert(key.clone());
            }
            known.tests.insert(key);
        }
        known
    }
}

/// What the maps know of a change
#[derive(Debug, Clone, Default)]
pub struct Known {
    /// Reach, where it was read
    pub reach: Option<ReachKnown>,
    /// A coverage map, where one was read
    pub coverage: Option<CoverageKnown>,
}

/// Why a test was chosen
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Why {
    /// Its own fn changed or is new
    Changed,
    /// Its coverage holds an item that changed
    Coverage,
    /// It reaches an item that changed
    Reach,
    /// No map knows it
    Unknown,
    /// A file of its package, or of one it depends on, changed that no map speaks for
    Package,
}

/// One test chosen, by its place in the listing, and why
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Chosen {
    /// Its place in the listing
    pub at: usize,
    /// Why it was chosen, the first reason found
    pub why: Why,
}

/// The tests a change needs among those listed, each with why
///
/// # Arguments
///
/// * `listed` - The tests nextest lists
/// * `changes` - What changed since the base
/// * `known` - What the maps know of the change
/// * `packages` - The packages the run builds
pub fn select(
    listed: &[Listed],
    changes: &Changes,
    known: &Known,
    packages: &Packages,
) -> Vec<Chosen> {
    // the packages an unmapped file runs, with their dependents
    let mut fallen: BTreeSet<&str> = BTreeSet::new();
    for package in changes.fallback_packages() {
        match packages.dependents.get(package) {
            Some(dependents) => fallen.extend(dependents.iter().map(String::as_str)),
            None => {
                fallen.insert(package);
            }
        }
    }
    // the fns that changed and reach's test fns, each by the last segment of its path
    let changed: Vec<NamedTest> = changes
        .fns
        .iter()
        .map(|item| NamedTest {
            file: item.file.clone(),
            path: item.name.clone(),
        })
        .collect();
    let by_leaf = |tests: &[NamedTest]| -> HashMap<String, Vec<usize>> {
        let mut leaves: HashMap<String, Vec<usize>> = HashMap::new();
        for (at, test) in tests.iter().enumerate() {
            leaves.entry(test.leaf().to_string()).or_default().push(at);
        }
        leaves
    };
    let changed_leaves = by_leaf(&changed);
    let reach_leaves = known
        .reach
        .as_ref()
        .map(|reach| by_leaf(&reach.fns))
        .unwrap_or_default();
    let anything = !changes.is_empty();
    // each test, by the first reason that chooses it
    let mut chosen = Vec::new();
    for (at, test) in listed.iter().enumerate() {
        let result = nextest_result(&test.binary, &test.test);
        let leaf = test.test.rsplit("::").next().unwrap_or(&test.test);
        let matching = |tests: &[NamedTest], leaves: &HashMap<String, Vec<usize>>| -> Vec<usize> {
            leaves
                .get(leaf)
                .into_iter()
                .flatten()
                .copied()
                .filter(|&at| tests[at].matches(&result))
                .collect()
        };
        let key = (test.binary.clone(), test.test.clone());
        // its own fn changed or is new
        let why = if !matching(&changed, &changed_leaves).is_empty() {
            Some(Why::Changed)
        } else if known
            .coverage
            .as_ref()
            .is_some_and(|coverage| coverage.hit.contains(&key))
        {
            Some(Why::Coverage)
        } else {
            // reach's fns for it, and whether one reaches the change
            let fns = known
                .reach
                .as_ref()
                .map(|reach| (reach, matching(&reach.fns, &reach_leaves)));
            let reaches = fns
                .as_ref()
                .is_some_and(|(reach, fns)| fns.iter().any(|at| reach.reaching.contains(at)));
            let by_reach = fns.as_ref().is_some_and(|(_, fns)| !fns.is_empty());
            let by_coverage = known
                .coverage
                .as_ref()
                .is_some_and(|coverage| coverage.tests.contains(&key));
            if reaches {
                Some(Why::Reach)
            } else if anything && !by_reach && !by_coverage {
                Some(Why::Unknown)
            } else if fallen.contains(test.package.as_str()) {
                Some(Why::Package)
            } else {
                None
            }
        };
        if let Some(why) = why {
            chosen.push(Chosen { at, why });
        }
    }
    chosen
}

/// The filterset that runs the tests chosen, each named by its binary's id and its name, a
/// binary named alone where all of its tests are chosen and no filter left one out
///
/// # Arguments
///
/// * `listing` - What nextest lists
/// * `chosen` - The tests chosen
pub fn filterset(listing: &Listing, chosen: &[Chosen]) -> String {
    // each binary's tests, listed and chosen
    let mut listed: BTreeMap<&str, usize> = BTreeMap::new();
    for test in &listing.tests {
        *listed.entry(&test.binary).or_default() += 1;
    }
    let mut picked: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for chosen in chosen {
        let test = &listing.tests[chosen.at];
        picked.entry(&test.binary).or_default().push(&test.test);
    }
    // a binary whole, or its tests by name
    let terms: Vec<String> = picked
        .iter()
        .map(|(binary, tests)| {
            let whole =
                listed.get(binary) == Some(&tests.len()) && !listing.filtered.contains(*binary);
            match whole {
                true => format!("binary_id(={binary})"),
                false => {
                    let names: Vec<String> =
                        tests.iter().map(|test| format!("test(={test})")).collect();
                    format!("(binary_id(={binary}) & ({}))", names.join(" | "))
                }
            }
        })
        .collect();
    terms.join(" | ")
}

/// The filterset of every binary some chosen test is in, for when the tests by name won't fit
/// on a command line
///
/// # Arguments
///
/// * `listing` - What nextest lists
/// * `chosen` - The tests chosen
fn binaries_filterset(listing: &Listing, chosen: &[Chosen]) -> String {
    let binaries: BTreeSet<&str> = chosen
        .iter()
        .map(|chosen| listing.tests[chosen.at].binary.as_str())
        .collect();
    binaries
        .iter()
        .map(|binary| format!("binary_id(={binary})"))
        .collect::<Vec<String>>()
        .join(" | ")
}

/// What `reef test --affected` does once it has read what changed and the maps
#[derive(Debug)]
pub enum Prepared {
    /// Run nextest with this command line
    Run(Args),
    /// Run nothing: no test is affected
    Nothing,
}

/// Chooses the tests a change needs, saying what it read and chose, and returns what to run
///
/// # Arguments
///
/// * `tests` - What `reef test` was asked
/// * `args` - The command line, `--affected` leading it
/// * `err` - Where what it read and chose is said
pub async fn prepare<E: Write>(tests: &Tests, args: Args, err: &mut E) -> anyhow::Result<Prepared> {
    // the checkout the change is in, and the packages the run builds
    let checkout = Checkout::open(&tests.cwd).map_err(|error| {
        anyhow::anyhow!(
            "--affected reads a change from git, and {} is in no git checkout: {error:#}",
            tests.cwd.display()
        )
    })?;
    let packages = Packages::read(&args, &tests.cwd, checkout.root()).await?;
    // central reef, where it answers, for the node's start and the maps
    let central = central(tests).await;
    let named = args.affected.clone().flatten();
    let base = base(&checkout, named.as_deref(), central.as_ref()).await?;
    let Some(base) = base else {
        let _ = writeln!(
            err,
            "reef: --affected: this checkout has no commit yet; running the whole suite"
        );
        return Ok(Prepared::Run(args));
    };
    // what changed since the base, to the worktree as cargo builds it
    let worktree = checkout.snapshot()?;
    let changes = Changes::between(&checkout, &base.tree, &worktree, &packages)?;
    let since = format!("since {}", base.label);
    if changes.is_empty() {
        let _ = writeln!(
            err,
            "reef: --affected {since}: nothing a test notices changed, so no test runs"
        );
        return Ok(Prepared::Nothing);
    }
    let changed = format!(
        "{} in {} changed",
        counted(changes.items.len(), "item"),
        counted(changes.files.len(), "file")
    );
    if let Some(why) = changes.whole() {
        let _ = writeln!(
            err,
            "reef: --affected {since}: {changed}; running the whole suite: {why}"
        );
        return Ok(Prepared::Run(args));
    }
    // the maps, each read against what changed since its own commit as well
    let found = match &central {
        Some((client, project)) => {
            maps(&checkout, client, project, &worktree, &changes, &packages).await
        }
        None => None,
    };
    let served = found.is_some();
    let (known, read) = found.unwrap_or_default();
    if known.reach.is_none() && known.coverage.is_none() {
        let why = match (&central, served) {
            (None, _) => "central reef didn't answer",
            (Some(_), false) => "central reef is older than --affected, and reads it no maps",
            (Some(_), true) => "central reef keeps no map for this commit or its branch",
        };
        let _ = writeln!(
            err,
            "reef: --affected {since}: {changed}; running the whole suite: {why}"
        );
        return Ok(Prepared::Run(args));
    }
    // what nextest would run, and those of it the change needs
    let listing = Listing::list(&args, &tests.cwd).await?;
    let chosen = select(&listing.tests, &changes, &known, &packages);
    let fallen: Vec<String> = changes
        .unmapped
        .iter()
        .filter_map(|(path, fallback)| match fallback {
            Fallback::Package(package) => Some(format!("{path} runs {package}'s tests")),
            Fallback::Whole(_) => None,
        })
        .take(3)
        .collect();
    let fallen = match fallen.is_empty() {
        true => String::new(),
        false => format!("; {}, its dependents' too", fallen.join(", ")),
    };
    let running = format!(
        "{changed}; {}{fallen}; running {} of {}",
        read.join(", "),
        chosen.len(),
        counted(listing.tests.len(), "test")
    );
    if chosen.is_empty() {
        let _ = writeln!(err, "reef: --affected {since}: {running}");
        return Ok(Prepared::Nothing);
    }
    // by name, else by binary where the names won't fit on a command line
    let mut set = filterset(&listing, &chosen);
    let mut whole = "";
    if set.len() > FILTERSET_MAX {
        set = binaries_filterset(&listing, &chosen);
        whole = ", their binaries whole, since their names won't fit on a command line";
    }
    let _ = writeln!(err, "reef: --affected {since}: {running}{whole}");
    Ok(Prepared::Run(args.with_filterset(&set)))
}

/// A count with its noun, plural but for one: `1 item`, `2 items`
///
/// # Arguments
///
/// * `count` - The count
/// * `noun` - The noun, singular
fn counted(count: usize, noun: &str) -> String {
    match count {
        1 => format!("1 {noun}"),
        _ => format!("{count} {noun}s"),
    }
}

/// central reef's client and the project the working directory picks, or `None` where it
/// doesn't answer or picks none
///
/// # Arguments
///
/// * `tests` - What `reef test` was asked
async fn central(tests: &Tests) -> Option<(Client, Project)> {
    // the config named, else the one the service reads, and its credentials
    let mut conf = Conf::load(tests.conf.as_deref()).ok()?;
    conf.credentials = tests.credentials.clone();
    let client = Client::new(&conf).ok()?;
    let project = client.find_project(&tests.cwd).await.ok()??;
    Some((client, project))
}

/// The base a change is read since: the one named, else the start of the node the checkout is
/// on, else HEAD, or `None` for a checkout with no commit
///
/// # Arguments
///
/// * `checkout` - The checkout
/// * `named` - The base named after `--affected=`, if one was
/// * `central` - central reef's client and the project, where it answers
async fn base(
    checkout: &Checkout,
    named: Option<&str>,
    central: Option<&(Client, Project)>,
) -> anyhow::Result<Option<Base>> {
    let short = |sha: &str| sha.chars().take(7).collect::<String>();
    // the base named, which must be a commit
    if let Some(named) = named {
        let commit = checkout
            .commit(named)?
            .ok_or_else(|| anyhow::anyhow!("--affected={named} names no commit"))?;
        return Ok(Some(Base {
            label: format!("{named} ({})", short(&commit)),
            tree: commit,
        }));
    }
    // else the start of the node the checkout is on, carried forward
    if let Some((client, project)) = central
        && let Ok(Some(record)) = cli::worktree_record(client, project, checkout.root()).await
    {
        let (tree, _) = capture::sides(checkout, &record.start)?;
        return Ok(Some(Base {
            tree,
            label: format!(
                "{}'s start ({})",
                record.node.id,
                short(&record.start.start)
            ),
        }));
    }
    // else HEAD
    Ok(checkout.head()?.map(|head| Base {
        label: format!("HEAD ({})", short(&head)),
        tree: head,
    }))
}

/// The maps central reef keeps for the checkout's commit, each read against what changed since
/// its own commit as well as the base, with how each is said, such as `reach at 1a2b3c4
/// (HEAD)`; a map that can't be read is left out, and `None` is a service older than
/// `--affected` or one that didn't answer
///
/// # Arguments
///
/// * `checkout` - The checkout
/// * `client` - central reef's client
/// * `project` - The project
/// * `worktree` - The worktree's snapshot, by its full id
/// * `changes` - What changed since the base
/// * `packages` - The packages the run builds
async fn maps(
    checkout: &Checkout,
    client: &Client,
    project: &Project,
    worktree: &str,
    changes: &Changes,
    packages: &Packages,
) -> Option<(Known, Vec<String>)> {
    // the commit and its branches: its own first, then the default
    let head = checkout.head().ok().flatten();
    let branch = checkout.branch().ok().flatten();
    let default = checkout.default_branch().ok().flatten();
    let mut branches = vec![branch.clone()];
    if default.is_some() && default != branch {
        branches.push(default);
    }
    let query = MapsQuery {
        commit: head.clone(),
        branches,
    };
    let Ok(Some(found)) = client.code_maps(&project.name, &query).await else {
        return None;
    };
    let mut known = Known::default();
    let mut read = Vec::new();
    // reach, read against what changed since its commit too
    if let Some(at) = found.reach
        && let Some(since) = since_map(checkout, &at, worktree, changes, packages)
    {
        let items = ReachingQuery {
            items: since.items.iter().cloned().collect(),
        };
        if let Ok(Some(reaching)) = client
            .tests_reaching(&project.name, &at.commit, &items)
            .await
        {
            known.reach = Some(ReachKnown::of(&reaching));
            read.push(format!("reach at {}", aged(checkout, &at, head.as_deref())));
        }
    }
    // and the coverage map, likewise
    if let Some(at) = found.coverage
        && let Some(since) = since_map(checkout, &at, worktree, changes, packages)
        && let Ok(Some(kept)) = client.coverage(&project.name, &at.commit).await
    {
        known.coverage = Some(CoverageKnown::of(&kept, &since));
        read.push(format!(
            "coverage at {}",
            aged(checkout, &at, head.as_deref())
        ));
    }
    Some((known, read))
}

/// What changed since a map's commit, with what changed since the base, or `None` where this
/// checkout lacks the commit
///
/// # Arguments
///
/// * `checkout` - The checkout
/// * `at` - The map
/// * `worktree` - The worktree's snapshot, by its full id
/// * `changes` - What changed since the base
/// * `packages` - The packages the run builds
fn since_map(
    checkout: &Checkout,
    at: &MapAt,
    worktree: &str,
    changes: &Changes,
    packages: &Packages,
) -> Option<Changes> {
    // the map's commit, which must be here to diff
    checkout.commit(&at.commit).ok()??;
    let mut since = Changes::between(checkout, &at.commit, worktree, packages).ok()?;
    since.extend(changes);
    Some(since)
}

/// A map's commit as it is said, with how old it is: `1a2b3c4 (HEAD)`, `1a2b3c4 (5 commits
/// old, dirty)` or `1a2b3c4 (not in HEAD's history)`
///
/// # Arguments
///
/// * `checkout` - The checkout
/// * `at` - The map
/// * `head` - The commit HEAD is at, if any
fn aged(checkout: &Checkout, at: &MapAt, head: Option<&str>) -> String {
    let short: String = at.commit.chars().take(7).collect();
    // how many commits HEAD has that the map's lacks
    let age = match head {
        Some(head) if head == at.commit => "HEAD".to_string(),
        Some(head) => match checkout.is_ancestor(&at.commit, head) {
            Ok(true) => match checkout.commits_between(&at.commit, head) {
                Ok(1) => "1 commit old".to_string(),
                Ok(count) => format!("{count} commits old"),
                Err(_) => "in HEAD's history".to_string(),
            },
            _ => "not in HEAD's history".to_string(),
        },
        None => "with no HEAD to age it by".to_string(),
    };
    let dirty = if at.dirty { ", dirty" } else { "" };
    format!("{short} ({age}{dirty})")
}

#[cfg(test)]
mod tests {
    use super::*;
    use reef_api::code::{CoverageMap, TestCoverage};

    /// A lib with a struct, its impl, a free fn and a test module, numbered as written
    const LIB: &str = "\
use std::fmt;

/// A point
pub struct Point {
    pub x: u32,
    pub y: u32,
}

impl Point {
    pub fn sum(&self) -> u32 {
        self.x + self.y
    }

    pub fn max(&self) -> u32 {
        self.x.max(self.y)
    }
}

pub fn double(a: u32) -> u32 {
    a * 2
}

macro_rules! twice {
    ($e:expr) => { $e * 2 };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sums() {
        assert_eq!(Point { x: 1, y: 2 }.sum(), 3);
    }
}
";

    /// The items the lib's changed lines name on the worktree's side, by their names
    ///
    /// # Arguments
    ///
    /// * `lines` - The worktree's lines changed
    fn named(lines: &[u32]) -> (Vec<String>, Changes) {
        let mut changes = Changes::default();
        let side = Side {
            path: "src/lib.rs",
            text: LIB,
        };
        changes.add_lines(None, Some(side), &[], lines);
        let names = changes.items.iter().map(|item| item.name.clone()).collect();
        (names, changes)
    }

    /// A line of a fn's body names that fn alone, and it counts as a changed fn
    #[test]
    fn a_fns_line_names_the_fn() {
        let (names, changes) = named(&[20]);
        assert_eq!(names, ["double"]);
        assert_eq!(changes.fns.len(), 1);
        // a method's names the method, not its impl
        let (names, _) = named(&[11]);
        assert_eq!(names, ["Point::sum"]);
    }

    /// A field's line names the field and its struct, which reach holds
    #[test]
    fn a_fields_line_names_its_struct_too() {
        let (names, changes) = named(&[5]);
        assert_eq!(names, ["Point", "Point::x"]);
        assert!(changes.fns.is_empty());
    }

    /// An impl's head names every method it holds
    #[test]
    fn an_impls_head_names_its_members() {
        let (names, _) = named(&[9]);
        assert!(names.contains(&"Point::sum".to_string()), "{names:?}");
        assert!(names.contains(&"Point::max".to_string()), "{names:?}");
        assert!(!names.contains(&"double".to_string()), "{names:?}");
    }

    /// A `use` at the file's top names every item of the file
    #[test]
    fn a_files_own_line_names_every_item() {
        let (names, _) = named(&[1]);
        for name in ["", "Point", "Point::sum", "double", "tests::sums"] {
            assert!(names.contains(&name.to_string()), "{name} in {names:?}");
        }
    }

    /// A removed line names the base's item, which is no changed fn of the worktree's
    #[test]
    fn a_removed_line_names_the_bases_item() {
        let mut changes = Changes::default();
        let side = Side {
            path: "src/lib.rs",
            text: LIB,
        };
        changes.add_lines(Some(side), None, &[16], &[]);
        let names: Vec<&str> = changes
            .items
            .iter()
            .map(|item| item.name.as_str())
            .collect();
        assert_eq!(names, ["Point::max"]);
        assert!(changes.fns.is_empty());
    }

    /// A macro's definition changed runs its package's tests, whatever expanded it, and one
    /// outside every package the run builds nothing
    #[test]
    fn a_macros_definition_falls_back_to_its_package() {
        let (_, changes) = named(&[25]);
        let twice = CoveredItem {
            file: "src/lib.rs".to_string(),
            name: "twice".to_string(),
        };
        assert_eq!(changes.macros, BTreeSet::from([twice]));
        assert_eq!(changes.whole(), None);
        // in a package, it falls back to it, and outside every package it is left out
        let mut changes = Changes::default();
        for file in ["crates/core/src/lib.rs", "spikes/x1/src/lib.rs"] {
            changes.macros.insert(CoveredItem {
                file: file.to_string(),
                name: "twice".to_string(),
            });
        }
        changes.fall_back_macros(&packages());
        assert_eq!(
            changes.unmapped,
            BTreeMap::from([(
                "crates/core/src/lib.rs".to_string(),
                Fallback::Package("core".to_string())
            )])
        );
    }

    /// Blank lines and comments name nothing, so only the code's line counts
    #[test]
    fn comments_and_blank_lines_change_nothing() {
        use reef_api::revision::{FileStatus, Hunk, Line};
        let line = |kind, old, new, text: &str| Line {
            kind,
            old,
            new,
            text: text.to_string(),
            no_newline: false,
        };
        let diff = FileDiff {
            status: FileStatus::Modified,
            old_path: Some("src/lib.rs".to_string()),
            new_path: Some("src/lib.rs".to_string()),
            old_mode: None,
            new_mode: None,
            old_id: None,
            new_id: None,
            binary: false,
            too_large: false,
            hunks: vec![Hunk {
                old_start: 19,
                old_lines: 3,
                new_start: 19,
                new_lines: 3,
                lines: vec![
                    line(LineKind::Removed, Some(19), None, "    // a note"),
                    line(LineKind::Added, None, Some(19), ""),
                    line(LineKind::Added, None, Some(20), "    a * 3"),
                    line(LineKind::Context, Some(20), Some(21), "}"),
                ],
            }],
            outline: None,
        };
        assert_eq!(changed_lines(&diff), (vec![], vec![20]));
    }

    /// The packages of a checkout with a library and a tool that depends on it
    fn packages() -> Packages {
        let root = Path::new("/work/repo");
        let json = serde_json::json!({
            "packages": [
                {"name": "core", "id": "core-id", "manifest_path": "/work/repo/crates/core/Cargo.toml", "source": null},
                {"name": "tool", "id": "tool-id", "manifest_path": "/work/repo/crates/tool/Cargo.toml", "source": null},
                {"name": "serde", "id": "serde-id", "manifest_path": "/home/u/.cargo/registry/serde/Cargo.toml", "source": "registry+https://github.com/rust-lang/crates.io-index"}
            ],
            "resolve": {"nodes": [
                {"id": "core-id", "dependencies": ["serde-id"]},
                {"id": "tool-id", "dependencies": ["core-id"]},
                {"id": "serde-id", "dependencies": []}
            ]},
            "workspace_root": "/work/repo",
            "workspace_members": ["core-id", "tool-id"]
        });
        Packages::from_metadata(json.to_string().as_bytes(), root).unwrap()
    }

    /// A non-Rust file runs its package's tests and its dependents', a cargo file the whole
    /// suite, and a file outside every package nothing
    #[test]
    fn unmapped_files_fall_back_by_package() {
        let packages = packages();
        let both = BTreeSet::from(["core".to_string(), "tool".to_string()]);
        assert_eq!(packages.dependents["core"], both);
        assert_eq!(packages.members, both);
        // the code the maps speak for falls back to nothing
        assert_eq!(packages.fallback("crates/core/src/lib.rs"), None);
        // a file of a package's own, or its build script, runs its package
        for path in ["crates/core/assets/skill.md", "crates/core/build.rs"] {
            assert_eq!(
                packages.fallback(path),
                Some(Fallback::Package("core".to_string())),
                "{path}"
            );
        }
        // cargo's own files, of the workspace or a package, run the whole suite
        for path in [
            "Cargo.lock",
            "crates/tool/Cargo.toml",
            ".cargo/config.toml",
            "rust-toolchain.toml",
        ] {
            assert!(
                matches!(packages.fallback(path), Some(Fallback::Whole(_))),
                "{path}"
            );
        }
        // a file outside every package, another workspace's cargo file, or a lock file other
        // than the workspace's, is left out
        for path in [
            "docs/src/test-runs.md",
            "plan/src/overview.md",
            "spikes/x1/Cargo.toml",
            "crates/core/Cargo.lock",
        ] {
            assert_eq!(packages.fallback(path), None, "{path}");
        }
    }

    /// The fixture crate's tests, as nextest lists them
    fn listing() -> Listing {
        Listing::read(include_bytes!("fixtures/nextest-list.json")).unwrap()
    }

    /// nextest's listing names each test its filters match by its binary and package, an
    /// ignored test left out without counting as filtered
    #[test]
    fn the_listing_reads_nextests_json() {
        let listing = listing();
        let names: Vec<(&str, &str)> = listing
            .tests
            .iter()
            .map(|test| (test.binary.as_str(), test.test.as_str()))
            .collect();
        assert_eq!(
            names,
            [
                ("fixture", "tests::adds"),
                ("fixture", "tests::doubles"),
                ("fixture::more", "more_adds"),
                ("fixture::more", "more_doubles"),
            ]
        );
        assert!(listing.tests.iter().all(|test| test.package == "fixture"));
        assert!(listing.filtered.is_empty());
    }

    /// The tests chosen: a changed one, one coverage hits, one reach finds, one no map knows,
    /// and one a package's file runs, each for its first reason
    #[test]
    fn select_joins_coverage_reach_and_new_tests() {
        let listing = listing();
        let item = |file: &str, name: &str| CoveredItem {
            file: file.to_string(),
            name: name.to_string(),
        };
        let named = |file: &str, path: &str| NamedTest {
            file: file.to_string(),
            path: path.to_string(),
        };
        // `doubles` changed, and `tests::doubles` is the lib's changed test fn
        let mut changes = Changes::default();
        changes.items.insert(item("src/lib.rs", "doubles"));
        changes.fns.insert(item("src/lib.rs", "tests::doubles"));
        // reach knows every test fn, and `more_doubles` reaches the change
        let reach = ReachKnown {
            fns: vec![
                named("src/lib.rs", "tests::adds"),
                named("src/lib.rs", "tests::doubles"),
                named("tests/more.rs", "more_adds"),
                named("tests/more.rs", "more_doubles"),
            ],
            reaching: BTreeSet::from([3]),
        };
        let known = Known {
            reach: Some(reach),
            coverage: None,
        };
        let packages = Packages::default();
        let picked = |known: &Known, changes: &Changes| -> Vec<(String, Why)> {
            select(&listing.tests, changes, known, &packages)
                .into_iter()
                .map(|chosen| (listing.tests[chosen.at].test.clone(), chosen.why))
                .collect()
        };
        assert_eq!(
            picked(&known, &changes),
            [
                ("tests::doubles".to_string(), Why::Changed),
                ("more_doubles".to_string(), Why::Reach),
            ]
        );
        // a coverage map that holds `more_adds` hitting the change chooses it too
        let kept = KeptCoverage {
            commit: "7a66".to_string(),
            at: 0,
            author: Default::default(),
            map: CoverageMap {
                version: 1,
                branch: None,
                dirty: false,
                run: None,
                items: vec![
                    item("tests/more.rs", "more_adds"),
                    item("src/lib.rs", "doubles"),
                ],
                tests: vec![TestCoverage {
                    binary: "fixture::more".to_string(),
                    test: "more_adds".to_string(),
                    test_fn: Some(0),
                    ran: vec![1],
                }],
            },
        };
        let known = Known {
            coverage: Some(CoverageKnown::of(&kept, &changes)),
            ..known
        };
        assert_eq!(picked(&known, &changes).len(), 3);
        // a test no map knows runs whenever anything changed
        let mut unknown = known.clone();
        if let Some(reach) = unknown.reach.as_mut() {
            reach.fns.truncate(3);
        }
        unknown.coverage = None;
        assert!(picked(&unknown, &changes).contains(&("more_doubles".to_string(), Why::Unknown)));
        // and a package's file runs its tests
        let mut fallen = Changes::default();
        fallen.unmapped.insert(
            "assets/data.txt".to_string(),
            Fallback::Package("fixture".to_string()),
        );
        assert_eq!(picked(&known, &fallen).len(), 4);
    }

    /// The filterset names each test by its binary's id and its name, and a binary alone where
    /// all of its tests are chosen
    #[test]
    fn the_filterset_names_each_test_exactly() {
        let listing = listing();
        let chosen = |at: &[usize]| -> Vec<Chosen> {
            at.iter()
                .map(|&at| Chosen {
                    at,
                    why: Why::Reach,
                })
                .collect()
        };
        assert_eq!(
            filterset(&listing, &chosen(&[1, 2, 3])),
            "(binary_id(=fixture) & (test(=tests::doubles))) | binary_id(=fixture::more)"
        );
        // a binary a filter left a test of out is never named whole
        let mut filtered = listing.clone();
        filtered.filtered.insert("fixture::more".to_string());
        assert_eq!(
            filterset(&filtered, &chosen(&[2, 3])),
            "(binary_id(=fixture::more) & (test(=more_adds) | test(=more_doubles)))"
        );
        assert_eq!(
            binaries_filterset(&listing, &chosen(&[0, 3])),
            "binary_id(=fixture) | binary_id(=fixture::more)"
        );
    }
}
