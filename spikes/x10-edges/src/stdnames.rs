//! The names std's own types and traits define as methods, read from the sysroot's sources
//!
//! The typed way reads a method call whose receiver it can't type as std's when std defines a
//! method of that name, rather than guessing the repo's one method of the name.

use std::collections::BTreeSet;
use std::path::Path;

use crate::facts;

/// Every method name `core`, `alloc` and `std` define, a fn that takes `self` in an impl or trait
///
/// # Arguments
///
/// * `library` - The sysroot's `lib/rustlib/src/rust/library`
pub fn read(library: &Path) -> anyhow::Result<BTreeSet<String>> {
    let mut names = BTreeSet::new();
    for krate in ["core", "alloc", "std"] {
        // every source file of the crate
        let mut stack = vec![library.join(krate).join("src")];
        while let Some(dir) = stack.pop() {
            for entry in std::fs::read_dir(&dir)? {
                let path = entry?.path();
                if path.is_dir() {
                    stack.push(path);
                } else if path.extension().is_some_and(|ext| ext == "rs") {
                    let text = std::fs::read_to_string(&path).unwrap_or_default();
                    // each fn that takes self, wherever the parse finds it
                    for item in facts::read(&text).items {
                        if item.sig.as_ref().is_some_and(|sig| sig.has_self) {
                            names.insert(item.name);
                        }
                    }
                }
            }
        }
    }
    Ok(names)
}
