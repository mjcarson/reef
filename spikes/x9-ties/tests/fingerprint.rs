//! X9's fingerprints and paths: what moves each fingerprint, and what leaves it alone

use x9_ties::items::{Item, Kind, items};
use x9_ties::paths::{matches, module_path, segments, split_link};

/// The item at a path in a text's items
///
/// # Arguments
///
/// * `text` - The file's text
/// * `path` - The item's path in it
fn item(text: &str, path: &str) -> Item {
    // the file must parse, and hold the item
    let found = items(text).expect("parses");
    found
        .into_iter()
        .find(|item| item.path == path)
        .unwrap_or_else(|| panic!("no {path}"))
}

/// Whitespace and comments, doc comments among them, move no fingerprint
#[test]
fn whitespace_and_comments_move_nothing() {
    let before = "/// Adds\npub fn add(a: u32, b: u32) -> u32 {\n    a + b\n}\n";
    let after = "/// Adds two numbers, now said at length\npub fn add(a: u32,   b: u32) -> u32 {\n    // the sum\n    a +\n        b\n}\n";
    // every fingerprint the same on both sides
    assert_eq!(item(before, "add").prints, item(after, "add").prints);
}

/// A fn's body moves its body fingerprint, never its signature
#[test]
fn a_body_edit_moves_only_the_body() {
    let before = "fn add(a: u32, b: u32) -> u32 { a + b }";
    let after = "fn add(a: u32, b: u32) -> u32 { b + a }";
    let (old, new) = (item(before, "add").prints, item(after, "add").prints);
    assert_ne!(old.body, new.body);
    assert_eq!(old.sig, new.sig);
    // and an argument moves both
    let wider = "fn add(a: u64, b: u32) -> u32 { a as u32 + b }";
    assert_ne!(old.sig, item(wider, "add").prints.sig);
}

/// A struct's fields are its signature, and `sig-pub` reads only its public ones
#[test]
fn a_field_moves_a_structs_signature() {
    let before = "pub struct Row { pub name: String, seq: u64 }";
    let public = "pub struct Row { pub name: String, pub version: u64, seq: u64 }";
    let private = "pub struct Row { pub name: String, seq: u64, hidden: bool }";
    let old = item(before, "Row").prints;
    assert_ne!(old.sig, item(public, "Row").prints.sig);
    assert_ne!(old.sig_pub, item(public, "Row").prints.sig_pub);
    // a private field moves the signature, but not the public one's
    assert_ne!(old.sig, item(private, "Row").prints.sig);
    assert_eq!(old.sig_pub, item(private, "Row").prints.sig_pub);
}

/// A trait's signature is its header and its members' signatures, not their default bodies
#[test]
fn a_traits_signature_is_its_members_signatures() {
    let before = "trait Grammar { fn name(&self) -> &str { \"rust\" } }";
    let body = "trait Grammar { fn name(&self) -> &str { \"go\" } }";
    let sig = "trait Grammar { fn name(&self) -> String { String::new() } }";
    let old = item(before, "Grammar").prints;
    assert_eq!(old.sig, item(body, "Grammar").prints.sig);
    assert_ne!(old.sig, item(sig, "Grammar").prints.sig);
}

/// A module's signature is what it makes public
#[test]
fn a_modules_signature_is_its_public_items() {
    let before = "mod m { pub fn a() {} fn b() {} }";
    let private = "mod m { pub fn a() {} fn b(x: u8) {} fn c() {} }";
    let public = "mod m { pub fn a(x: u8) {} fn b() {} }";
    let old = item(before, "m").prints;
    assert_eq!(old.sig, item(private, "m").prints.sig);
    assert_ne!(old.sig, item(public, "m").prints.sig);
    // and a file's own module the same, at the empty path
    assert_eq!(
        item("pub fn a() {}", "").prints.sig,
        item("pub fn a() {}\nfn z() {}", "").prints.sig
    );
    assert_eq!(item("pub fn a() {}", "").kind, Kind::File);
}

