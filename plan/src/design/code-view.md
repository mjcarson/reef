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
  commit lacks is left out, so a reader's set outlives an ingest that drops a module.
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
  panel go through it, and so does **Find**, which ranks every crate, module and item of the
  commit by name and path, exact, then prefix, then contained
  ([`Index::found`](code:central/reef-service/src/code_graph.rs::Index::found)), until
  [C206](../overview.md) searches code by words and meaning.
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

## Code search

### Design choices

- **Its model chosen by [X11](../overview.md),** which judges bge-small against code-trained models on
  queries over this repo and shoal, and prices each.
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

## Code inlined

### Design choices

- **A toggle draws each fn's source in its box,** highlighted and numbered as its file is.
- **A call's arrow leaves from its line.** An edge keeps its calls' lines already, so each line
  draws its own arrow from that row, entering the callee at its signature.
- **Ports in the layout.** `reef-layout`'s boxes gain ends at offsets along a side, so a route
  starts at its row. The plan's boxes keep none and lay out as before.

## Following a value

### Design choices

- **Its facts chosen by [X12](../overview.md),** which judges chains of values through calls on this
  repo and shoal, and prices the facts the parse would keep: each call's arguments by position, a
  fn's params in order, what a call's result is bound to and what a fn returns.
- **From a param or a `let`:** the graph draws each fn the value is passed into, as which param,
  onward through each call it reaches, and back where a fn returns it into a caller's `let`. Each
  arrow is named by its param.
- **Lines lit when code is inlined:** each line that reads the value.
- **Within the hook's 250 ms,** as every ingest is.
