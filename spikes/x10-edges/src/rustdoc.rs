//! rustdoc's JSON, read for the names it resolves: each module's items and `use` targets, each
//! type's impls, and the types of fn params, returns and struct fields, as resolved paths
//!
//! rustdoc never reads a fn's body, so the call sites are still the parse's, and the receiver
//! typing is the typed way's. Only the answers change: where rustdoc documents the fn a site is
//! in, its names resolve as rustc resolved them. It never sees `cfg(test)` code or `tests/`,
//! nor a fn-local `use`, so there the typed way's own answer stands.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::facts::{ItemKind, RawSite, TypeExpr};
use crate::index::{Index, ItemId};
use crate::resolve::{Mode, Oracle, Outcome, Resolved, Resolver, Ty, site_with};

/// The wrappers a method call sees through to their inner type
const DEREFS: &[&str] = &["Box", "Arc", "Rc", "Pin"];

/// An item of one crate's JSON: the crate's index and the item's id
pub type Gid = (usize, u64);

/// One crate's JSON
struct Crate {
    /// Its workspace's root from the repo's root, which its spans are relative to
    prefix: String,
    /// Its items by id
    items: HashMap<u64, Value>,
    /// Each id it refers to, with the crate that defines it and its path there
    paths: HashMap<u64, (u64, Vec<String>)>,
    /// Its external crates' names by id
    external: HashMap<u64, String>,
    /// Its own items by their paths
    local_paths: HashMap<Vec<String>, u64>,
    /// Each item's parent: a module, an impl, a trait or an enum; an impl itself has none,
    /// since rustdoc lists impls with their types rather than in their modules
    parent: HashMap<u64, u64>,
    /// Each module's file, from the repo's root, and its first and last 1-based lines
    modules: Vec<(String, u64, u64, u64)>,
    /// Its root module
    root: u64,
}

/// rustdoc's JSON for a repo's crates
#[derive(Default)]
pub struct Rustdoc {
    /// Each crate read
    crates: Vec<Crate>,
    /// The crates by name
    by_name: HashMap<String, usize>,
    /// rustdoc's items tied to the index's
    to_mine: HashMap<Gid, ItemId>,
    /// The index's items tied to rustdoc's
    from_mine: HashMap<ItemId, Gid>,
    /// The files rustdoc documents, from the repo's root
    files: HashSet<String>,
}

/// The kind of a rustdoc item, the key of its `inner`
///
/// # Arguments
///
/// * `item` - The item
fn kind(item: &Value) -> &str {
    item["inner"]
        .as_object()
        .and_then(|inner| inner.keys().next())
        .map(String::as_str)
        .unwrap_or_default()
}

/// The ids in a JSON array
///
/// # Arguments
///
/// * `value` - The array
fn ids(value: &Value) -> Vec<u64> {
    value
        .as_array()
        .map(|found| found.iter().filter_map(Value::as_u64).collect())
        .unwrap_or_default()
}

/// A path with its `.` and `..` folded away
///
/// # Arguments
///
/// * `path` - The path
fn fold(path: &Path) -> String {
    let mut parts: Vec<String> = Vec::new();
    for part in path.components() {
        match part {
            std::path::Component::CurDir => {}
            std::path::Component::ParentDir => {
                if parts.last().is_some_and(|last| last != "..") {
                    parts.pop();
                } else {
                    parts.push("..".to_string());
                }
            }
            other => parts.push(other.as_os_str().to_string_lossy().into_owned()),
        }
    }
    parts.join("/")
}

