//! What one Rust file says, read with tree-sitter: its items, its `use` lines, its fns'
//! signatures and `let`s, and every call site in its fns' bodies
//!
//! A call site is one of three kinds:
//!
//! - **path**: a call on a path, such as `foo()`, `a::b::foo()`, `Type::new()` or `Self::m()`
//! - **method**: a call on a field expression, such as `x.m()` or `x.m::<T>()`
//! - **macro**: `name (`, `path::name (` or `.name (` in a macro call's tokens, which tree-sitter
//!   doesn't read as expressions
//!
//! A site is named by its callee's name token, and its caller is the innermost fn around it.

use serde::{Deserialize, Serialize};
use tree_sitter::{Node, Parser};

/// What kind of item one is
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ItemKind {
    /// A fn, a method or a trait's fn
    Fn,
    /// A struct
    Struct,
    /// An enum
    Enum,
    /// An enum's variant
    Variant,
    /// A union
    Union,
    /// A trait
    Trait,
    /// A type alias or an associated type
    Type,
    /// A constant
    Const,
    /// A static
    Static,
    /// An inline module
    Mod,
}

impl ItemKind {
    /// Whether a value of this kind can be a method's receiver: a type or a trait
    pub fn is_type(self) -> bool {
        matches!(
            self,
            ItemKind::Struct | ItemKind::Enum | ItemKind::Union | ItemKind::Trait | ItemKind::Type
        )
    }
}

/// A type as it is written, kept as its shape so it can be resolved later
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum TypeExpr {
    /// A path, such as `crate::a::Store<T>`, with its generic arguments
    Path(Vec<String>, Vec<TypeExpr>),
    /// A reference or a pointer to a type
    Ref(Box<TypeExpr>),
    /// `dyn A + B` or `impl A + B`, by the traits' paths
    Bounds(Vec<Vec<String>>),
    /// Anything else: a tuple, an array, a fn pointer
    Other,
}

/// A fn's signature, as written
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct FnSig {
    /// Whether it takes `self`
    pub has_self: bool,
    /// Each param a plain name binds, with its type
    pub params: Vec<(String, TypeExpr)>,
    /// What it returns
    pub ret: Option<TypeExpr>,
    /// Each generic param's trait bounds, from its own list and its where clause
    pub bounds: Vec<(String, Vec<Vec<String>>)>,
}

/// One item of a file
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RawItem {
    /// What kind of item it is
    pub kind: ItemKind,
    /// Its name
    pub name: String,
    /// The inline modules it is in
    pub module: Vec<String>,
    /// The type or trait it is a member of: an impl's type's last name, a trait's name, or an
    /// enum's for a variant
    pub owner: Option<String>,
    /// That owner as written, for an impl's members
    pub owner_written: Option<TypeExpr>,
    /// The trait its impl block implements, as written
    pub via: Option<Vec<String>>,
    /// Whether it is a trait's own fn
    pub in_trait: bool,
    /// The 0-based line of its name
    pub name_line: u32,
    /// The 0-based lines it spans, its attributes left out
    pub lines: (u32, u32),
    /// A fn's signature
    pub sig: Option<FnSig>,
    /// A struct's named fields, with their types
    pub fields: Vec<(String, TypeExpr)>,
    /// The generic params of the impl block a member is in, with their bounds
    pub impl_bounds: Vec<(String, Vec<Vec<String>>)>,
}

/// One name a `use` line brings into scope
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UseDecl {
    /// The inline modules the line is in
    pub module: Vec<String>,
    /// The name it brings in, or empty for a glob
    pub alias: String,
    /// The path it names, a glob's being its module's
    pub path: Vec<String>,
    /// Whether it is `path::*`
    pub glob: bool,
}

/// What a method call's receiver is, as far as the parse can tell
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Recv {
    /// `self`
    SelfValue,
    /// A local name: a param or a `let`
    Var(String),
    /// A field of another receiver, such as `self.cache`
    Field(Box<Recv>, String),
    /// What a path call returns, such as `Store::new(..)`
    PathCall(Vec<String>),
    /// What a method call returns, such as `self.cache.get(..)`
    MethodCall(Box<Recv>, String),
    /// A struct built in place, such as `Store { .. }`
    Struct(Vec<String>),
    /// `x?`
    Try(Box<Recv>),
    /// Anything else
    Unknown,
}

