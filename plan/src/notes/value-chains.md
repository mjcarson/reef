---
name: value-chains
type: recipe
description: How to run X12's value-chain spike (spikes/x12-values), which reads the facts a value's chain through calls needs beside C192's, draws and scores 192 units judged by hand, and prices the facts; about a minute all told; and C210's scorer of its own steps on the same units
links:
- node:X12
- node:C210
- design/code-view.md#what-x12-found
- spikes/x12-values/src/main.rs
- spikes/x12-values/judged.toml
- code:crates/reef/src/outline/rust/edges.rs::sites
- code:central/reef-service/tests/x12_sample.rs::c210s_steps_meet_x12s_targets
written:
  commit: 616ce2a00bc3b64ac7f63c4e0f4cf761b82c7b96
  paths:
    spikes/x12-values/judged.toml: ec7242af01574d15b33b1d9831f0968a569d58ba
    spikes/x12-values/src/main.rs: 0d1e5fde713c05a4ccecbf727a410d758c19e2a3
  code:
    code:central/reef-service/tests/x12_sample.rs::c210s_steps_meet_x12s_targets:
      name: c210s_steps_meet_x12s_targets
      kind: fn
      sig: 871e5e351ca310f1
      body: cadecd88b852264a
    code:crates/reef/src/outline/rust/edges.rs::sites:
      name: sites
      kind: fn
      sig: e18cdd818f6e5e5a
      body: 5dddf6997d7b9208
---
From `spikes/x12-values`, a workspace of its own, after `cargo build --release`:

1. `x12-values stats --name reef --repo ../.. --rev 2587252` (and `--name shoal --repo
   ../../../shoal --rev dbfb82e2`) reads a repo through reef's own ingest path and prints its
   facts' counts, how many files didn't line up with C192's facts (0 on both at X12), and each
   stratum's size. About 3 and 6 s.
2. `x12-values peek --stratum <s>` prints a stratum's units with what the facts claim, for
   shaping the walk's rules. Shape before drawing, never after.
3. `x12-values sample ... --first 1` (shoal `--first 101`) draws six units a stratum, seed 12,
   into `runs/<repo>/sample.json` and the blind `sample.md`. The draw depends on the walk and the
   strata, so any change to either draws other units and `judged.toml` no longer holds for them.
4. `x12-values links --grep <text>` prints a repo's fn links holding some text, to name a truth
   past the 30 candidates a unit lists. `#2` in a link is the ingest's own numbering.
5. `x12-values score` reads `judged.toml` and writes `runs/score.md`, `score.json` and
   `disagreements.md` in a second.
6. `x12-values price` per repo (20 and 32 s) writes `runs/<repo>/price.md`, and
   `x12-values c204 --repo ../..` times C204's ten files at `7a66983`.

`reef test --release` runs its tests (`tests/values.rs`, `tests/chains.rs`).

**C210's own scorer** is `central/reef-service/tests/x12_sample.rs`: from `central/`, `reef test -p
reef-service --release --test x12_sample -- --ignored`, about 7 s once built, shoal's clone at
`../shoal` or `REEF_X12_SHOAL`. It reads each commit as an ingest does (`read_blob`, the edges
with no cache), indexes it as the service does, asks the service's `Chains::steps_held` at each
unit's call and slot, and writes `spikes/x12-values/runs/c210.md`.

- **A unit's binding is the read of its name in its slot,** which the walk told its local by
  scope. A `match` binds a name once per arm, every arm's on the match's own line, so finding it
  by name and line picks the wrong arm's.
- **A unit is lost if its file is past what a blob keeps.** 12 of shoal's units are in
  `shoal/tests/cluster_fixture.rs` (1.74 MB), so C210 raised `CODE_TEXT_MAX` to 2 MiB. The test
  asserts every unit's file is read.

**Why:** C210 scores its own facts on the same 192 judged units, as C192 scored on X10's sample.
**How to apply:** to score a change to the walk or the steps, rerun the test and compare
`runs/c210.md`'s tables. A truth past the units drawn needs judging anew, by the rule at the
head of `judged.toml`.
