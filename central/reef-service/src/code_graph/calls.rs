//! A fn's calls (C208): every fn a fn reaches by its calls, out to a depth, each drawn once in
//! its crate and module, the start first
//!
//! - **The walk** goes out from the start a call at a time: through each fn's calls, from a
//!   trait's own fn on to each impl's of it, as a test's reach does (C195), since a generic or
//!   `dyn` call's edge ends at the trait's fn, and through maybe calls only when asked. Each fn
//!   it reaches keeps the fewest calls it is from the start.
//! - **Capped.** The start and the first fns the walk reaches are drawn, at most a cap of them,
//!   and the rest it reaches fold into their modules, counted: a module holding only folded fns
//!   is a closed box, as is a crate, and an open module holding some has a box of its own
//!   counting them ([`CALLS_FOLDED`]).
//! - **Opened in place.** A fn opened draws every fn it calls, past the depth or the cap, and a
//!   crate, a module or a folded box opened draws every fn the walk reached that it holds.
//! - **The start first.** Its crate, its module and itself come first among their siblings, and
//!   the rest in the order they were drawn, so the layout, which breaks cycles walking from the
//!   first box, puts it on the top layer.
//! - **Arrows out of what is drawn.** Each drawn fn's calls go to the box showing each callee,
//!   one arrow a pair of boxes counting the calls it stands for: solid where any is a call or a
//!   trait's step, dashed for maybe calls alone. A callee past the depth draws none, and is
//!   counted on its caller instead.

use reef_api::code::{
    CALLS_FOLDED, CallsDrawn, CodeArrow, CodeCalls, CodeKind, CodeNode, CodeOpen, EdgeKind,
};
use reef_model::code::ItemKind;
use std::collections::{HashMap, HashSet, VecDeque};

use super::{Badge, Badges, Drawn, Index};

/// The fns a calls graph draws and folds, in the order it came to them, as a value's graph
/// draws them too (C210)
pub(super) struct Walked {
    /// The fns drawn: the start, the first the walk reached, then those opened
    pub(super) drawn: Vec<usize>,
    /// Whether each fn is drawn, by its index
    pub(super) is_drawn: HashSet<usize>,
    /// The fns the walk reached that aren't drawn, in the order it reached them
    pub(super) folded: Vec<usize>,
    /// How many fns the walk reached within its depth, the start left out
    pub(super) reached: usize,
}

/// The crates and modules holding a calls graph's fns, each in the order its first fn came
#[derive(Default)]
pub(super) struct Grouped {
    /// The crates, by their indexes
    pub(super) crates: Vec<usize>,
    /// Each crate's modules, by their indexes
    modules: HashMap<usize, Vec<usize>>,
    /// Each module's fns drawn
    drawn: HashMap<usize, Vec<usize>>,
    /// Each module's fns folded
    folded: HashMap<usize, Vec<usize>>,
}

impl Grouped {
    /// Puts a fn in its crate and module, adding either where it is the first of it
    ///
    /// # Arguments
    ///
    /// * `index` - The commit's code, indexed
    /// * `at` - The fn, by its index
    /// * `folded` - Whether it is folded rather than drawn
    pub(super) fn add(&mut self, index: &Index, at: usize, folded: bool) {
        // its module and crate
        let module = index.items[at].module;
        let krate = index.modules[module].krate;
        // each added where it is the first of it
        if !self.modules.contains_key(&krate) {
            self.crates.push(krate);
        }
        let modules = self.modules.entry(krate).or_default();
        if !modules.contains(&module) {
            modules.push(module);
        }
        // and the fn among its module's drawn or folded
        let fns = match folded {
            true => self.folded.entry(module).or_default(),
            false => self.drawn.entry(module).or_default(),
        };
        fns.push(at);
    }

    /// How many fns a module folds
    ///
    /// # Arguments
    ///
    /// * `module` - The module, by its index
    fn folded_in(&self, module: usize) -> u32 {
        self.folded.get(&module).map_or(0, Vec::len) as u32
    }

    /// The badge of every fn a module holds in the graph, drawn or folded, summed
    ///
    /// # Arguments
    ///
    /// * `module` - The module, by its index
    /// * `badges` - Each item's ties
    fn badge_of(&self, module: usize, badges: &Badges) -> Badge {
        let drawn = self.drawn.get(&module).into_iter().flatten();
        let folded = self.folded.get(&module).into_iter().flatten();
        Index::summed(drawn.chain(folded).copied(), badges)
    }
}

