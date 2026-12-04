//! A commit's Rust code as the resolver reads it (C192), and the typed parse X10 chose: every
//! reference found among the repo's items by its file's `use` lines and module paths, and a
//! method's by its receiver's type
//!
//! - **Names, then types.** A path resolves by `crate`, `self`, `super` and the file's `use`
//!   lines, `pub use` lines followed through the modules on the way, then by its own module and
//!   its globs, then, as a last resort, by every item whose path ends with it. A method resolves
//!   by its receiver's type, read from `self`, the locals' types and values, fields, what a call
//!   returns, `?` and `unwrap`. An untyped receiver's method whose name std defines is std's.
//! - **Only the crates a caller can use.** Every lookup leaves out the items of a crate the
//!   caller's crate doesn't depend on, so a last resort never reaches into another package's
//!   tests, as X10's reached `Kept::default` into reef-app.
//! - **Every fn left.** A call its narrowing leaves with one fn is that fn's; one left with
//!   several is each's, as maybe edges.

use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use reef_api::outline::ItemKind;

use super::facts::{Fact, Facts, Recv, Ref, RefKind, TypeExpr};

/// The names Rust's prelude and std's macros bring in, which are never the repo's
const PRELUDE: &[&str] = &[
    "Some",
    "None",
    "Ok",
    "Err",
    "Box",
    "Vec",
    "String",
    "Option",
    "Result",
    "drop",
    "Default",
    "From",
    "Into",
    "Iterator",
    "ToString",
    "Clone",
    "format_args",
    "panic",
    "assert",
    "Send",
    "Sync",
    "Sized",
    "Copy",
    "Fn",
    "FnMut",
    "FnOnce",
    "PartialEq",
    "Eq",
    "PartialOrd",
    "Ord",
    "Debug",
    "Hash",
    "IntoIterator",
    "Extend",
    "AsRef",
    "AsMut",
    "ToOwned",
    "Drop",
    "Unpin",
    "TryFrom",
    "TryInto",
    "DoubleEndedIterator",
    "ExactSizeIterator",
];

/// Rust's primitive types, which no path of the repo's names
const PRIMITIVES: &[&str] = &[
    "bool", "char", "str", "u8", "u16", "u32", "u64", "u128", "usize", "i8", "i16", "i32", "i64",
    "i128", "isize", "f32", "f64", "Self", "_",
];

/// The wrappers a method call sees through to their inner type
const DEREFS: &[&str] = &["Box", "Arc", "Rc", "Pin", "Cow"];

/// The method names std's types and traits define, read from the sysroot's sources by
/// `x10-edges std-names` (`spikes/x10-edges`), which regenerates this file
const STD_METHODS: &str = include_str!("../../../assets/std-methods.txt");

/// An item's index among all of a commit's items
pub type ItemId = usize;

/// A crate's index among a commit's crates
pub type CrateId = u32;

/// One Rust file of a commit, as the index holds it
#[derive(Debug, Clone)]
pub struct File {
    /// Its path from the repo's root
    pub path: String,
    /// Its module's path, its crate's name first
    pub module: Vec<String>,
    /// The crate it is in
    pub krate: CrateId,
    /// What the parse found in it
    pub facts: Rc<Facts>,
    /// The id of its first item; the rest follow in order
    pub first: ItemId,
}

/// One item of a commit
#[derive(Debug, Clone)]
pub struct Item {
    /// The file it is in
    pub file: usize,
    /// Its index among its file's facts' items
    pub local: usize,
    /// Its path in its crate, such as `reef::outline::rust::Rust::items`
    pub crate_path: Vec<String>,
}

/// The crates each crate can use: itself and the repo's crates it depends on, or any
#[derive(Debug, Clone, Default)]
pub struct Reach {
    /// The crates each crate can use, by its id; one missing can use any
    pub uses: HashMap<CrateId, HashSet<CrateId>>,
}

impl Reach {
    /// Whether a crate can use another
    ///
    /// # Arguments
    ///
    /// * `from` - The crate using
    /// * `to` - The crate used
    pub fn can(&self, from: CrateId, to: CrateId) -> bool {
        from == to || self.uses.get(&from).is_none_or(|uses| uses.contains(&to))
    }
}

/// A commit's code: every file's facts, every item named by its crate path, and the maps
/// resolution looks names up in
pub struct Index {
    /// Its files
    pub files: Vec<File>,
    /// Its items, file by file
    pub items: Vec<Item>,
    /// Its items by their names, those no path names left out
    pub by_name: HashMap<String, Vec<ItemId>>,
    /// Its crates' names
    pub crates: HashSet<String>,
    /// The crates each crate can use
    pub reach: Reach,
}

/// One file the index is built from
pub struct IndexFile {
    /// Its path from the repo's root
    pub path: String,
    /// Its module's path, as `a::b::c`, its crate's name first
    pub module: String,
    /// The crate it is in
    pub krate: CrateId,
    /// What the parse found in it
    pub facts: Rc<Facts>,
}

