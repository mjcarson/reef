//! A seeded, stratified sample of a repo's value steps to judge by hand, written blind
//!
//! **The units.** An *into* unit is a value and a slot of a call it is named in: a binding
//! (a param, `self` or a binder's name) any identifier in the slot names, in its scope, where
//! C192's edges resolve the call to some fn of the repo's. A step is judged given its call's
//! edge, whose own recall X10 and C192 measured.
//! A *let* unit is a value named in a binder's value whose name the slot names in turn. A
//! *returns* unit is a fn's param named, directly or through the fn's binders, in a return point.
//!
//! **The strata,** by syntax: `macro` (a call among a macro's tokens), `closure` (the call is in
//! a closure capturing the value, or the slot is a closure), `let`, `receiver`, then by how the
//! slot holds it: `plain`, `ref-clone`, `field`, `struct`, `computed` (`through` where the facts
//! follow it through a nested call that gives it back); and for returns,
//! `returns-kept` and `returns-computed` by whether the facts give the param back. A receiver, a
//! closure, a let and a macro each split again by whether the facts follow the value there,
//! the rest of each as `<stratum>-not`.
//!
//! `runs/<name>/sample.json` keeps each drawn unit with what the facts say of it and the strata's
//! sizes; `runs/<name>/sample.md` shows each for judging, never what the facts say.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt::Write as _;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::chains::{Chains, Slot};
use crate::repo::{Binding, Repo};
use crate::values::{CallKind, Form};

/// The strata, in the order they are drawn
pub const STRATA: &[&str] = &[
    "plain",
    "ref-clone",
    "field",
    "struct",
    "through",
    "computed",
    "receiver",
    "receiver-not",
    "closure",
    "closure-not",
    "let",
    "let-not",
    "macro",
    "macro-not",
    "returns-kept",
    "returns-computed",
];

/// How many units each stratum draws a repo
const DRAWS: usize = 6;

/// The seed of the draw
const SEED: u64 = 12;

/// The most fns named like a callee a unit lists
const CANDIDATES_MAX: usize = 30;

/// One drawn unit
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Unit {
    /// Its number in the sample
    pub n: usize,
    /// Its stratum
    pub stratum: String,
    /// The file it is in
    pub path: String,
    /// The 0-based line of the call's name, or of the fn's first line for a returns unit
    pub line: u32,
    /// The byte column of the call's name
    pub col: u32,
    /// The callee's name, or the fn's link for a returns unit
    pub call: String,
    /// The slot: `receiver` or `argument <k>`, 0-based; none for a returns unit
    pub slot: Option<String>,
    /// The value's name
    pub value: String,
    /// The 0-based line the value is bound on
    pub bound_line: u32,
    /// The binder the slot names it through, by its name and 0-based line, for a let unit
    pub via: Option<(String, u32)>,
    /// The fn it is in, by its link
    pub func: String,
    /// The param a returns unit asks about, by its index, `self` first
    pub param: Option<u32>,
    /// Whether the facts follow the value into the slot, or give the param back
    pub follows: bool,
    /// The facts' steps: each fn's link and the param's index, `self` first
    pub claims: Vec<(String, u32)>,
    /// How many fns the call resolved to
    pub resolved: usize,
}

/// What `sample` writes
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Sample {
    /// The repo's name
    pub name: String,
    /// The commit
    pub commit: String,
    /// Each stratum's size
    pub sizes: BTreeMap<String, usize>,
    /// The drawn units
    pub units: Vec<Unit>,
}

/// A small seeded generator, splitmix64, as X10's
pub struct Rng(pub u64);

impl Rng {
    /// The next number
    pub fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    /// Picks up to some of a list's indexes, in the order drawn
    ///
    /// # Arguments
    ///
    /// * `len` - The list's length
    /// * `count` - How many to pick
    pub fn pick(&mut self, len: usize, count: usize) -> Vec<usize> {
        // a partial Fisher-Yates shuffle of the indexes
        let mut indexes: Vec<usize> = (0..len).collect();
        let take = count.min(len);
        for at in 0..take {
            let other = at + (self.next() % (len - at) as u64) as usize;
            indexes.swap(at, other);
        }
        indexes.truncate(take);
        indexes
    }
}

