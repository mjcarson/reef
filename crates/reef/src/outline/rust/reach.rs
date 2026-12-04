//! Which of a commit's Rust crates each crate can use (C192), from the commit's own manifests,
//! so a resolver's last resort never reaches into a crate its caller's doesn't depend on
//!
//! - **A crate is a package's and a name's.** A file's crate is its package's directory and its
//!   module path's first name, so two packages' `tests/cli.rs` are two crates.
//! - **A library uses its own package's dependencies**, a build script its build dependencies,
//!   and every other target of a package, its binaries, tests, benches and examples, the
//!   package's own crates, its dependencies and its dev-dependencies.
//! - **A dependency is a repo package** by its `path`, a workspace's `path` for
//!   `workspace = true`, or else by its package's name, as a `[patch]` would mount it. One
//!   outside the repo is no crate of the repo's.
//! - **A file in no package can use any crate.**

use std::collections::{BTreeMap, HashMap, HashSet};

use super::resolve::{CrateId, Reach};

/// The dependency tables a manifest lists, by what they are for
const TABLES: [(&str, Kind); 3] = [
    ("dependencies", Kind::Normal),
    ("dev-dependencies", Kind::Dev),
    ("build-dependencies", Kind::Build),
];

/// What a dependency is for
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    /// Every target's
    Normal,
    /// Tests', benches' and examples'
    Dev,
    /// The build script's
    Build,
}

/// One package of the repo
#[derive(Debug, Clone, Default)]
struct Package {
    /// Its name, as its manifest gives it
    name: String,
    /// The directories of the repo's packages it depends on, with what each is for
    deps: Vec<(String, Kind)>,
    /// The names of the packages it depends on that no path places, with what each is for
    named: Vec<(String, Kind)>,
}

/// Each file's crate, and which crates each can use
#[derive(Debug, Clone, Default)]
pub struct Crates {
    /// Each file's crate, by its path
    pub of: HashMap<String, CrateId>,
    /// Which crates each can use
    pub reach: Reach,
}

/// A path's parts joined again with `.` and `..` read, or `None` if it climbs above the root
///
/// # Arguments
///
/// * `path` - The path, from the repo's root
fn normalize(path: &str) -> Option<String> {
    let mut parts: Vec<&str> = Vec::new();
    for part in path.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            other => parts.push(other),
        }
    }
    Some(parts.join("/"))
}

/// A directory joined with a relative path from it
///
/// # Arguments
///
/// * `dir` - The directory, from the repo's root, empty for the root
/// * `rel` - The path from it
fn join(dir: &str, rel: &str) -> Option<String> {
    if dir.is_empty() {
        normalize(rel)
    } else {
        normalize(&format!("{dir}/{rel}"))
    }
}

/// The directory a manifest is in: empty for the root's
///
/// # Arguments
///
/// * `path` - The manifest's path
fn manifest_dir(path: &str) -> &str {
    path.strip_suffix("/Cargo.toml").unwrap_or("")
}

/// Each dependency table of a manifest, its target-specific ones too, with what each is for
///
/// # Arguments
///
/// * `manifest` - The manifest
fn dep_tables(manifest: &toml::Table) -> Vec<(&toml::Table, Kind)> {
    let mut tables = Vec::new();
    for (name, kind) in TABLES {
        if let Some(table) = manifest.get(name).and_then(toml::Value::as_table) {
            tables.push((table, kind));
        }
    }
    // `[target.'cfg(..)'.dependencies]` and the like
    if let Some(targets) = manifest.get("target").and_then(toml::Value::as_table) {
        for target in targets.values().filter_map(toml::Value::as_table) {
            for (name, kind) in TABLES {
                if let Some(table) = target.get(name).and_then(toml::Value::as_table) {
                    tables.push((table, kind));
                }
            }
        }
    }
    tables
}

