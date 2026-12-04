//! What one Rust file says for resolving its edges (C192), read with tree-sitter from the tree
//! its items were found in: each item's facts, its `use` lines, the locals its fns bind, and
//! every reference in it a resolver turns into an edge
//!
//! - **The items are the code's.** The walk runs over the tree [`super::code`] named the items
//!   in, and each node it found an item at is that item here too, so an edge's ends are named as
//!   an ingest names items. An item declared in a fn's body, such as a test's own struct, is
//!   kept for resolving, an edge to it landing on the item around it.
//! - **References are of eight kinds:** a call on a path, a method call, `name (` among a macro's
//!   tokens, a type named, a struct built, a path named as a value, an impl's trait, and an
//!   impl's member as its trait's.
//! - **Locals are kept with their scopes**, as byte ranges: a `let` from the end of its
//!   statement to the end of its block, a param over its fn's body, a closure's param over the
//!   closure, and the names `for`, `if let`, `while let` and a match arm bind. Each name of a
//!   tuple or a tuple-struct pattern takes its element's type, so `State(serves): State<S>` binds
//!   `serves` to an `S`.

use reef_api::outline::ItemKind;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use tree_sitter::Node;

use super::code::Items;

/// A type as it is written, kept as its shape so it can be resolved later
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum TypeExpr {
    /// A path, such as `crate::a::Store<T>`, with its generic arguments
    Path(Vec<String>, Vec<TypeExpr>),
    /// A reference or a pointer to a type
    Ref(Box<TypeExpr>),
    /// `dyn A + B` or `impl A + B`, by the traits' paths
    Bounds(Vec<Vec<String>>),
    /// A tuple of types
    Tuple(Vec<TypeExpr>),
    /// The element of a tuple, or the positional field of a tuple struct, at an index
    Elem(Box<TypeExpr>, u32),
    /// Anything else: an array, a fn pointer
    Other,
}

/// A fn's signature, as written, its params kept as locals
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FnSig {
    /// Whether it takes `self`
    pub has_self: bool,
    /// What it returns
    pub ret: Option<TypeExpr>,
    /// Each of its own generic params' trait bounds, from its list and its where clause
    pub bounds: Vec<(String, Vec<Vec<String>>)>,
}

/// One item of a file, as the resolver reads it
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Fact {
    /// What kind of item it is
    pub kind: ItemKind,
    /// Its own name, such as `items`; empty for the file's own module
    pub name: String,
    /// The inline modules it is in
    pub module: Vec<String>,
    /// The type or trait it is a member of: an impl's type's last name, a trait's name, or the
    /// enum or struct of a variant or a field
    pub owner: Option<String>,
    /// The type of the impl it is in, or an impl's own, as written
    pub owner_written: Option<TypeExpr>,
    /// The trait the impl it is in implements, or an impl's own, as written
    pub via: Option<Vec<String>>,
    /// Whether it is declared in a trait's body
    pub in_trait: bool,
    /// The file's item it is, if it is one, by its index among them
    pub code: Option<u32>,
    /// The file's item an edge to it lands on: itself, or the one its body is in
    pub home: u32,
    /// The file's item it is declared in, for a file's item: its module, type, trait or impl
    pub parent: Option<u32>,
    /// A fn's signature
    pub sig: Option<FnSig>,
    /// A struct's or a variant's fields, with their types: the named by name, the positional
    /// by `0`, `1` and so on
    pub fields: Vec<(String, TypeExpr)>,
    /// The generic params in scope from what it is declared in or is, with their bounds
    pub bounds: Vec<(String, Vec<Vec<String>>)>,
}

/// One name a `use` line brings into scope
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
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

/// What a value is, as far as the parse can tell, so its type can be found
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Recv {
    /// `self`
    SelfValue,
    /// A local name
    Var(String),
    /// A field of another value, such as `self.cache`
    Field(Box<Recv>, String),
    /// What a path call returns, such as `Store::new(..)`
    PathCall(Vec<String>),
    /// What a method call returns, such as `self.cache.get(..)`
    MethodCall(Box<Recv>, String),
    /// A struct built in place, such as `Store { .. }`
    Struct(Vec<String>),
    /// `x?`
    Try(Box<Recv>),
    /// The element of a tuple, or a tuple struct's or variant's positional field, at an index
    Elem(Box<Recv>, u32),
    /// Anything else
    Unknown,
}

/// What kind of reference one is
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum RefKind {
    /// A call on a path, such as `foo()`, `a::b::foo()` or `Type::new()`
    Path,
    /// A method call, such as `x.m()`
    Method,
    /// `name (`, `path::name (` or `.name (` among a macro's tokens
    Macro,
    /// A type named, in a signature, a field, an impl's head, an alias or a `let`
    Type,
    /// A struct built, such as `Store { .. }`
    Struct,
    /// A path named as a value: a unit variant, a constant, a fn passed as a value
    Value,
    /// The trait an impl implements
    Trait,
    /// An impl's member, as its trait's member of the same name
    Member,
}

impl RefKind {
    /// Whether it is a call
    pub fn is_call(self) -> bool {
        matches!(self, RefKind::Path | RefKind::Method | RefKind::Macro)
    }
}

/// One reference: a name written in the file that a resolver turns into an edge
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Ref {
    /// What kind of reference it is
    pub kind: RefKind,
    /// The path as written, its last segment the name; a method call's is its name alone
    pub path: Vec<String>,
    /// A method call's receiver
    pub recv: Option<Recv>,
    /// The item it is written in, by its index among the facts' items
    pub from: u32,
    /// The 0-based line of its name
    pub line: u32,
    /// Its name's byte column in that line
    pub col: u32,
    /// Its name's byte offset in the file
    pub byte: u32,
}