/// A constant's declaration leaves its value out, and its signature keeps it
#[test]
fn a_constants_value_is_left_out_of_its_declaration() {
    let before = "const SCHEMA_ID: u64 = 1;";
    let after = "const SCHEMA_ID: u64 = 2;";
    let (old, new) = (
        item(before, "SCHEMA_ID").prints,
        item(after, "SCHEMA_ID").prints,
    );
    assert_ne!(old.sig, new.sig);
    assert_eq!(old.decl, new.decl);
    assert_ne!(
        old.decl,
        item("const SCHEMA_ID: u32 = 1;", "SCHEMA_ID").prints.decl
    );
}

/// An enum's variants and a struct's fields each keep their own fingerprint
#[test]
fn a_member_keeps_its_own_fingerprint() {
    let before = "enum Edited { Promoted { plan: String }, Attached }";
    let after = "enum Edited { Promoted { plan: String }, Attached, Relisted }";
    let member = |text: &str, name: &str| {
        item(text, "Edited")
            .members
            .into_iter()
            .find(|(n, _)| n == name)
            .map(|(_, hash)| hash)
    };
    // a variant added beside it leaves it alone, and shows as one that came
    assert_eq!(member(before, "Promoted"), member(after, "Promoted"));
    assert_eq!(member(before, "Relisted"), None);
    assert!(member(after, "Relisted").is_some());
    assert_ne!(
        item(before, "Edited").prints.sig,
        item(after, "Edited").prints.sig
    );
}

/// Methods are named by their type, and a trait's by the trait too
#[test]
fn members_are_named_by_their_type_and_trait() {
    let text = "struct Rust;\nimpl Rust { fn new() -> Self { Rust } }\nimpl Grammar for Rust { fn items(&self) {} }\nmod tests { struct Fixture; }";
    let found = items(text).unwrap();
    let paths: Vec<&str> = found.iter().map(|item| item.path.as_str()).collect();
    for wanted in [
        "",
        "Rust",
        "Rust::new",
        "<Rust as Grammar>::items",
        "tests",
        "tests::Fixture",
    ] {
        assert!(paths.contains(&wanted), "{wanted} in {paths:?}");
    }
    // a trait's method is matched by its type and name, as a doc writes it
    let plain = found
        .iter()
        .find(|item| item.path == "<Rust as Grammar>::items")
        .unwrap();
    assert_eq!(plain.plain, "Rust::items");
}

/// A link splits into its file and its path, and a file's module path is found from its crate
#[test]
fn paths_resolve() {
    assert_eq!(
        split_link("crates/reef/src/outline/rust.rs::Rust::items"),
        ("crates/reef/src/outline/rust.rs", "Rust::items")
    );
    assert_eq!(
        split_link("central/reef-service/src/written.rs"),
        ("central/reef-service/src/written.rs", "")
    );
    assert_eq!(
        module_path("crates/reef", "reef", "crates/reef/src/outline/mod.rs"),
        ["reef", "outline"]
    );
    assert_eq!(
        module_path("crates/reef", "reef", "crates/reef/src/lib.rs"),
        ["reef"]
    );
    assert_eq!(
        module_path(
            "central/reef-service",
            "reef_service",
            "central/reef-service/tests/store.rs"
        ),
        ["store"]
    );
    assert_eq!(
        module_path(
            "central/reef-service",
            "reef_service",
            "central/reef-service/src/bin/reef-serve.rs"
        ),
        ["reef_serve"]
    );
    // `<T as Trait>::m` reads as `T::m`, and a name led by its crate skips the modules between
    assert_eq!(segments("<Rust as Grammar>::items"), ["Rust", "items"]);
    let full: Vec<String> = ["reef_model", "kind", "Kind"].map(String::from).to_vec();
    assert!(matches(&segments("reef_model::Kind"), &full));
    assert!(matches(&segments("kind::Kind"), &full));
    assert!(!matches(&segments("other::Kind"), &full));
}
