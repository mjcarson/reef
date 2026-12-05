//! A Rust file's items for a commit's code (C186): every item, each enum variant and named field
//! among them, named in its file and fingerprinted as X9 chose
//!
//! - **Named as a link names them.** A type is named after the inline modules it is in, such as
//!   `tests::Fixture`, a member after its type, `Rust::new`, or its type and trait, as
//!   `<Rust as Grammar>::items`, an impl block as `impl Grammar for Rust`, and a variant or a field
//!   as `Edited::Promoted`. The file's own module is an item with an empty name. A name the file
//!   repeats, as two `cfg`s of one fn do, ends with `#2`, `#3` and so on.
//! - **Tokens, not text.** A fingerprint hashes each leaf's kind and text as tree-sitter reads
//!   them, so whitespace and formatting never count, and comments, doc comments and attributes
//!   are dropped wherever they are.
//! - **The signature is the interface**: a fn's all but its block, a struct's head and public
//!   fields, an enum's or a union's whole definition, a constant's or a static's name and type, a
//!   trait's or an impl's head and its members' signatures, and a module's public items'
//!   signatures. The body is every token.
//! - **A member alone.** Each variant and named field is an item of its own, its signature and
//!   its body both its every token, so a tie that names one isn't moved by its siblings.
//! - **Stable across builds.** The hash is the first 8 bytes of a SHA-256, so what one machine
//!   ingests compares with what another stamps.
//!
//! Macro calls where an item goes are left out: they name nothing a link could.

use super::{field, is_comment, last_row, start_row, type_name};
use reef_api::code::{CodeItem, Fingerprint, Param, Signature};
use reef_api::outline::{ItemKind, Span};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use tree_sitter::{Node, Parser, Tree};

/// Every item of a Rust file for a commit's code, in the order they are written, each type's
/// members after it, or `None` if the file holds a syntax error
///
/// # Arguments
///
/// * `text` - The file's text
pub fn code(text: &str) -> Option<Vec<CodeItem>> {
    // the file parsed, then its items alone
    let tree = parse(text)?;
    Some(items_of(tree.root_node(), text, true).items)
}

/// Parses a Rust file, or `None` if it holds a syntax error
///
/// # Arguments
///
/// * `text` - The file's text
pub(super) fn parse(text: &str) -> Option<Tree> {
    // a parser for Rust, which only fails on a grammar whose ABI the runtime can't read
    let mut parser = Parser::new();
    parser
        .set_language(&tree_sitter_rust::LANGUAGE.into())
        .ok()?;
    let tree = parser.parse(text, None)?;
    // an error anywhere, or a node tree-sitter had to make up, leaves the file unread
    if tree.root_node().has_error() {
        return None;
    }
    Some(tree)
}

/// A file's items as the walk finds them, with the id of each one's node in the tree, so a walk
/// of the same tree for its facts (C192) tells which of its nodes are these items
pub(super) struct Items {
    /// The items, in the order they are written, each type's members after it
    pub items: Vec<CodeItem>,
    /// Each item's node's id in the tree, the file's own module's being the root's
    pub ids: Vec<usize>,
    /// Whether items are fingerprinted and fns' signatures read, which facts alone never need
    prints: bool,
}

impl Items {
    /// Adds an item, found at a node
    ///
    /// # Arguments
    ///
    /// * `item` - The item
    /// * `node` - The node it was found at
    fn push(&mut self, item: CodeItem, node: Node) {
        self.items.push(item);
        self.ids.push(node.id());
    }

    /// A fingerprint taken, or zero where items aren't fingerprinted
    ///
    /// # Arguments
    ///
    /// * `take` - Takes the fingerprint
    fn print(&self, take: impl FnOnce() -> Fingerprint) -> Fingerprint {
        if self.prints { take() } else { Fingerprint(0) }
    }

    /// A fn's signature read, or `None` where items aren't fingerprinted (C204)
    ///
    /// # Arguments
    ///
    /// * `read` - Reads the signature
    fn signed(&self, read: impl FnOnce() -> Signature) -> Option<Signature> {
        self.prints.then(read)
    }
}

/// Every item of a parsed Rust file, in the order they are written, each type's members after
/// it, with each one's node's id
///
/// # Arguments
///
/// * `root` - The file's root node
/// * `text` - The file's text
/// * `prints` - Whether to fingerprint them, or leave each fingerprint zero
pub(super) fn items_of(root: Node, text: &str, prints: bool) -> Items {
    let src = text.as_bytes();
    // the file's own module first, its whole text its lines
    let mut found = Items {
        items: Vec::new(),
        ids: Vec::new(),
        prints,
    };
    found.push(
        CodeItem {
            name: String::new(),
            kind: ItemKind::Mod,
            owner: None,
            via: None,
            span: Span {
                start: 1,
                end: text.lines().count().max(1) as u32,
            },
            sig: found.print(|| module_sig(root, src)),
            body: found.print(|| tokens(root, src, &|_| false)),
            signature: None,
        },
        root,
    );
    // then every item in it
    walk(root, src, &Scope::default(), &mut found);
    // a name the file repeats is told apart by its place among the items of that name
    let mut seen: HashMap<String, u32> = HashMap::new();
    for item in &mut found.items {
        let count = seen.entry(item.name.clone()).or_default();
        *count += 1;
        if *count > 1 {
            item.name = format!("{}#{count}", item.name);
        }
    }
    found
}

