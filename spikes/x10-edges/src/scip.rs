//! rust-analyzer's SCIP indexes, read for each call site's callee
//!
//! A site's callee is the symbol of the occurrence at its name token. That symbol's definition
//! occurrence, by its file and line, names the repo's item. A workspace's index holds the path
//! crates it reaches too, so several indexes are merged by symbol, their documents' paths made
//! relative to the repo's root.

use std::collections::HashMap;
use std::path::{Component, Path, PathBuf};

use protobuf::Message;
use scip::types::{Index as ScipIndex, PositionEncoding};

use crate::facts::ItemKind;
use crate::index::Index;
use crate::resolve::Outcome;

/// The role bit a definition occurrence carries
const DEFINITION: i32 = 1;

/// The SCIP indexes of a repo, merged
#[derive(Default)]
pub struct Scip {
    /// Each document's occurrences by their start, by the document's path from the repo's root
    occurrences: HashMap<String, HashMap<(u32, u32), String>>,
    /// Each symbol's definitions, by their documents' paths and their 0-based lines; a symbol
    /// names its package and not its target, so a fn of the same name in two of a package's
    /// test files is one symbol defined twice
    definitions: HashMap<String, Vec<(String, u32)>>,
    /// Documents read whose positions aren't counted in UTF-8 bytes
    pub not_utf8: usize,
    /// Documents read
    pub documents: usize,
}

/// A path with its `.` and `..` folded away, as far as they can be
///
/// # Arguments
///
/// * `path` - The path
fn fold(path: &Path) -> String {
    let mut parts: Vec<String> = Vec::new();
    for part in path.components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir => {
                // `..` past the root is kept, so the path reads as outside the repo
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

impl Scip {
    /// Reads one index into the merge
    ///
    /// # Arguments
    ///
    /// * `file` - The `.scip` file
    /// * `prefix` - Its project's root, from the repo's root, such as `central`
    pub fn load(&mut self, file: &Path, prefix: &str) -> anyhow::Result<()> {
        let bytes = std::fs::read(file)?;
        let index = ScipIndex::parse_from_bytes(&bytes)?;
        for document in &index.documents {
            self.documents += 1;
            if document.position_encoding.enum_value_or_default()
                != PositionEncoding::UTF8CodeUnitOffsetFromLineStart
            {
                self.not_utf8 += 1;
            }
            // the document's path from the repo's root
            let path = fold(&PathBuf::from(prefix).join(&document.relative_path));
            let here = self.occurrences.entry(path.clone()).or_default();
            for occurrence in &document.occurrences {
                // `[line, start, end]` or `[line, start, end line, end]`
                let (Some(line), Some(col)) = (occurrence.range.first(), occurrence.range.get(1))
                else {
                    continue;
                };
                let (line, col) = (*line as u32, *col as u32);
                if occurrence.symbol_roles & DEFINITION != 0 {
                    // the same document indexed by two workspaces is one definition
                    let found = self.definitions.entry(occurrence.symbol.clone()).or_default();
                    if !found.contains(&(path.clone(), line)) {
                        found.push((path.clone(), line));
                    }
                } else {
                    here.insert((line, col), occurrence.symbol.clone());
                }
            }
        }
        Ok(())
    }

    /// The symbol of the reference at a position, if any
    ///
    /// # Arguments
    ///
    /// * `path` - The file's path from the repo's root
    /// * `line` - The 0-based line
    /// * `col` - The byte column
    pub fn symbol_at(&self, path: &str, line: u32, col: u32) -> Option<&String> {
        self.occurrences.get(path)?.get(&(line, col))
    }

    /// A call site's outcome, as SCIP sees it
    ///
    /// # Arguments
    ///
    /// * `index` - The repo's code
    /// * `path` - The site's file's path from the repo's root
    /// * `line` - The 0-based line of its name
    /// * `col` - The byte column of its name
    pub fn site(&self, index: &Index, path: &str, line: u32, col: u32) -> Outcome {
        let Some(symbol) = self.symbol_at(path, line, col) else {
            return Outcome::None;
        };
        if scip::symbol::is_local_symbol(symbol) {
            return Outcome::Local;
        }
        // the item whose name its definition is
        let found = self.definitions(symbol);
        // a symbol defined in the site's own file is that one; else the one definition there is
        let chosen = found
            .iter()
            .find(|(def_path, _)| def_path == path)
            .or(match found {
                [one] => Some(one),
                _ => None,
            })
            .or_else(|| found.first());
        let Some((def_path, def_line)) = chosen else {
            return Outcome::External;
        };
        let Some(file) = index.by_path.get(def_path) else {
            return Outcome::External;
        };
        match index.item_named_at(*file, *def_line) {
            Some(id) if index.raw(id).kind == ItemKind::Fn => Outcome::Edges(vec![id]),
            Some(id) if index.raw(id).kind.is_type() || index.raw(id).kind == ItemKind::Variant => {
                Outcome::Ctor
            }
            // a constant or static holding a fn, or an item the parse doesn't see, such as one
            // a macro makes
            _ => Outcome::None,
        }
    }

    /// The definitions of a symbol, by their documents' paths and their lines
    ///
    /// # Arguments
    ///
    /// * `symbol` - The symbol
    pub fn definitions(&self, symbol: &str) -> &[(String, u32)] {
        self.definitions.get(symbol).map(Vec::as_slice).unwrap_or_default()
    }

    /// How many symbols are defined more than once
    pub fn shared(&self) -> usize {
        self.definitions.values().filter(|found| found.len() > 1).count()
    }
}
