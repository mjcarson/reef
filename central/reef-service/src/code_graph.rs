//! The code graph (C194, C203): a commit's crates, their modules and their modules' items, with
//! the edges between them, opened in place, from the code and the edges central reef keeps
//!
//! - **A crate is a package's directory and a name.** The directory is a file's path before its
//!   `src/`, `tests/`, `benches/` or `examples/`, or its `build.rs`, and the name is its module
//!   path's first segment, so two packages' `tests/remote.rs` are two crates.
//! - **A module is a file's module path,** or an inline module's below it, within its crate.
//! - **Opened in place (C203).** Every crate is drawn; an open crate holds its modules, and an
//!   open module whose crate is open holds its items.
//! - **A type holds its members.** Its variants, its fields and the methods its impls in the
//!   module give it are drawn inside it, and an impl of a type from elsewhere is a group of its
//!   own.
//! - **Arrows between what is shown.** An edge between two items is drawn between the nearest
//!   shown boxes holding them, one arrow counting every edge between its ends. Calls are drawn
//!   solid, uses and implements dashed. Maybe calls aren't drawn, and contains are the groups.
//! - **Badged by ties.** Each box counts the ties naming it, or naming the items it holds, and
//!   how many of them are flagged.
//! - **Found by name and path (C203).** A search of a commit's names and paths lists the crates,
//!   modules and items that hold its text, best first.
//! - **The tests that reach an item** are read from each test fn's reach (C195,
//!   [`reach`]): kept by the ingest that made the commit a branch's newest, or walked as the
//!   commit is indexed where none is kept.
//! - **A fn's calls (C208, [`calls`]):** every fn a fn reaches by its calls, to a depth, each
//!   drawn once in its crate and module, the start first, past a cap folded and counted.
//! - **Code inlined (C209, [`inlined`]):** each call's lines are kept, so an arrow from a fn
//!   drawn as itself names the lines of the calls it stands for, and a graph asked with code
//!   gives each fn's box its lines, numbered and highlighted.

use reef_api::code::{
    CallsDrawn, CodeArrow, CodeBlob, CodeFile, CodeFound, CodeGraph, CodeItem, CodeKind, CodeNode,
    CodeOpen, EdgeKind, plain,
};
use reef_model::code::{CodeLink, FlaggedTie, ItemKind, Tie, TieChange};
use std::collections::{BTreeMap, HashMap};
use std::sync::OnceLock;

pub mod calls;
pub mod inlined;
pub mod reach;
pub mod values;

pub use reach::{KeptReach, REACH_VERSION, Reach, TestReach};
pub use values::{Binding, Chains, FileValues, Slot, Step};

/// The directories a package keeps its targets' sources in, below its own
const TARGET_DIRS: [&str; 4] = ["src", "tests", "benches", "examples"];

/// One crate of a commit: a package's directory and a name
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Crate {
    /// Its package's directory from the repo's root, empty for the repo's own
    pub dir: String,
    /// Its name, its modules' paths' first segment
    pub name: String,
    /// What its box says: its name, with its directory where another crate shares the name
    pub label: String,
}

impl Crate {
    /// Its id, as its box and a level name it
    pub fn id(&self) -> String {
        format!("crate:{}#{}", self.dir, self.name)
    }
}

/// One module of a crate: a file's, or an inline one's below it
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Module {
    /// The crate it is in, by its index
    pub krate: usize,
    /// Its path within its crate, its crate's name first
    pub path: String,
    /// Its items, by their indexes, in their files' order
    pub items: Vec<usize>,
}

/// One item of a commit, where it sits
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Placed {
    /// Its file's path from the repo's root
    pub file: String,
    /// The item
    pub item: CodeItem,
    /// The module it is in, by its index
    pub module: usize,
    /// Its name below its module: `Rust::items` for `<Rust as Grammar>::items` in `rust`, and
    /// `works` for `tests::works` in `tests`
    pub rel: String,
    /// Whether it is a test fn: a fn whose attributes hold `#[test]` or a path ending `::test`
    pub test: bool,
    /// What it is a member of, by its name below its module, if anything is
    owner: Option<String>,
}

impl Placed {
    /// Its id, as its box names it: its file, then its name in it
    pub fn id(&self) -> String {
        format!("{}::{}", self.file, self.item.name)
    }

    /// Whether it is drawn as an item: not a module of its own, the file's or an inline one
    pub fn drawn(&self) -> bool {
        self.item.kind != ItemKind::Mod
    }

    /// Whether a crate or a module counts it among its items: not a module, nor an impl block,
    /// whose members are counted instead
    fn counted(&self) -> bool {
        !matches!(self.item.kind, ItemKind::Mod | ItemKind::Impl)
    }
}

/// How many ties name an item, and how many of those are flagged
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Badge {
    /// The ties naming it
    pub tied: u32,
    /// Those flagged
    pub flagged: u32,
}

impl Badge {
    /// Adds another's counts to its own
    ///
    /// # Arguments
    ///
    /// * `other` - The other
    fn add(&mut self, other: Badge) {
        self.tied += other.tied;
        self.flagged += other.flagged;
    }
}

/// The badges of a commit's items, by their indexes, those no tie names left out
pub type Badges = HashMap<usize, Badge>;

/// One edge between a commit's items, as the service keeps it: the file and the name it starts
/// at, what it says, and the file and the name it ends at
pub type EdgeRef<'a> = (&'a str, &'a str, EdgeKind, &'a str, &'a str);

/// A commit's code, indexed for its graph: its crates, modules and items, and the edges between
/// its items both ways
#[derive(Debug, Default)]
pub struct Index {
    /// Its crates, by directory then name
    pub crates: Vec<Crate>,
    /// Its modules, by crate then path
    pub modules: Vec<Module>,
    /// Its items, by file then place
    pub items: Vec<Placed>,
    /// Each item's index, by its file and its name
    at: HashMap<(String, String), usize>,
    /// Each file's items, by their indexes
    files: HashMap<String, Vec<usize>>,
    /// Each crate's index, by its id
    crate_ids: HashMap<String, usize>,
    /// Each module's index, by its id
    module_ids: HashMap<String, usize>,
    /// The edges out of each item: the item each ends at, and what it says
    out: Vec<Vec<(usize, EdgeKind)>>,
    /// The edges into each item: the item each starts at, and what it says
    into: Vec<Vec<(usize, EdgeKind)>>,
    /// Each test fn's reach, and each item's tests from it, none until it is given one (C195)
    reach: Reach,
    /// The lines of its caller's file each call between two items is written on, in order, by
    /// the caller and the callee, none until it is given them (C209)
    call_lines: HashMap<(usize, usize), Vec<u32>>,
    /// Each file's values, where its blob keeps them (C210)
    values: Vec<FileValues>,
    /// Each file with values, by its path, its index among them
    values_at: HashMap<String, u32>,
    /// The fns each call resolves to, and how, by its file among those with values and its
    /// name's 1-based line and column, none until it is given them (C210)
    sites: HashMap<(u32, u32, u32), Vec<(usize, EdgeKind)>>,
    /// What the commit's values do, built the first time a value is followed (C210)
    chains: OnceLock<Chains>,
}

/// A package's directory, from the path of one of its files: what comes before its first
/// target directory or its `build.rs`, or empty for the repo's own
///
/// # Arguments
///
/// * `path` - The file's path from the repo's root
///
/// # Examples
///
/// ```
/// use reef_service::code_graph::package_dir;
///
/// assert_eq!(package_dir("central/reef-app/src/canvas/mod.rs"), "central/reef-app");
/// assert_eq!(package_dir("crates/reef/tests/remote.rs"), "crates/reef");
/// assert_eq!(package_dir("xtask/build.rs"), "xtask");
/// assert_eq!(package_dir("src/lib.rs"), "");
/// ```
pub fn package_dir(path: &str) -> String {
    // each directory down the path, until one a target's sources sit in, or the build script
    let parts: Vec<&str> = path.split('/').collect();
    for (at, part) in parts.iter().enumerate() {
        let last = at + 1 == parts.len();
        if (!last && TARGET_DIRS.contains(part)) || (last && *part == "build.rs") {
            return parts[..at].join("/");
        }
    }
    // a file in no target's directory is its own directory's
    parts[..parts.len().saturating_sub(1)].join("/")
}

/// Whether a fn's attributes, written above it in its source, mark it a test: `#[test]`, or an
/// attribute whose path ends `::test`, such as `#[tokio::test]`
///
/// # Arguments
///
/// * `source` - The fn's source, its attributes and doc comments first
///
/// # Examples
///
/// ```
/// use reef_service::code_graph::is_test;
///
/// assert!(is_test("/// Works\n#[test]\nfn works() {}\n"));
/// assert!(is_test("#[tokio::test(flavor = \"multi_thread\")]\nasync fn works() {}\n"));
/// assert!(!is_test("#[test_case(1)]\n#[inline]\nfn works() {}\n"));
/// assert!(!is_test("fn works() {\n    #[test]\n}\n"));
/// ```
pub fn is_test(source: &str) -> bool {
    marks_test(source.lines())
}

