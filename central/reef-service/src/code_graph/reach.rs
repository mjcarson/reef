//! Tests and the code they reach (C195): each test fn's reach at a commit, walked from its edges,
//! and each item's tests read from it
//!
//! - **A walk forward from each test fn** over its calls, maybe calls and uses, stepping on only
//!   from fns, so a type is reached by the fns that use it and a fn passed as a value, such as a
//!   route's handler, by what passes it.
//! - **A trait's own fn steps on to each impl's,** by the implements edges into it, since a
//!   generic or `dyn` call's edge ends at the trait's fn.
//! - **Each item it reaches keeps its steps:** how many edges it is from the test, the fewest.
//! - **Kept by name.** The store keeps each test's reach as its items' files and names, so it
//!   reads the same into any index of the commit, and a reach kept by an older walk, or from
//!   older edges, is walked again ([`REACH_VERSION`]).

use reef_api::code::EdgeKind;
use reef_model::code::ItemKind;
use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};

use super::Index;

/// The walk's version, kept with a commit's reach, so a reach an older walk kept is walked again
pub const REACH_VERSION: u32 = 1;

/// Every test fn's reach at a commit, by the items' indexes, and each item's tests from it
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Reach {
    /// Each test fn, and the items it reaches, each with how many edges it is from the test
    tests: BTreeMap<usize, Vec<(usize, u32)>>,
    /// Each item's tests: the test fns that reach it, each with how many edges it is from them,
    /// nearest first, then by path
    reached_by: HashMap<usize, Vec<(usize, u32)>>,
    /// The resolver's version of the edges it was kept at, if it was read from the store rather
    /// than walked
    kept_at: Option<u32>,
}

/// One test fn's reach as the store keeps it, by name
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TestReach {
    /// The test fn's file's path from the repo's root
    pub file: String,
    /// Its name in the file
    pub name: String,
    /// The items it reaches, by their files' paths, each its name in its file and how many edges
    /// it is from the test, by name
    pub reached: BTreeMap<String, Vec<(String, u32)>>,
}

/// A commit's reach as the store keeps it: the versions it was walked at, and each test fn's
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeptReach {
    /// The walk's version, [`REACH_VERSION`] when it was walked
    pub version: u32,
    /// The resolver's version of the edges it was walked over
    pub edges: u32,
    /// Each test fn's reach, by its file then name
    pub tests: Vec<TestReach>,
}

impl Reach {
    /// A reach of each test fn's items, each item's tests found from them
    ///
    /// # Arguments
    ///
    /// * `index` - The commit's code, indexed, whose paths order an item's tests
    /// * `tests` - Each test fn, and the items it reaches with how many edges each is from it
    fn of(index: &Index, tests: BTreeMap<usize, Vec<(usize, u32)>>) -> Reach {
        // each item's tests, from each test's items
        let mut reached_by: HashMap<usize, Vec<(usize, u32)>> = HashMap::new();
        for (&test, items) in &tests {
            for &(item, steps) in items {
                reached_by.entry(item).or_default().push((test, steps));
            }
        }
        // nearest first, then by path, each test's path made once
        let paths: HashMap<usize, String> = tests
            .keys()
            .map(|&test| (test, index.path_of(test)))
            .collect();
        for found in reached_by.values_mut() {
            found.sort_by(|a, b| (a.1, &paths[&a.0]).cmp(&(b.1, &paths[&b.0])));
        }
        Reach {
            tests,
            reached_by,
            kept_at: None,
        }
    }

    /// A reach read from what the store kept, each item found in an index by its file and its
    /// exact name, and those the index lacks left out
    ///
    /// # Arguments
    ///
    /// * `index` - The commit's code, indexed
    /// * `kept` - The commit's reach, as the store keeps it
    pub fn from_kept(index: &Index, kept: &KeptReach) -> Reach {
        // an item by its file and its exact name
        let named = |file: &str, name: &str| index.at.get(&(file.to_string(), name.to_string()));
        let mut tests = BTreeMap::new();
        for test in &kept.tests {
            let Some(&at) = named(&test.file, &test.name) else {
                continue;
            };
            let items: Vec<(usize, u32)> = test
                .reached
                .iter()
                .flat_map(|(file, items)| {
                    items
                        .iter()
                        .filter_map(move |(name, steps)| Some((*named(file, name)?, *steps)))
                })
                .collect();
            tests.insert(at, items);
        }
        Reach {
            kept_at: Some(kept.edges),
            ..Reach::of(index, tests)
        }
    }

    /// Each test fn's reach as the store keeps it: by name, its items grouped by file and
    /// sorted by name
    ///
    /// # Arguments
    ///
    /// * `index` - The commit's code, indexed, which names the items
    pub fn kept(&self, index: &Index) -> Vec<TestReach> {
        self.tests
            .iter()
            .map(|(&test, items)| {
                // each item under its file, by name
                let mut reached: BTreeMap<String, Vec<(String, u32)>> = BTreeMap::new();
                for &(item, steps) in items {
                    let placed = &index.items[item];
                    reached
                        .entry(placed.file.clone())
                        .or_default()
                        .push((placed.item.name.clone(), steps));
                }
                for items in reached.values_mut() {
                    items.sort();
                }
                TestReach {
                    file: index.items[test].file.clone(),
                    name: index.items[test].item.name.clone(),
                    reached,
                }
            })
            .collect()
    }