/// What kind of call site one is
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SiteKind {
    /// A call on a path
    Path,
    /// A method call
    Method,
    /// A call in a macro's tokens
    Macro,
}

impl SiteKind {
    /// The kind's name, as the reports print it
    pub fn name(self) -> &'static str {
        match self {
            SiteKind::Path => "path",
            SiteKind::Method => "method",
            SiteKind::Macro => "macro",
        }
    }
}

/// One call site
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RawSite {
    /// What kind of call it is
    pub kind: SiteKind,
    /// The path as written, its last segment the callee's name; a method call's is its name
    pub path: Vec<String>,
    /// A method call's receiver, and a macro's `.name (`'s as far as its tokens tell
    pub recv: Option<Recv>,
    /// The 0-based line of the callee's name
    pub line: u32,
    /// Its byte column in that line
    pub col: u32,
    /// Its byte offset in the file
    pub byte: usize,
    /// The index of the innermost fn around it, among the file's items
    pub caller: usize,
}

/// A `let` that binds a plain name
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Let {
    /// The fn it is in, by its index among the file's items
    pub caller: usize,
    /// The name it binds
    pub name: String,
    /// Its byte offset in the file
    pub byte: usize,
    /// Its type, if it is written
    pub ty: Option<TypeExpr>,
    /// Its value, if it has one
    pub value: Option<Recv>,
}

/// Everything the parse found in one file
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct FileFacts {
    /// Its items, in the order they are written
    pub items: Vec<RawItem>,
    /// Its `use` lines' names
    pub uses: Vec<UseDecl>,
    /// Its call sites
    pub sites: Vec<RawSite>,
    /// Its `let`s that bind a plain name
    pub lets: Vec<Let>,
    /// Call sites outside any fn, such as a constant's value, which no edge starts from
    pub outside: usize,
    /// Whether tree-sitter found an error in it
    pub has_error: bool,
}

/// The words a macro's `name (` can't be a call on
const KEYWORDS: &[&str] = &[
    "if", "while", "match", "return", "in", "for", "loop", "move", "as", "let", "fn", "mut",
    "ref", "where", "impl", "dyn", "unsafe", "async", "await", "else", "struct", "enum", "type",
    "pub", "use", "mod", "const", "static", "true", "false", "break", "continue", "trait",
    "extern", "crate", "super", "self", "Self",
];

/// Where in a file the walk is
#[derive(Clone, Default)]
struct Scope {
    /// The inline modules around it
    module: Vec<String>,
    /// The impl block's type around it, its last name and as written
    owner: Option<(String, TypeExpr)>,
    /// The impl block's trait, as written
    via: Option<Vec<String>>,
    /// The trait around it, by name
    in_trait: Option<String>,
    /// The impl block's generic params, with their bounds
    impl_bounds: Vec<(String, Vec<Vec<String>>)>,
    /// The innermost fn around it, by its index among the items
    caller: Option<usize>,
}

/// Reads one file's facts
///
/// # Arguments
///
/// * `text` - The file's text
pub fn read(text: &str) -> FileFacts {
    // a parser for Rust, which only fails on a grammar whose ABI the runtime can't read
    let mut parser = Parser::new();
    parser
        .set_language(&tree_sitter_rust::LANGUAGE.into())
        .expect("tree-sitter-rust's grammar loads");
    let Some(tree) = parser.parse(text, None) else {
        return FileFacts::default();
    };
    let root = tree.root_node();
    let mut facts = FileFacts {
        has_error: root.has_error(),
        ..FileFacts::default()
    };
    // walk the whole file from its root module
    let src = text.as_bytes();
    walk(root, src, &Scope::default(), &mut facts);
    facts
}

/// A node's text
///
/// # Arguments
///
/// * `node` - The node
/// * `src` - The file's bytes
fn text(node: Node, src: &[u8]) -> String {
    node.utf8_text(src).unwrap_or_default().to_string()
}

/// The text of a node's field, if it has one
///
/// # Arguments
///
/// * `node` - The node
/// * `name` - The field's name
/// * `src` - The file's bytes
fn field_text(node: Node, name: &str, src: &[u8]) -> Option<String> {
    node.child_by_field_name(name).map(|child| text(child, src))
}