/// A fingerprint being taken: a SHA-256 of what is fed to it
struct Prints(Sha256);

impl Prints {
    /// Starts a fingerprint
    fn new() -> Self {
        Prints(Sha256::new())
    }

    /// Feeds one token: its kind, which tells `fn` from an identifier named `fn`, then its text
    ///
    /// # Arguments
    ///
    /// * `kind` - The token's kind, as tree-sitter names it
    /// * `text` - The token's text
    fn token(&mut self, kind: &str, text: &[u8]) {
        self.0.update(kind.as_bytes());
        self.0.update([0xff]);
        self.0.update(text);
        self.0.update([0xfe]);
    }

    /// Feeds another fingerprint whole, as a module's is fed into its parent's
    ///
    /// # Arguments
    ///
    /// * `print` - The fingerprint
    fn print(&mut self, print: Fingerprint) {
        self.0.update(print.0.to_be_bytes());
    }

    /// The fingerprint: the hash's first 8 bytes
    fn finish(self) -> Fingerprint {
        let digest = self.0.finalize();
        let mut first = [0u8; 8];
        first.copy_from_slice(&digest[..8]);
        Fingerprint(u64::from_be_bytes(first))
    }
}

/// Whether a node is never fed to a fingerprint: a comment, a doc comment, or an attribute
///
/// # Arguments
///
/// * `node` - The node
fn dropped(node: Node) -> bool {
    is_comment(node) || matches!(node.kind(), "attribute_item" | "inner_attribute_item")
}

/// Whether a node has a visibility modifier, such as `pub` or `pub(crate)`
///
/// # Arguments
///
/// * `node` - The node
fn is_public(node: Node) -> bool {
    let mut cursor = node.walk();
    node.children(&mut cursor)
        .any(|child| child.kind() == "visibility_modifier")
}

/// Feeds a node's tokens, in order, leaving out what is dropped and any subtree `skip` names
///
/// # Arguments
///
/// * `node` - The node
/// * `src` - The file's bytes
/// * `skip` - Whether to leave out a subtree
/// * `prints` - The fingerprint being taken
fn feed(node: Node, src: &[u8], skip: &dyn Fn(Node) -> bool, prints: &mut Prints) {
    // comments and attributes never count, nor what the caller leaves out
    if dropped(node) || skip(node) {
        return;
    }
    // a leaf is a token
    if node.child_count() == 0 {
        prints.token(
            node.kind(),
            node.utf8_text(src).unwrap_or_default().as_bytes(),
        );
        return;
    }
    // a branch is its children's tokens, in order
    let mut cursor = node.walk();
    for child in node.children(&mut cursor) {
        feed(child, src, skip, prints);
    }
}

/// The fingerprint of a node's tokens, leaving out what is dropped and any subtree `skip` names
///
/// # Arguments
///
/// * `node` - The node
/// * `src` - The file's bytes
/// * `skip` - Whether to leave out a subtree
fn tokens(node: Node, src: &[u8], skip: &dyn Fn(Node) -> bool) -> Fingerprint {
    let mut prints = Prints::new();
    feed(node, src, skip, &mut prints);
    prints.finish()
}

/// Feeds a node's tokens but those of one of its fields
///
/// # Arguments
///
/// * `node` - The node
/// * `src` - The file's bytes
/// * `without` - The field to leave out, such as a fn's `body`
/// * `prints` - The fingerprint being taken
fn feed_without(node: Node, src: &[u8], without: &str, prints: &mut Prints) {
    let left = node.child_by_field_name(without).map(|child| child.id());
    feed(node, src, &|child| Some(child.id()) == left, prints);
}

/// Feeds an item's signature, as its kind defines it
///
/// # Arguments
///
/// * `node` - The item's node
/// * `src` - The file's bytes
/// * `prints` - The fingerprint being taken
fn feed_sig(node: Node, src: &[u8], prints: &mut Prints) {
    match node.kind() {
        // a fn's everything but its block
        "function_item" | "function_signature_item" => feed_without(node, src, "body", prints),
        // a constant's or a static's name and type, its value being its body
        "const_item" | "static_item" => feed_without(node, src, "value", prints),
        // a struct's head and its public fields, so no private field moves it
        "struct_item" => {
            let fields = node
                .child_by_field_name("body")
                .filter(|body| body.kind() == "field_declaration_list");
            match fields {
                Some(fields) => {
                    feed_without(node, src, "body", prints);
                    let mut cursor = fields.walk();
                    for field in fields.named_children(&mut cursor) {
                        if field.kind() == "field_declaration" && is_public(field) {
                            feed(field, src, &|_| false, prints);
                        }
                    }
                }
                // a unit or a tuple struct is its whole definition
                None => feed(node, src, &|_| false, prints),
            }
        }
        // a trait's or an impl's head, then each member's signature
        "trait_item" | "impl_item" => {
            feed_without(node, src, "body", prints);
            if let Some(body) = node.child_by_field_name("body") {
                let mut cursor = body.walk();
                for member in body.named_children(&mut cursor) {
                    if !dropped(member) {
                        feed_sig(member, src, prints);
                    }
                }
            }
        }
        // an inline module's name and what it makes public, or `mod foo;` whole
        "mod_item" => match node.child_by_field_name("body") {
            Some(body) => {
                feed_without(node, src, "body", prints);
                prints.print(module_sig(body, src));
            }
            None => feed(node, src, &|_| false, prints),
        },
        // an enum's, a union's, a type alias's or a macro's whole definition, and a `use` whole
        _ => feed(node, src, &|_| false, prints),
    }
}

