//! The facts a value's chain through calls needs, read with tree-sitter beside reef's own (X12)
//!
//! - **A fn's params in order:** `self`, then each param's pattern's names, a `_` keeping its
//!   place, and what its return points read: its body's tail and each `return`.
//! - **Each call's values:** its receiver's reads and each argument's, by position, keyed by its
//!   name's line and column as `edges::sites` keys a site. A macro's `name (` splits its group on
//!   top-level commas.
//! - **Each binder's values:** a `let`, an `if let`, a `match` or a `for`, by the byte reef's
//!   `Local::at` names, with the names it binds, what its value reads, and the call its value is
//!   the result of.
//! - **A read** is a local's name, its byte and its form: how the expression holds it. A read in
//!   a slot of a call nested in the expression keeps that call, since what the call returns holds
//!   the value only if its callee gives that param back; one nested deeper is computed.
//!
//! The walk visits fns in the order reef's facts walk pushes them, skipping what that walk
//! skips, so the two line up fn for fn.

use serde::{Deserialize, Serialize};
use tree_sitter::{Node, Parser, Tree};

/// The methods whose result is their receiver, a borrow of it or a view borrowing it, a copy of
/// it or a conversion
pub const PASS_THROUGH: &[&str] = &[
    "clone",
    "to_owned",
    "to_vec",
    "to_string",
    "to_path_buf",
    "into",
    "as_ref",
    "as_mut",
    "as_str",
    "as_slice",
    "as_path",
    "as_bytes",
    "as_os_str",
    "as_deref",
    "as_deref_mut",
    "borrow",
    "borrow_mut",
    "deref",
    "deref_mut",
    "iter",
    "iter_mut",
    "into_iter",
    "cloned",
    "copied",
    "lock",
];

/// The methods whose result is a part of their receiver, its content: and so a binder's value
/// is still a call's result through them
pub const RESULT_THROUGH: &[&str] = &[
    "unwrap",
    "expect",
    "unwrap_or",
    "unwrap_or_default",
    "unwrap_or_else",
    "ok",
    "context",
    "with_context",
    "map_err",
];

/// The constructors a value passed to is moved into, beside tuple structs and variants
const WRAPPERS: &[&str] = &[
    "Box::new",
    "Arc::new",
    "Rc::new",
    "Mutex::new",
    "RwLock::new",
    "RefCell::new",
    "Cell::new",
];

/// The calls whose result is a copy or a conversion of what is passed, beside `T::from`
const CONVERSIONS: &[&str] = &["Arc::clone", "Rc::clone"];

/// The words a macro's `name (` can't be a call on, as reef's facts walk reads them
const KEYWORDS: &[&str] = &[
    "if", "while", "match", "return", "in", "for", "loop", "move", "as", "let", "fn", "mut", "ref",
    "where", "impl", "dyn", "unsafe", "async", "await", "else", "struct", "enum", "type", "pub",
    "use", "mod", "const", "static", "true", "false", "break", "continue", "trait", "extern",
    "crate", "super", "self", "Self",
];

/// How an expression holds a local it reads, from the closest hold to the furthest
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Form {
    /// The local itself: `x`
    Plain,
    /// A borrow of it or through it: `&x`, `&mut x`, `*x`
    Ref,
    /// A copy or a conversion of it: `x.clone()`, `x.into()`, `T::from(x)`
    Clone,
    /// A part of it: `x.f`, `&x.f`, `x[i]`
    Field,
    /// Moved into a struct, tuple, variant, array or `vec!` the expression builds
    Struct,
    /// Captured by a closure the expression is
    Closure,
    /// Read to compute something else: a method's result, an operator, a cast
    Computed,
}

impl Form {
    /// Whether a value held this way is still the value, so a chain follows it
    pub fn passes(self) -> bool {
        self != Form::Computed
    }

    /// The looser of two holds: an expression inside another holds a local as loosely as either
    ///
    /// # Arguments
    ///
    /// * `other` - The hold around it
    pub fn within(self, other: Form) -> Form {
        self.max(other)
    }
}

/// A call a read is passed through: the read is in one of its slots, and the expression holds
/// what the call returns, so the value goes on only if the callee gives that param back
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Via {
    /// The call's name's 0-based line
    pub line: u32,
    /// The call's name's byte column
    pub col: u32,
    /// The slot it is read in: an argument's position, or none for the receiver
    pub slot: Option<u32>,
    /// How the slot holds the read
    pub inner: Form,
    /// How the expression holds the call's result
    pub outer: Form,
}

/// One local read in an expression
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Read {
    /// The local's name, `self` for a method's receiver
    pub name: String,
    /// Its byte offset in the file
    pub byte: u32,
    /// How the expression holds it, computed if only through a call
    pub form: Form,
    /// The call it is passed through, if it is read in a call nested in the expression
    #[serde(default)]
    pub via: Option<Via>,
}

/// One of a fn's params
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Param {
    /// Whether it is `self`
    pub is_self: bool,
    /// The names its pattern binds, none for `_`
    pub names: Vec<String>,
}

/// One fn's values
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FnValues {
    /// Its own name
    pub name: String,
    /// Its first line, 0-based
    pub line: u32,
    /// The line its body opens on, or its last line if it has no body
    pub head_end: u32,
    /// Its last line
    pub end_line: u32,
    /// Its body's byte range
    pub body: Option<(u32, u32)>,
    /// Its params in order, `self` first if it takes one
    pub params: Vec<Param>,
    /// What its return points read: its body's tail and each `return`
    pub returns: Vec<Read>,
    /// The lines of its return points
    pub return_lines: Vec<u32>,
}