/// A path node's segments: `a::b::c` as `[a, b, c]`, generics left out
///
/// # Arguments
///
/// * `node` - The path's node
/// * `src` - The file's bytes
pub fn path_segments(node: Node, src: &[u8]) -> Vec<String> {
    match node.kind() {
        // `a::b`: its path then its name
        "scoped_identifier" | "scoped_type_identifier" => {
            let mut segments = node
                .child_by_field_name("path")
                .map(|path| path_segments(path, src))
                .unwrap_or_default();
            if let Some(name) = node.child_by_field_name("name") {
                segments.push(text(name, src));
            }
            segments
        }
        // `a::<T>` and `A<T>`: the path alone
        "generic_function" => node
            .child_by_field_name("function")
            .map(|inner| path_segments(inner, src))
            .unwrap_or_default(),
        "generic_type" | "generic_type_with_turbofish" => node
            .child_by_field_name("type")
            .map(|inner| path_segments(inner, src))
            .unwrap_or_default(),
        // `<T as Trait>::m` is read as `T::m`
        "bracketed_type" => node
            .named_child(0)
            .map(|inner| match inner.kind() {
                "qualified_type" => inner
                    .child_by_field_name("type")
                    .map(|ty| path_segments(ty, src))
                    .unwrap_or_default(),
                _ => path_segments(inner, src),
            })
            .unwrap_or_default(),
        _ => vec![text(node, src)],
    }
}

/// A type node's shape
///
/// # Arguments
///
/// * `node` - The type's node
/// * `src` - The file's bytes
pub fn type_expr(node: Node, src: &[u8]) -> TypeExpr {
    match node.kind() {
        "type_identifier" | "scoped_type_identifier" | "primitive_type" | "identifier"
        | "scoped_identifier" => TypeExpr::Path(path_segments(node, src), Vec::new()),
        // `A<T, U>`: its path and its type arguments
        "generic_type" => {
            let path = path_segments(node, src);
            let mut args = Vec::new();
            if let Some(list) = node.child_by_field_name("type_arguments") {
                let mut cursor = list.walk();
                for arg in list.named_children(&mut cursor) {
                    args.push(type_expr(arg, src));
                }
            }
            TypeExpr::Path(path, args)
        }
        "reference_type" | "pointer_type" => TypeExpr::Ref(Box::new(
            node.child_by_field_name("type")
                .map(|inner| type_expr(inner, src))
                .unwrap_or(TypeExpr::Other),
        )),
        // `dyn A + B` and `impl A + B`: their traits
        "dynamic_type" | "abstract_type" => {
            let inner = node
                .child_by_field_name("trait")
                .or_else(|| node.named_child(0));
            TypeExpr::Bounds(inner.map(|inner| bound_paths(inner, src)).unwrap_or_default())
        }
        _ => TypeExpr::Other,
    }
}

/// The traits' paths a bound names: `A`, `A + B` or `A<T>`
///
/// # Arguments
///
/// * `node` - The bound's node
/// * `src` - The file's bytes
fn bound_paths(node: Node, src: &[u8]) -> Vec<Vec<String>> {
    match node.kind() {
        "trait_bounds" | "bounded_type" => {
            let mut paths = Vec::new();
            let mut cursor = node.walk();
            for child in node.named_children(&mut cursor) {
                paths.extend(bound_paths(child, src));
            }
            paths
        }
        "type_identifier" | "scoped_type_identifier" | "generic_type" => {
            vec![path_segments(node, src)]
        }
        // a lifetime, `?Sized` and the like name no trait we can use
        _ => Vec::new(),
    }
}

