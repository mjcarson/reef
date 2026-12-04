---
name: reach-timing
type: recipe
description: How C195 sized and timed keeping this repo's tests' reach (`this_repos_reach_is_kept_timed`), and the figures at C194
links:
- node:C195
- node:C197
- note:reach-after-ingest
- central/reef-service/tests/cli.rs
- design/code-ties.md#reach-as-built
- code:central/reef-service/tests/cli.rs::this_repos_reach_is_kept_timed
---
From `central/`: `reef test --release -p reef-service --test cli -- --ignored --nocapture this_repos_reach_is_kept_timed`. It clones this repo at HEAD (`git clone --local`, so the ingest's `reef/code` cache stays out of the checkout's git dir), ingests it whole into the CLI suite's memory twin, waits on `reach_settled`, and prints one `C195 reach:` line: test fns, items reached in all with median, p90 and max, the kept rows and their bytes, and the ingest's, the keep's and the read-back's ms. A release build takes a few minutes and some GB; a debug one runs it in about 10 s.

**At C194 (2026-12-04, ba936c9):** 1,161 test fns, 686,367 items reached (median 32, p90 3,462, max 3,725), 1,162 rows of 14.9 MB; release: whole ingest 1,884 ms, keep 241 ms after it, read back 32 ms; debug: 7.8 s, 1.9 s and 277 ms. X10's call sites alone had estimated 285k pairs and 7 MB.

**Why:** reef-serve installs no tracing subscriber, so `keep_reach`'s `info!` line prints nowhere on a scratch serve, and the panel is served only by the app.
**How to apply:** rerun it after a change to the walk (`Index::reach_of`) or the kept form, and say the figures in the node and in `design/code-ties.md#reach-as-built`.