/// The fingerprint of an item's signature
///
/// # Arguments
///
/// * `node` - The item's node
/// * `src` - The file's bytes
fn sig(node: Node, src: &[u8]) -> Fingerprint {
    let mut prints = Prints::new();
    feed_sig(node, src, &mut prints);
    prints.finish()
}

/// A module's interface: each item it makes public, by its signature, its `pub use` and
/// `pub mod` lines, and each impl block's head with its public members' signatures
///
/// # Arguments
///
/// * `container` - The file's root, or an inline module's body
/// * `src` - The file's bytes
fn module_sig(container: Node, src: &[u8]) -> Fingerprint {
    let mut prints = Prints::new();
    let mut cursor = container.walk();
    for node in container.named_children(&mut cursor) {
        if node.kind() == "impl_item" {
            // an impl's head, and the members it makes public; a trait's impl its head alone
            feed_without(node, src, "body", &mut prints);
            if let Some(body) = node.child_by_field_name("body") {
                let mut inner = body.walk();
                for member in body.named_children(&mut inner) {
                    if !dropped(member) && is_public(member) {
                        feed_sig(member, src, &mut prints);
                    }
                }
            }
        } else if !dropped(node) && is_public(node) {
            // a public item's own signature
            feed_sig(node, src, &mut prints);
        }
    }
    prints.finish()
}

/// Where in a file the items being walked are
#[derive(Default)]
struct Scope {
    /// The inline module they are in, such as `tests` or `a::b`
    module: Option<String>,
    /// The type or trait whose body they are in, after its module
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

    /// A member's name: `<T as Trait>::m` in a trait's impl, `T::m` in an inherent impl or a
    /// trait, and the qualified name outside either
    ///
    /// # Arguments
    ///
    /// * `name` - The member's own name
    fn member(&self, name: &str) -> String {
        match (&self.owner, &self.via) {
            (Some(owner), Some(via)) => format!("<{owner} as {via}>::{name}"),
            (Some(owner), None) => format!("{owner}::{name}"),
            (None, _) => self.qualify(name),
        }
    }

    /// What owns a member: its type or trait, else its inline module
    fn owner(&self) -> Option<String> {
        self.owner.clone().or_else(|| self.module.clone())
    }
}

/// Adds an item, its span and fingerprints taken from its node, and a fn's signature (C204)
///
/// # Arguments
///
/// * `found` - The items found so far
/// * `kind` - Its kind
/// * `name` - Its name in its file
/// * `(owner, via)` - What it is a member of, and the trait the impl it sits in implements
/// * `node` - The item's node
/// * `src` - The file's bytes
fn push(
    found: &mut Items,
    kind: ItemKind,
    name: String,
    (owner, via): (Option<String>, Option<String>),
    node: Node,
    src: &[u8],
) {
    found.push(
        CodeItem {
            name,
            kind,
            owner,
            via,
            span: span(node),
            sig: found.print(|| sig(node, src)),
            body: found.print(|| tokens(node, src, &|_| false)),
            signature: match kind {
                ItemKind::Fn => found.signed(|| signature(node, src)),
                _ => None,
            },
        },
        node,
    );
}

/// The span of a node, what is written above it included, as 1-based lines
///
/// # Arguments
///
/// * `node` - The node
fn span(node: Node) -> Span {
    Span {
        start: start_row(node) as u32 + 1,
        end: last_row(node) as u32 + 1,
    }
}

/// A fn's signature as it is written (C204): its qualifiers, its params in order, attributes
/// and comments among them left out, and its return type, each type on one line
///
/// # Arguments
///
/// * `node` - The fn's node, a `function_item` or a `function_signature_item`
/// * `src` - The file's bytes
fn signature(node: Node, src: &[u8]) -> Signature {
    let mut signature = Signature::default();
    // its qualifiers, each a token among its modifiers
    let mut cursor = node.walk();
    for child in node.children(&mut cursor) {
        if child.kind() != "function_modifiers" {
            continue;
        }
        let mut inner = child.walk();
        for modifier in child.children(&mut inner) {
            match modifier.kind() {
                "async" => signature.is_async = true,
                "const" => signature.is_const = true,
                "unsafe" => signature.is_unsafe = true,
                _ => {}
            }
        }
    }
    // its params in order
    if let Some(params) = node.child_by_field_name("parameters") {
        let mut cursor = params.walk();
        signature.params = params
            .named_children(&mut cursor)
            .filter_map(|param| param_of(param, src))
            .collect();
    }
    // and what it returns, if it writes it
    signature.returns = node
        .child_by_field_name("return_type")
        .map(|ret| written(ret, src));
    signature
}