impl Index {
    /// Builds the index of a commit's files
    ///
    /// # Arguments
    ///
    /// * `files` - Each file, with its facts
    /// * `reach` - The crates each crate can use
    pub fn build(files: Vec<IndexFile>, reach: Reach) -> Index {
        let mut index = Index {
            files: Vec::with_capacity(files.len()),
            items: Vec::new(),
            by_name: HashMap::new(),
            crates: HashSet::new(),
            reach,
        };
        for one in files {
            let module: Vec<String> = one
                .module
                .split("::")
                .filter(|part| !part.is_empty())
                .map(str::to_string)
                .collect();
            if let Some(krate) = module.first() {
                index.crates.insert(krate.clone());
            }
            let file = index.files.len();
            let first = index.items.len();
            for (local, fact) in one.facts.items.iter().enumerate() {
                let id = index.items.len();
                // a name no path names isn't looked up by name
                let named = !fact.name.is_empty()
                    && !matches!(
                        fact.kind,
                        ItemKind::Impl | ItemKind::Field | ItemKind::Macro
                    );
                if named {
                    index.by_name.entry(fact.name.clone()).or_default().push(id);
                }
                index.items.push(Item {
                    file,
                    local,
                    crate_path: crate_path(&module, fact),
                });
            }
            index.files.push(File {
                path: one.path,
                module,
                krate: one.krate,
                facts: one.facts,
                first,
            });
        }
        index
    }

    /// An item's facts
    ///
    /// # Arguments
    ///
    /// * `id` - The item
    pub fn raw(&self, id: ItemId) -> &Fact {
        let item = &self.items[id];
        &self.files[item.file].facts.items[item.local]
    }

    /// The id of a file's item by its index among the file's facts' items
    ///
    /// # Arguments
    ///
    /// * `file` - The file
    /// * `local` - The item's index in it
    pub fn item_of(&self, file: usize, local: usize) -> ItemId {
        self.files[file].first + local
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

    /// Whether a file's crate can use an item
    ///
    /// # Arguments
    ///
    /// * `file` - The file using it
    /// * `id` - The item
    fn reaches(&self, file: usize, id: ItemId) -> bool {
        let to = self.files[self.items[id].file].krate;
        self.reach.can(self.files[file].krate, to)
    }
}

/// An item's path in its crate: its file's module, its inline modules, its owner and its name
///
/// # Arguments
///
/// * `module` - Its file's module path
/// * `fact` - The item
fn crate_path(module: &[String], fact: &Fact) -> Vec<String> {
    let mut path = module.to_vec();
    path.extend(fact.module.iter().cloned());
    if let Some(owner) = &fact.owner {
        path.push(owner.clone());
    }
    if !fact.name.is_empty() {
        path.push(fact.name.clone());
    }
    path
}

/// Whether a path names an item: its plain suffix, or that led by the crate's name with modules
/// between left out
///
/// # Arguments
///
/// * `name` - The path's segments, as written
/// * `full` - The item's crate path's segments
fn matches(name: &[String], full: &[String]) -> bool {
    // a name is never longer than the path it names
    if name.is_empty() || name.len() > full.len() {
        return false;
    }
    // the plain suffix
    if full.ends_with(name) {
        return true;
    }
    // led by the crate's name, with modules between left out
    name.len() > 1 && name[0] == full[0] && full.ends_with(&name[1..])
}

/// What a name resolved to
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Resolved {
    /// The repo's items, the most likely tier alone
    Items(Vec<ItemId>),
    /// Something outside the repo
    External,
    /// Nothing the parse can tell
    Unknown,
}

/// What a reference turned out to be
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    /// The repo's items it names: a call's fns, or what a type, a value or a trait names
    Items(Vec<ItemId>),
    /// A tuple struct or a variant built by a call, which it uses
    Ctor(Vec<ItemId>),
    /// Something outside the repo
    External,
    /// A closure or a fn held in a local
    Local,
    /// Nothing found
    None,
}

/// A value's type, as far as the parse can tell
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ty {
    /// One of the repo's types or traits
    Item(ItemId),
    /// A generic, `dyn` or `impl` value, by its traits
    Bound(Vec<ItemId>),
    /// A type outside the repo, by its last name, with its arguments
    Ext(String, Vec<Ty>),
    /// A tuple of types
    Tuple(Vec<Ty>),
    /// Unknown
    Unknown,
}

/// Where a name is written: its file, its inline modules, the impl's type around it and the
/// generic params in scope
#[derive(Debug, Clone)]
pub struct Ctx<'a> {
    /// The file
    pub file: usize,
    /// The inline modules
    pub module: &'a [String],
    /// The impl's type around it, as written
    pub owner: Option<&'a TypeExpr>,
    /// The trait around a trait's own fn
    pub in_trait: Option<ItemId>,
    /// The generic params in scope, with their bounds
    pub bounds: Vec<&'a (String, Vec<Vec<String>>)>,
}

/// Resolves references by name and type, with the members of each type found once
pub struct Resolver<'a> {
    /// The commit's code
    pub index: &'a Index,
    /// Each type's or trait's members by name: methods, associated items and variants
    members: HashMap<(ItemId, String), Vec<ItemId>>,
    /// The traits each type implements
    implements: HashMap<ItemId, Vec<ItemId>>,
    /// The members of trait impls on types outside the repo, by the type's last name and theirs
    ext_members: HashMap<(String, String), Vec<ItemId>>,
    /// The method names std defines, which an untyped receiver's call is read as
    std_methods: HashSet<&'static str>,
    /// Each module's file and inline modules, by its path, crate name first
    modules: HashMap<Vec<String>, (usize, Vec<String>)>,
    /// The names of every file's module, each file's last
    file_modules: HashSet<String>,
}

