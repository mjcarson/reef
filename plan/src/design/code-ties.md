# Docs tied to code

## Context

A note or a page that describes code can drift from it, and nothing tells a reader so until
what it says turns out wrong. [C177](../overview.md) flags a note once a repo path it links has
changed since it was written. It compares whole files, so any edit of a linked file flags the
note: a comment, a reformat or a new function beside the one it describes. Pages aren't judged
at all, and nothing ties a sentence to the item it is about.

reef already reads Rust. C101's outline (`crates/reef/src/outline/`) walks a file with
tree-sitter-rust and finds its structs, enums, traits, impls with their owner and trait,
members, modules and fns, each with its span. Today it keeps only the items a diff changed, and
names them by their inline modules alone. `NamedTest::place`
(`crates/reef-api/src/test_result.rs`) already turns a file's path into its module path.

Nothing maps tests to the code they check. A test run keeps each test's outcome for its node,
but not the commit it ran at, nor how long it took, and there is no coverage tooling. The
canvas draws the plan alone: `reef-layout` is generic, but `reef-draw`'s `Scene` and the app's
`Diagram` read a plan's fields. It has been tried on up to 366 nodes, and its layout reruns in
full on every toggle. This repo has 416 Rust files, about 245k lines and about 10k items.

[M20](../overview.md) ties sections of notes and pages to Rust items held in central reef. A section
is flagged only when its item's interface changes, and the agent clears flags as it commits.
The code shows as a graph, and a change runs only the tests that reach it.

### Design choices

- **Rust only, through `Grammar`.** The outline's `Grammar` trait is the seam for other
  languages, so nothing here is written for Rust alone but the grammar.
- **False positives cost the user nothing.** A flag that is wrong is cleared by the agent as it
  commits, never by a person, and a flag never refuses a write. People see only what the agent
  left.
- **The code lives in shoal.** The CLI ingests each commit's items, with their source, so the
  service shows, judges and graphs code without cloning or parsing a repo.

## Code in central reef

Every view here needs the code at a commit: its items, their source and their fingerprints.
Parsing a repo is no work for the service, even one whose clone it keeps, so the code is sent
to it, as a node's changes are ([C186](../overview.md)).

### Design choices

