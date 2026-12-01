# X7: search over a project's text, priced

M18's index ([`design/knowledge.md#the-index`](../../plan/src/design/knowledge.md#the-index),
node C170) is
reef-serve's own, in memory, one per project, since shoal can't search text. X7 asks which engine
should hold it: an in-house BM25 over an inverted index, or tantivy in RAM. It prices both on
build time, query latency, update latency, memory, compile cost and ranking, over reef/central and
shoal/scans, and prices grep (C172) over the same text. It also sets the targets C170
(`index-build-ms`) and C171 (`search-ms`) are held to.

It is a workspace of its own on stable, which reef's root workspace excludes.

## What it indexes

`x7-search fetch` reads a project from central reef through the CLI's own client and config:
each plan's nodes with their bodies, its own pages, and each node's session decisions. It turns
them into the documents the design names, each `{link, kind, title, description, body}`:

| Document | Link | Title | Description | Body |
|---|---|---|---|---|
| A node | `node:C170` | its id and title | its why, what and details | its body, criteria and own design choices |
| A page section, a heading each | `design/store.md#ranks` | the heading | the headings above it | its text, to the next heading |
| A *Design choices* bullet | `design/knowledge.md#design-choices-5:2` | its bold lead | the headings above it | the bullet |
| A session decision | `node:C70#decision-1` | a plan's first heading, or its questions | what came of it | the plan, or the questions and their choices |
| A note | `note:rustfmt-scope` | its name | its description | its body |

Anchors are mdbook's, from `reef_render::markdown::heading_spans`, which `reef check` resolves
links by. A *Design choices* section's bullets are documents of their own, each numbered after
its section's anchor (`:2`); the section is a document only of the text outside them, such as
choices written as prose, as 97 of shoal's are. A book's `SUMMARY.md` is left out. reef keeps no
notes yet (C167), so `--notes` reads Claude Code memory files in their place: reef's are this
repo's auto-memory, 20 files.

| Corpus | Nodes | Sections | Choices | Decisions | Notes | All | Text |
|---|---:|---:|---:|---:|---:|---:|---:|
| reef/central | 203 | 115 | 508 | 112 | 20 | 958 | 1.4 MiB |
| shoal/scans | 367 | 9,370 | 543 | 46 | 0 | 10,326 | 16.8 MiB |

reef's 203 nodes are the 184 `reef plan ls --long` counts and its 19 groups; its 115 sections and
68 *Design choices* headings, every one of them bullets, are the 183 headings of its pages.
shoal's pages hold 180 *Design choices* headings: 88 of bullets, 92 of prose alone.

## The two engines

Both share everything but the engine, so what differs is the engine alone.

- **One analyzer** (`src/analyze.rs`): split on every character that isn't alphanumeric,
  lowercase, English Snowball. tantivy 0.27's `Stemmer` wraps `frostem` (Snowball's current
  stemmers), not `rust-stemmers` as earlier versions did, so the analyzer uses `frostem` too.
  tantivy is given it as a registered tokenizer.
- **One scoring:** BM25 with k1 1.2 and b 0.75 and tantivy's idf, per field (title, description,
  body, each with its own document frequencies and average length), boosted 3, 2 and 1 and
  summed over the query's terms and the fields holding them. That is what tantivy scores for the
  query its `QueryParser` builds from plain words over boosted fields: a `BooleanQuery` of
  `Should` clauses, a `BoostQuery` around a `TermQuery` for each term and field. The spike builds
  that query by hand from the shared analyzer's terms, since `QueryParser` would read a word that
  splits into several terms (`x7-search`, `what's`) as a phrase and its syntax as operators.
- **In-house** (`src/inhouse.rs`): a postings map per field, `(doc, tf)` sorted by doc, exact field
  lengths, a dense score array per query and a heap for the top 10. A replace takes the old
  document's postings out (its slot tombstoned) and adds the new one at the end, so its
  statistics stay exact. It keeps each document's text, for grep.
- **tantivy** (`src/tantivy_engine.rs`): `Index::create_in_ram`, `link` a raw stored field, the
  text fields indexed with frequencies (no positions, as in-house keeps none) and stored, one
  writer thread with a 50 MB budget, a reader reloaded by hand. A replace is `delete_term(link)`,
  an add, a commit and a reload. A hit's link is read from its doc store; grep reads every
  document back from it. tantivy rounds a field's length above 40 terms to one of 256 steps,
  which in-house doesn't, so their scores part a little on long fields.

`tests/engines.rs` checks both rank a small corpus in the same order with scores within 1e-3, a
replaced document is found by its new text alone on both, both grep the same lines, and a page
splits into sections and bullets under mdbook's anchors.

## Running it

```sh
cargo build --release
./target/release/x7-search fetch --project reef --notes ~/.claude/projects/-home-mcarson-projects-reef/memory
./target/release/x7-search fetch --project shoal
./target/release/x7-search bench --corpus corpus/reef.json --out runs/bench-reef.json
./target/release/x7-search bench --corpus corpus/shoal.json --sweep 1,4,16 --out runs/bench-shoal.json
./target/release/x7-search rank            # writes runs/rank.md
./compile.sh
reef test                                  # the engines' tests, followed by central reef
```

`corpus/` is ignored, since decisions hold session text; `fetch` writes it again. The bench's
JSON and `runs/rank.md` hold only figures, links and query text.

- **build**: the whole project's index, from documents already in memory.
- **search**: each of the 20 queries alone, top 10 with each hit's link, pooled over the rounds
  for p50 and p99. Every query runs on both corpora.
- **update**: one node's document replaced with a new word in its body, then the search that must
  find it first.
