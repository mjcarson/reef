//! The value walk's facts on small sources: params in order, each form a read is held in, a
//! call's receiver and arguments, binders and their results, return points, and fns lining up
//! with reef's own facts

use x12_values::repo::Source;
use x12_values::values::{self, CallKind, FileValues, Form, Read};

/// Reads a source's values, which must parse
///
/// # Arguments
///
/// * `text` - The source
fn read(text: &str) -> FileValues {
    values::read(text).expect("the source parses")
}

/// The reads of one call's argument, by the call's name and the argument's position
///
/// # Arguments
///
/// * `found` - The file's values
/// * `name` - The callee's name
/// * `arg` - The argument's position
fn arg<'a>(found: &'a FileValues, name: &str, arg: usize) -> &'a [Read] {
    let call = found
        .calls
        .iter()
        .find(|call| call.name == name)
        .unwrap_or_else(|| panic!("a call to {name}"));
    &call.args[arg]
}

/// Each read's name and form
///
/// # Arguments
///
/// * `reads` - The reads
fn shapes(reads: &[Read]) -> Vec<(&str, Form)> {
    reads
        .iter()
        .map(|read| (read.name.as_str(), read.form))
        .collect()
}

#[test]
fn params_are_kept_in_order_with_self_and_underscore() {
    let found = read(
        "impl S {\n    fn m(&mut self, _: u32, (a, b): (u8, u8), State(c): State<C>, mut d: D) {}\n}\n",
    );
    let params = &found.fns[0].params;
    // self first, `_` keeping its place, a tuple's and a variant's names, `mut` seen through
    assert!(params[0].is_self);
    assert!(params[1].names.is_empty());
    assert_eq!(params[2].names, vec!["a", "b"]);
    assert_eq!(params[3].names, vec!["c"]);
    assert_eq!(params[4].names, vec!["d"]);
    assert_eq!(params.len(), 5);
}

#[test]
fn each_form_is_read_as_it_is_held() {
    let found = read(
        "fn f(x: X, s: S) {\n    plain(x);\n    borrow(&x, &mut x, *x);\n    copy(x.clone(), x.into(), X::from(x), Arc::clone(&x));\n    part(x.f, &x.f, x.f.clone(), x[0]);\n    held(S { a: x }, S { x }, (x, 1), [x], Some(x), Box::new(x), vec![x]);\n    caught(|| x.len());\n    computed(x.len(), x + 1, x as u64, format!(\"{}\", x), g(x));\n}\n",
    );
    assert_eq!(shapes(arg(&found, "plain", 0)), vec![("x", Form::Plain)]);
    for at in 0..3 {
        assert_eq!(shapes(arg(&found, "borrow", at)), vec![("x", Form::Ref)]);
    }
    for at in 0..4 {
        assert_eq!(shapes(arg(&found, "copy", at)), vec![("x", Form::Clone)]);
    }
    for at in 0..4 {
        assert_eq!(shapes(arg(&found, "part", at)), vec![("x", Form::Field)]);
    }
    for at in 0..7 {
        assert_eq!(shapes(arg(&found, "held", at)), vec![("x", Form::Struct)], "held {at}");
    }
    assert_eq!(shapes(arg(&found, "caught", 0)), vec![("x", Form::Closure)]);
    for at in 0..5 {
        assert_eq!(shapes(arg(&found, "computed", at)), vec![("x", Form::Computed)], "computed {at}");
    }
}

#[test]
fn a_read_in_a_nested_call_keeps_the_call() {
    let found = read("fn f(x: X, y: Y) {\n    outer(&inner(x, y.len()), x.unwrap(), x.iter());\n}\n");
    let reads = arg(&found, "outer", 0);
    let inner = found.calls.iter().find(|call| call.name == "inner").unwrap();
    // `x` in `inner`'s first slot, the result borrowed: on only if `inner` gives it back
    assert_eq!(reads[0].name, "x");
    assert_eq!(reads[0].form, Form::Computed);
    let via = reads[0].via.expect("x is read through inner");
    assert_eq!((via.line, via.col, via.slot), (inner.line, inner.col, Some(0)));
    assert_eq!((via.inner, via.outer), (Form::Plain, Form::Ref));
    // `y` nested two calls deep is only computed
    assert_eq!(reads[1].name, "y");
    assert_eq!(reads[1].via, None);
    // `unwrap` gives a part of it, `iter` a view borrowing it
    assert_eq!(shapes(arg(&found, "outer", 1)), vec![("x", Form::Field)]);
    assert_eq!(shapes(arg(&found, "outer", 2)), vec![("x", Form::Clone)]);
}

#[test]
fn a_method_call_reads_its_receiver_apart_from_its_arguments() {
    let found = read("fn f(x: X, y: Y) {\n    x.go(&y);\n    self.cache.get(y);\n    T::go(x, y);\n}\n");
    let go = &found.calls[0];
    assert_eq!(go.kind, CallKind::Method);
    assert!(go.method);
    assert_eq!(shapes(&go.recv), vec![("x", Form::Plain)]);
    assert_eq!(shapes(&go.args[0]), vec![("y", Form::Ref)]);
    // a field's method holds a part of its owner as `self`
    let get = &found.calls[1];
    assert_eq!(shapes(&get.recv), vec![("self", Form::Field)]);
    // a path call has no receiver: its first argument is a fn's `self` if it takes one
    let path = &found.calls[2];
    assert_eq!(path.kind, CallKind::Path);
    assert!(!path.method);
    assert!(path.recv.is_empty());
    assert_eq!(path.path, vec!["T", "go"]);
    assert_eq!(path.args.len(), 2);
}