impl<'a> Resolver<'a> {
    /// Finds every type's members and traits
    ///
    /// # Arguments
    ///
    /// * `index` - The commit's code
    pub fn new(index: &'a Index) -> Self {
        let mut resolver = Resolver {
            index,
            members: HashMap::new(),
            implements: HashMap::new(),
            ext_members: HashMap::new(),
            std_methods: STD_METHODS.lines().map(str::trim).collect(),
            modules: HashMap::new(),
            file_modules: HashSet::new(),
        };
        // every module: each file's, then its inline ones
        for (at, file) in index.files.iter().enumerate() {
            resolver
                .modules
                .entry(file.module.clone())
                .or_insert((at, Vec::new()));
            if let Some(last) = file.module.last() {
                resolver.file_modules.insert(last.clone());
            }
            for fact in file
                .facts
                .items
                .iter()
                .filter(|fact| fact.kind == ItemKind::Mod)
            {
                if fact.name.is_empty() {
                    continue;
                }
                let mut inline = fact.module.clone();
                inline.push(fact.name.clone());
                resolver
                    .modules
                    .entry(index.module_of(at, &inline))
                    .or_insert((at, inline));
            }
        }
        for id in 0..index.items.len() {
            let fact = index.raw(id);
            match fact.kind {
                // an impl names its type's traits
                ItemKind::Impl => {
                    resolver.add_impl(id);
                    continue;
                }
                // a field is read through its struct, and the rest are members of nothing
                ItemKind::Field | ItemKind::Macro | ItemKind::Mod => continue,
                _ => {}
            }
            let ctx = resolver.ctx_of(id);
            // a trait's own item or an enum's variant belongs to the type of its owner's name in
            // its own module
            if fact.owner.is_some() && fact.owner_written.is_none() {
                let owner = fact.owner.clone().unwrap_or_default();
                if let Resolved::Items(found) = resolver.resolve(&ctx, &[owner]) {
                    for owner in found.into_iter().filter(|o| index.raw(*o).kind_is_type()) {
                        resolver
                            .members
                            .entry((owner, fact.name.clone()))
                            .or_default()
                            .push(id);
                    }
                }
                continue;
            }
            // an impl's member belongs to its type, or to a name outside the repo
            let Some(written) = &fact.owner_written else {
                continue;
            };
            match resolver.ty(&ctx, written) {
                Ty::Item(owner) => {
                    resolver
                        .members
                        .entry((owner, fact.name.clone()))
                        .or_default()
                        .push(id);
                }
                _ => {
                    if fact.via.is_some() {
                        let owner = fact.owner.clone().unwrap_or_default();
                        resolver
                            .ext_members
                            .entry((owner, fact.name.clone()))
                            .or_default()
                            .push(id);
                    }
                }
            }
        }
        resolver
    }

    /// Notes the trait an impl block implements for its type, once per type
    ///
    /// # Arguments
    ///
    /// * `id` - The impl
    fn add_impl(&mut self, id: ItemId) {
        let fact = self.index.raw(id);
        let (Some(written), Some(via)) = (&fact.owner_written, &fact.via) else {
            return;
        };
        let ctx = self.ctx_of(id);
        let Ty::Item(owner) = self.ty(&ctx, written) else {
            return;
        };
        if let Resolved::Items(traits) = self.resolve(&ctx, via) {
            let have = self.implements.entry(owner).or_default();
            for found in traits {
                if self.index.raw(found).kind == ItemKind::Trait && !have.contains(&found) {
                    have.push(found);
                }
            }
        }
    }

