//! What a blob's fns do with their values, for following a value through its calls (C210)
//!
//! X12 chose the facts ([What X12 found](../design/code-view.md#what-x12-found)), and an ingest
//! sends them with each blob's items:
//!
//! - **Each fn's params in order**, each the locals its pattern binds, `self` among them as a
//!   local of its own.
//! - **Each call's receiver's and arguments' reads**, keyed by its name's line and column as its
//!   edge's [`sites`](crate::code::CodeEdge::sites) key it.
//! - **Each binder's reads**: a `let`, an `if let`, a `match` or a `for`, with the locals it
//!   binds and the call its value is the result of.
//! - **Each fn's return points' reads**: its body's tail, into each branch, and each `return`.
//!
//! A read names a local by its index, with the line it is on, how the expression holds it
//! ([`Form`]), and the call it is read through, if it is read in a slot of a call nested in the
//! expression ([`Via`]). The service builds each binding's uses, the params each fn gives back
//! and the steps from them.

use serde::{Deserialize, Serialize};

/// How an expression holds a local it reads, from the closest hold to the furthest
#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize,
)]
#[serde(rename_all = "lowercase")]
pub enum Form {
    /// The local itself: `x`
    #[default]
    Plain,
    /// A borrow of it or through it: `&x`, `&mut x`, `*x`
    Ref,
    /// A copy or a conversion of it: `x.clone()`, `x.into()`, `T::from(x)`
    Clone,
    /// A part of it: `x.f`, `&x.f`, `x[i]`, `x.unwrap()`
    Field,
    /// Moved into a struct, tuple, variant, array or `vec!` the expression builds
    Struct,
    /// Captured by a closure the expression is
    Closure,
    /// Read to compute something else: a method's result, an operator, a cast
    Computed,
}

impl Form {
    /// The looser of two holds: an expression inside another holds a local as loosely as either
    ///
    /// # Arguments
    ///
    /// * `other` - The hold around it
    ///
    /// # Examples
    ///
    /// ```
    /// use reef_api::values::Form;
    ///
    /// assert_eq!(Form::Ref.within(Form::Field), Form::Field);
    /// assert_eq!(Form::Computed.within(Form::Plain), Form::Computed);
    /// ```
    pub fn within(self, other: Form) -> Form {
        self.max(other)
    }

    /// Whether the form is plain, the default a read is serialized without
    fn is_plain(&self) -> bool {
        *self == Form::Plain
    }
}

/// A call a read is passed through: the read is in one of its slots, and the expression holds
/// what the call returns, so the value goes on only if the callee gives that param back
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Via {
    /// The call, by its index among the blob's calls
    #[serde(rename = "c")]
    pub call: u32,
    /// The slot it is read in: an argument's position, or none for the receiver
    #[serde(rename = "s", default, skip_serializing_if = "Option::is_none")]
    pub slot: Option<u32>,
    /// How the slot holds the read
    #[serde(rename = "i", default, skip_serializing_if = "Form::is_plain")]
    pub inner: Form,
    /// How the expression holds the call's result
    #[serde(rename = "o", default, skip_serializing_if = "Form::is_plain")]
    pub outer: Form,
}

/// One local read in an expression
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ValueRead {
    /// The local, by its index among the blob's locals
    #[serde(rename = "l")]
    pub local: u32,
    /// The 1-based line it is read on
    #[serde(rename = "n")]
    pub line: u32,
    /// How the expression holds it, computed if only through a call
    #[serde(rename = "f", default, skip_serializing_if = "Form::is_plain")]
    pub form: Form,
    /// The call it is passed through, if it is read in a slot of a call nested in the
    /// expression
    #[serde(rename = "v", default, skip_serializing_if = "Option::is_none")]
    pub via: Option<Via>,
}

/// One local a blob's fns bind: a param, a `let`'s or an arm's name, a closure's param, or a
/// fn's `self`
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ValueLocal {
    /// Its name, `self` for a fn's receiver
    pub name: String,
    /// The 1-based line it is bound on
    pub line: u32,
    /// The fn it is bound in, by its index among the blob's fns
    #[serde(rename = "fn")]
    pub func: u32,
}