impl Rustdoc {
    /// Reads a directory of rustdoc's JSON
    ///
    /// # Arguments
    ///
    /// * `dir` - The directory
    /// * `prefix` - Its workspace's root from the repo's root
    /// * `root` - The repo's root, which an absolute span is made relative to
    pub fn load(&mut self, dir: &Path, prefix: &str, root: &Path) -> anyhow::Result<()> {
        let mut entries: Vec<PathBuf> = std::fs::read_dir(dir)?
            .filter_map(|entry| entry.ok().map(|entry| entry.path()))
            .filter(|path| path.extension().is_some_and(|ext| ext == "json"))
            .collect();
        entries.sort();
        let root = root.to_string_lossy().into_owned();
        for path in entries {
            let mut json: Value = serde_json::from_slice(&std::fs::read(&path)?)?;
            let name = path
                .file_stem()
                .map(|stem| stem.to_string_lossy().into_owned())
                .unwrap_or_default();
            // its items, and each one's parent
            let mut items = HashMap::new();
            let mut parent = HashMap::new();
            if let Value::Object(index) = json["index"].take() {
                for (id, item) in index {
                    let Ok(id) = id.parse::<u64>() else {
                        continue;
                    };
                    let inner = &item["inner"];
                    let children = match kind(&item) {
                        "module" => ids(&inner["module"]["items"]),
                        "impl" => ids(&inner["impl"]["items"]),
                        "trait" => ids(&inner["trait"]["items"]),
                        "enum" => ids(&inner["enum"]["variants"]),
                        _ => Vec::new(),
                    };
                    for child in children {
                        parent.insert(child, id);
                    }
                    items.insert(id, item);
                }
            }
            // the paths it refers to, its own by path too
            let mut paths = HashMap::new();
            let mut local_paths = HashMap::new();
            if let Value::Object(found) = json["paths"].take() {
                for (id, summary) in found {
                    let Ok(id) = id.parse::<u64>() else {
                        continue;
                    };
                    let krate = summary["crate_id"].as_u64().unwrap_or_default();
                    let path: Vec<String> = summary["path"]
                        .as_array()
                        .map(|parts| {
                            parts
                                .iter()
                                .filter_map(|part| part.as_str().map(str::to_string))
                                .collect()
                        })
                        .unwrap_or_default();
                    if krate == 0 {
                        local_paths.insert(path.clone(), id);
                    }
                    paths.insert(id, (krate, path));
                }
            }
            let external = json["external_crates"]
                .as_object()
                .map(|found| {
                    found
                        .iter()
                        .filter_map(|(id, krate)| {
                            Some((id.parse::<u64>().ok()?, krate["name"].as_str()?.to_string()))
                        })
                        .collect()
                })
                .unwrap_or_default();
            // the files it documents, and where each module is
            let mut modules = Vec::new();
            for (id, item) in &items {
                if let Some(file) = item["span"]["filename"].as_str() {
                    let file = file.strip_prefix(&format!("{root}/")).unwrap_or(file);
                    let joined = if Path::new(file).is_absolute() {
                        PathBuf::from(file)
                    } else {
                        PathBuf::from(prefix).join(file)
                    };
                    let path = fold(&joined);
                    if kind(item) == "module" {
                        let begin = item["span"]["begin"][0].as_u64().unwrap_or_default();
                        let end = item["span"]["end"][0].as_u64().unwrap_or(u64::MAX);
                        modules.push((path.clone(), begin, end, *id));
                    }
                    self.files.insert(path);
                }
            }
            self.by_name.insert(name.clone(), self.crates.len());
            self.crates.push(Crate {
                prefix: prefix.to_string(),
                root: json["root"].as_u64().unwrap_or_default(),
                items,
                paths,
                external,
                local_paths,
                parent,
                modules,
            });
        }
        Ok(())
    }

