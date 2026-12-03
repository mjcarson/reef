//! What X10's spike finds and resolves: call sites from the parse, the ts ways' names and
//! receiver typing, SCIP's occurrences and rustdoc's names, each on a small crate written here

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

use protobuf::Message;
use x10_edges::facts::{self, Recv, SiteKind};
use x10_edges::index::{Cache, Index};
use x10_edges::resolve::{Mode, Outcome, Resolver};
use x10_edges::rustdoc::Rustdoc;
use x10_edges::scip::Scip;

/// A crate written to a fresh directory, so its files' crate is found from its manifest
struct Demo {
    /// The crate's root
    root: PathBuf,
    /// Each file's path and its blob, here its path again
    files: Vec<(String, String)>,
    /// Each file's text, by its path
    texts: HashMap<String, String>,
}

impl Demo {
    /// Writes a crate named `demo` with these files under it
    ///
    /// # Arguments
    ///
    /// * `name` - A name for the test's directory
    /// * `files` - Each file's path and text
    fn new(name: &str, files: &[(&str, &str)]) -> Demo {
        // a directory of the test's own, made fresh
        let root = std::env::temp_dir().join(format!("x10-edges-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("src")).unwrap();
        std::fs::write(
            root.join("Cargo.toml"),
            "[package]\nname = \"demo\"\nversion = \"0.1.0\"\n",
        )
        .unwrap();
        let mut texts = HashMap::new();
        for (path, text) in files {
            let full = root.join(path);
            std::fs::create_dir_all(full.parent().unwrap()).unwrap();
            std::fs::write(&full, text).unwrap();
            texts.insert(path.to_string(), text.to_string());
        }
        Demo {
            root,
            files: files
                .iter()
                .map(|(path, _)| (path.to_string(), path.to_string()))
                .collect(),
            texts,
        }
    }

    /// The crate's index
    fn index(&self) -> Index {
        let mut cache = Cache::default();
        let texts = &self.texts;
        let (index, _) = Index::build(&self.root, &self.files, &mut cache, &mut |blob| {
            Ok(texts.get(blob).cloned())
        })
        .unwrap();
        index
    }
}

/// The site of a callee's name in a file, its file's index and the site
///
/// # Arguments
///
/// * `index` - The index
/// * `path` - The file's path
/// * `callee` - The callee's name
/// * `nth` - Which of the sites of that name, in order
fn site<'a>(
    index: &'a Index,
    path: &str,
    callee: &str,
    nth: usize,
) -> (usize, &'a facts::RawSite) {
    let file = index.by_path[path];
    let found = index.files[file]
        .facts
        .sites
        .iter()
        .filter(|site| site.path.last().map(String::as_str) == Some(callee))
        .nth(nth)
        .unwrap_or_else(|| panic!("no site {callee} #{nth} in {path}"));
    (file, found)
}

/// The links an outcome's edges name, or the outcome's kind
///
/// # Arguments
///
/// * `index` - The index
/// * `outcome` - The outcome
fn said(index: &Index, outcome: Outcome) -> Vec<String> {
    match outcome {
        Outcome::Edges(found) => found.into_iter().map(|id| index.items[id].link.clone()).collect(),
        other => vec![format!("{other:?}")],
    }
}

/// Each kind of site is found, with its caller, and a macro's keywords are no calls
#[test]
fn sites_of_each_kind_are_found_with_their_callers() {
    let facts = facts::read(
        "fn helper() -> u32 { 1 }\n\
         struct Store { cache: Vec<u32> }\n\
         impl Store {\n\
             fn get(&self, x: Store) -> u32 {\n\
                 helper();\n\
                 self.cache.len();\n\
                 crate::a::b::<u32>();\n\
                 assert!(if (true) { helper() } else { x.size() } > 0);\n\
                 0\n\
             }\n\
         }\n\
         const C: u32 = helper();\n",
    );
    let names: Vec<(SiteKind, Vec<String>)> = facts
        .sites
        .iter()
        .map(|site| (site.kind, site.path.clone()))
        .collect();
    let path = |parts: &[&str]| parts.iter().map(|part| part.to_string()).collect::<Vec<_>>();
    assert_eq!(
        names,
        vec![
            (SiteKind::Path, path(&["helper"])),
            (SiteKind::Method, path(&["len"])),
            (SiteKind::Path, path(&["crate", "a", "b"])),
            (SiteKind::Macro, path(&["helper"])),
            (SiteKind::Macro, path(&["size"])),
        ]
    );
    // every site's caller is `Store::get`, and the constant's call is from no fn
    let get = facts.items.iter().position(|item| item.name == "get").unwrap();
    assert!(facts.sites.iter().all(|site| site.caller == get));
    assert_eq!(facts.outside, 1);
    // a method's receiver, and a macro's read back from its tokens
    assert_eq!(
        facts.sites[1].recv,
        Some(Recv::Field(Box::new(Recv::SelfValue), "cache".to_string()))
    );
    assert_eq!(facts.sites[4].recv, Some(Recv::Var("x".to_string())));
}

/// The names way guesses a method by its name, and the typed way follows the receiver's type
#[test]
fn a_typed_receiver_narrows_a_method_to_its_type() {
    let demo = Demo::new(
        "typed",
        &[
            ("src/lib.rs", "pub mod cache;\npub mod disk;\npub mod store;\n"),
            (
                "src/cache.rs",
                "pub struct Cache;\nimpl Cache {\n    pub fn new() -> Self { Cache }\n    pub fn load(&self) -> u32 { 1 }\n}\n",
            ),
            (
                "src/disk.rs",
                "pub struct Disk;\nimpl Disk {\n    pub fn new() -> Disk { Disk }\n    pub fn load(&self) -> u32 { 2 }\n}\n",
            ),
            (
                "src/store.rs",
                "use crate::cache::Cache;\nuse crate::disk::Disk;\n\
                 pub struct Store { cache: Cache }\n\
                 impl Store {\n\
                     fn fill(&self, c: &Cache) -> u32 {\n\
                         let d = Disk::new();\n\
                         let items = vec![1u32];\n\
                         let f = |x: u32| x;\n\
                         c.load() + self.cache.load() + d.load() + items.iter().count() as u32 + f(1) + Self::own()\n\
                     }\n\
                     fn own() -> u32 { 0 }\n\
                 }\n",
            ),
        ],
    );
    let index = demo.index();
    let resolver = Resolver::new(&index, HashSet::from(["iter".to_string()]));
    let cache_load = "src/cache.rs::Cache::load";
    let disk_load = "src/disk.rs::Disk::load";
    // a param's type, a field's type and a let's constructor each pick one `load`
    for (nth, want) in [(0, cache_load), (1, cache_load), (2, disk_load)] {
        let (file, found) = site(&index, "src/store.rs", "load", nth);
        assert_eq!(said(&index, resolver.site(file, found, true, Mode::Unique)), [want]);
        // the names way can't tell the two apart
        assert_eq!(said(&index, resolver.site(file, found, false, Mode::Unique)), ["None"]);
        assert_eq!(
            said(&index, resolver.site(file, found, false, Mode::All)),
            [cache_load, disk_load]
        );
    }
    // a name std defines, on a receiver the parse can't type, is std's
    let (file, found) = site(&index, "src/store.rs", "iter", 0);
    assert_eq!(said(&index, resolver.site(file, found, true, Mode::Unique)), ["External"]);
    // a closure in a local, and `Self::own`
    let (file, found) = site(&index, "src/store.rs", "f", 0);
    assert_eq!(said(&index, resolver.site(file, found, true, Mode::Unique)), ["Local"]);
    let (file, found) = site(&index, "src/store.rs", "own", 0);
    assert_eq!(
        said(&index, resolver.site(file, found, true, Mode::Unique)),
        ["src/store.rs::Store::own"]
    );
}

/// A path through a module's `pub use` is followed to the item it re-exports
#[test]
fn a_reexport_is_followed_to_its_item() {
    let demo = Demo::new(
        "reexport",
        &[
            ("src/lib.rs", "mod inner;\npub mod shared { pub use crate::inner::*; pub use crate::inner::Id as Key; }\n"),
            ("src/inner.rs", "pub struct Id;\nimpl Id {\n    pub fn of(name: &str) -> Id { Id }\n}\n"),
            (
                "src/user.rs",
                "use crate::shared::Key;\npub fn make() { Key::of(\"a\"); crate::shared::Key::of(\"b\"); }\n",
            ),
        ],
    );
    let index = demo.index();
    let resolver = Resolver::new(&index, HashSet::new());
    for nth in 0..2 {
        let (file, found) = site(&index, "src/user.rs", "of", nth);
        assert_eq!(
            said(&index, resolver.site(file, found, true, Mode::Unique)),
            ["src/inner.rs::Id::of"]
        );
    }
}

/// SCIP's reference at a site is its definition's fn, a symbol with no definition in the repo
/// is outside it, and a local symbol is a local
#[test]
fn a_scip_reference_maps_to_its_definitions_item() {
    use scip::types::{Document, Index as ScipIndex, Occurrence};
    let demo = Demo::new(
        "scip",
        &[(
            "src/lib.rs",
            "pub fn callee() {}\npub fn caller() {\n    callee();\n    other();\n    held();\n}\n",
        )],
    );
    let index = demo.index();
    // one document: the definition, then three references
    let occurrence = |line: i32, col: i32, len: i32, symbol: &str, roles: i32| {
        let mut found = Occurrence::new();
        found.range = vec![line, col, col + len];
        found.symbol = symbol.to_string();
        found.symbol_roles = roles;
        found
    };
    let mut document = Document::new();
    document.relative_path = "src/lib.rs".to_string();
    document.position_encoding =
        scip::types::PositionEncoding::UTF8CodeUnitOffsetFromLineStart.into();
    document.occurrences = vec![
        occurrence(0, 7, 6, "rust-analyzer cargo demo 0.1.0 callee().", 1),
        occurrence(2, 4, 6, "rust-analyzer cargo demo 0.1.0 callee().", 0),
        occurrence(3, 4, 5, "rust-analyzer cargo std 1.0 other().", 0),
        occurrence(4, 4, 4, "local 3", 0),
    ];
    let mut built = ScipIndex::new();
    built.documents.push(document);
    let file = demo.root.join("index.scip");
    std::fs::write(&file, built.write_to_bytes().unwrap()).unwrap();
    let mut scip = Scip::default();
    scip.load(&file, "").unwrap();
    assert_eq!(said(&index, scip.site(&index, "src/lib.rs", 2, 4)), ["src/lib.rs::callee"]);
    assert_eq!(said(&index, scip.site(&index, "src/lib.rs", 3, 4)), ["External"]);
    assert_eq!(said(&index, scip.site(&index, "src/lib.rs", 4, 4)), ["Local"]);
    // a position with no occurrence is one SCIP can't say
    assert_eq!(said(&index, scip.site(&index, "src/lib.rs", 2, 0)), ["None"]);
}

/// rustdoc's JSON resolves a method's body's path from its impl, which no module lists, by the
/// module its span is in, through a glob the parse doesn't follow
#[test]
fn rustdoc_resolves_a_methods_path_by_its_module_span() {
    let demo = Demo::new(
        "rustdoc",
        &[
            ("src/lib.rs", "pub mod a;\npub mod b;\n"),
            ("src/a.rs", "pub struct Id;\nimpl Id {\n    pub fn of() -> Id { Id }\n}\n"),
            (
                "src/b.rs",
                "pub mod shared { pub use crate::a::*; }\npub struct User;\nimpl User {\n    pub fn make(&self) { shared::Id::of(); }\n}\n",
            ),
        ],
    );
    let index = demo.index();
    // the crate as rustdoc's JSON has it: modules, structs and their impls, impls in no module
    let span = |file: &str, begin: u64, end: u64| {
        serde_json::json!({"filename": file, "begin": [begin, 1], "end": [end, 1]})
    };
    let json = serde_json::json!({
        "root": 0,
        "format_version": 61,
        "external_crates": {},
        "paths": {
            "1": {"crate_id": 0, "path": ["demo", "a"], "kind": "module"},
            "10": {"crate_id": 0, "path": ["demo", "a", "Id"], "kind": "struct"},
        },
        "index": {
            "0": {"name": "demo", "span": span("src/lib.rs", 1, 2), "inner": {"module": {"items": [1, 2]}}},
            "1": {"name": "a", "span": span("src/a.rs", 1, 4), "inner": {"module": {"items": [10]}}},
            "2": {"name": "b", "span": span("src/b.rs", 1, 5), "inner": {"module": {"items": [40, 30]}}},
            "10": {"name": "Id", "span": span("src/a.rs", 1, 1), "inner": {"struct": {"impls": [11]}}},
            "11": {"name": null, "span": span("src/a.rs", 2, 4), "inner": {"impl": {
                "items": [12], "provided_trait_methods": [], "trait": null,
                "for": {"resolved_path": {"path": "Id", "id": 10, "args": null}},
                "is_synthetic": false, "blanket_impl": null}}},
            "12": {"name": "of", "span": span("src/a.rs", 3, 3), "inner": {"function": {"sig": {"inputs": [], "output": null}}}},
            "30": {"name": "User", "span": span("src/b.rs", 2, 2), "inner": {"struct": {"impls": [31]}}},
            "31": {"name": null, "span": span("src/b.rs", 3, 5), "inner": {"impl": {
                "items": [32], "provided_trait_methods": [], "trait": null,
                "for": {"resolved_path": {"path": "User", "id": 30, "args": null}},
                "is_synthetic": false, "blanket_impl": null}}},
            "32": {"name": "make", "span": span("src/b.rs", 4, 4), "inner": {"function": {"sig": {"inputs": [], "output": null}}}},
            "40": {"name": "shared", "span": span("src/b.rs", 1, 1), "inner": {"module": {"items": [41]}}},
            "41": {"name": null, "span": span("src/b.rs", 1, 1), "inner": {"use": {
                "source": "crate::a::*", "name": "a", "id": 1, "is_glob": true}}},
        },
    });
    let dir = demo.root.join("doc");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("demo.json"), serde_json::to_vec(&json).unwrap()).unwrap();
    let mut rustdoc = Rustdoc::default();
    rustdoc.load(&dir, "", &demo.root).unwrap();
    assert!(rustdoc.link(&index));
    let resolver = Resolver::new(&index, HashSet::new());
    let (file, found) = site(&index, "src/b.rs", "of", 0);
    assert_eq!(
        said(&index, rustdoc.site(&resolver, file, found, Mode::Unique)),
        ["src/a.rs::Id::of"]
    );
    // the parse alone reads a glob inside another module as nothing it can follow
    assert_eq!(said(&index, resolver.site(file, found, true, Mode::Unique)), ["External"]);
}