    /// The test fns that reach an item, each with how many edges it is from them, nearest
    /// first, then by path
    ///
    /// # Arguments
    ///
    /// * `item` - The item, by its index
    pub fn tests_of(&self, item: usize) -> &[(usize, u32)] {
        self.reached_by.get(&item).map_or(&[], Vec::as_slice)
    }

    /// The resolver's version of the edges it was kept at, if it was read from the store, or
    /// `None` if it was walked
    pub fn kept_at(&self) -> Option<u32> {
        self.kept_at
    }

    /// How many test fns it holds the reach of
    pub fn tests(&self) -> usize {
        self.tests.len()
    }

    /// How many items its test fns reach in all, an item counted once for each test reaching it
    pub fn pairs(&self) -> usize {
        self.tests.values().map(Vec::len).sum()
    }
}

impl Index {
    /// The items a test fn reaches, each with how many edges it is from the test, the fewest,
    /// in the order the walk finds them
    ///
    /// The walk follows calls, maybe calls and uses out of each fn it reaches, and from a
    /// trait's own fn on to each impl's of it, stepping on only from fns. The test itself is
    /// left out.
    ///
    /// # Arguments
    ///
    /// * `test` - The test fn, by its index
    pub fn reach_of(&self, test: usize) -> Vec<(usize, u32)> {
        // a walk out from the test, a step at a time
        let mut seen: HashSet<usize> = HashSet::from([test]);
        let mut queue: VecDeque<(usize, u32)> = VecDeque::from([(test, 0)]);
        let mut reached = Vec::new();
        while let Some((at, steps)) = queue.pop_front() {
            // only a fn runs on into what it calls or names
            if self.items[at].item.kind != ItemKind::Fn {
                continue;
            }
            let called = self.out[at]
                .iter()
                .filter(|(_, kind)| {
                    matches!(kind, EdgeKind::Calls | EdgeKind::Maybe | EdgeKind::Uses)
                })
                .map(|&(to, _)| to);
            // and a trait's own fn on into each impl's of it
            let implemented = self.into[at]
                .iter()
                .filter(|&&(from, kind)| {
                    kind == EdgeKind::Implements && self.items[from].item.kind == ItemKind::Fn
                })
                .map(|&(from, _)| from);
            for next in called.chain(implemented) {
                if seen.insert(next) {
                    reached.push((next, steps + 1));
                    queue.push_back((next, steps + 1));
                }
            }
        }
        reached
    }