    /// Ties rustdoc's named items to the index's by file, line and name, and says whether any
    /// crates were read
    ///
    /// # Arguments
    ///
    /// * `index` - The repo's code
    pub fn link(&mut self, index: &Index) -> bool {
        let mut to_mine = HashMap::new();
        for (at, krate) in self.crates.iter().enumerate() {
            for (id, item) in &krate.items {
                let (Some(name), Some(file), Some(line)) = (
                    item["name"].as_str(),
                    item["span"]["filename"].as_str(),
                    item["span"]["begin"][0].as_u64(),
                ) else {
                    continue;
                };
                let path = if Path::new(file).is_absolute() {
                    file.to_string()
                } else {
                    fold(&PathBuf::from(&krate.prefix).join(file))
                };
                let Some(file) = index.by_path.get(&path) else {
                    continue;
                };
                // the innermost item of that name whose lines hold the span's start
                let line = (line as u32).saturating_sub(1);
                let facts = &index.files[*file].facts;
                let found = facts
                    .items
                    .iter()
                    .enumerate()
                    .filter(|(_, raw)| raw.name == name && raw.lines.0 <= line && line <= raw.lines.1)
                    .min_by_key(|(_, raw)| raw.lines.1 - raw.lines.0);
                if let Some((local, _)) = found {
                    to_mine.insert((at, *id), index.item_of(*file, local));
                }
            }
        }
        self.from_mine = to_mine.iter().map(|(gid, mine)| (*mine, *gid)).collect();
        self.to_mine = to_mine;
        !self.crates.is_empty()
    }

    /// What was read, in a line
    pub fn summary(&self) -> String {
        format!(
            "{} crates, {} items tied to the index's, {} files",
            self.crates.len(),
            self.to_mine.len(),
            self.files.len()
        )
    }

    /// Whether rustdoc documents a fn of the index
    ///
    /// # Arguments
    ///
    /// * `id` - The fn
    pub fn covers(&self, id: ItemId) -> bool {
        self.from_mine.contains_key(&id)
    }

    /// An item
    ///
    /// # Arguments
    ///
    /// * `gid` - The item
    fn item(&self, gid: Gid) -> Option<&Value> {
        self.crates[gid.0].items.get(&gid.1)
    }

    /// An id as the crate that defines it knows it, if rustdoc read that crate
    ///
    /// # Arguments
    ///
    /// * `at` - The crate the id is written in
    /// * `id` - The id
    fn local(&self, at: usize, id: u64) -> Option<Gid> {
        let krate = &self.crates[at];
        if krate.items.contains_key(&id) {
            return Some((at, id));
        }
        // another crate's item, by its path there
        let (crate_id, path) = krate.paths.get(&id)?;
        let name = krate.external.get(crate_id)?;
        let other = *self.by_name.get(name)?;
        let found = self.crates[other].local_paths.get(path)?;
        Some((other, *found))
    }

    /// The module an item is in: up its parents, or, from an impl's member, the innermost
    /// module whose span holds its own
    ///
    /// # Arguments
    ///
    /// * `gid` - The item
    fn module_of(&self, gid: Gid) -> Option<Gid> {
        let mut at = gid;
        while let Some(parent) = self.crates[at.0].parent.get(&at.1) {
            at = (at.0, *parent);
            if self.item(at).is_some_and(|item| kind(item) == "module") {
                return Some(at);
            }
        }
        // an impl has no parent, so the item's span says where it is
        let item = self.item(gid)?;
        let krate = &self.crates[gid.0];
        let file = item["span"]["filename"].as_str()?;
        let path = if Path::new(file).is_absolute() {
            file.to_string()
        } else {
            fold(&PathBuf::from(&krate.prefix).join(file))
        };
        let line = item["span"]["begin"][0].as_u64()?;
        krate
            .modules
            .iter()
            .filter(|(module_file, begin, end, id)| {
                *module_file == path && *begin <= line && line <= *end && *id != gid.1
            })
            .min_by_key(|(_, begin, end, _)| end - begin)
            .map(|(_, _, _, id)| (gid.0, *id))
    }

