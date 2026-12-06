//! A value followed through its calls (C210): from a fn's param or `let`, into each fn it is
//! passed to, as the param it becomes, and back out where a fn gives it back
//!
//! X12 chose the facts and the steps ([What X12 found](../design/code-view.md#what-x12-found)).
//! Each blob keeps what its fns do with their values ([`CodeValues`]), and the service builds
//! the rest from them and the commit's call edges, once a commit is first asked for it:
//!
//! - **Uses.** Each read is a use of its local, in a call's receiver or argument, a binder's
//!   value or a fn's return point.
//! - **What each fn gives back:** a param a return point reads as the value, itself or through
//!   the binders deriving from it, or through a call giving back what it is passed, worked out
//!   to a fixpoint.
//! - **Steps.** A value read in a call's slot in a form still the value ([`FOLLOWED`]), or
//!   through a nested call that gives it back, steps into each fn the call resolves to, as the
//!   param at that slot: a method's receiver is its `self`, its arguments after it. A call
//!   resolved to one fn is a call step; a receiver's steps and a maybe call's are maybe steps,
//!   followed only when asked, as X12's rule drew them, but for a receiver among a macro's
//!   tokens, which X12 followed with the macro's calls. A trait's own fn steps on to each
//!   impl's, as a fn's calls do (C208).
//! - **Back out.** A fn giving back the param a value came in as hands it back to the caller's
//!   `let` bound to that call, which the walk goes on from. Any other binder isn't followed,
//!   since X12 found binders' steps wrong too often.
//!
//! A value's graph is drawn as a fn's calls are ([`calls`](super::calls)): each fn it reaches
//! once in its crate and module, the start first, the first up to a cap and the rest folded,
//! each arrow named by the param the value becomes, and each fn's lines that read it lit.

use reef_api::code::{CallsDrawn, CodeArrow, CodeBinding, CodeCalls, CodeOpen, EdgeKind};
use reef_api::values::{CodeValues, Form, ReadAt, Via};
use reef_model::code::ItemKind;
use std::collections::hash_map::Entry;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet, VecDeque};

use super::calls::{Grouped, Walked};
use super::{Badges, Drawn, Index};

/// The forms a value is still itself in, which a call step follows it in: plain, borrowed,
/// copied or converted, and a part of it, as X12's rule chose, and captured by a closure or
/// moved into a struct built, which met 90% on its sample once its faults were fixed (C210)
pub const FOLLOWED: &[Form] = &[
    Form::Plain,
    Form::Ref,
    Form::Clone,
    Form::Field,
    Form::Struct,
    Form::Closure,
];

/// What a label names a fn's `let` given back into, before its name
pub const GIVEN_BACK: &str = "↩ ";

/// One local of a commit's values: its file, by its index among the index's files with
/// values, and its index among the file's locals
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Binding {
    /// Its file, by its index among the index's files with values
    pub file: u32,
    /// Its index among the file's locals
    pub local: u32,
}

/// One file's values, as its blob keeps them
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileValues {
    /// Its path from the repo's root
    pub path: String,
    /// Its values
    pub values: CodeValues,
}

/// One read of a binding: where it is, how it is held, and the call it is read through
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Use {
    /// Where it is read
    at: ReadAt,
    /// How the expression holds it
    form: Form,
    /// The call it is passed through, if any
    via: Option<Via>,
    /// The 1-based line it is read on
    line: u32,
}

/// One slot of a call a value can be passed in
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Slot {
    /// Its receiver
    Recv,
    /// Its argument at a position
    Arg(u32),
}

/// One step a value takes: from a call's slot into a fn, as one of its params
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Step {
    /// The call, by its index among its file's calls
    pub call: u32,
    /// The slot it is passed in
    pub slot: Slot,
    /// The fn it steps into, by its index
    pub to: usize,
    /// The param it becomes, by its position, `self` first
    pub param: u32,
    /// Whether it is a maybe step: a receiver's outside a macro's tokens, or a call one of
    /// several fns may answer
    pub maybe: bool,
    /// The 1-based line of the call
    pub line: u32,
}

/// What a commit's values do: each binding's uses, what each fn gives back, and where each
/// fn's values are, built from the index's values once it is first asked (C210)
#[derive(Debug, Default)]
pub struct Chains {
    /// Each binding's uses
    uses: HashMap<Binding, Vec<Use>>,
    /// Each fn's values, by its item's index: its file and its index among the file's fns
    fn_values: HashMap<usize, (u32, u32)>,
    /// The item each file's fns are drawn as, by the file and the fn's index
    homes: Vec<Vec<Option<usize>>>,
    /// The bindings each call's result is bound to, by its file and its index
    results: HashMap<(u32, u32), Vec<Binding>>,
    /// The params each fn gives back, by its file and its index among the file's fns
    gives_back: HashMap<(u32, u32), BTreeSet<u32>>,
}

/// Whether a value held some way is still itself for a give-back: any hold but a computed one,
/// as X12 measured them
///
/// # Arguments
///
/// * `form` - How it is held
fn kept(form: Form) -> bool {
    form != Form::Computed
}