/// Finds each file's crate and which crates each can use, from a commit's manifests
///
/// # Arguments
///
/// * `files` - Each Rust file's path and module path, its crate's name first
/// * `manifests` - Each manifest's path and text at the commit
pub fn crates(files: &[(String, String)], manifests: &BTreeMap<String, String>) -> Crates {
    // every manifest read, and the workspaces' dependency tables by their directories
    let mut read: BTreeMap<&str, toml::Table> = BTreeMap::new();
    for (path, text) in manifests {
        if let Ok(table) = toml::from_str::<toml::Table>(text) {
            read.insert(manifest_dir(path), table);
        }
    }
    let workspaces: Vec<&str> = read
        .iter()
        .filter(|(_, table)| table.contains_key("workspace"))
        .map(|(dir, _)| *dir)
        .collect();
    // each package, by its directory, its dependencies placed by path where they can be
    let mut packages: BTreeMap<String, Package> = BTreeMap::new();
    for (dir, table) in &read {
        let Some(name) = table
            .get("package")
            .and_then(|package| package.get("name"))
            .and_then(toml::Value::as_str)
        else {
            continue;
        };
        // the workspace above it, whose dependency table `workspace = true` reads
        let workspace = workspaces
            .iter()
            .filter(|ws| ws.is_empty() || *dir == **ws || dir.starts_with(&format!("{ws}/")))
            .max_by_key(|ws| ws.len())
            .copied();
        let mut package = Package {
            name: name.to_string(),
            ..Package::default()
        };
        for (deps, kind) in dep_tables(table) {
            for (key, value) in deps {
                let placed = place(dir, key, value, workspace, &read);
                match placed {
                    Placed::Dir(found) => package.deps.push((found, kind)),
                    Placed::Name(found) => package.named.push((found, kind)),
                    Placed::Outside => {}
                }
            }
        }
        packages.insert(dir.to_string(), package);
    }
    // a dependency no path places is a repo package of its name
    let by_name: HashMap<String, String> = packages
        .iter()
        .map(|(dir, package)| (package.name.clone(), dir.clone()))
        .collect();
    for package in packages.values_mut() {
        for (name, kind) in std::mem::take(&mut package.named) {
            if let Some(dir) = by_name.get(&name) {
                package.deps.push((dir.clone(), kind));
            }
        }
    }
    // each file's crate: its package's directory and its crate's name
    let mut ids: HashMap<(Option<String>, String), CrateId> = HashMap::new();
    let mut crates = Crates::default();
    for (path, module) in files {
        let package = nearest(path, &packages);
        let name = module.split("::").next().unwrap_or_default().to_string();
        let next = ids.len() as CrateId;
        let id = *ids.entry((package.clone(), name)).or_insert(next);
        crates.of.insert(path.clone(), id);
    }
    // each package's library, by its directory
    let lib = |dir: &str| -> Option<CrateId> {
        let package = packages.get(dir)?;
        ids.get(&(Some(dir.to_string()), package.name.replace('-', "_")))
            .copied()
    };
    // and what each crate can use
    for ((package, name), id) in &ids {
        let Some(dir) = package else {
            continue;
        };
        let Some(own) = packages.get(dir) else {
            continue;
        };
        let lib_name = own.name.replace('-', "_");
        let kinds: &[Kind] = if *name == lib_name {
            &[Kind::Normal]
        } else if name == "build_script_build" {
            &[Kind::Build]
        } else {
            &[Kind::Normal, Kind::Dev]
        };
        let mut uses: HashSet<CrateId> = HashSet::from([*id]);
        // a target other than the library and the build script uses its package's crates
        if *name != lib_name && name != "build_script_build" {
            for ((other, other_name), other_id) in &ids {
                if other.as_deref() == Some(dir.as_str()) && other_name != "build_script_build" {
                    uses.insert(*other_id);
                }
            }
        }
        for (dep, kind) in &own.deps {
            if kinds.contains(kind)
                && let Some(found) = lib(dep)
            {
                uses.insert(found);
            }
        }
        crates.reach.uses.insert(*id, uses);
    }
    crates
}

/// Where a dependency is
enum Placed {
    /// A repo package's directory
    Dir(String),
    /// A package's name, to be found among the repo's
    Name(String),
    /// Outside the repo
    Outside,
}

