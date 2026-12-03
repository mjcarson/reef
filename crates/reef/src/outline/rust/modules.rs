//! Each Rust file's module path at a commit (C186), its crate's name first, found from the
//! commit's own manifests, not the worktree's
//!
//! A file belongs to the package of the nearest `Cargo.toml` above it that names one, a
//! workspace's virtual manifest skipped, and is named below that package's directory by
//! [`module_path`]: the rules a test result's file is placed by. A file mounted by `#[path]`
//! is named where it sits, not where it is mounted.

use reef_api::code::module_path;
use std::collections::BTreeMap;

/// The module path of each Rust file among a commit's paths, its crate's name first
///
/// # Arguments
///
/// * `paths` - Every file's path at the commit, from the repo's root
/// * `read` - Reads a file at the commit, for its manifests
pub fn modules(
    paths: &[String],
    read: &mut dyn FnMut(&str) -> Option<Vec<u8>>,
) -> BTreeMap<String, String> {
    // each package's directory, by the name its manifest gives it
    let mut packages: BTreeMap<String, String> = BTreeMap::new();
    for path in paths {
        // only a manifest names a package
        let dir = match path.as_str() {
            "Cargo.toml" => "",
            other => match other.strip_suffix("/Cargo.toml") {
                Some(dir) => dir,
                None => continue,
            },
        };
        if let Some(name) = read(path).and_then(|bytes| package_name(&bytes)) {
            packages.insert(dir.to_string(), name);
        }
    }
    // then each Rust file, named below the nearest package above it
    paths
        .iter()
        .filter(|path| path.ends_with(".rs"))
        .map(|path| {
            let (package, below) = nearest(path, &packages);
            (path.clone(), module_path(package, below))
        })
        .collect()
}

/// The name a manifest gives its package, or `None` for a workspace's virtual manifest or one
/// that doesn't read
///
/// # Arguments
///
/// * `bytes` - The manifest's bytes
fn package_name(bytes: &[u8]) -> Option<String> {
    // the manifest as TOML, then its `[package]` table's name
    let text = std::str::from_utf8(bytes).ok()?;
    let manifest: toml::Table = toml::from_str(text).ok()?;
    manifest
        .get("package")?
        .get("name")?
        .as_str()
        .map(str::to_string)
}

/// The package a file sits in, nearest first, and its path below that package's directory, or
/// no package and its whole path
///
/// # Arguments
///
/// * `path` - The file's path from the repo's root
/// * `packages` - Each package's directory, by its name
fn nearest<'a>(
    path: &'a str,
    packages: &'a BTreeMap<String, String>,
) -> (Option<&'a str>, &'a str) {
    // each directory above the file, deepest first, then the repo's root
    let mut dir = path;
    while let Some((above, _)) = dir.rsplit_once('/') {
        if let Some(name) = packages.get(above) {
            return (Some(name), &path[above.len() + 1..]);
        }
        dir = above;
    }
    match packages.get("") {
        Some(name) => (Some(name), path),
        None => (None, path),
    }
}

#[cfg(test)]
mod tests {
    use super::modules;
    use std::collections::BTreeMap;

    /// Each file is named below the nearest package that names itself, a virtual manifest
    /// skipped, and a file under no package by its path
    #[test]
    fn each_file_is_named_by_its_nearest_package() {
        let manifests: BTreeMap<&str, &str> = BTreeMap::from([
            ("Cargo.toml", "[workspace]\nmembers = [\"crates/reef\"]\n"),
            ("crates/reef/Cargo.toml", "[package]\nname = \"reef\"\n"),
            (
                "central/reef-service/Cargo.toml",
                "[package]\nname = \"reef-service\"\n",
            ),
            ("central/Cargo.toml", "not toml ["),
        ]);
        let paths: Vec<String> = [
            "Cargo.toml",
            "crates/reef/Cargo.toml",
            "central/Cargo.toml",
            "central/reef-service/Cargo.toml",
            "crates/reef/src/lib.rs",
            "crates/reef/src/outline/mod.rs",
            "crates/reef/src/outline/rust/code.rs",
            "crates/reef/build.rs",
            "central/reef-service/src/bin/reef-serve.rs",
            "central/reef-service/tests/common/http.rs",
            "central/reef-service/tests/hooks.rs",
            "xtask/src/main.rs",
            "README.md",
        ]
        .map(String::from)
        .to_vec();
        let mut read = |path: &str| manifests.get(path).map(|text| text.as_bytes().to_vec());
        let found = modules(&paths, &mut read);
        let wanted: BTreeMap<String, String> = [
            ("crates/reef/src/lib.rs", "reef"),
            ("crates/reef/src/outline/mod.rs", "reef::outline"),
            (
                "crates/reef/src/outline/rust/code.rs",
                "reef::outline::rust::code",
            ),
            ("crates/reef/build.rs", "build_script_build"),
            ("central/reef-service/src/bin/reef-serve.rs", "reef_serve"),
            ("central/reef-service/tests/common/http.rs", "common::http"),
            ("central/reef-service/tests/hooks.rs", "hooks"),
            ("xtask/src/main.rs", "xtask::src::main"),
        ]
        .into_iter()
        .map(|(path, module)| (path.to_string(), module.to_string()))
        .collect();
        assert_eq!(found, wanted);
    }
}