/// The generic params' bounds a list and a where clause give
///
/// # Arguments
///
/// * `node` - The item's node
/// * `src` - The file's bytes
fn generic_bounds(node: Node, src: &[u8]) -> Vec<(String, Vec<Vec<String>>)> {
    let mut bounds: Vec<(String, Vec<Vec<String>>)> = Vec::new();
    // `<T: A + B>`
    if let Some(list) = node.child_by_field_name("type_parameters") {
        let mut cursor = list.walk();
        for param in list.named_children(&mut cursor) {
            let name = param
                .child_by_field_name("name")
                .or_else(|| param.child_by_field_name("left"));
            let traits = param.child_by_field_name("bounds");
            if let (Some(name), Some(traits)) = (name, traits) {
                bounds.push((text(name, src), bound_paths(traits, src)));
            } else if let Some(name) = name {
                bounds.push((text(name, src), Vec::new()));
            }
        }
    }
    // `where T: A + B`
    let mut cursor = node.walk();
    for child in node.named_children(&mut cursor) {
        if child.kind() != "where_clause" {
            continue;
        }
        let mut inner = child.walk();
        for predicate in child.named_children(&mut inner) {
            let left = predicate.child_by_field_name("left");
            let traits = predicate.child_by_field_name("bounds");
            if let (Some(left), Some(traits)) = (left, traits) {
                let name = text(left, src);
                let found = bound_paths(traits, src);
                match bounds.iter_mut().find(|(have, _)| *have == name) {
                    Some((_, have)) => have.extend(found),
                    None => bounds.push((name, found)),
                }
            }
        }
    }
    bounds
}

/// A fn's signature
///
/// # Arguments
///
/// * `node` - The fn's node
/// * `src` - The file's bytes
fn fn_sig(node: Node, src: &[u8]) -> FnSig {
    let mut sig = FnSig {
        bounds: generic_bounds(node, src),
        ret: node
            .child_by_field_name("return_type")
            .map(|ret| type_expr(ret, src)),
        ..FnSig::default()
    };
    // each param that binds a plain name, and whether it takes self
    if let Some(params) = node.child_by_field_name("parameters") {
        let mut cursor = params.walk();
        for param in params.named_children(&mut cursor) {
            match param.kind() {
                "self_parameter" => sig.has_self = true,
                "parameter" => {
                    let pattern = param.child_by_field_name("pattern");
                    let ty = param.child_by_field_name("type");
                    if let (Some(pattern), Some(ty)) = (pattern, ty) {
                        // `mut x` binds `x`
                        let name = match pattern.kind() {
                            "identifier" => Some(text(pattern, src)),
                            "mut_pattern" => pattern.named_child(0).map(|inner| text(inner, src)),
                            _ => None,
                        };
                        if let Some(name) = name {
                            sig.params.push((name, type_expr(ty, src)));
                        }
                    }
                }
                _ => {}
            }
        }
    }
    sig
}

/// Pushes an item and returns its index
///
/// # Arguments
///
/// * `facts` - The file's facts
/// * `kind` - The item's kind
/// * `node` - The item's node
/// * `name` - Its name's node
/// * `scope` - Where it is
/// * `src` - The file's bytes
fn push_item(
    facts: &mut FileFacts,
    kind: ItemKind,
    node: Node,
    name: Node,
    scope: &Scope,
    src: &[u8],
) -> usize {
    // a member's owner is its impl's type or its trait
    let owner = match (&scope.owner, &scope.in_trait) {
        (Some((owner, _)), _) => Some(owner.clone()),
        (None, Some(name)) => Some(name.clone()),
        (None, None) => None,
    };
    facts.items.push(RawItem {
        kind,
        name: text(name, src),
        module: scope.module.clone(),
        owner,
        owner_written: scope.owner.as_ref().map(|(_, written)| written.clone()),
        via: scope.via.clone(),
        in_trait: scope.in_trait.is_some(),
        name_line: name.start_position().row as u32,
        lines: (
            node.start_position().row as u32,
            node.end_position().row as u32,
        ),
        sig: None,
        fields: Vec::new(),
        impl_bounds: scope.impl_bounds.clone(),
    });
    facts.items.len() - 1
}

/// The last name of the type an impl block is for, without generics or references
///
/// # Arguments
///
/// * `ty` - The type as written
fn last_name(ty: &TypeExpr) -> String {
    match ty {
        TypeExpr::Path(path, _) => path.last().cloned().unwrap_or_default(),
        TypeExpr::Ref(inner) => last_name(inner),
        TypeExpr::Bounds(traits) => traits
            .first()
            .and_then(|path| path.last().cloned())
            .unwrap_or_default(),
        TypeExpr::Other => String::new(),
    }
}