/// What kind of call one is
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum CallKind {
    /// A call on a path, such as `foo(x)` or `Type::m(x)`
    Path,
    /// A method call, such as `x.m(y)`
    Method,
    /// `name (`, `path::name (` or `.name (` among a macro's tokens
    Macro,
}

/// One call's values
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CallValues {
    /// Its name's 0-based line, as `edges::sites` keys a site
    pub line: u32,
    /// Its name's byte column in that line
    pub col: u32,
    /// Its name's byte offset
    pub byte: u32,
    /// The callee's own name
    pub name: String,
    /// The path as written, its last segment the name
    pub path: Vec<String>,
    /// What kind of call it is
    pub kind: CallKind,
    /// Whether it has a receiver, which is the callee's `self`
    pub method: bool,
    /// What its receiver reads
    pub recv: Vec<Read>,
    /// What each argument reads, by position
    pub args: Vec<Vec<Read>>,
    /// The fn it is in, by its index among the file's fns
    pub func: Option<u32>,
    /// The first byte of the innermost closure it is in, inside its fn
    pub closure: Option<u32>,
    /// The first and last lines of the whole call
    pub lines: (u32, u32),
}

/// What kind of binder one is
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum BinderKind {
    /// `let`
    Let,
    /// `if let` or `while let`
    IfLet,
    /// A `match`'s arms
    Match,
    /// A `for` loop's pattern
    For,
}

/// One binder's values
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BinderValues {
    /// Its first byte, which reef's `Local::at` names for each local it binds
    pub at: u32,
    /// What kind of binder it is
    pub kind: BinderKind,
    /// The names it binds
    pub names: Vec<String>,
    /// What its value reads
    pub reads: Vec<Read>,
    /// The call its value is the result of, by its name's line and column
    pub result_of: Option<(u32, u32)>,
    /// The fn it is in, by its index among the file's fns
    pub func: Option<u32>,
    /// Its first line
    pub line: u32,
}

/// Everything the value walk found in one file
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileValues {
    /// Its fns, in the order reef's facts walk pushes them
    pub fns: Vec<FnValues>,
    /// Its calls
    pub calls: Vec<CallValues>,
    /// Its binders
    pub binders: Vec<BinderValues>,
}

/// Parses a Rust file as reef's outline does, or `None` if it holds a syntax error
///
/// # Arguments
///
/// * `text` - The file's text
pub fn parse(text: &str) -> Option<Tree> {
    // a parser for Rust, as `code::parse` makes one
    let mut parser = Parser::new();
    parser
        .set_language(&tree_sitter_rust::LANGUAGE.into())
        .ok()?;
    let tree = parser.parse(text, None)?;
    // an error anywhere leaves the file unread, as the ingest leaves it
    if tree.root_node().has_error() {
        return None;
    }
    Some(tree)
}

/// Reads a file's values, or `None` if it holds a syntax error
///
/// # Arguments
///
/// * `text` - The file's text
pub fn read(text: &str) -> Option<FileValues> {
    // one parse, then the walk over it
    let tree = parse(text)?;
    Some(read_tree(tree.root_node(), text))
}

/// Reads the values of a file already parsed
///
/// # Arguments
///
/// * `root` - The file's root node
/// * `text` - The file's text
pub fn read_tree(root: Node, text: &str) -> FileValues {
    let mut walk = Walk {
        src: text.as_bytes(),
        values: FileValues::default(),
        fns: Vec::new(),
        closures: Vec::new(),
    };
    walk.walk(root);
    walk.values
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

/// Whether a name is written as a type, a variant or a constant rather than a local
///
/// # Arguments
///
/// * `name` - The name
fn capitalized(name: &str) -> bool {
    name.starts_with(|first: char| first.is_ascii_uppercase())
}

/// Whether a node is a type, which holds no values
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
            | "type_arguments"
    )
}

/// Whether a node is a comment or an attribute, which a list's positions skip
///
/// # Arguments
///
/// * `kind` - The node's kind
fn is_aside(kind: &str) -> bool {
    matches!(
        kind,
        "line_comment" | "block_comment" | "attribute_item" | "inner_attribute_item"
    )
}

/// A path node's segments: `a::b::c` as `[a, b, c]`, generics left out
///
/// # Arguments
///
/// * `node` - The path's node
/// * `src` - The file's bytes
fn path_segments(node: Node, src: &[u8]) -> Vec<String> {
    match node.kind() {
        "scoped_identifier" | "scoped_type_identifier" => {
            // its prefix's segments, then its own name
            let mut path = node
                .child_by_field_name("path")
                .map(|path| path_segments(path, src))
                .unwrap_or_default();
            if let Some(name) = node.child_by_field_name("name") {
                path.push(text(name, src));
            }
            path
        }
        "generic_type" | "generic_function" => node
            .child_by_field_name("type")
            .or_else(|| node.child_by_field_name("function"))
            .map(|inner| path_segments(inner, src))
            .unwrap_or_default(),
        _ => vec![text(node, src)],
    }
}