impl Index {
    /// The fns a fn calls, as a calls graph walks them: those its calls end at, its maybe calls'
    /// too when asked, and for a trait's own fn each impl's of it, each once with whether its
    /// arrow is solid, a call or a trait's step, rather than a maybe call alone
    ///
    /// # Arguments
    ///
    /// * `at` - The fn, by its index
    /// * `maybe` - Whether maybe calls are followed
    pub fn callees(&self, at: usize, maybe: bool) -> Vec<(usize, bool)> {
        // its calls, and its maybe calls when asked
        let called = self.out[at].iter().filter_map(|&(to, kind)| match kind {
            EdgeKind::Calls => Some((to, true)),
            EdgeKind::Maybe if maybe => Some((to, false)),
            _ => None,
        });
        // and a trait's own fn on to each impl's of it
        let implemented = self.into[at]
            .iter()
            .filter(|&&(_, kind)| kind == EdgeKind::Implements)
            .map(|&(from, _)| (from, true));
        // each fn once, a call or a step winning over a maybe call
        let mut found: Vec<(usize, bool)> = Vec::new();
        let mut placed: HashMap<usize, usize> = HashMap::new();
        for (to, solid) in called.chain(implemented) {
            if to == at || self.items[to].item.kind != ItemKind::Fn {
                continue;
            }
            match placed.get(&to) {
                Some(&slot) => found[slot].1 |= solid,
                None => {
                    placed.insert(to, found.len());
                    found.push((to, solid));
                }
            }
        }
        found
    }

    /// The fns a fn reaches by its calls within a depth, each with the fewest calls it is from
    /// the fn, in the order the walk finds them, the fn itself left out
    ///
    /// # Arguments
    ///
    /// * `from` - The fn it starts at, by its index
    /// * `depth` - How many calls deep it walks
    /// * `maybe` - Whether maybe calls are followed
    pub fn called_from(&self, from: usize, depth: u32, maybe: bool) -> Vec<(usize, u32)> {
        // a walk out from the fn, a call at a time
        let mut seen: HashSet<usize> = HashSet::from([from]);
        let mut queue: VecDeque<(usize, u32)> = VecDeque::from([(from, 0)]);
        let mut reached = Vec::new();
        while let Some((at, steps)) = queue.pop_front() {
            // a fn at the depth calls on no further
            if steps >= depth {
                continue;
            }
            for (next, _) in self.callees(at, maybe) {
                if seen.insert(next) {
                    reached.push((next, steps + 1));
                    queue.push_back((next, steps + 1));
                }
            }
        }
        reached
    }

    /// The item an id names, `<file>::<name>`, by its file and its name or plain name
    ///
    /// # Arguments
    ///
    /// * `id` - The item's id
    pub fn item_by_id(&self, id: &str) -> Option<usize> {
        let (file, name) = id.split_once("::")?;
        self.find(file, name)
    }

