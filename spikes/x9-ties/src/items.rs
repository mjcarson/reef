//! A Rust file's items, each with the fingerprints a tie could watch
//!
//! The walk follows reef's outline (`crates/reef/src/outline/rust.rs`): types, traits, impl
//! blocks, inline modules and their members, never walking into a block or a token tree. Each
//! item is named by its path within its file, such as `tests::Fixture`, `Store::put` or
//! `<Rust as Grammar>::items`, and the file itself is an item with the empty path.
//!
//! Every fingerprint hashes the item's tokens as tree-sitter reads them, each leaf's kind and
//! text, with comments and doc comments dropped, so whitespace and comments never count:
//!
//! - **body**: every token of the item
//! - **signature**: its interface, as the design page has it: a fn's everything but its block, a
//!   type's whole definition, a trait's or an impl's header and its members' signatures, a
//!   module's public items' signatures
//! - **sig+attrs**: the signature with the outer attributes written above the item
//! - **sig-pub**: the signature with a struct's private fields dropped
//! - **decl**: the signature with a constant's or a static's value dropped, its value read as its
//!   body
//!
//! An enum's variants and a struct's named fields are fingerprinted one by one too, so a tie that
//! names one member can watch it alone.

use std::collections::HashMap;
use std::hash::{DefaultHasher, Hasher};
use tree_sitter::{Node, Parser};

/// What kind of item a tie names
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, serde::Serialize, serde::Deserialize,
)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    /// A function or method
    Fn,
    /// A struct
    Struct,
    /// An enum
    Enum,
    /// A union
    Union,
    /// A trait
    Trait,
    /// An impl block
    Impl,
    /// An inline module
    Mod,
    /// A whole file, as its module
    File,
    /// A constant
    Const,
    /// A static
    Static,
    /// A type alias or an associated type
    Type,
    /// A `macro_rules!` definition
    Macro,
}

impl Kind {
    /// The kind's name, as the reports print it
    pub fn name(self) -> &'static str {
        match self {
            Kind::Fn => "fn",
            Kind::Struct => "struct",
            Kind::Enum => "enum",
            Kind::Union => "union",
            Kind::Trait => "trait",
            Kind::Impl => "impl",
            Kind::Mod => "mod",
            Kind::File => "file",
            Kind::Const => "const",
            Kind::Static => "static",
            Kind::Type => "type",
            Kind::Macro => "macro",
        }
    }
}

/// The fingerprints of one item
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Prints {
    /// Every token of the item
    pub body: u64,
    /// Its interface
    pub sig: u64,
    /// Its interface with its outer attributes
    pub sig_attrs: u64,
    /// Its interface with a struct's private fields dropped
    pub sig_pub: u64,
    /// Its interface with a constant's or a static's value dropped
    pub decl: u64,
}

/// One item of a file
#[derive(Debug, Clone)]
pub struct Item {
    /// What kind of item it is
    pub kind: Kind,
    /// Its path within its file, a trait's method on a type as `<T as Trait>::m`, and a second
    /// item of the same path suffixed `#1`
    pub path: String,
    /// Its path with no trait, `T::m`, as a doc most often writes it
    pub plain: String,
    /// Its last name, such as `m`
    pub name: String,
    /// The 1-based lines it spans, its attributes and the comments above it included
    pub lines: (u32, u32),
    /// Its fingerprints
    pub prints: Prints,
    /// Each of an enum's variants or a struct's named fields, by name, with the hash of its tokens
    pub members: Vec<(String, u64)>,
}