    /// An item's members of a name: a module's items and `use` targets, a type's variants and
    /// impls' items, a trait's items
    ///
    /// # Arguments
    ///
    /// * `gid` - The item
    /// * `name` - The member's name
    /// * `depth` - How many globs and aliases were followed
    fn member_named(&self, gid: Gid, name: &str, depth: u32) -> Vec<Gid> {
        let Some(item) = self.item(gid) else {
            return Vec::new();
        };
        if depth > 4 {
            return Vec::new();
        }
        let at = gid.0;
        let inner = &item["inner"];
        let mut found = Vec::new();
        match kind(item) {
            "module" => {
                for child in ids(&inner["module"]["items"]) {
                    let Some(member) = self.item((at, child)) else {
                        continue;
                    };
                    if kind(member) == "use" {
                        let used = &member["inner"]["use"];
                        let target = used["id"].as_u64().and_then(|id| self.local(at, id));
                        if used["is_glob"].as_bool() == Some(true) {
                            // a glob brings in its module's members
                            if let Some(target) = target {
                                found.extend(self.member_named(target, name, depth + 1));
                            }
                        } else if used["name"].as_str() == Some(name)
                            && let Some(target) = target
                        {
                            found.push(target);
                        }
                    } else if member["name"].as_str() == Some(name) {
                        found.push((at, child));
                    }
                }
            }
            "struct" | "enum" | "union" => {
                let owner = &inner[kind(item)];
                // an enum's variants
                for variant in ids(&owner["variants"]) {
                    if self.item((at, variant)).is_some_and(|v| v["name"].as_str() == Some(name)) {
                        found.push((at, variant));
                    }
                }
                // its impls' items, or the trait's own fn an impl doesn't override
                for impl_id in ids(&owner["impls"]) {
                    let Some(block) = self.item((at, impl_id)) else {
                        continue;
                    };
                    let block = &block["inner"]["impl"];
                    if block["is_synthetic"].as_bool() == Some(true) || !block["blanket_impl"].is_null() {
                        continue;
                    }
                    let mut overrides = false;
                    for member in ids(&block["items"]) {
                        if self.item((at, member)).is_some_and(|m| m["name"].as_str() == Some(name)) {
                            found.push((at, member));
                            overrides = true;
                        }
                    }
                    // rustdoc lists every fn the trait gives a body, overridden or not
                    let provided = !overrides
                        && block["provided_trait_methods"]
                        .as_array()
                        .is_some_and(|names| names.iter().any(|n| n.as_str() == Some(name)));
                    if provided
                        && let Some(id) = block["trait"]["id"].as_u64()
                        && let Some(trait_gid) = self.local(at, id)
                    {
                        found.extend(self.member_named(trait_gid, name, depth + 1));
                    }
                }
            }
            "trait" => {
                for member in ids(&inner["trait"]["items"]) {
                    if self.item((at, member)).is_some_and(|m| m["name"].as_str() == Some(name)) {
                        found.push((at, member));
                    }
                }
            }
            "type_alias" => {
                if let Some(id) = inner["type_alias"]["type"]["resolved_path"]["id"].as_u64()
                    && let Some(target) = self.local(at, id)
                {
                    found.extend(self.member_named(target, name, depth + 1));
                }
            }
            _ => {}
        }
        found
    }

    /// Resolves a path written in a module, as rustc would: `crate`, `self`, `super`, the
    /// module's own items and `use` targets, and the repo's crates by name
    ///
    /// # Arguments
    ///
    /// * `module` - The module
    /// * `path` - The path
    fn resolve_path(&self, module: Gid, path: &[String]) -> Option<Vec<Gid>> {
        let (first, rest) = path.split_first()?;
        let at = module.0;
        // where the path starts
        let mut current: Vec<Gid> = match first.as_str() {
            "crate" => vec![(at, self.crates[at].root)],
            "self" => vec![module],
            "super" => vec![self.module_of(module)?],
            _ => {
                let here = self.member_named(module, first, 0);
                if !here.is_empty() {
                    here
                } else if let Some(other) = self.by_name.get(first) {
                    vec![(*other, self.crates[*other].root)]
                } else {
                    return None;
                }
            }
        };
        // each further segment, as a member of the last
        for segment in rest {
            if segment == "super" {
                current = current.iter().filter_map(|gid| self.module_of(*gid)).collect();
                continue;
            }
            current = current
                .iter()
                .flat_map(|gid| self.member_named(*gid, segment, 0))
                .collect();
            if current.is_empty() {
                return Some(Vec::new());
            }
        }
        Some(current)
    }

