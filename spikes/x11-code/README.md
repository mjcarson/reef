# X11: a model for searching code, priced

C206 will search every item at a plan's head by BM25 fused with a model's vectors over its whole
source ([`design/code-view.md#code-search`](../../plan/src/design/code-view.md#code-search)).
Knowledge search's bge-small was chosen for prose (X8, C178). X11 asks whether it, or a
code-trained model, finds code by meaning, and what embedding whole sources costs. It ranks 80
judged queries over this repo and shoal on BM25, three models alone and each fused with BM25,
and prices each model.

It is a workspace of its own, like the other spikes, which reef's root workspace excludes. It
uses X7's in-house BM25 and timing helpers, and X8's model trait, bge-small, window cutting and
seeded shuffle.

## What it searches

Every item of every file reef's ingest reads, at a pinned commit, read by the ingest's own
path (`src/corpus.rs`):
- the commit's tree (`reef::git::Checkout::files_at`);
- each file's module from its manifests (`reef::code::code_files`);
- each blob's items (`reef::code::read_blob`), so a file too large, or one that doesn't parse,
  is left out as the ingest leaves it.

| | reef at `bd96cd5` | shoal at `dbfb82e2` |
|---|---:|---:|
| Files a grammar reads | 495 | 874 |
| Left unread | 0 | 3: two unparsed, one over 1 MiB |
| Items searched | 12,488 | 25,172 |
| Their own lines | 311,428 | 574,909 |
| Windows of at most 510 wordpieces | 15,925 | 31,530 |

Every item is searched but variants and fields, which stay in their type's text. A container
(a file's module, an inline module, an impl block or a trait) is its own lines, less those of
the items searched inside it. Each of those leaves only its head, so no line is embedded twice,
and a container reads as an outline of what it holds.

Each item has:
- a link, as a `code:` tie names it: `<file>::<name>`;
- a path, its module's then its name;
- its head on one line, a fn's signature or a type's first line;
- its doc comments;
- its own source.

## The engines

- **BM25** (`src/bm25.rs`): X7's in-house index, as C171 ranks knowledge.
  - The item's path is the title, its docs and head are the description, and its source is the
    body, boosted 3, 2 and 1.
  - Each camel-case run is kept whole and followed by its parts (`CodeView` is indexed as
    `codeview`, `code` and `view`; `src/split.rs`), in items and queries alike.
  - X7's analyzer already splits at underscores.
- **Three models**, each giving an L2-normalised vector for each text (`src/model.rs`), on
  candle 0.11 on the CPU:

  | Model | Params | What it is | Run by | Pooled by | A query is |
  |---|---:|---|---|---|---|
  | `bge-small` | 33M | `BAAI/bge-small-en-v1.5`, which reef-serve runs for knowledge search already | X8's `Bert` | `[CLS]` | led by bge's retrieval instruction |
  | `coderank` | 137M | `nomic-ai/CodeRankEmbed`, a NomicBert trained for code retrieval on CoRNStack | candle's `nomic_bert` | `[CLS]` | led by `Represent this query for searching relevant code: ` |
  | `jina-code` | 161M | `jinaai/jina-embeddings-v2-base-code`, a JinaBert trained on code and its docs in 30 languages | `src/jina.rs` | the mean | as it is |
- **jina-code is JinaBert's qk-post-norm variant,** which candle's `jina_bert` can't load.
  - Its weights hold `layer_norm_q`/`layer_norm_k`, `layer_norm_1`/`layer_norm_2` and
    `mlp.up_gated_layer`/`down_layer`.
  - Its layer adds its residual twice, and its GEGLU gates the second half.
  - `src/jina.rs` ports `jinaai/jina-bert-v2-qk-post-norm`'s `modeling_bert.py`. It gives the
    model card's own example 0.7282, as the card prints (`jina_matches_its_model_card`).
- **Windows** (`src/chunk.rs`):
  - An item's text is its path, then its own source.
  - It is cut into windows of at most 510 wordpieces by bge's tokenizer with X8's
    `chunk::windows`, as knowledge search cuts a document.
  - Each later window is led by the item's path and head.
  - Every model embeds the same windows, and an item scores by its best window.
- **Search** (`src/vectors.rs`): a brute-force cosine over every window's vector, best window
  per item.
- **Hybrids** (`src/fuse.rs`): BM25's top 100 and one model's top 100, fused by Reciprocal Rank
  Fusion at k 60 with knowledge search's tie order: best rank, then BM25's ranking.
- **glibc's malloc is tuned** as reef-serve's `main` tunes it (C178): a 32 MiB mmap threshold,
  no trim, and a 256 MiB top pad, before any thread starts. Each model embeds 4 windows a pass,
  as central's `BATCH`.

## The queries

`queries.toml` holds 80, 40 for each repo, written from items `x11-code draw --seed 11` drew at
random (`runs/drawn.md`). The draw takes fns, types, traits, constants, statics, type aliases
and macros of at least 5 lines of their own. 9,706 of reef's items and 18,789 of shoal's could
be drawn.

- **Styles alternate in the draw's order.**
  - A `doc` query asks for what an item is for, as its doc comment would put it.
  - A `body` query asks how it works, as its body does it: the mechanism, the calls, the data.
  - Neither copies nor avoids the item's own words.
- **Each query names every item that answers it,** the drawn one first. The others were found
  by reading and grepping the code, never by an engine: copies in spikes and tests, a trait's
  fn with its impls, the same helper in two crates. 12 of the 80 name more than one: 8 of
  reef's and 4 of shoal's.
- **Five of shoal's draws were replaced** by its spares in order, each keeping its place and
  style: two accessors that return a field, a body of `Ok(())`, a trait's fn with no body for a
  `body` query to describe, and one call handed on. reef's draws were all kept. Its test helper
  that hands `Section::find` its arguments names `Section::find` as an answer beside itself.

The queries and the spike were committed (b2cf648) before any engine ranked them.

## Running it

```sh
cargo build --release
./target/release/x11-code corpus --project reef --repo ../.. --rev bd96cd5
./target/release/x11-code corpus --project shoal --repo ../../../shoal --rev dbfb82e2
./target/release/x11-code draw --seed 11                     # writes runs/drawn.md
./target/release/x11-code check                              # every answer an item
for p in reef shoal; do for m in bge-small coderank jina-code; do
  ./target/release/x11-code embed --project $p --model $m    # caches vectors/<p>-<m>.*
done; done
./target/release/x11-code rank                               # writes runs/rank.md and rank.json
for p in reef shoal; do for m in bge-small coderank jina-code; do
  ./target/release/x11-code bench --project $p --model $m    # writes runs/bench-<p>-<m>.json
done; done
reef test --release                                          # the unit tests
reef test --release -- --ignored                             # each model's smoke tests
```

`corpus/` and `vectors/` are ignored, since they are made again from the repos.

## The figures

On a Ryzen 9 9950X (16 cores, 32 threads) with 59 GiB, release builds by nightly rustc 1.100
with `-C target-cpu=native`, candle 0.11.1 on the CPU with malloc tuned, 4 windows a pass.

### Ranking (`runs/rank.md`, `rank.json`)

| Engine | Recall@5 | reef, shoal | doc, body | Top 1 | MRR@10 | Into the top 5, out of it, against BM25 | p |
|---|---:|---:|---:|---:|---:|---:|---:|
| BM25 | 0.750 | 0.700, 0.800 | 0.800, 0.700 | 43 | 0.636 | | |
| BM25 + bge-small | 0.863 | 0.825, 0.900 | 0.850, 0.875 | 46 | 0.693 | 11, 2 | 0.0225 |
| BM25 + coderank | 0.900 | 0.875, 0.925 | 0.900, 0.900 | 52 | 0.755 | 12, 0 | 0.0005 |
| BM25 + jina-code | 0.875 | 0.825, 0.925 | 0.875, 0.875 | 46 | 0.708 | 11, 1 | 0.0063 |
| bge-small | 0.812 | 0.700, 0.925 | 0.850, 0.775 | 44 | 0.666 | 14, 9 | 0.4049 |
| coderank | 0.900 | 0.850, 0.950 | 0.925, 0.875 | 59 | 0.812 | 16, 4 | 0.0118 |
| jina-code | 0.787 | 0.750, 0.825 | 0.800, 0.775 | 40 | 0.628 | 14, 11 | 0.6900 |

p is an exact two-sided sign test over the queries one engine finds at 5 and the other doesn't.
BM25 + coderank against BM25 + bge-small is 3 to 0, p 0.25.

### Cost (`runs/bench-<project>-<model>.json`)

| | bge-small | coderank | jina-code |
|---|---:|---:|---:|
| Weights on disk | 128 MiB | 522 MiB | 309 MiB, f16 |
| The model's heap, loaded | 131 MiB | 528 MiB | 623 MiB |
| Dimensions | 384 | 768 | 768 |
| Windows a second, 512 of reef's `[median, lo, hi]` | 17.8 [17.8, 17.9] | 10.7 [10.7, 10.8] | 9.3 [9.3, 9.3] |
| reef from nothing, 15,925 windows | 14.9 min | 24.8 min | 28.2 min |
| shoal from nothing, 31,530 windows | 28.4 min | 47.0 min | 54.1 min |
| Peak memory embedding shoal | 715 MiB | 1,107 MiB | 1,183 MiB |
| shoal's vectors | 46 MiB | 92 MiB | 92 MiB |
| A query embedded, p50 and p99, reef | 30.5, 40.2 ms | 51.2, 59.1 ms | 46.4, 50.9 ms |
| A query embedded, p50 and p99, shoal | 30.3, 43.3 ms | 50.8, 62.1 ms | 45.2, 52.9 ms |
| The model's search, p99, reef and shoal | 46.7, 48.1 ms | 67.0, 67.9 ms | 55.0, 61.6 ms |
| The hybrid's search, p50 and p99, reef | 32.9, 38.6 ms | 55.9, 68.5 ms | 51.2, 55.7 ms |
| The hybrid's search, p50 and p99, shoal | 34.7, 50.6 ms | 59.5, 70.5 ms | 54.2, 61.8 ms |

- **A window is 261 wordpieces on average,** among the 512 drawn by seed 11 from either repo.
  Cutting a repo into windows takes 1.8 to 2.1 s for reef and 3.6 s for shoal.
- **BM25 answers alone in 0.14 ms at p99 over reef, and 0.28 ms over shoal.**
- **A query is timed alone,** the project's forty queries each round, 3 rounds thrown away and
  then 10 timed, their p50 and p99 pooled. A search embeds the query, scans every window's
  vector and keeps each item's best; a hybrid's search also runs BM25 and fuses the two.
- **A repo from nothing** is `embed`'s run, one pass over every window with the machine
  otherwise idle, its peak memory the process's.

## What it found

- **Vectors find code by meaning.** Every hybrid raised recall@5 by more than 0.10 over BM25's
  0.750: bge-small's by 0.113, jina-code's by 0.125 and coderank's by 0.150. Each kept nearly
  every answer BM25 found at 5, losing 2, 1 and none.
- **The gain is in queries worded as a body does it.** BM25 found 0.700 of `body` queries
  against 0.800 of `doc` ones, since a body's words are names and calls a query doesn't type.
  BM25 + bge-small found 0.875 of `body` queries and 0.850 of `doc` ones. On reef's `doc`
  queries it added nothing: 0.750 both.
- **CodeRankEmbed ranks best.**
  - Alone it found 0.900 at 5, 59 of 80 first, and an MRR of 0.812, the best of every engine.
  - Fused it found 0.900 too, and lost none of BM25's (p 0.0005).
  - Against BM25 + bge-small it found three more at 5 and none fewer: queries 9, 13 and 42, a
    test named for what it checks, a struct named by its fields, and a serde default. At 80
    queries that is p 0.25, within noise.
- **jina-code is the weakest model alone,** for all that it is trained on code: 0.787 at 5, and
  an MRR of 0.628 below BM25's. Fused it reached 0.875.
- **Reciprocal Rank Fusion gives up a model's lone wins,** as X8 found.
  - Query 5 (`remote.rs::tests::envs`) was first for all three models, and below BM25's top
    10; every hybrid put it 6th or 7th.
  - Query 66 (`QueryMetadata`), first for bge-small and coderank, and query 79 (`Ring::owner`),
    first for coderank, fell out of every hybrid's top 10.
  - So coderank alone and fused each found 5 that the other missed.
- **A code model costs about twice what bge-small does.**
  - It takes 1.7 to 1.9 times as long to embed both repos.
  - Its weights are 2.4 to 4 times bge-small's, and its vectors are twice as large.
  - It uses 1.5 to 1.8 times the memory while embedding.
  - bge-small is loaded already for knowledge search, so it adds no weights at all.
- **Embedding the query is a search's latency.** BM25 answers in 0.3 ms, so a hybrid's time is
  nearly all its query embedded.
  - coderank's p99 is 59 and 62 ms, and jina-code's 51 and 53 ms, both past 50 ms on either
    repo.
  - bge-small's is 40 and 43 ms.
- **bge-small embeds code faster than X8 measured on knowledge,** 17.8 windows a second
  against about 14, since code's windows are shorter. So it embeds this repo from nothing in
  15 minutes and shoal in 28.
- **The choice: BM25 fused with bge-small.** The rule was fixed before the runs. Pooled over the
  80 queries:
  1. **Vectors are worth having.** coderank, alone and fused, raised recall@5 by 0.150 over
     BM25.
  2. **Two models were within 0.03 of the best hybrid,** BM25 + coderank's 0.900: coderank,
     and jina-code at 0.875. bge-small's 0.863 fell 0.037 short. The cheaper of the two, by
     time to embed both repos, is coderank: 72 minutes against 82.
  3. **But both are past the 50 ms limit on a query embedding's p99,** coderank at 59 and 62
     ms and jina-code at 51 and 53 ms. Both were left out and the rule was rerun.

  That leaves BM25 + bge-small, at 0.113 over BM25. Its query p99 is 40 and 43 ms, and it
  embeds shoal from nothing in 28 minutes.
  - **Its hybrid's search p99 over shoal, 50.6 ms, is just past 50 ms;** C206's criterion asks
    it of this repo, where it is 38.6 ms.
  - **coderank would be the choice if its query embedding came within 50 ms,** for 0.037 more
    recall@5 and 0.062 more MRR, at twice the cost of embedding. Neither ONNX Runtime nor fewer
    threads for a lone query was tried.
