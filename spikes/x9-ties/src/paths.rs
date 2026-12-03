//! Where an item sits in its crate: a file's crate and module path, and a tie's `code:` link
//!
//! A tie names its item as the design page's `code:` link does, by its file and its path in
//! it: `crates/reef/src/outline/rust.rs::Rust::items`, or the file alone for its module. The
//! crate path, such as `reef::outline::rust::Rust::items`, is what a doc's name is matched to.

use std::path::Path;

/// A tie's item, split into its file and its path within the file
///
/// # Arguments
///
/// * `link` - The link, such as `crates/reef/src/outline/rust.rs::Rust::items`
pub fn split_link(link: &str) -> (&str, &str) {
    // the file ends at its `.rs`, and the path in it follows a `::`
    match link.find(".rs::") {
        Some(at) => (&link[..at + 3], &link[at + 5..]),
        None => (link, ""),
    }
}

/// A file's crate name, from the nearest `Cargo.toml` above it, `-` read as `_`, and the
/// directory that manifest is in
///
/// # Arguments
///
/// * `root` - The repo's root
/// * `file` - The file's path from the root
pub fn crate_of(root: &Path, file: &str) -> Option<(String, String)> {
    // each directory above the file in turn, nearest first
    let mut dir = Path::new(file).parent();
    while let Some(here) = dir {
        let manifest = root.join(here).join("Cargo.toml");
        if let Ok(text) = std::fs::read_to_string(&manifest) {
            // a workspace's own manifest has no package, so keep climbing
            if let Ok(value) = text.parse::<toml::Table>()
                && let Some(name) = value
                    .get("package")
                    .and_then(|package| package.get("name"))
                    .and_then(|name| name.as_str())
            {
                return Some((name.replace('-', "_"), here.to_string_lossy().into_owned()));
            }
        }
        dir = here.parent();
    }
    None
}

/// A file's module path within its crate: `src/lib.rs` is the root, `src/a/mod.rs` is `a`,
/// `src/a/b.rs` is `a::b`, and a test, bench, example or bin target's file is a root of its own,
/// named after it
///
/// # Arguments
///
/// * `crate_dir` - The crate's directory from the repo's root
/// * `crate_name` - The crate's name
/// * `file` - The file's path from the repo's root
pub fn module_path(crate_dir: &str, crate_name: &str, file: &str) -> Vec<String> {
    // the file's path within its crate, as segments without `.rs`
    let within = file
        .strip_prefix(crate_dir)
        .unwrap_or(file)
        .trim_start_matches('/');
    let mut parts: Vec<String> = within
        .trim_end_matches(".rs")
        .split('/')
        .map(str::to_string)
        .collect();
    // a target outside `src/lib.rs`'s tree is a crate of its own, named after its file
    let first = parts.first().map(String::as_str).unwrap_or_default();
    let root = match first {
        "src" if parts.get(1).map(String::as_str) == Some("bin") && parts.len() > 2 => {
            parts.drain(..2);
            parts.remove(0).replace('-', "_")
        }
        "src" => {
            parts.remove(0);
            crate_name.to_string()
        }
        "tests" | "benches" | "examples" if parts.len() > 1 => {
            parts.remove(0);
            parts.remove(0).replace('-', "_")
        }
        _ => crate_name.to_string(),
    };
    // `lib`, `main` and `mod` name their directory's module, not one of their own
    if matches!(
        parts.last().map(String::as_str),
        Some("lib" | "main" | "mod")
    ) {
        parts.pop();
    }
    let mut path = vec![root];
    path.extend(parts);
    path
}

/// The segments of a path written in a doc, `<T as Trait>::m` read as `T::m`
///
/// # Arguments
///
/// * `path` - The path
pub fn segments(path: &str) -> Vec<String> {
    // a trait's method on a type is matched by its type and name
    let plain = match (path.strip_prefix('<'), path.find(">::")) {
        (Some(rest), Some(at)) => {
            let ty = rest[..at - 1].split(" as ").next().unwrap_or_default();
            format!("{ty}::{}", &path[at + 3..])
        }
        _ => path.to_string(),
    };
    plain
        .split("::")
        .filter(|part| !part.is_empty())
        .map(str::to_string)
        .collect()
}

/// Whether `name`'s segments end `full`'s, or name its crate and end the rest
///
/// A doc may name an item through a re-export, such as `reef_model::Kind` for
/// `reef_model::kind::Kind`, so a name led by the item's crate matches with the modules between
/// left out.
///
/// # Arguments
///
/// * `name` - The name's segments, as written
/// * `full` - The item's crate path's segments
pub fn matches(name: &[String], full: &[String]) -> bool {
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
