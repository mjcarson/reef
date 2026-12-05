---
name: affected-replay
type: recipe
description: How to run C197's replay of this repo's last 100 commits (`the_last_100_commits_replayed`), what it needs and costs, and its figures at C197
links:
- node:C197
- design/code-ties.md#affected-as-built
- central/reef-service/tests/cli.rs
- crates/reef/src/test_run/affected.rs
- note:coverage-map
- note:reach-timing
- note:central-head-check
- code:central/reef-service/tests/cli.rs::the_last_100_commits_replayed
---
From `central/`: `reef test -p reef-service --test cli -- --ignored --nocapture the_last_100_commits_replayed`, with `C197_REPLAYS=<n>` for fewer commits (3 take under a minute). It clones this repo locally into the CLI suite's twin, beside symlinks to `../shoal` and `../glommio` so central's manifest resolves there, and at each first-parent commit checks it out detached and clean, ingests it, reads both workspaces' packages with `cargo metadata --offline`, asks reach at the parent for the commit's changed items, then maps `-p reef-api` with `reef test --map` into the twin's own target dir. It prints a `C197 replay <sha>:` line a commit and one `C197 replay:` summary, and fails if a test that ran a changed item, by the maps at the commit or its parent, wasn't chosen with reach and the parent's map.

**At C197 (2026-12-05, 5dfab76..aefcc7d, debug build):** 631 s; 35 of 100 commits changed an item a `reef-api` test ran (253 tests), none missed; reach alone missed 8, all serde tagging tests whose code a derive writes. Repo test fns chosen: median 26.4%, p90 70%, mean 34.5%; whole suite on 8 commits (7 `Cargo.lock`, 1 `crates/reef-draw/Cargo.toml`). `reef-api`'s tests: median 0, mean 11.7%.

**Why:** it needs cargo-nextest and the toolchain's llvm-tools, and a checkout of shoal and glommio beside reef, so it is ignored by default, and its instrumented build goes into the twin's target dir under `central/target/tmp`.
**How to apply:** check `df -h /` first (its builds add a few GB), rerun it after a change to how `--affected` reads changes or chooses tests (`crates/reef/src/test_run/affected.rs`), and say the figures in C197's `performance` and in `design/code-ties.md#affected-as-built`.
