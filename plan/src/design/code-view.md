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