/// Whether the lines written above a fn, its attributes and doc comments, mark it a test, as
/// [`is_test`] says, read up to the first line that is neither
///
/// # Arguments
///
/// * `lines` - The fn's lines, from its span's first
fn marks_test<'a>(lines: impl IntoIterator<Item = &'a str>) -> bool {
    for line in lines {
        let line = line.trim_start();
        // past the attributes and doc comments is the fn itself
        let Some(attribute) = line.strip_prefix("#[") else {
            if line.starts_with("//") || line.is_empty() {
                continue;
            }
            return false;
        };
        // the attribute's path, up to its arguments or its end
        let path: String = attribute
            .chars()
            .take_while(|c| c.is_alphanumeric() || *c == '_' || *c == ':')
            .collect();
        if path == "test" || path.ends_with("::test") {
            return true;
        }
    }
    false
}

/// The inline module an item of a file is in, by its path below the file's module, if it is in
/// one
///
/// A type, a trait or an inline module is in the module its owner names. Any other item's plain
/// name, or an impl block's type, starts with the inline module it is in.
///
/// # Arguments
///
/// * `item` - The item
/// * `inline` - The file's inline modules, by their paths below it
fn inline_of(item: &CodeItem, inline: &[&str]) -> Option<String> {
    match item.kind {
        // the file's own module is in none
        ItemKind::Mod if item.name.is_empty() => None,
        // these name the module they are in as their owner
        ItemKind::Mod | ItemKind::Struct | ItemKind::Enum | ItemKind::Union | ItemKind::Trait => {
            item.owner.clone()
        }
        // the rest are named after it, or an impl after its type, which is
        _ => {
            let named = match item.kind {
                ItemKind::Impl => item.owner.clone().unwrap_or_default(),
                _ => plain(&item.name),
            };
            inline
                .iter()
                .filter(|module| named.starts_with(&format!("{module}::")))
                .max_by_key(|module| module.len())
                .map(|module| module.to_string())
        }
    }
}

