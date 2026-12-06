//! A value's steps through calls, from the facts: what a chain from a param or a `let` would
//! follow (X12)
//!
//! - **Into:** a call's argument k reading a binding in a form that is still the value (all but
//!   computed) steps to each fn the call resolves to, as its param at that position: a method's
//!   receiver is its `self`, and a path call to a fn taking `self` passes it first.
//! - **Through a binder:** a `let`, `if let`, `match` or `for` whose value reads a binding in such
//!   a form derives every name it binds from it.
//! - **Out:** a fn whose return points read its param k, or a binding derived from it, gives the
//!   value back: in the caller the value came from, the binder bound to that call's result
//!   derives from it.
//! - **A chain** walks these breadth-first from a start, each call a step deeper.

use std::collections::{BTreeSet, HashMap, HashSet, VecDeque};

use crate::repo::{Binding, Repo};
use crate::values::{Form, Read, Via};

/// Where a binding is read
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Use {
    /// In a call's argument, by the call's index in the file and the argument's position
    Arg(u32, u32),
    /// In a call's receiver, by the call's index in the file
    Recv(u32),
    /// In a binder's value, by the binder's index in the file
    Binder(u32),
    /// In a fn's return point, by the fn's index in the file
    Return(u32),
}

/// One slot of a call a value can be passed in
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Slot {
    /// Its receiver
    Recv,
    /// Its argument at a position
    Arg(u32),
}

/// A step into a fn: the fn, by `(file, fn)`, and its param's index, `self` first
pub type Into = ((u32, u32), u32);

/// What the facts say a repo's values do
pub struct Chains<'r> {
    /// The repo
    pub repo: &'r Repo,
    /// Where each binding is read, with how and the call it is read through
    pub uses: HashMap<Binding, Vec<(Use, Form, Option<Via>)>>,
    /// The bindings each binder binds, by `(file, binder)`
    pub bound: HashMap<(u32, u32), Vec<Binding>>,
    /// Each lined-up fn's params' bindings, by `(file, fn)`, `self` first
    pub params: HashMap<(u32, u32), Vec<Vec<Binding>>>,
    /// The params each fn gives back, by `(file, fn)`
    pub gives_back: HashMap<(u32, u32), BTreeSet<u32>>,
    /// The bindings bound to each call's result, by `(file, call)`
    pub results: HashMap<(u32, u32), Vec<Binding>>,
}