/// Places one dependency: by its path, by its workspace's, or by its package's name
///
/// # Arguments
///
/// * `dir` - The directory of the manifest that lists it
/// * `key` - Its key in the table
/// * `value` - Its value
/// * `workspace` - The directory of the workspace above the manifest, if any
/// * `read` - Every manifest, by its directory
fn place(
    dir: &str,
    key: &str,
    value: &toml::Value,
    workspace: Option<&str>,
    read: &BTreeMap<&str, toml::Table>,
) -> Placed {
    let table = value.as_table();
    // the package's own name, where the key renames it
    let named = table
        .and_then(|table| table.get("package"))
        .and_then(toml::Value::as_str)
        .unwrap_or(key)
        .to_string();
    // a path from the manifest's directory
    if let Some(path) = table
        .and_then(|table| table.get("path"))
        .and_then(toml::Value::as_str)
    {
        return match join(dir, path) {
            Some(found) => Placed::Dir(found),
            None => Placed::Outside,
        };
    }
    // `workspace = true` reads the workspace's own table
    let inherited = table
        .and_then(|table| table.get("workspace"))
        .and_then(toml::Value::as_bool)
        .unwrap_or(false);
    if inherited
        && let Some(ws) = workspace
        && let Some(entry) = read
            .get(ws)
            .and_then(|table| table.get("workspace"))
            .and_then(|table| table.get("dependencies"))
            .and_then(|table| table.get(key))
    {
        let entry_table = entry.as_table();
        let named = entry_table
            .and_then(|table| table.get("package"))
            .and_then(toml::Value::as_str)
            .unwrap_or(key)
            .to_string();
        if let Some(path) = entry_table
            .and_then(|table| table.get("path"))
            .and_then(toml::Value::as_str)
        {
            return match join(ws, path) {
                Some(found) => Placed::Dir(found),
                None => Placed::Outside,
            };
        }
        return Placed::Name(named);
    }
    Placed::Name(named)
}

/// The directory of the package a file sits in, nearest first
///
/// # Arguments
///
/// * `path` - The file's path from the repo's root
/// * `packages` - Each package, by its directory
fn nearest(path: &str, packages: &BTreeMap<String, Package>) -> Option<String> {
    // each directory above the file, deepest first, then the repo's root
    let mut dir = path;
    while let Some((above, _)) = dir.rsplit_once('/') {
        if packages.contains_key(above) {
            return Some(above.to_string());
        }
        dir = above;
    }
    packages.contains_key("").then(String::new)
}

#[cfg(test)]
mod tests {
    use super::crates;
    use std::collections::BTreeMap;

    /// A library uses only its dependencies, a test its package's crates and its
    /// dev-dependencies too, and a dependency outside the repo is none of its crates
    #[test]
    fn each_crate_reaches_only_what_it_depends_on() {
        let manifests: BTreeMap<String, String> = [
            ("Cargo.toml", "[workspace]\nmembers = [\"a\", \"b\", \"c\"]\n[workspace.dependencies]\nc = { path = \"c\" }\n"),
            ("a/Cargo.toml", "[package]\nname = \"a\"\n[dependencies]\nb = { path = \"../b\" }\nfar = { path = \"../../far\" }\n[dev-dependencies]\nc.workspace = true\n"),
            ("b/Cargo.toml", "[package]\nname = \"b\"\n"),
            ("c/Cargo.toml", "[package]\nname = \"c\"\n"),
        ]
        .into_iter()
        .map(|(path, text)| (path.to_string(), text.to_string()))
        .collect();
        let files: Vec<(String, String)> = [
            ("a/src/lib.rs", "a"),
            ("a/tests/cli.rs", "cli"),
            ("b/src/lib.rs", "b"),
            ("c/src/lib.rs", "c"),
            ("c/tests/cli.rs", "cli"),
        ]
        .into_iter()
        .map(|(path, module)| (path.to_string(), module.to_string()))
        .collect();
        let found = crates(&files, &manifests);
        let id = |path: &str| found.of[path];
        // two packages' tests of one name are two crates
        assert_ne!(id("a/tests/cli.rs"), id("c/tests/cli.rs"));
        // the library uses its dependency, not its dev-dependency
        assert!(found.reach.can(id("a/src/lib.rs"), id("b/src/lib.rs")));
        assert!(!found.reach.can(id("a/src/lib.rs"), id("c/src/lib.rs")));
        // its test uses its library and its dev-dependency, but not another package's test
        assert!(found.reach.can(id("a/tests/cli.rs"), id("a/src/lib.rs")));
        assert!(found.reach.can(id("a/tests/cli.rs"), id("c/src/lib.rs")));
        assert!(!found.reach.can(id("a/tests/cli.rs"), id("c/tests/cli.rs")));
        // and nothing reaches back up
        assert!(!found.reach.can(id("b/src/lib.rs"), id("a/src/lib.rs")));
    }
}