/// Walks a node's children for items, uses, lets and call sites
///
/// # Arguments
///
/// * `node` - The node
/// * `src` - The file's bytes
/// * `scope` - Where it is
/// * `facts` - The file's facts
fn walk(node: Node, src: &[u8], scope: &Scope, facts: &mut FileFacts) {
    let mut cursor = node.walk();
    for child in node.children(&mut cursor) {
        visit(child, src, scope, facts);
    }
}

/// Visits one node: records what it is, then walks into it
///
/// # Arguments
///
/// * `node` - The node
/// * `src` - The file's bytes
/// * `scope` - Where it is
/// * `facts` - The file's facts
fn visit(node: Node, src: &[u8], scope: &Scope, facts: &mut FileFacts) {
    match node.kind() {
        // attributes and macro definitions hold no calls of their own
        "attribute_item" | "inner_attribute_item" | "macro_definition" | "line_comment"
        | "block_comment" => {}
        "mod_item" => {
            let Some(name) = node.child_by_field_name("name") else {
                return;
            };
            push_item(facts, ItemKind::Mod, node, name, scope, src);
            // an inline module's body is a scope of its own
            if let Some(body) = node.child_by_field_name("body") {
                let mut inner = Scope {
                    module: scope.module.clone(),
                    ..Scope::default()
                };
                inner.module.push(text(name, src));
                walk(body, src, &inner, facts);
            }
        }
        "impl_item" => {
            // its members are owned by its type, through its trait if it names one
            let ty = node
                .child_by_field_name("type")
                .map(|ty| type_expr(ty, src))
                .unwrap_or(TypeExpr::Other);
            let inner = Scope {
                module: scope.module.clone(),
                owner: Some((last_name(&ty), ty)),
                via: node
                    .child_by_field_name("trait")
                    .map(|path| path_segments(path, src)),
                in_trait: None,
                impl_bounds: generic_bounds(node, src),
                caller: scope.caller,
            };
            if let Some(body) = node.child_by_field_name("body") {
                walk(body, src, &inner, facts);
            }
        }
        "trait_item" => {
            let Some(name) = node.child_by_field_name("name") else {
                return;
            };
            push_item(facts, ItemKind::Trait, node, name, scope, src);
            let inner = Scope {
                module: scope.module.clone(),
                in_trait: Some(text(name, src)),
                impl_bounds: generic_bounds(node, src),
                caller: scope.caller,
                ..Scope::default()
            };
            if let Some(body) = node.child_by_field_name("body") {
                walk(body, src, &inner, facts);
            }
        }
        "function_item" | "function_signature_item" => {
            let Some(name) = node.child_by_field_name("name") else {
                return;
            };
            let index = push_item(facts, ItemKind::Fn, node, name, scope, src);
            facts.items[index].sig = Some(fn_sig(node, src));
            // its body's sites are its own; a fn inside it is no member of the impl around it
            if let Some(body) = node.child_by_field_name("body") {
                let inner = Scope {
                    module: scope.module.clone(),
                    caller: Some(index),
                    ..Scope::default()
                };
                walk(body, src, &inner, facts);
            }
        }
        "struct_item" | "union_item" => {
            let Some(name) = node.child_by_field_name("name") else {
                return;
            };
            let kind = match node.kind() {
                "struct_item" => ItemKind::Struct,
                _ => ItemKind::Union,
            };
            let plain = Scope {
                module: scope.module.clone(),
                caller: scope.caller,
                ..Scope::default()
            };
            let index = push_item(facts, kind, node, name, &plain, src);
            // its named fields' types
            if let Some(body) = node.child_by_field_name("body")
                && body.kind() == "field_declaration_list"
            {
                let mut cursor = body.walk();
                for field in body.named_children(&mut cursor) {
                    let field_name = field.child_by_field_name("name");
                    let ty = field.child_by_field_name("type");
                    if let (Some(field_name), Some(ty)) = (field_name, ty) {
                        facts.items[index]
                            .fields
                            .push((text(field_name, src), type_expr(ty, src)));
                    }
                }
            }
        }
        "enum_item" => {
            let Some(name) = node.child_by_field_name("name") else {
                return;
            };
            let plain = Scope {
                module: scope.module.clone(),
                caller: scope.caller,
                ..Scope::default()
            };
            push_item(facts, ItemKind::Enum, node, name, &plain, src);
            // each variant is an item owned by its enum
            let owned = Scope {
                in_trait: None,
                owner: Some((
                    text(name, src),
                    TypeExpr::Path(vec![text(name, src)], Vec::new()),
                )),
                ..plain
            };
            if let Some(body) = node.child_by_field_name("body") {
                let mut cursor = body.walk();
                for variant in body.named_children(&mut cursor) {
                    if variant.kind() == "enum_variant"
                        && let Some(variant_name) = variant.child_by_field_name("name")
                    {
                        push_item(facts, ItemKind::Variant, variant, variant_name, &owned, src);
                    }
                }
            }
        }
        "type_item" | "associated_type" | "const_item" | "static_item" => {
            let kind = match node.kind() {
                "const_item" => ItemKind::Const,
                "static_item" => ItemKind::Static,
                _ => ItemKind::Type,
            };
            if let Some(name) = node.child_by_field_name("name") {
                push_item(facts, kind, node, name, scope, src);
            }
            // a constant's value may call, but from no fn
            if let Some(value) = node.child_by_field_name("value") {
                visit(value, src, scope, facts);
            }
        }
        "use_declaration" => {
            if let Some(argument) = node.child_by_field_name("argument") {
                read_use(argument, &[], &scope.module, src, &mut facts.uses);
            }
        }
        "let_declaration" => {
            read_let(node, src, scope, facts);
            walk(node, src, scope, facts);
        }
        "call_expression" => {
            read_call(node, src, scope, facts);
            walk(node, src, scope, facts);
        }
        "macro_invocation" => {
            // a macro's tokens, and any macro calls nested in them
            let mut cursor = node.walk();
            for child in node.children(&mut cursor) {
                if child.kind() == "token_tree" {
                    read_tokens(child, src, scope, facts);
                }
            }
        }
        _ => walk(node, src, scope, facts),
    }
}