/// The node naming a call's callee and the function node it is in, seeing through `f::<T>`
///
/// # Arguments
///
/// * `call` - The `call_expression` node
fn callee(call: Node) -> Option<(Node, Node)> {
    let function = call.child_by_field_name("function")?;
    // `f::<T>()` and `x.m::<T>()` are their calls
    let function = match function.kind() {
        "generic_function" => function.child_by_field_name("function")?,
        _ => function,
    };
    let name = match function.kind() {
        "identifier" => function,
        "scoped_identifier" => function.child_by_field_name("name")?,
        "field_expression" => function.child_by_field_name("field")?,
        _ => return None,
    };
    Some((name, function))
}

/// The names a pattern binds, a struct's or variant's own path left out
///
/// # Arguments
///
/// * `pattern` - The pattern's node
/// * `src` - The file's bytes
/// * `names` - Where the names go
fn pattern_names(pattern: Node, src: &[u8], names: &mut Vec<String>) {
    match pattern.kind() {
        // a plain name, or a struct pattern's shorthand field, unless it names a constant
        "identifier" | "shorthand_field_identifier" => {
            let name = text(pattern, src);
            if !capitalized(&name) && !names.contains(&name) {
                names.push(name);
            }
        }
        // a field pattern binds through its pattern, or its name if it is shorthand
        "field_pattern" => match pattern.child_by_field_name("pattern") {
            Some(inner) => pattern_names(inner, src, names),
            None => {
                if let Some(name) = pattern.child_by_field_name("name") {
                    pattern_names(name, src, names);
                }
            }
        },
        // paths and types bind nothing
        "scoped_identifier" => {}
        kind if is_type_node(kind) => {}
        // the rest bind what they hold, a struct's or variant's own path left out
        _ => {
            let own = pattern.child_by_field_name("type").map(|path| path.id());
            let mut cursor = pattern.walk();
            let children: Vec<Node> = pattern.named_children(&mut cursor).collect();
            for child in children {
                if Some(child.id()) != own {
                    pattern_names(child, src, names);
                }
            }
        }
    }
}

/// A block's tail expression, if it ends in one
///
/// # Arguments
///
/// * `block` - The block's node
fn tail(block: Node) -> Option<Node> {
    // the last thing it holds that isn't a comment
    let mut cursor = block.walk();
    let last = block
        .named_children(&mut cursor)
        .filter(|child| !is_aside(child.kind()))
        .last()?;
    match last.kind() {
        // a block-like expression with no `;` parses as a statement, but is the tail; a loop's
        // value is none
        "expression_statement" => {
            let closed = last
                .child(last.child_count().saturating_sub(1))
                .is_some_and(|end| end.kind() == ";");
            let inner = last.named_child(0)?;
            let looped = matches!(
                inner.kind(),
                "for_expression" | "while_expression" | "loop_expression"
            );
            (!closed && !looped).then_some(inner)
        }
        // a `let` or an item is no value
        "let_declaration"
        | "empty_statement"
        | "function_item"
        | "struct_item"
        | "enum_item"
        | "union_item"
        | "impl_item"
        | "trait_item"
        | "mod_item"
        | "use_declaration"
        | "const_item"
        | "static_item"
        | "type_item"
        | "macro_definition" => None,
        _ => Some(last),
    }
}

/// The walk's state: what it found, and where it is
struct Walk<'a> {
    /// The file's bytes
    src: &'a [u8],
    /// What it found so far
    values: FileValues,
    /// The fns around it, innermost last, by their index among the file's fns
    fns: Vec<u32>,
    /// The closures around it, innermost last, each with how many fns were around it
    closures: Vec<(usize, u32)>,
}

