//! The code graph (C194): a commit's crates, a crate's modules and a module's items, with the
//! edges between them, one level at a time, from the code and the edges central reef keeps
//!
//! - **A crate is a package's directory and a name.** The directory is a file's path before its
//!   `src/`, `tests/`, `benches/` or `examples/`, or its `build.rs`, and the name is its module
//!   path's first segment, so two packages' `tests/remote.rs` are two crates.
//! - **A module is a file's module path,** or an inline module's below it, within its crate.
//! - **One level at a time.** Every crate; one crate's modules, with the crates they reach or
//!   are reached from drawn faded around them; or one module's items, with the items outside it
//!   that they call, use or implement, or that do so to them, drawn faded around them.
//! - **A type holds its members.** Its variants, its fields and the methods its impls in the
//!   module give it are drawn inside it, and an impl of a type from elsewhere is a group of its
//!   own.
//! - **Calls are drawn solid,** uses and implements dashed. Maybe calls aren't drawn, and
//!   contains are the groups.
//! - **Badged by ties.** Each box counts the ties naming it, or naming the items it holds, and
//!   how many of them are flagged.
//! - **The tests that reach an item** are found by a walk back over the edges into it: calls,
//!   maybe calls and uses, stepping only through fns, so a fn passed as a value, such as a
//!   route's handler, is reached through what passes it.

use reef_api::code::{
    CodeArrow, CodeBlob, CodeCrumb, CodeFile, CodeGraph, CodeItem, CodeKind, CodeLevel, CodeNode,
    EdgeKind, plain,
};
use reef_model::code::{CodeLink, FlaggedTie, ItemKind, Tie, TieChange};
use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};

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

/// Why a level can't be drawn
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NoLevel(pub String);

impl std::fmt::Display for NoLevel {
    /// Says why
    ///
    /// # Arguments
    ///
    /// * `f` - Where it is written
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for NoLevel {}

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

    /// The test fns that reach an item back over the edges into it, each with how many edges it
    /// is from the item, nearest first
    ///
    /// The walk follows calls, maybe calls and uses, stepping only through fns, so a type is
    /// reached by the fns that use it and a fn passed as a value by what passes it.
    ///
    /// # Arguments
    ///
    /// * `item` - The item, by its index
    pub fn tests_reaching(&self, item: usize) -> Vec<(usize, u32)> {
        // a walk back from the item, a step at a time
        let mut seen: HashSet<usize> = HashSet::from([item]);
        let mut queue: VecDeque<(usize, u32)> = VecDeque::from([(item, 0)]);
        let mut found = Vec::new();
        while let Some((at, steps)) = queue.pop_front() {
            for &(from, kind) in &self.into[at] {
                // only what runs code reaches it, and only by what runs it or names it
                let stepped = matches!(kind, EdgeKind::Calls | EdgeKind::Maybe | EdgeKind::Uses);
                if !stepped || self.items[from].item.kind != ItemKind::Fn || !seen.insert(from) {
                    continue;
                }
                if self.items[from].test {
                    found.push((from, steps + 1));
                }
                queue.push_back((from, steps + 1));
            }
        }
        // nearest first, then by path
        found.sort_by_key(|&(test, steps)| (steps, self.path_of(test)));
        found
    }

    /// The edges out of an item: each item it ends at, and what it says
    ///
    /// # Arguments
    ///
    /// * `item` - The item, by its index
    pub fn out_of(&self, item: usize) -> &[(usize, EdgeKind)] {
        &self.out[item]
    }