/// Reads one `use` line's names, a list's each in turn
///
/// # Arguments
///
/// * `node` - The `use` argument's node
/// * `prefix` - The path a list is under
/// * `module` - The inline modules the line is in
/// * `src` - The file's bytes
/// * `uses` - Where the names go
fn read_use(node: Node, prefix: &[String], module: &[String], src: &[u8], uses: &mut Vec<UseDecl>) {
    // a path under the list's prefix
    let under = |path: Vec<String>| -> Vec<String> {
        let mut full = prefix.to_vec();
        full.extend(path);
        full
    };
    match node.kind() {
        "identifier" | "scoped_identifier" | "self" | "crate" | "super" => {
            let path = under(path_segments(node, src));
            // `a::b::self` names `a::b`
            let path = match path.last().map(String::as_str) {
                Some("self") if path.len() > 1 => path[..path.len() - 1].to_vec(),
                _ => path,
            };
            let alias = path.last().cloned().unwrap_or_default();
            uses.push(UseDecl {
                module: module.to_vec(),
                alias,
                path,
                glob: false,
            });
        }
        "use_as_clause" => {
            let path = node
                .child_by_field_name("path")
                .map(|path| under(path_segments(path, src)))
                .unwrap_or_default();
            let alias = field_text(node, "alias", src).unwrap_or_default();
            uses.push(UseDecl {
                module: module.to_vec(),
                alias,
                path,
                glob: false,
            });
        }
        "use_wildcard" => {
            // `a::b::*`: everything in `a::b`
            let path = node
                .named_child(0)
                .map(|path| under(path_segments(path, src)))
                .unwrap_or_else(|| prefix.to_vec());
            uses.push(UseDecl {
                module: module.to_vec(),
                alias: String::new(),
                path,
                glob: true,
            });
        }
        "scoped_use_list" => {
            let base = node
                .child_by_field_name("path")
                .map(|path| under(path_segments(path, src)))
                .unwrap_or_else(|| prefix.to_vec());
            if let Some(list) = node.child_by_field_name("list") {
                read_use(list, &base, module, src, uses);
            }
        }
        "use_list" => {
            let mut cursor = node.walk();
            for child in node.named_children(&mut cursor) {
                read_use(child, prefix, module, src, uses);
            }
        }
        _ => {}
    }
}