    /// A rustdoc type as a way's type
    ///
    /// # Arguments
    ///
    /// * `at` - The crate it is written in
    /// * `ty` - The type
    /// * `within` - The fn or field whose signature it is in, for its generics and `Self`
    /// * `ts` - The ts resolver, for the index's kinds
    fn ty_of(&self, at: usize, ty: &Value, within: Gid, ts: &Resolver) -> Ty {
        if let Some(path) = ty.get("resolved_path") {
            let args: Vec<Ty> = path["args"]["angle_bracketed"]["args"]
                .as_array()
                .map(|found| {
                    found
                        .iter()
                        .filter_map(|arg| arg.get("type"))
                        .map(|arg| self.ty_of(at, arg, within, ts))
                        .collect()
                })
                .unwrap_or_default();
            let name = path["path"]
                .as_str()
                .and_then(|written| written.rsplit("::").next())
                .unwrap_or_default()
                .to_string();
            // the repo's own type or trait
            if let Some(gid) = path["id"].as_u64().and_then(|id| self.local(at, id))
                && let Some(mine) = self.to_mine.get(&gid)
            {
                let raw = ts.index.raw(*mine);
                if raw.kind == ItemKind::Trait {
                    return Ty::Bound(vec![*mine]);
                }
                if raw.kind.is_type() {
                    return Ty::Item(*mine);
                }
            }
            // a wrapper a method call sees through
            if DEREFS.contains(&name.as_str()) && args.len() == 1 {
                return args.into_iter().next().unwrap_or(Ty::Unknown);
            }
            return Ty::Ext(name, args);
        }
        if let Some(inner) = ty.get("borrowed_ref").or_else(|| ty.get("raw_pointer")) {
            return self.ty_of(at, &inner["type"], within, ts);
        }
        if let Some(generic) = ty.get("generic").and_then(Value::as_str) {
            return self.generic(within, generic, ts);
        }
        if let Some(dyn_trait) = ty.get("dyn_trait") {
            let traits: Vec<ItemId> = dyn_trait["traits"]
                .as_array()
                .map(|found| {
                    found
                        .iter()
                        .filter_map(|bound| bound["trait"]["id"].as_u64())
                        .filter_map(|id| self.local(at, id))
                        .filter_map(|gid| self.to_mine.get(&gid).copied())
                        .collect()
                })
                .unwrap_or_default();
            return if traits.is_empty() { Ty::Unknown } else { Ty::Bound(traits) };
        }
        if let Some(bounds) = ty.get("impl_trait") {
            return self.bounds_ty(at, bounds);
        }
        if let Some(primitive) = ty.get("primitive").and_then(Value::as_str) {
            return Ty::Ext(primitive.to_string(), Vec::new());
        }
        if ty.get("slice").is_some() || ty.get("array").is_some() {
            return Ty::Ext("slice".to_string(), Vec::new());
        }
        Ty::Unknown
    }

    /// The traits a list of bounds names, as a type
    ///
    /// # Arguments
    ///
    /// * `at` - The crate they are written in
    /// * `bounds` - The bounds
    fn bounds_ty(&self, at: usize, bounds: &Value) -> Ty {
        let traits: Vec<ItemId> = bounds
            .as_array()
            .map(|found| {
                found
                    .iter()
                    .filter_map(|bound| bound["trait_bound"]["trait"]["id"].as_u64())
                    .filter_map(|id| self.local(at, id))
                    .filter_map(|gid| self.to_mine.get(&gid).copied())
                    .collect()
            })
            .unwrap_or_default();
        if traits.is_empty() {
            Ty::Unknown
        } else {
            Ty::Bound(traits)
        }
    }