    /// A fn's calls drawn: every fn it reaches by its calls within the depth asked, each once
    /// in its crate and its module, the start first, the walk's first fns drawn up to a cap
    /// and the rest folded into their modules, counted, with what is opened further drawn too,
    /// and the arrows out of each fn drawn (C208)
    ///
    /// # Arguments
    ///
    /// * `from` - The fn it starts at, by its index
    /// * `asked` - What was asked for: the depth, whether maybe calls are followed, and the fns,
    ///   modules and crates opened further; its `from` is read from `from` instead
    /// * `badges` - Each item's ties
    /// * `most` - The most fns the walk draws, the start among them
    pub fn calls(&self, from: usize, asked: &CodeCalls, badges: &Badges, most: usize) -> Drawn {
        // the fns drawn and folded, in their crates and modules
        let walked = self.walk_calls(from, asked, most);
        let mut grouped = Grouped::default();
        for &at in &walked.drawn {
            grouped.add(self, at, false);
        }
        for &at in &walked.folded {
            grouped.add(self, at, true);
        }
        // each crate, its modules in it, and their fns drawn and folded, each fn told its box
        let mut nodes = Vec::new();
        let mut fn_box: HashMap<usize, usize> = HashMap::new();
        let more = |at: usize| {
            self.callees(at, asked.maybe)
                .iter()
                .filter(|(to, _)| !walked.is_drawn.contains(to))
                .count() as u32
        };
        for &krate in &grouped.crates {
            self.calls_crate(krate, &grouped, &more, badges, &mut nodes, &mut fn_box);
        }
        // the arrows out of each fn drawn, and what was asked for as the commit holds it
        let arrows = self.calls_arrows(&walked, asked.maybe, &fn_box);
        let answered = CodeCalls {
            from: self.items[from].id(),
            value: None,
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
                reached: walked.reached as u32,
                folded: walked.folded.len() as u32,
            }),
        }
    }

    /// Whether an id names what a calls graph opens further: a fn, a module or a crate of the
    /// commit
    ///
    /// # Arguments
    ///
    /// * `id` - The id
    pub(super) fn opens_in_calls(&self, id: &str) -> bool {
        self.crate_ids.contains_key(id)
            || self.module_ids.contains_key(id)
            || self
                .item_by_id(id)
                .is_some_and(|at| self.items[at].item.kind == ItemKind::Fn)
    }

    /// The fns a calls graph draws and folds: the start and the walk's first up to a cap, every
    /// fn the walk reached that an open crate or module holds, and every fn an open fn drawn
    /// calls, the rest the walk reached folded
    ///
    /// # Arguments
    ///
    /// * `from` - The fn it starts at, by its index
    /// * `asked` - What was asked for
    /// * `most` - The most fns the walk draws, the start among them
    fn walk_calls(&self, from: usize, asked: &CodeCalls, most: usize) -> Walked {
        // the walk out to its depth
        let walk = self.called_from(from, asked.depth, asked.maybe);
        // what is opened further: fns by their indexes, crates and modules by their ids
        let open_fns: HashSet<usize> = asked
            .open
            .iter()
            .filter_map(|id| self.item_by_id(id))
            .filter(|&at| self.items[at].item.kind == ItemKind::Fn)
            .collect();
        let open_group = |at: usize| {
            asked.open.contains(&self.module_of(at)) || asked.open.contains(&self.crate_of(at))
        };
        // the start, then the first the walk reached, at most `most` in all
        let mut drawn: Vec<usize> = vec![from];
        drawn.extend(walk.iter().take(most.saturating_sub(1)).map(|&(at, _)| at));
        let mut is_drawn: HashSet<usize> = drawn.iter().copied().collect();
        // then each fn the walk reached that an open crate or module holds
        for &(at, _) in &walk {
            if !is_drawn.contains(&at) && open_group(at) {
                drawn.push(at);
                is_drawn.insert(at);
            }
        }
        // then every fn an open fn drawn calls, those it draws opening theirs in turn
        let mut next = 0;
        while next < drawn.len() {
            let at = drawn[next];
            next += 1;
            if !open_fns.contains(&at) {
                continue;
            }
            for (to, _) in self.callees(at, asked.maybe) {
                if is_drawn.insert(to) {
                    drawn.push(to);
                }
            }
        }
        // and the rest the walk reached, folded
        let folded = walk
            .iter()
            .map(|&(at, _)| at)
            .filter(|at| !is_drawn.contains(at))
            .collect();
        Walked {
            drawn,
            is_drawn,
            folded,
            reached: walk.len(),
        }
    }

    /// One crate of a calls graph: a closed box where it draws none of its fns, else a group
    /// holding its modules, each a closed box where it draws none of its fns, else a group
    /// holding its fns drawn and a box for those it folds, each fn told the box showing it
    ///
    /// # Arguments
    ///
    /// * `krate` - The crate, by its index
    /// * `grouped` - The graph's fns in their crates and modules
    /// * `more` - How many fns past each drawn fn aren't drawn, which opening it draws
    /// * `badges` - Each item's ties
    /// * `nodes` - The boxes, which its own are added to
    /// * `fn_box` - The box showing each fn
    #[allow(clippy::too_many_arguments)]
    pub(super) fn calls_crate(
        &self,
        krate: usize,
        grouped: &Grouped,
        more: &dyn Fn(usize) -> u32,
        badges: &Badges,
        nodes: &mut Vec<CodeNode>,
        fn_box: &mut HashMap<usize, usize>,
    ) {
        let modules = &grouped.modules[&krate];
        // the crate's box, badged and counted by its fns in the graph alone
        let crate_at = nodes.len();
        let mut node = self.crate_node(krate, &[], &Badges::new());
        let mut badge = Badge::default();
        for &module in modules {
            badge.add(grouped.badge_of(module, badges));
        }
        node.tied = badge.tied;
        node.flagged = badge.flagged;
        node.folded = modules.iter().map(|&m| grouped.folded_in(m)).sum();
        nodes.push(node);
        // a crate drawing none of its fns is a closed box showing them all
        if !modules.iter().any(|m| grouped.drawn.contains_key(m)) {
            for module in modules {
                for &at in grouped.folded.get(module).into_iter().flatten() {
                    fn_box.insert(at, crate_at);
                }
            }
            return;
        }
        for &module in modules {
            // the module's box, badged and counted by its fns in the graph alone
            let module_at = nodes.len();
            let badge = grouped.badge_of(module, badges);
            let mut node = self.module_node(module, &Badges::new(), crate_at);
            node.items = 0;
            node.tied = badge.tied;
            node.flagged = badge.flagged;
            node.folded = grouped.folded_in(module);
            let folded = grouped.folded.get(&module).cloned().unwrap_or_default();
            let (id, path) = (node.id.clone(), node.path.clone());
            nodes.push(node);
            // a module drawing none of its fns is a closed box showing them
            let Some(drawn) = grouped.drawn.get(&module) else {
                for &at in &folded {
                    fn_box.insert(at, module_at);
                }
                continue;
            };
            // else each fn drawn, counting its calls not drawn
            for &at in drawn {
                fn_box.insert(at, nodes.len());
                let label = self.member_label(at, true);
                let mut node = self.item_node(at, label, badges, module_at);
                node.more = more(at);
                nodes.push(node);
            }
            // and a box counting those it folds, which opens them
            if folded.is_empty() {
                continue;
            }
            let folded_at = nodes.len();
            for &at in &folded {
                fn_box.insert(at, folded_at);
            }
            let fold = Index::summed(folded.iter().copied(), badges);
            nodes.push(CodeNode {
                id: format!("{CALLS_FOLDED}{id}"),
                label: format!("{} folded", folded.len()),
                path,
                kind: CodeKind::Module,
                parent: Some(module_at),
                file: None,
                name: None,
                module: Some(id),
                items: 0,
                tied: fold.tied,
                flagged: fold.flagged,
                test: false,
                signature: None,
                more: 0,
                folded: folded.len() as u32,
                code: None,
                lit: Vec::new(),
            });
        }
    }

    /// The arrows of a calls graph: each drawn fn's calls, to the box showing each callee, one
    /// arrow a pair of boxes counting the calls it stands for, solid where any is a call or a
    /// trait's step; a callee no box shows, past the depth, draws none
    ///
    /// # Arguments
    ///
    /// * `walked` - The fns drawn and folded
    /// * `maybe` - Whether maybe calls are followed
    /// * `fn_box` - The box showing each fn
    fn calls_arrows(
        &self,
        walked: &Walked,
        maybe: bool,
        fn_box: &HashMap<usize, usize>,
    ) -> Vec<CodeArrow> {
        let mut pairs: HashMap<(usize, usize), (bool, u32, Vec<u32>)> = HashMap::new();
        for &at in &walked.drawn {
            let from = fn_box[&at];
            for (callee, solid) in self.callees(at, maybe) {
                // a callee no box shows draws none, nor one its own box shows
                let Some(&to) = fn_box.get(&callee) else {
                    continue;
                };
                if to == from {
                    continue;
                }
                let pair = pairs.entry((from, to)).or_default();
                pair.0 |= solid;
                pair.1 += 1;
                // each drawn fn is its own box, so its calls keep their lines (C209)
                pair.2.extend_from_slice(self.call_lines(at, callee));
            }
        }
        let mut arrows: Vec<CodeArrow> = pairs
            .into_iter()
            .map(|((from, to), (calls, count, mut lines))| {
                lines.sort_unstable();
                CodeArrow {
                    from,
                    to,
                    calls,
                    count,
                    lines,
                    label: None,
                }
            })
            .collect();
        arrows.sort();
        arrows
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{commit, item};
    use super::*;

    /// The text of a lib: a trait two types implement, a generic fn calling the trait's fn, a
    /// fn whose untyped receiver's call may be either type's, and a start calling both and a fn
    /// of another module, which calls on down a chain
    const LIB: &str = "pub mod more;\npub trait Speak {\n    fn speak(&self) -> u32;\n}\npub struct Dog;\nimpl Speak for Dog {\n    fn speak(&self) -> u32 {\n        bark()\n    }\n}\npub struct Cat;\nimpl Speak for Cat {\n    fn speak(&self) -> u32 {\n        purr()\n    }\n}\nfn bark() -> u32 {\n    3\n}\nfn purr() -> u32 {\n    1\n}\npub fn loud<S: Speak>(s: &S) -> u32 {\n    s.speak() * 2\n}\npub fn either(items: Vec<Dog>) {\n    for item in items {\n        item.speak();\n    }\n}\npub fn start() -> u32 {\n    either(Vec::new());\n    loud(&Dog) + more::helper()\n}\n";

    /// The lib's code indexed: `start` calls `either`, `loud` and `more::helper`; `loud` calls
    /// the trait's fn, which each impl's implements, each calling its own helper; `either` may
    /// call either impl's; and `helper` calls `deep`, which calls `deeper`
    fn speakers() -> Index {
        let (files, blobs) = commit(vec![
            (
                "src/lib.rs",
                "speak",
                LIB,
                vec![
                    item("", ItemKind::Mod, None, (1, 34)),
                    item("Speak", ItemKind::Trait, None, (2, 4)),
                    item("Speak::speak", ItemKind::Fn, Some("Speak"), (3, 3)),
                    item("Dog", ItemKind::Struct, None, (5, 5)),
                    item("impl Speak for Dog", ItemKind::Impl, Some("Dog"), (6, 10)),
                    item("<Dog as Speak>::speak", ItemKind::Fn, Some("Dog"), (7, 9)),
                    item("Cat", ItemKind::Struct, None, (11, 11)),
                    item("impl Speak for Cat", ItemKind::Impl, Some("Cat"), (12, 16)),
                    item("<Cat as Speak>::speak", ItemKind::Fn, Some("Cat"), (13, 15)),
                    item("bark", ItemKind::Fn, None, (17, 19)),
                    item("purr", ItemKind::Fn, None, (20, 22)),
                    item("loud", ItemKind::Fn, None, (23, 25)),
                    item("either", ItemKind::Fn, None, (26, 30)),
                    item("start", ItemKind::Fn, None, (31, 34)),
                ],
            ),
            (
                "src/more.rs",
                "speak::more",
                "pub fn helper() -> u32 {\n    deep()\n}\nfn deep() -> u32 {\n    deeper()\n}\nfn deeper() -> u32 {\n    0\n}\n",
                vec![
                    item("", ItemKind::Mod, None, (1, 9)),
                    item("helper", ItemKind::Fn, None, (1, 3)),
                    item("deep", ItemKind::Fn, None, (4, 6)),
                    item("deeper", ItemKind::Fn, None, (7, 9)),
                ],
            ),
        ]);
        let (lib, more) = ("src/lib.rs", "src/more.rs");
        let edges = [
            (
                lib,
                "impl Speak for Dog",
                EdgeKind::Implements,
                lib,
                "Speak",
            ),
            (
                lib,
                "impl Speak for Cat",
                EdgeKind::Implements,
                lib,
                "Speak",
            ),
            (
                lib,
                "<Dog as Speak>::speak",
                EdgeKind::Implements,
                lib,
                "Speak::speak",
            ),
            (
                lib,
                "<Cat as Speak>::speak",
                EdgeKind::Implements,
                lib,
                "Speak::speak",
            ),
            (lib, "<Dog as Speak>::speak", EdgeKind::Calls, lib, "bark"),
            (lib, "<Cat as Speak>::speak", EdgeKind::Calls, lib, "purr"),
            (lib, "loud", EdgeKind::Calls, lib, "Speak::speak"),
            (lib, "loud", EdgeKind::Uses, lib, "Speak"),
            (lib, "either", EdgeKind::Maybe, lib, "<Dog as Speak>::speak"),
            (lib, "either", EdgeKind::Maybe, lib, "<Cat as Speak>::speak"),
            (lib, "either", EdgeKind::Uses, lib, "Dog"),
            (lib, "start", EdgeKind::Calls, lib, "either"),
            (lib, "start", EdgeKind::Calls, lib, "loud"),
            (lib, "start", EdgeKind::Uses, lib, "Dog"),
            (lib, "start", EdgeKind::Calls, more, "helper"),
            (more, "helper", EdgeKind::Calls, more, "deep"),
            (more, "deep", EdgeKind::Calls, more, "deeper"),
        ];
        Index::build(&files, &blobs, edges)
    }

    /// A calls graph asked for, at a depth, with maybe calls followed or not, and some ids
    /// opened further
    ///
    /// # Arguments
    ///
    /// * `depth` - How many calls deep it walks
    /// * `maybe` - Whether maybe calls are followed
    /// * `open` - The ids opened further
    fn asked(depth: u32, maybe: bool, open: &[&str]) -> CodeCalls {
        CodeCalls {
            from: "src/lib.rs::start".to_string(),
            value: None,
            depth,
            maybe,
            open: open.iter().map(|id| id.to_string()).collect(),
        }
    }

    /// The graph from `start` drawn as asked, at a cap
    ///
    /// # Arguments
    ///
    /// * `index` - The commit's code, indexed
    /// * `asked` - What was asked for
    /// * `most` - The most fns the walk draws
    fn graph_of(index: &Index, asked: &CodeCalls, most: usize) -> Drawn {
        let start = index.item_by_id("src/lib.rs::start").unwrap();
        index.calls(start, asked, &Badges::new(), most)
    }

    /// Each box's label, the label of the group it is in, and what it holds folded or calls
    /// beyond it
    ///
    /// # Arguments
    ///
    /// * `drawn` - The graph drawn
    fn boxes(drawn: &Drawn) -> Vec<(String, Option<String>, u32, u32)> {
        drawn
            .nodes
            .iter()
            .map(|node| {
                (
                    node.label.clone(),
                    node.parent.map(|p| drawn.nodes[p].label.clone()),
                    node.folded,
                    node.more,
                )
            })
            .collect()
    }

    /// Each arrow by its ends' labels, whether it is solid, and how many calls it stands for
    ///
    /// # Arguments
    ///
    /// * `drawn` - The graph drawn
    fn arrows(drawn: &Drawn) -> Vec<(String, String, bool, u32)> {
        let mut arrows: Vec<(String, String, bool, u32)> = drawn
            .arrows
            .iter()
            .map(|arrow| {
                (
                    drawn.nodes[arrow.from].label.clone(),
                    drawn.nodes[arrow.to].label.clone(),
                    arrow.calls,
                    arrow.count,
                )
            })
            .collect();
        arrows.sort();
        arrows
    }

    /// A box's row: its label, its group's, what it folds and its calls not drawn
    ///
    /// # Arguments
    ///
    /// * `label` - Its label
    /// * `parent` - Its group's label
    /// * `folded` - What it folds
    /// * `more` - Its calls not drawn
    fn row(
        label: &str,
        parent: Option<&str>,
        folded: u32,
        more: u32,
    ) -> (String, Option<String>, u32, u32) {
        (label.to_string(), parent.map(str::to_string), folded, more)
    }

    /// An arrow's row: its ends' labels, whether it is solid, and its count
    ///
    /// # Arguments
    ///
    /// * `from` - The label it starts at
    /// * `to` - The label it ends at
    /// * `solid` - Whether it is solid
    /// * `count` - How many calls it stands for
    fn arrow(from: &str, to: &str, solid: bool, count: u32) -> (String, String, bool, u32) {
        (from.to_string(), to.to_string(), solid, count)
    }

    /// The walk goes through a trait's own fn to each impl's, a call deeper, follows maybe calls
    /// only when asked, and stops at its depth, each fn once at its fewest calls
    #[test]
    fn the_walk_steps_through_a_traits_fn_and_maybe_calls_when_asked() {
        let index = speakers();
        let start = index.item_by_id("src/lib.rs::start").unwrap();
        let named = |reached: Vec<(usize, u32)>| -> Vec<(String, u32)> {
            reached
                .into_iter()
                .map(|(at, steps)| (index.items[at].item.name.clone(), steps))
                .collect()
        };
        let pair = |name: &str, steps: u32| (name.to_string(), steps);
        assert_eq!(
            named(index.called_from(start, 8, false)),
            [
                pair("either", 1),
                pair("loud", 1),
                pair("helper", 1),
                pair("Speak::speak", 2),
                pair("deep", 2),
                pair("<Dog as Speak>::speak", 3),
                pair("<Cat as Speak>::speak", 3),
                pair("deeper", 3),
                pair("bark", 4),
                pair("purr", 4),
            ]
        );
        // a maybe call reaches either impl's fn a call sooner, when asked
        assert_eq!(
            named(index.called_from(start, 2, true)),
            [
                pair("either", 1),
                pair("loud", 1),
                pair("helper", 1),
                pair("<Dog as Speak>::speak", 2),
                pair("<Cat as Speak>::speak", 2),
                pair("Speak::speak", 2),
                pair("deep", 2),
            ]
        );
        // and a depth of one is the start's own calls
        assert_eq!(
            named(index.called_from(start, 1, false)),
            [pair("either", 1), pair("loud", 1), pair("helper", 1)]
        );
    }

    /// A calls graph draws each fn reached once, in its crate and module, the start first, with
    /// solid arrows for calls and a trait's steps, counting each fn's calls past the depth
    #[test]
    fn a_calls_graph_draws_each_fn_once_in_its_crate_and_module() {
        let index = speakers();
        let drawn = graph_of(&index, &asked(3, false, &[]), 250);
        let speak = Some("speak");
        assert_eq!(
            boxes(&drawn),
            [
                row("speak", None, 0, 0),
                row("speak", speak, 0, 0),
                row("start", speak, 0, 0),
                row("either", speak, 0, 0),
                row("loud", speak, 0, 0),
                row("Speak::speak", speak, 0, 0),
                row("Dog::speak", speak, 0, 1),
                row("Cat::speak", speak, 0, 1),
                row("more", speak, 0, 0),
                row("helper", Some("more"), 0, 0),
                row("deep", Some("more"), 0, 0),
                row("deeper", Some("more"), 0, 0),
            ]
        );
        // each fn's box is its own, the start's crate, module and itself first
        assert_eq!(drawn.nodes[2].id, "src/lib.rs::start");
        assert_eq!(drawn.nodes[2].kind, CodeKind::Item(ItemKind::Fn));
        assert_eq!(
            arrows(&drawn),
            [
                arrow("Speak::speak", "Cat::speak", true, 1),
                arrow("Speak::speak", "Dog::speak", true, 1),
                arrow("deep", "deeper", true, 1),
                arrow("helper", "deep", true, 1),
                arrow("loud", "Speak::speak", true, 1),
                arrow("start", "either", true, 1),
                arrow("start", "helper", true, 1),
                arrow("start", "loud", true, 1),
            ]
        );
        let calls = drawn.calls.unwrap();
        assert_eq!((calls.reached, calls.folded), (8, 0));
        assert_eq!(calls.asked.from, "src/lib.rs::start");
    }

    /// Maybe calls are followed only when asked, drawn dashed, and a call beside one between
    /// the same boxes draws them solid
    #[test]
    fn maybe_calls_are_drawn_dashed_when_asked() {
        let index = speakers();
        let drawn = graph_of(&index, &asked(2, true, &[]), 250);
        let found = arrows(&drawn);
        assert!(
            found.contains(&arrow("either", "Dog::speak", false, 1)),
            "{found:?}"
        );
        assert!(found.contains(&arrow("either", "Cat::speak", false, 1)));
        assert!(found.contains(&arrow("loud", "Speak::speak", true, 1)));
        // the trait's fn, at the depth, counts the impls' fns drawn as none past it
        let more = |label: &str| {
            drawn
                .nodes
                .iter()
                .find(|node| node.label == label)
                .map(|node| node.more)
        };
        assert_eq!(more("Speak::speak"), Some(0));
        assert_eq!(more("Dog::speak"), Some(1));
        // and with maybe calls not followed, `either` calls nothing drawn
        let plain = arrows(&graph_of(&index, &asked(2, false, &[]), 250));
        assert!(!plain.iter().any(|arrow| arrow.0 == "either"), "{plain:?}");
    }

    /// Past the cap, the walk's later fns fold into their modules, counted: a module drawing
    /// some has a box of its own counting the rest, and one drawing none is a closed box
    #[test]
    fn past_the_cap_fns_fold_into_their_modules() {
        let index = speakers();
        // the start and its first three calls drawn
        let drawn = graph_of(&index, &asked(8, false, &[]), 4);
        let speak = Some("speak");
        assert_eq!(
            boxes(&drawn),
            [
                row("speak", None, 7, 0),
                row("speak", speak, 5, 0),
                row("start", speak, 0, 0),
                row("either", speak, 0, 0),
                row("loud", speak, 0, 1),
                row("5 folded", speak, 5, 0),
                row("more", speak, 2, 0),
                row("helper", Some("more"), 0, 1),
                row("2 folded", Some("more"), 2, 0),
            ]
        );
        // a call into what is folded points at the box counting it
        assert_eq!(
            arrows(&drawn),
            [
                arrow("helper", "2 folded", true, 1),
                arrow("loud", "5 folded", true, 1),
                arrow("start", "either", true, 1),
                arrow("start", "helper", true, 1),
                arrow("start", "loud", true, 1),
            ]
        );
        let fold = drawn.nodes.iter().find(|n| n.label == "2 folded").unwrap();
        assert_eq!(fold.id, "folded:mod:#speak::more");
        assert_eq!(fold.module.as_deref(), Some("mod:#speak::more"));
        assert_eq!(fold.kind, CodeKind::Module);
        let calls = drawn.calls.unwrap();
        assert_eq!((calls.reached, calls.folded), (10, 7));
        // a cap of the start alone draws its crate's other fns folded too
        let alone = graph_of(&index, &asked(1, false, &[]), 1);
        assert_eq!(
            boxes(&alone),
            [
                row("speak", None, 3, 0),
                row("speak", speak, 2, 0),
                row("start", speak, 0, 3),
                row("2 folded", speak, 2, 0),
                row("more", speak, 1, 0),
            ]
        );
    }

    /// A fn opened draws every fn it calls, past the depth or the cap, and a module opened every
    /// fn the walk reached that it holds, in place
    #[test]
    fn a_fn_or_a_module_opened_draws_its_fns_in_place() {
        let index = speakers();
        // `helper` at the depth, opened: `deep` drawn, counting its own call past it
        let opened = graph_of(&index, &asked(1, false, &["src/more.rs::helper"]), 250);
        let more = Some("more");
        let labels = boxes(&opened);
        assert!(labels.contains(&row("helper", more, 0, 0)), "{labels:?}");
        assert!(labels.contains(&row("deep", more, 0, 1)), "{labels:?}");
        assert!(arrows(&opened).contains(&arrow("helper", "deep", true, 1)));
        let calls = opened.calls.unwrap();
        assert_eq!(
            calls.asked.open.iter().collect::<Vec<_>>(),
            ["src/more.rs::helper"]
        );
        // `deep` opened in turn draws `deeper`
        let deeper = graph_of(
            &index,
            &asked(1, false, &["src/more.rs::helper", "src/more.rs::deep"]),
            250,
        );
        assert!(boxes(&deeper).contains(&row("deeper", more, 0, 0)));
        // past the cap, a module opened draws what it folded, and an id the commit lacks is
        // left out of what was asked
        let capped = graph_of(
            &index,
            &asked(8, false, &["mod:#speak::more", "src/gone.rs::f"]),
            4,
        );
        let labels = boxes(&capped);
        for name in ["helper", "deep", "deeper"] {
            assert!(labels.contains(&row(name, more, 0, 0)), "{labels:?}");
        }
        assert!(
            !labels
                .iter()
                .any(|row| row.0.ends_with(" folded") && row.1.as_deref() == more),
            "{labels:?}"
        );
        let calls = capped.calls.unwrap();
        assert_eq!(
            calls.asked.open.iter().collect::<Vec<_>>(),
            ["mod:#speak::more"]
        );
        assert_eq!((calls.reached, calls.folded), (10, 5));
        // and a fn past the cap opened draws its calls past the depth too
        let past = graph_of(&index, &asked(1, false, &["src/lib.rs::loud"]), 250);
        assert!(boxes(&past).contains(&row("Speak::speak", Some("speak"), 0, 2)));
    }
}