impl Walk<'_> {
    /// Walks a node's children
    ///
    /// # Arguments
    ///
    /// * `node` - The node
    fn walk(&mut self, node: Node) {
        let mut cursor = node.walk();
        let children: Vec<Node> = node.children(&mut cursor).collect();
        for child in children {
            self.visit(child);
        }
    }

    /// Visits one node: records what it is, then walks into it
    ///
    /// # Arguments
    ///
    /// * `node` - The node
    fn visit(&mut self, node: Node) {
        match node.kind() {
            // attributes, comments, macro rules and `use` lines hold no values, and reef's facts
            // walk pushes no fn inside them
            "attribute_item" | "inner_attribute_item" | "line_comment" | "block_comment"
            | "macro_definition" | "use_declaration" => {}
            // a type's fields hold no fn reef's walk reaches
            "struct_item" | "union_item" | "enum_item" => {}
            "function_item" | "function_signature_item" => self.visit_fn(node),
            "call_expression" => {
                self.visit_call(node);
                self.walk(node);
            }
            "macro_invocation" => {
                // its tokens' `name (` calls, and those nested in them
                let mut cursor = node.walk();
                let children: Vec<Node> = node.children(&mut cursor).collect();
                for child in children {
                    if child.kind() == "token_tree" {
                        self.read_tokens(child);
                    }
                }
            }
            "closure_expression" => {
                // a closure's calls are its fn's, inside it
                self.closures
                    .push((self.fns.len(), node.start_byte() as u32));
                self.walk(node);
                self.closures.pop();
            }
            "let_declaration" => {
                self.visit_binder(node, BinderKind::Let, "pattern", "value");
                self.walk(node);
            }
            "let_condition" => {
                self.visit_binder(node, BinderKind::IfLet, "pattern", "value");
                self.walk(node);
            }
            "for_expression" => {
                self.visit_binder(node, BinderKind::For, "pattern", "value");
                self.walk(node);
            }
            "match_expression" => {
                self.visit_match(node);
                self.walk(node);
            }
            "return_expression" => {
                // a `return` outside any closure is its fn's return point
                if let Some(func) = self.current_fn()
                    && self.closure_in_fn().is_none()
                    && let Some(value) = node.named_child(0)
                {
                    let mut reads = Vec::new();
                    self.return_reads(value, &mut reads);
                    let one = &mut self.values.fns[func as usize];
                    one.returns.extend(reads);
                    one.return_lines.push(node.start_position().row as u32);
                }
                self.walk(node);
            }
            kind if is_type_node(kind) => {}
            _ => self.walk(node),
        }
    }

    /// The innermost fn around the walk, by its index among the file's fns
    fn current_fn(&self) -> Option<u32> {
        self.fns.last().copied()
    }

    /// The first byte of the innermost closure around the walk inside its innermost fn
    fn closure_in_fn(&self) -> Option<u32> {
        self.closures
            .last()
            .filter(|(depth, _)| *depth == self.fns.len())
            .map(|(_, start)| *start)
    }

    /// Visits a fn: its params in order, its return points, then its body
    ///
    /// # Arguments
    ///
    /// * `node` - The fn's node
    fn visit_fn(&mut self, node: Node) {
        let src = self.src;
        let Some(name) = node.child_by_field_name("name") else {
            return;
        };
        let body = node.child_by_field_name("body");
        // its params in order, `self` as one
        let mut params = Vec::new();
        if let Some(list) = node.child_by_field_name("parameters") {
            let mut cursor = list.walk();
            let children: Vec<Node> = list.named_children(&mut cursor).collect();
            for param in children {
                match param.kind() {
                    "self_parameter" => params.push(Param {
                        is_self: true,
                        names: Vec::new(),
                    }),
                    "parameter" | "variadic_parameter" => {
                        let mut names = Vec::new();
                        if let Some(pattern) = param.child_by_field_name("pattern") {
                            pattern_names(pattern, src, &mut names);
                        }
                        params.push(Param {
                            is_self: false,
                            names,
                        });
                    }
                    _ => {}
                }
            }
        }
        // the fn itself, before anything in its body, as reef's walk pushes it
        let index = self.values.fns.len() as u32;
        self.values.fns.push(FnValues {
            name: text(name, src),
            line: node.start_position().row as u32,
            head_end: body.map_or(node.end_position().row, |body| body.start_position().row)
                as u32,
            end_line: node.end_position().row as u32,
            body: body.map(|body| (body.start_byte() as u32, body.end_byte() as u32)),
            params,
            returns: Vec::new(),
            return_lines: Vec::new(),
        });
        let Some(body) = body else {
            return;
        };
        // its body's tail is a return point
        if let Some(last) = tail(body) {
            let mut reads = Vec::new();
            self.return_reads(last, &mut reads);
            let one = &mut self.values.fns[index as usize];
            one.returns.extend(reads);
            one.return_lines.push(last.start_position().row as u32);
        }
        // then its body, inside it
        self.fns.push(index);
        self.walk(body);
        self.fns.pop();
    }

    /// What a returned expression reads, into each arm of an `if` or a `match` it ends in
    ///
    /// # Arguments
    ///
    /// * `node` - The expression
    /// * `out` - Where the reads go
    fn return_reads(&self, node: Node, out: &mut Vec<Read>) {
        match node.kind() {
            // a block returns its tail
            "block" | "unsafe_block" => {
                let block = match node.kind() {
                    "unsafe_block" => node.named_child(0).unwrap_or(node),
                    _ => node,
                };
                if let Some(last) = tail(block) {
                    self.return_reads(last, out);
                }
            }
            // an `if` returns each branch's
            "if_expression" => {
                for field in ["consequence", "alternative"] {
                    if let Some(branch) = node.child_by_field_name(field) {
                        self.return_reads(branch, out);
                    }
                }
            }
            "else_clause" => {
                if let Some(inner) = node.named_child(0) {
                    self.return_reads(inner, out);
                }
            }
            // a `match` returns each arm's
            "match_expression" => {
                if let Some(body) = node.child_by_field_name("body") {
                    let mut cursor = body.walk();
                    let arms: Vec<Node> = body.named_children(&mut cursor).collect();
                    for arm in arms {
                        if let Some(value) = arm.child_by_field_name("value") {
                            self.return_reads(value, out);
                        }
                    }
                }
            }
            // a `return` in the tail is read where the walk meets it
            "return_expression" => {}
            _ => self.reads(node, Form::Plain, out),
        }
    }

    /// What an expression reads, each local with how it holds it
    ///
    /// # Arguments
    ///
    /// * `node` - The expression
    /// * `form` - How the expressions around it hold what it gives
    /// * `out` - Where the reads go
    fn reads(&self, node: Node, form: Form, out: &mut Vec<Read>) {
        let src = self.src;
        match node.kind() {
            // a local, unless the name is a constant's or a variant's
            "identifier" => {
                let name = text(node, src);
                if !capitalized(&name) {
                    out.push(Read {
                        name,
                        byte: node.start_byte() as u32,
                        form,
                        via: None,
                    });
                }
            }
            "self" => out.push(Read {
                name: "self".to_string(),
                byte: node.start_byte() as u32,
                form,
                via: None,
            }),
            // `&x` borrows it
            "reference_expression" => {
                if let Some(value) = node.child_by_field_name("value") {
                    self.reads(value, form.within(Form::Ref), out);
                }
            }
            // `*x` reads through it; `!x` and `-x` compute
            "unary_expression" => {
                let deref = node.child(0).is_some_and(|op| op.kind() == "*");
                let inner = if deref { Form::Ref } else { Form::Computed };
                if let Some(value) = node.named_child(0) {
                    self.reads(value, form.within(inner), out);
                }
            }
            // `(x)`, `x?` and `x.await` are `x`
            "parenthesized_expression" | "try_expression" | "await_expression" => {
                if let Some(value) = node.named_child(0) {
                    self.reads(value, form, out);
                }
            }
            // `x.f` is a part of it
            "field_expression" => {
                if let Some(value) = node.child_by_field_name("value") {
                    self.reads(value, form.within(Form::Field), out);
                }
            }
            // `x[i]` is a part of it, its index computed
            "index_expression" => {
                let mut cursor = node.walk();
                let children: Vec<Node> = node.named_children(&mut cursor).collect();
                for (at, child) in children.into_iter().enumerate() {
                    let inner = if at == 0 { Form::Field } else { Form::Computed };
                    self.reads(child, form.within(inner), out);
                }
            }
            "call_expression" => self.call_reads(node, form, out),
            // a struct built holds its fields' values
            "struct_expression" => {
                if let Some(body) = node.child_by_field_name("body") {
                    let mut cursor = body.walk();
                    let fields: Vec<Node> = body.named_children(&mut cursor).collect();
                    for field in fields {
                        match field.kind() {
                            "field_initializer" => {
                                if let Some(value) = field.child_by_field_name("value") {
                                    self.reads(value, form.within(Form::Struct), out);
                                }
                            }
                            "shorthand_field_initializer" | "base_field_initializer" => {
                                if let Some(value) = field.named_child(0) {
                                    self.reads(value, form.within(Form::Struct), out);
                                }
                            }
                            _ => {}
                        }
                    }
                }
            }
            // a tuple or an array holds its elements
            "tuple_expression" | "array_expression" => {
                let mut cursor = node.walk();
                let children: Vec<Node> = node.named_children(&mut cursor).collect();
                for child in children {
                    if !is_aside(child.kind()) {
                        self.reads(child, form.within(Form::Struct), out);
                    }
                }
            }
            // a closure holds whatever its body reads, whatever the body makes of it
            "closure_expression" => {
                if let Some(body) = node.child_by_field_name("body") {
                    let mut inner = Vec::new();
                    self.reads(body, Form::Plain, &mut inner);
                    for read in &mut inner {
                        read.form = form.within(Form::Closure);
                        read.via = None;
                    }
                    out.extend(inner);
                }
            }
            // `vec![x]` holds its elements; any other macro computes
            "macro_invocation" => {
                let name = node
                    .child_by_field_name("macro")
                    .map(|name| path_segments(name, src))
                    .and_then(|path| path.last().cloned())
                    .unwrap_or_default();
                let inner = if name == "vec" {
                    Form::Struct
                } else {
                    Form::Computed
                };
                let mut cursor = node.walk();
                let children: Vec<Node> = node.children(&mut cursor).collect();
                for child in children {
                    if child.kind() == "token_tree" {
                        self.token_reads_loose(child, form.within(inner), out);
                    }
                }
            }
            // paths, types and literals read no local
            "scoped_identifier" | "string_literal" | "raw_string_literal" | "char_literal"
            | "integer_literal" | "float_literal" | "boolean_literal" | "field_identifier" => {}
            kind if is_type_node(kind) => {}
            // anything else computes from what it reads
            _ => {
                let mut cursor = node.walk();
                let children: Vec<Node> = node.named_children(&mut cursor).collect();
                for child in children {
                    if !is_aside(child.kind()) {
                        self.reads(child, Form::Computed, out);
                    }
                }
            }
        }
    }

    /// What a call nested in an expression reads: a pass-through method holds its receiver, a
    /// constructor or a wrapper its arguments, a conversion its argument, and any other call
    /// holds what its own slots read only if its callee gives that param back
    ///
    /// # Arguments
    ///
    /// * `node` - The `call_expression` node
    /// * `form` - How the expressions around it hold what it gives
    /// * `out` - Where the reads go
    fn call_reads(&self, node: Node, form: Form, out: &mut Vec<Read>) {
        let src = self.src;
        let Some((name, function)) = callee(node) else {
            // a call on a closure or another call's result computes from all it reads
            let mut cursor = node.walk();
            let children: Vec<Node> = node.named_children(&mut cursor).collect();
            for child in children {
                if !is_aside(child.kind()) {
                    self.reads(child, Form::Computed, out);
                }
            }
            return;
        };
        let method = function.kind() == "field_expression";
        let own = text(name, src);
        // a pass-through method's result is its receiver or a part of it, and its arguments are
        // computed
        let through = if PASS_THROUGH.contains(&own.as_str()) {
            Some(Form::Clone)
        } else if RESULT_THROUGH.contains(&own.as_str()) {
            Some(Form::Field)
        } else {
            None
        };
        if method && let Some(through) = through {
            if let Some(value) = function.child_by_field_name("value") {
                self.reads(value, form.within(through), out);
            }
            self.args_reads(node, Form::Computed, out);
            return;
        }
        // a constructor or a wrapper holds its arguments, a conversion copies them
        if !method {
            let path = path_segments(function, src);
            let last = path.last().cloned().unwrap_or_default();
            let tail2 = path[path.len().saturating_sub(2)..].join("::");
            if capitalized(&last) || WRAPPERS.contains(&tail2.as_str()) {
                self.args_reads(node, form.within(Form::Struct), out);
                return;
            }
            if last == "from" || CONVERSIONS.contains(&tail2.as_str()) {
                self.args_reads(node, form.within(Form::Clone), out);
                return;
            }
        }
        // any other call's result holds a value only if its callee gives it back, so each read
        // in its own slots keeps the call, and one nested deeper is computed
        let place = (
            name.start_position().row as u32,
            name.start_position().column as u32,
        );
        let mut slots: Vec<(Option<u32>, Node)> = Vec::new();
        if method && let Some(value) = function.child_by_field_name("value") {
            slots.push((None, value));
        }
        if let Some(arguments) = node.child_by_field_name("arguments") {
            let mut cursor = arguments.walk();
            let children: Vec<Node> = arguments
                .named_children(&mut cursor)
                .filter(|child| !is_aside(child.kind()))
                .collect();
            for (at, child) in children.into_iter().enumerate() {
                slots.push((Some(at as u32), child));
            }
        }
        for (slot, child) in slots {
            let mut inner = Vec::new();
            self.reads(child, Form::Plain, &mut inner);
            for mut read in inner {
                read.via = match read.via {
                    None => Some(Via {
                        line: place.0,
                        col: place.1,
                        slot,
                        inner: read.form,
                        outer: form,
                    }),
                    Some(_) => None,
                };
                read.form = Form::Computed;
                out.push(read);
            }
        }
    }

    /// What a call's arguments read, each held as given
    ///
    /// # Arguments
    ///
    /// * `node` - The `call_expression` node
    /// * `form` - How each argument is held
    /// * `out` - Where the reads go
    fn args_reads(&self, node: Node, form: Form, out: &mut Vec<Read>) {
        if let Some(arguments) = node.child_by_field_name("arguments") {
            let mut cursor = arguments.walk();
            let children: Vec<Node> = arguments.named_children(&mut cursor).collect();
            for child in children {
                if !is_aside(child.kind()) {
                    self.reads(child, form, out);
                }
            }
        }
    }

    /// Records a call's values: its name's place, its receiver's reads and each argument's
    ///
    /// # Arguments
    ///
    /// * `node` - The `call_expression` node
    fn visit_call(&mut self, node: Node) {
        let src = self.src;
        let Some((name, function)) = callee(node) else {
            return;
        };
        // a method call's receiver is its callee's `self`
        let (kind, recv) = match function.kind() {
            "field_expression" => {
                let mut recv = Vec::new();
                if let Some(value) = function.child_by_field_name("value") {
                    self.reads(value, Form::Plain, &mut recv);
                }
                (CallKind::Method, recv)
            }
            _ => (CallKind::Path, Vec::new()),
        };
        let path = match kind {
            CallKind::Method => vec![text(name, src)],
            _ => path_segments(function, src),
        };
        // each argument's reads, by position
        let mut args = Vec::new();
        if let Some(arguments) = node.child_by_field_name("arguments") {
            let mut cursor = arguments.walk();
            let children: Vec<Node> = arguments.named_children(&mut cursor).collect();
            for child in children {
                if is_aside(child.kind()) {
                    continue;
                }
                let mut reads = Vec::new();
                self.reads(child, Form::Plain, &mut reads);
                args.push(reads);
            }
        }
        self.values.calls.push(CallValues {
            line: name.start_position().row as u32,
            col: name.start_position().column as u32,
            byte: name.start_byte() as u32,
            name: text(name, src),
            path,
            kind,
            method: kind == CallKind::Method,
            recv,
            args,
            func: self.current_fn(),
            closure: self.closure_in_fn(),
            lines: (
                node.start_position().row as u32,
                node.end_position().row as u32,
            ),
        });
    }

    /// Records a binder's values: the names its pattern binds, what its value reads and the call
    /// its value is the result of
    ///
    /// # Arguments
    ///
    /// * `node` - The binder's node
    /// * `kind` - What kind of binder it is
    /// * `pattern` - Its pattern's field
    /// * `value` - Its value's field
    fn visit_binder(&mut self, node: Node, kind: BinderKind, pattern: &str, value: &str) {
        let src = self.src;
        let mut names = Vec::new();
        if let Some(pattern) = node.child_by_field_name(pattern) {
            pattern_names(pattern, src, &mut names);
        }
        let value = node.child_by_field_name(value);
        self.push_binder(node, kind, names, value);
    }

    /// Records a `match` as a binder: every arm's names, from the value matched
    ///
    /// # Arguments
    ///
    /// * `node` - The `match_expression` node
    fn visit_match(&mut self, node: Node) {
        let src = self.src;
        let mut names = Vec::new();
        if let Some(body) = node.child_by_field_name("body") {
            let mut cursor = body.walk();
            let arms: Vec<Node> = body.named_children(&mut cursor).collect();
            for arm in arms {
                // an arm's `match_pattern` wraps its pattern and its guard
                if let Some(pattern) = arm
                    .child_by_field_name("pattern")
                    .and_then(|pattern| pattern.named_child(0))
                {
                    pattern_names(pattern, src, &mut names);
                }
            }
        }
        let value = node.child_by_field_name("value");
        self.push_binder(node, BinderKind::Match, names, value);
    }

    /// Adds a binder's values
    ///
    /// # Arguments
    ///
    /// * `node` - The binder's node
    /// * `kind` - What kind of binder it is
    /// * `names` - The names it binds
    /// * `value` - Its value's node
    fn push_binder(&mut self, node: Node, kind: BinderKind, names: Vec<String>, value: Option<Node>) {
        let mut reads = Vec::new();
        if let Some(value) = value {
            self.reads(value, Form::Plain, &mut reads);
        }
        let result_of = value.and_then(|value| self.result_of(value));
        self.values.binders.push(BinderValues {
            at: node.start_byte() as u32,
            kind,
            names,
            reads,
            result_of,
            func: self.current_fn(),
            line: node.start_position().row as u32,
        });
    }

    /// The call a value is the result of, through `?`, `.await`, `unwrap` and the pass-through
    /// methods, by its name's line and column
    ///
    /// # Arguments
    ///
    /// * `value` - The value's node
    fn result_of(&self, value: Node) -> Option<(u32, u32)> {
        let src = self.src;
        let mut node = value;
        loop {
            match node.kind() {
                "try_expression"
                | "await_expression"
                | "parenthesized_expression"
                | "reference_expression" => {
                    node = node
                        .child_by_field_name("value")
                        .or_else(|| node.named_child(0))?;
                }
                "call_expression" => {
                    let (name, function) = callee(node)?;
                    let method = text(name, src);
                    // a method keeping its receiver's result is seen through
                    if function.kind() == "field_expression"
                        && (PASS_THROUGH.contains(&method.as_str())
                            || RESULT_THROUGH.contains(&method.as_str()))
                    {
                        node = function.child_by_field_name("value")?;
                        continue;
                    }
                    return Some((
                        name.start_position().row as u32,
                        name.start_position().column as u32,
                    ));
                }
                _ => return None,
            }
        }
    }

    /// Reads a macro's tokens for `name (`, `path::name (` and `.name (` calls, as reef's facts
    /// walk finds them, each with its receiver's and its arguments' reads
    ///
    /// # Arguments
    ///
    /// * `tree` - The token tree's node
    fn read_tokens(&mut self, tree: Node) {
        let src = self.src;
        let mut cursor = tree.walk();
        let tokens: Vec<Node> = tree.children(&mut cursor).collect();
        for (at, token) in tokens.iter().enumerate() {
            // a nested group is read the same way
            if token.kind() == "token_tree" {
                self.read_tokens(*token);
                continue;
            }
            if token.kind() != "identifier" {
                continue;
            }
            let name = text(*token, src);
            let group = tokens.get(at + 1).filter(|next| {
                next.kind() == "token_tree" && next.child(0).map(|open| open.kind()) == Some("(")
            });
            let Some(group) = group else {
                continue;
            };
            if KEYWORDS.contains(&name.as_str()) {
                continue;
            }
            let before = at.checked_sub(1).map(|prev| tokens[prev].kind());
            // `.name (` has a receiver, read back over `a.b.` tokens
            let (method, recv, path) = match before {
                Some(".") => {
                    let recv = token_recv(&tokens[..at - 1], src);
                    (true, recv, vec![name.clone()])
                }
                Some("::") => {
                    let mut path = vec![name.clone()];
                    let mut back = at;
                    while back >= 2 && tokens[back - 1].kind() == "::" {
                        path.insert(0, text(tokens[back - 2], src));
                        back -= 2;
                    }
                    (false, Vec::new(), path)
                }
                _ => (false, Vec::new(), vec![name.clone()]),
            };
            // its group's tokens, split on the commas between arguments
            let mut inner_cursor = group.walk();
            let inner: Vec<Node> = group
                .children(&mut inner_cursor)
                .filter(|child| !matches!(child.kind(), "(" | ")"))
                .collect();
            let mut args = Vec::new();
            for part in inner.split(|token| token.kind() == ",") {
                if part.is_empty() {
                    continue;
                }
                let mut reads = Vec::new();
                token_arg_reads(part, src, &mut reads);
                args.push(reads);
            }
            self.values.calls.push(CallValues {
                line: token.start_position().row as u32,
                col: token.start_position().column as u32,
                byte: token.start_byte() as u32,
                name,
                path,
                kind: CallKind::Macro,
                method,
                recv,
                args,
                func: self.current_fn(),
                closure: self.closure_in_fn(),
                lines: (
                    token.start_position().row as u32,
                    group.end_position().row as u32,
                ),
            });
        }
    }

    /// Reads every local named among a macro's tokens, each held as given
    ///
    /// # Arguments
    ///
    /// * `tree` - The token tree's node
    /// * `form` - How each is held
    /// * `out` - Where the reads go
    fn token_reads_loose(&self, tree: Node, form: Form, out: &mut Vec<Read>) {
        let mut cursor = tree.walk();
        let tokens: Vec<Node> = tree.children(&mut cursor).collect();
        loose_reads(&tokens, self.src, form, out);
    }
}

