//! Tree-sitter name matching: a call site's callee found among the repo's items by the names the
//! parse sees, its file's `use` lines and module paths, and, for a typed way, its receiver's type
//!
//! The ladder's ts ways:
//!
//! - **names**: a path call resolved by `use` lines and module paths, then by its written path's
//!   ending; a method call by its name alone
//! - **typed**: names, with a method call's receiver typed from the parse: `self`, params, fields,
//!   `let`s and what calls return
//!
//! Each has two modes: `unique` makes an edge only when one item is left, and `all` makes one to
//! every item left.

use std::collections::{HashMap, HashSet};

use x9_ties::paths;

use crate::facts::{ItemKind, RawSite, Recv, TypeExpr};
use crate::index::{Index, ItemId};

/// The names Rust's prelude and std's macros bring in, which are never the repo's
const PRELUDE: &[&str] = &[
    "Some", "None", "Ok", "Err", "Box", "Vec", "String", "Option", "Result", "drop", "Default",
    "From", "Into", "Iterator", "ToString", "Clone", "format_args", "panic", "assert",
];

/// The wrappers a method call sees through to their inner type
const DEREFS: &[&str] = &["Box", "Arc", "Rc", "Pin"];

/// How many edges a way makes where several items are left
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// An edge only when one item is left
    Unique,
    /// An edge to every item left
    All,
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

/// What a call site's callee is, as a way sees it
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    /// Edges to the repo's fns
    Edges(Vec<ItemId>),
    /// A tuple struct or a variant built, a uses edge rather than a call
    Ctor,
    /// Something outside the repo
    External,
    /// A closure or a fn held in a local
    Local,
    /// Nothing found
    None,
}

/// A value's type, as far as a way can tell
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ty {
    /// One of the repo's types or traits
    Item(ItemId),
    /// A generic, `dyn` or `impl` value, by its traits
    Bound(Vec<ItemId>),
    /// A type outside the repo, by its last name, with its arguments
    Ext(String, Vec<Ty>),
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
    /// The impl's type around it, as written, or the trait around a trait's own fn
    pub owner: Option<&'a TypeExpr>,
    /// The trait around a trait's own fn
    pub in_trait: Option<ItemId>,
    /// The generic params in scope, with their bounds
    pub bounds: Vec<&'a (String, Vec<Vec<String>>)>,
}

/// Resolves call sites by name, with the members of each type found once
pub struct Resolver<'a> {
    /// The repo's code
    pub index: &'a Index,
    /// Each type's or trait's members by name: methods, associated fns and variants
    members: HashMap<(ItemId, String), Vec<ItemId>>,
    /// The traits each type implements
    implements: HashMap<ItemId, Vec<ItemId>>,
    /// The members of trait impls on types outside the repo, by the type's last name and theirs
    ext_members: HashMap<(String, String), Vec<ItemId>>,
    /// The method names std defines, which a typed way reads an untyped receiver's call as
    std_methods: HashSet<String>,
    /// Each module's file and inline modules, by its path, crate name first
    modules: HashMap<Vec<String>, (usize, Vec<String>)>,
}