- **grep**: each of six patterns (two literals, two `-i`, two regexes, in `queries.toml`) over
  every line of every document, as `reef grep` would; the time is a pattern's, averaged over the
  six. Both engines must match the same lines.
- **memory**: the live heap a build adds, by a counting global allocator, the writer kept.
- **sweep**: build, memory and search over shoal's corpus copied ×1, ×4 and ×16, each copy's
  links its own.

Each is 3 warm-up rounds then 10 timed, `[median, lo, hi]` over the rounds unless it says p50 or
p99.

## The figures

On a Ryzen 9 9950X (16 cores, 32 threads) with 59 GiB of RAM, release builds by nightly rustc
1.100 with `-C target-cpu=native`, tantivy 0.27.0. The JSON is in `runs/bench-reef.json` and
`runs/bench-shoal.json`.

| | reef/central, tantivy | In-house | shoal/scans, tantivy | In-house |
|---|---:|---:|---:|---:|
| Build, ms | 45.0 [43.9, 47.6] | 35.8 [35.7, 37.3] | 465 [460, 468] | 393 [390, 397] |
| A query's p50, ms | 0.120 | 0.0079 | 0.393 | 0.056 |
| A query's p99, ms | 0.200 | 0.0125 | 0.892 | 0.089 |
| One node replaced until found, ms | 1.22 [1.21, 1.60] | 0.030 [0.030, 0.032] | 1.19 [1.18, 1.24] | 0.013 [0.012, 0.014] |
| One grep pattern, ms | 1.87 [1.86, 1.88] | 1.04 [1.03, 1.04] | 20.4 [20.3, 20.5] | 11.4 [11.4, 11.7] |
| Memory, MiB | 3.53 | 3.61 | 13.5 | 34.3 |

The sweep, over shoal's corpus copied over:

| Copies | Documents | Build, ms: tantivy | In-house | Memory, MiB: tantivy | In-house | p50 / p99, ms: tantivy | In-house |
|---:|---:|---:|---:|---:|---:|---:|---:|
| ×1 | 10,326 | 467 | 392 | 13.5 | 34.3 | 0.366 / 0.884 | 0.056 / 0.090 |
| ×4 | 41,304 | 1,826 | 1,593 | 45.8 | 132.9 | 1.018 / 2.824 | 0.207 / 0.343 |
| ×16 | 165,216 | 7,322 | 6,298 | 175.3 | 528.3 | 3.310 / 10.015 | 0.838 / 1.403 |

`./compile.sh`, three cold release builds of each:

| | tantivy | In-house |
|---|---:|---:|
| Cold release build, s | 17.5 [17.4, 17.5] | 4.8 [4.7, 4.8] |
| Release binary, MiB | 11.40 | 4.14 |

tantivy adds 102 packages to the in-house build, 38 of them new to central's lockfile: bitpacking,
bon, bon-macros, census, datasketches, downcast-rs, erased-serde, fastdivide, fs4, htmlescape,
levenshtein_automata, lz4_flex, measure_time, murmurhash32, oneshot, ordered-float, ownedbytes,
prettyplease, rayon, rayon-core, serde-tuple-vec-map, tantivy and its eight crates, typeid,
typetag, typetag-impl, unwrap-infallible, utf8-ranges, zstd, zstd-safe and zstd-sys, which builds
zstd's C.

## Ranking

[`runs/rank.md`](runs/rank.md) places each query's answer on both engines. Overall:

| Engine | MRR@10 | hits@1 | hits@5 |
|---|---:|---:|---:|
| tantivy | 0.442 | 6/20 | 11/20 |
| In-house BM25 | 0.419 | 5/20 | 11/20 |

## What it found

- **Ranking is the same.** Both score the same BM25 over the same terms. They differ only where
  tantivy rounds a field's length above 40 terms to one of 256 steps: one query swapped its top
  two (16: the node over a resolved page's *Evidence*), and tantivy placed three others one
  lower, 8th to 10th.
- **Most misses found the answer's neighbour:** its node (X3 for *What X3 found*, F148 for its
  own design choice), or another page on the same subject (LIMIT across shards, a small read's
  tail). One miss (C118, "how does the CLI keep up when central reef is upgraded") found nothing
  near it. Text ranking can't tell the neighbours apart; X8 asks whether embeddings can.
- **The in-house index is faster at everything it does.** A query is 4 to 15 times faster: its
  postings are hash lookups and a dense score array, where tantivy builds a weight per term and
  field, walks its postings through its scorers, and reads each hit's link back from its doc
  store. An update is 40 to 90 times faster, since tantivy's is a commit and a reader reload of
  about 1.2 ms at any size. A build is about 1.2 times faster. Grep is 1.8 times faster over the
  in-house index's plain text than over tantivy's doc store, decompressed for each grep.
- **tantivy holds less memory.** It compresses its postings and its store. The in-house index
  keeps plain postings and every document's text for grep: 2.5 times tantivy's memory on shoal,
  and 3 times at ×16.
- **tantivy costs 12.7 s more of a cold build, 7.3 MiB more binary and 38 new crates.**
- **The choice: in-house.** Fixed before the runs: if ranking is equal within 0.05 MRR, the
  cheaper engine wins on compile cost, memory and update latency, provided its query p99 on
  shoal ×16 stays under 10 ms. The two are 0.023 apart. The in-house index wins compile cost and
  update latency, and every timing besides, and its p99 on shoal ×16 is 1.4 ms, where tantivy's
  is 10.0 ms. So C171 writes its own snippets, from the analyzer's term ranges.
- **Targets:** C170 builds reef/central's index within 100 ms (`index-build-ms`), about 3 times
  the in-house median of 36 ms. C171 answers a query over it within 0.02 ms (`search-ms`), the
  index's own top 10 in process, about 2.5 times its p50 of 0.008 ms.