#[test]
fn a_call_in_a_closure_knows_the_closure() {
    let found = read("fn f(x: X) {\n    items.iter().map(|i| check(&x, i));\n    after(x);\n}\n");
    let check = found.calls.iter().find(|call| call.name == "check").unwrap();
    let after = found.calls.iter().find(|call| call.name == "after").unwrap();
    assert!(check.closure.is_some());
    assert_eq!(after.closure, None);
    assert_eq!(check.func, Some(0));
}

#[test]
fn binders_keep_their_names_reads_and_the_call_they_are_the_result_of() {
    let found = read(
        "async fn f(x: X) -> R {\n    let y = make(&x)?;\n    let z = fetch(x).await.unwrap();\n    let (a, b) = pair(x);\n    if let Some(w) = find(x) {}\n    for item in &x.items {}\n    let n = x.len();\n    y\n}\n",
    );
    let binders = &found.binders;
    assert_eq!(binders[0].names, vec!["y"]);
    assert_eq!(shapes(&binders[0].reads), vec![("x", Form::Computed)]);
    let make = found.calls.iter().find(|call| call.name == "make").unwrap();
    assert_eq!(binders[0].result_of, Some((make.line, make.col)));
    let fetch = found.calls.iter().find(|call| call.name == "fetch").unwrap();
    assert_eq!(binders[1].result_of, Some((fetch.line, fetch.col)));
    assert_eq!(binders[2].names, vec!["a", "b"]);
    assert_eq!(binders[3].names, vec!["w"]);
    assert_eq!(shapes(&binders[4].reads), vec![("x", Form::Field)]);
    // a method's own result is the call it is, never its receiver's
    let len = found.calls.iter().find(|call| call.name == "len").unwrap();
    assert_eq!(binders[5].result_of, Some((len.line, len.col)));
    // the tail is a return point
    assert_eq!(shapes(&found.fns[0].returns), vec![("y", Form::Plain)]);
}

#[test]
fn return_points_are_the_tail_each_branch_and_each_return() {
    let found = read(
        "fn f(a: A, b: B, c: C) -> Out {\n    if c.ok() {\n        return Out { a };\n    }\n    match b {\n        B::One => b.clone(),\n        _ => { helper(); a.len() }\n    }\n}\n",
    );
    let mut returns = shapes(&found.fns[0].returns);
    returns.sort();
    assert_eq!(
        returns,
        vec![("a", Form::Struct), ("a", Form::Computed), ("b", Form::Clone)]
    );
}

#[test]
fn a_return_in_a_closure_is_the_closures() {
    let found = read("fn f(a: A) -> u32 {\n    let g = |x: u32| { return a; };\n    0\n}\n");
    assert!(found.fns[0].returns.is_empty());
}

#[test]
fn a_macros_calls_read_their_arguments_from_tokens() {
    let found = read(
        "fn f(x: X, y: Y) {\n    assert_eq!(check(&x, y.f, x.clone(), x.len()), 1);\n    debug!(self.store.put(x));\n}\n",
    );
    let check = found.calls.iter().find(|call| call.name == "check").unwrap();
    assert_eq!(check.kind, CallKind::Macro);
    assert!(!check.method);
    assert_eq!(shapes(&check.args[0]), vec![("x", Form::Ref)]);
    assert_eq!(shapes(&check.args[1]), vec![("y", Form::Field)]);
    assert_eq!(shapes(&check.args[2]), vec![("x", Form::Clone)]);
    assert_eq!(shapes(&check.args[3]), vec![("x", Form::Computed)]);
    let put = found.calls.iter().find(|call| call.name == "put").unwrap();
    assert!(put.method);
    assert_eq!(shapes(&put.recv), vec![("self", Form::Field)]);
    assert_eq!(shapes(&put.args[0]), vec![("x", Form::Plain)]);
}

#[test]
fn fns_line_up_with_reefs_facts() {
    let text = "mod a {\n    pub fn one() {}\n}\nimpl S {\n    fn two(&self) {\n        fn inner() {}\n        let f = |x: u32| x;\n    }\n}\ntrait T {\n    fn three(&self);\n}\nextern \"C\" {\n    fn four();\n}\nmacro_rules! m { () => { fn hidden() {} } }\nconst C: u32 = { fn five() -> u32 { 1 } five() };\n";
    let facts = reef::outline::rust::facts_of(text).expect("reef reads it");
    let found = read(text);
    let source = Source::new("a.rs".to_string(), text.to_string(), facts, found);
    assert!(source.aligned);
    let names: Vec<&str> = source.values.fns.iter().map(|one| one.name.as_str()).collect();
    assert_eq!(names, vec!["one", "two", "inner", "three", "four", "five"]);
}