/// One param of a fn as it is written, or `None` for an attribute or a comment among them
///
/// # Arguments
///
/// * `param` - A named child of the fn's `parameters`
/// * `src` - The file's bytes
fn param_of(param: Node, src: &[u8]) -> Option<Param> {
    // an attribute or a comment is no param
    if dropped(param) {
        return None;
    }
    let param = match param.kind() {
        // `self`, `&'a mut self` and the like are a pattern alone
        "self_parameter" => Param {
            pattern: written(param, src),
            ty: None,
        },
        // a pattern and its type, the pattern read from the param's start so a `mut` stays
        "parameter" => {
            let end = param
                .child_by_field_name("pattern")
                .map_or(param.start_byte(), |pattern| pattern.end_byte());
            let pattern = std::str::from_utf8(&src[param.start_byte()..end]).unwrap_or_default();
            Param {
                pattern: one_line(pattern),
                ty: param.child_by_field_name("type").map(|ty| written(ty, src)),
            }
        }
        // a C variadic's `...`, named or not
        "variadic_parameter" => Param {
            pattern: param
                .child_by_field_name("pattern")
                .map(|pattern| written(pattern, src))
                .unwrap_or_default(),
            ty: Some("...".to_string()),
        },
        // an edition-2015 trait fn's bare type
        _ => Param {
            pattern: String::new(),
            ty: Some(written(param, src)),
        },
    };
    Some(param)
}

/// A node's text as it is written, on one line
///
/// # Arguments
///
/// * `node` - The node
/// * `src` - The file's bytes
fn written(node: Node, src: &[u8]) -> String {
    one_line(node.utf8_text(src).unwrap_or_default())
}

/// Text on one line: each run of whitespace one space, none just inside a bracket, and a comma
/// a line break left before a closing bracket dropped, so a type rustfmt broke over lines reads
/// as it would on one, while `(u8,)` keeps its comma
///
/// # Arguments
///
/// * `text` - The text
fn one_line(text: &str) -> String {
    let mut line = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if !c.is_whitespace() {
            line.push(c);
            continue;
        }
        // the whole run of whitespace, and whether it breaks a line
        let mut broke = c == '\n';
        while let Some(next) = chars.next_if(|next| next.is_whitespace()) {
            broke |= next == '\n';
        }
        let next = chars.peek().copied();
        let closes = matches!(next, Some(')' | '>' | ']'));
        // a trailing comma left by a line break goes with it
        if closes && broke && line.ends_with(',') {
            line.pop();
        }
        // and a space is kept only between two words, not inside a bracket nor at either end
        let opened = line.is_empty() || line.ends_with(['(', '<', '[']);
        if !(opened || closes || next.is_none()) {
            line.push(' ');
        }
    }
    line
}

/// Adds each variant of an enum, or each named field of a struct or a union, as an item of its
/// own, its signature and its body both its every token
///
/// # Arguments
///
/// * `found` - The items found so far
/// * `owner` - The type's name in its file
/// * `node` - The type's node
/// * `src` - The file's bytes
fn members(found: &mut Items, owner: &str, node: Node, src: &[u8]) {
    // only a body of variants or of named fields holds members
    let Some(body) = node.child_by_field_name("body") else {
        return;
    };
    let mut cursor = body.walk();
    for member in body.named_children(&mut cursor) {
        let kind = match member.kind() {
            "enum_variant" => ItemKind::Variant,
            "field_declaration" => ItemKind::Field,
            _ => continue,
        };
        let Some(name) = field(member, "name", src) else {
            continue;
        };
        let every = found.print(|| tokens(member, src, &|_| false));
        found.push(
            CodeItem {
                name: format!("{owner}::{name}"),
                kind,
                owner: Some(owner.to_string()),
                via: None,
                span: span(member),
                sig: every,
                body: every,
                signature: None,
            },
            member,
        );
    }
}