impl Index {
    /// Indexes a commit's code: its files, the blobs they name, and its edges
    ///
    /// A file whose blob isn't given, or keeps no items, holds nothing.
    ///
    /// # Arguments
    ///
    /// * `files` - The commit's files
    /// * `blobs` - Their blobs, by id
    /// * `edges` - The edges between its items
    pub fn build<'a>(
        files: &[CodeFile],
        blobs: &HashMap<String, CodeBlob>,
        edges: impl IntoIterator<Item = EdgeRef<'a>>,
    ) -> Index {
        // each file's package and crate name, and the crates they make, by directory then name
        let mut keyed: BTreeMap<(String, String), Vec<&CodeFile>> = BTreeMap::new();
        for file in files {
            let name = file.module.split("::").next().unwrap_or_default();
            let name = match name.is_empty() {
                true => "(no crate)".to_string(),
                false => name.to_string(),
            };
            keyed
                .entry((package_dir(&file.path), name))
                .or_default()
                .push(file);
        }
        let mut names: HashMap<&str, usize> = HashMap::new();
        for (_, name) in keyed.keys() {
            *names.entry(name.as_str()).or_default() += 1;
        }
        let mut index = Index::default();
        for (dir, name) in keyed.keys() {
            // a name another crate shares says its directory too
            let label = match names.get(name.as_str()).copied().unwrap_or_default() > 1 {
                true if dir.is_empty() => format!("{name} (.)"),
                true => format!("{name} ({dir})"),
                false => name.clone(),
            };
            let krate = Crate {
                dir: dir.clone(),
                name: name.clone(),
                label,
            };
            index.crate_ids.insert(krate.id(), index.crates.len());
            index.crates.push(krate);
        }
        // each file's items, in their modules, by crate then module path
        let mut modules: BTreeMap<(usize, String), Vec<usize>> = BTreeMap::new();
        for (krate, ((_, name), files)) in keyed.iter().enumerate() {
            for file in files {
                let Some(blob) = blobs.get(&file.blob) else {
                    continue;
                };
                // its values, where its blob keeps them (C210)
                if let Some(values) = &blob.values {
                    index
                        .values_at
                        .insert(file.path.clone(), index.values.len() as u32);
                    index.values.push(FileValues {
                        path: file.path.clone(),
                        values: values.clone(),
                    });
                }
                let base = match file.module.is_empty() {
                    true => name.clone(),
                    false => file.module.clone(),
                };
                // its text's lines, split once, which a fn's attributes are read from
                let lines: Vec<&str> = blob
                    .text
                    .as_deref()
                    .map(|text| text.lines().collect())
                    .unwrap_or_default();
                let inline: Vec<&str> = blob
                    .items
                    .iter()
                    .filter(|item| item.kind == ItemKind::Mod && !item.name.is_empty())
                    .map(|item| item.name.as_str())
                    .collect();
                // the file's own module is there though it holds nothing else
                modules.entry((krate, base.clone())).or_default();
                for item in &blob.items {
                    let below = inline_of(item, &inline);
                    // an inline module is a module of its own, as well as an item of its parent
                    if item.kind == ItemKind::Mod && !item.name.is_empty() {
                        modules
                            .entry((krate, format!("{base}::{}", item.name)))
                            .or_default();
                    }
                    let module = match &below {
                        Some(below) => format!("{base}::{below}"),
                        None => base.clone(),
                    };
                    // its name and its owner's below its module, and whether it is a test
                    let unqualified = |name: String| match &below {
                        Some(below) if item.kind != ItemKind::Mod => name
                            .strip_prefix(&format!("{below}::"))
                            .map(str::to_string)
                            .unwrap_or(name),
                        _ => name,
                    };
                    let rel = unqualified(plain(&item.name));
                    let owner = item.owner.clone().map(unqualified);
                    let start = (item.span.start as usize).saturating_sub(1);
                    let end = (item.span.end as usize).min(lines.len());
                    let test = item.kind == ItemKind::Fn
                        && start < end
                        && marks_test(lines[start..end].iter().copied());
                    let at = index.items.len();
                    index.at.insert((file.path.clone(), item.name.clone()), at);
                    index.files.entry(file.path.clone()).or_default().push(at);
                    modules.entry((krate, module)).or_default().push(at);
                    index.items.push(Placed {
                        file: file.path.clone(),
                        item: item.clone(),
                        module: usize::MAX,
                        rel,
                        test,
                        owner,
                    });
                }
            }
        }
        // each module, its items told where they are
        for ((krate, path), items) in modules {
            let at = index.modules.len();
            for &item in &items {
                index.items[item].module = at;
            }
            let module = Module { krate, path, items };
            index.module_ids.insert(index.module_id(&module), at);
            index.modules.push(module);
        }
        // and the edges both ways, between items it holds
        index.out = vec![Vec::new(); index.items.len()];
        index.into = vec![Vec::new(); index.items.len()];
        for (path, from, kind, to_path, to) in edges {
            let ends = (
                index.at.get(&(path.to_string(), from.to_string())),
                index.at.get(&(to_path.to_string(), to.to_string())),
            );
            if let (Some(&from), Some(&to)) = ends {
                index.out[from].push((to, kind));
                index.into[to].push((from, kind));
            }
        }
        index
    }

    /// A module's id, as its box and a level name it
    ///
    /// # Arguments
    ///
    /// * `module` - The module
    fn module_id(&self, module: &Module) -> String {
        format!("mod:{}#{}", self.crates[module.krate].dir, module.path)
    }

    /// The id of the module an item is in
    ///
    /// # Arguments
    ///
    /// * `item` - The item, by its index
    pub fn module_of(&self, item: usize) -> String {
        self.module_id(&self.modules[self.items[item].module])
    }

    /// An item's path within its crate: its module's path, then its name below it
    ///
    /// # Arguments
    ///
    /// * `item` - The item, by its index
    pub fn path_of(&self, item: usize) -> String {
        let placed = &self.items[item];
        let module = &self.modules[placed.module].path;
        match placed.rel.is_empty() {
            true => module.clone(),
            false => format!("{module}::{}", placed.rel),
        }
    }

    /// The item of a file a name names: the one named so exactly, else the one whose plain
    /// name it is, if one alone is
    ///
    /// # Arguments
    ///
    /// * `file` - The file's path from the repo's root
    /// * `name` - The item's name in the file, or its plain name
    pub fn find(&self, file: &str, name: &str) -> Option<usize> {
        // an exact name is the one it names
        if let Some(&at) = self.at.get(&(file.to_string(), name.to_string())) {
            return Some(at);
        }
        // else the one item whose plain name it is
        let matching: Vec<usize> = self
            .files
            .get(file)?
            .iter()
            .copied()
            .filter(|&at| plain(&self.items[at].item.name) == name)
            .collect();
        match matching.as_slice() {
            [at] => Some(*at),
            _ => None,
        }
    }

    /// The item a tie names today, and how it changed since it was stamped: the item it moved
    /// to for a moved one, and none for one gone
    ///
    /// # Arguments
    ///
    /// * `link` - The tie's link as written
    /// * `tie` - Its stamp
    /// * `flagged` - Its section's or its note's flagged ties
    pub fn tied(
        &self,
        link: &str,
        tie: &Tie,
        flagged: &[FlaggedTie],
    ) -> Option<(usize, Option<TieChange>)> {
        let change = flagged
            .iter()
            .find(|flag| flag.link == link)
            .map(|flag| flag.change.clone());
        match &change {
            // a gone item is nowhere to badge
            Some(TieChange::Gone) => None,
            // a moved one is where it went
            Some(TieChange::Moved { to }) => {
                let to = CodeLink::parse(to).ok()?;
                Some((self.find(&to.path, &to.name)?, change))
            }
            // and any other is where its stamp names it
            _ => {
                let at = CodeLink::parse(link).ok()?;
                Some((self.find(&at.path, &tie.name)?, change))
            }
        }
    }

    /// The index with each test fn's reach, kept or walked (C195)
    ///
    /// # Arguments
    ///
    /// * `reach` - Its test fns' reach
    pub fn with_reach(mut self, reach: Reach) -> Index {
        self.reach = reach;
        self
    }

    /// The index with the lines each call between its items is written on, from its edges'
    /// ends, so a fn's arrows can leave from its lines (C209)
    ///
    /// # Arguments
    ///
    /// * `ends` - Each edge, with the lines of its own file it is written on
    pub fn with_call_lines<'a>(
        mut self,
        ends: impl IntoIterator<Item = (EdgeRef<'a>, &'a [u32])>,
    ) -> Index {
        for ((path, from, kind, to_path, to), lines) in ends {
            // only calls between items it holds
            if kind != EdgeKind::Calls || lines.is_empty() {
                continue;
            }
            let ends = (
                self.at.get(&(path.to_string(), from.to_string())),
                self.at.get(&(to_path.to_string(), to.to_string())),
            );
            if let (Some(&from), Some(&to)) = ends {
                self.call_lines
                    .entry((from, to))
                    .or_default()
                    .extend_from_slice(lines);
            }
        }
        // each pair's lines in order
        for lines in self.call_lines.values_mut() {
            lines.sort_unstable();
        }
        self
    }

    /// The index with the fns each call resolves to, by its file and its name's line and column,
    /// from its edges' ends, so a value can step through its calls (C210)
    ///
    /// # Arguments
    ///
    /// * `ends` - Each edge, with the sites of its own file its calls are written at
    pub fn with_call_sites<'a>(
        mut self,
        ends: impl IntoIterator<Item = (EdgeRef<'a>, &'a [(u32, u32)])>,
    ) -> Index {
        for ((path, _, kind, to_path, to), sites) in ends {
            // only calls from a file with values, to an item it holds
            if !matches!(kind, EdgeKind::Calls | EdgeKind::Maybe) || sites.is_empty() {
                continue;
            }
            let Some(&file) = self.values_at.get(path) else {
                continue;
            };
            let Some(&to) = self.at.get(&(to_path.to_string(), to.to_string())) else {
                continue;
            };
            for &(line, col) in sites {
                let targets = self.sites.entry((file, line, col)).or_default();
                if !targets.iter().any(|(at, _)| *at == to) {
                    targets.push((to, kind));
                }
            }
        }
        self
    }

    /// The lines of its caller's file each call from one item to another is written on, in
    /// order, or none for items with no calls between them (C209)
    ///
    /// # Arguments
    ///
    /// * `from` - The caller, by its index
    /// * `to` - The callee, by its index
    pub fn call_lines(&self, from: usize, to: usize) -> &[u32] {
        self.call_lines.get(&(from, to)).map_or(&[], Vec::as_slice)
    }

    /// Whether a box is an item's own, rather than a group or a type standing for it (C209)
    ///
    /// # Arguments
    ///
    /// * `nodes` - The boxes shown
    /// * `at` - The box
    /// * `item` - The item, by its index
    fn is_own_box(&self, nodes: &[CodeNode], at: usize, item: usize) -> bool {
        let placed = &self.items[item];
        let node = &nodes[at];
        node.name.as_deref() == Some(placed.item.name.as_str())
            && node.file.as_deref() == Some(placed.file.as_str())
    }

    /// Each test fn's reach, and each item's tests from it (C195)
    pub fn reach(&self) -> &Reach {
        &self.reach
    }

    /// The test fns that reach an item, each with how many edges it is from them, nearest
    /// first, read from the index's reach
    ///
    /// # Arguments
    ///
    /// * `item` - The item, by its index
    pub fn tests_reaching(&self, item: usize) -> &[(usize, u32)] {
        self.reach.tests_of(item)
    }

    /// The edges out of an item: each item it ends at, and what it says
    ///
    /// # Arguments
    ///
    /// * `item` - The item, by its index
    pub fn out_of(&self, item: usize) -> &[(usize, EdgeKind)] {
        &self.out[item]
    }

    /// The id of the crate an item is in (C203)
    ///
    /// # Arguments
    ///
    /// * `item` - The item, by its index
    pub fn crate_of(&self, item: usize) -> String {
        self.crates[self.modules[self.items[item].module].krate].id()
    }

    /// The code graph with some crates and modules open: every crate, each open crate's modules
    /// in its box and each open module's items in its, with the arrows between the nearest shown
    /// boxes holding each edge's ends (C203)
    ///
    /// # Arguments
    ///
    /// * `open` - The crates and modules open; any the commit lacks is left out of the answer
    /// * `badges` - Each item's ties
    pub fn opened(&self, open: &CodeOpen, badges: &Badges) -> Drawn {
        // each crate's modules, in their order
        let mut modules_of: Vec<Vec<usize>> = vec![Vec::new(); self.crates.len()];
        for (module, m) in self.modules.iter().enumerate() {
            modules_of[m.krate].push(module);
        }
        // each crate, then each open crate's modules, then each open module's items, and where
        // each item is drawn: its own box, or the nearest shown box holding it
        let mut nodes = Vec::new();
        let mut item_box = vec![usize::MAX; self.items.len()];
        for (krate, modules) in modules_of.iter().enumerate() {
            let crate_at = nodes.len();
            nodes.push(self.crate_node(krate, modules, badges));
            let crate_open = open.crates.contains(&self.crates[krate].id());
            for &module in modules {
                let m = &self.modules[module];
                // a closed crate's items are drawn as it
                if !crate_open {
                    for &item in &m.items {
                        item_box[item] = crate_at;
                    }
                    continue;
                }
                let module_at = nodes.len();
                nodes.push(self.module_node(module, badges, crate_at));
                // and a closed module's as it
                if open.modules.contains(&self.module_id(m)) {
                    self.module_items(module, module_at, badges, &mut nodes, &mut item_box);
                } else {
                    for &item in &m.items {
                        item_box[item] = module_at;
                    }
                }
            }
        }
        // the crates and modules open that the commit holds, a module open in a closed crate
        // too, which shows once its crate opens
        let answered = CodeOpen {
            crates: open
                .crates
                .iter()
                .filter(|id| self.crate_ids.contains_key(*id))
                .cloned()
                .collect(),
            modules: open
                .modules
                .iter()
                .filter(|id| self.module_ids.contains_key(*id))
                .cloned()
                .collect(),
        };
        let arrows = self.arrows(&nodes, &item_box);
        Drawn {
            open: answered,
            nodes,
            arrows,
            calls: None,
        }
    }

    /// The badge of every item a crate or a module holds, summed
    ///
    /// # Arguments
    ///
    /// * `items` - Its items, by their indexes
    /// * `badges` - Each item's ties
    fn summed(items: impl IntoIterator<Item = usize>, badges: &Badges) -> Badge {
        let mut sum = Badge::default();
        for item in items {
            if let Some(badge) = badges.get(&item) {
                sum.add(*badge);
            }
        }
        sum
    }

    /// A crate's box
    ///
    /// # Arguments
    ///
    /// * `krate` - The crate, by its index
    /// * `modules` - Its modules, by their indexes
    /// * `badges` - Each item's ties
    fn crate_node(&self, krate: usize, modules: &[usize], badges: &Badges) -> CodeNode {
        let c = &self.crates[krate];
        let items: Vec<usize> = modules
            .iter()
            .flat_map(|&module| self.modules[module].items.iter().copied())
            .collect();
        let badge = Index::summed(items.iter().copied(), badges);
        CodeNode {
            id: c.id(),
            label: c.label.clone(),
            path: match c.dir.is_empty() {
                true => c.name.clone(),
                false => format!("{} {}", c.name, c.dir),
            },
            kind: CodeKind::Crate,
            parent: None,
            file: None,
            name: None,
            module: None,
            items: items.iter().filter(|&&i| self.items[i].counted()).count() as u32,
            tied: badge.tied,
            flagged: badge.flagged,
            test: false,
            signature: None,
            more: 0,
            folded: 0,
            code: None,
            lit: Vec::new(),
        }
    }

    /// A module's box in its crate's, labelled by its path below its crate, or its crate's name
    /// for its root
    ///
    /// # Arguments
    ///
    /// * `module` - The module, by its index
    /// * `badges` - Each item's ties
    /// * `parent` - Its crate's box
    fn module_node(&self, module: usize, badges: &Badges, parent: usize) -> CodeNode {
        let m = &self.modules[module];
        let name = &self.crates[m.krate].name;
        let label = m
            .path
            .strip_prefix(&format!("{name}::"))
            .unwrap_or(&m.path)
            .to_string();
        let badge = Index::summed(m.items.iter().copied(), badges);
        CodeNode {
            id: self.module_id(m),
            label,
            path: m.path.clone(),
            kind: CodeKind::Module,
            parent: Some(parent),
            file: None,
            name: None,
            module: None,
            items: m.items.iter().filter(|&&i| self.items[i].counted()).count() as u32,
            tied: badge.tied,
            flagged: badge.flagged,
            test: false,
            signature: None,
            more: 0,
            folded: 0,
            code: None,
            lit: Vec::new(),
        }
    }

    /// An item's box, a fn's carrying its signature (C204)
    ///
    /// # Arguments
    ///
    /// * `item` - The item, by its index
    /// * `label` - What its box says
    /// * `badges` - Each item's ties
    /// * `parent` - The group it is drawn in: its module's box, or a type's or an impl's
    fn item_node(&self, item: usize, label: String, badges: &Badges, parent: usize) -> CodeNode {
        let placed = &self.items[item];
        let badge = badges.get(&item).copied().unwrap_or_default();
        CodeNode {
            id: placed.id(),
            label,
            path: self.path_of(item),
            kind: CodeKind::Item(placed.item.kind),
            parent: Some(parent),
            file: Some(placed.file.clone()),
            name: Some(placed.item.name.clone()),
            module: Some(self.module_of(item)),
            items: 0,
            tied: badge.tied,
            flagged: badge.flagged,
            test: placed.test,
            signature: placed.item.signature.clone(),
            more: 0,
            folded: 0,
            code: None,
            lit: Vec::new(),
        }
    }

    /// The arrows between the boxes shown, from the edges between the items they hold: each
    /// edge between the nearest shown boxes holding its ends, each pair of boxes once, counting
    /// its edges, solid where any of them calls, else dashed for uses and implements (C203)
    ///
    /// An edge whose ends are drawn as one box, or as a group and a box inside it, draws none.
    ///
    /// # Arguments
    ///
    /// * `nodes` - The boxes shown
    /// * `item_box` - The box each item is drawn as, or the nearest shown box holding it
    fn arrows(&self, nodes: &[CodeNode], item_box: &[usize]) -> Vec<CodeArrow> {
        // whether a box is drawn inside another, up through the groups holding it
        let holds = |outer: usize, mut inner: usize| {
            while let Some(parent) = nodes[inner].parent {
                if parent == outer {
                    return true;
                }
                inner = parent;
            }
            false
        };
        let mut pairs: HashMap<(usize, usize), (bool, u32, Vec<u32>)> = HashMap::new();
        for (from, out) in self.out.iter().enumerate() {
            for &(to, kind) in out {
                // maybe calls aren't drawn, and contains are the groups
                let calls = match kind {
                    EdgeKind::Calls => true,
                    EdgeKind::Uses | EdgeKind::Implements => false,
                    EdgeKind::Maybe | EdgeKind::Contains => continue,
                };
                let (a, b) = (item_box[from], item_box[to]);
                if a == usize::MAX || b == usize::MAX || a == b || holds(a, b) || holds(b, a) {
                    continue;
                }
                let pair = pairs.entry((a, b)).or_default();
                pair.0 |= calls;
                pair.1 += 1;
                // a call from a fn drawn as itself keeps the lines it is written on (C209)
                let lines = self.call_lines(from, to);
                if calls && !lines.is_empty() && self.is_own_box(nodes, a, from) {
                    pair.2.extend_from_slice(lines);
                }
            }
        }
        let mut arrows: Vec<CodeArrow> = pairs
            .into_iter()
            .map(|((from, to), (calls, count, mut lines))| {
                lines.sort_unstable();
                CodeArrow {
                    from,
                    to,
                    calls,
                    count,
                    lines,
                    label: None,
                }
            })
            .collect();
        arrows.sort();
        arrows
    }

    /// The group an item of a module is drawn in: the innermost type, trait or impl of its file
    /// in the module whose lines hold its own, an impl standing for its type where the module
    /// holds the type, or none for an item the module holds itself
    ///
    /// # Arguments
    ///
    /// * `item` - The item, by its index
    /// * `types` - The module's types and traits, by their names below it
    fn container(&self, item: usize, types: &HashMap<&str, usize>) -> Option<usize> {
        let placed = &self.items[item];
        let span = placed.item.span;
        let m = &self.modules[placed.module];
        // the innermost item of its kinds whose lines hold its own
        let holder = m
            .items
            .iter()
            .copied()
            .filter(|&other| other != item && self.items[other].file == placed.file)
            .filter(|&other| {
                let it = &self.items[other].item;
                matches!(
                    it.kind,
                    ItemKind::Struct
                        | ItemKind::Enum
                        | ItemKind::Union
                        | ItemKind::Trait
                        | ItemKind::Impl
                ) && it.span.start <= span.start
                    && span.end <= it.span.end
            })
            .min_by_key(|&other| {
                let it = &self.items[other].item.span;
                it.end - it.start
            })?;
        Some(self.lifted(holder, types))
    }

    /// The box an impl block stands as: its type's where the module holds that type, else its
    /// own; any other item stands as itself
    ///
    /// # Arguments
    ///
    /// * `item` - The item, by its index
    /// * `types` - The module's types and traits, by their names below it
    fn lifted(&self, item: usize, types: &HashMap<&str, usize>) -> usize {
        let placed = &self.items[item];
        if placed.item.kind != ItemKind::Impl {
            return item;
        }
        // the impl's type, as its module names it
        let owner = placed.owner.as_deref().unwrap_or_default();
        types.get(owner).copied().unwrap_or(item)
    }

    /// An open module's items in its box, its types holding their members, each item told the
    /// box it is drawn as: its own, its type's for an impl the module holds the type of, or the
    /// module's for what isn't drawn, such as the module's own item
    ///
    /// # Arguments
    ///
    /// * `module` - The module, by its index
    /// * `module_at` - The module's box
    /// * `badges` - Each item's ties
    /// * `nodes` - The boxes, which its items are added to
    /// * `item_box` - The box each item is drawn as
    fn module_items(
        &self,
        module: usize,
        module_at: usize,
        badges: &Badges,
        nodes: &mut Vec<CodeNode>,
        item_box: &mut [usize],
    ) {
        let m = &self.modules[module];
        // the module's types and traits, by their names below it, which hold their members
        let types: HashMap<&str, usize> = m
            .items
            .iter()
            .copied()
            .filter(|&item| {
                matches!(
                    self.items[item].item.kind,
                    ItemKind::Struct | ItemKind::Enum | ItemKind::Union | ItemKind::Trait
                )
            })
            .map(|item| (self.items[item].rel.as_str(), item))
            .collect();
        // each item drawn, the group it is in, and the items each group holds
        let drawn: Vec<usize> = m
            .items
            .iter()
            .copied()
            .filter(|&item| self.items[item].drawn() && self.lifted(item, &types) == item)
            .collect();
        let mut held: HashMap<Option<usize>, Vec<usize>> = HashMap::new();
        for &item in &drawn {
            held.entry(self.container(item, &types))
                .or_default()
                .push(item);
        }
        // each item after the group it is in, in its file's order
        let mut stack: Vec<(usize, usize)> = held
            .get(&None)
            .map(|top| top.iter().rev().map(|&item| (item, module_at)).collect())
            .unwrap_or_default();
        while let Some((item, parent)) = stack.pop() {
            let at = nodes.len();
            item_box[item] = at;
            let label = self.member_label(item, parent == module_at);
            nodes.push(self.item_node(item, label, badges, parent));
            if let Some(members) = held.get(&Some(item)) {
                stack.extend(members.iter().rev().map(|&member| (member, at)));
            }
        }
        // an impl the module holds the type of stands as that type, and what isn't drawn as the
        // module
        for &item in &m.items {
            if item_box[item] != usize::MAX {
                continue;
            }
            item_box[item] = match item_box[self.lifted(item, &types)] {
                usize::MAX => module_at,
                at => at,
            };
        }
    }

    /// What an item's box says inside its group: a member's own name alone, `items` for
    /// `Rust::items` in `Rust`, and an item the module holds itself its name below the module
    ///
    /// # Arguments
    ///
    /// * `item` - The item, by its index
    /// * `top` - Whether it is drawn in its module's box itself
    fn member_label(&self, item: usize, top: bool) -> String {
        let placed = &self.items[item];
        match (top, placed.rel.rsplit_once("::")) {
            (true, _) | (_, None) => placed.rel.clone(),
            (false, Some((_, own))) => own.to_string(),
        }
    }

    /// The crates, modules and items whose names or paths hold some text, best first: those
    /// named so, or whose path is it, then those whose name or path starts with it, then those
    /// whose path holds it, each rank's shortest paths first, at most a number of them (C203)
    ///
    /// The case of letters is ignored. An impl block and a module's own item aren't boxes of
    /// their own, so neither is found.
    ///
    /// # Arguments
    ///
    /// * `text` - What was typed
    /// * `most` - The most hits it lists
    pub fn found(&self, text: &str, most: usize) -> Vec<CodeFound> {
        self.matching(text, most, 2)
    }

    /// The crates, modules and items a name or a path names whole or starts with, ranked as
    /// [`Index::found`] ranks them, so the Code view's search lists them before what code
    /// search finds (C206)
    ///
    /// # Arguments
    ///
    /// * `text` - What was typed
    /// * `most` - The most hits it lists
    pub fn named(&self, text: &str, most: usize) -> Vec<CodeFound> {
        self.matching(text, most, 1)
    }

    /// What a search's hit on an item opens in the graph: the item's own box, a module's for a
    /// file's own module or an inline one, and an impl block's type's where the type is drawn,
    /// else its module's, or `None` for an item the index lacks (C206)
    ///
    /// # Arguments
    ///
    /// * `file` - The item's file's path from the repo's root
    /// * `name` - Its name in the file, empty for the file's own module
    pub fn target(&self, file: &str, name: &str) -> Option<CodeFound> {
        let at = self.find(file, name)?;
        let placed = &self.items[at];
        match placed.item.kind {
            // a module's own item, the file's or an inline one, opens the module
            ItemKind::Mod => {
                let module = self.module_named(at)?;
                Some(self.module_found(module))
            }
            // an impl block opens its type where its module holds it, else its module
            ItemKind::Impl => {
                let owner = placed.owner.as_deref().unwrap_or_default();
                let module = &self.modules[placed.module];
                let typed = module.items.iter().copied().find(|&item| {
                    self.items[item].rel == owner
                        && matches!(
                            self.items[item].item.kind,
                            ItemKind::Struct | ItemKind::Enum | ItemKind::Union | ItemKind::Trait
                        )
                });
                match typed {
                    Some(typed) => Some(self.item_found(typed)),
                    None => Some(self.module_found(placed.module)),
                }
            }
            // anything else opens its own box
            _ => Some(self.item_found(at)),
        }
    }

    /// The module a module's own item is, by its index: the file's own, or the inline module
    /// below it
    ///
    /// # Arguments
    ///
    /// * `item` - The module's own item, by its index
    fn module_named(&self, item: usize) -> Option<usize> {
        let krate = self.modules[self.items[item].module].krate;
        let id = format!("mod:{}#{}", self.crates[krate].dir, self.path_of(item));
        self.module_ids.get(&id).copied()
    }

    /// A module as a search finds it
    ///
    /// # Arguments
    ///
    /// * `module` - The module, by its index
    fn module_found(&self, module: usize) -> CodeFound {
        let m = &self.modules[module];
        let id = self.module_id(m);
        CodeFound {
            id: id.clone(),
            label: m.path.clone(),
            path: m.path.clone(),
            kind: CodeKind::Module,
            krate: self.crates[m.krate].id(),
            module: Some(id),
        }
    }

    /// An item as a search finds it
    ///
    /// # Arguments
    ///
    /// * `item` - The item, by its index
    fn item_found(&self, item: usize) -> CodeFound {
        let placed = &self.items[item];
        CodeFound {
            id: placed.id(),
            label: placed.rel.clone(),
            path: self.path_of(item),
            kind: CodeKind::Item(placed.item.kind),
            krate: self.crate_of(item),
            module: Some(self.module_of(item)),
        }
    }

    /// The crates, modules and items whose names or paths match some text up to a rank, best
    /// first, each rank's shortest paths first, at most a number of them
    ///
    /// # Arguments
    ///
    /// * `text` - What was typed
    /// * `most` - The most hits it lists
    /// * `deepest` - The worst rank listed: 0 named so, 1 starting so, 2 a path holding it
    fn matching(&self, text: &str, most: usize, deepest: u8) -> Vec<CodeFound> {
        // nothing typed finds nothing
        let text = text.trim().to_lowercase();
        if text.is_empty() {
            return Vec::new();
        }
        // how well a name and a path match: 0 exactly, 1 starting with it, 2 holding it
        let rank = |name: &str, path: &str| -> Option<u8> {
            let (name, path) = (name.to_lowercase(), path.to_lowercase());
            let rank = if name == text || path == text {
                Some(0)
            } else if name.starts_with(&text) || path.starts_with(&text) {
                Some(1)
            } else if path.contains(&text) {
                Some(2)
            } else {
                None
            };
            rank.filter(|rank| *rank <= deepest)
        };
        let mut hits: Vec<(u8, CodeFound)> = Vec::new();
        // the crates, by their names
        for c in &self.crates {
            if let Some(r) = rank(&c.name, &c.name) {
                hits.push((
                    r,
                    CodeFound {
                        id: c.id(),
                        label: c.label.clone(),
                        path: c.name.clone(),
                        kind: CodeKind::Crate,
                        krate: c.id(),
                        module: None,
                    },
                ));
            }
        }
        // the modules, by their last segments and their paths
        for (module, m) in self.modules.iter().enumerate() {
            let name = m.path.rsplit("::").next().unwrap_or(&m.path);
            if let Some(r) = rank(name, &m.path) {
                hits.push((r, self.module_found(module)));
            }
        }
        // and the items drawn as boxes, by their own names and their paths
        for (item, placed) in self.items.iter().enumerate() {
            if !placed.drawn() || placed.item.kind == ItemKind::Impl {
                continue;
            }
            let name = placed.rel.rsplit("::").next().unwrap_or(&placed.rel);
            if let Some(r) = rank(name, &self.path_of(item)) {
                hits.push((r, self.item_found(item)));
            }
        }
        // best first, each rank's shortest paths first
        hits.sort_by(|a, b| {
            (a.0, a.1.path.len(), &a.1.path, &a.1.id).cmp(&(
                b.0,
                b.1.path.len(),
                &b.1.path,
                &b.1.id,
            ))
        });
        hits.into_iter().take(most).map(|(_, hit)| hit).collect()
    }
}