    /// Every test fn's reach, walked from the commit's edges
    pub fn walk_reach(&self) -> Reach {
        // each test fn, walked out from
        let tests = (0..self.items.len())
            .filter(|&at| self.items[at].test)
            .map(|test| (test, self.reach_of(test)))
            .collect();
        Reach::of(self, tests)
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{commit, item};
    use super::*;

    /// The text of a lib whose generic fn calls a trait's own fn, which an impl's method
    /// implements, calling a helper, and a test calling the generic fn with the impl's type
    const SPEAK: &str = "pub trait Speak {\n    fn speak(&self) -> u32;\n}\npub struct Dog;\nimpl Speak for Dog {\n    fn speak(&self) -> u32 {\n        bark()\n    }\n}\nfn bark() -> u32 {\n    3\n}\npub fn loud<S: Speak>(s: &S) -> u32 {\n    s.speak() * 2\n}\nmod tests {\n    #[test]\n    fn loud_doubles() {\n        assert_eq!(super::loud(&super::Dog), 6);\n    }\n}\n";

    /// The lib's code indexed, with the edges its resolver finds
    fn speak() -> Index {
        let (files, blobs) = commit(vec![(
            "src/lib.rs",
            "speak",
            SPEAK,
            vec![
                item("", ItemKind::Mod, None, (1, 21)),
                item("Speak", ItemKind::Trait, None, (1, 3)),
                item("Speak::speak", ItemKind::Fn, Some("Speak"), (2, 2)),
                item("Dog", ItemKind::Struct, None, (4, 4)),
                item("impl Speak for Dog", ItemKind::Impl, Some("Dog"), (5, 9)),
                item("<Dog as Speak>::speak", ItemKind::Fn, Some("Dog"), (6, 8)),
                item("bark", ItemKind::Fn, None, (10, 12)),
                item("loud", ItemKind::Fn, None, (13, 15)),
                item("tests", ItemKind::Mod, None, (16, 21)),
                item("tests::loud_doubles", ItemKind::Fn, Some("tests"), (17, 20)),
            ],
        )]);
        let lib = "src/lib.rs";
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
                "<Dog as Speak>::speak",
                EdgeKind::Implements,
                lib,
                "Speak::speak",
            ),
            (lib, "<Dog as Speak>::speak", EdgeKind::Calls, lib, "bark"),
            (lib, "loud", EdgeKind::Calls, lib, "Speak::speak"),
            (lib, "loud", EdgeKind::Uses, lib, "Speak"),
            (lib, "tests::loud_doubles", EdgeKind::Calls, lib, "loud"),
            (lib, "tests::loud_doubles", EdgeKind::Uses, lib, "Dog"),
            (lib, "", EdgeKind::Contains, lib, "loud"),
        ];
        let index = Index::build(&files, &blobs, edges);
        let reach = index.walk_reach();
        index.with_reach(reach)
    }

    /// A commit's reach as the store keeps it, at this walk's version and the edges' first
    ///
    /// # Arguments
    ///
    /// * `tests` - Each test fn's reach
    fn kept_at(tests: Vec<TestReach>) -> KeptReach {
        KeptReach {
            version: REACH_VERSION,
            edges: 1,
            tests,
        }
    }

    /// The paths of the tests reaching an item, each with its steps
    ///
    /// # Arguments
    ///
    /// * `index` - The commit's code, indexed with its reach
    /// * `name` - The item's name in `src/lib.rs`
    fn reaching(index: &Index, name: &str) -> Vec<(String, u32)> {
        let at = index.find("src/lib.rs", name).unwrap();
        index
            .tests_reaching(at)
            .iter()
            .map(|&(test, steps)| (index.path_of(test), steps))
            .collect()
    }

    /// A test reaches an impl's method only through the trait's own fn its generic fn calls,
    /// a step past it, and on through what the method calls
    #[test]
    fn an_impls_method_is_reached_through_its_traits_fn() {
        let index = speak();
        let test = vec![("speak::tests::loud_doubles".to_string(), 1)];
        assert_eq!(reaching(&index, "loud"), test);
        assert_eq!(reaching(&index, "Dog"), test);
        let at = |steps: u32| vec![("speak::tests::loud_doubles".to_string(), steps)];
        assert_eq!(reaching(&index, "Speak::speak"), at(2));
        assert_eq!(reaching(&index, "<Dog as Speak>::speak"), at(3));
        assert_eq!(reaching(&index, "bark"), at(4));
        // a trait is reached by the fn that names it, and an impl block by nothing
        assert_eq!(reaching(&index, "Speak"), at(2));
        assert!(reaching(&index, "impl Speak for Dog").is_empty());
        // and a test isn't in its own reach
        assert!(reaching(&index, "tests::loud_doubles").is_empty());
    }

    /// A type a test uses is reached but not stepped through, and an impl's method calling
    /// nothing a trait's fn reaches is reached by no test through it
    #[test]
    fn a_type_is_reached_but_not_stepped_through() {
        let index = speak();
        let test = index.find("src/lib.rs", "tests::loud_doubles").unwrap();
        let reached: Vec<(String, u32)> = index
            .reach_of(test)
            .into_iter()
            .map(|(item, steps)| (index.items[item].item.name.clone(), steps))
            .collect();
        assert_eq!(
            reached,
            [
                ("loud".to_string(), 1),
                ("Dog".to_string(), 1),
                ("Speak::speak".to_string(), 2),
                ("Speak".to_string(), 2),
                ("<Dog as Speak>::speak".to_string(), 3),
                ("bark".to_string(), 4),
            ]
        );
        assert_eq!((index.reach().tests(), index.reach().pairs()), (1, 6));
    }

    /// The kept form names each test's items by file, sorted by name, and reads back into an
    /// index as the reach it was kept from, leaving out an item the index lacks
    #[test]
    fn the_kept_form_reads_back() {
        let index = speak();
        let kept = index.reach().kept(&index);
        assert_eq!(kept.len(), 1);
        assert_eq!(
            (kept[0].file.as_str(), kept[0].name.as_str()),
            ("src/lib.rs", "tests::loud_doubles")
        );
        let names: Vec<&str> = kept[0].reached["src/lib.rs"]
            .iter()
            .map(|(name, _)| name.as_str())
            .collect();
        assert_eq!(
            names,
            [
                "<Dog as Speak>::speak",
                "Dog",
                "Speak",
                "Speak::speak",
                "bark",
                "loud"
            ]
        );
        let read = Reach::from_kept(&index, &kept_at(kept.clone()));
        assert_eq!(read.kept(&index), kept);
        assert_eq!((read.kept_at(), index.reach().kept_at()), (Some(1), None));
        let bark = index.find("src/lib.rs", "bark").unwrap();
        assert_eq!(read.tests_of(bark), index.reach().tests_of(bark));
        // an item gone from the index, and a test it lacks, are left out
        let mut stray = kept.clone();
        stray[0]
            .reached
            .get_mut("src/lib.rs")
            .unwrap()
            .push(("gone".to_string(), 9));
        stray.push(TestReach {
            file: "src/lib.rs".to_string(),
            name: "tests::gone".to_string(),
            reached: BTreeMap::new(),
        });
        assert_eq!(Reach::from_kept(&index, &kept_at(stray)).kept(&index), kept);
    }
}