/// Walks the items of a file, a module's body, an impl block's or a trait's, in the order they
/// are written
///
/// # Arguments
///
/// * `container` - The node whose children are items
/// * `src` - The file's bytes
/// * `scope` - Where the items are
/// * `found` - The items found so far
fn walk(container: Node, src: &[u8], scope: &Scope, found: &mut Items) {
    let mut cursor = container.walk();
    for node in container.named_children(&mut cursor) {
        let name = field(node, "name", src).unwrap_or_default();
        match node.kind() {
            // a type is named after the module it is in, and its members after it
            "struct_item" | "enum_item" | "union_item" => {
                let kind = match node.kind() {
                    "struct_item" => ItemKind::Struct,
                    "enum_item" => ItemKind::Enum,
                    _ => ItemKind::Union,
                };
                let path = scope.qualify(&name);
                push(
                    found,
                    kind,
                    path.clone(),
                    (scope.module.clone(), None),
                    node,
                    src,
                );
                members(found, &path, node, src);
            }
            // a trait owns what its body declares
            "trait_item" => {
                let path = scope.qualify(&name);
                push(
                    found,
                    ItemKind::Trait,
                    path.clone(),
                    (scope.module.clone(), None),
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
                    ItemKind::Impl,
                    path,
                    (Some(owner.clone()), via.clone()),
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
                    ItemKind::Mod,
                    module.clone(),
                    (scope.module.clone(), None),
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
                let owned = (scope.owner(), scope.via.clone());
                push(found, ItemKind::Fn, scope.member(&name), owned, node, src);
            }
            "const_item" => {
                let owned = (scope.owner(), scope.via.clone());
                push(
                    found,
                    ItemKind::Const,
                    scope.member(&name),
                    owned,
                    node,
                    src,
                );
            }
            "static_item" => {
                let owned = (scope.owner(), scope.via.clone());
                push(
                    found,
                    ItemKind::Static,
                    scope.member(&name),
                    owned,
                    node,
                    src,
                );
            }
            "type_item" | "associated_type" => {
                let owned = (scope.owner(), scope.via.clone());
                push(found, ItemKind::Type, scope.member(&name), owned, node, src);
            }
            "macro_definition" => {
                let owned = (scope.owner(), scope.via.clone());
                push(
                    found,
                    ItemKind::Macro,
                    scope.member(&name),
                    owned,
                    node,
                    src,
                );
            }
            // imports, macro calls, inner attributes and the rest are the file's other lines
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::code;
    use reef_api::code::{CodeItem, Fingerprint, Param, Signature};
    use reef_api::outline::ItemKind;

    /// An item as a test compares it: its name, kind, owner, trait and lines
    type Shape<'a> = (
        &'a str,
        ItemKind,
        Option<&'a str>,
        Option<&'a str>,
        (u32, u32),
    );

    /// The item of a name in a text's items
    ///
    /// # Arguments
    ///
    /// * `text` - The file's text
    /// * `name` - The item's name in it
    fn item(text: &str, name: &str) -> CodeItem {
        // the file must parse, and hold the item
        code(text)
            .expect("parses")
            .into_iter()
            .find(|item| item.name == name)
            .unwrap_or_else(|| panic!("no {name}"))
    }

    /// An item's signature and body fingerprints, to compare across texts
    ///
    /// # Arguments
    ///
    /// * `text` - The file's text
    /// * `name` - The item's name in it
    fn prints(text: &str, name: &str) -> (Fingerprint, Fingerprint) {
        let item = item(text, name);
        (item.sig, item.body)
    }

    /// Every item is found, named as a link names it, with its kind, owner, trait, lines and
    /// source; macro calls aren't items, and a repeated name is told apart
    #[test]
    fn every_item_is_found_with_its_module_path_and_its_source() {
        let text = "\
//! The file's own docs
use std::fmt;

/// A grammar
pub struct Rust;

impl Rust {
    pub fn new() -> Self {
        Rust
    }
}

impl Grammar for Rust {
    fn items(&self) {}
}

#[cfg(test)]
mod tests {
    struct Fixture;

    fn works() {}
}

pub trait Grammar {
    const N: u32;
    type Out;
    fn items(&self);
}

#[cfg(unix)]
fn twice() {}
#[cfg(not(unix))]
fn twice() {}

macro_rules! m {
    () => {};
}

thread_local! { static X: u8 = 0; }
";
        let found = code(text).expect("parses");
        let shapes: Vec<Shape> = found
            .iter()
            .map(|item| {
                (
                    item.name.as_str(),
                    item.kind,
                    item.owner.as_deref(),
                    item.via.as_deref(),
                    (item.span.start, item.span.end),
                )
            })
            .collect();
        assert_eq!(
            shapes,
            [
                ("", ItemKind::Mod, None, None, (1, 39)),
                ("Rust", ItemKind::Struct, None, None, (4, 5)),
                ("impl Rust", ItemKind::Impl, Some("Rust"), None, (7, 11)),
                ("Rust::new", ItemKind::Fn, Some("Rust"), None, (8, 10)),
                (
                    "impl Grammar for Rust",
                    ItemKind::Impl,
                    Some("Rust"),
                    Some("Grammar"),
                    (13, 15)
                ),
                (
                    "<Rust as Grammar>::items",
                    ItemKind::Fn,
                    Some("Rust"),
                    Some("Grammar"),
                    (14, 14)
                ),
                ("tests", ItemKind::Mod, None, None, (17, 22)),
                (
                    "tests::Fixture",
                    ItemKind::Struct,
                    Some("tests"),
                    None,
                    (19, 19)
                ),
                ("tests::works", ItemKind::Fn, Some("tests"), None, (21, 21)),
                ("Grammar", ItemKind::Trait, None, None, (24, 28)),
                (
                    "Grammar::N",
                    ItemKind::Const,
                    Some("Grammar"),
                    None,
                    (25, 25)
                ),
                (
                    "Grammar::Out",
                    ItemKind::Type,
                    Some("Grammar"),
                    None,
                    (26, 26)
                ),
                (
                    "Grammar::items",
                    ItemKind::Fn,
                    Some("Grammar"),
                    None,
                    (27, 27)
                ),
                ("twice", ItemKind::Fn, None, None, (30, 31)),
                ("twice#2", ItemKind::Fn, None, None, (32, 33)),
                ("m", ItemKind::Macro, None, None, (35, 37)),
            ]
        );
        // each item's source is its lines, its doc comment and attributes included
        let source = |name: &str| item(text, name).source(text);
        assert_eq!(source("Rust"), "/// A grammar\npub struct Rust;\n");
        assert_eq!(source("twice#2"), "#[cfg(not(unix))]\nfn twice() {}\n");
        assert_eq!(source(""), text);
        // and its crate path is its file's module path, then its plain name
        let module = "reef::outline::rust";
        assert_eq!(
            item(text, "<Rust as Grammar>::items").path(module),
            "reef::outline::rust::Rust::items"
        );
        assert_eq!(item(text, "").path(module), module);
        // a file that doesn't parse has no items
        assert!(code("fn a() {\n").is_none());
    }

    /// Whitespace, comments, doc comments and attributes move no fingerprint, wherever they are
    #[test]
    fn fingerprints_ignore_whitespace_comments_and_attributes() {
        let before = "/// Adds\npub fn add(a: u32, b: u32) -> u32 {\n    a + b\n}\n";
        let after = "\
/// Adds two numbers, now said at length
#[inline]
#[must_use]
pub fn add(a: u32,   b: u32) -> u32 {
    // the sum
    #[allow(clippy::all)]
    let sum = a +
        b;
    sum
}
";
        let plain = "pub fn add(a: u32, b: u32) -> u32 {\n    let sum = a + b;\n    sum\n}\n";
        assert_eq!(prints(after, "add"), prints(plain, "add"));
        // a body's tokens still count
        assert_eq!(prints(before, "add").0, prints(plain, "add").0);
        assert_ne!(prints(before, "add").1, prints(plain, "add").1);
        // and attributes on a type's members and on a module's items count for nothing either
        let bare = "pub enum E { A, B, }\npub struct S { pub a: u8, }\n";
        let decorated = "\
#[derive(Debug)]
pub enum E {
    /// the first
    #[default]
    A,
    B,
}
#[derive(Clone)]
pub struct S {
    #[serde(default)]
    pub a: u8,
}
";
        for name in ["E", "E::A", "S", "S::a", ""] {
            assert_eq!(prints(bare, name), prints(decorated, name), "{name}");
        }
    }

    /// A signature leaves out a fn's body, a struct's private fields and a constant's value,
    /// which the body keeps; anything of the interface moves both
    #[test]
    fn a_signature_ignores_a_body_a_private_field_and_a_value() {
        // a fn's body moves its body alone, and an argument both
        let before = prints("fn add(a: u32, b: u32) -> u32 { a + b }", "add");
        let body = prints("fn add(a: u32, b: u32) -> u32 { b + a }", "add");
        let wider = prints("fn add(a: u64, b: u32) -> u32 { a as u32 + b }", "add");
        assert_eq!(before.0, body.0);
        assert_ne!(before.1, body.1);
        assert_ne!(before.0, wider.0);
        // a private field moves a struct's body alone, a public one both
        let before = prints("pub struct Row { pub name: String, seq: u64 }", "Row");
        let private = prints(
            "pub struct Row { pub name: String, seq: u64, hidden: bool }",
            "Row",
        );
        let public = prints(
            "pub struct Row { pub name: String, pub v: u64, seq: u64 }",
            "Row",
        );
        assert_eq!(before.0, private.0);
        assert_ne!(before.1, private.1);
        assert_ne!(before.0, public.0);
        // a constant's value moves its body alone, its type both, in an impl too
        let before = prints("const ID: u64 = 1;", "ID");
        let value = prints("const ID: u64 = 2;", "ID");
        let typed = prints("const ID: u32 = 1;", "ID");
        assert_eq!(before.0, value.0);
        assert_ne!(before.1, value.1);
        assert_ne!(before.0, typed.0);
        assert_eq!(
            prints("impl S { pub const ID: u64 = 1; }", "impl S").0,
            prints("impl S { pub const ID: u64 = 2; }", "impl S").0
        );
        // a trait's signature is its members', not their default bodies
        let before = prints("trait G { fn name(&self) -> &str { \"rust\" } }", "G");
        let body = prints("trait G { fn name(&self) -> &str { \"go\" } }", "G");
        let typed = prints(
            "trait G { fn name(&self) -> String { String::new() } }",
            "G",
        );
        assert_eq!(before.0, body.0);
        assert_ne!(before.0, typed.0);
        // a module's is what it makes public, and a file's own module the same
        let before = prints("mod m { pub fn a() {} fn b() {} }", "m");
        let private = prints("mod m { pub fn a() {} fn b(x: u8) {} fn c() {} }", "m");
        let public = prints("mod m { pub fn a(x: u8) {} fn b() {} }", "m");
        assert_eq!(before.0, private.0);
        assert_ne!(before.0, public.0);
        assert_eq!(
            prints("pub fn a() {}", "").0,
            prints("pub fn a() {}\nfn z() {}", "").0
        );
        assert_ne!(
            prints("pub fn a() {}", "").0,
            prints("pub fn a(x: u8) {}", "").0
        );
    }

    /// Each enum variant and named field is an item of its own, whose fingerprint its siblings
    /// leave alone, while the type's own moves
    #[test]
    fn each_variant_and_named_field_is_an_item_of_its_own() {
        let before =
            "enum Edited { Promoted { plan: String }, Attached }\nstruct S { a: u8, pub b: u8 }";
        let after = "enum Edited { Promoted { plan: String }, Attached, Relisted }\nstruct S { a: u8, pub b: u8, c: u8 }";
        // each member is an item, owned by its type
        let promoted = item(before, "Edited::Promoted");
        assert_eq!(promoted.kind, ItemKind::Variant);
        assert_eq!(promoted.owner.as_deref(), Some("Edited"));
        assert_eq!(promoted.sig, promoted.body);
        assert_eq!(item(before, "S::b").kind, ItemKind::Field);
        // a sibling added leaves each member alone
        for name in ["Edited::Promoted", "Edited::Attached", "S::a", "S::b"] {
            assert_eq!(prints(before, name), prints(after, name), "{name}");
        }
        assert!(
            code(before)
                .unwrap()
                .iter()
                .all(|item| item.name != "Edited::Relisted")
        );
        // while the enum's whole definition moves
        assert_ne!(prints(before, "Edited").0, prints(after, "Edited").0);
        // and a member's own change moves it
        let renamed =
            "enum Edited { Promoted { plan: u32 }, Attached }\nstruct S { a: u8, pub b: u8 }";
        assert_ne!(
            prints(before, "Edited::Promoted"),
            prints(renamed, "Edited::Promoted")
        );
        // a tuple variant is an item too, but a tuple struct's fields aren't
        let tuple = "enum E { A(u8) }\nstruct T(u8);";
        assert_eq!(item(tuple, "E::A").kind, ItemKind::Variant);
        assert_eq!(
            code(tuple)
                .unwrap()
                .iter()
                .filter(|item| item.kind == ItemKind::Field)
                .count(),
            0
        );
    }

    /// A fingerprint is the same on every build: the first 8 bytes of a SHA-256 of the tokens,
    /// pinned here, so a change to how tokens are fed shows and moves the walker's version
    #[test]
    fn fingerprints_are_stable() {
        let pinned = item("pub fn a() {}", "a");
        assert_eq!(
            (pinned.sig.to_string(), pinned.body.to_string()),
            (s("4f66aed4e94d1c8f"), s("affbca362f6aa811"))
        );
        // and the same tokens written otherwise print the same
        assert_eq!(pinned.body, item("pub fn  a ( ) { }", "a").body);
    }

    /// A file holding fns of every kind among the items around them, each fn's signature
    /// written its own way (C204)
    const SIGNED: &str = "\
//! Fns of every kind, and the items around them
use std::future::Future;

/// Reads the raw bytes
pub(crate) const unsafe fn raw(ptr: *const u8, len: usize) -> &'static [u8] {
    unsafe { std::slice::from_raw_parts(ptr, len) }
}

/// Waits for nothing
pub async fn wait(mut count: u32, (a, _): (u8, u8), _: u8) -> impl Future<Output = ()> + Send {
    count += a as u32;
    async {}
}

/// A store
pub struct Store<'a> {
    pub name: &'a str,
    seq: u64,
}

/// What a store reads
pub enum Read {
    Whole,
    Part(u32),
}

pub const LIMIT: usize = 8;

impl<'a> Store<'a> {
    /// Takes a row
    pub fn take(
        &'a mut self,
        #[allow(unused)] row: u64,
        // the rows read so far
        seen: Result<
            Vec<u64>,
            String,
        >,
    ) -> Option<(u64,)> {
        None
    }

    fn boxed(self: Box<Self>) {}
}

/// Reads stores
pub trait Reader {
    /// Reads one
    fn read(&self, read: Read) -> Vec<u8>;

    /// Reads them all
    async fn all(&mut self) -> Vec<u8> {
        Vec::new()
    }
}

impl Reader for Store<'_> {
    fn read(&self, read: Read) -> Vec<u8> {
        Vec::new()
    }
}

