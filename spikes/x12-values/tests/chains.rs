//! A value's chain through calls on a small repo held in memory: steps into params, through a
//! binder, through a call that gives its param back, and back out to the caller's `let`

use std::collections::{HashMap, HashSet};

use x12_values::chains::{Chains, Slot};
use x12_values::repo::{Binding, Repo, Source};
use x12_values::values;

/// The one file's source
const TEXT: &str = "fn start(x: X, s: &S) {
    let y = wrap(&x);
    take(y);
    keep(x.clone());
    count(x.len());
    s.go(&x);
    let back = echo(x);
    take(back);
}
fn wrap(v: &X) -> W { W { v } }
fn take(w: W) {}
fn keep(k: X) {}
fn count(n: usize) {}
fn echo(e: X) -> X { e }
impl S {
    fn go(&self, g: &X) {}
}
";

/// A repo of one file whose every call resolves to the fn of its name
fn repo() -> Repo {
    let facts = reef::outline::rust::facts_of(TEXT).expect("reef reads it");
    let found = values::read(TEXT).expect("it parses");
    let source = Source::new("a.rs".to_string(), TEXT.to_string(), facts, found);
    assert!(source.aligned);
    // each fn's link, by its name
    let mut fn_by_link = HashMap::new();
    let mut link_of = HashMap::new();
    let mut by_name = HashMap::new();
    for (at, fact) in source.fn_facts.iter().enumerate() {
        let code = source.facts.items[*fact as usize].code.expect("a file's item");
        let name = source.facts.names[code as usize].clone();
        fn_by_link.insert(("a.rs".to_string(), name.clone()), (0, at as u32));
        link_of.insert((0, at as u32), format!("a.rs::{name}"));
        by_name.insert(source.values.fns[at].name.clone(), name);
    }
    // each call's site, to the fn named like it
    let sites = source
        .values
        .calls
        .iter()
        .map(|call| {
            let targets = by_name
                .get(&call.name)
                .map(|name| vec![("a.rs".to_string(), name.clone())])
                .unwrap_or_default();
            (("a.rs".to_string(), call.line, call.col), targets)
        })
        .collect();
    let fn_names = source.values.fns.iter().map(|one| one.name.clone()).collect();
    Repo {
        name: "a".to_string(),
        commit: "c".to_string(),
        sources: vec![source],
        unread: 0,
        sites,
        fn_by_link,
        link_of,
        fn_names,
    }
}

/// The fns a set of `(file, fn)` names, by name
///
/// # Arguments
///
/// * `repo` - The repo
/// * `reached` - The fns
fn names(repo: &Repo, reached: &HashSet<(u32, u32)>) -> Vec<String> {
    let mut names: Vec<String> = reached
        .iter()
        .map(|(file, func)| repo.sources[*file as usize].values.fns[*func as usize].name.clone())
        .collect();
    names.sort();
    names
}

#[test]
fn a_chain_steps_into_params_through_binders_and_back_out() {
    let repo = repo();
    let chains = Chains::build(&repo);
    let x = repo.binding_at(0, "x", TEXT.find("&x").unwrap() as u32).expect("x");
    // `wrap` gives its param back inside a struct, `echo` gives it back whole
    let wrap = repo.fn_by_link[&("a.rs".to_string(), "wrap".to_string())];
    let echo = repo.fn_by_link[&("a.rs".to_string(), "echo".to_string())];
    assert!(chains.gives_back[&wrap].contains(&0));
    assert!(chains.gives_back[&echo].contains(&0));
    // `x` reaches every fn it is passed to as the value, never `count`, which takes its length
    let reached = chains.chain(x, 8, false);
    assert_eq!(names(&repo, &reached), vec!["echo", "go", "keep", "take", "wrap"]);
}

#[test]
fn a_claim_maps_a_slot_to_its_param() {
    let repo = repo();
    let chains = Chains::build(&repo);
    let x = repo.binding_at(0, "x", TEXT.find("&x").unwrap() as u32).expect("x");
    let source = &repo.sources[0];
    let call = |name: &str| {
        source
            .values
            .calls
            .iter()
            .position(|call| call.name == name)
            .unwrap() as u32
    };
    let go = repo.fn_by_link[&("a.rs".to_string(), "S::go".to_string())];
    // a method's argument follows its `self`
    assert_eq!(chains.claim(x, call("go"), Slot::Arg(0)), (true, vec![(go, 1)]));
    // through `y`, which `wrap` gives `x` back into
    let take = repo.fn_by_link[&("a.rs".to_string(), "take".to_string())];
    assert_eq!(chains.claim(x, call("take"), Slot::Arg(0)), (true, vec![(take, 0)]));
    // a length computed from it is no step
    assert_eq!(chains.claim(x, call("count"), Slot::Arg(0)), (false, Vec::new()));
    // a receiver is its callee's `self`
    let s = repo.binding_at(0, "s", TEXT.find("s.go").unwrap() as u32).expect("s");
    assert!(matches!(s, Binding::Local(..)));
    assert_eq!(chains.claim(s, call("go"), Slot::Recv), (true, vec![(go, 0)]));
}