impl<'a> Resolver<'a> {
    /// Finds every type's members and traits
    ///
    /// # Arguments
    ///
    /// * `index` - The repo's code
    /// * `std_methods` - The method names std defines
    pub fn new(index: &'a Index, std_methods: HashSet<String>) -> Self {
        let mut resolver = Resolver {
            index,
            members: HashMap::new(),
            implements: HashMap::new(),
            ext_members: HashMap::new(),
            std_methods,
            modules: HashMap::new(),
        };
        // every module: each file's, then its inline ones
        for (at, file) in index.files.iter().enumerate() {
            resolver
                .modules
                .entry(file.module.clone())
                .or_insert((at, Vec::new()));
            for raw in file.facts.items.iter().filter(|raw| raw.kind == ItemKind::Mod) {
                let mut inline = raw.module.clone();
                inline.push(raw.name.clone());
                resolver
                    .modules
                    .entry(index.module_of(at, &inline))
                    .or_insert((at, inline));
            }
        }
        for id in 0..index.items.len() {
            let raw = index.raw(id);
            let ctx = resolver.ctx_of(id);
            // a trait's own fn or an enum's variant belongs to the item of its owner's name in
            // its own module
            if raw.owner.is_some() && raw.owner_written.is_none() || raw.kind == ItemKind::Variant
            {
                let owner = raw.owner.clone().unwrap_or_default();
                if let Resolved::Items(found) = resolver.resolve(&ctx, &[owner]) {
                    for owner in found.into_iter().filter(|o| index.raw(*o).kind.is_type()) {
                        resolver
                            .members
                            .entry((owner, raw.name.clone()))
                            .or_default()
                            .push(id);
                    }
                }
                continue;
            }
            // an impl's member belongs to its type, or to a name outside the repo
            let Some(written) = &raw.owner_written else {
                continue;
            };
            match resolver.ty(&ctx, written) {
                Ty::Item(owner) => {
                    resolver
                        .members
                        .entry((owner, raw.name.clone()))
                        .or_default()
                        .push(id);
                    // the trait it implements, once per type
                    if let Some(via) = &raw.via
                        && let Resolved::Items(traits) = resolver.resolve(&ctx, via)
                    {
                        let have = resolver.implements.entry(owner).or_default();
                        for found in traits {
                            if index.raw(found).kind == ItemKind::Trait && !have.contains(&found) {
                                have.push(found);
                            }
                        }
                    }
                }
                _ => {
                    if raw.via.is_some() {
                        let owner = raw.owner.clone().unwrap_or_default();
                        resolver
                            .ext_members
                            .entry((owner, raw.name.clone()))
                            .or_default()
                            .push(id);
                    }
                }
            }
        }
        resolver
    }

