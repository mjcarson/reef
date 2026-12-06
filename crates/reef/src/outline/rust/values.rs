//! What a Rust file's fns do with their values (C210), read with tree-sitter beside C192's facts
//! as X12 chose ([What X12 found](../design/code-view.md#what-x12-found))
//!
//! - **A fn's params in order:** `self`, then each param's pattern's names, a `_` keeping its
//!   place, and what its return points read: its body's tail and each `return`.
//! - **Each call's values:** its receiver's reads and each argument's, by position, keyed by its
//!   name's line and column as its edge's sites key it. A macro's `name (` splits its group on
//!   top-level commas.
//! - **Each binder's values:** a `let`, an `if let`, a `match` or a `for`, with the locals it
//!   binds, what its value reads, and the call its value is the result of.
//! - **A read** is a local, how the expression holds it, and the call it is read through, if it
//!   is read in a slot of a call nested in the expression: what the call returns holds the value
//!   only if its callee gives that param back, and a read nested deeper is computed.
//!
//! The walk visits fns in the order C192's facts walk pushes them, skipping what that walk
//! skips, so the two line up fn for fn; a file whose fns don't keeps no values. Each read is
//! then the innermost of the facts' locals in scope where it is, or its fn's `self`.
//!
//! X12 found two faults, fixed here: a closure passed as an argument holds only what it
//! captures, never its own params and `let`s, and a call among a macro's tokens holds what it
//! is passed only if its callee gives it back, as any other call nested in an expression.

use std::collections::HashMap;

use reef_api::outline::ItemKind;
use reef_api::values::{
    CodeValues, Form, ValueBinder, ValueCall, ValueFn, ValueLocal, ValueRead, Via,
};
use tree_sitter::Node;

use super::facts::Facts;