/// A unit before it is drawn: where it is, and what decides its stratum
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum Found {
    /// A value at a call's slot, with the binder it is named through for a let unit
    Into {
        /// The value
        start: Binding,
        /// The call, by `(file, call)`
        call: (u32, u32),
        /// The slot
        slot: Slot,
        /// The binding the slot names, for a let unit
        via: Option<Binding>,
    },
    /// A fn's param named in its return points
    Returns {
        /// The fn, by `(file, fn)`
        func: (u32, u32),
        /// The param's index, `self` first
        param: u32,
    },
}

/// Every unit of a repo, by stratum
///
/// # Arguments
///
/// * `repo` - The repo
/// * `chains` - What the facts say of its values
pub fn universe(repo: &Repo, chains: &Chains) -> BTreeMap<&'static str, Vec<Found>> {
    let mut strata: BTreeMap<&'static str, BTreeSet<Found>> = BTreeMap::new();
    for (file, source) in repo.sources.iter().enumerate() {
        if !source.aligned {
            continue;
        }
        let file = file as u32;
        // each binder of the file by the byte its locals are bound at
        let binder_at: HashMap<u32, u32> = source
            .values
            .binders
            .iter()
            .enumerate()
            .map(|(at, binder)| (binder.at, at as u32))
            .collect();
        for (at, call) in source.values.calls.iter().enumerate() {
            // a call in a fn that C192's edges resolve to some fn of the repo
            let resolved = repo
                .sites
                .get(&(source.path.clone(), call.line, call.col))
                .is_some_and(|targets| {
                    targets.iter().any(|target| repo.fn_by_link.contains_key(target))
                });
            if call.func.is_none() || !resolved {
                continue;
            }
            let mut slots = Vec::new();
            if call.method {
                slots.push((Slot::Recv, &call.recv));
            }
            for (arg, reads) in call.args.iter().enumerate() {
                slots.push((Slot::Arg(arg as u32), reads));
            }
            for (slot, reads) in slots {
                // each binding the slot names, held as closely as anywhere in it
                let mut direct: BTreeMap<Binding, Form> = BTreeMap::new();
                for read in reads {
                    if let Some(binding) = repo.binding_at(file, &read.name, read.byte) {
                        let form = direct.entry(binding).or_insert(read.form);
                        *form = (*form).min(read.form);
                    }
                }
                let key = (file, at as u32);
                for (binding, form) in &direct {
                    let base = stratum_of(repo, call.kind, call.closure, slot, *binding, *form, false);
                    let stratum = split(base, chains.claim(*binding, at as u32, slot).0);
                    strata.entry(stratum).or_default().insert(Found::Into {
                        start: *binding,
                        call: key,
                        slot,
                        via: None,
                    });
                }
                // each value a named binder's value names, the slot not naming it itself
                for via in direct.keys() {
                    let Binding::Local(_, local) = via else {
                        continue;
                    };
                    let bound_at = source.facts.locals[*local as usize].at;
                    let Some(binder) = binder_at.get(&bound_at) else {
                        continue;
                    };
                    for read in &source.values.binders[*binder as usize].reads {
                        let Some(start) = repo.binding_at(file, &read.name, read.byte) else {
                            continue;
                        };
                        if start == *via || direct.contains_key(&start) {
                            continue;
                        }
                        let base = stratum_of(repo, call.kind, call.closure, slot, start, read.form, true);
                        let stratum = split(base, chains.claim(start, at as u32, slot).0);
                        strata.entry(stratum).or_default().insert(Found::Into {
                            start,
                            call: key,
                            slot,
                            via: Some(*via),
                        });
                    }
                }
            }
        }
        // each fn's params its return points name, directly or through its binders
        for (func, one) in source.values.fns.iter().enumerate() {
            if one.returns.is_empty() {
                continue;
            }
            let key = (file, func as u32);
            let Some(params) = chains.params.get(&key) else {
                continue;
            };
            let binders: Vec<(Vec<Binding>, Vec<Binding>)> = source
                .values
                .binders
                .iter()
                .enumerate()
                .filter(|(_, binder)| binder.func == Some(func as u32))
                .map(|(at, binder)| {
                    let reads = binder
                        .reads
                        .iter()
                        .filter_map(|read| repo.binding_at(file, &read.name, read.byte))
                        .collect();
                    let bound = chains.bound.get(&(file, at as u32)).cloned().unwrap_or_default();
                    (reads, bound)
                })
                .collect();
            let returned: Vec<Binding> = one
                .returns
                .iter()
                .filter_map(|read| repo.binding_at(file, &read.name, read.byte))
                .collect();
            for (index, bindings) in params.iter().enumerate() {
                if bindings.is_empty() {
                    continue;
                }
                // what names the param, through binders, as far as they go
                let mut named: BTreeSet<Binding> = bindings.iter().copied().collect();
                loop {
                    let before = named.len();
                    for (reads, bound) in &binders {
                        if reads.iter().any(|read| named.contains(read)) {
                            named.extend(bound.iter().copied());
                        }
                    }
                    if named.len() == before {
                        break;
                    }
                }
                if !returned.iter().any(|binding| named.contains(binding)) {
                    continue;
                }
                let kept = chains
                    .gives_back
                    .get(&key)
                    .is_some_and(|back| back.contains(&(index as u32)));
                let stratum = if kept {
                    "returns-kept"
                } else {
                    "returns-computed"
                };
                strata.entry(stratum).or_default().insert(Found::Returns {
                    func: key,
                    param: index as u32,
                });
            }
        }
    }
    strata
        .into_iter()
        .map(|(stratum, found)| (stratum, found.into_iter().collect()))
        .collect()
}

