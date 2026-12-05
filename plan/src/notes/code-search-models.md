---
name: code-search-models
type: recipe
description: How to run X11's code-search spike (spikes/x11-code), which ranks BM25 and models over this repo's and shoal's items on 80 judged queries and prices each model; about 3.5 h of CPU, its caches in corpus/ and vectors/
links:
- node:X11
- node:C206
- note:candle-malloc
- note:jina-code-qk-post-norm
- spikes/x11-code/src/main.rs
- design/code-view.md#what-x11-found
- code:spikes/x11-code/src/model.rs::ModelName
written:
  commit: b2cf648313216822b649d24015de85ac78f19d60
  paths:
    spikes/x11-code/src/main.rs: dbd34020aafbff43eedc96e26461390f911be067
  code:
    code:spikes/x11-code/src/model.rs::ModelName:
      name: ModelName
      kind: enum
      sig: f9e4576c9d2675de
      body: f9e4576c9d2675de
---
From `spikes/x11-code`, a workspace of its own, after `cargo build --release`:
1. `x11-code corpus --project reef --repo ../.. --rev bd96cd5` and `--project shoal --repo
   ../../../shoal --rev dbfb82e2` read every item through reef's ingest into
   `corpus/<project>.json`.
2. `x11-code check` refuses any query in `queries.toml` naming an item the corpus lacks. Run it
   after changing the corpus's commit, since an answer may have moved or been renamed.
3. `x11-code embed --project <p> --model <bge-small|coderank|jina-code>` caches every window's
   vector in `vectors/<p>-<m>.{f32,json}`, with its commit, run time and peak memory. This is
   the cost: on this machine (2026-12-05) reef took 15, 25 and 28 minutes and shoal 28, 47 and
   54, about 3.3 hours for all six. Run them one at a time with nothing else heavy, since the
   run time is a figure.
4. `x11-code rank` writes `runs/rank.md` and `rank.json` in about 14 s. It refuses vectors
   whose commit or item count differs from the corpus's.
5. `x11-code bench --project <p> --model <m>` writes `runs/bench-<p>-<m>.json` in 2 to 4
   minutes each: the rate on 512 seeded windows, and each query's embedding and search p50 and
   p99.

The models are fetched to `~/.cache/huggingface` on first use: 128, 522 and 309 MiB. The
vectors take 355 MiB in all. `reef test --release -- --ignored` runs each model's smoke test,
jina-code's against its model card.

**Why:** the embedding runs are hours long, and the queries' answers are links at a pinned
commit, so a rerun at another commit needs `check` first.
**How to apply:** rerun it to judge another model for code search: add it to `ModelName`,
`embed` both repos, then `rank` and `bench`, and compare against the figures in
`design/code-view.md#what-x11-found`.
