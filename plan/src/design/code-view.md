# The code view

## Context

[C194](../overview.md) drew the code graph one level at a time: every crate, then a crate's modules,
then a module's items with the items around them faded. A click on a crate or a module swaps the
whole level for the next, so a flow across modules has to be held in the reader's head.

A box draws only its item's name, kind and pills. An item keeps its kind, owner, trait, line span
and fingerprints ([Code in central reef](code-ties.md#code-in-central-reef)): nothing says
whether a fn is async, nor what it takes or returns. A call edge keeps the lines of its calls,
but no call keeps its arguments. Knowledge search ([Search](knowledge.md#search)) fuses BM25 with
bge-small's vectors over the plan's documents and indexes no code, and the canvas's search
matches only the open level's labels.

[M21](../overview.md) opens the code in place, shows fns' signatures, finds code by words and meaning,
and graphs a fn's calls and a value's path through fns, with inlined code's arrows leaving from
their calls' lines.

## Opened in place

### Design choices

- **One canvas, groups opened in place.** Every crate is a group, closed at first. A click opens
  it to its modules, and a module to its items, as the plan's groups open. Nothing else closes,
  a second click closes it, and the trail of levels goes.
- **Arrows between what is shown.** An edge between two items is drawn between the nearest shown
  boxes holding them, one arrow standing for every edge between its ends, as the plan's closed
  groups draw theirs.
- **Answered for the open set.** The service answers every crate, each open crate's modules and
  each open module's items, with the edges lifted to them. Each open or close asks again and lays
  out in full.
- **Going to an item opens its way.** An edge's other end, a test or a search hit opens its crate
  and module, selects it and moves the camera to it.
- **A selection lights its edges.** A selected item's arrows and the boxes at their ends are
  drawn full and the rest faded, so a flow reads across modules.
- **Kept per plan:** the open set, the camera and the selection, as the level was.

### As built

[C203](../overview.md) made the Code view one canvas:

- **What is open is asked for.** The app sends the crates and modules open, a line per id
  ([`CodeOpen`](code:crates/reef-api/src/code.rs::CodeOpen)), and
  [`Index::opened`](code:central/reef-service/src/code_graph.rs::Index::opened) answers every
  crate, each open crate's modules and each open module's items, its types holding their
  members. A module open in a closed crate stays open, shown once its crate opens, and an id the
  commit lacks is left out, so a reader's set outlives an ingest that drops a module. The set
  goes in the call's body since [C211](../overview.md)
  ([`code_graph`](code:central/reef-app/src/calls.rs::code_graph) is a POST): in a query, a few
  hundred modules passed the 16 KB of headers hyper's HTTP/2 server takes, and the view got 431.
- **The nearest shown box holds each end.** Each item is drawn as its own box, its type's for an
  impl the module holds the type of, its module's frame for the module's own item (so a `use`
  draws from the frame), or as its closed module or crate. An arrow stands for every calls,
  uses or implements edge between its two boxes and counts them; an edge within one box, or from
  a group to what it holds, draws none. The canvas adds up the counts of the arrows a folded
  type draws as one ([`CodeBoxes::count_arrows`](code:central/reef-app/src/code_graph/mod.rs::CodeBoxes::count_arrows)),
  and `Diagram` draws them thicker, titled with the count.
- **Kept where it was.** A click flips the crate or module in the open set
  ([`CodeView::flip`](code:central/reef-app/src/code_graph/mod.rs::CodeView::flip)) and anchors
  its box, which the camera keeps on screen once the answer is drawn. A click on an open one's
  head closes it; a click inside it selects nothing.
- **Going to an item** ([`CodeView::goto`](code:central/reef-app/src/code_graph/mod.rs::CodeView::goto))
  adds its crate and module to the open set, closing nothing, selects it, and centres on it once
  an answer holds it, unfolding the types that fold it. A test and an edge's other end in the
  panel go through it, and so does **Find**, which ranked every crate, module and item of the
  commit by name and path, exact, then prefix, then contained
  ([`Index::found`](code:central/reef-service/src/code_graph.rs::Index::found)). Since
  [C206](../overview.md) it lists those a name or a path names whole or begins, ranked the same way,
  then what code search finds by words and meaning ([As built](#as-built-2)).
- **A selection lights its edges** through the `sifted` set the plan's filters use
  ([`picked`](code:central/reef-app/src/code_graph/board.rs::picked)), under the board's own
  `reef-picked` class, so `Diagram` is unchanged; a hover's lineage still wins while the pointer
  is over a box.
- **Kept per plan:** the open set, the item selected and the camera
  ([`CodeKept`](code:central/reef-app/src/code_graph/mod.rs::CodeKept)). A level C194 kept reads
  as nothing open.
- **Within 100 ms.** This repo's crates with its three largest modules open
  (`reef_service::schema`, `reef::cli` and `reef_service::api`, with their two crates) draw as
  1,180 boxes and 3,738 arrows, and lay out in 21.9 ms, 21.2 to 24.2, in a release build of the
  app (`check.py`'s `c203_the_largest_modules_open_lay_out`), and in 17.3 ms natively
  (`reef-app/examples/code_layout.rs`).

## Signatures

### Design choices

- **Kept at ingest, as written.** Each fn, method and trait fn keeps its `async`, `const` and
  `unsafe`, its params in order, each a pattern and a type as written, and its return type, in an
  optional field of `CodeItem`. `CODE_VERSION` moves, so each project's next ingest sends its
  blobs again, once.
- **Fingerprints unchanged,** so no tie moves.
- **Drawn under the name.** A fn's box lists a row for each param, its name and type, and its
  return type. Long types are cut to the box's width and shown whole on hover, and a toggle hides
  the rows.
- **Async marked** in its box and its panel's heading, as const and unsafe are.
- **Through `Boxes`, with a default,** so the plan draws as before and reef.js is unchanged.

### As built

[C204](../overview.md) keeps and serves the signatures, which [C205](../overview.md) draws:

- **Read by the walker**
  ([`signature`](code:crates/reef/src/outline/rust/code.rs::signature)) for each
  `function_item` and `function_signature_item` it names, so a free fn, a method, a trait's fn
  with or without a body and a trait impl's fn alike, into
  [`Signature`](code:crates/reef-api/src/code.rs::Signature), [`CodeItem`](code:crates/reef-api/src/code.rs::CodeItem)'s `signature`: `async`,
  `const` and `unsafe` from its modifiers, each param's pattern and type in order, and its return
  type. A pattern keeps its `mut`, and a `self` param is a pattern whole, such as
  `&'a mut self`. Attributes and comments among the params are left out, and each type reads on
  one line, so one rustfmt broke over lines reads `Result<Vec<u64>, String>`. The facts' walk
  reads none, so edges cost nothing more.
- **[`CODE_VERSION`](code:crates/reef-api/src/code.rs::CODE_VERSION) is 2,** so each project's next ingest sends its blobs again, once, kept beside
  version 1's. A service refuses code a walker newer than its own read
  ([`known_version`](code:central/reef-service/src/service/code.rs::known_version)), since it
  would keep that walker's items without what it adds, under the newer version, never to be sent
  them again.
- **Served whole.** A file's items and an item's panel carry the `CodeItem` kept, and a fn's box
  its signature, in [`CodeNode`](code:crates/reef-api/src/code.rs::CodeNode)'s `signature`
  ([`Index::item_node`](code:central/reef-service/src/code_graph.rs::Index::item_node)).
- **Fingerprints unchanged:** a file of every kind of item prints as it did before
  (`every_items_fingerprints_are_as_before`).
- **No slower to ingest.** One commit's ingest took 127.0 ms (97.3 to 162.6) against 121.3 ms
  (84.2 to 174.6) before, in one sitting over the same ten commits, the spread between commits
  far wider than the change, and a whole ingest of this repo 1,510.8 ms both ways.

[C205](../overview.md) draws them:

- **Rows through `Boxes`.** A box's graph gives its rows
  ([`Boxes::rows`](code:crates/reef-draw/src/boxes.rs::Boxes::rows)), none by default, so a
  plan lists none.
  [`Scene::with_rows`](code:crates/reef-draw/src/view.rs::Scene::with_rows) lays a view out as
  [`Scene::of`](code:crates/reef-draw/src/view.rs::Scene::of) does once [`rows_sized`](code:crates/reef-draw/src/markup.rs::rows_sized) has made
  each box room for its rows. It returns the rows beside the scene, a
  [`BoxRows`](code:crates/reef-draw/src/markup.rs::BoxRows) a box, since a field on [`BoxSize`](code:crates/reef-draw/src/markup.rs::BoxSize)
  or [`Scene`](code:crates/reef-draw/src/view.rs::Scene) would change the wasm reef-view builds. `Scene::of`, `sizes` and `diagram` are
  as they were, and so is reef.js.
- **Under the pills, after a rule.** A fn's box draws its name, its kind's badge and its pills
  as before. A rule across the box follows, then a row for each param, its pattern and its type
  (`path: &Path`, with a `self` param written whole and alone), then `→` and the return type,
  in 11 px monospace. A row is sized by its characters, at 6.6 px each, and widens its box to
  at most 40 characters. A longer row's type is cut with `…`, and its whole text is its
  tooltip. The canvas draws the rows as
  [`rows_svg`](code:crates/reef-draw/src/markup.rs::rows_svg) does.
- **Async marked by a pill.** `async`, `const` and `unsafe` come first among a fn's pills, and
  the item panel's heading shows the same words before its path
  ([`marks`](code:central/reef-app/src/code_graph/mod.rs::marks)).
- **A toggle hides them.** The bar's **Signatures** toggle lays the graph out with `Scene::of`
  and no rows. The choice is kept per plan as
  [`CodeKept`](code:central/reef-app/src/code_graph/mod.rs::CodeKept)'s `hide_signatures`.
- **No slower to lay out.** This repo's crates with its three largest modules open
  (`reef_service::schema`, `reef_api::code` and `reef::cli`) draw as 1,241 boxes, 3,429 arrows
  and 354 signature rows. They lay out in 16.9 ms (16.3 to 18.1) with signatures drawn against
  16.7 ms (16.4 to 17.6) hidden, in a release build of the app
  (`check.py`'s `c205_signatures_drawn_lay_out`), and in 14.2 ms both ways natively.

## Code search

### Design choices

- **bge-small, chosen by [X11](../overview.md)** ([What X11 found](#what-x11-found)): the model
  knowledge search loads already, fused with BM25 as knowledge search fuses them. CodeRankEmbed
  ranked best, but embedding a query took it past 50 ms at p99.
- **Every item at the plan's head,** the commit the Code view reads, by its path, signature, doc
  comments and whole source, words split at case changes and underscores.
- **Whole source embedded,** in windows as knowledge search cuts them, each led by the item's
  path and signature. An item scores by its best window.
- **An unchanged item keeps its vectors,** by its text's hash, so a commit embeds only what it
  changed.
- **Behind the plan's own documents** in the embedding queue, so a repo's first embed never holds
  up a note's.
- **Asked for, never mixed in.** `reef search --in code`, the search tool's code kind and the Code
  view's search field list code. Knowledge searches don't, so the notes next_task hands out aren't
  buried under thousands of items.
- **A hit opens in place,** its item selected.

### What X11 found

`spikes/x11-code` searched every item reef's ingest reads at a pinned commit: this repo's
12,488 at `bd96cd5`, and shoal's 25,172 at `dbfb82e2`. It used X7's BM25, with camel-case names
split into their words, and three models on candle on the CPU:
- `bge-small-en-v1.5`, which knowledge search loads already;
- `nomic-ai/CodeRankEmbed` (coderank), 137M parameters, trained for code retrieval;
- `jinaai/jina-embeddings-v2-base-code` (jina-code), 161M, trained on code and its docs.
  Its JinaBert variant isn't one candle loads, so the spike ports it
  ([jina-code-qk-post-norm](note:jina-code-qk-post-norm)).

**Windows.** An item's text is its path, then its own source. It was cut into windows of at
most 510 wordpieces, each later window led by the item's path and signature, and scored by its
best window. This repo is 15,925 windows, and shoal 31,530.

**Hybrids.** Each hybrid fused BM25's top 100 with a model's by Reciprocal Rank Fusion (k 60).

**Queries.** There were eighty, forty a repo, written from items drawn at random and committed
before any engine ran:
- half asked what an item is for, as its doc comment would put it;
- half asked how it works, as its body does it;
- each named every item that answers it.

The machine was a Ryzen 9 9950X using 32 threads, with malloc tuned
([candle-malloc](note:candle-malloc)).

| | BM25 | BM25 + bge-small | BM25 + coderank | BM25 + jina-code | bge-small | coderank | jina-code |
|---|---:|---:|---:|---:|---:|---:|---:|
| Recall@5, all eighty | 0.750 | 0.863 | 0.900 | 0.875 | 0.812 | 0.900 | 0.787 |
| Recall@5: reef, shoal | 0.700, 0.800 | 0.825, 0.900 | 0.875, 0.925 | 0.825, 0.925 | 0.700, 0.925 | 0.850, 0.950 | 0.750, 0.825 |
| Recall@5: doc, body | 0.800, 0.700 | 0.850, 0.875 | 0.900, 0.900 | 0.875, 0.875 | 0.850, 0.775 | 0.925, 0.875 | 0.800, 0.775 |
| MRR@10 | 0.636 | 0.693 | 0.755 | 0.708 | 0.666 | 0.812 | 0.628 |
| Into the top 5, out of it, against BM25 | | 11, 2 | 12, 0 | 11, 1 | 14, 9 | 16, 4 | 14, 11 |

| | bge-small | coderank | jina-code |
|---|---:|---:|---:|
| Weights, and the model's heap loaded | 128, 131 MiB | 522, 528 MiB | 309, 623 MiB |
| Windows embedded a second | 17.8 | 10.7 | 9.3 |
| This repo from nothing | 14.9 min | 24.8 min | 28.2 min |
| shoal from nothing | 28.4 min | 47.0 min | 54.1 min |
| Peak memory embedding shoal, and shoal's vectors | 715, 46 MiB | 1,107, 92 MiB | 1,183, 92 MiB |
| A query embedded, p99: this repo, shoal | 40.2, 43.3 ms | 59.1, 62.1 ms | 50.9, 52.9 ms |
| The hybrid's search, p99: this repo, shoal | 38.6, 50.6 ms | 68.5, 70.5 ms | 55.7, 61.8 ms |

BM25 alone answers in 0.14 ms at p99 over this repo, and in 0.28 ms over shoal.

- **Vectors find code by meaning.** Every hybrid raised recall@5 by more than 0.10 over BM25,
  and each kept nearly every answer BM25 found at 5.
- **The gain is in queries worded as a body does it.** BM25 found 0.700 of those against
  0.800 of those worded as a doc comment. A body's words are names and calls, which a query
  doesn't type. BM25 + bge-small found 0.875 and 0.850.
- **CodeRankEmbed ranks best.**
  - Alone it put 59 of 80 answers first, with an MRR of 0.812, the best of every engine.
  - Fused it lost none of BM25's answers (p 0.0005).
  - Against BM25 + bge-small it found three more at 5 and none fewer. That is p 0.25 at eighty
    queries, so within noise.
- **jina-code is the weakest model alone,** for all that it is trained on code. Its MRR, 0.628,
  is below BM25's.
- **Reciprocal Rank Fusion gives up a model's lone wins,** as X8 found. One item all three
  models ranked first, below BM25's top 10, was 6th or 7th in every hybrid. Two that a model
  ranked first fell out of every hybrid's top 10.
- **A code model costs about twice what bge-small does.**
  - It takes 1.7 to 1.9 times as long to embed both repos.
  - Its weights are 2.4 to 4 times bge-small's, and its vectors twice as large.
  - bge-small, loaded for knowledge search, adds no weights at all.
- **Embedding the query is a search's latency.** BM25 takes 0.3 ms, so a hybrid's time is
  nearly all its query embedded.
- **bge-small embeds code faster than X8 measured on knowledge,** 17.8 windows a second against
  about 14, since a code window averages 261 wordpieces. So this repo embeds from nothing in 15
  minutes, and only what a commit changes after that.
- **The choice: BM25 fused with bge-small.** The rule was fixed before the runs. Pooled over the
  eighty queries:
  - Vectors are worth having if a model, alone or fused, raises recall@5 by at least 0.10 over
    BM25. coderank raised it by 0.150.
  - Choose the cheapest hybrid within 0.03 of the best. bge-small is cheapest, then the others
    by time to embed. BM25 + coderank was best, at 0.900. jina-code's hybrid, at 0.875, was
    within 0.03, and coderank was the cheaper of the two. bge-small's 0.863 fell 0.037 short.
  - That holds provided a query embedding's p99 is at most 50 ms, and shoal embeds from nothing
    within 2 hours. coderank's p99 was 59 and 62 ms, and jina-code's 51 and 53 ms, so both were
    left out and the rule was rerun.

  That leaves BM25 + bge-small: 0.113 over BM25, a query embedding's p99 of 40 and 43 ms, and
  shoal from nothing in 28 minutes.
  - **Its hybrid's p99 over this repo is 38.6 ms,** which is what C206's criterion asks. Over
    shoal it is 50.6 ms.
  - **coderank would be the choice if its query embedding came within 50 ms,** for 0.037 more
    recall@5, at twice the embedding. Neither ONNX Runtime nor fewer threads for a lone query
    was tried.

### As built

[C206](../overview.md) built X11's choice into reef-serve, as the spike searched:

- **Items read as the spike read them.** Its `file_items`, `head`, `docs`, `own_lines` and
  `inside` are ported to
  [`file_documents`](code:central/reef-service/src/index/code.rs::file_documents): every item an
  ingest kept but variants and fields, a document of [`Kind::Code`](code:central/reef-service/src/index/documents.rs::Kind::Code) whose title is its path,
  whose description is its doc comments and its head, and whose body is its own source, a
  container's inner items left as their heads. Its link is a tie's, `code:<file>::<name>`. Read
  through the ingest at X11's commits, this repo is 12,488 items in 15,925 windows and shoal
  25,172 in 31,530, as the spike counted them.
- **Camel case split by the analyzer,** not by rewriting the text:
  [`Analyzer::code`](code:central/reef-service/src/index/analyze.rs::Analyzer::code) keeps each
  run whole, then each of its parts with its own bytes, so a snippet marks the part that matched.
  Knowledge's analyzer, text, windows and text hashes are as they were, so no kept vector was
  embedded again.
- **Windows led by path and head** ([`lead`](code:central/reef-service/src/semantic/windows.rs::lead)),
  their wordpieces counted on their own, since they don't open the item's text.
- **One index per project and branch**
  ([`CodeSearch`](code:central/reef-service/src/service/code_search.rs::CodeSearch)), built on the
  branch's first code search from its head's blobs, and moved to each new head in place: a file
  whose blob or module changed is read again and its documents swapped in, so an unchanged item
  keeps its vectors. A search moves it inline if it is behind; the worker moves it once an ingest
  wakes it.
- **Vectors kept by text hash,** in the `vectors` table under the project and `#code`, which no
  plan's name can be, so no schema changed. One row serves every commit and branch holding that
  text, and a row no built index holds goes.
- **Behind knowledge.** The worker's code pass runs after its knowledge pass, sixteen items a
  batch, and gives way before a batch once any knowledge has work.
- **One ranking for the service and the bench,**
  [`ranked`](code:central/reef-service/src/index/code.rs::ranked): BM25's best 100 and the
  vectors' fused by RRF, k 60, or BM25's alone before anything is embedded.
- **Asked for, never mixed in.** `reef search --in code` and the search tool's `in: code` read
  the code at the head of the plan's branch. A search with no `in` never does, the plan bar
  offers knowledge's kinds alone, `scope` with code is refused, and grep reads knowledge alone.
- **The Code view's field lists names, then search**
  ([`Service::code_find`](code:central/reef-service/src/service/code_graph.rs::Service::code_find)):
  what a name or a path names whole or starts with
  ([`Index::named`](code:central/reef-service/src/code_graph.rs::Index::named)), then the search's
  hits not listed yet, each with its kind, path and snippet, as the box a click opens
  ([`Index::target`](code:central/reef-service/src/code_graph.rs::Index::target)): an impl block
  its type, a module's own item its module. Enter opens the first.

- **Measured as served** (`examples/code_search_bench.rs`), over X11's commits and its eighty
  queries, each item read through the ingest and ranked by the service's own `ranked`. Recall
  matches the spike's query for query:

  | | BM25 alone | BM25 + bge-small |
  |---|---:|---:|
  | Recall@5, all eighty (`code-recall-at-5`) | 0.750 | 0.863 |
  | Recall@5: this repo, shoal | 0.700, 0.800 | 0.825, 0.900 |
  | Recall@5: worded as a doc, as a body | 0.800, 0.700 | 0.850, 0.875 |
  | A search's p99, this repo (`code-search-p99-ms`) | 1.0 ms | 42.8 ms |
  | A search's p99, shoal | 1.0 ms | 50.6 ms |

  A search is the query embedded and its top 10 made with snippets, forty queries a repo, ten
  rounds after three warm-up ones, on a Ryzen 9 9950X with nothing else running; its p50 is
  33.4 ms over this repo. Embedding is nearly all of it: 39.9 ms at p99 alone.

## Embedding progress

### Design choices

- **Sampled by the service** every few seconds: the windows and documents waiting, the windows
  embedded a second, and each batch's time, by project and by source, plan documents or code.
  The last 24 hours are kept in memory.
- **A page of panels, as Grafana draws them.** Tiles give the queue's depth, its rate and the
  time left to empty. Time series give depth, rate and batch time over a range picked from 15
  minutes to 24 hours. All of it updates live.
- **Charts drawn as the sidebar's performance charts are** (`reef-draw`'s `perf`): a crosshair
  with every series' figure, legend toggles and a drag to zoom.
- **Each reader sees the projects they can read.**

### As built

[C207](../overview.md) built it as designed, with these choices made along the way:

- **Waiting is what the model will embed.** The index's queue holds documents to judge, which
  after a restart is every one, so a sample judges each queued or taken document by its text's
  hash as the worker would ([`Service::sample_embedding`](code:central/reef-service/src/service/embedding.rs::Service::sample_embedding)), and counts an index whose kept vectors
  aren't read yet as unread, not waiting. The keys the worker holds stay counted until it is
  done with them ([`Progress::in_flight`](code:central/reef-service/src/service/embedding.rs::Progress::in_flight)).
- **Windows cut a few hundred a sample,** each text's count kept by its hash, the rest estimated
  at the mean of those cut.
- **Sampled every 5 s beside the worker,** once the model is loaded, and read in buckets of whole
  samples, at most 360 a range ([`Service::embedding_progress`](code:central/reef-service/src/service/embedding.rs::Service::embedding_progress)). The time left is every shown
  queue's windows over their rate in the last minute, since one model embeds them all in turn.
- **The page reads again every 5 s** rather than over the change stream, which a sample every few
  seconds would flood. It is linked from the front page's header and the menu under the bar's
  name.
- **Charts of their own, drawn as perf's are** ([`reef_draw::series::chart`](code:crates/reef-draw/src/series.rs::chart)): perf's line
  charts are private and draw two colours, so time series take eight, reusing perf's classes,
  its [`ChartView`](code:crates/reef-draw/src/perf.rs::ChartView) and its ticks. They sit behind reef-draw's `series` feature, since a module more
  in reef-view's wasm changed the committed bundle.
- **A drag zooms every panel at once,** as Grafana's does, and the zoom's own times are read
  again finer; Reset or a double-click goes back.
- **Every signed-in reader reads every project,** as the front page lists them: reef has no rule
  that keeps a project from a reader.

## Calls from a fn

### Design choices

- **From any fn,** by its panel or its box: a graph of every fn it reaches by calls, to a depth
  picked, a fn reached twice drawn once.
- **As reach walks:** a trait's own fn steps to its impls'. Maybe edges are drawn faint and
  followed only when asked.
- **Inside their crates and modules,** opened in place as [Opened in place](#opened-in-place)
  has them, the start at the top.
- **Capped,** since a broad fn reaches thousands. Past the cap, deeper fns stay folded in their
  modules, counted, and a fn opens further in place.

### As built

[C208](../overview.md) built it as designed, with these choices made along the way:

- **Walked as reach walks**
  ([`Index::called_from`](code:central/reef-service/src/code_graph/calls.rs::Index::called_from)):
  breadth-first from the start, through each fn's calls, from a trait's own fn on to each impl's
  ([`Index::callees`](code:central/reef-service/src/code_graph/calls.rs::Index::callees)), and
  through maybe calls only when asked, each fn at the fewest calls it is from the start. Uses
  aren't followed, so a fn passed as a value is left out.
- **Drawn in the walk's order**
  ([`Index::calls`](code:central/reef-service/src/code_graph/calls.rs::Index::calls)): the start
  and the first fns the walk reached, 250 in all
  ([`CALLS_MAX`](code:crates/reef-api/src/code.rs::CALLS_MAX)), each in its crate and module. The
  start's crate, module and itself come first among their siblings, so the layout, which breaks
  cycles walking from the first box, draws it on the top layer. A cycle back into the start's
  crate through another crate's trait can still put one of its modules above it.
- **Folded past the cap.** A module holding only folded fns is a closed box, as is a crate, each
  with an `N folded` pill. An open module holding some has a box of its own counting them, its id
  [`CALLS_FOLDED`](code:crates/reef-api/src/code.rs::CALLS_FOLDED) and its module's. A click on
  any of them draws what it folds.
- **Opened in place.** [`CodeCalls`](code:crates/reef-api/src/code.rs::CodeCalls)'s `open` holds
  what is opened further: a fn draws every fn it calls, past the depth or the cap, a call deep,
  and a crate or a module every fn the walk reached that it holds. A fn's `+N calls` pill counts
  the calls it doesn't draw, [`CodeNode`](code:crates/reef-api/src/code.rs::CodeNode)'s `more`. A click on the pill, a right-click on its box or
  its panel's **Open its calls** opens them, keeping its box where it is on screen, and the same
  closes them again.
- **Arrows out of what is drawn.** Each drawn fn's calls go to the box showing each callee, one
  arrow a pair of boxes counting the calls it stands for: solid for a call or a trait's step, and
  dashed and faint for maybe calls alone. A callee past the depth draws none.
- **Started from a right-click or the panel.** A right-click on a fn's box, or its panel's
  **Calls**, draws its calls in the whole graph's place
  ([`CodeView::calls_from`](code:central/reef-app/src/code_graph/mod.rs::CodeView::calls_from)),
  3 calls deep ([`CALLS_DEPTH`](code:crates/reef-api/src/code.rs::CALLS_DEPTH)). A double-click
  was left out, since its first click opens the panel, which moves the box. The bar under the
  Code view's picks a depth from 1 to 8 and whether maybe calls are followed, says how many fns
  the walk reached and folded, and its × or Escape goes back to the whole graph, its camera as it
  was. The start shows at the top: the graph fitted, or where it is too large to read whole, read
  from its start, centred across.
- **Served** at `/app/code-calls` by
  [`Service::code_calls`](code:central/reef-service/src/service/code_graph.rs::Service::code_calls),
  badged as the graph's boxes are, refusing a start that isn't a fn and a depth outside 1 to 8,
  and **kept per plan** as [`CodeKept`](code:central/reef-app/src/code_graph/mod.rs::CodeKept)'s
  `calls`.
- **Within 100 ms.** This repo's fn reaching the most fns, `reef::cli::run`, reaches 1,426 of its
  8,897 fns 8 calls deep. Drawn with the cap, 1,177 of them folded, it is 405 boxes and 736
  arrows, and lays out in 3.4 ms (3.1 to 5.4) in a release build of the app
  (`check.py`'s `c208_the_widest_calls_lay_out`), and in 1.3 ms natively.

## Code inlined

### Design choices

- **A toggle draws each fn's source in its box,** highlighted and numbered as its file is.
- **A call's arrow leaves from its line.** An edge keeps its calls' lines already, so each line
  draws its own arrow from that row, entering the callee at its signature.
- **Ports in the layout.** `reef-layout`'s boxes gain ends at offsets along a side, so a route
  starts at its row. The plan's boxes keep none and lay out as before.

### As built

[C209](../overview.md) built it as designed, with these choices made along the way:

- **Ports beside the layout.** [`layout_ported`](code:crates/reef-layout/src/lib.rs::layout_ported)
  lays a graph out as `layout` does, then moves each ported end. With layers running top to
  bottom, the end goes onto the upright side facing the rest of its route, level with its
  [`Port`](code:crates/reef-layout/src/lib.rs::Port)'s offset, and runs down an 8 px leg beside the
  box to where `layout` left it, a drop to a group's border moved onto the leg with it. An edge
  with no ports keeps `layout`'s route, and `layout` itself is unchanged, so the plan draws as
  before and reef.js builds as it did.
- **Lines kept on arrows.** The index keeps the lines of each call from its edges' ends
  ([`Index::with_call_lines`](code:central/reef-service/src/code_graph.rs::Index::with_call_lines)),
  and an arrow from a fn drawn as itself keeps the lines of the calls it stands for, in order,
  a line twice for two calls on it ([`CodeArrow`](code:crates/reef-api/src/code.rs::CodeArrow)'s
  `lines`), in the whole graph and in a fn's calls graph. An arrow lifted to a group keeps none.
- **Source asked for, highlighted by line.** `/app/code-graph` and `/app/code-calls` take
  `code`, and with it
  [`Service::inline_code`](code:central/reef-service/src/service/code_graph.rs::Service::inline_code)
  reads the blob of each drawn fn's file once and gives its box
  [`CodeLines`](code:crates/reef-api/src/code.rs::CodeLines)
  ([`code_lines`](code:central/reef-service/src/code_graph/inlined.rs::code_lines)):
  - its span's lines, its attributes and doc comments with them, numbered from its first;
  - each line as runs of the six kinds the app's theme colours, highlighted line by line by
    [`highlight::lines`](code:crates/reef-render/src/highlight.rs::lines), each kind that of the
    innermost scope a theme rule colours, as nested spans would be;
  - a line past 100 characters cut with `…`;
  - and the line declaring it, the first writing `fn` and its own name, where arrows enter.

  The fns are highlighted across the cores, off the async threads.
- **Drawn as rows are.** [`Boxes::code`](code:crates/reef-draw/src/boxes.rs::Boxes::code) gives a
  box's code, none by default, and
  [`code_sized`](code:crates/reef-draw/src/markup.rs::code_sized) makes room for it under the
  pills, in place of the signature's rows, its numbers right-aligned before it.
  [`Scene::with_code`](code:crates/reef-draw/src/view.rs::Scene::with_code) splits each solid
  arrow from a box drawing code into one a line, counting the calls on that line, and lays them
  out with their ports. The canvas draws the code as
  [`code_svg`](code:crates/reef-draw/src/markup.rs::code_svg) does, and each arrow from a line
  names it in `data-line`.
- **Every arrow into a box drawing code enters at its head,** a use's too. Uses and implements
  still leave a box as a whole.
- **The bar's Code toggle** asks again with code, keeping the item selected where it was on
  screen, and the choice is kept per plan as
  [`CodeKept`](code:central/reef-app/src/code_graph/mod.rs::CodeKept)'s `inline_code`.
- **Within 100 ms.** This repo's largest module by items, `reef_api::code` (300 items), open in
  its crate with its code inlined, draws as 448 boxes, 852 arrows and 613 lines of code. It lays
  out in 3.3 ms (3.2 to 3.6) against 3.0 ms with code hidden, in a release build of the app
  (`check.py`'s `c209_the_largest_module_inlined_lays_out`), and in 1.7 ms natively. C205's three
  largest modules with their code inlined, 3,698 lines and 3,775 arrows, lay out in 20.6 ms. The
  service answers the largest module with its code in 28.6 ms (27.2 to 34.4), 197 KB.

## Following a value

### Design choices

- **Its facts, as [X12](../overview.md) chose them** ([What X12 found](#what-x12-found)), kept per blob
  in C192's facts:
  - each fn's params in order, as locals;
  - each call's receiver's and arguments' reads, each a local, how the slot holds it, and the call
    nested in the slot it is read through;
  - each binder's reads, and the call its value is the result of;
  - each fn's return points' reads.
- **From a param or a `let`:** the graph draws each fn the value is passed into, as which param,
  onward through each call it reaches, and back where a fn returns it into a caller's `let`. Each
  arrow is named by its param.
- **Call steps for a value held as itself:** passed plain, borrowed, copied, as a part, through a
  call that gives it back, or among a macro's tokens.
- **Maybe steps for a receiver.** A closure's captures, a struct built and a binder are followed
  once their faults are fixed and they meet 90% on X12's sample.
- **Lines lit when code is inlined:** each line that reads the value.
- **The walk at ingest, the steps on the service.** The client sends each blob's value facts with
  its items. The service builds each binding's uses, the params each fn gives back, and the steps,
  off the hook.

### What X12 found

`spikes/x12-values` walks each file's tree a second time, beside C192's facts, and lines its fns
up with C192's by order and name. It read this repo at `2587252` and shoal at `dbfb82e2`. Every
file lined up, and every call it found is a site C192 resolved.

| | This repo | shoal |
|---|---:|---:|
| Fns | 9,014 | 16,672 |
| Calls | 113,658 | 211,795 |
| Binders | 34,621 | 63,066 |
| Params a fn gives back | 1,814 | 3,985 |

**A read's form** is how an expression holds a local:
- **Plain, ref, clone:** the value itself; `&x`; or a pass-through method from a fixed list,
  `clone`, `into`, `as_ref`, `iter`, `lock` and the like.
- **Field:** `x.f`, `x[i]` and `x.unwrap()`.
- **Struct:** inside a struct, tuple, variant, array or `vec!` that is built.
- **Closure:** inside a closure.
- **Computed:** anything else. A read in a slot of a call nested in the slot keeps that call, and
  goes on only if its callee gives that param back.

**The units.** A unit is a value and a call slot naming it, found by name and scope alone, on a
call C192 resolves to a repo fn, or a fn's param its return points name. 192 were judged by
hand, blind to the facts:
- six a stratum a repo, drawn with a seeded generator;
- the strata by syntax, plus a few split by whether the facts follow the value there.

**The truth.** A step is right if the param holds the value:
- the value itself, a borrow of it or of a part, or a clone or conversion of it;
- or a struct, tuple, collection or closure holding it;
- never a value computed from it.

| | This repo: precision | recall | shoal: precision | recall |
|---|---:|---:|---:|---:|
| Every stratum's call steps, as read | 89% (75-96) | 75% (60-86) | 97% (85-99) | 74% (58-85) |
| Every stratum's maybe steps, as read | 74% (54-87) | 78% (63-88) | 91% (76-97) | 80% (65-90) |
| The followed strata's call steps | 100% (84-100) | 46% (32-62) | 100% (84-100) | 42% (28-57) |
| Every step of the followed and maybe-drawn strata | 74% (51-89) | 64% (48-77) | 91% (73-97) | 60% (45-74) |
| A param given back by a return | 100% (61-100) | 100% (61-100) | 100% (61-100) | 100% (61-100) |

A call step is a call C192 resolves to one fn, and maybe steps count each of several. Intervals
are 95% Wilson intervals over the weighted sample's effective size.

- **Plain, ref-clone, field, through and macro steps are right every time:**
  - this repo's call steps 28 of 28, and shoal's 29 of 29.
- **Seven wrong steps are the value facts' own faults:**
  - four count a closure argument's own param or `let` as captured;
  - two read a call nested in `vec![..]`'s tokens as held by the `vec`;
  - one gives a param back on one path but not this one.
- **Five are C192's:** a trait's own fn where the impl's was meant, and maybe edges beside the
  right one.
- **26 values aren't followed.** 15 pass through two calls or more: builders, getters, guards
  and adapters, such as `client.listing(id).copies(..)` or a builder's `.write_timeout(t)` then
  `.start()`. A write into `self` is no fact at all. The rest:
  - three are macro tokens past a lone local, a borrow, a field or a clone;
  - three are collections an iterator's closure builds;
  - three are callees that keep what they are passed only through calls of their own;
  - one is a local closure, and one a `match` building a binder's tuple.

| | This repo | shoal |
|---|---:|---:|
| C192's facts, bincode | 17.8 MiB | 34.6 MiB |
| The value facts, reads by local index | 5.3 MiB (30%) | 9.6 MiB (28%) |
| Steps: call, maybe | 44,761, 5,276 | 64,933, 28,107 |
| The whole repo's parse and C192's walk | 891 ms | 1,631 ms |
| The value walk, parsed already | 383 ms | 728 ms |
| Every use, give-back and step, over the whole repo | 127 ms | 246 ms |
| A commit's value walk and cache, last ten commits | 24 ms (0 to 69) | 11 ms (0 to 108) |
| Fns a chain reaches 8 calls deep, p99: call steps, maybe too | 63, 127 | 47, 113 |
| A chain's walk once steps are built, p99 | 0.13 ms | 0.15 ms |

On C204's ten one-file commits, the walk adds 2.3 ms a file (0.0 to 10.7). The slowest replayed
commit is shoal's, 26 files. It adds 108 ms where its own parse and facts take 198.

**The choice.** The rule was fixed before the figures:

- **A stratum is followed** if its call steps are at least 90% precise on each repo claiming
  any. One under that is drawn as maybe steps if it adds 15 points of recall, as X10's rule
  made a hybrid of a way that far ahead.
- **The targets** are the pooled figures rounded down to 5 points, a 100% set at 95% as X10 set
  C192's.
- **The facts fit the hook** only if the slowest commit adds at most 75 ms.

So:
- **Followed as call steps:** plain, ref-clone, field, through and macro.
- **Drawn as maybe steps:** receivers, +15 and +18 points. Their one wrong call step is C192's.
- **Left out:** closures, structs built and binders, for one fault or two each. C210 fixes the
  closure's and the macro's faults and scores again: by these units' counts, closures and
  structs then pass, and binders don't.
- **C210's targets, on X12's sample:**
  - call steps at least 95% precise on both repos;
  - finding at least 45% of this repo's values and 40% of shoal's;
  - with the receivers' maybe steps, at least 60% of each;
  - a return gives its param back at least 95% precisely.
- **The steps are built on the service.** The slowest commit's 108 ms is past 75, and every step
  built again takes 127 and 246 ms. The walk stays with the ingest, where C204's commits pay 0
  to 11 ms. A pass folded into C192's walk would cost less than the spike's own, which wasn't
  measured.
- **C208's 250-fn cap holds nearly every chain,** so it needs none of its own.

### As built

[C210](../overview.md) built it as designed, with these choices made along the way:

- **One parse at ingest.** Rust's
  [`code_values`](code:crates/reef/src/outline/rust.rs::Rust::code_values) parses a blob once,
  then reads its items, C192's facts and its values over the same tree
  ([`values::read`](code:crates/reef/src/outline/rust/values.rs::read), X12's walk ported). Each
  read is told its local: the innermost of the facts' locals in scope where it is, or its fn's
  `self`. A file whose fns don't line up with its facts' keeps none. Each blob carries
  [`CodeValues`](code:crates/reef-api/src/values.rs::CodeValues), so `CODE_VERSION` is 3 and every
  blob is sent again. A reef from C210 on is refused by an older reef-serve until it is upgraded.
- **X12's two faults fixed.**
  - A closure passed as an argument holds only what it captures: a read inside it whose local
    is bound inside it is dropped.
  - A call among a macro's tokens holds what it is passed only through its callee, as a call
    nested in an expression does
    ([`loose_reads`](code:crates/reef/src/outline/rust/values.rs::loose_reads)).
- **Calls stepped by their sites.** Each call and maybe edge keeps each call's line and column
  ([`CodeEdge`](code:crates/reef-api/src/code.rs::CodeEdge)'s `sites`, `EDGES_VERSION` 2), so the
  service steps from a call to exactly the fns it resolves to.
- **Built once, off the hook.** [`Index::chains`](code:central/reef-service/src/code_graph/values.rs::Index::chains)
  builds each binding's uses, the params each fn gives back (to a fixpoint) and the steps the
  first time they are asked for. The task the edges route spawns builds them for each branch's
  head as it keeps its reach.
- **What a step follows** ([`FOLLOWED`](code:central/reef-service/src/code_graph/values.rs::FOLLOWED)):
  - **Call steps:** a value passed plain, borrowed, copied or converted, as a part, moved into
    a struct or a closure, through a call that gives it back, or in any slot of a call among a
    macro's tokens, its receiver included, as X12's macro stratum held them. Closures and
    structs met the 90% rule once the faults were fixed: closures 3/3 and 2/2, structs 5/5 and
    5/5.
  - **Maybe steps:** any other receiver's, and every step of a call several fns may answer.
    They are followed only when asked.
  - **Not followed:** a binder, but for the `let` a fn gives the value back into. A trait's own
    fn steps on to each impl's, as a fn's calls do.
- **Drawn as a fn's calls are.**
  - [`CodeCalls`](code:crates/reef-api/src/code.rs::CodeCalls)'s `value` names the param or
    `let`: its name, then `#2` and on for a name the fn binds again, its params first. With it,
    `/app/code-calls` answers [`Index::values`](code:central/reef-service/src/code_graph/values.rs::Index::values),
    which shares C208's grouping, cap, folding and opening in place.
  - Each arrow's `label` is its callee's param pattern, `mut` left off. A give-back's label is
    `↩` and the `let` it comes back into. Each fn's `lit` holds the lines that read the value.
  - A fn's panel lists its params and `let`s under **Values**
    ([`CodeItemView`](code:crates/reef-api/src/code.rs::CodeItemView)'s `values`).
  - The app keeps the labels and the lit lines beside the scene
    ([`CodeBoxes::marks`](code:central/reef-app/src/code_graph/mod.rs::CodeBoxes::marks)), so
    reef.js is unchanged. A label is drawn at the middle of its arrow's route, and a lit line
    over a band.
- **2 MiB of text a blob, up from 1.** 12 of shoal's 96 units on X12's sample are in
  `shoal/tests/cluster_fixture.rs`, 1.74 MB. No ingest read it, so no value there could be
  followed, while X12's walk read every file. [`CODE_TEXT_MAX`](code:crates/reef-api/src/code.rs::CODE_TEXT_MAX)
  is now 2 MiB, under shoal's 4 MiB a scan page. A blob that large is kept with its values and
  read back across a restart, on shoal and the twin (`a_blob_near_the_most_text_is_kept_with_its_values`).
- **On X12's sample**, scored as X12 scored it, the service's own chains asked at each unit's
  call ([`x12_sample.rs`](code:central/reef-service/tests/x12_sample.rs::c210s_steps_meet_x12s_targets),
  `spikes/x12-values/runs/c210.md`):

  | | This repo: precision | recall | shoal: precision | recall |
  |---|---:|---:|---:|---:|
  | Call steps | 100% (86-100) | 50% (35-65) | 100% (86-100) | 45% (31-61) |
  | With the maybe steps | 76% (53-90) | 68% (53-81) | 92% (75-98) | 65% (49-78) |
  | A param given back by a return | 100% (61-100) | 100% (61-100) | 100% (61-100) | 100% (61-100) |
- **Within 250 ms an ingest.** On C204's ten one-file commits, timed twice in one sitting with a
  release `reef` from before and one from after against one release `reef-serve`, one commit's
  ingest takes 143.5 ms (69 to 239) against 130.5 ms (63 to 198) before. A whole ingest of this
  repo at `7a66983` takes 2,198 ms (2,173 to 2,207) against 1,500 ms (1,469 to 1,516): each blob
  read for the first time now walks its facts and its values beside its items, one blob at a
  time.