/// A receiver's shape, from its expression
///
/// # Arguments
///
/// * `node` - The expression's node
/// * `src` - The file's bytes
pub fn recv_of(node: Node, src: &[u8]) -> Recv {
    match node.kind() {
        "self" => Recv::SelfValue,
        "identifier" => Recv::Var(text(node, src)),
        "field_expression" => {
            let value = node
                .child_by_field_name("value")
                .map(|value| recv_of(value, src))
                .unwrap_or(Recv::Unknown);
            let field = field_text(node, "field", src).unwrap_or_default();
            Recv::Field(Box::new(value), field)
        }
        "call_expression" => {
            let Some(function) = node.child_by_field_name("function") else {
                return Recv::Unknown;
            };
            // a generic call is read as its call
            let function = match function.kind() {
                "generic_function" => function
                    .child_by_field_name("function")
                    .unwrap_or(function),
                _ => function,
            };
            match function.kind() {
                "identifier" | "scoped_identifier" => {
                    Recv::PathCall(path_segments(function, src))
                }
                "field_expression" => {
                    let value = function
                        .child_by_field_name("value")
                        .map(|value| recv_of(value, src))
                        .unwrap_or(Recv::Unknown);
                    let name = field_text(function, "field", src).unwrap_or_default();
                    Recv::MethodCall(Box::new(value), name)
                }
                _ => Recv::Unknown,
            }
        }
        "struct_expression" => Recv::Struct(
            node.child_by_field_name("name")
                .map(|name| path_segments(name, src))
                .unwrap_or_default(),
        ),
        "try_expression" => Recv::Try(Box::new(
            node.named_child(0)
                .map(|inner| recv_of(inner, src))
                .unwrap_or(Recv::Unknown),
        )),
        // `&x`, `*x`, `(x)` and `x.await` are read as `x`: methods see through them
        "reference_expression" | "unary_expression" | "parenthesized_expression"
        | "await_expression" => {
            let inner = node
                .child_by_field_name("value")
                .or_else(|| node.named_child(0));
            inner
                .map(|inner| recv_of(inner, src))
                .unwrap_or(Recv::Unknown)
        }
        _ => Recv::Unknown,
    }
}

/// Records a `let` that binds a plain name, with its type or its value
///
/// # Arguments
///
/// * `node` - The `let`'s node
/// * `src` - The file's bytes
/// * `scope` - Where it is
/// * `facts` - The file's facts
fn read_let(node: Node, src: &[u8], scope: &Scope, facts: &mut FileFacts) {
    let Some(caller) = scope.caller else {
        return;
    };
    let Some(pattern) = node.child_by_field_name("pattern") else {
        return;
    };
    // `x` or `mut x`
    let name = match pattern.kind() {
        "identifier" => text(pattern, src),
        "mut_pattern" => match pattern.named_child(0) {
            Some(inner) if inner.kind() == "identifier" => text(inner, src),
            _ => return,
        },
        _ => return,
    };
    facts.lets.push(Let {
        caller,
        name,
        byte: node.start_byte(),
        ty: node
            .child_by_field_name("type")
            .map(|ty| type_expr(ty, src)),
        value: node
            .child_by_field_name("value")
            .map(|value| recv_of(value, src)),
    });
}

/// Records a call expression's site
///
/// # Arguments
///
/// * `node` - The call's node
/// * `src` - The file's bytes
/// * `scope` - Where it is
/// * `facts` - The file's facts
fn read_call(node: Node, src: &[u8], scope: &Scope, facts: &mut FileFacts) {
    let Some(function) = node.child_by_field_name("function") else {
        return;
    };
    // `f::<T>()` and `x.m::<T>()` are their calls
    let function = match function.kind() {
        "generic_function" => function
            .child_by_field_name("function")
            .unwrap_or(function),
        _ => function,
    };
    let (kind, path, recv, name) = match function.kind() {
        "identifier" => (SiteKind::Path, vec![text(function, src)], None, function),
        "scoped_identifier" => {
            let Some(name) = function.child_by_field_name("name") else {
                return;
            };
            (SiteKind::Path, path_segments(function, src), None, name)
        }
        "field_expression" => {
            let Some(name) = function.child_by_field_name("field") else {
                return;
            };
            let recv = function
                .child_by_field_name("value")
                .map(|value| recv_of(value, src))
                .unwrap_or(Recv::Unknown);
            (SiteKind::Method, vec![text(name, src)], Some(recv), name)
        }
        // a call on a closure, an index or another call's result names no item
        _ => return,
    };
    push_site(facts, scope, kind, path, recv, name);
}