impl Chains {
    /// What a commit's values do, from its index
    ///
    /// # Arguments
    ///
    /// * `index` - The commit's code, indexed, with its values and call sites
    pub fn build(index: &Index) -> Chains {
        let mut chains = Chains::default();
        for (file, held) in index.values.iter().enumerate() {
            let file = file as u32;
            let values = &held.values;
            let items = index.files.get(&held.path);
            let item_at = |at: u32| items.and_then(|items| items.get(at as usize)).copied();
            // where each fn is: its own item, which calls end at, and the item it is drawn as
            let mut homes = Vec::with_capacity(values.fns.len());
            for (at, one) in values.fns.iter().enumerate() {
                if let Some(item) = one.item.and_then(item_at)
                    && index.items[item].item.kind == ItemKind::Fn
                {
                    chains.fn_values.insert(item, (file, at as u32));
                }
                homes.push(item_at(one.home));
            }
            chains.homes.push(homes);
            // each read, as a use of its local
            for (at, read) in values.reads() {
                let binding = Binding {
                    file,
                    local: read.local,
                };
                chains.uses.entry(binding).or_default().push(Use {
                    at,
                    form: read.form,
                    via: read.via,
                    line: read.line,
                });
            }
            // and the locals each call's result is bound to
            for binder in &values.binders {
                if let Some(call) = binder.result_of {
                    let bound = binder.locals.iter().map(|&local| Binding { file, local });
                    chains
                        .results
                        .entry((file, call))
                        .or_default()
                        .extend(bound);
                }
            }
        }
        chains.give_back(index);
        chains
    }

    /// Works out the params each fn gives back: a param a return point reads as the value,
    /// itself or through the binders deriving from it, or through a call giving back what it
    /// is passed, until no fn gives back more
    ///
    /// # Arguments
    ///
    /// * `index` - The commit's code, indexed
    fn give_back(&mut self, index: &Index) {
        let fns: Vec<(u32, u32)> = index
            .values
            .iter()
            .enumerate()
            .flat_map(|(file, held)| {
                (0..held.values.fns.len()).map(move |at| (file as u32, at as u32))
            })
            .collect();
        loop {
            let mut grew = false;
            for &(file, func) in &fns {
                let params = &index.values[file as usize].values.fns[func as usize].params;
                for (param, locals) in params.iter().enumerate() {
                    let param = param as u32;
                    if self
                        .gives_back
                        .get(&(file, func))
                        .is_some_and(|back| back.contains(&param))
                    {
                        continue;
                    }
                    // the param's locals and what derives from them, read at a return point
                    let starts: Vec<Binding> = locals
                        .iter()
                        .map(|&local| Binding { file, local })
                        .collect();
                    let returned = self.derived(index, &starts).iter().any(|binding| {
                        self.uses.get(binding).is_some_and(|uses| {
                            uses.iter().any(|one| {
                                one.at == ReadAt::Return(func)
                                    && self.passes(index, file, one.form, one.via, &kept)
                            })
                        })
                    });
                    if returned {
                        self.gives_back
                            .entry((file, func))
                            .or_default()
                            .insert(param);
                        grew = true;
                    }
                }
            }
            if !grew {
                break;
            }
        }
    }

    /// Whether a read is still the value by a rule of which forms are: held in such a form, or
    /// passed through a call, in a slot holding it so, whose callee gives that param back, its
    /// result held so too
    ///
    /// # Arguments
    ///
    /// * `index` - The commit's code, indexed
    /// * `file` - The read's file
    /// * `form` - How it is held
    /// * `via` - The call it is read through
    /// * `still` - Which forms are still the value
    fn passes(
        &self,
        index: &Index,
        file: u32,
        form: Form,
        via: Option<Via>,
        still: &dyn Fn(Form) -> bool,
    ) -> bool {
        if still(form) {
            return true;
        }
        let Some(via) = via else {
            return false;
        };
        if !still(via.inner) || !still(via.outer) {
            return false;
        }
        // whether any fn the call resolves to gives the slot's param back
        let slot = match via.slot {
            Some(arg) => Slot::Arg(arg),
            None => Slot::Recv,
        };
        self.steps_at(index, file, via.call, slot)
            .into_iter()
            .any(|step| {
                self.fn_values
                    .get(&step.to)
                    .and_then(|at| self.gives_back.get(at))
                    .is_some_and(|back| back.contains(&step.param))
            })
    }

    /// Every binding derived from some, them included, through the binders in their fn reading
    /// them as the value, for what a fn gives back
    ///
    /// # Arguments
    ///
    /// * `index` - The commit's code, indexed
    /// * `starts` - The bindings
    fn derived(&self, index: &Index, starts: &[Binding]) -> HashSet<Binding> {
        let mut seen: HashSet<Binding> = starts.iter().copied().collect();
        let mut queue: VecDeque<Binding> = starts.iter().copied().collect();
        while let Some(binding) = queue.pop_front() {
            for one in self.uses.get(&binding).into_iter().flatten() {
                let ReadAt::Binder(binder) = one.at else {
                    continue;
                };
                if !self.passes(index, binding.file, one.form, one.via, &kept) {
                    continue;
                }
                let values = &index.values[binding.file as usize].values;
                for &local in &values.binders[binder as usize].locals {
                    let next = Binding {
                        file: binding.file,
                        local,
                    };
                    if seen.insert(next) {
                        queue.push_back(next);
                    }
                }
            }
        }
        seen
    }

