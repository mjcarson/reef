---
name: scip-rustdoc-edges
type: finding
description: rust-analyzer's SCIP symbols are per package (test files' same-named fns collide) and miss cfg-gated code; rustdoc's JSON keeps no private `use`, lists no impl in its module and never sees tests
links:
- node:X10
- design/code-ties.md#the-code-graph
- spikes/x10-edges
promote: true
---
What X10 (`spikes/x10-edges`) found reading call edges out of the two tools, worth knowing
before either is used for code edges again:

- **SCIP's symbols name a package, not a target.** Each of a package's `tests/*.rs` is its own
  crate, yet `fn work()` in `tests/cli.rs` and in `tests/hooks.rs` are one symbol
  (`rust-analyzer cargo reef-service 0.1.0 work().`) defined twice: 1,487 such symbols in reef's
  indexes, logged as "Duplicate symbol". Keep every definition of a symbol and prefer the one in
  the reference's own document.
- **SCIP sees only what rust-analyzer analyzed:** no occurrences in code behind a feature it
  didn't turn on (reef-app's `#[server]` fns), in crates outside the workspace
  (`shoal-spike-erasure`), and a `cfg`-gated twin resolves to the gate it took (`dom.rs`'s
  `web` and `server` modules). It never gave a wrong edge on X10's sample, only none.
- **A workspace's path deps must sit where its manifests say.** Cloning reef alone breaks
  central's `cargo metadata` (shoal, then glommio beside it), and rust-analyzer falls back to
  `--no-deps` quietly. shoal's `[patch.crates-io]` names forks of openraft and base2histogram
  that aren't on this machine, so its own workspace won't load until the patch is dropped.
- **rustdoc's JSON (format 61) keeps no private `use`,** so it can't resolve a file's imports;
  **lists no impl among its module's items,** so a method's module is found by its span; never
  reads a fn's body; and never sees `cfg(test)` code or `tests/`. Its `provided_trait_methods`
  names every fn the trait gives a body, overridden or not.

**Why it matters:** X10 chose the parse for M20's edges, so these are what a later swap to
either tool would trip on. **How to apply:** read `spikes/x10-edges/src/scip.rs` and
`src/rustdoc.rs` for the workarounds, and the design page's *What X10 found* for the figures.
