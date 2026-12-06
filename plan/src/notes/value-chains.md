---
name: value-chains
type: recipe
description: How to run X12's value-chain spike (spikes/x12-values), which reads the facts a value's chain through calls needs beside C192's, draws and scores 192 units judged by hand, and prices the facts; about a minute all told
links:
- node:X12
- node:C210
- design/code-view.md#what-x12-found
- spikes/x12-values/src/main.rs
- spikes/x12-values/judged.toml
- code:crates/reef/src/outline/rust/edges.rs::sites
written:
  commit: 2587252147492104715aa8e86efcf74c02d453b2
  paths:
    spikes/x12-values/judged.toml: ec7242af01574d15b33b1d9831f0968a569d58ba
    spikes/x12-values/src/main.rs: 0d1e5fde713c05a4ccecbf727a410d758c19e2a3
  code:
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

**Why:** C210 scores its own facts on the same 192 judged units, as C192 scored on X10's sample.
**How to apply:** to score C210's chains, resolve each unit by its file, line and column (a unit's
`path`, `line`, `col` are the call's name, as `edges::sites` keys a site), take the param index
`self` first, and compare with `judged.toml`'s `<link>@<index>`. A truth past the units drawn
needs judging anew, by the rule at the head of `judged.toml`.