    /// A generic param's type: `Self` as the impl's type, else its bounds where it is declared
    ///
    /// # Arguments
    ///
    /// * `within` - The item whose signature names it
    /// * `name` - The param's name
    /// * `ts` - The ts resolver
    fn generic(&self, within: Gid, name: &str, ts: &Resolver) -> Ty {
        if name == "Self" {
            return self.self_of(within, ts);
        }
        // the item's own generics, then its impl's or trait's
        let mut at = Some(within);
        while let Some(gid) = at {
            let Some(item) = self.item(gid) else {
                break;
            };
            let inner = &item["inner"][kind(item)];
            let generics = &inner["generics"];
            let mut found = Ty::Unknown;
            for param in generics["params"].as_array().into_iter().flatten() {
                if param["name"].as_str() == Some(name) {
                    found = self.bounds_ty(gid.0, &param["kind"]["type"]["bounds"]);
                }
            }
            for predicate in generics["where_predicates"].as_array().into_iter().flatten() {
                let bound = &predicate["bound_predicate"];
                if bound["type"]["generic"].as_str() == Some(name) {
                    let more = self.bounds_ty(gid.0, &bound["bounds"]);
                    found = match (found, more) {
                        (Ty::Bound(mut have), Ty::Bound(more)) => {
                            have.extend(more);
                            Ty::Bound(have)
                        }
                        (Ty::Unknown, more) => more,
                        (have, _) => have,
                    };
                }
            }
            if found != Ty::Unknown {
                return found;
            }
            at = self.crates[gid.0]
                .parent
                .get(&gid.1)
                .map(|parent| (gid.0, *parent))
                .filter(|parent| {
                    self.item(*parent)
                        .is_some_and(|item| matches!(kind(item), "impl" | "trait"))
                });
        }
        Ty::Unknown
    }

    /// The type `Self` is for an item: its impl's type, or its trait
    ///
    /// # Arguments
    ///
    /// * `within` - The item
    /// * `ts` - The ts resolver
    fn self_of(&self, within: Gid, ts: &Resolver) -> Ty {
        let Some(parent) = self.crates[within.0].parent.get(&within.1) else {
            return Ty::Unknown;
        };
        let parent = (within.0, *parent);
        let Some(item) = self.item(parent) else {
            return Ty::Unknown;
        };
        match kind(item) {
            "impl" => self.ty_of(parent.0, &item["inner"]["impl"]["for"], parent, ts),
            "trait" => match self.to_mine.get(&parent) {
                Some(mine) => Ty::Bound(vec![*mine]),
                None => Ty::Unknown,
            },
            _ => Ty::Unknown,
        }
    }

    /// A call site's outcome, as rustdoc's names resolve it
    ///
    /// # Arguments
    ///
    /// * `resolver` - The ts resolver it falls back on
    /// * `file` - The site's file
    /// * `site` - The site
    /// * `mode` - How many edges an ambiguous site makes
    pub fn site(&self, resolver: &Resolver, file: usize, site: &RawSite, mode: Mode) -> Outcome {
        let oracle = RdOracle { ts: resolver, rd: self };
        site_with(&oracle, file, site, true, mode)
    }
}

/// The rustdoc way's oracle: rustdoc's answers where it has the item, the parse's elsewhere
pub struct RdOracle<'a> {
    /// The ts resolver
    pub ts: &'a Resolver<'a>,
    /// rustdoc's JSON
    pub rd: &'a Rustdoc,
}