    /// Where an item is written, for resolving the names in its signature and body
    ///
    /// # Arguments
    ///
    /// * `id` - The item
    pub fn ctx_of(&self, id: ItemId) -> Ctx<'a> {
        let index = self.index;
        let item = &index.items[id];
        let raw = &index.files[item.file].facts.items[item.local];
        let mut bounds: Vec<&'a (String, Vec<Vec<String>>)> = raw.impl_bounds.iter().collect();
        if let Some(sig) = &raw.sig {
            bounds.extend(sig.bounds.iter());
        }
        // a trait's own fn knows its trait
        let in_trait = match (raw.in_trait, &raw.owner) {
            (true, Some(owner)) => index.by_name.get(owner).and_then(|found| {
                found.iter().copied().find(|candidate| {
                    let other = index.raw(*candidate);
                    other.kind == ItemKind::Trait
                        && index.items[*candidate].file == item.file
                        && other.module == raw.module
                })
            }),
            _ => None,
        };
        Ctx {
            file: item.file,
            module: &raw.module,
            owner: raw.owner_written.as_ref(),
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
                let mut full = vec![module[0].clone()];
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
                    Some("crate" | "self" | "super") => self.absolute(&used_ctx, &found.path, depth + 1)?,
                    Some(head) if self.index.crates.contains(head) => found.path.clone(),
                    // a module of the use's own module, as 2018's paths allow
                    Some(_) => {
                        let mut local = self.index.module_of(ctx.file, &found.module);
                        local.extend(found.path.iter().cloned());
                        if self.any_under(&local) {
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

    /// A path written in a fn's body made absolute, crate name first, by `crate`, `self`,
    /// `super` or the file's `use` lines, if they place it
    ///
    /// # Arguments
    ///
    /// * `caller` - The fn
    /// * `path` - The path
    pub fn absolute_in(&self, caller: ItemId, path: &[String]) -> Option<Vec<String>> {
        let full = self.absolute(&self.ctx_of(caller), path, 0)?;
        full.first()
            .is_some_and(|head| self.index.crates.contains(head))
            .then_some(full)
    }

    /// An absolute path with a `use` line of a module along it followed, as a re-export is:
    /// `a::shared::X` where `a`'s root says `pub use b::shared` reads `b::shared::X`
    ///
    /// # Arguments
    ///
    /// * `full` - The path, crate name first
    /// * `depth` - How many `use` lines were followed to get here
    fn follow_uses(&self, full: &[String], depth: u32) -> Option<Vec<String>> {
        if depth > 4 {
            return None;
        }
        // the longest module on the path whose next name is one of its `use` lines
        for at in (1..full.len()).rev() {
            let Some((file, inline)) = self.modules.get(&full[..at]) else {
                continue;
            };
            let uses = &self.index.files[*file].facts.uses;
            let Some(found) = uses
                .iter()
                .find(|used| !used.glob && used.alias == full[at] && used.module == *inline)
            else {
                continue;
            };
            let ctx = Ctx {
                file: *file,
                module: inline,
                owner: None,
                in_trait: None,
                bounds: Vec::new(),
            };
            let Some(mut followed) = self.absolute(&ctx, &found.path, 1) else {
                continue;
            };
            followed.extend(full[at + 1..].iter().cloned());
            if !self.named(&followed, true).is_empty() {
                return Some(followed);
            }
            return self.follow_uses(&followed, depth + 1).or(Some(followed));
        }
        None
    }

    /// Whether any item's crate path starts with a path
    ///
    /// # Arguments
    ///
    /// * `prefix` - The path
    fn any_under(&self, prefix: &[String]) -> bool {
        let Some(last) = prefix.last() else {
            return false;
        };
        self.index.by_name.get(last).is_some_and(|found| {
            found
                .iter()
                .any(|id| self.index.items[*id].crate_path.starts_with(prefix))
        })
    }

    /// The items whose crate path is a path exactly, or ends with it
    ///
    /// # Arguments
    ///
    /// * `path` - The path
    /// * `exact` - Whether only an exact crate path counts
    fn named(&self, path: &[String], exact: bool) -> Vec<ItemId> {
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
                if exact {
                    full.as_slice() == path
                } else {
                    paths::matches(path, full)
                }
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
                (owner, _) => match self.members_of(&owner, &path[1]) {
                    found if found.is_empty() => Resolved::External,
                    found => Resolved::Items(found),
                },
            };
        }
        // a path `crate`, `self`, `super` or a `use` line places
        if let Some(full) = self.absolute(ctx, path, 0) {
            if !full.first().is_some_and(|head| self.index.crates.contains(head)) {
                return Resolved::External;
            }
            let exact = self.named(&full, true);
            if !exact.is_empty() {
                return Resolved::Items(exact);
            }
            // a re-export, or a type's member
            let loose = self.named(&full, false);
            if !loose.is_empty() {
                return Resolved::Items(loose);
            }
            // a module's `use` line on the way, followed
            if let Some(followed) = self.follow_uses(&full, 0) {
                let exact = self.named(&followed, true);
                if !exact.is_empty() {
                    return Resolved::Items(exact);
                }
                let found = self.member_path(ctx, &followed);
                if found != Resolved::Unknown {
                    return found;
                }
            }
            return self.member_path(ctx, &full);
        }
        // the item of that path in the same module
        let mut here = self.index.module_of(ctx.file, ctx.module);
        here.extend(path.iter().cloned());
        let exact = self.named(&here, true);
        if !exact.is_empty() {
            return Resolved::Items(exact);
        }
        // a glob's module
        let uses = &self.index.files[ctx.file].facts.uses;
        for glob in uses.iter().filter(|used| used.glob) {
            let glob_ctx = Ctx {
                module: &glob.module,
                ..ctx.clone()
            };
            let base = match self.absolute(&glob_ctx, &glob.path, 1) {
                Some(base) => base,
                None => {
                    let mut local = self.index.module_of(ctx.file, &glob.module);
                    local.extend(glob.path.iter().cloned());
                    local
                }
            };
            let mut full = base;
            full.extend(path.iter().cloned());
            let found = self.named(&full, false);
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
        // failing all else, every item whose path ends with it
        let found = self.named(path, false);
        if found.is_empty() {
            return Resolved::External;
        }
        // the caller's own crate first
        let krate = &self.index.files[ctx.file].module[0];
        let own: Vec<ItemId> = found
            .iter()
            .copied()
            .filter(|id| &self.index.items[*id].crate_path[0] == krate)
            .collect();
        Resolved::Items(if own.is_empty() { found } else { own })
    }

    /// Resolves an absolute path no item has, as a type's member: `a::T::m`
    ///
    /// # Arguments
    ///
    /// * `ctx` - Where it is written
    /// * `full` - The path, crate name first
    fn member_path(&self, ctx: &Ctx, full: &[String]) -> Resolved {
        if full.len() < 2 {
            return Resolved::Unknown;
        }
        let (owner, name) = full.split_at(full.len() - 1);
        let types = self.named(owner, false);
        let mut found = Vec::new();
        for ty in types.into_iter().filter(|id| self.index.raw(*id).kind.is_type()) {
            found.extend(self.members_of(&Ty::Item(ty), &name[0]));
        }
        let _ = ctx;
        if found.is_empty() {
            Resolved::Unknown
        } else {
            Resolved::Items(found)
        }
    }

    /// Whether a name is a module or a type somewhere in the repo
    ///
    /// # Arguments
    ///
    /// * `name` - The name
    fn any_module(&self, name: &str) -> bool {
        if self.index.crates.contains(name) {
            return true;
        }
        // a file's module or an inline one, or a type, of that name
        self.index.by_name.get(name).is_some_and(|found| {
            found.iter().any(|id| {
                let kind = self.index.raw(*id).kind;
                kind == ItemKind::Mod || kind.is_type()
            })
        }) || self
            .index
            .files
            .iter()
            .any(|file| file.module.last().is_some_and(|last| last == name))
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
                match self.resolve(ctx, path) {
                    Resolved::Items(found) => {
                        let types: Vec<ItemId> = found
                            .into_iter()
                            .filter(|id| self.index.raw(*id).kind.is_type())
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
            Ty::Unknown => Vec::new(),
        }
    }

    /// Every fn a method call of a name could be: those that take `self`
    ///
    /// # Arguments
    ///
    /// * `name` - The method's name
    pub fn methods_named(&self, name: &str) -> Vec<ItemId> {
        self.index
            .by_name
            .get(name)
            .map(|found| {
                found
                    .iter()
                    .copied()
                    .filter(|id| {
                        let raw = self.index.raw(*id);
                        raw.kind == ItemKind::Fn && raw.sig.as_ref().is_some_and(|sig| sig.has_self)
                    })
                    .collect()
            })
            .unwrap_or_default()
    }

    /// A call site's outcome, as a ts way sees it
    ///
    /// # Arguments
    ///
    /// * `file` - The site's file
    /// * `site` - The site
    /// * `typed` - Whether a method call's receiver is typed
    /// * `mode` - How many edges an ambiguous site makes
    pub fn site(&self, file: usize, site: &RawSite, typed: bool, mode: Mode) -> Outcome {
        site_with(self, file, site, typed, mode)
    }
}

/// What a typed way asks of the code: the parse's names, or rustdoc's where it has them
pub trait Oracle {
    /// The repo's code
    fn index(&self) -> &Index;

    /// A path written in a fn's body, resolved
    ///
    /// # Arguments
    ///
    /// * `caller` - The fn
    /// * `path` - The path
    fn resolve_in(&self, caller: ItemId, path: &[String]) -> Resolved;

    /// A type written in a fn's body
    ///
    /// # Arguments
    ///
    /// * `caller` - The fn
    /// * `expr` - The type
    fn written_ty(&self, caller: ItemId, expr: &TypeExpr) -> Ty;

    /// The type `self` is in a fn
    ///
    /// # Arguments
    ///
    /// * `caller` - The fn
    fn self_ty(&self, caller: ItemId) -> Ty;

    /// A fn's param's type
    ///
    /// # Arguments
    ///
    /// * `caller` - The fn
    /// * `name` - The param's name
    fn param_ty(&self, caller: ItemId, name: &str) -> Option<Ty>;

    /// A struct's field's type; a field of the struct's generic type takes the bounds the
    /// caller's impl gives that name
    ///
    /// # Arguments
    ///
    /// * `owner` - The struct
    /// * `name` - The field's name
    /// * `caller` - The fn reading the field
    fn field_ty(&self, owner: ItemId, name: &str, caller: ItemId) -> Ty;

    /// A fn's return type
    ///
    /// # Arguments
    ///
    /// * `id` - The fn
    fn ret_ty(&self, id: ItemId) -> Ty;

    /// The members of a type named a name: its own, then its traits' declarations
    ///
    /// # Arguments
    ///
    /// * `ty` - The type
    /// * `name` - The member's name
    fn members(&self, ty: &Ty, name: &str) -> Vec<ItemId>;

    /// Whether std defines a method of a name
    ///
    /// # Arguments
    ///
    /// * `name` - The name
    fn std_method(&self, name: &str) -> bool;

    /// Every fn a method call of a name could be
    ///
    /// # Arguments
    ///
    /// * `name` - The method's name
    fn methods_by_name(&self, name: &str) -> Vec<ItemId>;
}

impl Oracle for Resolver<'_> {
    /// The repo's code
    fn index(&self) -> &Index {
        self.index
    }

    /// A path written in a fn's body, resolved by the parse's names
    fn resolve_in(&self, caller: ItemId, path: &[String]) -> Resolved {
        self.resolve(&self.ctx_of(caller), path)
    }

    /// A type written in a fn's body, resolved by the parse's names
    fn written_ty(&self, caller: ItemId, expr: &TypeExpr) -> Ty {
        self.ty(&self.ctx_of(caller), expr)
    }

    /// The impl's type around a fn, or its trait
    fn self_ty(&self, caller: ItemId) -> Ty {
        let ctx = self.ctx_of(caller);
        match (ctx.owner, ctx.in_trait) {
            (Some(owner), _) => self.ty(&ctx, owner),
            (None, Some(found)) => Ty::Bound(vec![found]),
            (None, None) => Ty::Unknown,
        }
    }

    /// A param's written type
    fn param_ty(&self, caller: ItemId, name: &str) -> Option<Ty> {
        let raw = self.index.raw(caller);
        let (_, ty) = raw
            .sig
            .as_ref()?
            .params
            .iter()
            .find(|(param, _)| param == name)?;
        Some(self.ty(&self.ctx_of(caller), ty))
    }

    /// A field's written type
    fn field_ty(&self, owner: ItemId, name: &str, caller: ItemId) -> Ty {
        let raw = self.index.raw(owner);
        let Some((_, ty)) = raw.fields.iter().find(|(field, _)| field == name) else {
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
    fn ret_ty(&self, id: ItemId) -> Ty {
        let raw = self.index.raw(id);
        match raw.sig.as_ref().and_then(|sig| sig.ret.as_ref()) {
            Some(ret) => self.ty(&self.ctx_of(id), ret),
            None => Ty::Unknown,
        }
    }

    /// A type's members, as the parse finds them
    fn members(&self, ty: &Ty, name: &str) -> Vec<ItemId> {
        self.members_of(ty, name)
    }

    /// Whether std defines a method of a name
    fn std_method(&self, name: &str) -> bool {
        self.std_methods.contains(name)
    }

    /// Every fn that takes `self` of a name
    fn methods_by_name(&self, name: &str) -> Vec<ItemId> {
        self.methods_named(name)
    }
}

/// A receiver's type, as far as an oracle tells
///
/// # Arguments
///
/// * `oracle` - What the code says
/// * `recv` - The receiver
/// * `caller` - The fn it is in
/// * `byte` - Where the call is, so only the `let`s before it count
/// * `depth` - How deep the reading has gone
pub fn type_of(oracle: &dyn Oracle, recv: &Recv, caller: ItemId, byte: usize, depth: u32) -> Ty {
    if depth > 6 {
        return Ty::Unknown;
    }
    let index = oracle.index();
    match recv {
        Recv::SelfValue => oracle.self_ty(caller),
        Recv::Var(name) => {
            // the last `let` of the name before the call, else a param
            let item = &index.items[caller];
            let facts = &index.files[item.file].facts;
            let found = facts
                .lets
                .iter()
                .filter(|bound| bound.caller == item.local && &bound.name == name && bound.byte < byte)
                .max_by_key(|bound| bound.byte);
            if let Some(bound) = found {
                if let Some(ty) = &bound.ty {
                    return oracle.written_ty(caller, ty);
                }
                if let Some(value) = &bound.value {
                    return type_of(oracle, value, caller, bound.byte, depth + 1);
                }
                return Ty::Unknown;
            }
            oracle.param_ty(caller, name).unwrap_or(Ty::Unknown)
        }
        Recv::Field(inner, field) => match type_of(oracle, inner, caller, byte, depth + 1) {
            Ty::Item(owner) => oracle.field_ty(owner, field, caller),
            _ => Ty::Unknown,
        },
        Recv::PathCall(path) => match oracle.resolve_in(caller, path) {
            Resolved::Items(found) => match found.as_slice() {
                [one] if index.raw(*one).kind == ItemKind::Fn => oracle.ret_ty(*one),
                [one] if index.raw(*one).kind.is_type() => Ty::Item(*one),
                _ => Ty::Unknown,
            },
            _ => Ty::Unknown,
        },
        Recv::Struct(path) => match oracle.resolve_in(caller, path) {
            Resolved::Items(found) => match found.as_slice() {
                [one] if index.raw(*one).kind.is_type() => Ty::Item(*one),
                _ => Ty::Unknown,
            },
            _ => Ty::Unknown,
        },
        Recv::Try(inner) => unwrap(type_of(oracle, inner, caller, byte, depth + 1)),
        Recv::MethodCall(inner, name) => {
            let ty = type_of(oracle, inner, caller, byte, depth + 1);
            match name.as_str() {
                // what unwrapping an option or a result gives
                "unwrap" | "expect" | "unwrap_or_default" | "unwrap_or" | "unwrap_or_else" => {
                    unwrap(ty)
                }
                // what a clone or a borrow of a value is
                "clone" | "to_owned" | "as_ref" | "as_mut" | "borrow" | "borrow_mut" => ty,
                _ => match oracle.members(&ty, name).as_slice() {
                    [one] => oracle.ret_ty(*one),
                    _ => Ty::Unknown,
                },
            }
        }
        Recv::Unknown => Ty::Unknown,
    }
}

/// A call site's outcome, as a way sees it through its oracle
///
/// # Arguments
///
/// * `oracle` - What the code says
/// * `file` - The site's file
/// * `site` - The site
/// * `typed` - Whether a method call's receiver is typed
/// * `mode` - How many edges an ambiguous site makes
pub fn site_with(oracle: &dyn Oracle, file: usize, site: &RawSite, typed: bool, mode: Mode) -> Outcome {
    let index = oracle.index();
    let caller = index.item_of(file, site.caller);
    // a method call: typed by its receiver where the way can, else by its name
    if let Some(recv) = &site.recv {
        let name = &site.path[0];
        if typed {
            let ty = type_of(oracle, recv, caller, site.byte, 0);
            if ty != Ty::Unknown {
                let found: Vec<ItemId> = oracle
                    .members(&ty, name)
                    .into_iter()
                    .filter(|id| index.raw(*id).kind == ItemKind::Fn)
                    .collect();
                return pick(found, mode, Outcome::External);
            }
            // an untyped receiver's call of a name std defines is read as std's
            if oracle.std_method(name) {
                return Outcome::External;
            }
        }
        return pick(oracle.methods_by_name(name), mode, Outcome::External);
    }
    // a call on a local name is a closure's or a fn value's
    if site.path.len() == 1 {
        let name = &site.path[0];
        let item = &index.items[caller];
        let facts = &index.files[item.file].facts;
        let local = facts
            .lets
            .iter()
            .any(|bound| bound.caller == item.local && &bound.name == name && bound.byte < site.byte)
            || index
                .raw(caller)
                .sig
                .as_ref()
                .is_some_and(|sig| sig.params.iter().any(|(param, _)| param == name));
        if local {
            return Outcome::Local;
        }
    }
    // a path call: its fns, or a ctor if it names only types or variants
    match oracle.resolve_in(caller, &site.path) {
        Resolved::Items(found) => {
            let fns: Vec<ItemId> = found
                .iter()
                .copied()
                .filter(|id| index.raw(*id).kind == ItemKind::Fn)
                .collect();
            if fns.is_empty() {
                return Outcome::Ctor;
            }
            pick(fns, mode, Outcome::None)
        }
        Resolved::External => Outcome::External,
        Resolved::Unknown => Outcome::None,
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

/// The edges a mode makes from the items left
///
/// # Arguments
///
/// * `found` - The fns left
/// * `mode` - How many edges an ambiguous site makes
/// * `empty` - The outcome when none is left
fn pick(found: Vec<ItemId>, mode: Mode, empty: Outcome) -> Outcome {
    match (found.len(), mode) {
        (0, _) => empty,
        (1, _) | (_, Mode::All) => Outcome::Edges(found),
        (_, Mode::Unique) => Outcome::None,
    }
}
