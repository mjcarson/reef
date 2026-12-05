---
name: code-search-bench
type: recipe
description: How to run C206's code search bench (code-recall-at-5, code-search-p99-ms) over this repo at bd96cd5 and shoal at dbfb82e2; the first run embeds for ~45 min of CPU, cached by text hash, so time a second run on a quiet machine
links:
- node:C206
- note:code-search-models
- note:candle-malloc
- central/reef-service/examples/code_search_bench.rs
- spikes/x11-code/queries.toml
- code:central/reef-service/src/index/code.rs::ranked
- code:crates/reef/src/code.rs::code_files
- code:crates/reef/src/code.rs::read_blob
- code:central/reef-service/src/index/project.rs::Index::build_code
promote: true
written:
  commit: 9d277845150179bebf93c56d1e4aa6ca3fa696b9
  paths:
    central/reef-service/examples/code_search_bench.rs: c477f383a0201e5753b0401a6d4113b06bd6eb53
    spikes/x11-code/queries.toml: d7311045a59c2f65c447fd1d25dfdc64dc3e97bd
  code:
    code:central/reef-service/src/index/code.rs::ranked:
      name: ranked
      kind: fn
      sig: 9053b86bdf5948f1
      body: 8704dcca526f3ca1
    code:central/reef-service/src/index/project.rs::Index::build_code:
      name: Index::build_code
      kind: fn
      sig: 8d1b3b4101505af8
      body: 2c400beee48ceace
    code:crates/reef/src/code.rs::code_files:
      name: code_files
      kind: fn
      sig: 2673813f767855c0
      body: 6526a406e514c7b7
    code:crates/reef/src/code.rs::read_blob:
      name: read_blob
      kind: fn
      sig: 637ee552693ee3b1
      body: f9f5c01b4e395732
---
From `central/`: `cargo run --release -p reef-service --example code_search_bench` (both
projects), or `-- --project reef --rounds 20`. It needs bge-small in the Hugging Face cache (or
`--model DIR`) and shoal's checkout at `~/projects/shoal` (or `--shoal DIR`), holding commit
`dbfb82e2`.

- **What it reads:** each commit through reef's own ingest (`reef::code::code_files`,
  `read_blob`), each item made a document by `index::code::file_documents`, indexed by
  `Index::build_code`, ranked by `index::code::ranked` as the service ranks. It should count
  this repo as 12,488 items in 15,925 windows and shoal as 25,172 in 31,530, as X11's spike did;
  a different count means the walker or the documents changed.
- **The cache:** each item's vectors are appended to `central/target/bench/code-search/<project>.bin`
  by the hash of its text as each step of 256 windows is embedded, so a run killed partway keeps
  what it embedded. Embedding from nothing is about 15 min for this repo and 28 for shoal at
  ~17.5 windows a second on a Ryzen 9 9950X. Delete the files to embed again.
- **Time on a quiet machine.** The first run's latency figures share the CPU with its own
  embedding and whatever else builds. Run it a second time, with nothing else building, for
  `code-search-p99-ms`: that run embeds nothing and only reads and times.
- **What it prints:** each query's place in the fused top 10 and in BM25's, recall at 5 by
  project, by style and over all eighty (`code-recall-at-5`), and each project's forty queries
  embedded and ranked with snippets, three warm-up rounds then `--rounds` timed, p50 and p99
  pooled (`code-search-ms`, `code-search-shoal-ms`), with the query's embedding alone and BM25
  alone.

**C206's figures** (2026-12-05, a Ryzen 9 9950X): recall at 5 of 0.8625 fused against 0.750
for BM25 alone, query for query as X11's spike found; a search of this repo at p99 42.8 ms
(p50 33.4), shoal's 50.6 ms, its query's embedding 39.9 ms of it. Run 1 embedded both repos
from nothing in 15.2 and 30 minutes beside other builds; run 2 timed them with nothing else
running. X11's spike, timing its own fusion of the same vectors, had 38.6 ms for this repo.