/// The code graph drawn with some crates and modules open, or a fn's calls drawn: its boxes and
/// arrows, and what it opened (C203, C208)
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Drawn {
    /// The crates and modules open that the commit holds, none for a fn's calls
    pub open: CodeOpen,
    /// Its boxes, each group before its members
    pub nodes: Vec<CodeNode>,
    /// Its arrows, each pair once
    pub arrows: Vec<CodeArrow>,
    /// For a fn's calls, what was asked for and how much the walk reached (C208)
    pub calls: Option<CallsDrawn>,
}

impl Drawn {
    /// The graph as the service answers it, at a commit on a branch
    ///
    /// # Arguments
    ///
    /// * `commit` - The commit it was read at
    /// * `branch` - The branch that commit is the newest ingested on
    pub fn answer(self, commit: &str, branch: &str) -> CodeGraph {
        CodeGraph {
            commit: commit.to_string(),
            branch: branch.to_string(),
            open: self.open,
            nodes: self.nodes,
            arrows: self.arrows,
            calls: self.calls,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use reef_api::code::Fingerprint;
    use reef_api::outline::Span;

    /// An item of a kind, its lines and owner given
    ///
    /// # Arguments
    ///
    /// * `name` - Its name in its file
    /// * `kind` - Its kind
    /// * `owner` - What it is a member of
    /// * `lines` - The lines it spans
    pub(super) fn item(
        name: &str,
        kind: ItemKind,
        owner: Option<&str>,
        lines: (u32, u32),
    ) -> CodeItem {
        CodeItem {
            name: name.to_string(),
            kind,
            owner: owner.map(str::to_string),
            via: None,
            span: Span {
                start: lines.0,
                end: lines.1,
            },
            sig: Fingerprint(0),
            body: Fingerprint(0),
            signature: None,
        }
    }

    /// A commit's code: each file's path, module, text and items, kept as a blob named for it
    ///
    /// # Arguments
    ///
    /// * `files` - Each file's path, module, text and items
    pub(super) fn commit(
        files: Vec<(&str, &str, &str, Vec<CodeItem>)>,
    ) -> (Vec<CodeFile>, HashMap<String, CodeBlob>) {
        let mut listed = Vec::new();
        let mut blobs = HashMap::new();
        for (path, module, text, items) in files {
            listed.push(CodeFile {
                path: path.to_string(),
                blob: path.to_string(),
                module: module.to_string(),
            });
            blobs.insert(
                path.to_string(),
                CodeBlob {
                    id: path.to_string(),
                    text: Some(text.to_string()),
                    items,
                    unread: None,
                    values: None,
                },
            );
        }
        (listed, blobs)
    }

    /// The text of a lib: `S` with a field and a method, a trait `T` it implements, an impl of
    /// a type from elsewhere, `f` calling `S::new`, and a test module calling `f`
    const LIB: &str = "pub struct S {\n    x: u8,\n}\nimpl S {\n    fn new() {}\n}\npub trait T {\n    fn m(&self);\n}\nimpl T for S {\n    fn m(&self) {}\n}\nimpl From<u8> for Other {\n    fn from(_: u8) -> Other {}\n}\npub fn f() {}\nmod tests {\n    #[test]\n    fn works() {}\n}\n";

    /// The lib's items, as the walker finds them
    fn lib_items() -> Vec<CodeItem> {
        vec![
            item("", ItemKind::Mod, None, (1, 20)),
            item("S", ItemKind::Struct, None, (1, 3)),
            item("S::x", ItemKind::Field, Some("S"), (2, 2)),
            item("impl S", ItemKind::Impl, Some("S"), (4, 6)),
            item("S::new", ItemKind::Fn, Some("S"), (5, 5)),
            item("T", ItemKind::Trait, None, (7, 9)),
            item("T::m", ItemKind::Fn, Some("T"), (8, 8)),
            item("impl T for S", ItemKind::Impl, Some("S"), (10, 12)),
            item("<S as T>::m", ItemKind::Fn, Some("S"), (11, 11)),
            item(
                "impl From<u8> for Other",
                ItemKind::Impl,
                Some("Other"),
                (13, 15),
            ),
            item(
                "<Other as From<u8>>::from",
                ItemKind::Fn,
                Some("Other"),
                (14, 14),
            ),
            item("f", ItemKind::Fn, None, (16, 16)),
            item("tests", ItemKind::Mod, None, (17, 20)),
            item("tests::works", ItemKind::Fn, Some("tests"), (18, 19)),
        ]
    }

    /// A commit of two packages: `a`, whose lib is [`LIB`], its `more` module and its
    /// `tests/remote.rs`, and `b`, whose `tests/remote.rs` calls `f`
    fn two_packages() -> Index {
        let (files, blobs) = commit(vec![
            ("a/src/lib.rs", "a", LIB, lib_items()),
            (
                "a/src/more.rs",
                "a::more",
                "pub fn g() {}\npub fn h() {}\n",
                vec![
                    item("", ItemKind::Mod, None, (1, 2)),
                    item("g", ItemKind::Fn, None, (1, 1)),
                    item("h", ItemKind::Fn, None, (2, 2)),
                ],
            ),
            (
                "a/tests/remote.rs",
                "remote",
                "#[test]\nfn a_works() {}\n",
                vec![
                    item("", ItemKind::Mod, None, (1, 2)),
                    item("a_works", ItemKind::Fn, None, (1, 2)),
                ],
            ),
            (
                "b/tests/remote.rs",
                "remote",
                "#[tokio::test]\nasync fn b_works() {}\n",
                vec![
                    item("", ItemKind::Mod, None, (1, 2)),
                    item("b_works", ItemKind::Fn, None, (1, 2)),
                ],
            ),
        ]);
        let edges = [
            (
                "a/src/lib.rs",
                "f",
                EdgeKind::Calls,
                "a/src/lib.rs",
                "S::new",
            ),
            (
                "a/src/lib.rs",
                "S::new",
                EdgeKind::Uses,
                "a/src/lib.rs",
                "S",
            ),
            (
                "a/src/lib.rs",
                "impl T for S",
                EdgeKind::Implements,
                "a/src/lib.rs",
                "T",
            ),
            (
                "a/src/lib.rs",
                "<S as T>::m",
                EdgeKind::Implements,
                "a/src/lib.rs",
                "T::m",
            ),
            (
                "a/src/lib.rs",
                "tests::works",
                EdgeKind::Calls,
                "a/src/lib.rs",
                "f",
            ),
            ("a/src/lib.rs", "f", EdgeKind::Calls, "a/src/more.rs", "g"),
            ("a/src/lib.rs", "f", EdgeKind::Maybe, "a/src/more.rs", "h"),
            ("a/src/more.rs", "g", EdgeKind::Uses, "a/src/lib.rs", "S::x"),
            ("a/src/lib.rs", "", EdgeKind::Contains, "a/src/lib.rs", "f"),
            (
                "a/tests/remote.rs",
                "a_works",
                EdgeKind::Calls,
                "a/src/more.rs",
                "h",
            ),
            (
                "b/tests/remote.rs",
                "b_works",
                EdgeKind::Uses,
                "a/src/more.rs",
                "g",
            ),
        ];
        let index = Index::build(&files, &blobs, edges);
        let reach = index.walk_reach();
        index.with_reach(reach)
    }

    /// The labels of a graph's boxes, each with the label of the group it is in
    ///
    /// # Arguments
    ///
    /// * `drawn` - The graph
    fn placed(drawn: &Drawn) -> Vec<(String, Option<String>)> {
        drawn
            .nodes
            .iter()
            .map(|node| {
                let parent = node.parent.map(|p| drawn.nodes[p].label.clone());
                (node.label.clone(), parent)
            })
            .collect()
    }

    /// The arrows of a graph, by their ends' labels, whether they call, and how many edges each
    /// stands for
    ///
    /// # Arguments
    ///
    /// * `drawn` - The graph
    fn arrowed(drawn: &Drawn) -> Vec<(String, String, bool, u32)> {
        let mut arrows: Vec<(String, String, bool, u32)> = drawn
            .arrows
            .iter()
            .map(|arrow| {
                (
                    drawn.nodes[arrow.from].label.clone(),
                    drawn.nodes[arrow.to].label.clone(),
                    arrow.calls,
                    arrow.count,
                )
            })
            .collect();
        arrows.sort();
        arrows
    }

    /// An open set of crates and modules, by their ids
    ///
    /// # Arguments
    ///
    /// * `crates` - The crates open
    /// * `modules` - The modules open
    fn open(crates: &[&str], modules: &[&str]) -> CodeOpen {
        CodeOpen {
            crates: crates.iter().map(|id| id.to_string()).collect(),
            modules: modules.iter().map(|id| id.to_string()).collect(),
        }
    }

    /// An arrow's ends' labels, whether it calls and its count, as `arrowed` lists it
    ///
    /// # Arguments
    ///
    /// * `from` - Its start's label
    /// * `to` - Its end's label
    /// * `calls` - Whether it calls
    /// * `count` - How many edges it stands for
    fn arrow(from: &str, to: &str, calls: bool, count: u32) -> (String, String, bool, u32) {
        (from.to_string(), to.to_string(), calls, count)
    }

    /// Two packages' `tests/remote.rs` are two crates, each named with its directory, and a
    /// lib's inline module is a module of its own, its test found by its attribute
    #[test]
    fn crates_are_packages_and_names() {
        let index = two_packages();
        let crates: Vec<(&str, &str, &str)> = index
            .crates
            .iter()
            .map(|c| (c.dir.as_str(), c.name.as_str(), c.label.as_str()))
            .collect();
        assert_eq!(
            crates,
            [
                ("a", "a", "a"),
                ("a", "remote", "remote (a)"),
                ("b", "remote", "remote (b)")
            ]
        );
        let modules: Vec<&str> = index.modules.iter().map(|m| m.path.as_str()).collect();
        assert_eq!(modules, ["a", "a::more", "a::tests", "remote", "remote"]);
        // an inline module's fn is in it, below it by its own name, and a test
        let works = index.find("a/src/lib.rs", "tests::works").unwrap();
        assert_eq!(index.module_of(works), "mod:a#a::tests");
        assert_eq!(index.crate_of(works), "crate:a#a");
        assert_eq!(index.path_of(works), "a::tests::works");
        assert!(index.items[works].test);
        // a trait's method on a type is found by its plain name too
        let m = index.find("a/src/lib.rs", "S::m").unwrap();
        assert_eq!(index.items[m].item.name, "<S as T>::m");
        assert!(!index.items[index.find("a/src/lib.rs", "f").unwrap()].test);
        assert!(index.items[index.find("b/tests/remote.rs", "b_works").unwrap()].test);
    }

    /// With nothing open every crate is drawn closed, with arrows between them from their items'
    /// edges, solid where one calls and dashed where one only uses
    #[test]
    fn every_crate_closed_with_the_arrows_between_them() {
        let index = two_packages();
        let tied = HashMap::from([(
            index.find("a/src/more.rs", "g").unwrap(),
            Badge {
                tied: 2,
                flagged: 1,
            },
        )]);
        let drawn = index.opened(&CodeOpen::default(), &tied);
        assert_eq!(drawn.open, CodeOpen::default());
        assert_eq!(
            placed(&drawn),
            [
                ("a".to_string(), None),
                ("remote (a)".to_string(), None),
                ("remote (b)".to_string(), None)
            ]
        );
        assert_eq!(
            arrowed(&drawn),
            [
                arrow("remote (a)", "a", true, 1),
                arrow("remote (b)", "a", false, 1)
            ]
        );
        // a crate counts its items, its modules and impl blocks left out, and its items' ties
        let a = &drawn.nodes[0];
        assert_eq!((a.items, a.tied, a.flagged), (11, 2, 1));
        assert_eq!(a.kind, CodeKind::Crate);
    }

    /// An open crate holds its modules, each closed, the other crates closed beside it, and no
    /// arrow joins a box to itself
    #[test]
    fn an_open_crate_holds_its_modules() {
        let index = two_packages();
        let drawn = index.opened(&open(&["crate:a#a"], &[]), &Badges::new());
        assert_eq!(drawn.open, open(&["crate:a#a"], &[]));
        let a = || Some("a".to_string());
        assert_eq!(
            placed(&drawn),
            [
                ("a".to_string(), None),
                ("a".to_string(), a()),
                ("more".to_string(), a()),
                ("tests".to_string(), a()),
                ("remote (a)".to_string(), None),
                ("remote (b)".to_string(), None),
            ]
        );
        assert_eq!(drawn.nodes[1].kind, CodeKind::Module);
        assert_eq!(drawn.nodes[1].id, "mod:a#a");
        assert_eq!(
            arrowed(&drawn),
            [
                arrow("a", "more", true, 1),
                arrow("more", "a", false, 1),
                arrow("remote (a)", "more", true, 1),
                arrow("remote (b)", "more", false, 1),
                arrow("tests", "a", true, 1),
            ]
        );
    }

    /// An open module holds its items, each type its members and its impls' methods, an impl of
    /// a type from elsewhere a group of its own; maybe calls and contains draw no arrow, nor an
    /// edge from a group to what it holds. A module open in a closed crate draws nothing until
    /// its crate opens, and what the commit lacks is left out of what is answered open
    #[test]
    fn an_open_module_holds_its_items() {
        let index = two_packages();
        let drawn = index.opened(
            &open(&["crate:a#a", "crate:a#gone"], &["mod:a#a", "mod:a#gone"]),
            &Badges::new(),
        );
        assert_eq!(drawn.open, open(&["crate:a#a"], &["mod:a#a"]));
        let s = |l: &str| Some(l.to_string());
        assert_eq!(
            placed(&drawn),
            [
                ("a".to_string(), None),
                ("a".to_string(), s("a")),
                ("S".to_string(), s("a")),
                ("x".to_string(), s("S")),
                ("new".to_string(), s("S")),
                ("m".to_string(), s("S")),
                ("T".to_string(), s("a")),
                ("m".to_string(), s("T")),
                ("impl From<u8> for Other".to_string(), s("a")),
                ("from".to_string(), s("impl From<u8> for Other")),
                ("f".to_string(), s("a")),
                ("more".to_string(), s("a")),
                ("tests".to_string(), s("a")),
                ("remote (a)".to_string(), None),
                ("remote (b)".to_string(), None),
            ]
        );
        assert_eq!(
            arrowed(&drawn),
            [
                arrow("S", "T", false, 1),
                arrow("f", "more", true, 1),
                arrow("f", "new", true, 1),
                arrow("m", "m", false, 1),
                arrow("more", "x", false, 1),
                arrow("remote (a)", "more", true, 1),
                arrow("remote (b)", "more", false, 1),
                arrow("tests", "f", true, 1),
            ]
        );
        // an item's box names its file, its name and its module
        let f = drawn.nodes.iter().find(|n| n.label == "f").unwrap();
        assert_eq!(f.id, "a/src/lib.rs::f");
        assert_eq!(f.path, "a::f");
        assert_eq!(f.module.as_deref(), Some("mod:a#a"));
        // and the module open in a closed crate draws nothing of it, but stays open
        let closed = index.opened(&open(&[], &["mod:a#a"]), &Badges::new());
        assert_eq!(closed.nodes.len(), 3);
        assert_eq!(closed.open, open(&[], &["mod:a#a"]));
    }

    /// A commit of two crates: `x`, whose lib holds `p` and `q`, an inline module `inner` with
    /// `r` and `s`, and a module `more` with `t`, and `it`, an integration test whose `u` calls
    /// `p` and `q` and whose `v` uses `r` and calls `t`
    fn nested() -> Index {
        let (files, blobs) = commit(vec![
            (
                "x/src/lib.rs",
                "x",
                "pub fn p() {}\npub fn q() {}\nmod inner {\n    pub fn r() {}\n    pub fn s() {}\n}\n",
                vec![
                    item("", ItemKind::Mod, None, (1, 6)),
                    item("p", ItemKind::Fn, None, (1, 1)),
                    item("q", ItemKind::Fn, None, (2, 2)),
                    item("inner", ItemKind::Mod, None, (3, 6)),
                    item("inner::r", ItemKind::Fn, Some("inner"), (4, 4)),
                    item("inner::s", ItemKind::Fn, Some("inner"), (5, 5)),
                ],
            ),
            (
                "x/src/more.rs",
                "x::more",
                "pub fn t() {}\n",
                vec![
                    item("", ItemKind::Mod, None, (1, 1)),
                    item("t", ItemKind::Fn, None, (1, 1)),
                ],
            ),
            (
                "y/tests/it.rs",
                "it",
                "#[test]\nfn u() {}\n#[test]\nfn v() {}\n",
                vec![
                    item("", ItemKind::Mod, None, (1, 4)),
                    item("u", ItemKind::Fn, None, (1, 2)),
                    item("v", ItemKind::Fn, None, (3, 4)),
                ],
            ),
        ]);
        let lib = "x/src/lib.rs";
        let (more, it) = ("x/src/more.rs", "y/tests/it.rs");
        let edges = [
            (it, "u", EdgeKind::Calls, lib, "p"),
            (it, "u", EdgeKind::Calls, lib, "q"),
            (it, "v", EdgeKind::Uses, lib, "inner::r"),
            (it, "v", EdgeKind::Calls, more, "t"),
            (lib, "p", EdgeKind::Calls, lib, "inner::r"),
            (lib, "q", EdgeKind::Calls, lib, "inner::s"),
            (lib, "inner::r", EdgeKind::Uses, lib, "p"),
            (lib, "", EdgeKind::Uses, more, "t"),
            (lib, "", EdgeKind::Uses, lib, "p"),
            (more, "t", EdgeKind::Calls, lib, "q"),
            (lib, "p", EdgeKind::Maybe, more, "t"),
            (lib, "", EdgeKind::Contains, lib, "p"),
        ];
        Index::build(&files, &blobs, edges)
    }

    /// An arrow joins the nearest shown boxes holding an edge's ends, counting each edge it
    /// stands for: those between two closed crates, then between an open crate's modules, then
    /// between an open module's items and the boxes around them, a module's own item drawn as
    /// its frame; an edge within one box, or from a group to what it holds, draws none (C203)
    #[test]
    fn an_arrow_joins_the_nearest_shown_boxes_counting_its_edges() {
        let index = nested();
        let none = Badges::new();
        // every crate closed: the test's four edges into the lib, as one arrow
        let closed = index.opened(&CodeOpen::default(), &none);
        assert_eq!(arrowed(&closed), [arrow("it", "x", true, 4)]);
        // the lib open: each edge between its modules and the test, nine in all
        let crate_open = index.opened(&open(&["crate:x#x"], &[]), &none);
        assert_eq!(
            arrowed(&crate_open),
            [
                arrow("inner", "x", false, 1),
                arrow("it", "inner", false, 1),
                arrow("it", "more", true, 1),
                arrow("it", "x", true, 2),
                arrow("more", "x", true, 1),
                arrow("x", "inner", true, 2),
                arrow("x", "more", false, 1),
            ]
        );
        let total = |drawn: &Drawn| drawn.arrows.iter().map(|a| a.count).sum::<u32>();
        assert_eq!(total(&crate_open), 9);
        // and its root module open: each edge from its own items, its use of `t` from its frame,
        // and its use of `p`, which it holds, drawn by no arrow
        let module_open = index.opened(&open(&["crate:x#x"], &["mod:x#x"]), &none);
        assert_eq!(
            placed(&module_open)
                .into_iter()
                .map(|(label, _)| label)
                .collect::<Vec<String>>(),
            ["x", "x", "p", "q", "inner", "more", "it"]
        );
        assert_eq!(
            arrowed(&module_open),
            [
                arrow("inner", "p", false, 1),
                arrow("it", "inner", false, 1),
                arrow("it", "more", true, 1),
                arrow("it", "p", true, 1),
                arrow("it", "q", true, 1),
                arrow("more", "q", true, 1),
                arrow("p", "inner", true, 1),
                arrow("q", "inner", true, 1),
                arrow("x", "more", false, 1),
            ]
        );
        assert_eq!(total(&module_open), 9);
        // the frame the use of `t` starts at is the module's own box
        let frame = module_open
            .arrows
            .iter()
            .find(|a| module_open.nodes[a.to].label == "more" && !a.calls)
            .map(|a| module_open.nodes[a.from].kind);
        assert_eq!(frame, Some(CodeKind::Module));
    }

    /// An arrow from a fn drawn as itself keeps the lines of the calls it stands for, in order,
    /// a line twice for two calls on it, and one lifted to a group, or standing for uses alone,
    /// keeps none (C209)
    #[test]
    fn an_arrow_keeps_its_calls_lines() {
        // `u` calls `p` on lines 2 and 2 again and `q` on 2, `p` calls `inner::r` on line 1,
        // and `v` uses `inner::r` on line 4 and calls `t` on 4
        let lib = "x/src/lib.rs";
        let (more, it) = ("x/src/more.rs", "y/tests/it.rs");
        let ends: [(EdgeRef, &[u32]); 5] = [
            ((it, "u", EdgeKind::Calls, lib, "p"), &[2, 2]),
            ((it, "u", EdgeKind::Calls, lib, "q"), &[2]),
            ((it, "v", EdgeKind::Uses, lib, "inner::r"), &[4]),
            ((it, "v", EdgeKind::Calls, more, "t"), &[4]),
            ((lib, "p", EdgeKind::Calls, lib, "inner::r"), &[1]),
        ];
        let index = nested().with_call_lines(ends);
        let none = Badges::new();
        let lines = |drawn: &Drawn, from: &str, to: &str| {
            drawn
                .arrows
                .iter()
                .find(|a| drawn.nodes[a.from].label == from && drawn.nodes[a.to].label == to)
                .map(|a| a.lines.clone())
                .unwrap_or_else(|| panic!("no arrow from {from} to {to}"))
        };
        // the lib's root module open: `p`'s call into the closed module `inner` keeps its line,
        // while the test's crate is closed, so its arrows keep none
        let module_open = index.opened(&open(&["crate:x#x"], &["mod:x#x"]), &none);
        assert_eq!(lines(&module_open, "p", "inner"), [1]);
        assert!(lines(&module_open, "it", "p").is_empty());
        assert!(lines(&module_open, "it", "inner").is_empty());
        // the test's module open too: its fns' calls keep theirs, its use of `inner::r` none
        let both = index.opened(
            &open(&["crate:x#x", "crate:y#it"], &["mod:x#x", "mod:y#it"]),
            &none,
        );
        assert_eq!(lines(&both, "u", "p"), [2, 2]);
        assert_eq!(lines(&both, "u", "q"), [2]);
        assert_eq!(lines(&both, "v", "more"), [4]);
        assert!(lines(&both, "v", "inner").is_empty());
        // and the index answers a pair's lines, none for a pair with no call
        let at = |file: &str, name: &str| index.find(file, name).unwrap();
        assert_eq!(index.call_lines(at(it, "u"), at(lib, "p")), [2, 2]);
        assert!(
            index
                .call_lines(at(it, "v"), at(lib, "inner::r"))
                .is_empty()
        );
    }

    /// A search of the commit's names and paths lists its crates, modules and items, those
    /// named so first, then those starting with it, then those whose path holds it, each rank's
    /// shortest paths first, ignoring case, with no impl block and no module's own item (C203)
    #[test]
    fn found_by_name_and_path() {
        let index = two_packages();
        let ids = |text: &str, most: usize| -> Vec<String> {
            index
                .found(text, most)
                .into_iter()
                .map(|hit| hit.id)
                .collect()
        };
        // a module by its name, then the items its path holds
        assert_eq!(
            ids("more", 12),
            ["mod:a#a::more", "a/src/more.rs::g", "a/src/more.rs::h"]
        );
        // both crates and both modules named so, then the items starting with it, at most five
        assert_eq!(
            ids("REMOTE", 5),
            [
                "crate:a#remote",
                "crate:b#remote",
                "mod:a#remote",
                "mod:b#remote",
                "a/tests/remote.rs::a_works"
            ]
        );
        // an item by its own name, with its crate and its module
        let new = index.found("new", 12);
        assert_eq!(new.len(), 1);
        assert_eq!(
            (
                new[0].id.as_str(),
                new[0].path.as_str(),
                new[0].krate.as_str(),
                new[0].module.as_deref()
            ),
            (
                "a/src/lib.rs::S::new",
                "a::S::new",
                "crate:a#a",
                Some("mod:a#a")
            )
        );
        assert_eq!(new[0].kind, CodeKind::Item(ItemKind::Fn));
        // and nothing for nothing typed, nor for an impl block alone
        assert!(ids("  ", 12).is_empty());
        assert!(ids("impl", 12).is_empty());
    }

    /// Names list only what a name or a path names whole or starts with, ranked as found ranks
    /// them, and no path merely holding the text (C206)
    #[test]
    fn named_lists_whole_names_and_prefixes() {
        let index = two_packages();
        let ids = |text: &str| -> Vec<String> {
            index
                .named(text, 12)
                .into_iter()
                .map(|hit| hit.id)
                .collect()
        };
        // a module named so, but not the items its path holds
        assert_eq!(ids("more"), ["mod:a#a::more"]);
        // a prefix of a name
        assert_eq!(ids("a_wo"), ["a/tests/remote.rs::a_works"]);
        // a path's prefix, its shortest first
        assert_eq!(ids("a::more::"), ["a/src/more.rs::g", "a/src/more.rs::h"]);
        // and nothing for what only a path holds
        assert!(ids("orks").is_empty());
        assert_eq!(index.found("orks", 12).len(), 3);
    }

    /// A search's hit opens its item, a module's own item its module, and an impl block its
    /// type where the module draws it, else its module (C206)
    #[test]
    fn a_hit_targets_what_it_opens() {
        let index = two_packages();
        let target = |file: &str, name: &str| {
            index
                .target(file, name)
                .map(|found| (found.id, found.kind, found.module))
        };
        // an item, its own box in its module
        assert_eq!(
            target("a/src/lib.rs", "S::new"),
            Some((
                "a/src/lib.rs::S::new".to_string(),
                CodeKind::Item(ItemKind::Fn),
                Some("mod:a#a".to_string())
            ))
        );
        // the file's own module, and an inline one
        assert_eq!(
            target("a/src/lib.rs", ""),
            Some((
                "mod:a#a".to_string(),
                CodeKind::Module,
                Some("mod:a#a".to_string())
            ))
        );
        assert_eq!(
            target("a/src/lib.rs", "tests").map(|hit| hit.0),
            Some("mod:a#a::tests".to_string())
        );
        // an impl of a type the module holds opens the type, and one of a type from elsewhere
        // its module
        assert_eq!(
            target("a/src/lib.rs", "impl T for S").map(|hit| hit.0),
            Some("a/src/lib.rs::S".to_string())
        );
        assert_eq!(
            target("a/src/lib.rs", "impl From<u8> for Other").map(|hit| hit.0),
            Some("mod:a#a".to_string())
        );
        // and nothing for an item it lacks
        assert_eq!(target("a/src/lib.rs", "gone"), None);
    }

    /// The tests that reach an item are read from the reach walked out from each test fn:
    /// through calls and maybe calls, through two fns, and through a fn used as a value,
    /// nearest first
    #[test]
    fn tests_reaching_an_item() {
        let index = two_packages();
        let named = |file: &str, name: &str| index.find(file, name).unwrap();
        let reached = |file: &str, name: &str| -> Vec<(String, u32)> {
            index
                .tests_reaching(named(file, name))
                .iter()
                .map(|&(test, steps)| (index.path_of(test), steps))
                .collect()
        };
        // `S::new` is called by `f`, which `tests::works` calls
        assert_eq!(
            reached("a/src/lib.rs", "S::new"),
            [("a::tests::works".to_string(), 2)]
        );
        // `h` is maybe called by `f` and called by `a_works`
        assert_eq!(
            reached("a/src/more.rs", "h"),
            [
                ("remote::a_works".to_string(), 1),
                ("a::tests::works".to_string(), 2)
            ]
        );
        // `g` is used as a value by `b_works`, and called by `f`
        assert_eq!(
            reached("a/src/more.rs", "g"),
            [
                ("remote::b_works".to_string(), 1),
                ("a::tests::works".to_string(), 2)
            ]
        );
        // a type is reached by the fns that use it, stepping only through fns
        assert_eq!(
            reached("a/src/lib.rs", "S"),
            [("a::tests::works".to_string(), 3)]
        );
        // and a trait only implemented by an impl is reached by no test
        assert!(reached("a/src/lib.rs", "T").is_empty());
    }

    /// A tie names its item where its stamp does, a moved one where it went, and a gone one
    /// none
    #[test]
    fn a_tie_names_its_item_today() {
        let index = two_packages();
        let tie = |name: &str| Tie {
            name: name.to_string(),
            kind: ItemKind::Fn,
            sig: Fingerprint(0),
            body: Fingerprint(0),
            commit: None,
        };
        let f = index.find("a/src/lib.rs", "f").unwrap();
        let g = index.find("a/src/more.rs", "g").unwrap();
        // fresh, and changed
        assert_eq!(
            index.tied("code:a/src/lib.rs::f", &tie("f"), &[]),
            Some((f, None))
        );
        let changed = [FlaggedTie {
            link: "code:a/src/lib.rs::f".to_string(),
            change: TieChange::Changed,
        }];
        assert_eq!(
            index.tied("code:a/src/lib.rs::f", &tie("f"), &changed),
            Some((f, Some(TieChange::Changed)))
        );
        // moved, to where it went
        let moved = [FlaggedTie {
            link: "code:a/src/lib.rs::old".to_string(),
            change: TieChange::Moved {
                to: "code:a/src/more.rs::g".to_string(),
            },
        }];
        assert_eq!(
            index.tied("code:a/src/lib.rs::old", &tie("old"), &moved),
            Some((
                g,
                Some(TieChange::Moved {
                    to: "code:a/src/more.rs::g".to_string()
                })
            ))
        );
        // and gone
        let gone = [FlaggedTie {
            link: "code:a/src/lib.rs::old".to_string(),
            change: TieChange::Gone,
        }];
        assert_eq!(
            index.tied("code:a/src/lib.rs::old", &tie("old"), &gone),
            None
        );
    }
}