    /// Where an item is written, for resolving the names in its signature and body
    ///
    /// # Arguments
    ///
    /// * `id` - The item
    pub fn ctx_of(&self, id: ItemId) -> Ctx<'a> {
        let index = self.index;
        let item = &index.items[id];
        let fact = &index.files[item.file].facts.items[item.local];
        let mut bounds: Vec<&'a (String, Vec<Vec<String>>)> = fact.bounds.iter().collect();
        if let Some(sig) = &fact.sig {
            bounds.extend(sig.bounds.iter());
        }
        // a trait's own item knows its trait
        let in_trait = match (fact.in_trait, &fact.owner) {
            (true, Some(owner)) => index.by_name.get(owner).and_then(|found| {
                found.iter().copied().find(|candidate| {
                    let other = index.raw(*candidate);
                    other.kind == ItemKind::Trait
                        && index.items[*candidate].file == item.file
                        && other.module == fact.module
                })
            }),
            _ => None,
        };
        Ctx {
            file: item.file,
            module: &fact.module,
            owner: fact.owner_written.as_ref(),
            in_trait,
            bounds,
        }
    }

    /// A path made absolute, crate name first, if `crate`, `self`, `super` or a `use` line
    /// tells where it starts
    ///
    /// # Arguments
    ///
    /// * `ctx` - Where it is written
    /// * `path` - The path
    /// * `depth` - How many `use` lines were followed to get here
    fn absolute(&self, ctx: &Ctx, path: &[String], depth: u32) -> Option<Vec<String>> {
        let module = self.index.module_of(ctx.file, ctx.module);
        let first = path.first()?.as_str();
        match first {
            "crate" => {
                let mut full = vec![module.first()?.clone()];
                full.extend(path[1..].iter().cloned());
                Some(full)
            }
            "self" => {
                let mut full = module;
                full.extend(path[1..].iter().cloned());
                Some(full)
            }
            "super" => {
                // each `super` climbs one module
                let mut full = module;
                let mut rest = path;
                while rest.first().map(String::as_str) == Some("super") {
                    if full.len() > 1 {
                        full.pop();
                    }
                    rest = &rest[1..];
                }
                full.extend(rest.iter().cloned());
                Some(full)
            }
            _ if self.index.crates.contains(first) && depth > 0 => Some(path.to_vec()),
            _ => {
                if depth > 3 {
                    return None;
                }
                // a `use` in the same module first, then any in the file
                let uses = &self.index.files[ctx.file].facts.uses;
                let found = uses
                    .iter()
                    .find(|used| !used.glob && used.alias == first && used.module == ctx.module)
                    .or_else(|| uses.iter().find(|used| !used.glob && used.alias == first))?;
                let used_ctx = Ctx {
                    module: &found.module,
                    ..ctx.clone()
                };
                let mut full = match found.path.first().map(String::as_str) {
                    Some("crate" | "self" | "super") => {
                        self.absolute(&used_ctx, &found.path, depth + 1)?
                    }
                    Some(head) if self.index.crates.contains(head) => found.path.clone(),
                    // a module of the use's own module, as 2018's paths allow
                    Some(_) => {
                        let mut local = self.index.module_of(ctx.file, &found.module);
                        local.extend(found.path.iter().cloned());
                        if self.any_under(ctx.file, &local) {
                            local
                        } else {
                            // a crate outside the repo
                            found.path.clone()
                        }
                    }
                    None => return None,
                };
                full.extend(path[1..].iter().cloned());
                Some(full)
            }
        }
    }

    /// An absolute path with a `use` line of a module along it followed, as a re-export is:
    /// `a::shared::X` where `a`'s root says `pub use b::shared` reads `b::shared::X`
    ///
    /// # Arguments
    ///
    /// * `file` - The file the path is written in
    /// * `full` - The path, crate name first
    /// * `depth` - How many `use` lines were followed to get here
    fn follow_uses(&self, file: usize, full: &[String], depth: u32) -> Option<Vec<String>> {
        if depth > 4 {
            return None;
        }
        // the longest module on the path whose next name is one of its `use` lines
        for at in (1..full.len()).rev() {
            let Some((module_file, inline)) = self.modules.get(&full[..at]) else {
                continue;
            };
            let uses = &self.index.files[*module_file].facts.uses;
            let Some(found) = uses
                .iter()
                .find(|used| !used.glob && used.alias == full[at] && used.module == *inline)
            else {
                continue;
            };
            let ctx = Ctx {
                file: *module_file,
                module: inline,
                owner: None,
                in_trait: None,
                bounds: Vec::new(),
            };
            let Some(mut followed) = self.absolute(&ctx, &found.path, 1) else {
                continue;
            };
            followed.extend(full[at + 1..].iter().cloned());
            if !self.named(file, &followed, true).is_empty() {
                return Some(followed);
            }
            return self
                .follow_uses(file, &followed, depth + 1)
                .or(Some(followed));
        }
        None
    }

    /// Whether any item a file can use has a crate path that starts with a path
    ///
    /// # Arguments
    ///
    /// * `file` - The file
    /// * `prefix` - The path
    fn any_under(&self, file: usize, prefix: &[String]) -> bool {
        let Some(last) = prefix.last() else {
            return false;
        };
        self.index.by_name.get(last).is_some_and(|found| {
            found.iter().any(|id| {
                self.index.items[*id].crate_path.starts_with(prefix)
                    && self.index.reaches(file, *id)
            })
        }) || self.modules.contains_key(prefix)
    }

    /// The items a file can use whose crate path is a path exactly, or ends with it
    ///
    /// # Arguments
    ///
    /// * `file` - The file the path is written in
    /// * `path` - The path
    /// * `exact` - Whether only an exact crate path counts
    fn named(&self, file: usize, path: &[String], exact: bool) -> Vec<ItemId> {
        let Some(last) = path.last() else {
            return Vec::new();
        };
        let Some(found) = self.index.by_name.get(last) else {
            return Vec::new();
        };
        found
            .iter()
            .copied()
            .filter(|id| {
                let full = &self.index.items[*id].crate_path;
                let named = if exact {
                    full.as_slice() == path
                } else {
                    matches(path, full)
                };
                named && self.index.reaches(file, *id)
            })
            .collect()
    }

    /// Resolves a written path in a scope to the repo's items, the likeliest tier alone
    ///
    /// # Arguments
    ///
    /// * `ctx` - Where it is written
    /// * `path` - The path, as written
    pub fn resolve(&self, ctx: &Ctx, path: &[String]) -> Resolved {
        let Some(first) = path.first() else {
            return Resolved::Unknown;
        };
        // `Self` and `Self::m`
        if first == "Self" {
            let owner = match (ctx.owner, ctx.in_trait) {
                (Some(owner), _) => self.ty(ctx, owner),
                (None, Some(found)) => Ty::Bound(vec![found]),
                (None, None) => Ty::Unknown,
            };
            return match (owner, path.len()) {
                (Ty::Item(owner), 1) => Resolved::Items(vec![owner]),
                (Ty::Unknown, _) => Resolved::Unknown,
                (_, 1) => Resolved::External,
                (owner, _) => match self.members_of(&owner, &path[1]) {
                    found if found.is_empty() => Resolved::External,
                    found => Resolved::Items(found),
                },
            };
        }
        let file = ctx.file;
        // a path `crate`, `self`, `super` or a `use` line places
        if let Some(full) = self.absolute(ctx, path, 0) {
            if !full
                .first()
                .is_some_and(|head| self.index.crates.contains(head))
            {
                return Resolved::External;
            }
            let exact = self.named(file, &full, true);
            if !exact.is_empty() {
                return Resolved::Items(exact);
            }
            // a re-export, or a type's member
            let loose = self.named(file, &full, false);
            if !loose.is_empty() {
                return Resolved::Items(loose);
            }
            // a module's `use` line on the way, followed
            if let Some(followed) = self.follow_uses(file, &full, 0) {
                let exact = self.named(file, &followed, true);
                if !exact.is_empty() {
                    return Resolved::Items(exact);
                }
                let found = self.member_path(file, &followed);
                if found != Resolved::Unknown {
                    return found;
                }
            }
            return self.member_path(file, &full);
        }
        // the item of that path in the same module
        let mut here = self.index.module_of(file, ctx.module);
        here.extend(path.iter().cloned());
        let exact = self.named(file, &here, true);
        if !exact.is_empty() {
            return Resolved::Items(exact);
        }
        // a glob's module
        let uses = &self.index.files[file].facts.uses;
        for glob in uses.iter().filter(|used| used.glob) {
            let glob_ctx = Ctx {
                module: &glob.module,
                ..ctx.clone()
            };
            let base = match self.absolute(&glob_ctx, &glob.path, 1) {
                Some(base) => base,
                None => {
                    let mut local = self.index.module_of(file, &glob.module);
                    local.extend(glob.path.iter().cloned());
                    local
                }
            };
            let mut full = base;
            full.extend(path.iter().cloned());
            let found = self.named(file, &full, false);
            if !found.is_empty() {
                return Resolved::Items(found);
            }
        }
        // the prelude's names, and a crate the repo doesn't hold
        if path.len() == 1 && PRELUDE.contains(&first.as_str()) {
            return Resolved::External;
        }
        if path.len() > 1 && !self.any_module(first) {
            return Resolved::External;
        }
        // failing all else, every item a caller can use whose path ends with it
        let found = self.named(file, path, false);
        if found.is_empty() {
            return Resolved::External;
        }
        // the caller's own crate first
        let krate = self.index.files[file].krate;
        let own: Vec<ItemId> = found
            .iter()
            .copied()
            .filter(|id| self.index.files[self.index.items[*id].file].krate == krate)
            .collect();
        Resolved::Items(if own.is_empty() { found } else { own })
    }

    /// Resolves an absolute path no item has, as a type's member: `a::T::m`
    ///
    /// # Arguments
    ///
    /// * `file` - The file it is written in
    /// * `full` - The path, crate name first
    fn member_path(&self, file: usize, full: &[String]) -> Resolved {
        if full.len() < 2 {
            return Resolved::Unknown;
        }
        let (owner, name) = full.split_at(full.len() - 1);
        let types = self.named(file, owner, false);
        let mut found = Vec::new();
        for ty in types
            .into_iter()
            .filter(|id| self.index.raw(*id).kind_is_type())
        {
            found.extend(self.members_of(&Ty::Item(ty), &name[0]));
        }
        if found.is_empty() {
            Resolved::Unknown
        } else {
            Resolved::Items(found)
        }
    }

    /// Whether a name is a crate, a module or a type somewhere in the repo
    ///
    /// # Arguments
    ///
    /// * `name` - The name
    fn any_module(&self, name: &str) -> bool {
        if self.index.crates.contains(name) || self.file_modules.contains(name) {
            return true;
        }
        // an inline module or a type of that name
        self.index.by_name.get(name).is_some_and(|found| {
            found.iter().any(|id| {
                let fact = self.index.raw(*id);
                fact.kind == ItemKind::Mod || fact.kind_is_type()
            })
        })
    }

    /// A written type's type
    ///
    /// # Arguments
    ///
    /// * `ctx` - Where it is written
    /// * `expr` - The type
    pub fn ty(&self, ctx: &Ctx, expr: &TypeExpr) -> Ty {
        match expr {
            TypeExpr::Ref(inner) => self.ty(ctx, inner),
            TypeExpr::Bounds(traits) => self.bound(ctx, traits),
            TypeExpr::Other => Ty::Unknown,
            TypeExpr::Tuple(elements) => {
                Ty::Tuple(elements.iter().map(|one| self.ty(ctx, one)).collect())
            }
            TypeExpr::Elem(inner, at) => {
                // a repo tuple struct's or variant's positional field
                if let TypeExpr::Path(path, _) = &**inner
                    && let Resolved::Items(found) = self.resolve(ctx, path)
                    && let [one] = found.as_slice()
                    && matches!(
                        self.index.raw(*one).kind,
                        ItemKind::Struct | ItemKind::Variant
                    )
                {
                    let found = self.elem(&Ty::Item(*one), *at);
                    if found != Ty::Unknown {
                        return found;
                    }
                }
                // else the element of what it is, or its argument at that place
                let base = self.ty(ctx, inner);
                let found = self.elem(&base, *at);
                if found != Ty::Unknown {
                    return found;
                }
                match &**inner {
                    TypeExpr::Path(_, args) => match args.get(*at as usize) {
                        Some(arg) => self.ty(ctx, arg),
                        None => Ty::Unknown,
                    },
                    _ => Ty::Unknown,
                }
            }
            TypeExpr::Path(path, args) => {
                let Some(last) = path.last() else {
                    return Ty::Unknown;
                };
                // a wrapper a method call sees through
                if DEREFS.contains(&last.as_str()) && args.len() == 1 {
                    return self.ty(ctx, &args[0]);
                }
                // a generic param, by its bounds
                if path.len() == 1
                    && let Some((_, traits)) = ctx.bounds.iter().find(|(name, _)| name == last)
                {
                    return self.bound(ctx, traits);
                }
                if path.len() == 1 && last == "Self" {
                    return match (ctx.owner, ctx.in_trait) {
                        (Some(owner), _) => self.ty(ctx, owner),
                        (None, Some(found)) => Ty::Bound(vec![found]),
                        (None, None) => Ty::Unknown,
                    };
                }
                if path.len() == 1 && PRIMITIVES.contains(&last.as_str()) {
                    return Ty::Ext(last.clone(), Vec::new());
                }
                match self.resolve(ctx, path) {
                    Resolved::Items(found) => {
                        let types: Vec<ItemId> = found
                            .into_iter()
                            .filter(|id| self.index.raw(*id).kind_is_type())
                            .collect();
                        match types.as_slice() {
                            [one] if self.index.raw(*one).kind == ItemKind::Trait => {
                                Ty::Bound(vec![*one])
                            }
                            [one] => Ty::Item(*one),
                            _ => Ty::Unknown,
                        }
                    }
                    Resolved::External => Ty::Ext(
                        last.clone(),
                        args.iter().map(|arg| self.ty(ctx, arg)).collect(),
                    ),
                    Resolved::Unknown => Ty::Unknown,
                }
            }
        }
    }

    /// The element at an index of a value's type: a tuple's, a repo type's positional field's,
    /// or an option's or result's value
    ///
    /// # Arguments
    ///
    /// * `ty` - The value's type
    /// * `at` - The index
    fn elem(&self, ty: &Ty, at: u32) -> Ty {
        match ty {
            Ty::Tuple(elements) => elements.get(at as usize).cloned().unwrap_or(Ty::Unknown),
            Ty::Item(owner) => {
                let fact = self.index.raw(*owner);
                let Some((_, ty)) = fact.fields.iter().find(|(name, _)| *name == at.to_string())
                else {
                    return Ty::Unknown;
                };
                self.ty(&self.ctx_of(*owner), ty)
            }
            // `Ok(x)` and `Some(x)` take the first argument, `Err(e)` its error's
            Ty::Ext(_, args) => args.get(at as usize).cloned().unwrap_or(Ty::Unknown),
            _ => Ty::Unknown,
        }
    }

    /// The traits a bound names, as a type
    ///
    /// # Arguments
    ///
    /// * `ctx` - Where it is written
    /// * `traits` - The traits' paths
    fn bound(&self, ctx: &Ctx, traits: &[Vec<String>]) -> Ty {
        let mut found = Vec::new();
        for path in traits {
            if let Resolved::Items(items) = self.resolve(ctx, path) {
                found.extend(
                    items
                        .into_iter()
                        .filter(|id| self.index.raw(*id).kind == ItemKind::Trait),
                );
            }
        }
        if found.is_empty() {
            Ty::Unknown
        } else {
            Ty::Bound(found)
        }
    }

    /// The members of a type named a name: its own, then its traits' declarations
    ///
    /// # Arguments
    ///
    /// * `ty` - The type
    /// * `name` - The member's name
    pub fn members_of(&self, ty: &Ty, name: &str) -> Vec<ItemId> {
        match ty {
            Ty::Item(owner) => {
                let own = self
                    .members
                    .get(&(*owner, name.to_string()))
                    .cloned()
                    .unwrap_or_default();
                if !own.is_empty() {
                    return own;
                }
                // a trait's fn it doesn't override
                let traits = self.implements.get(owner).cloned().unwrap_or_default();
                self.members_of(&Ty::Bound(traits), name)
            }
            Ty::Bound(traits) => traits
                .iter()
                .flat_map(|found| {
                    self.members
                        .get(&(*found, name.to_string()))
                        .cloned()
                        .unwrap_or_default()
                })
                .collect(),
            Ty::Ext(owner, _) => self
                .ext_members
                .get(&(owner.clone(), name.to_string()))
                .cloned()
                .unwrap_or_default(),
            Ty::Tuple(_) | Ty::Unknown => Vec::new(),
        }
    }

    /// Every fn a method call of a name could be: those that take `self`
    ///
    /// # Arguments
    ///
    /// * `file` - The file the call is in
    /// * `name` - The method's name
    fn methods_named(&self, file: usize, name: &str) -> Vec<ItemId> {
        self.index
            .by_name
            .get(name)
            .map(|found| {
                found
                    .iter()
                    .copied()
                    .filter(|id| {
                        let fact = self.index.raw(*id);
                        fact.kind == ItemKind::Fn
                            && fact.sig.as_ref().is_some_and(|sig| sig.has_self)
                            && self.index.reaches(file, *id)
                    })
                    .collect()
            })
            .unwrap_or_default()
    }

    /// The innermost local of a name in scope at a byte of a fn
    ///
    /// # Arguments
    ///
    /// * `caller` - The fn
    /// * `name` - The local's name
    /// * `byte` - Where it is read
    fn local(&self, caller: ItemId, name: &str, byte: u32) -> Option<&'a super::facts::Local> {
        let item = &self.index.items[caller];
        let facts: &'a Facts = &self.index.files[item.file].facts;
        facts
            .locals
            .iter()
            .filter(|local| {
                local.from as usize == item.local
                    && local.name == name
                    && local.start <= byte
                    && byte < local.end
            })
            .max_by_key(|local| local.start)
    }

    /// A value's type, as far as the parse tells
    ///
    /// # Arguments
    ///
    /// * `recv` - The value
    /// * `caller` - The fn it is in
    /// * `byte` - Where it is read, so only the locals in scope there count
    /// * `depth` - How deep the reading has gone
    pub fn type_of(&self, recv: &Recv, caller: ItemId, byte: u32, depth: u32) -> Ty {
        if depth > 6 {
            return Ty::Unknown;
        }
        let index = self.index;
        match recv {
            Recv::SelfValue => self.self_ty(caller),
            Recv::Var(name) => {
                // the innermost local of the name in scope, by its type, else its value
                let Some(local) = self.local(caller, name, byte) else {
                    // a capitalized name no local binds is a unit struct's or a constant's
                    if name.starts_with(|first: char| first.is_ascii_uppercase()) {
                        return self.type_of(
                            &Recv::Struct(vec![name.clone()]),
                            caller,
                            byte,
                            depth + 1,
                        );
                    }
                    return Ty::Unknown;
                };
                if let Some(ty) = &local.ty {
                    let found = self.ty(&self.ctx_of(caller), ty);
                    if found != Ty::Unknown {
                        return found;
                    }
                }
                match &local.value {
                    Some(value) => self.type_of(value, caller, local.at, depth + 1),
                    None => Ty::Unknown,
                }
            }
            Recv::Field(inner, field) => match self.type_of(inner, caller, byte, depth + 1) {
                Ty::Item(owner) => self.field_ty(owner, field, caller),
                Ty::Tuple(elements) => field
                    .parse::<usize>()
                    .ok()
                    .and_then(|at| elements.get(at).cloned())
                    .unwrap_or(Ty::Unknown),
                _ => Ty::Unknown,
            },
            Recv::PathCall(path) => match self.resolve(&self.ctx_of(caller), path) {
                Resolved::Items(found) => match found.as_slice() {
                    [one] if index.raw(*one).kind == ItemKind::Fn => self.ret_ty(*one),
                    [one] if index.raw(*one).kind_is_type() => Ty::Item(*one),
                    _ => Ty::Unknown,
                },
                _ => Ty::Unknown,
            },
            Recv::Struct(path) => match self.resolve(&self.ctx_of(caller), path) {
                Resolved::Items(found) => match found.as_slice() {
                    [one] if index.raw(*one).kind_is_type() => Ty::Item(*one),
                    _ => Ty::Unknown,
                },
                _ => Ty::Unknown,
            },
            Recv::Try(inner) => unwrap(self.type_of(inner, caller, byte, depth + 1)),
            Recv::Elem(inner, at) => {
                let ty = self.type_of(inner, caller, byte, depth + 1);
                self.elem(&ty, *at)
            }
            Recv::MethodCall(inner, name) => {
                let ty = self.type_of(inner, caller, byte, depth + 1);
                match name.as_str() {
                    // what unwrapping an option or a result gives
                    "unwrap" | "expect" | "unwrap_or_default" | "unwrap_or" | "unwrap_or_else" => {
                        unwrap(ty)
                    }
                    // what a clone or a borrow of a value is
                    "clone" | "to_owned" | "as_ref" | "as_mut" | "borrow" | "borrow_mut" => ty,
                    _ => match self.members_of(&ty, name).as_slice() {
                        [one] => self.ret_ty(*one),
                        _ => Ty::Unknown,
                    },
                }
            }
            Recv::Unknown => Ty::Unknown,
        }
    }

    /// The impl's type around a fn, or its trait
    ///
    /// # Arguments
    ///
    /// * `caller` - The fn
    fn self_ty(&self, caller: ItemId) -> Ty {
        let ctx = self.ctx_of(caller);
        match (ctx.owner, ctx.in_trait) {
            (Some(owner), _) => self.ty(&ctx, owner),
            (None, Some(found)) => Ty::Bound(vec![found]),
            (None, None) => Ty::Unknown,
        }
    }

    /// A struct's field's type; a field of the struct's generic type takes the bounds the
    /// caller's impl gives that name
    ///
    /// # Arguments
    ///
    /// * `owner` - The struct
    /// * `name` - The field's name
    /// * `caller` - The fn reading the field
    fn field_ty(&self, owner: ItemId, name: &str, caller: ItemId) -> Ty {
        let fact = self.index.raw(owner);
        let Some((_, ty)) = fact.fields.iter().find(|(field, _)| field == name) else {
            return Ty::Unknown;
        };
        // a generic name, bounded by the caller's impl
        if let TypeExpr::Path(path, args) = ty
            && path.len() == 1
            && args.is_empty()
        {
            let ctx = self.ctx_of(caller);
            if let Some((_, traits)) = ctx.bounds.iter().find(|(param, _)| *param == path[0]) {
                return self.bound(&ctx, traits);
            }
        }
        self.ty(&self.ctx_of(owner), ty)
    }

    /// A fn's written return type
    ///
    /// # Arguments
    ///
    /// * `id` - The fn
    fn ret_ty(&self, id: ItemId) -> Ty {
        let fact = self.index.raw(id);
        match fact.sig.as_ref().and_then(|sig| sig.ret.as_ref()) {
            Some(ret) => self.ty(&self.ctx_of(id), ret),
            None => Ty::Unknown,
        }
    }

    /// What a reference names
    ///
    /// # Arguments
    ///
    /// * `file` - The reference's file
    /// * `one` - The reference
    pub fn reference(&self, file: usize, one: &Ref) -> Outcome {
        let index = self.index;
        let caller = index.item_of(file, one.from as usize);
        match one.kind {
            RefKind::Path | RefKind::Method | RefKind::Macro => self.call(file, caller, one),
            RefKind::Type => {
                // a primitive or a generic param names no item of the repo's
                let ctx = self.ctx_of(caller);
                if one.path.len() == 1
                    && (PRIMITIVES.contains(&one.path[0].as_str())
                        || ctx.bounds.iter().any(|(name, _)| *name == one.path[0]))
                {
                    return Outcome::External;
                }
                self.named_kinds(&ctx, &one.path, |fact| fact.kind_is_type())
            }
            RefKind::Struct => {
                let ctx = self.ctx_of(caller);
                self.named_kinds(&ctx, &one.path, |fact| {
                    fact.kind_is_type() || fact.kind == ItemKind::Variant
                })
            }
            RefKind::Value => {
                let ctx = self.ctx_of(caller);
                self.named_kinds(&ctx, &one.path, |fact| fact.kind != ItemKind::Mod)
            }
            RefKind::Trait => {
                let ctx = self.ctx_of(caller);
                self.named_kinds(&ctx, &one.path, |fact| fact.kind == ItemKind::Trait)
            }
            RefKind::Member => {
                // the trait's own member of the name, found through the trait
                let ctx = self.ctx_of(caller);
                let (trait_path, name) = one.path.split_at(one.path.len() - 1);
                let traits = match self.resolve(&ctx, trait_path) {
                    Resolved::Items(found) => found
                        .into_iter()
                        .filter(|id| index.raw(*id).kind == ItemKind::Trait)
                        .collect(),
                    _ => Vec::new(),
                };
                let found = self.members_of(&Ty::Bound(traits), &name[0]);
                if found.is_empty() {
                    Outcome::None
                } else {
                    Outcome::Items(found)
                }
            }
        }
    }

    /// The items a path names that are of the kinds asked for
    ///
    /// # Arguments
    ///
    /// * `ctx` - Where it is written
    /// * `path` - The path
    /// * `keep` - Which kinds count
    fn named_kinds(&self, ctx: &Ctx, path: &[String], keep: impl Fn(&Fact) -> bool) -> Outcome {
        match self.resolve(ctx, path) {
            Resolved::Items(found) => {
                let kept: Vec<ItemId> = found
                    .into_iter()
                    .filter(|id| keep(self.index.raw(*id)))
                    .collect();
                if kept.is_empty() {
                    Outcome::None
                } else {
                    Outcome::Items(kept)
                }
            }
            Resolved::External => Outcome::External,
            Resolved::Unknown => Outcome::None,
        }
    }

    /// A call's outcome: a method's by its receiver's type where it can be read, else by its
    /// name; a path's by its names, or a ctor if it names only types or variants
    ///
    /// # Arguments
    ///
    /// * `file` - The call's file
    /// * `caller` - The item it is in
    /// * `one` - The call
    fn call(&self, file: usize, caller: ItemId, one: &Ref) -> Outcome {
        let index = self.index;
        // a method call: typed by its receiver where it can be, else by its name
        if let Some(recv) = &one.recv {
            let name = &one.path[0];
            let ty = self.type_of(recv, caller, one.byte, 0);
            if ty != Ty::Unknown {
                let found: Vec<ItemId> = self
                    .members_of(&ty, name)
                    .into_iter()
                    .filter(|id| index.raw(*id).kind == ItemKind::Fn)
                    .collect();
                return pick(found, Outcome::External);
            }
            // an untyped receiver's call of a name std defines is read as std's
            if self.std_methods.contains(name.as_str()) {
                return Outcome::External;
            }
            return pick(self.methods_named(file, name), Outcome::External);
        }
        // a call on a local name is a closure's or a fn value's
        if one.path.len() == 1 && self.local(caller, &one.path[0], one.byte).is_some() {
            return Outcome::Local;
        }
        // a path call: its fns, or a ctor if it names only types or variants
        match self.resolve(&self.ctx_of(caller), &one.path) {
            Resolved::Items(found) => {
                let fns: Vec<ItemId> = found
                    .iter()
                    .copied()
                    .filter(|id| index.raw(*id).kind == ItemKind::Fn)
                    .collect();
                if fns.is_empty() {
                    return Outcome::Ctor(found);
                }
                pick(fns, Outcome::None)
            }
            Resolved::External => Outcome::External,
            Resolved::Unknown => Outcome::None,
        }
    }
}

impl Fact {
    /// Whether a value of this item's kind can be a method's receiver: a type or a trait
    pub fn kind_is_type(&self) -> bool {
        matches!(
            self.kind,
            ItemKind::Struct | ItemKind::Enum | ItemKind::Union | ItemKind::Trait | ItemKind::Type
        )
    }
}

/// What a `?` or an `unwrap` of an option or a result gives
///
/// # Arguments
///
/// * `ty` - The option's or result's type
fn unwrap(ty: Ty) -> Ty {
    match ty {
        Ty::Ext(name, mut args) if (name == "Option" || name == "Result") && !args.is_empty() => {
            args.swap_remove(0)
        }
        _ => Ty::Unknown,
    }
}

/// The outcome of the fns a call's narrowing left
///
/// # Arguments
///
/// * `found` - The fns left
/// * `empty` - The outcome when none is left
fn pick(found: Vec<ItemId>, empty: Outcome) -> Outcome {
    if found.is_empty() {
        empty
    } else {
        Outcome::Items(found)
    }
}