    /// One level of the code graph: its boxes, with their badges, and the arrows between them
    ///
    /// # Arguments
    ///
    /// * `level` - The level
    /// * `badges` - Each item's ties
    pub fn level(&self, level: &CodeLevel, badges: &Badges) -> Result<Drawn, NoLevel> {
        match level {
            CodeLevel::Crates => Ok(self.crates_level(badges)),
            CodeLevel::Crate(id) => {
                let krate = *self
                    .crate_ids
                    .get(id)
                    .ok_or_else(|| NoLevel(format!("the commit has no crate `{id}`")))?;
                Ok(self.crate_level(krate, badges))
            }
            CodeLevel::Module(id) => {
                let module = *self
                    .module_ids
                    .get(id)
                    .ok_or_else(|| NoLevel(format!("the commit has no module `{id}`")))?;
                Ok(self.module_level(module, badges))
            }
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
    /// * `badges` - Each item's ties
    /// * `outside` - Whether it is a neighbour outside the level
    fn crate_node(&self, krate: usize, badges: &Badges, outside: bool) -> CodeNode {
        let c = &self.crates[krate];
        let items: Vec<usize> = self
            .modules
            .iter()
            .filter(|module| module.krate == krate)
            .flat_map(|module| module.items.iter().copied())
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
            outside,
            file: None,
            name: None,
            module: None,
            items: items.iter().filter(|&&i| self.items[i].counted()).count() as u32,
            tied: badge.tied,
            flagged: badge.flagged,
            test: false,
        }
    }

    /// A module's box, labelled by its path below its crate, or its crate's name for its root
    ///
    /// # Arguments
    ///
    /// * `module` - The module, by its index
    /// * `badges` - Each item's ties
    /// * `parent` - The group it is drawn in, if any
    fn module_node(&self, module: usize, badges: &Badges, parent: Option<usize>) -> CodeNode {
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
            parent,
            outside: false,
            file: None,
            name: None,
            module: None,
            items: m.items.iter().filter(|&&i| self.items[i].counted()).count() as u32,
            tied: badge.tied,
            flagged: badge.flagged,
            test: false,
        }
    }

    /// An item's box
    ///
    /// # Arguments
    ///
    /// * `item` - The item, by its index
    /// * `label` - What its box says
    /// * `badges` - Each item's ties
    /// * `parent` - The group it is drawn in, if any
    fn item_node(
        &self,
        item: usize,
        label: String,
        badges: &Badges,
        parent: Option<usize>,
    ) -> CodeNode {
        let placed = &self.items[item];
        let badge = badges.get(&item).copied().unwrap_or_default();
        CodeNode {
            id: placed.id(),
            label,
            path: self.path_of(item),
            kind: CodeKind::Item(placed.item.kind),
            parent,
            outside: parent.is_none(),
            file: Some(placed.file.clone()),
            name: Some(placed.item.name.clone()),
            module: Some(self.module_of(item)),
            items: 0,
            tied: badge.tied,
            flagged: badge.flagged,
            test: placed.test,
        }
    }

    /// The arrows between a level's boxes, from the edges between the items each stands for,
    /// each pair once: solid where any of them calls, else dashed for uses and implements
    ///
    /// # Arguments
    ///
    /// * `box_of` - The box an item is drawn as, if the level draws it; a box made for it there
    fn arrows(&self, mut box_of: impl FnMut(usize) -> Option<usize>) -> Vec<CodeArrow> {
        let mut pairs: BTreeMap<(usize, usize), bool> = BTreeMap::new();
        for (from, out) in self.out.iter().enumerate() {
            for &(to, kind) in out {
                // maybe calls aren't drawn, and contains are the groups
                let calls = match kind {
                    EdgeKind::Calls => true,
                    EdgeKind::Uses | EdgeKind::Implements => false,
                    EdgeKind::Maybe | EdgeKind::Contains => continue,
                };
                let (Some(a), Some(b)) = (box_of(from), box_of(to)) else {
                    continue;
                };
                if a != b {
                    *pairs.entry((a, b)).or_default() |= calls;
                }
            }
        }
        pairs
            .into_iter()
            .map(|((from, to), calls)| CodeArrow { from, to, calls })
            .collect()
    }