impl<'r> Chains<'r> {
    /// Reads every binding's uses and every fn's params from a repo's facts
    ///
    /// # Arguments
    ///
    /// * `repo` - The repo
    pub fn build(repo: &'r Repo) -> Chains<'r> {
        let mut chains = Chains {
            repo,
            uses: HashMap::new(),
            bound: HashMap::new(),
            params: HashMap::new(),
            gives_back: HashMap::new(),
            results: HashMap::new(),
        };
        for (file, source) in repo.sources.iter().enumerate() {
            if !source.aligned {
                continue;
            }
            let file = file as u32;
            // each read, at its binding
            let mut found: Vec<(&Read, Use)> = Vec::new();
            for (at, call) in source.values.calls.iter().enumerate() {
                for read in &call.recv {
                    found.push((read, Use::Recv(at as u32)));
                }
                for (arg, reads) in call.args.iter().enumerate() {
                    for read in reads {
                        found.push((read, Use::Arg(at as u32, arg as u32)));
                    }
                }
            }
            for (at, binder) in source.values.binders.iter().enumerate() {
                for read in &binder.reads {
                    found.push((read, Use::Binder(at as u32)));
                }
            }
            for (at, one) in source.values.fns.iter().enumerate() {
                for read in &one.returns {
                    found.push((read, Use::Return(at as u32)));
                }
            }
            for (read, used) in found {
                if let Some(binding) = repo.binding_at(file, &read.name, read.byte) {
                    chains
                        .uses
                        .entry(binding)
                        .or_default()
                        .push((used, read.form, read.via));
                }
            }
            // each binder's bindings, by the byte reef's locals name as theirs
            let mut by_at: HashMap<u32, Vec<Binding>> = HashMap::new();
            for (at, local) in source.facts.locals.iter().enumerate() {
                by_at
                    .entry(local.at)
                    .or_default()
                    .push(Binding::Local(file, at as u32));
            }
            for (at, binder) in source.values.binders.iter().enumerate() {
                let bindings: Vec<Binding> = by_at
                    .get(&binder.at)
                    .map(|found| {
                        found
                            .iter()
                            .filter(|binding| binder.names.contains(&repo.name_of(**binding)))
                            .copied()
                            .collect()
                    })
                    .unwrap_or_default();
                // a binder bound to a call's result gives that call's result its bindings
                if let Some(place) = binder.result_of
                    && let Some(call) = source.call_at.get(&place)
                {
                    chains
                        .results
                        .entry((file, *call))
                        .or_default()
                        .extend(bindings.iter().copied());
                }
                chains.bound.insert((file, at as u32), bindings);
            }
            // each fn's params' bindings: reef binds a param over its body, from its body's start
            for (at, one) in source.values.fns.iter().enumerate() {
                let fact = source.fn_facts[at];
                let body = one.body.map_or(0, |(start, _)| start);
                let params: Vec<Vec<Binding>> = one
                    .params
                    .iter()
                    .map(|param| {
                        if param.is_self {
                            return vec![Binding::SelfOf(file, at as u32)];
                        }
                        param
                            .names
                            .iter()
                            .filter_map(|name| {
                                source.locals_by_name.get(name)?.iter().find(|local| {
                                    let local = &source.facts.locals[**local as usize];
                                    local.from == fact && local.start == body && local.at == body
                                })
                            })
                            .map(|local| Binding::Local(file, *local))
                            .collect()
                    })
                    .collect();
                chains.params.insert((file, at as u32), params);
            }
        }
        // the params each fn gives back, through the binders it derives from them and the calls
        // that give them back in turn, until no fn gives back more
        let keys: Vec<(u32, u32)> = chains.params.keys().copied().collect();
        loop {
            let mut grew = false;
            for key in &keys {
                let params = chains.params[key].clone();
                for (index, bindings) in params.iter().enumerate() {
                    let index = index as u32;
                    if chains
                        .gives_back
                        .get(key)
                        .is_some_and(|back| back.contains(&index))
                    {
                        continue;
                    }
                    let derived = chains.derived(bindings);
                    let returned = derived.iter().any(|binding| {
                        chains.uses.get(binding).is_some_and(|uses| {
                            uses.iter().any(|(used, form, via)| {
                                *used == Use::Return(key.1)
                                    && chains.passes(binding.file(), *form, *via)
                            })
                        })
                    });
                    if returned {
                        chains.gives_back.entry(*key).or_default().insert(index);
                        grew = true;
                    }
                }
            }
            if !grew {
                break;
            }
        }
        chains
    }

    /// Whether a read is still the value: held in a form that is, or passed through a call whose
    /// callee gives that slot's param back
    ///
    /// # Arguments
    ///
    /// * `file` - The read's file
    /// * `form` - How it is held
    /// * `via` - The call it is read through
    pub fn passes(&self, file: u32, form: Form, via: Option<Via>) -> bool {
        if form.passes() {
            return true;
        }
        let Some(via) = via else {
            return false;
        };
        if !via.inner.passes() || !via.outer.passes() {
            return false;
        }
        // the call, then whether any fn it resolves to gives the slot's param back
        let source = &self.repo.sources[file as usize];
        let Some(call) = source.call_at.get(&(via.line, via.col)) else {
            return false;
        };
        let slot = match via.slot {
            Some(arg) => Slot::Arg(arg),
            None => Slot::Recv,
        };
        self.steps_at(file, *call, slot)
            .into_iter()
            .any(|(target, index)| {
                self.gives_back
                    .get(&target)
                    .is_some_and(|back| back.contains(&index))
            })
    }

    /// Every binding derived from some, them included, through the binders in their fn that
    /// read them in a form that is still the value
    ///
    /// # Arguments
    ///
    /// * `starts` - The bindings
    pub fn derived(&self, starts: &[Binding]) -> HashSet<Binding> {
        let mut seen: HashSet<Binding> = starts.iter().copied().collect();
        let mut queue: VecDeque<Binding> = starts.iter().copied().collect();
        while let Some(binding) = queue.pop_front() {
            let Some(uses) = self.uses.get(&binding) else {
                continue;
            };
            for (used, form, via) in uses {
                if let Use::Binder(binder) = used
                    && self.passes(binding.file(), *form, *via)
                    && let Some(bound) = self.bound.get(&(binding.file(), *binder))
                {
                    for next in bound {
                        if seen.insert(*next) {
                            queue.push_back(*next);
                        }
                    }
                }
            }
        }
        seen
    }

    /// The fns and params a value passed in a call's slot steps into: each fn the call resolves
    /// to, as its param at that slot
    ///
    /// # Arguments
    ///
    /// * `file` - The call's file
    /// * `call` - The call's index in it
    /// * `slot` - The slot
    pub fn steps_at(&self, file: u32, call: u32, slot: Slot) -> Vec<Into> {
        let source = &self.repo.sources[file as usize];
        let one = &source.values.calls[call as usize];
        let Some(targets) = self
            .repo
            .sites
            .get(&(source.path.clone(), one.line, one.col))
        else {
            return Vec::new();
        };
        let mut steps = Vec::new();
        for (path, name) in targets {
            let Some(target) = self.repo.fn_by_link.get(&(path.clone(), name.clone())) else {
                continue;
            };
            let params = &self.repo.sources[target.0 as usize].values.fns[target.1 as usize].params;
            let takes_self = params.first().is_some_and(|param| param.is_self);
            // a receiver is `self`; a method's arguments follow it, a path call's start at it
            let index = match (slot, one.method) {
                (Slot::Recv, _) if takes_self => 0,
                (Slot::Recv, _) => continue,
                (Slot::Arg(arg), true) if takes_self => arg + 1,
                (Slot::Arg(arg), _) => arg,
            };
            if (index as usize) < params.len() {
                steps.push((*target, index));
            }
        }
        steps
    }

    /// What the facts say a value does at a call's slot: whether a binding derived from it is
    /// read there in a form still the value, and if so the fns and params it steps into
    ///
    /// # Arguments
    ///
    /// * `start` - The value's binding
    /// * `call` - The call's index in the binding's file
    /// * `slot` - The slot
    pub fn claim(&self, start: Binding, call: u32, slot: Slot) -> (bool, Vec<Into>) {
        let derived = self.derived(&[start]);
        let want = match slot {
            Slot::Recv => Use::Recv(call),
            Slot::Arg(arg) => Use::Arg(call, arg),
        };
        let follows = derived.iter().any(|binding| {
            self.uses.get(binding).is_some_and(|uses| {
                uses.iter().any(|(used, form, via)| {
                    *used == want && self.passes(binding.file(), *form, *via)
                })
            })
        });
        if !follows {
            return (false, Vec::new());
        }
        (true, self.steps_at(start.file(), call, slot))
    }

    /// Walks a chain from a binding breadth-first, as far as some calls deep, and returns the
    /// fns it reached, its own fn left out
    ///
    /// # Arguments
    ///
    /// * `start` - The binding it starts at
    /// * `depth` - How many calls deep it goes
    /// * `maybe` - Whether a call resolved to several fns steps into each
    pub fn chain(&self, start: Binding, depth: u32, maybe: bool) -> HashSet<(u32, u32)> {
        let mut reached = HashSet::new();
        let mut seen: HashSet<Binding> = HashSet::new();
        // each binding with how deep it is and the call it came in by
        let mut queue: VecDeque<(Binding, u32, Option<(u32, u32)>)> = VecDeque::new();
        queue.push_back((start, 0, None));
        seen.insert(start);
        while let Some((binding, deep, came)) = queue.pop_front() {
            let file = binding.file();
            for (used, form, via) in self.uses.get(&binding).into_iter().flatten() {
                if !self.passes(file, *form, *via) {
                    continue;
                }
                // a binder reading it derives what it binds, in the same fn
                let (call, slot) = match used {
                    Use::Binder(binder) => {
                        for next in self.bound.get(&(file, *binder)).into_iter().flatten() {
                            if seen.insert(*next) {
                                queue.push_back((*next, deep, came));
                            }
                        }
                        continue;
                    }
                    Use::Arg(call, arg) => (*call, Slot::Arg(*arg)),
                    Use::Recv(call) => (*call, Slot::Recv),
                    Use::Return(_) => continue,
                };
                if deep >= depth {
                    continue;
                }
                // into each fn the call it is passed to resolves to
                let steps = self.steps_at(file, call, slot);
                if steps.len() > 1 && !maybe {
                    continue;
                }
                for (target, index) in steps {
                    reached.insert(target);
                    let Some(params) = self.params.get(&target) else {
                        continue;
                    };
                    for next in params.get(index as usize).into_iter().flatten() {
                        if seen.insert(*next) {
                            queue.push_back((*next, deep + 1, Some((file, call))));
                        }
                    }
                }
            }
            // back out, where the fn it came into gives its param back
            if let Some(came) = came
                && let Some((func, index)) = self.param_of(binding)
                && self
                    .gives_back
                    .get(&func)
                    .is_some_and(|back| back.contains(&index))
            {
                for next in self.results.get(&came).into_iter().flatten() {
                    if seen.insert(*next) {
                        queue.push_back((*next, deep, None));
                    }
                }
            }
        }
        reached.remove(&self.fn_of(start).unwrap_or((u32::MAX, u32::MAX)));
        reached
    }

    /// The fn and the param index a binding is a param of, if it is one
    ///
    /// # Arguments
    ///
    /// * `binding` - The binding
    pub fn param_of(&self, binding: Binding) -> Option<((u32, u32), u32)> {
        let func = self.fn_of(binding)?;
        let params = self.params.get(&func)?;
        params
            .iter()
            .position(|bindings| bindings.contains(&binding))
            .map(|index| (func, index as u32))
    }

    /// The fn a binding is in, by `(file, fn)`
    ///
    /// # Arguments
    ///
    /// * `binding` - The binding
    pub fn fn_of(&self, binding: Binding) -> Option<(u32, u32)> {
        match binding {
            Binding::SelfOf(file, func) => Some((file, func)),
            Binding::Local(file, at) => {
                let source = &self.repo.sources[file as usize];
                let local = &source.facts.locals[at as usize];
                source.fn_at(local.at.max(local.start)).map(|func| (file, func))
            }
        }
    }
}