/// A name a fn binds, with where it is in scope
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Local {
    /// The fn it is bound in, by its index among the facts' items
    pub from: u32,
    /// The name
    pub name: String,
    /// The first byte it is in scope at
    pub start: u32,
    /// The byte its scope ends before
    pub end: u32,
    /// Where its value is, so only the locals before it type that value
    pub at: u32,
    /// Its type, if it is written
    pub ty: Option<TypeExpr>,
    /// Its value, if it has one
    pub value: Option<Recv>,
}

/// Everything the parse found in one file for resolving
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Facts {
    /// Its items: the file's own, each the item at its index there, and those declared in fn
    /// bodies, in the order they are written
    pub items: Vec<Fact>,
    /// The file's items' names, by their index there, as an ingest names them
    pub names: Vec<String>,
    /// Its `use` lines' names
    pub uses: Vec<UseDecl>,
    /// The modules its `mod name;` lines mount
    pub mods: Vec<String>,
    /// Its references
    pub refs: Vec<Ref>,
    /// The names its fns bind
    pub locals: Vec<Local>,
}

/// The words a macro's `name (` can't be a call on
const KEYWORDS: &[&str] = &[
    "if", "while", "match", "return", "in", "for", "loop", "move", "as", "let", "fn", "mut", "ref",
    "where", "impl", "dyn", "unsafe", "async", "await", "else", "struct", "enum", "type", "pub",
    "use", "mod", "const", "static", "true", "false", "break", "continue", "trait", "extern",
    "crate", "super", "self", "Self",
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
    /// The generic params of what is around it, with their bounds
    bounds: Vec<(String, Vec<Vec<String>>)>,
    /// The innermost item around it, by its index among the facts' items
    from: Option<u32>,
    /// The innermost of the file's items around it, by its index among them
    home: u32,
    /// Whether it is in a fn's body or a constant's value, where items aren't the file's
    in_body: bool,
}

/// The walk's state: the tree's items, and the facts found so far
struct Walk<'a> {
    /// The file's bytes
    src: &'a [u8],
    /// Each of the file's items by its node's id
    code: HashMap<usize, u32>,
    /// The facts found so far
    facts: Facts,
}