    /// Every crate, and the arrows between them
    ///
    /// # Arguments
    ///
    /// * `badges` - Each item's ties
    fn crates_level(&self, badges: &Badges) -> Drawn {
        let nodes: Vec<CodeNode> = (0..self.crates.len())
            .map(|krate| self.crate_node(krate, badges, false))
            .collect();
        let arrows = self.arrows(|item| Some(self.modules[self.items[item].module].krate));
        Drawn {
            focus: None,
            nodes,
            arrows,
            trail: vec![CodeCrumb {
                level: CodeLevel::Crates,
                label: "Crates".to_string(),
            }],
        }
    }

    /// One crate's modules in its box, and the crates they reach or are reached from, faded
    ///
    /// # Arguments
    ///
    /// * `krate` - The crate, by its index
    /// * `badges` - Each item's ties
    fn crate_level(&self, krate: usize, badges: &Badges) -> Drawn {
        // the crate, holding each of its modules
        let mut nodes = vec![self.crate_node(krate, badges, false)];
        let mut module_box: HashMap<usize, usize> = HashMap::new();
        for (module, m) in self.modules.iter().enumerate() {
            if m.krate == krate {
                module_box.insert(module, nodes.len());
                nodes.push(self.module_node(module, badges, Some(0)));
            }
        }
        // each other crate an edge joins it to, as a box made the first time one does
        let mut crate_box: HashMap<usize, usize> = HashMap::new();
        let mut outside: Vec<usize> = Vec::new();
        let arrows = self.arrows(|item| {
            let module = self.items[item].module;
            if let Some(&at) = module_box.get(&module) {
                return Some(at);
            }
            let other = self.modules[module].krate;
            let next = nodes.len() + outside.len();
            Some(*crate_box.entry(other).or_insert_with(|| {
                outside.push(other);
                next
            }))
        });
        // an arrow between two crates outside isn't drawn, nor is a crate it alone joins
        let joined: HashSet<usize> = arrows
            .iter()
            .filter(|arrow| arrow.from < nodes.len() || arrow.to < nodes.len())
            .flat_map(|arrow| [arrow.from, arrow.to])
            .collect();
        let (arrows, outside) = keep_joined(arrows, outside, nodes.len(), &joined);
        for other in outside {
            nodes.push(self.crate_node(other, badges, true));
        }
        let c = &self.crates[krate];
        Drawn {
            focus: Some(0),
            nodes,
            arrows,
            trail: vec![
                CodeCrumb {
                    level: CodeLevel::Crates,
                    label: "Crates".to_string(),
                },
                CodeCrumb {
                    level: CodeLevel::Crate(c.id()),
                    label: c.label.clone(),
                },
            ],
        }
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

    /// One module's items in its box, its types holding their members, and the items outside it
    /// that they call, use or implement, or that do so to them, faded
    ///
    /// # Arguments
    ///
    /// * `module` - The module, by its index
    /// * `badges` - Each item's ties
    fn module_level(&self, module: usize, badges: &Badges) -> Drawn {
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
        // the module, then each item after the group it is in, in its file's order
        let mut nodes = vec![self.module_node(module, badges, None)];
        let mut item_box: HashMap<usize, usize> = HashMap::new();
        let mut stack: Vec<(usize, usize)> = held
            .get(&None)
            .map(|top| top.iter().rev().map(|&item| (item, 0)).collect())
            .unwrap_or_default();
        while let Some((item, parent)) = stack.pop() {
            let at = nodes.len();
            item_box.insert(item, at);
            nodes.push(self.item_node(item, self.member_label(item, parent), badges, Some(parent)));
            if let Some(members) = held.get(&Some(item)) {
                stack.extend(members.iter().rev().map(|&member| (member, at)));
            }
        }
        // an impl the module holds the type of stands as that type
        for &item in &m.items {
            let lifted = self.lifted(item, &types);
            if lifted != item
                && let Some(&at) = item_box.get(&lifted)
            {
                item_box.insert(item, at);
            }
        }
        // each item outside joined to one inside, as a box made the first time an edge does
        let mut outside_box: HashMap<usize, usize> = HashMap::new();
        let mut outside: Vec<usize> = Vec::new();
        let arrows = self.arrows(|item| {
            if let Some(&at) = item_box.get(&item) {
                return Some(at);
            }
            // a module, the file's or an inline one, and an impl block outside aren't drawn
            let placed = &self.items[item];
            if placed.module == module || !placed.drawn() || placed.item.kind == ItemKind::Impl {
                return None;
            }
            let next = nodes.len() + outside.len();
            Some(*outside_box.entry(item).or_insert_with(|| {
                outside.push(item);
                next
            }))
        });
        let joined: HashSet<usize> = arrows
            .iter()
            .filter(|arrow| arrow.from < nodes.len() || arrow.to < nodes.len())
            .flat_map(|arrow| [arrow.from, arrow.to])
            .collect();
        let (arrows, outside) = keep_joined(arrows, outside, nodes.len(), &joined);
        for item in outside {
            let label = self.outside_label(item);
            nodes.push(self.item_node(item, label, badges, None));
        }
        let c = &self.crates[m.krate];
        Drawn {
            focus: Some(0),
            nodes,
            arrows,
            trail: vec![
                CodeCrumb {
                    level: CodeLevel::Crates,
                    label: "Crates".to_string(),
                },
                CodeCrumb {
                    level: CodeLevel::Crate(c.id()),
                    label: c.label.clone(),
                },
                CodeCrumb {
                    level: CodeLevel::Module(self.module_id(m)),
                    label: m.path.clone(),
                },
            ],
        }
    }

    /// What an item's box says inside its group: a member's own name alone, `items` for
    /// `Rust::items` in `Rust`, and an item the module holds itself its name below the module
    ///
    /// # Arguments
    ///
    /// * `item` - The item, by its index
    /// * `parent` - The box of the group it is drawn in
    fn member_label(&self, item: usize, parent: usize) -> String {
        let placed = &self.items[item];
        match (parent, placed.rel.rsplit_once("::")) {
            (0, _) | (_, None) => placed.rel.clone(),
            (_, Some((_, own))) => own.to_string(),
        }
    }

    /// What a box outside the level says: its module's last segment, then its name below it,
    /// so `parse` in `reef::outline` is `outline::parse`
    ///
    /// # Arguments
    ///
    /// * `item` - The item, by its index
    fn outside_label(&self, item: usize) -> String {
        let placed = &self.items[item];
        let module = &self.modules[placed.module].path;
        let last = module.rsplit("::").next().unwrap_or(module);
        format!("{last}::{}", placed.rel)
    }
}

/// Keeps the arrows that join a box inside a level, and the boxes outside they join, their
/// indexes moved to close the gaps those left out leave
///
/// # Arguments
///
/// * `arrows` - The arrows found
/// * `outside` - The boxes outside, in the order they were made, each standing for what made it
/// * `inside` - How many boxes lie inside the level, before those outside
/// * `joined` - The boxes an arrow joining one inside ends at
fn keep_joined<T: Copy>(
    arrows: Vec<CodeArrow>,
    outside: Vec<T>,
    inside: usize,
    joined: &HashSet<usize>,
) -> (Vec<CodeArrow>, Vec<T>) {
    // each box outside kept, and its index among the kept
    let mut moved: HashMap<usize, usize> = HashMap::new();
    let mut kept = Vec::new();
    for (at, what) in outside.into_iter().enumerate() {
        let index = inside + at;
        if joined.contains(&index) {
            moved.insert(index, inside + kept.len());
            kept.push(what);
        }
    }
    let to = |index: usize| match index < inside {
        true => Some(index),
        false => moved.get(&index).copied(),
    };
    let arrows = arrows
        .into_iter()
        .filter(|arrow| arrow.from < inside || arrow.to < inside)
        .filter_map(|arrow| {
            Some(CodeArrow {
                from: to(arrow.from)?,
                to: to(arrow.to)?,
                calls: arrow.calls,
            })
        })
        .collect();
    (arrows, kept)
}

/// One level drawn: its boxes and arrows, the box it opens and the trail up to it
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Drawn {
    /// The box of what the level opens, by its index; none for every crate
    pub focus: Option<usize>,
    /// Its boxes, each group before its members
    pub nodes: Vec<CodeNode>,
    /// Its arrows, each pair once
    pub arrows: Vec<CodeArrow>,
    /// The levels above it and itself
    pub trail: Vec<CodeCrumb>,
}

impl Drawn {
    /// The level as the service answers it, at a commit on a branch
    ///
    /// # Arguments
    ///
    /// * `commit` - The commit it was read at
    /// * `branch` - The branch that commit is the newest ingested on
    /// * `level` - The level
    pub fn answer(self, commit: &str, branch: &str, level: CodeLevel) -> CodeGraph {
        CodeGraph {
            commit: commit.to_string(),
            branch: branch.to_string(),
            level,
            focus: self.focus,
            nodes: self.nodes,
            arrows: self.arrows,
            trail: self.trail,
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
    fn item(name: &str, kind: ItemKind, owner: Option<&str>, lines: (u32, u32)) -> CodeItem {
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
        }
    }

    /// A commit's code: each file's path, module, text and items, kept as a blob named for it
    ///
    /// # Arguments
    ///
    /// * `files` - Each file's path, module, text and items
    fn commit(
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
        Index::build(&files, &blobs, edges)
    }

    /// The labels of a level's boxes, each with the label of the group it is in
    ///
    /// # Arguments
    ///
    /// * `drawn` - The level
    fn placed(drawn: &Drawn) -> Vec<(String, Option<String>, bool)> {
        drawn
            .nodes
            .iter()
            .map(|node| {
                let parent = node.parent.map(|p| drawn.nodes[p].label.clone());
                (node.label.clone(), parent, node.outside)
            })
            .collect()
    }

    /// The arrows of a level, by their ends' labels
    ///
    /// # Arguments
    ///
    /// * `drawn` - The level
    fn arrowed(drawn: &Drawn) -> Vec<(String, String, bool)> {
        let mut arrows: Vec<(String, String, bool)> = drawn
            .arrows
            .iter()
            .map(|arrow| {
                (
                    drawn.nodes[arrow.from].label.clone(),
                    drawn.nodes[arrow.to].label.clone(),
                    arrow.calls,
                )
            })
            .collect();
        arrows.sort();
        arrows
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
        assert_eq!(index.path_of(works), "a::tests::works");
        assert!(index.items[works].test);
        // a trait's method on a type is found by its plain name too
        let m = index.find("a/src/lib.rs", "S::m").unwrap();
        assert_eq!(index.items[m].item.name, "<S as T>::m");
        assert!(!index.items[index.find("a/src/lib.rs", "f").unwrap()].test);
        assert!(index.items[index.find("b/tests/remote.rs", "b_works").unwrap()].test);
    }

    /// Every crate is drawn, with arrows between them from their items' edges, solid where one
    /// calls and dashed where one only uses
    #[test]
    fn every_crate_and_the_arrows_between_them() {
        let index = two_packages();
        let tied = HashMap::from([(
            index.find("a/src/more.rs", "g").unwrap(),
            Badge {
                tied: 2,
                flagged: 1,
            },
        )]);
        let drawn = index.level(&CodeLevel::Crates, &tied).unwrap();
        assert_eq!(drawn.focus, None);
        assert_eq!(
            arrowed(&drawn),
            [
                ("remote (a)".to_string(), "a".to_string(), true),
                ("remote (b)".to_string(), "a".to_string(), false)
            ]
        );
        // a crate counts its items, its modules and impl blocks left out, and its items' ties
        let a = &drawn.nodes[0];
        assert_eq!((a.items, a.tied, a.flagged), (11, 2, 1));
        assert_eq!(a.kind, CodeKind::Crate);
    }

    /// A crate's level holds its modules, the crates outside it that its modules reach or are
    /// reached from drawn faded, and no arrow within one box
    #[test]
    fn a_crates_modules_and_the_crates_around_them() {
        let index = two_packages();
        let drawn = index
            .level(&CodeLevel::Crate("crate:a#a".to_string()), &Badges::new())
            .unwrap();
        assert_eq!(drawn.focus, Some(0));
        assert_eq!(
            placed(&drawn),
            [
                ("a".to_string(), None, false),
                ("a".to_string(), Some("a".to_string()), false),
                ("more".to_string(), Some("a".to_string()), false),
                ("tests".to_string(), Some("a".to_string()), false),
                ("remote (a)".to_string(), None, true),
                ("remote (b)".to_string(), None, true),
            ]
        );
        assert_eq!(
            arrowed(&drawn),
            [
                ("a".to_string(), "more".to_string(), true),
                ("more".to_string(), "a".to_string(), false),
                ("remote (a)".to_string(), "more".to_string(), true),
                ("remote (b)".to_string(), "more".to_string(), false),
                ("tests".to_string(), "a".to_string(), true),
            ]
        );
        let trail: Vec<&str> = drawn.trail.iter().map(|c| c.label.as_str()).collect();
        assert_eq!(trail, ["Crates", "a"]);
    }

    /// A module's level holds its items, each type its members and its impls' methods, an impl
    /// of a type from elsewhere a group of its own, and the items outside it that its own reach
    /// or are reached from, faded; maybe calls and contains draw no arrow
    #[test]
    fn a_modules_items_and_the_items_around_them() {
        let index = two_packages();
        let drawn = index
            .level(&CodeLevel::Module("mod:a#a".to_string()), &Badges::new())
            .unwrap();
        let s = |l: &str| Some(l.to_string());
        assert_eq!(
            placed(&drawn),
            [
                ("a".to_string(), None, false),
                ("S".to_string(), s("a"), false),
                ("x".to_string(), s("S"), false),
                ("new".to_string(), s("S"), false),
                ("m".to_string(), s("S"), false),
                ("T".to_string(), s("a"), false),
                ("m".to_string(), s("T"), false),
                ("impl From<u8> for Other".to_string(), s("a"), false),
                ("from".to_string(), s("impl From<u8> for Other"), false),
                ("f".to_string(), s("a"), false),
                ("more::g".to_string(), None, true),
                ("tests::works".to_string(), None, true),
            ]
        );
        assert_eq!(
            arrowed(&drawn),
            [
                ("S".to_string(), "T".to_string(), false),
                ("f".to_string(), "more::g".to_string(), true),
                ("f".to_string(), "new".to_string(), true),
                ("m".to_string(), "m".to_string(), false),
                ("more::g".to_string(), "x".to_string(), false),
                ("new".to_string(), "S".to_string(), false),
                ("tests::works".to_string(), "f".to_string(), true),
            ]
        );
        // a box outside is an item, its file and name given, and so is one inside
        let g = drawn.nodes.iter().find(|n| n.label == "more::g").unwrap();
        assert_eq!(g.id, "a/src/more.rs::g");
        assert_eq!(g.path, "a::more::g");
        let trail: Vec<&str> = drawn.trail.iter().map(|c| c.label.as_str()).collect();
        assert_eq!(trail, ["Crates", "a", "a"]);
        // and a level of nothing the commit holds is refused
        assert!(
            index
                .level(
                    &CodeLevel::Module("mod:a#a::gone".to_string()),
                    &Badges::new()
                )
                .is_err()
        );
    }

    /// The tests that reach an item are found back through calls and maybe calls, through two
    /// fns, and through a fn used as a value, nearest first
    #[test]
    fn tests_reaching_an_item() {
        let index = two_packages();
        let named = |file: &str, name: &str| index.find(file, name).unwrap();
        let reached = |file: &str, name: &str| -> Vec<(String, u32)> {
            index
                .tests_reaching(named(file, name))
                .into_iter()
                .map(|(test, steps)| (index.path_of(test), steps))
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