/// Every item of a file, the file's own module first, or `None` if it doesn't parse cleanly
///
/// # Arguments
///
/// * `text` - The file's text
pub fn items(text: &str) -> Option<Vec<Item>> {
    // a parser for Rust, which only fails on a grammar whose ABI the runtime can't read
    let mut parser = Parser::new();
    parser
        .set_language(&tree_sitter_rust::LANGUAGE.into())
        .ok()?;
    let tree = parser.parse(text, None)?;
    let root = tree.root_node();
    // an error anywhere leaves the file unread, as the outline does
    if root.has_error() {
        return None;
    }
    let src = text.as_bytes();
    // the file itself is a module, its interface its public items'
    let lines = text.lines().count().max(1) as u32;
    let body = hash_tokens(root, src, &|_| false);
    let sig = module_sig(root, src);
    let mut found = vec![Item {
        kind: Kind::File,
        path: String::new(),
        plain: String::new(),
        name: String::new(),
        lines: (1, lines),
        prints: Prints {
            body,
            sig,
            sig_attrs: sig,
            sig_pub: sig,
            decl: sig,
        },
        members: Vec::new(),
    }];
    let top = Scope::default();
    walk(root, src, &top, &mut found);
    // a second item at the same path is told apart by its order
    let mut seen: HashMap<String, u32> = HashMap::new();
    for item in found.iter_mut() {
        let count = seen.entry(item.path.clone()).or_default();
        if *count > 0 {
            item.path = format!("{}#{count}", item.path);
            item.plain = format!("{}#{count}", item.plain);
        }
        *count += 1;
    }
    Some(found)
}

/// Where in a file the items being walked are
#[derive(Default, Clone)]
struct Scope {
    /// The inline modules they are in, such as `tests` or `a::b`
    module: Option<String>,
    /// The type or trait that owns them, qualified by its module
    owner: Option<String>,
    /// The trait the impl block they are in implements, as written
    via: Option<String>,
}

impl Scope {
    /// A name as it is written in this scope's module: `Fixture` in `tests` is `tests::Fixture`
    ///
    /// # Arguments
    ///
    /// * `name` - The name
    fn qualify(&self, name: &str) -> String {
        match &self.module {
            Some(module) => format!("{module}::{name}"),
            None => name.to_string(),
        }
    }

    /// A member's path and plain path: `<T as Trait>::m` and `T::m` in a trait's impl, `T::m`
    /// in an inherent impl or a trait, and the qualified name outside either
    ///
    /// # Arguments
    ///
    /// * `name` - The member's name
    fn member(&self, name: &str) -> (String, String) {
        match (&self.owner, &self.via) {
            (Some(owner), Some(via)) => (
                format!("<{owner} as {via}>::{name}"),
                format!("{owner}::{name}"),
            ),
            (Some(owner), None) => {
                let path = format!("{owner}::{name}");
                (path.clone(), path)
            }
            (None, _) => {
                let path = self.qualify(name);
                (path.clone(), path)
            }
        }
    }
}