- **Ingested by the CLI, as a capture is.** `reef code ingest` reads the local checkout alone,
  and reef-service never clones or parses a repo, as
  [Capturing a node's changes](code-and-comments.md#capturing-a-nodes-changes) has it.
- **On every commit, by the post-commit hook.** The hook drafts only the node a worktree is on,
  so ingest is a path of its own there, run on every commit, a node started or not, a merge's
  included. It skips a rebase's picks, as drafting does, and post-rewrite ingests once the
  rebase ends. A fast-forward or a pull makes no commit, so post-merge ingests what it left. An
  ingest that fails is said, and never fails the commit or stops the draft.
- **Stored by file blob.** A file's text and items are kept once for its git blob, so two
  commits that share a file share its row, and an ingest sends only the blobs the service lacks,
  asked by their keys alone. A commit's own row is its parents and its tree's Rust paths, blobs
  and module paths, since where a file sits names its module, not what it holds. It is kept
  only once every blob it names is.
- **Keyed by the walker's version** too, so a walker that finds or fingerprints differently sends
  its blobs again, beside what an older one kept, rather than reading it.
- **Each item keeps:**
  - its path within its crate, such as `reef::outline::rust::Rust::items`, from the file's
    module path and its inline modules
  - its kind, its owner and the trait it implements, and its span in its file
  - its source text, its doc comments and attributes included
  - its signature and body fingerprints ([Fingerprints](#fingerprints))
  - an enum's variants and a struct's named fields as items of their own, so a tie can name one
- **Read at the newest commit ingested on the plan's branch.** A local project and a URL
  project read the same. The commits' parents, kept with each, let the service walk history
  with no repo.
- **Run by hand too.** `reef code ingest` in a checkout whose hooks aren't installed ingests
  its HEAD, sending what the service lacks.
- **A new store table moves the schema id,** pinned in three places
  ([schema-pins](note:schema-pins)).

## Ties

A tie says that a section describes an item, so the section may be out of date once the item
changes ([C187](../overview.md)).

### Design choices

- **A `code:` link names an item by its file and its path in it:**
  `code:crates/reef/src/outline/rust.rs::Rust::items`. The file keeps two items of the same name
  in different crates apart, and lets a reader find it.
  - `<T as Trait>::m` picks a trait's method on a type, where `T::m` would be ambiguous.
  - `T::Variant` or `T::field` names one variant or field of a type, which the tie watches
    alone, as `Edited::Promoted` does.
  - `?body` asks the tie to watch the item's body as well as its signature.
- **A tie goes where its text is.** In a note, it is one of its `links:`. In a page, it is a
  link in the text of a section, and it belongs to the nearest heading above it: a section's
  own text runs to the next heading of any level, as X9 measured. The text before a page's
  first heading is a section of its own, of anchor `""`, and reading a span such as `#ties`
  gathers its subsections' ties.
- **Stamped by the writer's checkout, as C177's notes are.** A tie's item is often one the
  writer's own commit adds or changes, which the service hasn't ingested yet, so the CLI
  resolves the link and fingerprints the item from the worktree as it is.
  - A note's `written` gains each tied item's fingerprints, beside its paths' objects.
  - A store page keeps its sections' stamps in a new `TieRow`, keyed by project, plan, page and
    anchor, since a page's text has no key to hold them.
  - A repo doc's section is stamped again by the post-commit hook when a commit changes its
    text, since no put writes it.
- **An unresolved link is a problem,** like any unknown link, and names the closest items by
  their paths, so a typo is caught as it is written.

## Fingerprints

What should flag a section decides whether flags are worth reading. One that flags on every
edit of its file buries the real ones, as C177's do. [X9](../overview.md) measures how often each kind
of change hits real ties and how often it matters, and fixes the fingerprints C186 keeps.

### Design choices

- **Normalized tokens.** A fingerprint hashes the item's tokens as tree-sitter reads them,
  comments and doc comments dropped, so whitespace, comments and formatting never count. So do
  attributes, which X9 found move nothing a section says.
- **The signature by default.** A tie watches its item's interface:
  - a fn's everything but its block
  - a struct's header and its public fields, an enum's or a union's whole definition, and a
    type alias's
  - a constant's or a static's name and type, its value being its body
  - a trait's or an impl's header and its members' signatures
  - a module's public items' signatures

  A change inside a fn's body, to a private field, or to a constant's value leaves its ties
  alone.
- **The body when asked.** A `?body` tie watches all of the item's tokens. That suits a section
  that describes how a fn works rather than how it is called, or what a constant's value is.
- **A member watched alone.** Each variant of an enum and each named field of a struct keeps its
  own fingerprint, its every token, so a tie that names one isn't flagged by its siblings.

### What X9 found

X9 (`spikes/x9-ties`) tied 508 items by hand to the 83
sections that name them, across the design pages, the notes and `docs/src/internals`. It
replayed this repo's 210 commits over them: each commit is a whole node. It then judged 124 of
the flags, a stratified sample, by one rule: did the commit change something the section says
about the item?

| Trigger | Tie flags per 100 commits | Sections flagged per 100 | Precision | Recall |
|---|---:|---:|---:|---:|
| Any change to the file, as C177 judges | 2,190 | 755 | 8% | 100% |
| Any change to the tokens | 557 | 362 | 24% | 71% |
| The signature | 295 | 206 | 24% | 38% |
| The signature, the body where asked, as first designed | 377 | 247 | 35% | 71% |
| As the choices above now have it | 267 | 180 | 47% | 68% |

Recall is of the needed flags among those the file trigger raises.

- **The file is noise.** Three of four file flags left the item's tokens alone, and 1 of 30
  judged was needed.
- **The body matters where the section asks for it.** A body change was needed 11 times of 15
  on a tie whose section says how its item works, and 0 of 10 elsewhere. So the signature stays
  the default, and `?body` is the writer's call. 152 of the 508 ties take it, most in
  `docs/src/internals`, whose bullets say how things work.
- **A type's whole definition flagged too widely.** Of 359 flags on types and constants, 21% were
  needed. The rest came mostly from three sources, each now left out:
  - **Pins.** `SCHEMA_ID` and `TABLES` moved 114 times, and none of 7 judged was needed.
  - **Siblings of the named member.** `Edited` gained variants 50 times beside the one each
    section names, and 1 of 8 was needed.
  - **Private fields.** 56 flags, none of 8 needed.

  Leaving these out loses 3 points of recall.
- **Attributes count for nothing either way:** one more flag in 210 commits.
- **Moves are rare and worth a flag:** 16, 9 of 15 needed. 10 kept their body, 4 were a file
  renamed with the item unchanged, and 2 changed both name and body (`Store::shared` to
  `Service::shared`), found only by their kind and name.
- **Big sections draw the flags.** Four sections of `docs/src/internals` drew 195 of the 519
  sections flagged under the first design: the central workspace's, whose ties are its crates'
  public modules, the JSON API's, whose route table holds 114 ties, the service's and the
  store's. A tie's flag should name its item, so a big section's reader knows where to look.
- **Replayed backward, so "needed" includes what brought the code to what the section says.**
  The ties were written at HEAD, so a needed flag is often the commit that added the variant a
  section names or the check it describes. Forward, that is a section written ahead of its code,
  as a design page is.

## Judging

A tied section is judged against its item at the plan's newest ingested commit
([C188](../overview.md)).

### Design choices

- **By the service, from the store alone.** The watched fingerprint at that commit is compared
  with the stamp, and no repo is read.
- **Fresh, changed, gone or moved.**
  - The same fingerprint is fresh.
  - Another is **changed**.
  - No item at the tie's path is **gone**.
  - **Moved** is gone, with an item of the same body fingerprint under another name or path,
    or failing that the one item of the same kind and name, which is offered as the tie's new
    place. X9 found 2 of 16 moves by name alone.
- **Not judged before the writer's commit is ingested.** A stamp's commit that the newest
  ingested commit on the branch doesn't reach is not judged, so a section isn't flagged before
  its own work lands. The walk back follows the ingested commits' parents, kept in memory once
  read, since a kept commit's parents never change.
- **Nor for the writer's own edits.** An item as it was at the stamp's commit is fresh, as a
  path is for C177: the uncommitted edit the section was written against hasn't landed yet.
- **Shown wherever a section is read:** `reef note ls` and `get`, `reef link ls`, search
  hits, the notes next_task hands a node, a note's page and a node's notes in the app, and
  `reef check`. A page section's flags show in the app with its code ([C191](../overview.md)). As
  with C177, a flag is a problem check lists, never one a write is refused for.
- **Cleared by saying it still holds.** `reef link confirm`, or the note tool's `confirm`,
  stamps a section again at the writer's checkout, and so does editing its text.

## Ties at commit

The agent that changed the code knows best whether a section still holds, so it deals with each
flag as it commits ([C189](../overview.md)).

### Design choices

- **Found from the node's diff, before the commit.** Finishing a node lists the sections tied
  to items its diff changed in a way their ties watch. C101's outline gives both sides of each
  changed item, so nothing waits on an ingest.
- **next_task's finishing steps say to update or confirm each.** The agent edits a section
  that no longer holds and confirms one that does.
- **Stop holds the turn once,** naming the sections still unconfirmed and unchanged, as it
  does for a background task left running. It never holds twice, so a section the agent leaves
  can't trap the loop, and what it left is flagged for people.
- **A body or comment change alone holds nothing,** unless a tie watches the body.

## Suggested ties

A tie written by hand is one a writer remembered to write. Suggestions find the ones they
didn't ([C190](../overview.md)).

### Design choices

- **Offered, never made unasked.** `reef link suggest` lists the offers, and the agent accepts
  or drops each. An accepted offer is stamped like any tie.
- **Two sources:**
  - a backticked name in a section that resolves to exactly one item
  - an item a node changed that the node's own new notes or sections name
- **Unique only.** A name that resolves to two items is never offered, since a wrong tie is a
  false flag later.

## A section's code in the app

A reader should see the code a section describes beside it, and what changed when it is
flagged ([C191](../overview.md)).

### Design choices

- **Listed with its section.** A note's page and a page section's sidebar list the items tied
  to them, each flagged or not.
  - A tied section's heading has a mark of how many items it ties and how many are flagged.
    The mark opens the section's sidebar: a panel at the docs pane's right edge.
  - A note's page lists its items below its text.
- **Opened from the store,** highlighted with C126's syntect (`reef-render/src/highlight.rs`).
  No repo is read.
- **A flagged item shows its diff since its stamp,** from the stamp's ingested source to
  today's, with a Confirm button that stamps it again.
- **Confirm stamps that one tie, at the commit shown.**
  - The app has no checkout, so the tie is stamped from the store, at the newest ingested
    commit the reader was shown. It is refused once a newer one is ingested.
  - The tie keeps that commit as its own, beside its section's or note's. The section's other
    flags stand, and a later change diffs from it.
  - A gone or moved item can't be confirmed, since its link no longer names it: the section
    wants an edit.

## The code graph

A code base is easier to follow as a graph of its items and the edges between them, and the
same edges find the tests a change needs ([C192](../overview.md), [C194](../overview.md)).

### Design choices

- **Edges from the parse, as [X10](../overview.md) chose:** contains, calls, uses and implements,
  all from tree-sitter. A call resolves by its file's `use` lines and module paths, `pub use`
  lines followed, and a method by its receiver's type, read from `self`, params, fields,
  `let`s, what a call returns, `?` and `unwrap`. An untyped receiver's method whose name std
  defines is std's. Uses and implements resolve their types' paths as calls do. No build and no
  toolchain: the CLI resolves a commit's edges as it ingests it.
- **One fn left is a call edge, several are maybe edges.** A site its narrowing leaves with
  several fns keeps a maybe edge to each. The graph draws call edges, and reach follows both.
- **Updated per commit,** for the blobs it changed: their sites resolve again, and so does each
  site elsewhere whose callee's name an item of theirs has, before or after. Every other blob's
  parse is kept in a cache by blob.
- **One level at a time.** About 10k items is far past the 366 nodes the canvas has drawn. So
  the view opens crates, then a crate's modules, then a module's items with their edges, their
  outside neighbours faded. [C203](../overview.md) opens them in place instead, on one canvas
  ([Opened in place](code-view.md#opened-in-place)).
- **The canvas made generic first** ([C193](../overview.md)). `reef-draw`'s `Scene`, `markup` and
  the app's `Diagram` take a graph whose boxes give their own label, kind and badges, so the
  code graph reuses the layout, camera, groups and search, and the plan draws as before.
- **Badged by ties and flags.** A click shows the item's source, its sections and its tests in
  the sidebar.

### What X10 found

X10 (`spikes/x10-edges`) found every call site in the fns of this repo (85,311 in 368 files)
and of shoal (213,011 in 874 files) with tree-sitter: a call on a path, a method call, and
`name (` among a macro's tokens. It resolved each site four ways:

- **Names:** the file's `use` lines and module paths, `pub use` lines followed, then any item
  whose path ends with the one written; a method by its name alone.
- **Typed:** names, with a method's receiver typed from the parse: `self`, params, fields,
  `let`s, what a call returns, `?` and `unwrap`. An untyped receiver's method whose name std
  defines is std's.
- **rustdoc:** typed, with rustdoc's JSON answering what it resolves: re-exports, a type's impls,
  and the types in signatures.
- **SCIP:** rust-analyzer's occurrence at the site's name, mapped to its definition's item.

It then drew 170 sites from strata, 85 a repo, and judged each by reading the code, blind to
the ways. A site's truth is the repo's fn it calls: an impl's method where the receiver's type
is known, the trait's own fn where it is generic or `dyn`. Each stratum is weighted by its size.

| Way | This repo: precision | Recall | shoal: precision | Recall |
|---|---:|---:|---:|---:|
| Names, an edge where one fn is left | 71% | 75% | 93% | 56% |
| Typed, an edge where one fn is left | 100% | 95% | 100% | 83% |
| Typed, an edge to every fn left | 91% | 100% | 78% | 96% |
| rustdoc, an edge where one fn is left | 100% | 95% | 100% | 86% |
| SCIP | 100% | 99% | 100% | 96% |

The 95% intervals are about ±10 points (`spikes/x10-edges/runs/score.md`). Over all 298k sites,
typed's one-fn edges are SCIP's 97% of the time in both repos, and find 92% of SCIP's edges in
this repo and 83% in shoal.

| Way | From nothing: this repo | shoal | After a commit: this repo | shoal | Peak memory |
|---|---:|---:|---:|---:|---:|
| Typed | 0.7 s | 1.8 s | 51-123 ms | 195-281 ms | 149 MiB |
| rustdoc | 51 s | 34 s | 5-19 s | 4-22 s | 2.8 GiB |
| SCIP | 180 s | 122 s | 153-171 s | 117 s | 9.1 GiB |

This repo's figures are its two workspaces together, and a commit reruns each it touches. The
parse's update resolves every site again; resolving only those a commit could change takes it
to 8-98 ms and 22-185 ms.

- **The parse is right when it is sure.** Typed's one-fn edges were wrong at 3 of the 170 sites,
  all in a stratum of about 50 sites a repo, where a path's last resort reached another crate.
  Its misses are receivers it can't type: a tuple or tuple-struct pattern, a `for` loop's
  binding, a closure's param, a return it can't read; on shoal, about a quarter of its method
  calls.
- **Every fn left catches the rest.** Where typed can't pick one, an edge to every fn of the name
  its narrowing left finds 96% to 100% of the calls, at 78% to 91% precision.
- **SCIP never gave a wrong edge in the sample, only none:** in code behind a feature
  rust-analyzer didn't turn on, a module mounted by `#[path]`, and crates outside the workspace.
  Its symbols name a package, not a target, so same-named fns in two of a package's test files
  are one symbol ([scip-rustdoc-edges](note:scip-rustdoc-edges)). It costs a toolchain, every
  build script and proc macro run, minutes and gigabytes per workspace, and it has no
  incremental mode: a commit reindexes each workspace it touches.
- **rustdoc adds 1 to 3 points** over typed, since a call's receiver is typed in a body rustdoc
  never reads. It keeps no private `use` and never sees `cfg(test)` code or `tests/`, where reach
  starts. It costs a nightly check of every dependency.
- **Names alone is noise for methods:** a method's name is shared too widely to guess from.
- **Three of typed's faults are fixable:** a `let`'s name read as in scope in its own value, a
  closure's param not read as a local, and a path's last resort reaching into a crate the
  caller's crate doesn't depend on.

So the parse it is, and no hybrid. It alone fits the post-commit hook's 250 ms
([C186](../overview.md)): on this repo resolving every site again, and on shoal resolving only those
a commit could change. Its one-fn edges are as precise as SCIP's, and with the maybe edges it
finds as many calls.
SCIP's lead over the one-fn edges, 4 and 13 points, is under the 15 that would have made a
hybrid. [C192](../overview.md)'s targets, on X10's sample: call edges at least 95% precise on both
repos, finding at least 90% of this repo's calls and 80% of shoal's, and with the maybe edges at
least 95% of each.

### As built

[C192](../overview.md) built the typed parse into the Rust grammar (`crates/reef/src/outline/rust/`:
`facts.rs`, `resolve.rs`, `reach.rs`, `edges.rs`), behind `Grammar::edges`.

- **One tree names both.** A file's facts are read from the tree the ingest's walk names its
  items in, so an edge's ends are named exactly as [C186](../overview.md)'s items are. An item
  declared in a fn's body, such as a test's own struct, is resolved, and an edge to it lands on
  the item around it.
- **X10's faults fixed:** a `let`'s name in scope from its statement's end to its block's, a
  closure's params as locals, each name of a tuple or tuple-struct pattern given its element's
  type (`State(serves): State<S>`), the names `for`, `if let`, `while let` and match arms bind,
  and every lookup, not only the last resort, limited to the crates its caller's manifest depends
  on, a crate being a package's directory and a name.
- **On X10's sample** (`crates/reef/tests/x10_sample.rs`, `spikes/x10-edges/runs/c192.md`):
  call edges 100% precise on both repos, finding 100% of this repo's calls and 88% of shoal's,
  and with the maybe edges 100% and 98%.
- **Kept by content, as blobs are.** Each file's edges out are a set named by its SHA-256
  (`CodeEdgesRow`), and a commit keeps each file's set's id (`CodeCommitEdgesRow`), so a commit
  sends only the sets that changed. The service builds an item's edges both ways from the
  commit's sets, once a commit.
- **What a commit resolves again.** X10's rule, a callee's name an item of the changed files
  has, misses a field's type changed and a re-export moved, and naming every item of a changed
  file resolved 60% to 90% of this repo's references again. So a changed file's names are those
  of the items it added, removed or reshaped (their signature, fields, impl or bounds), and those
  its changed `use` and `mod` lines bring in. A reference resolves again where its file changed,
  where it writes one of those names, or where its item reads its types through one: its owner,
  trait, bounds, signature or locals. An outcome kept into a changed file moves to its item's
  new place, by kind, module, owner, name and place among those. Replayed over this repo's last
  30 commits (`crates/reef/tests/edges_history.rs`), each update read exactly as a whole resolve.
- **Kept in the repo's git dir**, `reef/code/rust` in its common dir: each blob's facts and each
  commit's resolution, read and parsed on a few threads. A changed manifest, no parent's
  resolution, or 32 updates in a row resolve everything again.
- **Within the hook's 250 ms.** Timed as C186's were, a commit that adds a fn to one file is
  ingested, edges and all, in 64 to 133 ms, 120 ms the median, against C186's 51 ms without
  edges; a whole ingest of this repo takes 1.5 s, against 1.06 s.

[C193](../overview.md) made the canvas draw any graph, ready for the code graph:

- **Two traits, the plan implementing both.** [`reef_model::Shape`](code:crates/reef-model/src/view.rs::Shape) is the structure: `roots`,
  `children`, `parent`, and `arrows_to` a box, solid or dashed, with `visible` laying out what a
  view shows. `reef_draw::Boxes` is each box's look: its `id`, `label`, `kind`, `badge`, `state`
  class and `count`. A code graph implements them, and [`Scene::of`](code:crates/reef-draw/src/view.rs::Scene::of), [`markup::diagram`](code:crates/reef-draw/src/markup.rs::diagram), `search`
  and the app's [`Diagram`](code:central/reef-app/src/canvas/diagram.rs::Diagram) draw it, with the plan's layout, camera, groups and search.
- **Pills come apart from the graph,** as a closure from a box and whether it is drawn collapsed,
  each `Pill` carrying its whole class, so a code graph's ties and flags draw as the plan's
  acceptance pills do. The plan draws as before: reef-view's markup and the app's canvas are
  unchanged.

[C194](../overview.md) drew the code graph in the app, as **Code** in a plan's bar:

- **A fourth view.** Code comes after the timeline in the corner button's turn, so it moves to
  the sidebar as the graph, the docs and the timeline do, its level, camera and selection
  carried over ([Any view in the sidebar](app.md#any-view-in-the-sidebar)).
- **A crate is a package's directory and a name.** No manifest is kept, so a file's package is
  its path before its `src/`, `tests/`, `benches/` or `examples/`, or its `build.rs`
  ([`package_dir`](code:central/reef-service/src/code_graph.rs::package_dir)), and its crate
  that and its module path's first segment, so each integration test is a crate of its own and
  two packages' `tests/remote.rs` are two. An item's module is its file's, and the inline module
  its name starts with. This repo at C193 is 82 crates and 675 modules.
- **Indexed once a commit.** The service indexes a commit's items, modules and crates, and its
  edges both ways, from the store alone
  ([`Index::build`](code:central/reef-service/src/code_graph.rs::Index::build)), and keeps the
  newest commit's per project, as the edges are kept.
- **One level at a time, its neighbours as ghosts.** A level is answered as its focus box,
  holding what it opens, then each box outside joined to one of them by a call, a use or an
  implements, as a box in no group, so `Scene::of` with the focus as its root and ghosts on
  draws them faded, and reef-draw, reef-model and reef-layout are unchanged. Every crate's level
  has no focus. A crate's holds its modules, the crates around them outside; a module's holds
  its items, each type its variants, fields and the methods its impls in the module give it,
  an impl of a type from elsewhere a group of its own, and the items around them outside.
  [C203](../overview.md) replaced the levels with one graph whose crates and modules open in place,
  each edge drawn between the nearest boxes shown
  ([Opened in place](code-view.md#opened-in-place)).
- **Calls solid, uses and implements dashed.** Maybe calls aren't drawn, and contains are the
  groups. An arrow stands for every edge between its two boxes.
- **Badged by ties.** Each tie of the plan's pages and repo docs, its project's pages and the
  notes its reader reads names its item today
  ([`Index::tied`](code:central/reef-service/src/code_graph.rs::Index::tied)): a moved one the
  item it moved to, a gone one none. A box's pills count the ties naming it, or the items it
  holds, and those flagged, and a test fn says so.
- **An item's panel** shows its source highlighted, the sections and notes that tie it, each
  opening in the docs beside the graph, the tests that reach it and its edges both ways, each
  opening its module with it selected.
- **Tests found live.** The tests that reach an item were found as its panel opened, by a walk
  back over calls, maybe calls and uses, stepping only through fns, so a test that passes a fn
  as a value, as a route does its handler, reaches it. [C195](../overview.md) turned the walk
  forward from each test fn, added the step from a trait's own fn to its impls', and keeps what
  it finds per ingest ([Reach as built](#reach-as-built)), which
  [`Index::tests_reaching`](code:central/reef-service/src/code_graph.rs::Index::tests_reaching)
  reads.
- **Far inside 100 ms.** This repo's largest module by its items, `reef::cli`, is 275 items,
  drawn with the 331 items around it as 607 boxes and 875 arrows. Opened ten times in a release
  build of the app, it lays out in 3.0 ms, 2.8 to 5.7 (`check.py`'s
  `c194_the_largest_module_lays_out`, which C203's `c203_the_largest_modules_open_lay_out`
  replaced). Laid out natively (`reef-app/examples/code_layout.rs`),
  `reef_service::api`, the most arrows at 739 boxes and 1,629, takes 5.1 ms, so a level of a
  module never needs its outside items drawn by their module instead.

## Tests and the code they reach

A change to one fn reruns the whole suite today. A map from tests to the items they run lets a
change run only the tests it needs, as long as it never leaves out one that would fail
([C195](../overview.md), [C196](../overview.md), [C197](../overview.md)).

### Design choices

- **Two maps, used together.**
  - **Reach** follows call and maybe edges from each test fn, at every ingest, and from a
    trait's own fn to each impl's, since a generic or `dyn` call's edge is to the trait's fn. It
    is cheap and current, but misses what no edge sees: an operator's impl, a `Drop`, a
    `Deref`, and the calls a macro writes.
  - **Coverage** is what a test ran. It is precise for its commit, but costly, so it is run now
    and then.
- **Coverage by `reef test --map`.** It runs the suite under nextest, a process a test, with
  `-C instrument-coverage` and a profile for each process. llvm-cov's exported regions are
  matched to item spans, and each test keeps the items it ran at that commit. With no llvm
  tools it says what to install and runs nothing.
- **Test runs record their commit,** which they don't today, so a map is known by its age.
- **`reef test --affected`** runs every test whose coverage or reach holds an item changed
  since the base. It also always runs:
  - a test whose own fn changed or is new, rather than every test of a changed test file,
    settled with the user in C197's plan: a changed helper reaches its tests through the maps
  - a test no map knows
  - for a changed file no map speaks for, its package's tests and its dependents', and the whole
    suite for a cargo file; a file outside every package the run builds, such as `docs/` and
    `plan/`, is left out, settled with the user in C197's plan
- **It says which map it used and how old it is.**
- **Safety measured by replay, coverage as the truth,** settled with the user in C197's plan. On
  this repo every commit was committed green, so whole runs at its last 100 would fail almost
  nothing. So at each, `reef-api`'s tests are mapped, and each test that ran an item the commit
  changed, a test a fault there would fail, must be chosen from its parent.

### Reach as built

[C195](../overview.md) walks and keeps each test fn's reach (`central/reef-service/src/code_graph/reach.rs`,
`store/reach.rs`, `service/reach.rs`):

- **A walk forward from each test fn** over calls, maybe calls and uses, stepping on only from
  fns, and from a trait's own fn on to each impl's by the implements edges into it, so a generic
  or `dyn` call reaches every impl's method, a step past the trait's fn
  ([`Index::reach_of`](code:central/reef-service/src/code_graph/reach.rs::Index::reach_of)).
  Each item it reaches keeps its steps, the fewest, and the panel lists an item's tests nearest
  first, as C194's walk back did.
- **Kept for each branch's newest commit,** settled with the user over keeping every commit's,
  whose broad tests' reach most commits change whole. A commit's rows are one range of its
  project's partition ([`CodeReachRow`](code:central/reef-service/src/schema.rs::CodeReachRow)): a row per test fn, its items by file and name, and the
  commit's own, written last, saying the walk's and the edges' versions and how many test rows
  there are, so a reach cut short reads as none
  ([`Store::keep_reach`](code:central/reef-service/src/store/reach.rs::Store::keep_reach)).
  Keeping one lets go of the reach of every commit that is no branch's newest any more.
- **Kept after the ingest answers.** The route that puts a commit's edges keeps its reach in a
  task of its own
  ([`Service::keep_reach`](code:central/reef-service/src/service/reach.rs::Service::keep_reach)),
  one at a time for each project, so the post-commit hook waits on none of it, and
  `Service::reach_settled` waits for the keeps still pending.
- **Read as the commit is indexed.** The code graph's index reads its commit's kept reach when
  this walk's version kept it over these edges', and else walks it, as for a commit no branch
  has as its newest or one ingested before C195.
- **This repo at C194,** cloned and ingested whole into the twin
  (`central/reef-service/tests/cli.rs`'s [`this_repos_reach_is_kept_timed`](code:central/reef-service/tests/cli.rs::this_repos_reach_is_kept_timed), a release build):
  1,161 test fns reaching 686,367 items in all, median 32, p90 3,462 and at most 3,725, kept as
  1,162 rows of 14.9 MB. X10's call sites alone had made it half that; the uses edges and the
  trait step widen the broad tests, whose reach shares one core of about 3,500 items. The keep
  took 241 ms after the whole ingest's 1.9 s answered (1.9 s in a debug build), and the kept
  reach read back in 32 ms.

### Coverage as built

[C196](../overview.md) runs the suite under coverage and keeps what each test ran
(`crates/reef/src/test_run/map.rs`, `central/reef-service/src/store/coverage.rs`), and every
test run records the commit its checkout's HEAD was at:

- **Only the checkout's own crates are instrumented,** by a rustc wrapper that adds
  `-C instrument-coverage` where a crate's `CARGO_MANIFEST_DIR` is in the checkout, never to a
  build script or a proc-macro. `RUSTFLAGS` would have replaced central's `-Ctarget-cpu=native`,
  which gxhash needs, and instrumented every registry crate as well. The build goes to
  `<target>/reef-map/target`, apart from plain builds, since cargo's fingerprint never sees a
  wrapper.
- **A profile for each test,** by a target runner that points `LLVM_PROFILE_FILE` at a directory
  of the test's own, from the `NEXTEST_BINARY_ID` and `NEXTEST_TEST_NAME` nextest gives each
  test's process, so every process the test starts writes there, one file a binary.
- **Merged as each test ends, placed once a binary.** Each test's raw profiles are merged into a
  sparse text profile, which names only the functions that ran. One `llvm-cov export` of each
  binary places each function by its first code region, in the innermost item whose span holds
  that line as the worktree's file reads
  ([`Items::place`](code:crates/reef/src/test_run/map.rs::Items::place)). A test's items are the
  functions its profile names. So an impl's method called through a trait object, and an
  operator's, are held by the tests that ran them, which reach never sees.
- **Innermost items only.** A method is kept, not its impl nor its module, so `--affected`
  ([C197](../overview.md)) widens a changed item to the items it holds.
- **Kept at HEAD, newest per branch**
  ([`Store::keep_coverage`](code:central/reef-service/src/store/coverage.rs::Store::keep_coverage)),
  settled with the user: a row a test, keyed by its binary's id and its name, holding its own
  fn, found as a criterion's test is, and its items by file, then the commit's own row, saying
  its branch, its run and whether its worktree was dirty. A dirty worktree is mapped anyway,
  marked so. Keeping a map lets go of the one its branch kept before.
- **This repo at C196,** live, with a debug `reef`: `-p reef-api` mapped 102 tests to 419 items
  in 9.2 s, its instrumented build included, and in 1.2 s again; the CLI crate's lib mapped
  223 tests to 1,057 items in 27.5 s, and in 9.8 s again, 7.2 s of it the tests themselves. Its
  instrumented build took 2.4 GB under `target/reef-map`.

### Affected as built

[C197](../overview.md) chooses the tests a change needs (`crates/reef/src/test_run/affected.rs`,
`central/reef-service/src/service/affected.rs`):

- **The base** is the one `--affected=` names, else the start of the node the checkout is on,
  carried forward as `reef link changed` reads it, else HEAD; the change ends at the worktree's
  snapshot, untracked files included.
- **Each changed line names its innermost item** on its own side, a removed line the base's and
  an added line the worktree's
  ([`Changes::add_item`](code:crates/reef/src/test_run/affected.rs::Changes::add_item)). Blank
  lines and `//` comments name none. A field or a variant names its type too, since reach holds
  types; a line a holder holds itself, an impl's head or a module's `use`, names every item it
  holds, as [C196](../overview.md) left it to.
- **Unmapped files fall back by package**
  ([`Packages::fallback`](code:crates/reef/src/test_run/affected.rs::Packages::fallback)): a
  package's own non-Rust file, or its build script, runs its tests and its dependents', from
  `cargo metadata`'s resolve, as does a changed `macro_rules!`, whose expansions no map sees
  but which only its crate and its dependents expand; a cargo file of the workspace or a
  package, or the workspace's lock, runs the whole suite; anything else is left out.
- **Each map is read against its own commit too.** Central names the maps that stand for HEAD,
  its own else its branch's newest, else the default branch's
  ([`Service::code_maps`](code:central/reef-service/src/service/affected.rs::Service::code_maps)),
  and reads reach for the items at the reach's commit
  ([`Service::tests_reaching`](code:central/reef-service/src/service/affected.rs::Service::tests_reaching)),
  with every test fn there. Each map's items are what changed since its commit and since the
  base, so a map older than the base runs more, never fewer, and its age is said.
- **The tests are nextest's listing,** the user's filters applied, and each runs for the first
  of: its own fn changed or is new; its coverage meets the change; its fn reaches it; no map
  knows it; or its package fell back
  ([`select`](code:crates/reef/src/test_run/affected.rs::select)). One filterset runs them, by
  binary id and name, a binary whole where all of it is chosen.
- **This repo's last 100 commits replayed** (`central/reef-service/tests/cli.rs`'s
  [`the_last_100_commits_replayed`](code:central/reef-service/tests/cli.rs::the_last_100_commits_replayed)):
  the 100 commits from 5dfab76 to aefcc7d, each mapped with `-p reef-api` and
  replayed from its parent, in 631 s all told in a debug build. 35 changed an item some
  `reef-api` test ran, 253 such tests in all, and every one was chosen. Reach alone left out 8,
  each a test of serde's tagging, code a derive writes that no edge sees, which the parent's map
  chose. Of the repo's test fns, both workspaces', reach and the fallbacks chose a median of 26.4%
  a commit (p90 70%, mean 34.5%), the whole suite on 8 commits, 7 for a `Cargo.lock` and one a
  package's `Cargo.toml`; of `reef-api`'s tests a median of none (mean 11.7%, and a median of
  11.1% on the 35 that changed what they ran).

## Open questions

- **Other languages.** Which comes next through `Grammar`, and whether its items have paths as
  stable as Rust's.
- **C177's file links.** Whether a note's links to files should move onto ingested code, so
  stale notes are judged from the store too, as C185 would need.