/// Reads every local named among some tokens, each held as given: an identifier that isn't a
/// call's, a macro's or a path's, nor a field or a method after a dot
///
/// # Arguments
///
/// * `tokens` - The tokens
/// * `src` - The file's bytes
/// * `form` - How each is held
/// * `out` - Where the reads go
fn loose_reads(tokens: &[Node], src: &[u8], form: Form, out: &mut Vec<Read>) {
    for (at, token) in tokens.iter().enumerate() {
        // a nested group is read the same way
        if token.kind() == "token_tree" {
            let mut cursor = token.walk();
            let inner: Vec<Node> = token.children(&mut cursor).collect();
            loose_reads(&inner, src, form, out);
            continue;
        }
        let word = text(*token, src);
        if !(token.kind() == "identifier" || word == "self") || capitalized(&word) {
            continue;
        }
        if KEYWORDS.contains(&word.as_str()) && word != "self" {
            continue;
        }
        let before = at.checked_sub(1).map(|prev| tokens[prev].kind());
        let next = tokens.get(at + 1);
        // a field or a method after a dot, or a path's segment, is no local
        if matches!(before, Some(".") | Some("::")) {
            continue;
        }
        // a call's, a macro's or a path's head is no local
        let heads = next.is_some_and(|next| {
            matches!(next.kind(), "!" | "::")
                || (next.kind() == "token_tree"
                    && next.child(0).map(|open| open.kind()) == Some("("))
        });
        if heads {
            continue;
        }
        out.push(Read {
            name: word,
            byte: token.start_byte() as u32,
            form,
            via: None,
        });
    }
}

