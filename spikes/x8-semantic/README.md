# X8: semantic search, tried

C171 ranks a project's knowledge by an in-house BM25, which X7 chose over tantivy
([`design/knowledge.md#what-x7-found`](../../plan/src/design/knowledge.md#what-x7-found)). X7's
misses mostly found the answer's neighbour, which text ranking can't tell apart. X8 asks whether
embeddings, or embeddings fused with BM25, find what agents ask enough better to be worth a
model and its memory in reef-serve. It measures recall at 5 for BM25, three models and three
hybrids on the same sixty queries, and prices each model: embedding a corpus, a query, an
update, its memory and its compile cost.

It is a workspace of its own, like the other spikes, which reef's root workspace excludes, and
it depends on X7's spike for its corpora, documents and BM25.

## What it searches

X7's corpora, as `x7-search fetch` wrote them on 2026-12-01 (`spikes/x7-search/corpus`, ignored
by git): reef/central's 958 documents and shoal/scans' 10,326, each a node, a page section, a
*Design choices* bullet, a session decision or a note (Claude Code memories standing in for
reef's notes). They are read as they are, not fetched again, so X7's answers' anchors still
resolve and BM25 here is X7's to the figure.

## The engines

- **BM25**: X7's in-house index (`x7_search::inhouse::InHouse`), as C171 ranks: BM25 with k1
  1.2 and b 0.75 over title, description and body boosted 3, 2 and 1, English Snowball.
- **Three models**, each giving an L2-normalised vector for each text (`src/model.rs`):
  - `potion`: model2vec's static `minishlab/potion-retrieval-32M`, a 512-dimension vector for
    each token of its vocabulary averaged over a text's tokens, run by `model2vec-rs`. No network
    runs, so it is the cheap end.
  - `bge-small`: `BAAI/bge-small-en-v1.5`, a 33M-parameter BERT encoder, 384 dimensions, run on
    candle on the CPU, pooled by its `[CLS]` token, a query led by bge's retrieval instruction.
  - `bge-base`: `BAAI/bge-base-en-v1.5`, 109M parameters and 768 dimensions, run the same way.
- **Windows** (`src/chunk.rs`): bge reads at most 512 wordpieces, so a document is cut into
  windows of at most 510 by bge's tokenizer, each after the first led by the document's title,
  and a document scores by its best window. Every model embeds the same windows.
- **Search** (`src/vectors.rs`): a brute-force cosine over every window's vector, best window
  per document, top 10. At these sizes no approximate index is needed.
- **Hybrids** (`src/hybrid.rs`): BM25's top 100 and one model's top 100 fused by Reciprocal Rank
  Fusion with k 60, the paper's, so no score has to be put on another's scale.

The crates build no C or C++ but ring, which rustls brings in for hf-hub's downloads and
central's lockfile holds already: candle 0.11 (which brings tokenizers 0.23 itself), tokenizers
0.21 with `fancy-regex` rather than oniguruma's C (model2vec's version), hf-hub 0.4 over ureq
and rustls, and model2vec-rs 0.5 without its default `onig`. Weights are read from the Hugging
Face cache, `~/.cache/huggingface`, downloaded there the first time.

**glibc's malloc is tuned for bge** (`tune_malloc` in `src/main.rs`). candle allocates every
op's output anew, and glibc maps a request past its threshold on its own and unmaps it when
freed. So bge spent 38% of its time in the kernel, faulting in about 75 million pages over 128
windows (`examples/batch.rs`). A 32 MiB mmap threshold, a heap kept rather than trimmed and one
arena cut that to 126 thousand, and bge-small ran 1.7 times faster. Batch size hardly mattered:
1 to 32 windows a pass were within 25% of each other, 4 fastest tuned. One arena slows the
tokenizer's threads tenfold, so potion's runs keep glibc's own settings.

## The queries

`queries.toml` holds sixty, each with the one document that answers it:

- **X7's twenty**, copied verbatim, written from answers picked by hand, each a question.
- **X8's forty**, written from documents `x8-semantic draw --seed 8` drew at random
  (`runs/drawn.md`): twenty of each project, as many of each kind as divide them evenly, of at
  least 200 characters, none an X7 answer. Each asks what an agent would when it needs that
  document, in its own words, neither copying nor avoiding its title. Their styles alternate: a
  whole question, then a short phrase as an agent types into `mcp__reef__search`. One draw, a
  page's list of links no agent would search for, was replaced by its kind's first spare.

The queries were committed (7536c0a) before any engine ranked them.

## Running it

```sh
cargo build --release
./target/release/x8-semantic draw --seed 8                 # writes runs/drawn.md
for p in reef shoal; do for m in potion bge-small bge-base; do
  ./target/release/x8-semantic embed --project $p --model $m   # caches vectors/<p>-<m>.*
done; done
./target/release/x8-semantic rank                          # writes runs/rank.md and rank.json
./target/release/x8-semantic bench --project reef --model bge-small
./target/release/x8-semantic bench --project shoal --model bge-small --build-rounds 0
./compile.sh
reef test                                                  # the unit tests
reef test -- --include-ignored                             # and each model's smoke test
```

`vectors/` is ignored, since it is made from the corpora, which hold session text.

## The figures

On a Ryzen 9 9950X (16 cores, 32 threads) with 59 GiB of RAM, release builds by nightly rustc
1.100 with `-C target-cpu=native`, the CPU alone. The JSON is in `runs/bench-<project>-<model>.json`.

- **Embedding a corpus** is the whole of it cut into windows and embedded: reef's is three
  rounds, `[median, lo, hi]`. shoal's is the one run that cached its vectors, since bge-base's
  took 37 minutes. Under bge's malloc tuning the cutting itself took 16 s of shoal's, where
  potion's took 1.5 s.
- **A query** is each of the project's thirty queries alone, three warm-up rounds then ten,
  p50 and p99 pooled: BM25's top 10, the model's (the query embedded, then a scan of every
  window), and the hybrid's (BM25's top 100, the model's top 100, fused into a top 10).
- **An update** is the corpus's node of median length given a new line, cut, embedded and
  replaced, then searched for by its title: three warm-up rounds then ten.
- **Memory** is the live heap the loaded model adds, by a counting allocator, and its vectors as
  f32. The peak resident set is the whole process's at the end of a corpus's embedding.

| | potion | bge-small | bge-base |
|---|---:|---:|---:|
| Dimensions | 512 | 384 | 768 |
| Weights on disk, MiB | 124.6 | 128.0 | 418.3 |
| The loaded model's heap, MiB | 134.0 | 131.3 | 420.0 |
| reef/central's 1,527 windows embedded, s | 0.130 [0.123, 0.158] | 104.6 [104.6, 105.5] | 178.3 [177.5, 178.4] |
| shoal/scans' 17,737 windows embedded, s | 1.54 | 1,300 (21.7 min) | 2,235 (37.3 min) |
| Their vectors, reef and shoal, MiB | 3.0, 34.6 | 2.2, 26.0 | 4.5, 52.0 |
| Peak RSS embedding reef and shoal, MiB | 281, 1,222 | 561, 1,171 | 869, 1,617 |
| A query embedded alone, p50 / p99, ms | 0.0004 / 0.0005 | 27.7 / 30.2 | 46.6 / 59.4 |
| Its search over reef, p50 / p99, ms | 0.26 / 0.26 | 27.8 / 30.1 | 47.1 / 59.2 |
| Its search over shoal, p50 / p99, ms | 2.94 / 2.97 | 29.7 / 31.9 | 50.9 / 63.6 |
| The hybrid's over shoal, p50 / p99, ms | 3.07 / 3.10 | 29.8 / 32.0 | 51.2 / 63.0 |
| One node updated, reef and shoal, ms | 0.52, 3.03 | 141, 74 | 237, 154 |

BM25 on the same queries took p50 0.0077 and p99 0.013 ms over reef, and 0.051 and 0.077 ms
over shoal. X7 built its index in 36 ms over reef and 393 ms over shoal, and updated a node in
0.03 ms. A model's search over shoal scans 17,737 vectors brute force in 2 to 5 ms beyond
embedding the query, which is nearly all of bge's time.

`./compile.sh`, three cold release builds of each:

| | X7's in-house build | This spike |
|---|---:|---:|
| Cold release build, s | 5.0 [4.9, 5.0] | 26.8 [26.7, 26.8] |
| Release binary, MiB | 4.15 | 15.72 |

The models add 173 packages to the in-house build, 62 of them new to central's lockfile, candle,
gemm, tokenizers, hf-hub, ureq and model2vec among them. That is an upper bound for bge alone:
it counts model2vec, its tokenizers 0.21 beside candle's 0.23, and both of their downloaders.

## Ranking

[`runs/rank.md`](runs/rank.md) places each query's answer on every engine. Recall@5 is the
share of queries whose answer is in the top 5:

| Recall@5 | All 60 | X7's 20 | X8's 40 | Questions | Phrases | reef | shoal | MRR@10 |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| BM25 | 0.650 | 0.550 | 0.700 | 0.600 | 0.750 | 0.533 | 0.767 | 0.528 |
| potion | 0.567 | 0.450 | 0.625 | 0.575 | 0.550 | 0.633 | 0.500 | 0.437 |
| bge-small | 0.833 | 0.750 | 0.875 | 0.825 | 0.850 | 0.900 | 0.767 | 0.713 |
| bge-base | 0.867 | 0.800 | 0.900 | 0.850 | 0.900 | 0.900 | 0.833 | 0.682 |
| BM25 + potion | 0.717 | 0.650 | 0.750 | 0.700 | 0.750 | 0.633 | 0.800 | 0.588 |
| BM25 + bge-small | 0.850 | 0.900 | 0.825 | 0.875 | 0.800 | 0.733 | 0.967 | 0.639 |
| BM25 + bge-base | 0.783 | 0.750 | 0.800 | 0.775 | 0.800 | 0.700 | 0.867 | 0.654 |

BM25 here is X7's to the figure: 11 of X7's twenty in its top 5, MRR@10 0.419.

Against BM25, query by query, an answer moved into or out of the top 5 (an exact two-sided
sign test over the queries that moved):

| | Gains | Losses | p |
|---|---:|---:|---:|
| potion | 7 | 12 | 0.36 |
| bge-small | 15 | 4 | 0.019 |
| bge-base | 15 | 2 | 0.002 |
| BM25 + potion | 6 | 2 | 0.29 |
| BM25 + bge-small | 12 | 0 | 0.0005 |
| BM25 + bge-base | 8 | 0 | 0.008 |

## What it found

- **Embeddings find what BM25 misses by its wording.** bge found X7's misses at first to third:
  X3's finding, C118, SHQL's LIMIT and slow start after idle, the neighbours text ranking
  couldn't tell apart. Over all sixty, bge-small put 15 answers in its top 5 that BM25 didn't,
  and lost 4.
- **The hybrid never lost what BM25 found.** BM25 + bge-small kept every one of BM25's 39
  answers in its top 5 and added 12: 0.850 against 0.650, p 0.0005.
- **Reciprocal Rank Fusion gives up a model's lone wins.** A document only the model ranks
  first scores 1/61, below any document both rank around their top 60. So on reef, where BM25's
  top 100 often lacked the answer, the hybrid fell to 0.733 against bge-small's 0.900. On shoal's
  technical words it rose to 0.967, where either alone found 0.767. A fusion weighted toward the
  model might keep both, but tuned on these sixty it would only fit them.
- **potion isn't worth having.** The static model ranked below BM25, 0.567, losing 12 of its
  answers, and lifted the hybrid only to 0.717.
- **bge-base isn't worth its cost over bge-small.** It found two more alone (0.867), within noise
  at sixty queries, and fewer fused (0.783). It costs 3.3 times the weights, 1.7 times the
  embedding and a query p99 over shoal of 63 ms.
- **candle on the CPU is the cost.** bge-small embeds about 14 windows a second on 32 threads,
  so shoal/scans takes 22 minutes where BM25 builds in 0.4 s, and a query's 30 ms is almost all
  embedding the query. ONNX Runtime would likely be several times faster, at the cost of a C++
  library; it wasn't tried.
- **So an index of vectors can't be built on a project's first search,** as BM25's is. Its
  vectors have to be kept in the store, and only what a write changes embedded, at about 70 to
  140 ms a node, with BM25 answering alone until they are.
- **The choice: BM25 fused with bge-small.** The rule was fixed before the runs: build if
  embeddings or the hybrid raise recall@5 by at least 0.10 over BM25, choosing the cheapest
  model within 0.03 of the best, provided its query p99 over shoal is within 50 ms. bge-base
  alone was best at 0.867. BM25 + bge-small, at 0.850, is the cheapest within 0.03, 0.200 over
  BM25, and its p99 over shoal is 32 ms. bge-small alone, at 0.833, falls 0.034 short of the best.