/// Reads a parsed file's facts, its items being those the code walk found in the same tree
///
/// # Arguments
///
/// * `root` - The file's root node
/// * `text` - The file's text
/// * `items` - The file's items, as the code walk found them in this tree
pub(super) fn read(root: Node, text: &str, items: &Items) -> Facts {
    let mut walk = Walk {
        src: text.as_bytes(),
        code: items
            .ids
            .iter()
            .enumerate()
            .map(|(at, id)| (*id, at as u32))
            .collect(),
        facts: Facts {
            names: items.items.iter().map(|item| item.name.clone()).collect(),
            ..Facts::default()
        },
    };
    // the file's own module first, then everything in it
    let module = walk.push_fact(root, ItemKind::Mod, String::new(), &Scope::default());
    walk.facts.items[module as usize].parent = None;
    let scope = Scope {
        from: Some(module),
        ..Scope::default()
    };
    walk.walk(root, &scope);
    walk.facts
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
        "type_identifier"
        | "scoped_type_identifier"
        | "primitive_type"
        | "identifier"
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
            TypeExpr::Bounds(
                inner
                    .map(|inner| bound_paths(inner, src))
                    .unwrap_or_default(),
            )
        }
        // `(A, B)`: each element
        "tuple_type" => {
            let mut cursor = node.walk();
            TypeExpr::Tuple(
                node.named_children(&mut cursor)
                    .map(|element| type_expr(element, src))
                    .collect(),
            )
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
    // `<T: A + B>`, a lifetime left out
    if let Some(list) = node.child_by_field_name("type_parameters") {
        let mut cursor = list.walk();
        for param in list.named_children(&mut cursor) {
            if param.kind() == "lifetime_parameter" {
                continue;
            }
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

/// The last name of the type an impl block is for, without generics or references
///
/// # Arguments
///
/// * `ty` - The type as written
fn last_name(ty: &TypeExpr) -> String {
    match ty {
        TypeExpr::Path(path, _) => path.last().cloned().unwrap_or_default(),
        TypeExpr::Ref(inner) | TypeExpr::Elem(inner, _) => last_name(inner),
        TypeExpr::Bounds(traits) => traits
            .first()
            .and_then(|path| path.last().cloned())
            .unwrap_or_default(),
        TypeExpr::Tuple(_) | TypeExpr::Other => String::new(),
    }
}

/// Every path a type names, its arguments' and its bounds' too, each a type reference
///
/// # Arguments
///
/// * `ty` - The type
/// * `paths` - Where the paths go
fn type_paths(ty: &TypeExpr, paths: &mut Vec<Vec<String>>) {
    match ty {
        TypeExpr::Path(path, args) => {
            paths.push(path.clone());
            for arg in args {
                type_paths(arg, paths);
            }
        }
        TypeExpr::Ref(inner) => type_paths(inner, paths),
        TypeExpr::Bounds(traits) => paths.extend(traits.iter().cloned()),
        TypeExpr::Tuple(elements) => {
            for element in elements {
                type_paths(element, paths);
            }
        }
        // a pattern's element was named by the type it is the element of
        TypeExpr::Elem(..) | TypeExpr::Other => {}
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
                "generic_function" => function.child_by_field_name("function").unwrap_or(function),
                _ => function,
            };
            match function.kind() {
                "identifier" | "scoped_identifier" => Recv::PathCall(path_segments(function, src)),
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
        "reference_expression"
        | "unary_expression"
        | "parenthesized_expression"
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

/// Whether a node is a type, which is never walked for values
///
/// # Arguments
///
/// * `kind` - The node's kind
fn is_type_node(kind: &str) -> bool {
    matches!(
        kind,
        "type_identifier"
            | "scoped_type_identifier"
            | "generic_type"
            | "reference_type"
            | "pointer_type"
            | "tuple_type"
            | "array_type"
            | "function_type"
            | "dynamic_type"
            | "abstract_type"
            | "bounded_type"
            | "primitive_type"
            | "unit_type"
            | "never_type"
            | "qualified_type"
            | "bracketed_type"
    )
}

/// The elements of a tuple or a tuple-struct pattern, `_` among them, its punctuation left out
///
/// # Arguments
///
/// * `pattern` - The pattern's node
fn elements(pattern: Node) -> Vec<Node> {
    let mut cursor = pattern.walk();
    pattern
        .children(&mut cursor)
        .filter(|child| {
            !matches!(
                child.kind(),
                "(" | ")" | "," | "line_comment" | "block_comment"
            )
        })
        .collect()
}

/// The end of the innermost node around one of some kinds, or of the node itself if none is
///
/// # Arguments
///
/// * `node` - The node
/// * `kinds` - The kinds
fn end_of_enclosing(node: Node, kinds: &[&str]) -> usize {
    let mut current = node.parent();
    while let Some(above) = current {
        if kinds.contains(&above.kind()) {
            return above.end_byte();
        }
        current = above.parent();
    }
    node.end_byte()
}

impl Walk<'_> {
    /// Adds an item's facts, the file's item at its node if it is one, and returns its index
    ///
    /// # Arguments
    ///
    /// * `node` - The item's node
    /// * `kind` - The item's kind
    /// * `name` - Its own name
    /// * `scope` - Where it is
    fn push_fact(&mut self, node: Node, kind: ItemKind, name: String, scope: &Scope) -> u32 {
        // a member's owner is its impl's type or its trait
        let owner = match (&scope.owner, &scope.in_trait) {
            (Some((owner, _)), _) => Some(owner.clone()),
            (None, Some(name)) => Some(name.clone()),
            (None, None) => None,
        };
        // the file's item at this node, if one is, outside every body
        let code = if scope.in_body {
            None
        } else {
            self.code.get(&node.id()).copied()
        };
        self.facts.items.push(Fact {
            kind,
            name,
            module: scope.module.clone(),
            owner,
            owner_written: scope.owner.as_ref().map(|(_, written)| written.clone()),
            via: scope.via.clone(),
            in_trait: scope.in_trait.is_some(),
            code,
            home: code.unwrap_or(scope.home),
            parent: code.map(|_| scope.home),
            sig: None,
            fields: Vec::new(),
            bounds: scope.bounds.clone(),
        });
        (self.facts.items.len() - 1) as u32
    }

    /// The scope inside an item: its own module, from it, and at its home
    ///
    /// # Arguments
    ///
    /// * `scope` - The scope it is in
    /// * `fact` - The item's index among the facts' items
    fn inside(&self, scope: &Scope, fact: u32) -> Scope {
        Scope {
            module: scope.module.clone(),
            from: Some(fact),
            home: self.facts.items[fact as usize].home,
            in_body: scope.in_body,
            ..Scope::default()
        }
    }

    /// Adds a reference at a node, from the innermost item around it
    ///
    /// # Arguments
    ///
    /// * `kind` - The reference's kind
    /// * `path` - Its path as written
    /// * `recv` - A method call's receiver
    /// * `name` - The node of its name
    /// * `from` - The item it is from
    fn push_ref(
        &mut self,
        kind: RefKind,
        path: Vec<String>,
        recv: Option<Recv>,
        name: Node,
        from: Option<u32>,
    ) {
        // a reference outside every item is from none
        let Some(from) = from else {
            return;
        };
        if path.is_empty() {
            return;
        }
        self.facts.refs.push(Ref {
            kind,
            path,
            recv,
            from,
            line: name.start_position().row as u32,
            col: name.start_position().column as u32,
            byte: name.start_byte() as u32,
        });
    }

    /// Adds a type reference for each path a type names
    ///
    /// # Arguments
    ///
    /// * `ty` - The type
    /// * `node` - The type's node
    /// * `from` - The item it is from
    fn push_types(&mut self, ty: &TypeExpr, node: Node, from: Option<u32>) {
        let mut paths = Vec::new();
        type_paths(ty, &mut paths);
        for path in paths {
            self.push_ref(RefKind::Type, path, None, node, from);
        }
    }

    /// Adds the trait references a set of bounds names
    ///
    /// # Arguments
    ///
    /// * `bounds` - The bounds
    /// * `node` - The node they are written in
    /// * `from` - The item they are from
    fn push_bounds(&mut self, bounds: &[(String, Vec<Vec<String>>)], node: Node, from: u32) {
        for (_, traits) in bounds {
            for path in traits {
                self.push_ref(RefKind::Type, path.clone(), None, node, Some(from));
            }
        }
    }

    /// Adds a member of a trait's impl as its trait's member of the same name
    ///
    /// # Arguments
    ///
    /// * `name` - The member's name's node
    /// * `scope` - Where it is
    /// * `fact` - The member's index among the facts' items
    fn push_member(&mut self, name: Node, scope: &Scope, fact: u32) {
        if let (Some(via), Some(_)) = (&scope.via, &scope.owner) {
            let mut path = via.clone();
            path.push(text(name, self.src));
            self.push_ref(RefKind::Member, path, None, name, Some(fact));
        }
    }

    /// Adds a local for each name a pattern binds, its type and value followed into tuple and
    /// tuple-struct patterns
    ///
    /// # Arguments
    ///
    /// * `pattern` - The pattern's node
    /// * `ty` - Its type, if it is written
    /// * `value` - Its value, if it has one
    /// * `(start, end, at)` - Where its names are in scope, and where its value is
    /// * `from` - The fn it is bound in
    fn bind(
        &mut self,
        pattern: Node,
        ty: Option<TypeExpr>,
        value: Option<Recv>,
        (start, end, at): (usize, usize, usize),
        from: u32,
    ) {
        match pattern.kind() {
            // a plain name, or a struct pattern's shorthand field
            "identifier" | "shorthand_field_identifier" => self.facts.locals.push(Local {
                from,
                name: text(pattern, self.src),
                start: start as u32,
                end: end as u32,
                at: at as u32,
                ty,
                value,
            }),
            // `mut x`, `ref x`, `&x` and `x @ ..` bind what they wrap
            "mut_pattern" | "ref_pattern" | "reference_pattern" | "captured_pattern" => {
                if let Some(inner) = pattern.named_child(0) {
                    self.bind(inner, ty, value, (start, end, at), from);
                }
            }
            // `(a, b)`: each element its element of the type and the value
            "tuple_pattern" => {
                let elements = elements(pattern);
                for (index, element) in elements.into_iter().enumerate() {
                    let index = index as u32;
                    let ty = match &ty {
                        Some(TypeExpr::Tuple(types)) => types.get(index as usize).cloned(),
                        Some(other) => Some(TypeExpr::Elem(Box::new(other.clone()), index)),
                        None => None,
                    };
                    let value = value
                        .as_ref()
                        .map(|value| Recv::Elem(Box::new(value.clone()), index));
                    self.bind(element, ty, value, (start, end, at), from);
                }
            }
            // `Name(a, b)`: each its positional field of the type, or of the pattern's own path
            "tuple_struct_pattern" => {
                let own = pattern
                    .child_by_field_name("type")
                    .map(|path| TypeExpr::Path(path_segments(path, self.src), Vec::new()));
                // `Err(e)` binds a result's error, its second argument
                let shift = match &own {
                    Some(TypeExpr::Path(path, _))
                        if path.last().is_some_and(|last| last == "Err") =>
                    {
                        1
                    }
                    _ => 0,
                };
                let base = ty.or(own);
                let path = pattern.child_by_field_name("type").map(|path| path.id());
                let elements: Vec<Node> = elements(pattern)
                    .into_iter()
                    .filter(|child| Some(child.id()) != path)
                    .collect();
                for (index, element) in elements.into_iter().enumerate() {
                    let index = index as u32;
                    let ty = base
                        .as_ref()
                        .map(|base| TypeExpr::Elem(Box::new(base.clone()), index));
                    let value = value
                        .as_ref()
                        .map(|value| Recv::Elem(Box::new(value.clone()), index + shift));
                    self.bind(element, ty, value, (start, end, at), from);
                }
            }
            // a struct pattern, a slice, an or-pattern and the rest bind names of no known type
            "struct_pattern" | "slice_pattern" | "or_pattern" => {
                let mut cursor = pattern.walk();
                let children: Vec<Node> = pattern.named_children(&mut cursor).collect();
                for child in children {
                    let target = match child.kind() {
                        "field_pattern" => child
                            .child_by_field_name("pattern")
                            .or_else(|| child.child_by_field_name("name")),
                        _ => Some(child),
                    };
                    if let Some(target) = target
                        && !is_type_node(target.kind())
                        && target.kind() != "scoped_identifier"
                    {
                        self.bind(target, None, None, (start, end, at), from);
                    }
                }
            }
            _ => {}
        }
    }

    /// Walks a node's children
    ///
    /// # Arguments
    ///
    /// * `node` - The node
    /// * `scope` - Where it is
    fn walk(&mut self, node: Node, scope: &Scope) {
        let mut cursor = node.walk();
        let children: Vec<Node> = node.children(&mut cursor).collect();
        for child in children {
            self.visit(child, scope);
        }
    }

    /// Visits one node: records what it is, then walks into it
    ///
    /// # Arguments
    ///
    /// * `node` - The node
    /// * `scope` - Where it is
    fn visit(&mut self, node: Node, scope: &Scope) {
        let src = self.src;
        match node.kind() {
            // attributes, comments and macro rules hold no references
            "attribute_item" | "inner_attribute_item" | "line_comment" | "block_comment" => {}
            "macro_definition" => {
                if let Some(name) = node.child_by_field_name("name") {
                    self.push_fact(node, ItemKind::Macro, text(name, src), scope);
                }
            }
            "mod_item" => self.visit_mod(node, scope),
            "impl_item" => self.visit_impl(node, scope),
            "trait_item" => self.visit_trait(node, scope),
            "function_item" | "function_signature_item" => self.visit_fn(node, scope),
            "struct_item" | "union_item" => self.visit_struct(node, scope),
            "enum_item" => self.visit_enum(node, scope),
            "type_item" | "associated_type" | "const_item" | "static_item" => {
                self.visit_typed(node, scope)
            }
            "use_declaration" => {
                if let Some(argument) = node.child_by_field_name("argument") {
                    read_use(argument, &[], &scope.module, src, &mut self.facts.uses);
                }
            }
            "let_declaration" => self.visit_let(node, scope),
            "closure_expression" => self.visit_closure(node, scope),
            "for_expression" => {
                // its pattern binds over the loop, its value read first
                if let (Some(pattern), Some(from)) =
                    (node.child_by_field_name("pattern"), scope.from)
                {
                    let range = (pattern.end_byte(), node.end_byte(), node.start_byte());
                    self.bind(pattern, None, None, range, from);
                }
                for field in ["value", "body"] {
                    if let Some(child) = node.child_by_field_name(field) {
                        self.visit(child, scope);
                    }
                }
            }
            "let_condition" => {
                // `if let` and `while let` bind over what they guard
                let value = node.child_by_field_name("value");
                if let (Some(pattern), Some(from)) =
                    (node.child_by_field_name("pattern"), scope.from)
                {
                    let end = end_of_enclosing(node, &["if_expression", "while_expression"]);
                    let recv = value.map(|value| recv_of(value, src));
                    let range = (node.end_byte(), end, node.start_byte());
                    self.bind(pattern, None, recv, range, from);
                    self.visit_pattern(pattern, scope);
                }
                if let Some(value) = value {
                    self.visit(value, scope);
                }
            }
            "match_expression" => {
                // each arm's pattern binds over the arm, from the value matched
                let value = node.child_by_field_name("value");
                let recv = value.map(|value| recv_of(value, src));
                if let Some(value) = value {
                    self.visit(value, scope);
                }
                if let Some(body) = node.child_by_field_name("body") {
                    let mut cursor = body.walk();
                    let arms: Vec<Node> = body.named_children(&mut cursor).collect();
                    for arm in arms {
                        if arm.kind() != "match_arm" {
                            self.visit(arm, scope);
                            continue;
                        }
                        let pattern = arm
                            .child_by_field_name("pattern")
                            .and_then(|pattern| pattern.named_child(0));
                        if let (Some(pattern), Some(from)) = (pattern, scope.from) {
                            let range = (arm.start_byte(), arm.end_byte(), node.start_byte());
                            self.bind(pattern, None, recv.clone(), range, from);
                        }
                        self.walk(arm, scope);
                    }
                }
            }
            "call_expression" => self.visit_call(node, scope),
            "macro_invocation" => {
                // a macro's tokens, and any macro calls nested in them
                let mut cursor = node.walk();
                let children: Vec<Node> = node.children(&mut cursor).collect();
                for child in children {
                    if child.kind() == "token_tree" {
                        self.read_tokens(child, scope);
                    }
                }
            }
            "struct_expression" => {
                // the struct built, then its fields' values
                if let Some(name) = node.child_by_field_name("name") {
                    let path = path_segments(name, src);
                    self.push_ref(RefKind::Struct, path, None, name, scope.from);
                    if let Some(args) = name.child_by_field_name("type_arguments") {
                        self.visit_type_args(args, scope);
                    }
                }
                if let Some(body) = node.child_by_field_name("body") {
                    self.walk(body, scope);
                }
            }
            "type_arguments" => self.visit_type_args(node, scope),
            "scoped_identifier" => {
                // a path named as a value, its prefix no value of its own
                let path = path_segments(node, src);
                let name = node.child_by_field_name("name").unwrap_or(node);
                self.push_ref(RefKind::Value, path, None, name, scope.from);
            }
            "identifier" => {
                // a capitalized name is a unit struct, a variant or a constant
                let name = text(node, src);
                if name.starts_with(|first: char| first.is_ascii_uppercase()) {
                    self.push_ref(RefKind::Value, vec![name], None, node, scope.from);
                }
            }
            "type_cast_expression" => {
                if let Some(value) = node.child_by_field_name("value") {
                    self.visit(value, scope);
                }
            }
            kind if is_type_node(kind) => {}
            _ => self.walk(node, scope),
        }
    }

    /// Visits a pattern for the paths it names as values, its bindings bound elsewhere
    ///
    /// # Arguments
    ///
    /// * `pattern` - The pattern's node
    /// * `scope` - Where it is
    fn visit_pattern(&mut self, pattern: Node, scope: &Scope) {
        match pattern.kind() {
            // a plain name binds, so it is no value
            "identifier" => {
                let name = text(pattern, self.src);
                if name.starts_with(|first: char| first.is_ascii_uppercase()) {
                    self.visit(pattern, scope);
                }
            }
            _ => self.walk(pattern, scope),
        }
    }

    /// Adds a type reference for each type argument of a generic call or type
    ///
    /// # Arguments
    ///
    /// * `args` - The `type_arguments` node
    /// * `scope` - Where it is
    fn visit_type_args(&mut self, args: Node, scope: &Scope) {
        let mut cursor = args.walk();
        let types: Vec<Node> = args.named_children(&mut cursor).collect();
        for ty in types {
            let expr = type_expr(ty, self.src);
            self.push_types(&expr, ty, scope.from);
        }
    }

    /// Visits a module: a `mod name;` line mounts a file, and an inline one's body is a scope
    /// of its own
    ///
    /// # Arguments
    ///
    /// * `node` - The module's node
    /// * `scope` - Where it is
    fn visit_mod(&mut self, node: Node, scope: &Scope) {
        let Some(name) = node.child_by_field_name("name") else {
            return;
        };
        let name = text(name, self.src);
        let Some(body) = node.child_by_field_name("body") else {
            // `mod foo;` in the file's own module mounts `foo`'s file
            if scope.module.is_empty() && !scope.in_body {
                self.facts.mods.push(name);
            }
            return;
        };
        let fact = self.push_fact(node, ItemKind::Mod, name.clone(), scope);
        let mut inner = self.inside(scope, fact);
        inner.module.push(name);
        self.walk(body, &inner);
    }

    /// Visits an impl block: it uses its type and implements its trait, and owns its members
    ///
    /// # Arguments
    ///
    /// * `node` - The impl's node
    /// * `scope` - Where it is
    fn visit_impl(&mut self, node: Node, scope: &Scope) {
        let src = self.src;
        let ty = node
            .child_by_field_name("type")
            .map(|ty| type_expr(ty, src))
            .unwrap_or(TypeExpr::Other);
        let via = node
            .child_by_field_name("trait")
            .map(|path| path_segments(path, src));
        let bounds = generic_bounds(node, src);
        // the impl itself, with its type and trait as written
        let plain = Scope {
            bounds: bounds.clone(),
            ..scope.clone()
        };
        let fact = self.push_fact(node, ItemKind::Impl, last_name(&ty), &plain);
        {
            let impl_fact = &mut self.facts.items[fact as usize];
            impl_fact.owner_written = Some(ty.clone());
            impl_fact.via = via.clone();
        }
        // it uses its type and its bounds' traits, and implements its trait
        if let Some(type_node) = node.child_by_field_name("type") {
            self.push_types(&ty, type_node, Some(fact));
        }
        if let (Some(via), Some(trait_node)) = (&via, node.child_by_field_name("trait")) {
            self.push_ref(RefKind::Trait, via.clone(), None, trait_node, Some(fact));
            if let Some(args) = trait_node.child_by_field_name("type_arguments") {
                let inner = self.inside(scope, fact);
                self.visit_type_args(args, &inner);
            }
        }
        self.push_bounds(&bounds, node, fact);
        // its members are owned by its type, through its trait if it names one
        let inner = Scope {
            owner: Some((last_name(&ty), ty)),
            via,
            bounds,
            ..self.inside(scope, fact)
        };
        if let Some(body) = node.child_by_field_name("body") {
            self.walk(body, &inner);
        }
    }

    /// Visits a trait: it uses its supertraits, and owns what its body declares
    ///
    /// # Arguments
    ///
    /// * `node` - The trait's node
    /// * `scope` - Where it is
    fn visit_trait(&mut self, node: Node, scope: &Scope) {
        let src = self.src;
        let Some(name) = node.child_by_field_name("name") else {
            return;
        };
        let name = text(name, src);
        let bounds = generic_bounds(node, src);
        let plain = Scope {
            bounds: bounds.clone(),
            ..scope.clone()
        };
        let fact = self.push_fact(node, ItemKind::Trait, name.clone(), &plain);
        self.push_bounds(&bounds, node, fact);
        if let Some(supers) = node.child_by_field_name("bounds") {
            for path in bound_paths(supers, src) {
                self.push_ref(RefKind::Type, path, None, supers, Some(fact));
            }
        }
        let inner = Scope {
            in_trait: Some(name),
            bounds,
            ..self.inside(scope, fact)
        };
        if let Some(body) = node.child_by_field_name("body") {
            self.walk(body, &inner);
        }
    }

    /// Visits a fn: its signature's types and params, then its body, whose references are its
    /// own and where a fn inside is no member of the impl around it
    ///
    /// # Arguments
    ///
    /// * `node` - The fn's node
    /// * `scope` - Where it is
    fn visit_fn(&mut self, node: Node, scope: &Scope) {
        let src = self.src;
        let Some(name) = node.child_by_field_name("name") else {
            return;
        };
        let fact = self.push_fact(node, ItemKind::Fn, text(name, src), scope);
        let mut sig = FnSig {
            bounds: generic_bounds(node, src),
            ret: node
                .child_by_field_name("return_type")
                .map(|ret| type_expr(ret, src)),
            ..FnSig::default()
        };
        // its return type and its bounds' traits are types it uses
        if let (Some(ret), Some(ret_node)) = (&sig.ret, node.child_by_field_name("return_type")) {
            self.push_types(ret, ret_node, Some(fact));
        }
        self.push_bounds(&sig.bounds.clone(), node, fact);
        self.push_member(name, scope, fact);
        // each param is a local over the body, and its type one it uses
        let body = node.child_by_field_name("body");
        let range = body.map_or((0, 0, 0), |body| {
            (body.start_byte(), body.end_byte(), body.start_byte())
        });
        if let Some(params) = node.child_by_field_name("parameters") {
            let mut cursor = params.walk();
            let params: Vec<Node> = params.named_children(&mut cursor).collect();
            for param in params {
                match param.kind() {
                    "self_parameter" => sig.has_self = true,
                    "parameter" => {
                        let ty = param.child_by_field_name("type");
                        let expr = ty.map(|ty| type_expr(ty, src));
                        if let (Some(expr), Some(ty)) = (&expr, ty) {
                            self.push_types(expr, ty, Some(fact));
                        }
                        if let Some(pattern) = param.child_by_field_name("pattern") {
                            self.bind(pattern, expr, None, range, fact);
                        }
                    }
                    _ => {}
                }
            }
        }
        self.facts.items[fact as usize].sig = Some(sig);
        // its body's references are its own
        if let Some(body) = body {
            let inner = Scope {
                in_body: true,
                ..self.inside(scope, fact)
            };
            self.walk(body, &inner);
        }
    }

    /// Visits a struct or a union: its fields' types, each named field an item of its own
    ///
    /// # Arguments
    ///
    /// * `node` - The type's node
    /// * `scope` - Where it is
    fn visit_struct(&mut self, node: Node, scope: &Scope) {
        let src = self.src;
        let Some(name) = node.child_by_field_name("name") else {
            return;
        };
        let kind = match node.kind() {
            "struct_item" => ItemKind::Struct,
            _ => ItemKind::Union,
        };
        let name = text(name, src);
        let bounds = generic_bounds(node, src);
        let plain = Scope {
            module: scope.module.clone(),
            from: scope.from,
            home: scope.home,
            in_body: scope.in_body,
            bounds: bounds.clone(),
            ..Scope::default()
        };
        let fact = self.push_fact(node, kind, name.clone(), &plain);
        self.push_bounds(&bounds, node, fact);
        let Some(body) = node.child_by_field_name("body") else {
            return;
        };
        // each field's type, by its name or its place
        let owned = Scope {
            owner: Some((name.clone(), TypeExpr::Path(vec![name], Vec::new()))),
            bounds,
            ..self.inside(&plain, fact)
        };
        let fields = self.read_fields(body, &owned, fact);
        self.facts.items[fact as usize].fields = fields;
    }

    /// Reads a body of fields: each named one an item of the type's, and each one's type a type
    /// the field, or the type for a positional one, uses
    ///
    /// # Arguments
    ///
    /// * `body` - The fields' node
    /// * `owned` - The scope of the type's members
    /// * `owner` - The type's or variant's index among the facts' items
    fn read_fields(&mut self, body: Node, owned: &Scope, owner: u32) -> Vec<(String, TypeExpr)> {
        let src = self.src;
        let mut fields = Vec::new();
        let mut cursor = body.walk();
        let children: Vec<Node> = body.named_children(&mut cursor).collect();
        let mut position = 0;
        for child in children {
            match (body.kind(), child.kind()) {
                // a named field is an item of its own, owned by its type
                ("field_declaration_list", "field_declaration") => {
                    let (Some(name), Some(ty)) = (
                        child.child_by_field_name("name"),
                        child.child_by_field_name("type"),
                    ) else {
                        continue;
                    };
                    let name = text(name, src);
                    let expr = type_expr(ty, src);
                    let field = if owned.in_body {
                        owner
                    } else {
                        // a variant's named fields are no items of their own
                        match self.code.get(&child.id()) {
                            Some(_) => {
                                let mut member = owned.clone();
                                member.in_trait = None;
                                self.push_fact(child, ItemKind::Field, name.clone(), &member)
                            }
                            None => owner,
                        }
                    };
                    self.push_types(&expr, ty, Some(field));
                    fields.push((name, expr));
                }
                // a positional field is named by its place, its type the owner's
                ("ordered_field_declaration_list", kind)
                    if !matches!(
                        kind,
                        "attribute_item" | "visibility_modifier" | "line_comment" | "block_comment"
                    ) =>
                {
                    let expr = type_expr(child, src);
                    self.push_types(&expr, child, Some(owner));
                    fields.push((position.to_string(), expr));
                    position += 1;
                }
                _ => {}
            }
        }
        fields
    }

    /// Visits an enum: each variant an item owned by it, with its fields' types
    ///
    /// # Arguments
    ///
    /// * `node` - The enum's node
    /// * `scope` - Where it is
    fn visit_enum(&mut self, node: Node, scope: &Scope) {
        let src = self.src;
        let Some(name) = node.child_by_field_name("name") else {
            return;
        };
        let name = text(name, src);
        let bounds = generic_bounds(node, src);
        let plain = Scope {
            module: scope.module.clone(),
            from: scope.from,
            home: scope.home,
            in_body: scope.in_body,
            bounds: bounds.clone(),
            ..Scope::default()
        };
        let fact = self.push_fact(node, ItemKind::Enum, name.clone(), &plain);
        self.push_bounds(&bounds, node, fact);
        let owned = Scope {
            owner: Some((name.clone(), TypeExpr::Path(vec![name], Vec::new()))),
            bounds,
            ..self.inside(&plain, fact)
        };
        let Some(body) = node.child_by_field_name("body") else {
            return;
        };
        let mut cursor = body.walk();
        let variants: Vec<Node> = body.named_children(&mut cursor).collect();
        for variant in variants {
            if variant.kind() != "enum_variant" {
                continue;
            }
            let Some(variant_name) = variant.child_by_field_name("name") else {
                continue;
            };
            let at = self.push_fact(variant, ItemKind::Variant, text(variant_name, src), &owned);
            // its fields, by name or place, are its own and no items
            if let Some(fields) = variant.child_by_field_name("body") {
                let mut inner = self.inside(&owned, at);
                inner.in_body = true;
                let found = self.read_fields(fields, &inner, at);
                self.facts.items[at as usize].fields = found;
            }
        }
    }

    /// Visits a type alias, an associated type, a constant or a static: its type, and a
    /// constant's or a static's value, whose references are its own
    ///
    /// # Arguments
    ///
    /// * `node` - The item's node
    /// * `scope` - Where it is
    fn visit_typed(&mut self, node: Node, scope: &Scope) {
        let src = self.src;
        let kind = match node.kind() {
            "const_item" => ItemKind::Const,
            "static_item" => ItemKind::Static,
            _ => ItemKind::Type,
        };
        let Some(name) = node.child_by_field_name("name") else {
            return;
        };
        let bounds = generic_bounds(node, src);
        let fact = self.push_fact(node, kind, text(name, src), scope);
        self.push_member(name, scope, fact);
        self.push_bounds(&bounds, node, fact);
        if let Some(ty) = node.child_by_field_name("type") {
            let expr = type_expr(ty, src);
            self.push_types(&expr, ty, Some(fact));
        }
        if let Some(value) = node.child_by_field_name("value") {
            let inner = Scope {
                in_body: true,
                ..self.inside(scope, fact)
            };
            self.visit(value, &inner);
        }
    }

    /// Visits a `let`: its names in scope from its end to its block's, its type one the fn uses,
    /// then its value and its `else`
    ///
    /// # Arguments
    ///
    /// * `node` - The `let`'s node
    /// * `scope` - Where it is
    fn visit_let(&mut self, node: Node, scope: &Scope) {
        let src = self.src;
        let ty_node = node.child_by_field_name("type");
        let ty = ty_node.map(|ty| type_expr(ty, src));
        let value = node.child_by_field_name("value");
        if let (Some(ty), Some(ty_node)) = (&ty, ty_node) {
            self.push_types(ty, ty_node, scope.from);
        }
        if let (Some(pattern), Some(from)) = (node.child_by_field_name("pattern"), scope.from) {
            let end = node
                .parent()
                .map_or(node.end_byte(), |block| block.end_byte());
            let recv = value.map(|value| recv_of(value, src));
            self.bind(
                pattern,
                ty,
                recv,
                (node.end_byte(), end, node.start_byte()),
                from,
            );
            self.visit_pattern(pattern, scope);
        }
        if let Some(value) = value {
            self.visit(value, scope);
        }
        if let Some(alternative) = node.child_by_field_name("alternative") {
            self.visit(alternative, scope);
        }
    }

    /// Visits a closure: its params are locals over it, typed where they are written
    ///
    /// # Arguments
    ///
    /// * `node` - The closure's node
    /// * `scope` - Where it is
    fn visit_closure(&mut self, node: Node, scope: &Scope) {
        let src = self.src;
        let range = (node.start_byte(), node.end_byte(), node.start_byte());
        if let (Some(params), Some(from)) = (node.child_by_field_name("parameters"), scope.from) {
            let mut cursor = params.walk();
            let params: Vec<Node> = params.named_children(&mut cursor).collect();
            for param in params {
                match param.kind() {
                    "parameter" => {
                        let ty = param.child_by_field_name("type");
                        let expr = ty.map(|ty| type_expr(ty, src));
                        if let (Some(expr), Some(ty)) = (&expr, ty) {
                            self.push_types(expr, ty, Some(from));
                        }
                        if let Some(pattern) = param.child_by_field_name("pattern") {
                            self.bind(pattern, expr, None, range, from);
                        }
                    }
                    _ => self.bind(param, None, None, range, from),
                }
            }
        }
        if let Some(body) = node.child_by_field_name("body") {
            self.visit(body, scope);
        }
    }

    /// Visits a call: its site, then its receiver's and its arguments' references, its path no
    /// value of its own
    ///
    /// # Arguments
    ///
    /// * `node` - The call's node
    /// * `scope` - Where it is
    fn visit_call(&mut self, node: Node, scope: &Scope) {
        let src = self.src;
        if let Some(function) = node.child_by_field_name("function") {
            // `f::<T>()` and `x.m::<T>()` are their calls, with their types used
            let (function, args) = match function.kind() {
                "generic_function" => (
                    function.child_by_field_name("function").unwrap_or(function),
                    function.child_by_field_name("type_arguments"),
                ),
                _ => (function, None),
            };
            if let Some(args) = args {
                self.visit_type_args(args, scope);
            }
            match function.kind() {
                "identifier" => {
                    let path = vec![text(function, src)];
                    self.push_ref(RefKind::Path, path, None, function, scope.from);
                }
                "scoped_identifier" => {
                    if let Some(name) = function.child_by_field_name("name") {
                        let path = path_segments(function, src);
                        self.push_ref(RefKind::Path, path, None, name, scope.from);
                    }
                    // a `<T as Tr>::m` path's types are used
                    if let Some(path) = function.child_by_field_name("path")
                        && path.kind() == "bracketed_type"
                    {
                        let ty = path_segments(path, src);
                        self.push_ref(RefKind::Type, ty, None, path, scope.from);
                    }
                }
                "field_expression" => {
                    if let Some(name) = function.child_by_field_name("field") {
                        let value = function.child_by_field_name("value");
                        let recv = value
                            .map(|value| recv_of(value, src))
                            .unwrap_or(Recv::Unknown);
                        let path = vec![text(name, src)];
                        self.push_ref(RefKind::Method, path, Some(recv), name, scope.from);
                        if let Some(value) = value {
                            self.visit(value, scope);
                        }
                    }
                }
                // a call on a closure, an index or another call's result names no item
                _ => self.visit(function, scope),
            }
        }
        if let Some(arguments) = node.child_by_field_name("arguments") {
            self.walk(arguments, scope);
        }
    }

    /// Reads a macro's tokens for `name (`, `path::name (` and `.name (`, `a::b` paths named as
    /// values, and the tokens of the groups and macro calls nested in them
    ///
    /// # Arguments
    ///
    /// * `tree` - The token tree's node
    /// * `scope` - Where it is
    fn read_tokens(&mut self, tree: Node, scope: &Scope) {
        let src = self.src;
        let mut cursor = tree.walk();
        let tokens: Vec<Node> = tree.children(&mut cursor).collect();
        for (at, token) in tokens.iter().enumerate() {
            // a nested group is read the same way
            if token.kind() == "token_tree" {
                self.read_tokens(*token, scope);
                continue;
            }
            if token.kind() != "identifier" {
                continue;
            }
            let name = text(*token, src);
            let next = tokens.get(at + 1);
            let opens = next.is_some_and(|next| {
                next.kind() == "token_tree" && next.child(0).map(|open| open.kind()) == Some("(")
            });
            let continues = next.is_some_and(|next| matches!(next.kind(), "::" | "!"));
            let before = at.checked_sub(1).map(|prev| tokens[prev].kind());
            // the path read back over `a::b::` tokens
            let path_back = || {
                let mut path = vec![name.clone()];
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
                path
            };
            if opens && !KEYWORDS.contains(&name.as_str()) {
                match before {
                    // `.name (`: a method call, its receiver read back over `a.b.` tokens
                    Some(".") => {
                        let recv = token_recv(&tokens[..at - 1], src);
                        self.push_ref(RefKind::Macro, vec![name], Some(recv), *token, scope.from);
                    }
                    // `a::b::name (`: a path call
                    Some("::") => {
                        let path = path_back();
                        self.push_ref(RefKind::Macro, path, None, *token, scope.from);
                    }
                    _ => self.push_ref(RefKind::Macro, vec![name], None, *token, scope.from),
                }
            } else if before == Some("::") && !continues {
                // `A::b` not called is a path named as a value
                let path = path_back();
                if path.len() > 1 {
                    self.push_ref(RefKind::Value, path, None, *token, scope.from);
                }
            }
        }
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
