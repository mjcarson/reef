# X9: which code changes stale a doc

M20 ties sections of notes and pages to Rust items, and flags a section when its item changes
([`design/code-ties.md#fingerprints`](../../plan/src/design/code-ties.md#fingerprints), node X9).
C177 flags a note on any change to a file it links, which buries the changes that matter. X9
counts how often each kind of change would flag this repo's ties: a change to the item's file, to
its tokens, or to its signature. It judges a sample of those flags by hand and fixes the
fingerprints C186 keeps.

It is a workspace of its own on stable, which reef's root workspace excludes. It reads items with
the outline's tree-sitter and tree-sitter-rust versions, and reads git by shelling out.

## The ties

Ties don't exist yet, so they were written by hand, in `ties.toml`.

`x9-ties candidates` reads every backticked name and every `.rs` link in three sets of docs:
`plan/src/design` (the plan's design pages, as exported), `plan/src/notes` and
`docs/src/internals`. It resolves each one against HEAD's items in `crates/`, `central/` and
`xtask/`:

- A path, or a directory with a `mod.rs` or `lib.rs`, resolves to the file's module, when its
  ending is unique.
- A Rust path resolves to the one item whose crate path ends with it, or whose crate it names
  with modules between, as a re-export does.
- `Edited::Promoted` resolves to its enum when no item has that path.
- A bare name counts only if it looks like code: CamelCase, ALL_CAPS, snake_case with an
  underscore, or written as a call.

It writes `runs/candidates.toml`, the names it couldn't resolve to `runs/unresolved.txt`, and
the ambiguous names, with the items each could be, as comments.

| Mentions | Not code | Unresolved | Ambiguous | Candidate ties |
|---:|---:|---:|---:|---:|
| 3,396 | 2,104 | 671 | 66 | 479 |

Each candidate was then read in its section, by hand:

- 14 were dropped, each listed with its reason at the end of `ties.toml`: a CLI verb or a JSON
  field that shares a fn's name, or a file named only as an example.
- 43 ties were settled from ambiguous names, where the section says which item it means.
- 152 were marked `body = true`, where the section says how the item works rather than how it is
  called. Most of `docs/src/internals`' bullets do.
- 18 were marked `member`, where the section names one variant or field of a type.

That gives **508 ties in 83 sections**: 210 fns, 194 structs, 46 enums, 35 files, 16 constants
and the rest.

## The replay

`x9-ties replay` walks the 211 commits from HEAD (`1eff148`) back to the root by first parents.
The history has no merges, and each commit is one whole node. Each tie starts at its item at
HEAD and follows it back. It follows git's renames of the file, and a move of the item to
another place that the commit changed. A move is found by the same body fingerprint, or failing
that by the one item of the same kind and name. Where nothing on the parent's side is the item,
it was born there, and the tie stops.

At each of the 210 commits with a parent, and for each tie whose item the parent holds (52,104
tie-commits), the commit lands in one bin:

| Bin | What changed | Events | Per 100 commits |
|---|---|---:|---:|
| F | the item's file, not its tokens | 3,430 | 1,633 |
| T | its tokens, not its signature | 551 | 262 |
| S | its signature | 603 | 287 |
| M | where it is: moved, renamed, or its file renamed | 16 | 7.6 |

Fingerprints hash tree-sitter's leaves, each one's kind and text, with comments and doc comments
dropped:

- **body**: every token of the item.
- **signature**, as the design has it:
  - a fn: everything but its block
  - a type, constant or macro: its whole definition
  - a trait or an impl: its header and its members' signatures
  - a module (a file or an inline one): its public items' signatures, its `pub use` lines, and
    each impl's header with its public members
- **variants** measured beside the signature:
  - `sig+attrs`: the outer attributes too
  - `sig-pub`: a struct's private fields left out
  - `decl`: a constant's value left out
  - each variant's and named field's own hash, for a tie that names one

`runs/replay.json` keeps every event. `runs/replay.md` counts the flags per trigger, per tie and
per section, by item kind.

## The judging

`x9-ties sample` draws flags with a seeded generator (seed 9), at most 2 from a tie in any draw:

- 15 from each bin
- 1 from the attributes' margin: every flag the attributes alone raised
- 10 more from each stratum the first draws split too finely
- 15 more from F
- 8 from the private fields' margin

`runs/sample.md` shows each flag with:

- its section
- the commit's subject
- the item's diff
- for F, the file's other items that changed

Each was judged in `judged.toml` (124 flags, a reason each) by one rule.

- **Needed:** the commit changed or introduced something the tie's section says about its item,
  so a section written just before the commit would have needed an edit. A section runs from its
  heading to the next one, as the design has it. So a fact stated anywhere in it counts.
- **Not needed:** nothing the section says about the item changed. That covers a reformat, a
  comment, a sibling item, a variant or field the section doesn't speak of, and an inner detail
  it never mentions.

The ties were written at HEAD and replayed into the past. So a needed flag is often the commit
that brought in what the section now says, such as the variant it names or the check it
describes. In use, a section is stamped after its code. Such a flag then stands for a section
written ahead of its code, as a design page is, or one whose code later moves on.

## Results

`x9-ties score` weighs each stratum's judged rate by its size. `runs/score.md` has the 95%
Wilson intervals.

| Stratum | Flags | Judged | Needed | Rate |
|---|---:|---:|---:|---:|
| F: the file alone | 3,430 | 30 | 1 | 3% |
| T on a tie that watches the signature | 379 | 10 | 0 | 0% |
| T on a tie that watches the body | 172 | 15 | 11 | 73% |
| S on a type or constant, still flagged by the changes below | 184 | 14 | 4 | 29% |
| S on a type or constant, no longer flagged | 175 | 15 | 1 | 7% |
| S on a fn, file or trait | 244 | 16 | 5 | 31% |
| M | 16 | 15 | 9 | 60% |
| A struct's private fields alone (a margin of S) | 56 | 8 | 0 | 0% |
| The attributes alone (a margin of F and T) | 1 | 1 | 0 | 0% |

| Trigger | Tie flags per 100 commits | Section flags per 100 | Precision | Recall |
|---|---:|---:|---:|---:|
| file (C177) | 2,190 | 755 | 8% | 100% |
| tokens | 557 | 362 | 24% | 71% |
| signature | 295 | 206 | 24% | 38% |
| default: the signature, the body where asked | 377 | 247 | 35% | 71% |
| default, with members, constants' values and private fields out | 267 | 180 | 47% | 68% |

Recall is of the needed flags the file trigger raises.

- **The file is noise.** Three of every four file flags left the item's tokens alone, and 1 of
  30 judged was needed. In that one, `NoteEdit` had become the body of a new route that another
  file added, and only its doc comment moved.
- **A body change matters only where the section says how the item works.** It was needed 11
  times of 15 on a `body` tie, and 0 of 10 elsewhere.
- **A type's whole definition flags too widely.** Three things raised most of the 359 flags on
  types and constants:
  - **Pins whose value is their purpose.** `SCHEMA_ID` and `TABLES` moved 114 times, and 0 of 7
    judged were needed.
  - **A variant or field the section doesn't name.** `Edited` drew 50 flags as variants were
    added, beside the one its section names. 1 of 8 was needed, and that one added the variant
    the section names.
  - **Private fields.** They drew 56 flags, and 0 of 8 were needed.

  The proposed fingerprints drop those. They lose one needed flag in the sample (`Proposal`
  gained a `docs` field its section speaks of, though the tie named `project_pages`), and 3
  points of recall.
- **Attributes count for nothing either way.** They add one flag in 210 commits.
- **Moves are rare and worth a flag.** There were 16, and 9 of 15 were needed: 418343e moved the
  API's types into reef-api, and `Store::shared` became `Service::shared`. 10 were found by body
  fingerprint and 4 were a file renamed with the item unchanged. 2 had a new body as well as a new
  name, and were found only by kind and name.
- **Big sections draw the flags.** Under the default, four of `docs/src/internals`' sections
  drew 195 of the 519 flagged sections:
  - the central workspace's: its crates' public modules
  - the JSON API's: 114 ties in one route table
  - the service's
  - the store's

## Running it

```sh
cargo build --release
./target/release/x9-ties candidates   # runs/candidates.toml, runs/unresolved.txt
./target/release/x9-ties replay --rev 1eff148   # runs/replay.json, runs/replay.md
./target/release/x9-ties sample       # runs/sample.json, runs/sample.md
./target/release/x9-ties score        # runs/score.md, from judged.toml
```

`--repo` names the repo, `../..` by default, and `--out` the runs' directory. The replay takes
about 9 s. Its `runs/replay.json`, 2 MiB, isn't committed. `--rev 1eff148` writes it as it was
judged, so `sample` draws the same flags and `score` matches `judged.toml`. A replay from a later
HEAD draws other flags. The tests (`tests/fingerprint.rs`) check:

- what moves each fingerprint
- how items are named
- how paths resolve

Run them from the repo's root with `reef test --manifest-path spikes/x9-ties/Cargo.toml`.