mod inner {
    pub fn plain() {}
}
";

    /// Every item's fingerprints are as they were before fns kept their signatures (C204), so
    /// no tie stamped before moves
    #[test]
    fn every_items_fingerprints_are_as_before() {
        // each item's name, then its signature's fingerprint and its body's
        let found: Vec<(String, String, String)> = code(SIGNED)
            .expect("parses")
            .into_iter()
            .map(|item| (item.name, item.sig.to_string(), item.body.to_string()))
            .collect();
        // as the walker printed them at C204's start, before it read any signature
        let pinned = [
            ("", "c959776975e88fc1", "347506e5a7bf0fad"),
            ("raw", "944a1c52921a1676", "4ace1e4140ae75ee"),
            ("wait", "516ba146d09f8d7d", "3b7431b968ba2ac8"),
            ("Store", "5c41b8b28af31f3b", "d1338248cf3ab1ed"),
            ("Store::name", "553ec429d8c20615", "553ec429d8c20615"),
            ("Store::seq", "2131508f1eaad06b", "2131508f1eaad06b"),
            ("Read", "463fea1b9443f23d", "463fea1b9443f23d"),
            ("Read::Whole", "813981b3d2c47c1e", "813981b3d2c47c1e"),
            ("Read::Part", "db8b8783f846b0de", "db8b8783f846b0de"),
            ("LIMIT", "9d5531fb9bba4ef7", "04939dccc8f76fdc"),
            ("impl Store", "7cbba071388dc011", "d30a89f7e2d1c274"),
            ("Store::take", "b08398355bf284d6", "b6c5826bf6d313b9"),
            ("Store::boxed", "a463ff8d071a0309", "bbe33d49d44955b5"),
            ("Reader", "47577a38784b1837", "e168aed03d2cdf54"),
            ("Reader::read", "d1afc6029048cf7c", "d1afc6029048cf7c"),
            ("Reader::all", "af8401974f2594bd", "25928bae046cf4db"),
            (
                "impl Reader for Store",
                "4680c1ea64f8274b",
                "7fcfb138176ee4e7",
            ),
            (
                "<Store as Reader>::read",
                "854e38a7977aea75",
                "b169818ec6c485df",
            ),
            ("inner", "1200879dbcc18f2f", "67e6a73cdd15edfa"),
            ("inner::plain", "6df9cff6e4d22de5", "5547a58d0da62ecf"),
        ]
        .map(|(name, sig, body)| (s(name), s(sig), s(body)));
        assert_eq!(found, pinned);
    }

    /// Each fn, method and trait fn keeps its qualifiers, its params in order, each a pattern
    /// and a type as written, and its return type, each on one line; no other item keeps one
    /// (C204)
    #[test]
    fn a_fns_signature_is_kept_as_written() {
        let found = code(SIGNED).expect("parses");
        let signature = |name: &str| {
            found
                .iter()
                .find(|item| item.name == name)
                .unwrap_or_else(|| panic!("no {name}"))
                .signature
                .clone()
        };
        // a signature of qualifiers, params and a return type
        let signed = |(is_async, is_const, is_unsafe): (bool, bool, bool),
                      params: &[(&str, Option<&str>)],
                      returns: Option<&str>| {
            Some(Signature {
                is_async,
                is_const,
                is_unsafe,
                params: params
                    .iter()
                    .map(|(pattern, ty)| Param::new(*pattern, *ty))
                    .collect(),
                returns: returns.map(str::to_string),
            })
        };
        let plain = (false, false, false);
        // a free fn's qualifiers, where a pointer's `const` is its param's type's
        assert_eq!(
            signature("raw"),
            signed(
                (false, true, true),
                &[("ptr", Some("*const u8")), ("len", Some("usize"))],
                Some("&'static [u8]")
            )
        );
        // an async fn's `mut`, tuple and `_` patterns, and a bounded return type
        assert_eq!(
            signature("wait"),
            signed(
                (true, false, false),
                &[
                    ("mut count", Some("u32")),
                    ("(a, _)", Some("(u8, u8)")),
                    ("_", Some("u8"))
                ],
                Some("impl Future<Output = ()> + Send")
            )
        );
        // a method's `self` whole, an attribute and a comment left out, and a type rustfmt
        // broke over lines read on one, while a one-tuple keeps its comma
        assert_eq!(
            signature("Store::take"),
            signed(
                plain,
                &[
                    ("&'a mut self", None),
                    ("row", Some("u64")),
                    ("seen", Some("Result<Vec<u64>, String>"))
                ],
                Some("Option<(u64,)>")
            )
        );
        // a typed `self`, returning nothing written
        assert_eq!(
            signature("Store::boxed"),
            signed(plain, &[("self", Some("Box<Self>"))], None)
        );
        // a trait's fn with no body and one with a default, and an impl's of the trait
        let read = signed(
            plain,
            &[("&self", None), ("read", Some("Read"))],
            Some("Vec<u8>"),
        );
        assert_eq!(signature("Reader::read"), read);
        assert_eq!(signature("<Store as Reader>::read"), read);
        assert_eq!(
            signature("Reader::all"),
            signed(
                (true, false, false),
                &[("&mut self", None)],
                Some("Vec<u8>")
            )
        );
        // a fn in an inline module, of nothing, returning nothing
        assert_eq!(signature("inner::plain"), Some(Signature::default()));
        // and no other kind of item keeps one
        for item in &found {
            assert_eq!(
                item.signature.is_some(),
                item.kind == ItemKind::Fn,
                "{}",
                item.name
            );
        }
        // nor does a walk for facts alone, which reads no signature
        let tree = super::parse(SIGNED).expect("parses");
        let facts = super::items_of(tree.root_node(), SIGNED, false);
        assert!(facts.items.iter().all(|item| item.signature.is_none()));
    }

    /// A type broken over lines reads as on one: whitespace a space, none inside a bracket, and
    /// a trailing comma a line break left dropped (C204)
    #[test]
    fn a_type_reads_on_one_line() {
        let cases = [
            ("u8", "u8"),
            ("  Vec<u8>  ", "Vec<u8>"),
            (
                "Result<\n    Vec<u64>,\n    String,\n>",
                "Result<Vec<u64>, String>",
            ),
            ("(u8,)", "(u8,)"),
            ("( u8 , u16 )", "(u8 , u16)"),
            ("impl Fn(u8) -> u8 + Send", "impl Fn(u8) -> u8 + Send"),
            ("[\n    u8;\n    4\n]", "[u8; 4]"),
            ("&'a   mut\n    self", "&'a mut self"),
        ];
        for (text, line) in cases {
            assert_eq!(super::one_line(text), line, "{text:?}");
        }
    }

    /// A string, owned
    ///
    /// # Arguments
    ///
    /// * `s` - The string
    fn s(s: &str) -> String {
        s.to_string()
    }
}
