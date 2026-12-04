---
name: coverage-map
type: recipe
description: How to run `reef test --map` and C196's map tests, what they need (nextest, the toolchain's llvm-tools), where their files go, and how an older central answers
links:
- node:C196
- node:C197
- design/code-ties.md#coverage-as-built
- crates/reef/src/test_run/map.rs
- central/reef-service/tests/test_runs.rs
- note:central-tests-from-central
- code:central/reef-service/tests/test_runs.rs::the_map_is_kept
- code:central/reef-service/tests/test_runs.rs::with_no_llvm_tools_the_map_runs_nothing
- code:central/reef-service/tests/test_runs.rs::test_runs_record_their_commit
- code:central/reef-service/tests/common/code_cases.rs::coverage_is_kept_for_a_commit_and_let_go
---
`reef test --map [ARGS]` runs `cargo nextest run [ARGS]` under coverage and keeps each test's items at HEAD in central reef. It needs cargo-nextest and the toolchain's llvm-tools: `rustup component add llvm-tools` puts `llvm-profdata` and `llvm-cov` in `$(rustc --print sysroot)/lib/rustlib/<host>/bin`, the only place it looks, since their LLVM must be rustc's. Without them it says so and runs nothing.

- **Its files** go under `<target>/reef-map/`: the instrumented build in `target/` (2.4 GB for the CLI crate's lib alone), the two scripts in `bin/`, each run's profiles in `profiles/<run>/`, removed as the run ends. Delete `reef-map/target` like any build cache when the disk is short.
- **Its tests**, from `central/`: `reef test -p reef-service --test test_runs -- --include-ignored map commit` runs `the_map_is_kept` (ignored without nextest and llvm-tools), `with_no_llvm_tools_the_map_runs_nothing` and `test_runs_record_their_commit`; the store's case is `coverage_is_kept_for_a_commit_and_let_go` (`--features embedded --test store` for shoal's). The scripts and the placing are `crates/reef/src/test_run/map.rs`'s unit tests.
- **A live try** from the repo's root: `target/debug/reef test --map -p reef-api` (102 tests, 419 items, about 1 s warm at C196). A central older than C196 answers the map's `PUT` with a bare 405; `--map` then says the service keeps no maps and names what it made, so the try still shows the counts.

**Why:** the map's tools and files are outside cargo's usual ones, and its full test is ignored where they're missing, so a session can miss that it never ran.
**How to apply:** install llvm-tools before running C196's or C197's map tests, pass `--include-ignored`, and check `df -h /` before mapping a big crate.