/// One fn of a blob and what it does with its params
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ValueFn {
    /// The blob's item it is, by its index among the blob's items, or none for a fn declared in
    /// another's body, which no edge ends at
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub item: Option<u32>,
    /// The blob's item its edges start at: itself, or the item its body is in
    pub home: u32,
    /// Its params in order, `self` first where it takes one, each the locals its pattern
    /// binds, none for `_`
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub params: Vec<Vec<u32>>,
    /// What its return points read: its body's tail, into each branch, and each `return`
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub returns: Vec<ValueRead>,
}

/// One call in a blob's fns and what its slots read
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ValueCall {
    /// Its name's 1-based line, as its edge's sites key it
    pub line: u32,
    /// Its name's byte column in that line
    pub col: u32,
    /// Whether it has a receiver, which is its callee's `self`
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub method: bool,
    /// Whether it is written among a macro's tokens, as `name (` or `.name (`
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub tokens: bool,
    /// What its receiver reads
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub recv: Vec<ValueRead>,
    /// What each argument reads, by position
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub args: Vec<Vec<ValueRead>>,
}

/// One binder in a blob's fns: a `let`, an `if let`, a `match` or a `for`
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ValueBinder {
    /// The locals it binds, by their indexes among the blob's locals
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub locals: Vec<u32>,
    /// What its value reads
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub reads: Vec<ValueRead>,
    /// The call its value is the result of, through `?`, `.await`, `unwrap` and the
    /// pass-through methods, by its index among the blob's calls
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub result_of: Option<u32>,
}

/// What a blob's fns do with their values (C210)
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CodeValues {
    /// The locals its fns bind
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub locals: Vec<ValueLocal>,
    /// Its fns, in the order the file holds them
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fns: Vec<ValueFn>,
    /// The calls in its fns
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub calls: Vec<ValueCall>,
    /// The binders in its fns
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub binders: Vec<ValueBinder>,
}

impl CodeValues {
    /// Every read a blob holds, with where it is read
    ///
    /// # Examples
    ///
    /// ```
    /// use reef_api::values::{CodeValues, ReadAt, ValueCall, ValueRead};
    ///
    /// let read = ValueRead { local: 0, line: 3, form: Default::default(), via: None };
    /// let values = CodeValues {
    ///     calls: vec![ValueCall { line: 3, col: 4, args: vec![vec![read]], ..Default::default() }],
    ///     ..Default::default()
    /// };
    /// let reads: Vec<_> = values.reads().collect();
    /// assert_eq!(reads, vec![(ReadAt::Arg(0, 0), &read)]);
    /// ```
    pub fn reads(&self) -> impl Iterator<Item = (ReadAt, &ValueRead)> {
        // each call's receiver and arguments, each binder's value, then each fn's return points
        let calls = self.calls.iter().enumerate().flat_map(|(at, call)| {
            let at = at as u32;
            let recv = call.recv.iter().map(move |read| (ReadAt::Recv(at), read));
            let args = call.args.iter().enumerate().flat_map(move |(arg, reads)| {
                reads
                    .iter()
                    .map(move |read| (ReadAt::Arg(at, arg as u32), read))
            });
            recv.chain(args)
        });
        let binders = self.binders.iter().enumerate().flat_map(|(at, binder)| {
            binder
                .reads
                .iter()
                .map(move |read| (ReadAt::Binder(at as u32), read))
        });
        let returns = self.fns.iter().enumerate().flat_map(|(at, one)| {
            one.returns
                .iter()
                .map(move |read| (ReadAt::Return(at as u32), read))
        });
        calls.chain(binders).chain(returns)
    }
}

/// Where a read is
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum ReadAt {
    /// In a call's receiver, by the call's index
    Recv(u32),
    /// In a call's argument, by the call's index and the argument's position
    Arg(u32, u32),
    /// In a binder's value, by the binder's index
    Binder(u32),
    /// In a fn's return point, by the fn's index
    Return(u32),
}