/// A value's stratum at a call's slot
///
/// # Arguments
///
/// * `repo` - The repo
/// * `kind` - The call's kind
/// * `closure` - The closure the call is in, by its first byte
/// * `slot` - The slot
/// * `start` - The value
/// * `form` - How the slot holds what it names
/// * `through` - Whether the slot names the value through a binder
fn stratum_of(
    repo: &Repo,
    kind: CallKind,
    closure: Option<u32>,
    slot: Slot,
    start: Binding,
    form: Form,
    through: bool,
) -> &'static str {
    // a capture: the call is in a closure the value was bound outside of
    let captured = closure.is_some_and(|closure| repo.scope_start(start) < closure);
    if kind == CallKind::Macro {
        return "macro";
    }
    if captured || (!through && form == Form::Closure) {
        return "closure";
    }
    if through {
        return "let";
    }
    if slot == Slot::Recv {
        return "receiver";
    }
    match form {
        Form::Plain => "plain",
        Form::Ref | Form::Clone => "ref-clone",
        Form::Field => "field",
        Form::Struct => "struct",
        Form::Closure => "closure",
        Form::Computed => "computed",
    }
}

/// A stratum split by whether the facts follow the value into the slot, where its syntax alone
/// doesn't say: a receiver, a closure, a binder, a macro's tokens, and a computed slot, which
/// is followed only through a call giving the value back
///
/// # Arguments
///
/// * `base` - The stratum by syntax
/// * `follows` - Whether the facts follow the value into the slot
fn split(base: &'static str, follows: bool) -> &'static str {
    match (base, follows) {
        ("receiver", false) => "receiver-not",
        ("closure", false) => "closure-not",
        ("let", false) => "let-not",
        ("macro", false) => "macro-not",
        ("computed", true) => "through",
        _ => base,
    }
}

/// Draws a repo's sample and writes `sample.json` and `sample.md` under `out/<name>/`
///
/// # Arguments
///
/// * `repo` - The repo
/// * `first` - The first unit's number
/// * `out` - The runs' directory
pub fn draw(repo: &Repo, first: usize, out: &Path) -> anyhow::Result<Sample> {
    let chains = Chains::build(repo);
    let strata = universe(repo, &chains);
    let mut rng = Rng(SEED);
    let mut sample = Sample {
        name: repo.name.clone(),
        commit: repo.commit.clone(),
        sizes: BTreeMap::new(),
        units: Vec::new(),
    };
    // each stratum's draws, in the strata's order
    for stratum in STRATA {
        let found = strata.get(stratum).cloned().unwrap_or_default();
        sample.sizes.insert(stratum.to_string(), found.len());
        for index in rng.pick(found.len(), DRAWS) {
            let n = first + sample.units.len();
            sample.units.push(unit(repo, &chains, &found[index], stratum, n));
        }
    }
    let dir = out.join(&repo.name);
    crate::write(&dir.join("sample.json"), serde_json::to_vec_pretty(&sample)?)?;
    crate::write(&dir.join("sample.md"), render(repo, &sample))?;
    Ok(sample)
}

/// A drawn unit, with what the facts say of it
///
/// # Arguments
///
/// * `repo` - The repo
/// * `chains` - What the facts say of its values
/// * `found` - The unit
/// * `stratum` - Its stratum
/// * `n` - Its number
pub fn unit(repo: &Repo, chains: &Chains, found: &Found, stratum: &str, n: usize) -> Unit {
    match found {
        Found::Into {
            start,
            call,
            slot,
            via,
        } => {
            let source = &repo.sources[call.0 as usize];
            let one = &source.values.calls[call.1 as usize];
            let (follows, steps) = chains.claim(*start, call.1, *slot);
            let resolved = repo
                .sites
                .get(&(source.path.clone(), one.line, one.col))
                .map_or(0, Vec::len);
            let func = one
                .func
                .and_then(|func| repo.link_of.get(&(call.0, func)).cloned())
                .unwrap_or_default();
            Unit {
                n,
                stratum: stratum.to_string(),
                path: source.path.clone(),
                line: one.line,
                col: one.col,
                call: one.name.clone(),
                slot: Some(match slot {
                    Slot::Recv => "receiver".to_string(),
                    Slot::Arg(arg) => format!("argument {arg}"),
                }),
                value: repo.name_of(*start),
                bound_line: repo.bound_line(*start),
                via: via.map(|via| (repo.name_of(via), repo.bound_line(via))),
                func,
                param: None,
                follows,
                claims: steps
                    .into_iter()
                    .filter_map(|(target, index)| {
                        Some((repo.link_of.get(&target)?.clone(), index))
                    })
                    .collect(),
                resolved,
            }
        }
        Found::Returns { func, param } => {
            let source = &repo.sources[func.0 as usize];
            let one = &source.values.fns[func.1 as usize];
            let link = repo.link_of.get(func).cloned().unwrap_or_default();
            let follows = chains
                .gives_back
                .get(func)
                .is_some_and(|back| back.contains(param));
            Unit {
                n,
                stratum: stratum.to_string(),
                path: source.path.clone(),
                line: one.line,
                col: 0,
                call: link.clone(),
                slot: None,
                value: param_label(&one.params[*param as usize]),
                bound_line: one.line,
                via: None,
                func: link,
                param: Some(*param),
                follows,
                claims: Vec::new(),
                resolved: 0,
            }
        }
    }
}

/// A param as the sample shows it: `self`, its names, or `_`
///
/// # Arguments
///
/// * `param` - The param
fn param_label(param: &crate::values::Param) -> String {
    if param.is_self {
        return "self".to_string();
    }
    match param.names.len() {
        0 => "_".to_string(),
        _ => param.names.join(", "),
    }
}

/// A file's lines, numbered from 1, the marked ones flagged
///
/// # Arguments
///
/// * `text` - The file's text
/// * `from` - The first line, 0-based
/// * `to` - The last line, 0-based
/// * `marked` - The lines to flag
fn lines(text: &str, from: u32, to: u32, marked: &[u32]) -> String {
    let mut out = String::new();
    for (at, line) in text.lines().enumerate().skip(from as usize) {
        if at as u32 > to {
            break;
        }
        let flag = if marked.contains(&(at as u32)) { '>' } else { ' ' };
        let _ = writeln!(out, "{flag}{:>5} | {line}", at + 1);
    }
    out
}

/// Every fn of the repo named like a callee, each with its params and its head, those a path
/// call's type names first
///
/// # Arguments
///
/// * `repo` - The repo
/// * `by_name` - Every lined-up fn with a link, by its own name
/// * `name` - The callee's name
/// * `path` - The callee's path as written
fn candidates(
    repo: &Repo,
    by_name: &HashMap<&str, Vec<(u32, u32)>>,
    name: &str,
    path: &[String],
) -> String {
    let mut found: Vec<(bool, String, String)> = Vec::new();
    // a path call's type, such as `Store` of `Store::new`
    let owner = (path.len() >= 2).then(|| format!("{}::{name}", path[path.len() - 2]));
    for key in by_name.get(name).into_iter().flatten() {
        let Some(link) = repo.link_of.get(key) else {
            continue;
        };
        let source = &repo.sources[key.0 as usize];
        let one = &source.values.fns[key.1 as usize];
        let params: Vec<String> = one
            .params
            .iter()
            .enumerate()
            .map(|(at, param)| format!("{at} `{}`", param_label(param)))
            .collect();
        let mut head: String = (one.line..=one.head_end)
            .map(|line| source.line(line).trim())
            .collect::<Vec<_>>()
            .join(" ");
        if head.len() > 160 {
            let mut cut = 160;
            while !head.is_char_boundary(cut) {
                cut -= 1;
            }
            head.truncate(cut);
            head.push('…');
        }
        let named = owner.as_ref().is_some_and(|owner| link.ends_with(owner.as_str()));
        found.push((!named, link.clone(), format!("- `{link}` — {} — `{head}`", params.join(", "))));
    }
    found.sort();
    let total = found.len();
    let mut out: Vec<String> = found
        .into_iter()
        .take(CANDIDATES_MAX)
        .map(|(_, _, line)| line)
        .collect();
    if total > CANDIDATES_MAX {
        out.push(format!("- …and {} more named `{name}`", total - CANDIDATES_MAX));
    }
    out.join("\n")
}

/// The sample as judged: each unit's code and its callee's candidates, never what the facts say
///
/// # Arguments
///
/// * `repo` - The repo
/// * `sample` - The sample
fn render(repo: &Repo, sample: &Sample) -> String {
    // every lined-up fn with a link, by its own name
    let mut by_name: HashMap<&str, Vec<(u32, u32)>> = HashMap::new();
    for key in repo.link_of.keys() {
        let one = &repo.sources[key.0 as usize].values.fns[key.1 as usize];
        by_name.entry(one.name.as_str()).or_default().push(*key);
    }
    let by_path: HashMap<&str, usize> = repo
        .sources
        .iter()
        .enumerate()
        .map(|(at, source)| (source.path.as_str(), at))
        .collect();
    let mut out = String::new();
    let _ = writeln!(
        out,
        "# {}'s sample at `{}`\n\nEach unit asks where a value goes. An into unit's truth is the repo fn and \
         the param the value becomes there (`<link>@<index>`, `self` being 0 where a fn takes it), \
         `external`, or `none` where the slot holds something computed from it. A returns unit's is \
         `yes` if what the fn returns holds the param's value, else `no`. A param or a return holds \
         the value if it is the value, a borrow of it or of a part, a clone or conversion of it, or a \
         struct, tuple, collection or closure holding it.\n",
        sample.name, sample.commit
    );
    for one in &sample.units {
        let Some(file) = by_path.get(one.path.as_str()) else {
            continue;
        };
        let source = &repo.sources[*file];
        let _ = writeln!(out, "## {} · {}\n", one.n, one.stratum);
        match &one.slot {
            Some(slot) => {
                let call = &source.values.calls[source.call_at[&(one.line, one.col)] as usize];
                let _ = writeln!(
                    out,
                    "`{}` line {}, in `{}`. The value `{}`, bound on line {}: `{}`",
                    one.path,
                    one.line + 1,
                    one.func,
                    one.value,
                    one.bound_line + 1,
                    source.line(one.bound_line).trim()
                );
                if let Some((via, line)) = &one.via {
                    let _ = writeln!(
                        out,
                        "Through `{via}`, bound on line {}: `{}`",
                        line + 1,
                        source.line(*line).trim()
                    );
                }
                let _ = writeln!(
                    out,
                    "Passed to `{}` ({}) as its {slot}, of {} arguments\n",
                    call.path.join("::"),
                    match call.kind {
                        CallKind::Path => "a path call",
                        CallKind::Method => "a method call",
                        CallKind::Macro => "a call among a macro's tokens",
                    },
                    call.args.len()
                );
                let from = call.lines.0.saturating_sub(4);
                let to = call.lines.1 + 3;
                let _ = writeln!(out, "```text\n{}```\n", lines(&source.text, from, to, &[one.line]));
                let _ = writeln!(
                    out,
                    "Fns named `{}`:\n{}\n",
                    call.name,
                    candidates(repo, &by_name, &call.name, &call.path)
                );
            }
            None => {
                let func = source
                    .values
                    .fns
                    .iter()
                    .find(|func| func.line == one.line)
                    .expect("the unit's fn");
                let _ = writeln!(
                    out,
                    "`{}`, param {} `{}`: does what it returns hold this param's value?\n",
                    one.func,
                    one.param.unwrap_or_default(),
                    one.value
                );
                // the whole fn if it is short, else its head and each return point
                let body = if func.end_line - func.line <= 40 {
                    lines(&source.text, func.line, func.end_line, &func.return_lines)
                } else {
                    let mut text = lines(&source.text, func.line, func.head_end + 2, &[]);
                    for line in &func.return_lines {
                        text.push_str("   …\n");
                        text.push_str(&lines(
                            &source.text,
                            line.saturating_sub(4),
                            line + 2,
                            &func.return_lines,
                        ));
                    }
                    text
                };
                let _ = writeln!(out, "```text\n{body}```\n");
            }
        }
    }
    out
}