/// What one of a macro call's arguments reads, from its tokens: a lone local is plain, `&x`
/// borrows it, `x.f` and `x.unwrap()` are a part of it, `x.clone()` and the other pass-through
/// methods copy it, and anything else computes from every local it names
///
/// # Arguments
///
/// * `tokens` - The argument's tokens
/// * `src` - The file's bytes
/// * `out` - Where the reads go
fn token_arg_reads(tokens: &[Node], src: &[u8], out: &mut Vec<Read>) {
    // a leading `&` or `&mut` borrows what follows
    let mut start = 0;
    let mut form = Form::Plain;
    if tokens.first().is_some_and(|first| first.kind() == "&") {
        start = 1;
        form = Form::Ref;
        if tokens.get(1).is_some_and(|second| second.kind() == "mut") {
            start = 2;
        }
    }
    let rest = &tokens[start..];
    let local = rest.first().filter(|first| {
        let word = text(**first, src);
        (first.kind() == "identifier" || word == "self") && !capitalized(&word)
    });
    if let Some(local) = local {
        // the names after it, joined by dots, and whether it ends in an empty call
        let mut fields = Vec::new();
        let mut at = 1;
        let mut shape_ok = true;
        let mut ends_called = false;
        while at < rest.len() {
            if rest[at].kind() != "." || at + 1 >= rest.len() {
                shape_ok = false;
                break;
            }
            let field = rest[at + 1];
            if !matches!(field.kind(), "identifier" | "integer_literal") {
                shape_ok = false;
                break;
            }
            fields.push(text(field, src));
            at += 2;
            // a method's empty call may end it
            if at < rest.len() && rest[at].kind() == "token_tree" {
                let empty = rest[at].named_child_count() == 0 && rest[at].child_count() == 2;
                if at + 1 == rest.len() && empty {
                    ends_called = true;
                    break;
                }
                shape_ok = false;
                break;
            }
        }
        if shape_ok {
            let form = match (fields.len(), ends_called) {
                (0, _) => form,
                // `x.clone()`, or `x.f.clone()` and `x.unwrap()` as a part of it
                (1, true) if PASS_THROUGH.contains(&fields[0].as_str()) => form.within(Form::Clone),
                (_, true)
                    if PASS_THROUGH.contains(&fields[fields.len() - 1].as_str())
                        || RESULT_THROUGH.contains(&fields[fields.len() - 1].as_str()) =>
                {
                    form.within(Form::Field)
                }
                (_, false) => form.within(Form::Field),
                _ => Form::Computed,
            };
            out.push(Read {
                name: text(*local, src),
                byte: local.start_byte() as u32,
                form,
                via: None,
            });
            return;
        }
    }
    // anything else computes from every local it names
    loose_reads(tokens, src, Form::Computed, out);
}

/// A receiver read back from the tokens before a `.name (`: `self.a.b` or `x.a`
///
/// # Arguments
///
/// * `tokens` - The tokens before the `.`
/// * `src` - The file's bytes
fn token_recv(tokens: &[Node], src: &[u8]) -> Vec<Read> {
    // names joined by dots, read from the end back
    let mut names = Vec::new();
    let mut at = tokens.len();
    while at > 0 {
        let token = tokens[at - 1];
        let word = text(token, src);
        if !(token.kind() == "identifier" || word == "self") {
            return Vec::new();
        }
        names.insert(0, token);
        at -= 1;
        // another dot before it continues the chain
        if at > 0 && tokens[at - 1].kind() == "." {
            at -= 1;
        } else {
            break;
        }
    }
    // the first name is the local, the rest its fields
    let Some(first) = names.first() else {
        return Vec::new();
    };
    let word = text(*first, src);
    if capitalized(&word) {
        return Vec::new();
    }
    let form = if names.len() > 1 {
        Form::Field
    } else {
        Form::Plain
    };
    vec![Read {
        name: word,
        byte: first.start_byte() as u32,
        form,
        via: None,
    }]
}