impl RdOracle<'_> {
    /// Gids as the index's items, or `External` if rustdoc places them all outside the repo
    ///
    /// # Arguments
    ///
    /// * `found` - The gids
    fn mine(&self, found: Vec<Gid>) -> Resolved {
        let mine: Vec<ItemId> = found
            .iter()
            .filter_map(|gid| self.rd.to_mine.get(gid).copied())
            .collect();
        if mine.is_empty() {
            Resolved::External
        } else {
            Resolved::Items(mine)
        }
    }
}

impl Oracle for RdOracle<'_> {
    /// The repo's code
    fn index(&self) -> &Index {
        self.ts.index
    }

    /// A path resolved in the caller's module by rustdoc's names, else by the parse's
    fn resolve_in(&self, caller: ItemId, path: &[String]) -> Resolved {
        // `Self` paths go through the typed `Self`
        if path.first().map(String::as_str) == Some("Self") {
            let owner = self.self_ty(caller);
            return match (owner, path.len()) {
                (Ty::Item(owner), 1) => Resolved::Items(vec![owner]),
                (Ty::Unknown, _) => self.ts.resolve_in(caller, path),
                (owner, _) => match self.members(&owner, &path[1]) {
                    found if found.is_empty() => Resolved::External,
                    found => Resolved::Items(found),
                },
            };
        }
        let module = self
            .rd
            .from_mine
            .get(&caller)
            .and_then(|gid| self.rd.module_of(*gid));
        // the module's own items and re-exports first
        if let Some(found) = module.and_then(|module| self.rd.resolve_path(module, path))
            && !found.is_empty()
        {
            return self.mine(found);
        }
        // rustdoc keeps no private `use`, so the parse's `use` lines place the path, and
        // rustdoc walks it from its crate's root through re-exports and impls
        if let Some(full) = self.ts.absolute_in(caller, path)
            && let Some(krate) = self.rd.by_name.get(&full[0])
        {
            let root = (*krate, self.rd.crates[*krate].root);
            let mut rooted = vec!["crate".to_string()];
            rooted.extend(full[1..].iter().cloned());
            if let Some(found) = self.rd.resolve_path(root, &rooted)
                && !found.is_empty()
            {
                return self.mine(found);
            }
        }
        // a fn-local `use`, the prelude or a crate rustdoc didn't read
        self.ts.resolve_in(caller, path)
    }

    /// A type written in a fn's body, its path resolved by rustdoc's names
    fn written_ty(&self, caller: ItemId, expr: &TypeExpr) -> Ty {
        match expr {
            TypeExpr::Ref(inner) => self.written_ty(caller, inner),
            TypeExpr::Path(path, args) => {
                let Some(last) = path.last() else {
                    return Ty::Unknown;
                };
                if DEREFS.contains(&last.as_str()) && args.len() == 1 {
                    return self.written_ty(caller, &args[0]);
                }
                if path.len() == 1 && last == "Self" {
                    return self.self_ty(caller);
                }
                // a generic param, by rustdoc's bounds
                if path.len() == 1
                    && let Some(gid) = self.rd.from_mine.get(&caller)
                {
                    let generic = self.rd.generic(*gid, last, self.ts);
                    if generic != Ty::Unknown {
                        return generic;
                    }
                }
                match self.resolve_in(caller, path) {
                    Resolved::Items(found) => {
                        let types: Vec<ItemId> = found
                            .into_iter()
                            .filter(|id| self.ts.index.raw(*id).kind.is_type())
                            .collect();
                        match types.as_slice() {
                            [one] if self.ts.index.raw(*one).kind == ItemKind::Trait => {
                                Ty::Bound(vec![*one])
                            }
                            [one] => Ty::Item(*one),
                            _ => Ty::Unknown,
                        }
                    }
                    Resolved::External => Ty::Ext(
                        last.clone(),
                        args.iter().map(|arg| self.written_ty(caller, arg)).collect(),
                    ),
                    Resolved::Unknown => Ty::Unknown,
                }
            }
            _ => self.ts.written_ty(caller, expr),
        }
    }

    /// The impl's type around a fn, as rustdoc resolved it
    fn self_ty(&self, caller: ItemId) -> Ty {
        match self.rd.from_mine.get(&caller) {
            Some(gid) => match self.rd.self_of(*gid, self.ts) {
                Ty::Unknown => self.ts.self_ty(caller),
                found => found,
            },
            None => self.ts.self_ty(caller),
        }
    }

    /// A param's type, as rustdoc resolved it
    fn param_ty(&self, caller: ItemId, name: &str) -> Option<Ty> {
        let Some(gid) = self.rd.from_mine.get(&caller) else {
            return self.ts.param_ty(caller, name);
        };
        let item = self.rd.item(*gid)?;
        let inputs = item["inner"]["function"]["sig"]["inputs"].as_array()?;
        for input in inputs {
            if input[0].as_str() == Some(name) {
                return Some(self.rd.ty_of(gid.0, &input[1], *gid, self.ts));
            }
        }
        self.ts.param_ty(caller, name)
    }

    /// A field's type, as rustdoc resolved it
    fn field_ty(&self, owner: ItemId, name: &str, caller: ItemId) -> Ty {
        let Some(gid) = self.rd.from_mine.get(&owner) else {
            return self.ts.field_ty(owner, name, caller);
        };
        let Some(item) = self.rd.item(*gid) else {
            return self.ts.field_ty(owner, name, caller);
        };
        for field in ids(&item["inner"]["struct"]["kind"]["plain"]["fields"]) {
            let Some(found) = self.rd.item((gid.0, field)) else {
                continue;
            };
            if found["name"].as_str() == Some(name) {
                let ty = &found["inner"]["struct_field"];
                // a generic name, bounded by the caller's impl
                if let Some(generic) = ty["generic"].as_str()
                    && let Some(within) = self.rd.from_mine.get(&caller)
                {
                    let bounded = self.rd.generic(*within, generic, self.ts);
                    if bounded != Ty::Unknown {
                        return bounded;
                    }
                }
                return self.rd.ty_of(gid.0, ty, *gid, self.ts);
            }
        }
        self.ts.field_ty(owner, name, caller)
    }

    /// A fn's return type, as rustdoc resolved it
    fn ret_ty(&self, id: ItemId) -> Ty {
        let Some(gid) = self.rd.from_mine.get(&id) else {
            return self.ts.ret_ty(id);
        };
        match self.rd.item(*gid) {
            Some(item) => {
                let output = &item["inner"]["function"]["sig"]["output"];
                if output.is_null() {
                    Ty::Unknown
                } else {
                    self.rd.ty_of(gid.0, output, *gid, self.ts)
                }
            }
            None => self.ts.ret_ty(id),
        }
    }

    /// A type's members, from its impls as rustdoc lists them
    fn members(&self, ty: &Ty, name: &str) -> Vec<ItemId> {
        let owners: Vec<ItemId> = match ty {
            Ty::Item(owner) => vec![*owner],
            Ty::Bound(traits) => traits.clone(),
            _ => return self.ts.members_of(ty, name),
        };
        let mut found = Vec::new();
        for owner in owners {
            match self.rd.from_mine.get(&owner) {
                Some(gid) => found.extend(
                    self.rd
                        .member_named(*gid, name, 0)
                        .into_iter()
                        .filter_map(|member| self.rd.to_mine.get(&member).copied()),
                ),
                None => found.extend(self.ts.members_of(&Ty::Item(owner), name)),
            }
        }
        found.sort_unstable();
        found.dedup();
        found
    }

    /// Whether std defines a method of a name
    fn std_method(&self, name: &str) -> bool {
        self.ts.std_method(name)
    }

    /// Every fn that takes `self` of a name
    fn methods_by_name(&self, name: &str) -> Vec<ItemId> {
        self.ts.methods_named(name)
    }
}