/// Pushes a site, or counts it as outside any fn
///
/// # Arguments
///
/// * `facts` - The file's facts
/// * `scope` - Where it is
/// * `kind` - The site's kind
/// * `path` - Its path as written
/// * `recv` - Its receiver, for a method call
/// * `name` - The callee's name's node
fn push_site(
    facts: &mut FileFacts,
    scope: &Scope,
    kind: SiteKind,
    path: Vec<String>,
    recv: Option<Recv>,
    name: Node,
) {
    match scope.caller {
        Some(caller) => facts.sites.push(RawSite {
            kind,
            path,
            recv,
            line: name.start_position().row as u32,
            col: name.start_position().column as u32,
            byte: name.start_byte(),
            caller,
        }),
        None => facts.outside += 1,
    }
}

/// Reads a macro's tokens for `name (`, `path::name (` and `.name (`, and the tokens of the
/// groups and macro calls nested in them
///
/// # Arguments
///
/// * `tree` - The token tree's node
/// * `src` - The file's bytes
/// * `scope` - Where it is
/// * `facts` - The file's facts
fn read_tokens(tree: Node, src: &[u8], scope: &Scope, facts: &mut FileFacts) {
    let mut cursor = tree.walk();
    let tokens: Vec<Node> = tree.children(&mut cursor).collect();
    for (at, token) in tokens.iter().enumerate() {
        // a nested group is read the same way
        if token.kind() == "token_tree" {
            read_tokens(*token, src, scope, facts);
            continue;
        }
        if token.kind() != "identifier" {
            continue;
        }
        // a name followed by a parenthesized group
        let Some(next) = tokens.get(at + 1) else {
            continue;
        };
        let opens = next.kind() == "token_tree"
            && next.child(0).map(|open| open.kind()) == Some("(");
        let name = text(*token, src);
        if !opens || KEYWORDS.contains(&name.as_str()) {
            continue;
        }
        let before = at.checked_sub(1).map(|prev| tokens[prev].kind());
        match before {
            // `.name (`: a method call, its receiver read back over `a.b.` tokens
            Some(".") => {
                let recv = token_recv(&tokens[..at - 1], src);
                push_site(facts, scope, SiteKind::Macro, vec![name], Some(recv), *token);
            }
            // `a::b::name (`: a path call
            Some("::") => {
                let mut path = vec![name];
                let mut back = at;
                while back >= 2 && tokens[back - 1].kind() == "::" {
                    let segment = tokens[back - 2];
                    if !matches!(
                        segment.kind(),
                        "identifier" | "self" | "crate" | "super" | "Self"
                    ) && text(segment, src) != "Self"
                    {
                        break;
                    }
                    path.insert(0, text(segment, src));
                    back -= 2;
                }
                push_site(facts, scope, SiteKind::Macro, path, None, *token);
            }
            _ => push_site(facts, scope, SiteKind::Macro, vec![name], None, *token),
        }
    }
}

/// A receiver read back from the tokens before a `.name (`: `self.a.b` or `x.a`
///
/// # Arguments
///
/// * `tokens` - The tokens before the `.`
/// * `src` - The file's bytes
fn token_recv(tokens: &[Node], src: &[u8]) -> Recv {
    // names joined by dots, read from the end back
    let mut names = Vec::new();
    let mut at = tokens.len();
    while at > 0 {
        let token = tokens[at - 1];
        let word = text(token, src);
        if !(token.kind() == "identifier" || word == "self") {
            return Recv::Unknown;
        }
        names.insert(0, word);
        at -= 1;
        // another dot before it continues the chain
        if at > 0 && tokens[at - 1].kind() == "." {
            at -= 1;
        } else {
            break;
        }
    }
    // a name led by `self` or a local, then its fields
    let mut names = names.into_iter();
    let mut recv = match names.next() {
        Some(first) if first == "self" => Recv::SelfValue,
        Some(first) => Recv::Var(first),
        None => return Recv::Unknown,
    };
    for name in names {
        recv = Recv::Field(Box::new(recv), name);
    }
    recv
}