/// A node's text, its runs of whitespace made single spaces
///
/// # Arguments
///
/// * `node` - The node
/// * `src` - The file's bytes
fn text(node: Node, src: &[u8]) -> String {
    let raw = node.utf8_text(src).unwrap_or_default();
    raw.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The text of a node's field, if it has one
///
/// # Arguments
///
/// * `node` - The node
/// * `name` - The field's name
/// * `src` - The file's bytes
fn field(node: Node, name: &str, src: &[u8]) -> Option<String> {
    node.child_by_field_name(name).map(|child| text(child, src))
}

/// The name of the type an impl block is for: its last name, without generics or references
///
/// # Arguments
///
/// * `node` - The `type` field's node
/// * `src` - The file's bytes
fn type_name(node: Node, src: &[u8]) -> String {
    // the field that holds the type's name within a wrapping type
    let inner = match node.kind() {
        "generic_type" | "reference_type" | "pointer_type" => node.child_by_field_name("type"),
        "scoped_type_identifier" | "scoped_identifier" => node.child_by_field_name("name"),
        _ => None,
    };
    match inner {
        Some(inner) => type_name(inner, src),
        None => text(node, src),
    }
}

/// Whether a node is a comment, a doc comment included
///
/// # Arguments
///
/// * `node` - The node
fn is_comment(node: Node) -> bool {
    matches!(node.kind(), "line_comment" | "block_comment")
}

/// Whether a node has a visibility modifier, such as `pub` or `pub(crate)`
///
/// # Arguments
///
/// * `node` - The node
fn is_public(node: Node) -> bool {
    let mut cursor = node.walk();
    let public = node
        .children(&mut cursor)
        .any(|child| child.kind() == "visibility_modifier");
    public
}

/// Feeds a node's tokens to a hasher, each leaf's kind and text, skipping comments and any
/// subtree `skip` names
///
/// # Arguments
///
/// * `node` - The node
/// * `src` - The file's bytes
/// * `skip` - Whether to leave out a subtree
/// * `hasher` - The hasher
fn feed(node: Node, src: &[u8], skip: &dyn Fn(Node) -> bool, hasher: &mut DefaultHasher) {
    // comments never count, nor what the caller leaves out
    if is_comment(node) || skip(node) {
        return;
    }
    if node.child_count() == 0 {
        // a leaf: its kind tells `fn` from an identifier named `fn`, its text the rest
        hasher.write(node.kind().as_bytes());
        hasher.write_u8(0xff);
        hasher.write(node.utf8_text(src).unwrap_or_default().as_bytes());
        hasher.write_u8(0xfe);
        return;
    }
    // a branch is its children's tokens, in order
    let mut cursor = node.walk();
    for child in node.children(&mut cursor) {
        feed(child, src, skip, hasher);
    }
}

/// The hash of a node's tokens, skipping comments and any subtree `skip` names
///
/// # Arguments
///
/// * `node` - The node
/// * `src` - The file's bytes
/// * `skip` - Whether to leave out a subtree
fn hash_tokens(node: Node, src: &[u8], skip: &dyn Fn(Node) -> bool) -> u64 {
    let mut hasher = DefaultHasher::new();
    feed(node, src, skip, &mut hasher);
    hasher.finish()
}

/// Feeds an item's signature to a hasher, as its kind defines it
///
/// # Arguments
///
/// * `node` - The item's node
/// * `src` - The file's bytes
/// * `public_fields` - Whether a struct's private fields are dropped
/// * `hasher` - The hasher
fn feed_sig(node: Node, src: &[u8], public_fields: bool, hasher: &mut DefaultHasher) {
    match node.kind() {
        // a fn's everything but its block
        "function_item" | "function_signature_item" => {
            let body = node.child_by_field_name("body").map(|body| body.id());
            feed(node, src, &|n| Some(n.id()) == body, hasher);
        }
        // a struct's header and its public fields alone, if asked, so no comma of a private
        // field is left behind
        "struct_item" if public_fields => {
            let body = node
                .child_by_field_name("body")
                .filter(|body| body.kind() == "field_declaration_list");
            let body_id = body.map(|body| body.id());
            feed(node, src, &|n| Some(n.id()) == body_id, hasher);
            if let Some(body) = body {
                let mut cursor = body.walk();
                for field in body.named_children(&mut cursor) {
                    if field.kind() == "field_declaration" && is_public(field) {
                        feed(field, src, &|_| false, hasher);
                    }
                }
            }
        }
        // a trait's or an impl's header, then each member's signature
        "trait_item" | "impl_item" => {
            let body = node.child_by_field_name("body");
            let body_id = body.map(|body| body.id());
            feed(node, src, &|n| Some(n.id()) == body_id, hasher);
            if let Some(body) = body {
                let mut cursor = body.walk();
                for member in body.named_children(&mut cursor) {
                    if !is_comment(member) && member.kind() != "attribute_item" {
                        feed_sig(member, src, public_fields, hasher);
                    }
                }
            }
        }
        // an inline module's public items
        "mod_item" => {
            if let Some(body) = node.child_by_field_name("body") {
                hasher.write(field(node, "name", src).unwrap_or_default().as_bytes());
                hasher.write_u64(module_sig(body, src));
            } else {
                feed(node, src, &|_| false, hasher);
            }
        }
        // a type's, a constant's or a macro's whole definition
        _ => feed(node, src, &|_| false, hasher),
    }
}

/// The signature of an item's node
///
/// # Arguments
///
/// * `node` - The item's node
/// * `src` - The file's bytes
/// * `public_fields` - Whether a struct's private fields are dropped
fn sig(node: Node, src: &[u8], public_fields: bool) -> u64 {
    let mut hasher = DefaultHasher::new();
    feed_sig(node, src, public_fields, &mut hasher);
    hasher.finish()
}

/// A module's interface: the signature of each item it makes public, its `pub use` lines, and
/// each impl block's header with its public members' signatures
///
/// # Arguments
///
/// * `container` - The file's root or an inline module's body
/// * `src` - The file's bytes
fn module_sig(container: Node, src: &[u8]) -> u64 {
    let mut hasher = DefaultHasher::new();
    let mut cursor = container.walk();
    for node in container.named_children(&mut cursor) {
        if node.kind() == "impl_item" {
            // an impl's header, and what it makes public
            let body = node.child_by_field_name("body");
            let body_id = body.map(|body| body.id());
            feed(node, src, &|n| Some(n.id()) == body_id, &mut hasher);
            if let Some(body) = body {
                let mut inner = body.walk();
                for member in body.named_children(&mut inner) {
                    if is_public(member) {
                        feed_sig(member, src, false, &mut hasher);
                    }
                }
            }
        } else if is_public(node) {
            // a public item's own signature, or a `pub use` line whole
            feed_sig(node, src, false, &mut hasher);
        }
    }
    hasher.finish()
}

/// The outer attributes written above an item, nearest last
///
/// # Arguments
///
/// * `node` - The item's node
fn attributes(node: Node) -> Vec<Node> {
    let mut found = Vec::new();
    let mut current = node;
    // attributes and doc comments above the item belong to it; a plain node ends the run
    while let Some(above) = current.prev_named_sibling() {
        if above.kind() == "attribute_item" {
            found.push(above);
        } else if !is_comment(above) {
            break;
        }
        current = above;
    }
    found.reverse();
    found
}

/// The first line of what is written for an item, 0-based: its attributes and doc comments,
/// and the plain comments directly above it, as reef's outline takes them
///
/// # Arguments
///
/// * `node` - The item's node
fn start_row(node: Node) -> usize {
    let mut start = node.start_position().row;
    let mut current = node;
    while let Some(above) = current.prev_named_sibling() {
        let doc = is_comment(above) && above.child_by_field_name("outer").is_some();
        // a plain comment is the item's only with no blank line under it
        let glued = is_comment(above) && above.end_position().row + 1 >= start;
        if above.kind() != "attribute_item" && !doc && !glued {
            break;
        }
        start = above.start_position().row;
        current = above;
    }
    start
}

/// The members of a type's node, by name, each with the hash of its tokens: an enum's variants or
/// a struct's named fields
///
/// # Arguments
///
/// * `node` - The type's node
/// * `src` - The file's bytes
fn members(node: Node, src: &[u8]) -> Vec<(String, u64)> {
    // only an enum's or a struct's body holds members
    let Some(body) = node.child_by_field_name("body") else {
        return Vec::new();
    };
    let mut found = Vec::new();
    let mut cursor = body.walk();
    for member in body.named_children(&mut cursor) {
        if matches!(member.kind(), "enum_variant" | "field_declaration")
            && let Some(name) = field(member, "name", src)
        {
            found.push((name, hash_tokens(member, src, &|_| false)));
        }
    }
    found
}

/// Adds an item found in a scope, its fingerprints taken from its node
///
/// # Arguments
///
/// * `found` - The items found so far
/// * `kind` - Its kind
/// * `path` - Its path within its file
/// * `plain` - Its path with no trait
/// * `name` - Its last name
/// * `node` - The item's node
/// * `src` - The file's bytes
fn push(
    found: &mut Vec<Item>,
    kind: Kind,
    (path, plain): (String, String),
    name: String,
    node: Node,
    src: &[u8],
) {
    // the signature, then with the attributes above it fed first
    let signature = sig(node, src, false);
    let mut with_attrs = DefaultHasher::new();
    for attr in attributes(node) {
        feed(attr, src, &|_| false, &mut with_attrs);
    }
    with_attrs.write_u64(signature);
    // a constant's or a static's declaration without its value
    let decl = match node.kind() {
        "const_item" | "static_item" => {
            let value = node.child_by_field_name("value").map(|value| value.id());
            hash_tokens(node, src, &|n| Some(n.id()) == value)
        }
        _ => signature,
    };
    found.push(Item {
        kind,
        path,
        plain,
        name,
        lines: (
            start_row(node) as u32 + 1,
            node.end_position().row as u32 + 1,
        ),
        prints: Prints {
            body: hash_tokens(node, src, &|_| false),
            sig: signature,
            sig_attrs: with_attrs.finish(),
            sig_pub: sig(node, src, true),
            decl,
        },
        members: members(node, src),
    });
}

/// Walks the items of a file, a module's body, an impl block's or a trait's
///
/// # Arguments
///
/// * `container` - The node whose children are items
/// * `src` - The file's bytes
/// * `scope` - Where the items are
/// * `found` - The items found so far
fn walk(container: Node, src: &[u8], scope: &Scope, found: &mut Vec<Item>) {
    let mut cursor = container.walk();
    for node in container.named_children(&mut cursor) {
        let name = field(node, "name", src).unwrap_or_default();
        match node.kind() {
            // a type is named after the module it is in
            "struct_item" | "enum_item" | "union_item" => {
                let kind = match node.kind() {
                    "struct_item" => Kind::Struct,
                    "enum_item" => Kind::Enum,
                    _ => Kind::Union,
                };
                let path = scope.qualify(&name);
                push(found, kind, (path.clone(), path), name, node, src);
            }
            // a trait owns what its body declares
            "trait_item" => {
                let path = scope.qualify(&name);
                push(
                    found,
                    Kind::Trait,
                    (path.clone(), path.clone()),
                    name,
                    node,
                    src,
                );
                if let Some(body) = node.child_by_field_name("body") {
                    let inner = Scope {
                        module: scope.module.clone(),
                        owner: Some(path),
                        via: None,
                    };
                    walk(body, src, &inner, found);
                }
            }
            // an impl block is its type's, and so are its members, with the trait it implements
            "impl_item" => {
                let Some(ty) = node.child_by_field_name("type") else {
                    continue;
                };
                let owner = scope.qualify(&type_name(ty, src));
                let via = field(node, "trait", src);
                let path = match &via {
                    Some(via) => format!("impl {via} for {owner}"),
                    None => format!("impl {owner}"),
                };
                push(
                    found,
                    Kind::Impl,
                    (path.clone(), path),
                    owner.clone(),
                    node,
                    src,
                );
                if let Some(body) = node.child_by_field_name("body") {
                    let inner = Scope {
                        module: scope.module.clone(),
                        owner: Some(owner),
                        via,
                    };
                    walk(body, src, &inner, found);
                }
            }
            // an inline module names the items inside it
            "mod_item" => {
                // `mod foo;` is a line of its file, not an item
                let Some(body) = node.child_by_field_name("body") else {
                    continue;
                };
                let module = scope.qualify(&name);
                push(
                    found,
                    Kind::Mod,
                    (module.clone(), module.clone()),
                    name,
                    node,
                    src,
                );
                let inner = Scope {
                    module: Some(module),
                    owner: None,
                    via: None,
                };
                walk(body, src, &inner, found);
            }
            // functions, constants, statics, types and macros go to whatever owns the scope
            "function_item" | "function_signature_item" => {
                push(found, Kind::Fn, scope.member(&name), name, node, src);
            }
            "const_item" => push(found, Kind::Const, scope.member(&name), name, node, src),
            "static_item" => push(found, Kind::Static, scope.member(&name), name, node, src),
            "type_item" | "associated_type" => {
                push(found, Kind::Type, scope.member(&name), name, node, src);
            }
            "macro_definition" => push(found, Kind::Macro, scope.member(&name), name, node, src),
            // imports, macro calls, inner attributes and the rest are the file's other lines
            _ => {}
        }
    }
}