    /// The steps a value passed in a call's slot takes: into each fn the call resolves to, as
    /// its param at that slot, a maybe step for a receiver outside a macro's tokens or a call
    /// several fns may answer
    ///
    /// # Arguments
    ///
    /// * `index` - The commit's code, indexed
    /// * `file` - The call's file
    /// * `call` - The call, by its index among its file's calls
    /// * `slot` - The slot
    pub fn steps_at(&self, index: &Index, file: u32, call: u32, slot: Slot) -> Vec<Step> {
        let one = &index.values[file as usize].values.calls[call as usize];
        let Some(targets) = index.sites.get(&(file, one.line, one.col)) else {
            return Vec::new();
        };
        let several = targets.len() > 1;
        let mut steps = Vec::new();
        for &(to, kind) in targets {
            let Some(params) = index.items[to]
                .item
                .signature
                .as_ref()
                .map(|sig| &sig.params)
            else {
                continue;
            };
            let takes_self = params
                .first()
                .is_some_and(|param| param.pattern.ends_with("self"));
            // a receiver is `self`; a method's arguments follow it, a path call's start at it
            let param = match (slot, one.method) {
                (Slot::Recv, _) if takes_self => 0,
                (Slot::Recv, _) => continue,
                (Slot::Arg(arg), true) if takes_self => arg + 1,
                (Slot::Arg(arg), _) => arg,
            };
            if (param as usize) < params.len() {
                steps.push(Step {
                    call,
                    slot,
                    to,
                    param,
                    maybe: (slot == Slot::Recv && !one.tokens)
                        || several
                        || kind == EdgeKind::Maybe,
                    line: one.line,
                });
            }
        }
        steps
    }

    /// The steps a binding's value takes from the calls it is passed to in its fn, as a call
    /// step follows a value: read in a form still the value, or through a nested call giving it
    /// back
    ///
    /// # Arguments
    ///
    /// * `index` - The commit's code, indexed
    /// * `binding` - The binding
    pub fn steps_from(&self, index: &Index, binding: Binding) -> Vec<Step> {
        self.steps_held(index, binding, FOLLOWED)
    }

    /// The steps a binding's value takes from the calls it is passed to in its fn, were a call
    /// step to follow it held in some forms: what a sample scores a form by before it is
    /// followed
    ///
    /// # Arguments
    ///
    /// * `index` - The commit's code, indexed
    /// * `binding` - The binding
    /// * `forms` - The forms a call step follows a value held in
    pub fn steps_held(&self, index: &Index, binding: Binding, forms: &[Form]) -> Vec<Step> {
        let still = |form: Form| forms.contains(&form);
        let mut steps = Vec::new();
        for one in self.uses.get(&binding).into_iter().flatten() {
            let (call, slot) = match one.at {
                ReadAt::Recv(call) => (call, Slot::Recv),
                ReadAt::Arg(call, arg) => (call, Slot::Arg(arg)),
                ReadAt::Binder(_) | ReadAt::Return(_) => continue,
            };
            if self.passes(index, binding.file, one.form, one.via, &still) {
                steps.extend(self.steps_at(index, binding.file, call, slot));
            }
        }
        steps.sort();
        steps.dedup();
        steps
    }

    /// Whether a fn gives back its param at a position
    ///
    /// # Arguments
    ///
    /// * `item` - The fn, by its item's index
    /// * `param` - The param's position, `self` first
    pub fn gives_back(&self, item: usize, param: u32) -> bool {
        self.fn_values
            .get(&item)
            .and_then(|at| self.gives_back.get(at))
            .is_some_and(|back| back.contains(&param))
    }

    /// The item a binding's fn is drawn as, if its fn is one of the index's items
    ///
    /// # Arguments
    ///
    /// * `index` - The commit's code, indexed
    /// * `binding` - The binding
    pub fn home_of(&self, index: &Index, binding: Binding) -> Option<usize> {
        let local = index.values[binding.file as usize]
            .values
            .locals
            .get(binding.local as usize)?;
        self.homes[binding.file as usize]
            .get(local.func as usize)
            .copied()
            .flatten()
    }

    /// The fn's own values, by its item's index: its file and its index among the file's fns
    ///
    /// # Arguments
    ///
    /// * `item` - The fn, by its item's index
    pub fn values_of(&self, item: usize) -> Option<(u32, u32)> {
        self.fn_values.get(&item).copied()
    }

    /// The 1-based lines that read a binding
    ///
    /// # Arguments
    ///
    /// * `binding` - The binding
    fn read_lines(&self, binding: Binding) -> impl Iterator<Item = u32> + '_ {
        self.uses
            .get(&binding)
            .into_iter()
            .flatten()
            .map(|one| one.line)
    }
}

/// A fn's binding a value's graph can start at, as its panel offers it
struct Offered {
    /// Its name, `#2` and on for the second and later of a name the fn binds
    name: String,
    /// The binding
    binding: Binding,
    /// The 1-based line it is bound on
    line: u32,
    /// Its param's position, `self` first, or none for a `let`
    param: Option<u32>,
}

/// A binding a value's walk is to go on from: the binding, how many calls deep it is, and the
/// call it came into its fn by, with its file, its index and the fn it was made in
type Queued = (Binding, u32, Option<(u32, u32, usize)>);

/// An arrow of a value's graph between two boxes as its hops are gathered: whether any is a call
/// step, how many hops it stands for, the lines of the calls it leaves, and its labels
type Pair = (bool, u32, Vec<u32>, Vec<String>);