/// The methods whose result is their receiver, a borrow of it or a view borrowing it, a copy of
/// it or a conversion
const PASS_THROUGH: &[&str] = &[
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
const RESULT_THROUGH: &[&str] = &[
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

/// The words a macro's `name (` can't be a call on, as C192's facts walk reads them
const KEYWORDS: &[&str] = &[
    "if", "while", "match", "return", "in", "for", "loop", "move", "as", "let", "fn", "mut", "ref",
    "where", "impl", "dyn", "unsafe", "async", "await", "else", "struct", "enum", "type", "pub",
    "use", "mod", "const", "static", "true", "false", "break", "continue", "trait", "extern",
    "crate", "super", "self", "Self",
];

/// A call a read is passed through, by its name's 0-based line and byte column, before the
/// file's calls are numbered
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Through {
    /// The call's name's 0-based line
    line: u32,
    /// The call's name's byte column
    col: u32,
    /// The slot it is read in: an argument's position, or none for the receiver
    slot: Option<u32>,
    /// How the slot holds the read
    inner: Form,
    /// How the expression holds the call's result
    outer: Form,
}

/// One local read in an expression, by its name, before it is told its local
#[derive(Debug, Clone, PartialEq, Eq)]
struct Read {
    /// The local's name, `self` for a method's receiver
    name: String,
    /// Its byte offset in the file
    byte: u32,
    /// How the expression holds it, computed if only through a call
    form: Form,
    /// The call it is passed through, if it is read in a call nested in the expression
    via: Option<Through>,
    /// The first byte of the outermost closure around it in the expression, whose own params
    /// and `let`s it holds nothing of
    closure: Option<u32>,
}

impl Read {
    /// A read of a name, held as given, through no call or closure
    ///
    /// # Arguments
    ///
    /// * `name` - The local's name
    /// * `byte` - Its byte offset in the file
    /// * `form` - How the expression holds it
    fn new(name: String, byte: u32, form: Form) -> Self {
        Read {
            name,
            byte,
            form,
            via: None,
            closure: None,
        }
    }
}

/// One of a fn's params
#[derive(Debug, Clone, PartialEq, Eq)]
struct Param {
    /// Whether it is `self`
    is_self: bool,
    /// The names its pattern binds, none for `_`
    names: Vec<String>,
}

/// One fn as the walk found it
#[derive(Debug, Clone, PartialEq, Eq)]
struct FnWalked {
    /// Its own name
    name: String,
    /// Its first line, 0-based
    line: u32,
    /// Its body's byte range
    body: Option<(u32, u32)>,
    /// Its params in order, `self` first if it takes one
    params: Vec<Param>,
    /// What its return points read: its body's tail and each `return`
    returns: Vec<Read>,
}

/// One call as the walk found it
#[derive(Debug, Clone, PartialEq, Eq)]
struct CallWalked {
    /// Its name's 0-based line, as C192's facts key a reference
    line: u32,
    /// Its name's byte column in that line
    col: u32,
    /// Whether it has a receiver, which is the callee's `self`
    method: bool,
    /// Whether it is written among a macro's tokens
    tokens: bool,
    /// What its receiver reads
    recv: Vec<Read>,
    /// What each argument reads, by position
    args: Vec<Vec<Read>>,
}

/// One binder as the walk found it
#[derive(Debug, Clone, PartialEq, Eq)]
struct BinderWalked {
    /// Its first byte, which C192's `Local::at` names for each local it binds
    at: u32,
    /// The names it binds
    names: Vec<String>,
    /// What its value reads
    reads: Vec<Read>,
    /// The call its value is the result of, by its name's 0-based line and column
    result_of: Option<(u32, u32)>,
}

/// Everything the walk found in one file
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Walked {
    /// Its fns, in the order C192's facts walk pushes them
    fns: Vec<FnWalked>,
    /// Its calls
    calls: Vec<CallWalked>,
    /// Its binders
    binders: Vec<BinderWalked>,
}

/// What a parsed file's fns do with their values, or `None` where its fns don't line up with
/// its facts' fns
///
/// # Arguments
///
/// * `root` - The file's root node
/// * `text` - The file's text
/// * `facts` - The file's facts, read from the same tree
pub(super) fn read(root: Node, text: &str, facts: &Facts) -> Option<CodeValues> {
    // the walk over the tree, then each read told its local
    let mut walk = Walk {
        src: text.as_bytes(),
        values: Walked::default(),
        fns: Vec::new(),
        closures: Vec::new(),
    };
    walk.walk(root);
    Lined::up(text, facts, &walk.values).map(|lined| lined.values(&walk.values))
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
        "let_declaration" | "empty_statement" | "function_item" | "struct_item" | "enum_item"
        | "union_item" | "impl_item" | "trait_item" | "mod_item" | "use_declaration"
        | "const_item" | "static_item" | "type_item" | "macro_definition" => None,
        _ => Some(last),
    }
}

/// The walk's state: what it found, and where it is
struct Walk<'a> {
    /// The file's bytes
    src: &'a [u8],
    /// What it found so far
    values: Walked,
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
            "attribute_item"
            | "inner_attribute_item"
            | "line_comment"
            | "block_comment"
            | "macro_definition"
            | "use_declaration" => {}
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
                self.visit_binder(node, "pattern", "value");
                self.walk(node);
            }
            "let_condition" => {
                self.visit_binder(node, "pattern", "value");
                self.walk(node);
            }
            "for_expression" => {
                self.visit_binder(node, "pattern", "value");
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
                    self.values.fns[func as usize].returns.extend(reads);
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
        self.values.fns.push(FnWalked {
            name: text(name, src),
            line: node.start_position().row as u32,
            body: body.map(|body| (body.start_byte() as u32, body.end_byte() as u32)),
            params,
            returns: Vec::new(),
        });
        let Some(body) = body else {
            return;
        };
        // its body's tail is a return point
        if let Some(last) = tail(body) {
            let mut reads = Vec::new();
            self.return_reads(last, &mut reads);
            self.values.fns[index as usize].returns.extend(reads);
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
                    out.push(Read::new(name, node.start_byte() as u32, form));
                }
            }
            "self" => out.push(Read::new(
                "self".to_string(),
                node.start_byte() as u32,
                form,
            )),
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
            // a closure holds whatever its body reads, whatever the body makes of it, of the
            // locals it captures: each read keeps the closure, so those it binds itself are left
            // out once they are told their locals
            "closure_expression" => {
                if let Some(body) = node.child_by_field_name("body") {
                    let mut inner = Vec::new();
                    self.reads(body, Form::Plain, &mut inner);
                    for read in &mut inner {
                        read.form = form.within(Form::Closure);
                        read.via = None;
                        read.closure = Some(node.start_byte() as u32);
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
                    None => Some(Through {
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
        let Some((name, function)) = callee(node) else {
            return;
        };
        // a method call's receiver is its callee's `self`
        let (method, recv) = match function.kind() {
            "field_expression" => {
                let mut recv = Vec::new();
                if let Some(value) = function.child_by_field_name("value") {
                    self.reads(value, Form::Plain, &mut recv);
                }
                (true, recv)
            }
            _ => (false, Vec::new()),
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
        self.values.calls.push(CallWalked {
            line: name.start_position().row as u32,
            col: name.start_position().column as u32,
            method,
            tokens: false,
            recv,
            args,
        });
    }

    /// Records a binder's values: the names its pattern binds, what its value reads and the call
    /// its value is the result of
    ///
    /// # Arguments
    ///
    /// * `node` - The binder's node
    /// * `pattern` - Its pattern's field
    /// * `value` - Its value's field
    fn visit_binder(&mut self, node: Node, pattern: &str, value: &str) {
        let src = self.src;
        let mut names = Vec::new();
        if let Some(pattern) = node.child_by_field_name(pattern) {
            pattern_names(pattern, src, &mut names);
        }
        let value = node.child_by_field_name(value);
        self.push_binder(node, names, value);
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
        self.push_binder(node, names, value);
    }

    /// Adds a binder's values
    ///
    /// # Arguments
    ///
    /// * `node` - The binder's node
    /// * `names` - The names it binds
    /// * `value` - Its value's node
    fn push_binder(&mut self, node: Node, names: Vec<String>, value: Option<Node>) {
        let mut reads = Vec::new();
        if let Some(value) = value {
            self.reads(value, Form::Plain, &mut reads);
        }
        let result_of = value.and_then(|value| self.result_of(value));
        self.values.binders.push(BinderWalked {
            at: node.start_byte() as u32,
            names,
            reads,
            result_of,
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
            let (method, recv) = match before {
                Some(".") => (true, token_recv(&tokens[..at - 1], src)),
                _ => (false, Vec::new()),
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
            self.values.calls.push(CallWalked {
                line: token.start_position().row as u32,
                col: token.start_position().column as u32,
                method,
                tokens: true,
                recv,
                args,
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
/// A call among the tokens holds what its group passes it as any call nested in an expression
/// does: a constructor or a wrapper holds its arguments, a conversion copies them, and any other
/// call's result holds them only if its callee gives that param back, so each read in its group
/// keeps the call (X12's second fault). A local followed by a method holds through it the same
/// way, as its receiver.
///
/// # Arguments
///
/// * `tokens` - The tokens
/// * `src` - The file's bytes
/// * `form` - How each is held
/// * `out` - Where the reads go
fn loose_reads(tokens: &[Node], src: &[u8], form: Form, out: &mut Vec<Read>) {
    let mut at = 0;
    while at < tokens.len() {
        let token = tokens[at];
        // a group no call heads is read the same way
        if token.kind() == "token_tree" {
            let mut cursor = token.walk();
            let inner: Vec<Node> = token.children(&mut cursor).collect();
            loose_reads(&inner, src, form, out);
            at += 1;
            continue;
        }
        let word = text(token, src);
        let before = at.checked_sub(1).map(|prev| tokens[prev].kind());
        let next = tokens.get(at + 1);
        // a call's `name (` holds its group's reads as its slots
        if token.kind() == "identifier"
            && !KEYWORDS.contains(&word.as_str())
            && let Some(group) = next.filter(|next| opens_call(**next))
        {
            let tail2 = match (before, at.checked_sub(2)) {
                (Some("::"), Some(prev)) => format!("{}::{word}", text(tokens[prev], src)),
                _ => word.clone(),
            };
            group_reads(token, *group, &word, &tail2, src, form, out);
            at += 2;
            continue;
        }
        at += 1;
        if !(token.kind() == "identifier" || word == "self") || capitalized(&word) {
            continue;
        }
        if KEYWORDS.contains(&word.as_str()) && word != "self" {
            continue;
        }
        // a field or a method after a dot, or a path's segment, is no local
        if matches!(before, Some(".") | Some("::")) {
            continue;
        }
        // a macro's or a path's head is no local
        if next.is_some_and(|next| matches!(next.kind(), "!" | "::")) {
            continue;
        }
        // a local, held through the fields and methods after it
        out.push(chain_read(tokens, at - 1, src, form));
    }
}

/// Whether a token is a group a call's name opens: `(..)`
///
/// # Arguments
///
/// * `token` - The token
fn opens_call(token: Node) -> bool {
    token.kind() == "token_tree" && token.child(0).map(|open| open.kind()) == Some("(")
}

/// A read held as loosely as the expression around it holds it: a read through a call holds
/// the call's result that loosely, and any other read itself
///
/// # Arguments
///
/// * `read` - The read
/// * `around` - How the expression around it holds it
fn held(mut read: Read, around: Form) -> Read {
    match read.via.as_mut() {
        Some(via) => via.outer = via.outer.within(around),
        None => read.form = read.form.within(around),
    }
    read
}

/// What a call among a macro's tokens reads in its group: a constructor or a wrapper holds its
/// arguments, a conversion copies them, and any other call's arguments keep the call, a read
/// already through a call nested deeper being computed
///
/// # Arguments
///
/// * `name` - The call's name's token
/// * `group` - Its group's token
/// * `word` - Its name
/// * `tail2` - Its path's last two segments, or its name alone
/// * `src` - The file's bytes
/// * `form` - How the expression around the call holds what it gives
/// * `out` - Where the reads go
fn group_reads(
    name: Node,
    group: Node,
    word: &str,
    tail2: &str,
    src: &[u8],
    form: Form,
    out: &mut Vec<Read>,
) {
    // its group's tokens, split on the commas between arguments
    let mut cursor = group.walk();
    let inner: Vec<Node> = group
        .children(&mut cursor)
        .filter(|child| !matches!(child.kind(), "(" | ")"))
        .collect();
    let args = inner
        .split(|token| token.kind() == ",")
        .filter(|part| !part.is_empty());
    // a constructor or a wrapper holds them, a conversion copies them
    let around = if capitalized(word) || WRAPPERS.contains(&tail2) {
        Some(Form::Struct)
    } else if word == "from" || CONVERSIONS.contains(&tail2) {
        Some(Form::Clone)
    } else {
        None
    };
    for (slot, part) in args.enumerate() {
        let mut reads = Vec::new();
        token_arg_reads(part, src, &mut reads);
        for read in reads {
            let read = match around {
                Some(around) => held(read, form.within(around)),
                // any other call's result holds each only through its callee
                None => through(read, name, Some(slot as u32), form),
            };
            out.push(read);
        }
    }
}

/// A read in a slot of a call nested in an expression: it keeps the call, unless it is already
/// read through one nested deeper, which leaves it computed
///
/// # Arguments
///
/// * `read` - The read, as its slot holds it
/// * `name` - The call's name's node
/// * `slot` - The slot: an argument's position, or none for the receiver
/// * `outer` - How the expression holds the call's result
fn through(mut read: Read, name: Node, slot: Option<u32>, outer: Form) -> Read {
    read.via = match read.via {
        None => Some(Through {
            line: name.start_position().row as u32,
            col: name.start_position().column as u32,
            slot,
            inner: read.form,
            outer,
        }),
        Some(_) => None,
    };
    read.form = Form::Computed;
    read
}

/// A local among a macro's tokens, held through the fields and methods after it: a field is a
/// part of it, a pass-through method keeps it, and any other method holds it as its receiver,
/// only if its callee gives it back, one after that leaving it computed
///
/// # Arguments
///
/// * `tokens` - The tokens
/// * `at` - The local's token, by its index
/// * `src` - The file's bytes
/// * `form` - How the expression around it holds it
fn chain_read(tokens: &[Node], at: usize, src: &[u8], form: Form) -> Read {
    let local = tokens[at];
    let mut read = Read::new(text(local, src), local.start_byte() as u32, Form::Plain);
    // each `.name` after it, and its group if it is called
    let mut next = at + 1;
    while next + 1 < tokens.len()
        && tokens[next].kind() == "."
        && matches!(tokens[next + 1].kind(), "identifier" | "integer_literal")
    {
        let name = tokens[next + 1];
        let word = text(name, src);
        let called = tokens.get(next + 2).is_some_and(|group| opens_call(*group));
        let kept = if !called {
            Some(Form::Field)
        } else if PASS_THROUGH.contains(&word.as_str()) {
            Some(Form::Clone)
        } else if RESULT_THROUGH.contains(&word.as_str()) {
            Some(Form::Field)
        } else {
            None
        };
        read = match (kept, read.via.is_some()) {
            // a field or a pass-through method keeps what it is called on
            (Some(kept), _) => held(read, kept),
            // the first other method holds it as its receiver
            (None, false) => through(read, name, None, Form::Plain),
            // and one after that computes from its result
            (None, true) => {
                return Read::new(text(local, src), local.start_byte() as u32, Form::Computed);
            }
        };
        next += if called { 3 } else { 2 };
    }
    held(read, form)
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
            out.push(Read::new(
                text(*local, src),
                local.start_byte() as u32,
                form,
            ));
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
    vec![Read::new(word, first.start_byte() as u32, form)]
}

/// A file's walk lined up with its facts: each walked fn with its `Fn` fact, and each fact's
/// local with its place among the values' locals
struct Lined<'a> {
    /// The file's facts
    facts: &'a Facts,
    /// The start of each line, by its 0-based number
    starts: Vec<u32>,
    /// Each walked fn's fact, by its index among the facts' items
    fn_facts: Vec<u32>,
    /// Each fact's local's place among the values' locals, where it is bound in a fn
    local_at: Vec<Option<u32>>,
    /// Each fn's `self`, by its place among the values' locals, where it takes one
    self_at: Vec<Option<u32>>,
    /// The facts' locals bound in a fn, by their names
    by_name: HashMap<&'a str, Vec<u32>>,
    /// The values' locals
    locals: Vec<ValueLocal>,
    /// Each walked call's index, by its name's 0-based line and column
    call_at: HashMap<(u32, u32), u32>,
}

impl<'a> Lined<'a> {
    /// A file's walk lined up with its facts, or `None` where its fns don't line up, name for
    /// name
    ///
    /// # Arguments
    ///
    /// * `text` - The file's text
    /// * `facts` - Its facts
    /// * `walked` - What the walk found
    fn up(text: &str, facts: &'a Facts, walked: &Walked) -> Option<Lined<'a>> {
        // the facts' fns, in the order its walk pushed them, each the walk's fn of its name
        let fn_facts: Vec<u32> = facts
            .items
            .iter()
            .enumerate()
            .filter(|(_, fact)| fact.kind == ItemKind::Fn)
            .map(|(at, _)| at as u32)
            .collect();
        let aligned = fn_facts.len() == walked.fns.len()
            && fn_facts
                .iter()
                .zip(&walked.fns)
                .all(|(fact, one)| facts.items[*fact as usize].name == one.name);
        if !aligned {
            return None;
        }
        // where each line starts, for a byte's line
        let starts: Vec<u32> = std::iter::once(0)
            .chain(
                text.bytes()
                    .enumerate()
                    .filter(|(_, byte)| *byte == b'\n')
                    .map(|(at, _)| at as u32 + 1),
            )
            .collect();
        let mut lined = Lined {
            facts,
            starts,
            fn_facts,
            local_at: vec![None; facts.locals.len()],
            self_at: vec![None; walked.fns.len()],
            by_name: HashMap::new(),
            locals: Vec::new(),
            call_at: walked
                .calls
                .iter()
                .enumerate()
                .map(|(at, call)| ((call.line, call.col), at as u32))
                .collect(),
        };
        // each fn's `self` first, on its first line
        let fn_of: HashMap<u32, u32> = lined
            .fn_facts
            .iter()
            .enumerate()
            .map(|(at, fact)| (*fact, at as u32))
            .collect();
        for (at, one) in walked.fns.iter().enumerate() {
            if one.params.first().is_some_and(|param| param.is_self) {
                lined.self_at[at] = Some(lined.locals.len() as u32);
                lined.locals.push(ValueLocal {
                    name: "self".to_string(),
                    line: one.line + 1,
                    func: at as u32,
                });
            }
        }
        // then each local the facts bind in a fn, a param on its fn's first line
        for (at, local) in facts.locals.iter().enumerate() {
            let Some(&func) = fn_of.get(&local.from) else {
                continue;
            };
            let one = &walked.fns[func as usize];
            let param = one
                .body
                .is_some_and(|(body, _)| local.start == body && local.at == body);
            let line = match param {
                true => one.line + 1,
                false => lined.line_of(local.at),
            };
            lined.local_at[at] = Some(lined.locals.len() as u32);
            lined.locals.push(ValueLocal {
                name: local.name.clone(),
                line,
                func,
            });
            lined
                .by_name
                .entry(local.name.as_str())
                .or_default()
                .push(at as u32);
        }
        Some(lined)
    }

    /// The 1-based line a byte is on
    ///
    /// # Arguments
    ///
    /// * `byte` - The byte's offset in the file
    fn line_of(&self, byte: u32) -> u32 {
        self.starts.partition_point(|start| *start <= byte) as u32
    }

    /// The fn whose body holds a byte, the innermost, by its index among the walk's fns
    ///
    /// # Arguments
    ///
    /// * `walked` - What the walk found
    /// * `byte` - The byte's offset in the file
    fn fn_at(walked: &Walked, byte: u32) -> Option<usize> {
        // the fn with the latest body start that still holds the byte
        walked
            .fns
            .iter()
            .enumerate()
            .filter_map(|(at, one)| one.body.map(|body| (at, body)))
            .filter(|(_, (start, end))| *start <= byte && byte < *end)
            .max_by_key(|(_, (start, _))| *start)
            .map(|(at, _)| at)
    }

    /// The local a name read at a byte is: its fn's `self`, or the innermost of the facts'
    /// locals of that name in scope there, by its place among the values' locals
    ///
    /// # Arguments
    ///
    /// * `walked` - What the walk found
    /// * `name` - The name read
    /// * `byte` - Where it is read
    fn local(&self, walked: &Walked, name: &str, byte: u32) -> Option<(u32, u32)> {
        // `self` is the innermost fn's, if it takes one
        if name == "self" {
            let func = Lined::fn_at(walked, byte)?;
            let body = walked.fns[func].body.map_or(0, |(start, _)| start);
            return self.self_at[func].map(|local| (local, body));
        }
        // else the local of that name whose scope holds the byte and starts last
        let at = self
            .by_name
            .get(name)?
            .iter()
            .filter(|at| {
                let local = &self.facts.locals[**at as usize];
                local.start <= byte && byte < local.end
            })
            .max_by_key(|at| self.facts.locals[**at as usize].start)?;
        let start = self.facts.locals[*at as usize].start;
        self.local_at[*at as usize].map(|local| (local, start))
    }

    /// One read told its local, or `None` where it names none, or a closure holding it binds it
    /// itself (X12's first fault): only what a closure captures is held by it
    ///
    /// # Arguments
    ///
    /// * `walked` - What the walk found
    /// * `read` - The read
    fn read(&self, walked: &Walked, read: &Read) -> Option<ValueRead> {
        let (local, start) = self.local(walked, &read.name, read.byte)?;
        // a closure's own param or `let`, bound inside it, is none of what it captures
        if read.closure.is_some_and(|closure| start >= closure) {
            return None;
        }
        // the call it is read through, which a call the walk didn't find leaves computed
        let via = read.via.and_then(|via| {
            let call = *self.call_at.get(&(via.line, via.col))?;
            Some(Via {
                call,
                slot: via.slot,
                inner: via.inner,
                outer: via.outer,
            })
        });
        Some(ValueRead {
            local,
            line: self.line_of(read.byte),
            form: read.form,
            via,
        })
    }

    /// Some reads told their locals, those naming none left out
    ///
    /// # Arguments
    ///
    /// * `walked` - What the walk found
    /// * `reads` - The reads
    fn reads(&self, walked: &Walked, reads: &[Read]) -> Vec<ValueRead> {
        reads
            .iter()
            .filter_map(|read| self.read(walked, read))
            .collect()
    }

    /// The values the walk found, each read told its local
    ///
    /// # Arguments
    ///
    /// * `walked` - What the walk found
    fn values(self, walked: &Walked) -> CodeValues {
        // each call's slots
        let calls = walked
            .calls
            .iter()
            .map(|call| ValueCall {
                line: call.line + 1,
                col: call.col,
                method: call.method,
                tokens: call.tokens,
                recv: self.reads(walked, &call.recv),
                args: call
                    .args
                    .iter()
                    .map(|reads| self.reads(walked, reads))
                    .collect(),
            })
            .collect();
        // each binder's locals: the facts' locals it binds of the names it binds
        let binders = walked
            .binders
            .iter()
            .map(|binder| {
                let locals = self
                    .facts
                    .locals
                    .iter()
                    .enumerate()
                    .filter(|(_, local)| {
                        local.at == binder.at && binder.names.contains(&local.name)
                    })
                    .filter_map(|(at, _)| self.local_at[at])
                    .collect();
                ValueBinder {
                    locals,
                    reads: self.reads(walked, &binder.reads),
                    result_of: binder
                        .result_of
                        .and_then(|place| self.call_at.get(&place).copied()),
                }
            })
            .collect();
        // each fn's item, its params' locals in order and its return points
        let fns = walked
            .fns
            .iter()
            .enumerate()
            .map(|(at, one)| {
                let fact = self.fn_facts[at];
                let item = &self.facts.items[fact as usize];
                let body = one.body.map_or(0, |(start, _)| start);
                let params = one
                    .params
                    .iter()
                    .map(|param| match param.is_self {
                        true => self.self_at[at].into_iter().collect(),
                        // a param's local is bound over its fn's body, from its start
                        false => param
                            .names
                            .iter()
                            .filter_map(|name| {
                                self.by_name.get(name.as_str())?.iter().find(|local| {
                                    let local = &self.facts.locals[**local as usize];
                                    local.from == fact && local.start == body && local.at == body
                                })
                            })
                            .filter_map(|local| self.local_at[*local as usize])
                            .collect(),
                    })
                    .collect();
                ValueFn {
                    item: item.code,
                    home: item.home,
                    params,
                    returns: self.reads(walked, &one.returns),
                }
            })
            .collect();
        CodeValues {
            locals: self.locals,
            fns,
            calls,
            binders,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::code;
    use super::super::facts;
    use super::*;

    /// A source's values, which must parse and line up
    ///
    /// # Arguments
    ///
    /// * `text` - The source
    fn values_of(text: &str) -> CodeValues {
        // one parse, then its items, facts and values, as an ingest reads them
        let tree = code::parse(text).expect("the source parses");
        let root = tree.root_node();
        let items = code::items_of(root, text, true);
        let facts = facts::read(root, text, &items);
        read(root, text, &facts).expect("its fns line up")
    }

    /// The call whose name is the first `name` written before a `(`
    ///
    /// # Arguments
    ///
    /// * `text` - The source
    /// * `values` - Its values
    /// * `name` - The callee's name
    fn call<'a>(text: &str, values: &'a CodeValues, name: &str) -> &'a ValueCall {
        // the name's line and column, from the first place it is called
        let at = text
            .find(&format!("{name}("))
            .unwrap_or_else(|| panic!("a call to {name}"));
        let line = text[..at].matches('\n').count() as u32 + 1;
        let col = (at - text[..at].rfind('\n').map_or(0, |nl| nl + 1)) as u32;
        values
            .calls
            .iter()
            .find(|call| (call.line, call.col) == (line, col))
            .unwrap_or_else(|| panic!("the call to {name} at {line}:{col}"))
    }

    /// Each read's local's name and form
    ///
    /// # Arguments
    ///
    /// * `values` - The values the reads are in
    /// * `reads` - The reads
    fn shapes<'a>(values: &'a CodeValues, reads: &[ValueRead]) -> Vec<(&'a str, Form)> {
        reads
            .iter()
            .map(|read| (values.locals[read.local as usize].name.as_str(), read.form))
            .collect()
    }

    /// The names of a fn's params' locals, in order
    ///
    /// # Arguments
    ///
    /// * `values` - The values
    /// * `func` - The fn, by its index
    fn params(values: &CodeValues, func: usize) -> Vec<Vec<&str>> {
        values.fns[func]
            .params
            .iter()
            .map(|locals| {
                locals
                    .iter()
                    .map(|local| values.locals[*local as usize].name.as_str())
                    .collect()
            })
            .collect()
    }

    #[test]
    fn params_are_kept_in_order_with_self_and_underscore() {
        let values = values_of(
            "impl S {\n    fn m(&mut self, _: u32, (a, b): (u8, u8), State(c): State<C>, mut d: D) {}\n}\n",
        );
        // self first, `_` keeping its place, a tuple's and a variant's names, `mut` seen through
        let found = params(&values, 0);
        assert_eq!(
            found,
            vec![vec!["self"], vec![], vec!["a", "b"], vec!["c"], vec!["d"]]
        );
        // each on its fn's line
        assert!(values.locals.iter().all(|local| local.line == 2));
    }

    #[test]
    fn each_form_is_read_as_it_is_held() {
        let text = "fn f(x: X, s: S) {\n    plain(x);\n    borrow(&x, &mut x, *x);\n    copy(x.clone(), x.into(), X::from(x), Arc::clone(&x));\n    part(x.f, &x.f, x.f.clone(), x[0]);\n    held(S { a: x }, S { x }, (x, 1), [x], Some(x), Box::new(x), vec![x]);\n    caught(|| x.len());\n    computed(x.len(), x + 1, x as u64, format!(\"{}\", x), g(x));\n}\n";
        let values = values_of(text);
        let arg = |name: &str, at: usize| shapes(&values, &call(text, &values, name).args[at]);
        assert_eq!(arg("plain", 0), vec![("x", Form::Plain)]);
        for at in 0..3 {
            assert_eq!(arg("borrow", at), vec![("x", Form::Ref)]);
        }
        for at in 0..4 {
            assert_eq!(arg("copy", at), vec![("x", Form::Clone)]);
        }
        for at in 0..4 {
            assert_eq!(arg("part", at), vec![("x", Form::Field)]);
        }
        for at in 0..7 {
            assert_eq!(arg("held", at), vec![("x", Form::Struct)], "held {at}");
        }
        assert_eq!(arg("caught", 0), vec![("x", Form::Closure)]);
        for at in 0..5 {
            assert_eq!(
                arg("computed", at),
                vec![("x", Form::Computed)],
                "computed {at}"
            );
        }
    }

    #[test]
    fn a_read_in_a_nested_call_keeps_the_call() {
        let text = "fn f(x: X, y: Y) {\n    outer(&inner(x, y.len()), x.unwrap(), x.iter());\n}\n";
        let values = values_of(text);
        let reads = &call(text, &values, "outer").args[0];
        let inner = values
            .calls
            .iter()
            .position(|one| one == call(text, &values, "inner"))
            .unwrap() as u32;
        // `x` in `inner`'s first slot, the result borrowed: on only if `inner` gives it back
        assert_eq!(shapes(&values, &reads[..1]), vec![("x", Form::Computed)]);
        let via = reads[0].via.expect("x is read through inner");
        assert_eq!((via.call, via.slot), (inner, Some(0)));
        assert_eq!((via.inner, via.outer), (Form::Plain, Form::Ref));
        // `y` nested two calls deep is only computed
        assert_eq!(shapes(&values, &reads[1..]), vec![("y", Form::Computed)]);
        assert_eq!(reads[1].via, None);
        // `unwrap` gives a part of it, `iter` a view borrowing it
        let outer = call(text, &values, "outer");
        assert_eq!(shapes(&values, &outer.args[1]), vec![("x", Form::Field)]);
        assert_eq!(shapes(&values, &outer.args[2]), vec![("x", Form::Clone)]);
        // each read keeps its line
        assert!(reads.iter().all(|read| read.line == 2));
    }

    #[test]
    fn a_method_call_reads_its_receiver_apart_from_its_arguments() {
        let text = "impl S {\n    fn f(&self, x: X, y: Y) {\n        x.go(&y);\n        self.cache.get(y);\n        T::run(x, y);\n    }\n}\n";
        let values = values_of(text);
        let go = call(text, &values, "go");
        assert!(go.method);
        assert_eq!(shapes(&values, &go.recv), vec![("x", Form::Plain)]);
        assert_eq!(shapes(&values, &go.args[0]), vec![("y", Form::Ref)]);
        // a field's method holds a part of its owner as `self`
        let get = call(text, &values, "get");
        assert_eq!(shapes(&values, &get.recv), vec![("self", Form::Field)]);
        // a path call has no receiver: its first argument is a fn's `self` if it takes one
        let run = call(text, &values, "run");
        assert!(!run.method);
        assert!(run.recv.is_empty());
        assert_eq!(run.args.len(), 2);
    }

    #[test]
    fn binders_keep_their_locals_reads_and_the_call_they_are_the_result_of() {
        let text = "async fn f(x: X) -> R {\n    let y = make(&x)?;\n    let z = fetch(x).await.unwrap();\n    let (a, b) = pair(x);\n    if let Some(w) = find(x) {}\n    for item in &x.items {}\n    let n = x.len();\n    y\n}\n";
        let values = values_of(text);
        let index = |name: &str| {
            let one = call(text, &values, name);
            values.calls.iter().position(|call| call == one).unwrap() as u32
        };
        let names = |at: usize| -> Vec<&str> {
            values.binders[at]
                .locals
                .iter()
                .map(|local| values.locals[*local as usize].name.as_str())
                .collect()
        };
        assert_eq!(names(0), vec!["y"]);
        assert_eq!(
            shapes(&values, &values.binders[0].reads),
            vec![("x", Form::Computed)]
        );
        assert_eq!(values.binders[0].result_of, Some(index("make")));
        assert_eq!(values.binders[1].result_of, Some(index("fetch")));
        assert_eq!(names(2), vec!["a", "b"]);
        assert_eq!(names(3), vec!["w"]);
        assert_eq!(
            shapes(&values, &values.binders[4].reads),
            vec![("x", Form::Field)]
        );
        // a method's own result is the call it is, never its receiver's
        assert_eq!(values.binders[5].result_of, Some(index("len")));
        // each `let`'s local on its line, and the tail a return point
        assert_eq!(values.locals[values.binders[2].locals[0] as usize].line, 4);
        assert_eq!(
            shapes(&values, &values.fns[0].returns),
            vec![("y", Form::Plain)]
        );
    }

    #[test]
    fn return_points_are_the_tail_each_branch_and_each_return() {
        let values = values_of(
            "fn f(a: A, b: B, c: C) -> Out {\n    if c.ok() {\n        return Out { a };\n    }\n    match b {\n        B::One => b.clone(),\n        _ => { helper(); a.len() }\n    }\n}\n",
        );
        let mut returns = shapes(&values, &values.fns[0].returns);
        returns.sort();
        assert_eq!(
            returns,
            vec![
                ("a", Form::Struct),
                ("a", Form::Computed),
                ("b", Form::Clone)
            ]
        );
    }

    #[test]
    fn a_return_in_a_closure_is_the_closures() {
        let values =
            values_of("fn f(a: A) -> u32 {\n    let g = |x: u32| { return a; };\n    0\n}\n");
        assert!(values.fns[0].returns.is_empty());
    }

    #[test]
    fn a_macros_calls_read_their_arguments_from_tokens() {
        let text = "impl S {\n    fn f(&self, x: X, y: Y) {\n        assert_eq!(check(&x, y.f, x.clone(), x.len()), 1);\n        debug!(self.store.put(x));\n    }\n}\n";
        let values = values_of(text);
        let check = call(text, &values, "check");
        assert!(!check.method);
        assert_eq!(shapes(&values, &check.args[0]), vec![("x", Form::Ref)]);
        assert_eq!(shapes(&values, &check.args[1]), vec![("y", Form::Field)]);
        assert_eq!(shapes(&values, &check.args[2]), vec![("x", Form::Clone)]);
        assert_eq!(shapes(&values, &check.args[3]), vec![("x", Form::Computed)]);
        let put = call(text, &values, "put");
        assert!(put.method);
        assert_eq!(shapes(&values, &put.recv), vec![("self", Form::Field)]);
        assert_eq!(shapes(&values, &put.args[0]), vec![("x", Form::Plain)]);
    }

    #[test]
    fn fns_line_up_with_the_facts_and_their_items() {
        let text = "mod a {\n    pub fn one() {}\n}\nimpl S {\n    fn two(&self) {\n        fn inner() {}\n        let f = |x: u32| x;\n    }\n}\ntrait T {\n    fn three(&self);\n}\nextern \"C\" {\n    fn four();\n}\nmacro_rules! m { () => { fn hidden() {} } }\nconst C: u32 = { fn five() -> u32 { 1 } five() };\n";
        let tree = code::parse(text).unwrap();
        let items = code::items_of(tree.root_node(), text, true);
        let values = values_of(text);
        // a fn of the file is its item, one in another's body its own and lands on that one
        let named = |at: usize| {
            values.fns[at]
                .item
                .map(|item| items.items[item as usize].name.as_str())
        };
        assert_eq!(values.fns.len(), 6);
        assert_eq!(named(0), Some("a::one"));
        assert_eq!(named(1), Some("S::two"));
        assert_eq!(
            items.items[values.fns[2].home as usize].name.as_str(),
            "S::two"
        );
        assert_eq!(named(3), Some("T::three"));
    }

    #[test]
    fn a_closure_passed_holds_only_what_it_captures() {
        // X12's first fault: the closure's own param and `let` read as captured
        let text = "fn f(id: Id, items: Items) {\n    cancel(|(owner, _)| *owner == id);\n    with(&items, |v| { let t = v.last(); keep(t) });\n}\n";
        let values = values_of(text);
        assert_eq!(
            shapes(&values, &call(text, &values, "cancel").args[0]),
            vec![("id", Form::Closure)]
        );
        // `v` and `t` are the closure's own, so only `items` is passed to `with`
        assert_eq!(
            shapes(&values, &call(text, &values, "with").args[0]),
            vec![("items", Form::Ref)]
        );
        assert!(call(text, &values, "with").args[1].is_empty());
        // inside it, its own `t` is still read
        assert_eq!(
            shapes(&values, &call(text, &values, "keep").args[0]),
            vec![("t", Form::Plain)]
        );
    }

    #[test]
    fn a_call_among_a_macros_tokens_holds_only_what_its_callee_gives_back() {
        // X12's second fault: a call nested in `vec![..]`'s tokens read as held by the `vec`
        let text =
            "fn f(x: X, y: Y, z: Z) {\n    take(vec![show(x), Some(y), z.len(), z.clone()]);\n}\n";
        let values = values_of(text);
        let reads = &call(text, &values, "take").args[0];
        let show = values
            .calls
            .iter()
            .position(|one| one == call(text, &values, "show"))
            .unwrap() as u32;
        // `x` goes on only if `show` gives it back, into the `vec`
        assert_eq!(shapes(&values, &reads[..1]), vec![("x", Form::Computed)]);
        let via = reads[0].via.expect("x is read through show");
        assert_eq!(
            (via.call, via.slot, via.outer),
            (show, Some(0), Form::Struct)
        );
        // a variant holds `y`, and `z.len()` is no call's own, so only computed
        assert_eq!(shapes(&values, &reads[1..2]), vec![("y", Form::Struct)]);
        assert_eq!(shapes(&values, &reads[2..3]), vec![("z", Form::Computed)]);
        // a pass-through method keeps it
        assert_eq!(shapes(&values, &reads[3..]), vec![("z", Form::Struct)]);
    }

    #[test]
    fn a_closure_captures_its_fns_self() {
        // `self` is bound before any closure in its fn, so a closure reading it captures it
        let text = "impl S {\n    fn f(&self) {\n        run(|| self.go());\n    }\n}\n";
        let values = values_of(text);
        assert_eq!(
            shapes(&values, &call(text, &values, "run").args[0]),
            vec![("self", Form::Closure)]
        );
    }
}