/// One arrow a value's walk draws, between fns, before boxes are told
#[derive(Debug, Clone, PartialEq, Eq)]
struct Hop {
    /// The fn it leaves
    from: usize,
    /// The fn it enters
    to: usize,
    /// What the value becomes there
    label: String,
    /// Whether it is a maybe step
    maybe: bool,
    /// The 1-based line of the call it leaves from, none for a give-back
    line: Option<u32>,
}

/// What a value's walk found: the fns it reached, in order, each with the fewest steps it is
/// from the start, its arrows, each fn's lines that read the value, and each fn's steps past
/// the depth
#[derive(Debug, Default)]
struct Followed {
    /// The fns reached, in the order the walk found them, each with its fewest steps
    reached: Vec<(usize, u32)>,
    /// The arrows between fns
    hops: Vec<Hop>,
    /// Each fn's lines that read the value
    lit: HashMap<usize, BTreeSet<u32>>,
    /// Each fn's steps past the depth, the fns they would enter
    past: HashMap<usize, BTreeSet<usize>>,
}

impl Index {
    /// The chains of the commit's values, built the first time they are asked for (C210)
    pub fn chains(&self) -> &Chains {
        self.chains.get_or_init(|| Chains::build(self))
    }

    /// A file's values, by its index among the files with values (C210)
    ///
    /// # Arguments
    ///
    /// * `file` - The file, by its index among those with values
    pub fn file_values(&self, file: u32) -> &FileValues {
        &self.values[file as usize]
    }

    /// The bindings a fn offers to follow: its params' locals in order, then the locals its
    /// binders bind, each named as a value's graph asks for it
    ///
    /// # Arguments
    ///
    /// * `item` - The fn, by its index
    fn offered(&self, item: usize) -> Vec<Offered> {
        let chains = self.chains();
        let Some((file, func)) = chains.values_of(item) else {
            return Vec::new();
        };
        let values = &self.values[file as usize].values;
        // its params' locals, each with its position, then its binders' of its own fn
        let mut found: Vec<(u32, Option<u32>)> = Vec::new();
        for (param, locals) in values.fns[func as usize].params.iter().enumerate() {
            found.extend(locals.iter().map(|&local| (local, Some(param as u32))));
        }
        for binder in &values.binders {
            for &local in &binder.locals {
                if values.locals[local as usize].func == func {
                    found.push((local, None));
                }
            }
        }
        // each named by its name, the second and later of one numbered
        let mut seen: HashMap<&str, u32> = HashMap::new();
        found
            .into_iter()
            .map(|(local, param)| {
                let bound = &values.locals[local as usize];
                let count = seen.entry(bound.name.as_str()).or_default();
                *count += 1;
                let name = match *count {
                    1 => bound.name.clone(),
                    n => format!("{}#{n}", bound.name),
                };
                Offered {
                    name,
                    binding: Binding { file, local },
                    line: bound.line,
                    param,
                }
            })
            .collect()
    }

    /// A fn's params and `let`s its panel offers to follow through its calls, none where its
    /// blob keeps no values (C210)
    ///
    /// # Arguments
    ///
    /// * `item` - The fn, by its index
    pub fn bindings(&self, item: usize) -> Vec<CodeBinding> {
        self.offered(item)
            .into_iter()
            .map(|offered| CodeBinding {
                name: offered.name,
                line: offered.line,
                param: offered.param,
            })
            .collect()
    }

    /// The binding of a fn a value's graph names, by its name, `#2` and on for a name bound
    /// again
    ///
    /// # Arguments
    ///
    /// * `item` - The fn, by its index
    /// * `name` - The binding's name
    pub fn binding_named(&self, item: usize, name: &str) -> Option<Binding> {
        self.offered(item)
            .into_iter()
            .find(|offered| offered.name == name)
            .map(|offered| offered.binding)
    }

    /// What a param of a fn is named on an arrow the value takes into it: its pattern, `mut`
    /// left off, and `self` for any `self`
    ///
    /// # Arguments
    ///
    /// * `item` - The fn, by its index
    /// * `param` - The param's position, `self` first
    fn param_label(&self, item: usize, param: u32) -> String {
        let pattern = self.items[item]
            .item
            .signature
            .as_ref()
            .and_then(|sig| sig.params.get(param as usize))
            .map(|param| param.pattern.as_str())
            .unwrap_or_default();
        match pattern {
            pattern if pattern.ends_with("self") => "self".to_string(),
            pattern => pattern.strip_prefix("mut ").unwrap_or(pattern).to_string(),
        }
    }

    /// The fns implementing a trait's own fn, which a step into it steps on to
    ///
    /// # Arguments
    ///
    /// * `item` - The trait's fn, by its index
    fn implementing(&self, item: usize) -> impl Iterator<Item = usize> + '_ {
        self.into[item]
            .iter()
            .filter(|&&(from, kind)| {
                kind == EdgeKind::Implements && self.items[from].item.kind == ItemKind::Fn
            })
            .map(|&(from, _)| from)
    }

    /// Follows a value from a binding, breadth-first, a call a step: into each fn it is passed
    /// to and on from its param, and back out to a caller's `let` where a fn gives it back,
    /// stepping out of a fn past the depth only where it is opened
    ///
    /// # Arguments
    ///
    /// * `start` - The binding it starts at
    /// * `depth` - How many calls deep it walks
    /// * `maybe` - Whether maybe steps are followed
    /// * `open` - The fns opened further, by their indexes
    fn follow(&self, start: Binding, depth: u32, maybe: bool, open: &HashSet<usize>) -> Followed {
        let chains = self.chains();
        let mut followed = Followed::default();
        let mut fewest: HashMap<usize, u32> = HashMap::new();
        let first = chains.home_of(self, start);
        if let Some(first) = first {
            fewest.insert(first, 0);
        }
        // each binding with how deep it is, and the call it came into its fn by
        let mut seen: HashSet<Binding> = HashSet::from([start]);
        let mut queue: VecDeque<Queued> = VecDeque::from([(start, 0, None)]);
        while let Some((binding, deep, came)) = queue.pop_front() {
            let Some(home) = chains.home_of(self, binding) else {
                continue;
            };
            // each line reading it is lit
            followed
                .lit
                .entry(home)
                .or_default()
                .extend(chains.read_lines(binding));
            // into each fn it is passed to, a call deeper, past the depth only where opened
            for step in chains.steps_from(self, binding) {
                if step.maybe && !maybe {
                    continue;
                }
                let into = std::iter::once(step.to).chain(self.implementing(step.to));
                for to in into.collect::<Vec<usize>>() {
                    if to == home {
                        continue;
                    }
                    if deep >= depth && !open.contains(&home) {
                        followed.past.entry(home).or_default().insert(to);
                        continue;
                    }
                    if let Entry::Vacant(slot) = fewest.entry(to) {
                        slot.insert(deep + 1);
                        followed.reached.push((to, deep + 1));
                    }
                    followed.hops.push(Hop {
                        from: home,
                        to,
                        label: self.param_label(to, step.param),
                        maybe: step.maybe,
                        line: Some(step.line),
                    });
                    // on from the param it becomes
                    let Some((file, func)) = chains.values_of(to) else {
                        continue;
                    };
                    let params = &self.values[file as usize].values.fns[func as usize].params;
                    for &local in params.get(step.param as usize).into_iter().flatten() {
                        let next = Binding { file, local };
                        if seen.insert(next) {
                            queue.push_back((
                                next,
                                deep + 1,
                                Some((binding.file, step.call, home)),
                            ));
                        }
                    }
                }
            }
            // back out to the caller's `let`, where the fn it came into gives it back
            let Some((file, call, caller)) = came else {
                continue;
            };
            let Some(param) = self.param_of(binding) else {
                continue;
            };
            if !chains.gives_back(home, param) {
                continue;
            }
            for &next in chains.results.get(&(file, call)).into_iter().flatten() {
                if seen.insert(next) {
                    let name = &self.values[next.file as usize].values.locals[next.local as usize];
                    followed.hops.push(Hop {
                        from: home,
                        to: caller,
                        label: format!("{GIVEN_BACK}{}", name.name),
                        maybe: false,
                        line: None,
                    });
                    queue.push_back((next, deep, None));
                }
            }
        }
        followed
    }

    /// The position of the param a binding is, among its fn's, if it is one of a fn's params
    ///
    /// # Arguments
    ///
    /// * `binding` - The binding
    fn param_of(&self, binding: Binding) -> Option<u32> {
        let values = &self.values[binding.file as usize].values;
        let func = values.locals.get(binding.local as usize)?.func;
        values.fns[func as usize]
            .params
            .iter()
            .position(|locals| locals.contains(&binding.local))
            .map(|at| at as u32)
    }

    /// A value's graph: every fn the value a fn's param or `let` holds is passed to within the
    /// depth asked, each once in its crate and its module, the start first, the walk's first
    /// fns drawn up to a cap and the rest folded into their modules, counted, with what is
    /// opened further drawn too, each arrow named by what the value becomes, and each fn's lines
    /// reading it lit (C210)
    ///
    /// # Arguments
    ///
    /// * `from` - The fn it starts at, by its index
    /// * `start` - The binding it starts at
    /// * `asked` - What was asked for: the depth, whether maybe steps are followed, and the
    ///   fns, modules and crates opened further
    /// * `badges` - Each item's ties
    /// * `most` - The most fns the walk draws, the start among them
    pub fn values(
        &self,
        from: usize,
        start: Binding,
        asked: &CodeCalls,
        badges: &Badges,
        most: usize,
    ) -> Drawn {
        // the walk, past the depth from each fn opened
        let open_fns: HashSet<usize> = asked
            .open
            .iter()
            .filter_map(|id| self.item_by_id(id))
            .filter(|&at| self.items[at].item.kind == ItemKind::Fn)
            .collect();
        let followed = self.follow(start, asked.depth, asked.maybe, &open_fns);
        // the start, the first reached up to the cap, and those an open group holds or an
        // opened fn passes it to
        let walked = self.values_walked(from, &followed, asked, &open_fns, most);
        let mut grouped = Grouped::default();
        for &at in &walked.drawn {
            grouped.add(self, at, false);
        }
        for &at in &walked.folded {
            grouped.add(self, at, true);
        }
        // each crate, its modules and their fns, each fn counting the fns past it not drawn
        let mut nodes = Vec::new();
        let mut fn_box: HashMap<usize, usize> = HashMap::new();
        let more = |at: usize| {
            let past = followed.past.get(&at).into_iter().flatten();
            let hopped = followed
                .hops
                .iter()
                .filter(|hop| hop.from == at)
                .map(|hop| &hop.to);
            past.chain(hopped)
                .collect::<BTreeSet<&usize>>()
                .into_iter()
                .filter(|to| !walked.is_drawn.contains(to))
                .count() as u32
        };
        for &krate in &grouped.crates {
            self.calls_crate(krate, &grouped, &more, badges, &mut nodes, &mut fn_box);
        }
        // each fn drawn lit where it reads the value
        for node in &mut nodes {
            let Some(at) = node
                .file
                .as_ref()
                .zip(node.name.as_ref())
                .and_then(|(file, name)| self.at.get(&(file.clone(), name.clone())).copied())
            else {
                continue;
            };
            if let Some(lit) = followed.lit.get(&at) {
                node.lit = lit.iter().copied().collect();
            }
        }
        let arrows = self.values_arrows(&followed, &nodes, &fn_box);
        let answered = CodeCalls {
            from: self.items[from].id(),
            value: asked.value.clone(),
            depth: asked.depth,
            maybe: asked.maybe,
            open: asked
                .open
                .iter()
                .filter(|id| self.opens_in_calls(id))
                .cloned()
                .collect(),
        };
        Drawn {
            open: CodeOpen::default(),
            nodes,
            arrows,
            calls: Some(CallsDrawn {
                asked: answered,
                reached: followed
                    .reached
                    .iter()
                    .filter(|(_, steps)| *steps <= asked.depth)
                    .count() as u32,
                folded: walked.folded.len() as u32,
            }),
        }
    }

    /// The fns a value's graph draws and folds: the start and the walk's first up to a cap,
    /// every fn the walk reached that an open crate or module holds, and every fn an opened fn
    /// passes it to, the rest folded
    ///
    /// # Arguments
    ///
    /// * `from` - The fn it starts at, by its index
    /// * `followed` - What the walk found
    /// * `asked` - What was asked for
    /// * `open_fns` - The fns opened further, by their indexes
    /// * `most` - The most fns the walk draws, the start among them
    fn values_walked(
        &self,
        from: usize,
        followed: &Followed,
        asked: &CodeCalls,
        open_fns: &HashSet<usize>,
        most: usize,
    ) -> Walked {
        let open_group = |at: usize| {
            asked.open.contains(&self.module_of(at)) || asked.open.contains(&self.crate_of(at))
        };
        // the start, then the first the walk reached, at most `most` in all
        let mut drawn: Vec<usize> = vec![from];
        let mut is_drawn: HashSet<usize> = HashSet::from([from]);
        for &(at, _) in &followed.reached {
            if drawn.len() >= most {
                break;
            }
            if is_drawn.insert(at) {
                drawn.push(at);
            }
        }
        // then each an open group holds, or an opened fn drawn passes it to
        for &(at, _) in &followed.reached {
            if !is_drawn.contains(&at) && open_group(at) {
                drawn.push(at);
                is_drawn.insert(at);
            }
        }
        let mut next = 0;
        while next < drawn.len() {
            let at = drawn[next];
            next += 1;
            if !open_fns.contains(&at) {
                continue;
            }
            for hop in followed.hops.iter().filter(|hop| hop.from == at) {
                if is_drawn.insert(hop.to) {
                    drawn.push(hop.to);
                }
            }
        }
        // and the rest it reached, folded
        let folded = followed
            .reached
            .iter()
            .map(|&(at, _)| at)
            .filter(|at| !is_drawn.contains(at))
            .collect();
        Walked {
            drawn,
            is_drawn,
            folded,
            reached: followed.reached.len(),
        }
    }

    /// The arrows of a value's graph: each hop between the boxes showing its ends, one arrow a
    /// pair of boxes, named by what the value becomes, solid where any hop is a call step, with
    /// the lines of the calls it leaves where its box is its fn's own
    ///
    /// # Arguments
    ///
    /// * `followed` - What the walk found
    /// * `nodes` - The boxes drawn
    /// * `fn_box` - The box showing each fn
    fn values_arrows(
        &self,
        followed: &Followed,
        nodes: &[reef_api::code::CodeNode],
        fn_box: &HashMap<usize, usize>,
    ) -> Vec<CodeArrow> {
        // each pair's solidity, count, lines and labels
        let mut pairs: BTreeMap<(usize, usize), Pair> = BTreeMap::new();
        for hop in &followed.hops {
            let (Some(&from), Some(&to)) = (fn_box.get(&hop.from), fn_box.get(&hop.to)) else {
                continue;
            };
            if from == to {
                continue;
            }
            let pair = pairs.entry((from, to)).or_default();
            pair.0 |= !hop.maybe;
            pair.1 += 1;
            if let Some(line) = hop.line
                && self.is_own_box(nodes, from, hop.from)
            {
                pair.2.push(line);
            }
            if !pair.3.contains(&hop.label) {
                pair.3.push(hop.label.clone());
            }
        }
        pairs
            .into_iter()
            .map(|((from, to), (calls, count, mut lines, labels))| {
                lines.sort_unstable();
                CodeArrow {
                    from,
                    to,
                    calls,
                    count,
                    lines,
                    label: Some(labels.join(", ")),
                }
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use reef::outline::rust::Rust;
    use reef::outline::{EdgeInputs, Grammar};
    use reef_api::code::{CodeBlob, CodeFile, CodeNode};

    /// A crate whose `start` passes its `x` on in each way a value can be, and its `s` as a
    /// receiver
    const LIB: &str = "pub fn start(x: X, s: &S, d: &dyn T) {
    let y = wrap(&x);
    take(y);
    keep(x.clone());
    count(x.len());
    s.go(&x);
    let back = echo(x);
    take(back);
    pass(&x);
    d.t(&x);
}
pub fn wrap(v: &X) -> W {
    W { v }
}
pub fn take(w: W) {}
pub fn keep(k: X) {}
pub fn count(n: usize) {}
pub fn echo(e: X) -> X {
    e
}
pub fn pass(mut p: &X) {
    keep(p.clone());
}
pub fn twice(x: u32) {
    let x = x + 1;
    count(x);
}
pub struct X;
pub struct W<'a> {
    v: &'a X,
}
pub struct S;
impl S {
    pub fn go(&self, g: &X) {}
}
pub trait T {
    fn t(&self, a: &X);
}
impl T for S {
    fn t(&self, a: &X) {
        keep(a.clone());
    }
}
";

    /// The crate, read and resolved as an ingest reads it, and indexed as the service indexes it
    fn indexed() -> Index {
        let texts: BTreeMap<String, String> = [
            ("Cargo.toml", "[package]\nname = \"lib\"\n"),
            ("src/lib.rs", LIB),
        ]
        .into_iter()
        .map(|(path, text)| (path.to_string(), text.to_string()))
        .collect();
        // each file is its own blob, named by its path
        let tree: BTreeMap<String, String> = texts
            .keys()
            .map(|path| (path.clone(), path.clone()))
            .collect();
        let paths: Vec<String> = tree.keys().cloned().collect();
        let mut read = |path: &str| texts.get(path).map(|text| text.as_bytes().to_vec());
        let modules = Rust.modules(&paths, &mut read);
        let files: Vec<CodeFile> = paths
            .iter()
            .filter(|path| path.ends_with(".rs"))
            .map(|path| CodeFile {
                path: path.clone(),
                blob: path.clone(),
                module: modules.get(path).cloned().unwrap_or_default(),
            })
            .collect();
        // each blob's items and values, then the commit's edges
        let blobs: HashMap<String, CodeBlob> = files
            .iter()
            .map(|file| {
                let text = texts[&file.path].clone();
                let (items, values) = Rust.code_values(&text).expect("it parses");
                let blob = CodeBlob {
                    id: file.blob.clone(),
                    text: Some(text),
                    items,
                    unread: None,
                    values,
                };
                (file.blob.clone(), blob)
            })
            .collect();
        let edges = Rust
            .edges(
                EdgeInputs {
                    commit: "c",
                    parents: &[],
                    files: &files,
                    tree: &tree,
                    read: &mut read,
                },
                None,
            )
            .expect("it resolves");
        let ends: Vec<(String, reef_api::code::CodeEdge)> = edges
            .files
            .iter()
            .flat_map(|file| {
                let edges = file.edges.clone().unwrap_or_default();
                edges.into_iter().map(move |edge| (file.path.clone(), edge))
            })
            .collect();
        let refs = || {
            ends.iter().map(|(path, edge)| {
                (
                    path.as_str(),
                    edge.from.as_str(),
                    edge.kind,
                    edge.path.as_str(),
                    edge.to.as_str(),
                )
            })
        };
        Index::build(&files, &blobs, refs())
            .with_call_lines(refs().zip(ends.iter().map(|(_, edge)| edge.lines.as_slice())))
            .with_call_sites(refs().zip(ends.iter().map(|(_, edge)| edge.sites.as_slice())))
    }

    /// A fn of the crate, by its name in its file
    ///
    /// # Arguments
    ///
    /// * `index` - The crate, indexed
    /// * `name` - The fn's name
    fn item(index: &Index, name: &str) -> usize {
        index
            .find("src/lib.rs", name)
            .unwrap_or_else(|| panic!("a fn {name}"))
    }

    /// The names of the fns a walk reached, sorted
    ///
    /// # Arguments
    ///
    /// * `index` - The crate, indexed
    /// * `followed` - What the walk found
    fn reached(index: &Index, followed: &Followed) -> Vec<String> {
        let mut names: Vec<String> = followed
            .reached
            .iter()
            .map(|(at, _)| index.items[*at].item.name.clone())
            .collect();
        names.sort();
        names
    }

    /// Each hop of a walk, as `from -label-> to`, sorted
    ///
    /// # Arguments
    ///
    /// * `index` - The crate, indexed
    /// * `followed` - What the walk found
    fn hops(index: &Index, followed: &Followed) -> Vec<String> {
        let mut hops: Vec<String> = followed
            .hops
            .iter()
            .map(|hop| {
                format!(
                    "{} -{}-> {}",
                    index.items[hop.from].item.name, hop.label, index.items[hop.to].item.name
                )
            })
            .collect();
        hops.sort();
        hops.dedup();
        hops
    }

    /// A walk from a binding of `start`, by its name, with nothing opened
    ///
    /// # Arguments
    ///
    /// * `index` - The crate, indexed
    /// * `name` - The binding's name
    /// * `depth` - How many calls deep it walks
    /// * `maybe` - Whether maybe steps are followed
    fn follow(index: &Index, name: &str, depth: u32, maybe: bool) -> Followed {
        let start = index
            .binding_named(item(index, "start"), name)
            .unwrap_or_else(|| panic!("start binds {name}"));
        index.follow(start, depth, maybe, &HashSet::new())
    }

    #[test]
    fn a_value_steps_into_each_fn_it_is_passed_to_as_its_param() {
        let index = indexed();
        let followed = follow(&index, "x", 3, false);
        // never `count`, which takes its length, nor `go`'s receiver
        assert_eq!(
            reached(&index, &followed),
            vec![
                "<S as T>::t",
                "S::go",
                "T::t",
                "echo",
                "keep",
                "pass",
                "take",
                "wrap"
            ]
        );
        let hops = hops(&index, &followed);
        for hop in [
            "start -v-> wrap",
            "start -k-> keep",
            "start -g-> S::go",
            "start -e-> echo",
            "start -p-> pass",
            "start -a-> T::t",
            "start -a-> <S as T>::t",
            "pass -k-> keep",
            "<S as T>::t -k-> keep",
        ] {
            assert!(hops.contains(&hop.to_string()), "{hop} in {hops:?}");
        }
    }

    #[test]
    fn a_fn_giving_its_param_back_hands_it_to_the_callers_let() {
        let index = indexed();
        let chains = index.chains();
        // `wrap` gives its param back inside a struct, `echo` whole, and `take` keeps it
        assert!(chains.gives_back(item(&index, "wrap"), 0));
        assert!(chains.gives_back(item(&index, "echo"), 0));
        assert!(!chains.gives_back(item(&index, "take"), 0));
        // so the value comes back into `y` and `back`, and on into `take`
        let hops = hops(&index, &follow(&index, "x", 3, false));
        assert!(hops.contains(&"wrap -↩ y-> start".to_string()), "{hops:?}");
        assert!(
            hops.contains(&"echo -↩ back-> start".to_string()),
            "{hops:?}"
        );
        assert!(hops.contains(&"start -w-> take".to_string()), "{hops:?}");
    }

    #[test]
    fn a_receivers_steps_are_maybe_steps_followed_when_asked() {
        let index = indexed();
        assert!(reached(&index, &follow(&index, "s", 3, false)).is_empty());
        assert_eq!(
            hops(&index, &follow(&index, "s", 3, true)),
            vec!["start -self-> S::go"]
        );
    }

    #[test]
    fn past_the_depth_a_fn_keeps_what_it_would_pass_the_value_to() {
        let index = indexed();
        // a call deep, `pass` reaches `keep` no further, and `take` is a call past `wrap`
        let followed = follow(&index, "x", 1, false);
        let pass = item(&index, "pass");
        assert!(followed.past[&pass].contains(&item(&index, "keep")));
        let start = item(&index, "start");
        assert!(followed.past[&start].contains(&item(&index, "take")));
        assert!(!reached(&index, &followed).contains(&"take".to_string()));
    }

    #[test]
    fn a_fns_bindings_are_offered_params_first_a_name_bound_again_numbered() {
        let index = indexed();
        let names = |name: &str| -> Vec<(String, Option<u32>, u32)> {
            index
                .bindings(item(&index, name))
                .into_iter()
                .map(|binding| (binding.name, binding.param, binding.line))
                .collect()
        };
        assert_eq!(
            names("start"),
            vec![
                ("x".to_string(), Some(0), 1),
                ("s".to_string(), Some(1), 1),
                ("d".to_string(), Some(2), 1),
                ("y".to_string(), None, 2),
                ("back".to_string(), None, 7),
            ]
        );
        assert_eq!(
            names("twice"),
            vec![
                ("x".to_string(), Some(0), 24),
                ("x#2".to_string(), None, 25)
            ]
        );
        assert!(index.binding_named(item(&index, "twice"), "x#2").is_some());
        assert!(index.binding_named(item(&index, "twice"), "x#3").is_none());
    }

    #[test]
    fn a_values_graph_names_each_arrow_and_lights_each_line_reading_it() {
        let index = indexed();
        let start = item(&index, "start");
        let binding = index.binding_named(start, "x").unwrap();
        let asked = CodeCalls::of_value(index.items[start].id(), "x");
        let drawn = index.values(start, binding, &asked, &Badges::new(), 250);
        let node = |name: &str| -> (usize, &CodeNode) {
            drawn
                .nodes
                .iter()
                .enumerate()
                .find(|(_, node)| node.name.as_deref() == Some(name))
                .unwrap_or_else(|| panic!("a box for {name}"))
        };
        // each arrow named by the param it becomes, `mut` left off, leaving from its call's line
        let arrow = |from: &str, to: &str| {
            drawn
                .arrows
                .iter()
                .find(|arrow| arrow.from == node(from).0 && arrow.to == node(to).0)
                .unwrap_or_else(|| panic!("an arrow from {from} to {to}"))
        };
        assert_eq!(arrow("start", "pass").label.as_deref(), Some("p"));
        assert_eq!(arrow("start", "pass").lines, vec![9]);
        assert_eq!(arrow("start", "take").label.as_deref(), Some("w"));
        assert_eq!(arrow("start", "take").lines, vec![3, 8]);
        assert_eq!(arrow("echo", "start").label.as_deref(), Some("↩ back"));
        assert!(arrow("start", "pass").calls);
        // each line of `start` reading it, or what it came back as, lit
        assert_eq!(node("start").1.lit, vec![2, 3, 4, 5, 6, 7, 8, 9, 10]);
        assert_eq!(node("pass").1.lit, vec![22]);
        // and what was asked for answered with it
        let calls = drawn.calls.expect("a value's graph says what it drew");
        assert_eq!(calls.asked.value.as_deref(), Some("x"));
        assert_eq!(calls.reached, 8);
    }
}
