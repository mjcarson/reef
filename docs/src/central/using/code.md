# Code

central reef keeps each commit's Rust code, sent from your checkout, so it can show, judge and
graph code with no repo of its own (C186), with the edges between its items
([Edges](#edges)). Ties from notes and pages to the items they describe
build on it ([Ties](#ties)), all kept with `reef link`.

- **Every commit is sent by git's hooks,** which `reef claude install` writes
  ([Set the repo up for Claude Code](../projects/claude.md)): post-commit on each commit, a
  merge's too, post-rewrite once a rebase ends, and post-merge after a fast-forward or a pull,
  which make no commit. A rebase's picks are skipped. Nothing is said unless it fails, and a
  failure never stops the commit or the node's capture.
- **Only what the service lacks is sent.** Each file is kept by its git blob, so a commit sends
  only the files it changed, and the first sends them all. Run it by hand where the hooks aren't
  installed:

  ```sh
  reef code ingest       # ingested 7a66983b75fe on main: 452 files, 3 sent
  ```

- **Each item is kept** with its path in its crate, such as `reef::outline::rust::Rust::items`,
  its kind, its lines, its source, its doc comments and attributes included, and two
  fingerprints, which comments, attributes and formatting never move:
  - its **signature**: a fn's all but its body, a struct's head and public fields, an enum's
    whole definition, a constant's name and type, a trait's or an impl's head and its members'
    signatures, and a module's public items';
  - its **body**: every token.

  An enum's variants and a struct's named fields are items of their own, so one can be watched
  without its siblings. A fn, a method or a trait's fn also keeps its signature as written
  (C204): whether it is `async`, `const` or `unsafe`, each param's pattern and type in order,
  and its return type, each type on one line, which the Code view's boxes and an item's panel
  are served. A service refuses code read by a `reef` newer than itself, so upgrade the server
  before its users' `reef`.
- **A plan reads the newest commit ingested on the branch it follows,** the one `reef plan
  branch` names, else its project's own:

  ```sh
  reef code ls                                    # the commit, and each file with its module
  reef code ls crates/reef/src/outline/rust.rs    # its items, lines and fingerprints
  reef code show crates/reef/src/outline/rust.rs::Rust::items
  reef code show src/lib.rs --commit HEAD~3       # a whole file, at an older commit
  ```

  An item is named as in its file: `Rust::new`, `<Rust as Grammar>::items` for a trait's
  method, which `Rust::items` finds too where no other item has that name, `Edited::Promoted`
  for a variant, `tests::works` for a fn in an inline module. Both commands read the service
  alone, so they work from anywhere, with `--project` naming the project.
- **Only Rust, for now.** A file over 2 MiB (1 MiB before C210), or not UTF-8, is kept with no text, and one that
  doesn't parse with its text alone. A module mounted by `#[path]` is named where its file sits.

## Edges

Each ingest also keeps the edges between the commit's items, resolved in your checkout from
the parse, with no build and no toolchain (C192). They are what the code graph draws and what
finds the tests a change needs.

```sh
reef code ingest
# ingested 7a66983b75fe on main: 452 files, 1 sent; 61234 edges, 3 sets sent, 812 of 162919 references resolved
reef code edges crates/reef/src/code.rs::ingest
# crates/reef/src/code.rs::ingest  reef::code::ingest  at 7a66983b75fe
# calls
#   crates/reef/src/code.rs::read_commit_tree  line 133
#   crates/reef/src/client.rs::Client::code_lacks  line 141
# called by
#   crates/reef/src/code.rs::ingest_checkout  line 112
#   crates/reef/src/code.rs::ingest_here  line 86
# contained in
#   crates/reef/src/code.rs
```

- **Five kinds**, listed out of the item and then into it:
  - **calls**: a call that leaves one fn, and **maybe calls**: one that leaves several, an
    edge to each. A method is narrowed by its receiver's type, read from `self`, params,
    fields, `let`s, closures' params, tuple and tuple-struct patterns, what a call returns, `?`
    and `unwrap`. A call on a receiver whose type can't be read, whose method std names, is
    std's and has no edge.
  - **uses**: a type, a variant, a constant or a fn passed as a value, named outside a call: in
    a signature, a field, an impl's head, a `let`, a struct built or a pattern.
  - **implements**: an impl its trait, and each of its members the trait's own.
  - **contains**: a module its items, a type its variants and fields, a trait or an impl its
    members, and a file's module those of the files below it.
- **Names are resolved as Rust resolves them, as far as the parse can tell:** by `crate`,
  `self`, `super` and the file's `use` lines, `pub use` lines followed through the modules on
  the way, then by the item's own module and its globs. A path no `use` places is any item
  whose path ends with it, of the crates its caller's crate depends on alone, from the commit's
  own manifests. A call in a macro's arguments counts. Calls a macro writes, operators, `Drop`
  and `Deref` have no edge.
- **A commit resolves again only what it could have changed.** Each blob's parse is kept in the
  repo's git dir (`reef/code` in its common dir, which its worktrees share), with each commit's
  resolution, so the next commit parses only its changed files. It resolves again the
  references in them, those reading an item it added, removed or changed the signature, fields
  or impl of, or a name a `use` or `mod` line it changed brings in, and those an item of theirs
  reads its types through. A changed manifest, no parent's resolution kept, or 32 commits in a
  row resolve everything again.
- **Kept by file, as blobs are.** Each file's edges out are a set kept once by its content's
  id, so a commit sends only the sets that changed. A service older than edges keeps none,
  and the ingest sends it none, saying nothing.
- **`reef code edges` reads the service alone,** at the plan's newest commit or the one
  `--commit` names, its file's own module with the file alone, from anywhere with `--project`.

## Ties

A note or a page section that describes an item of code names it with a `code:` link, and each
such tie is stamped with the item's fingerprints when it is written (C187), so a later change to
the item can be told from what the text was written against.

- **A link names an item by its file and its name in it,** as `reef code show` does:

  ```text
  code:crates/reef/src/outline/rust.rs::Rust::items       a method
  code:src/lib.rs::<Rust as Grammar>::items                 a trait's method on a type
  code:src/lib.rs::Edited::Promoted                         one variant, watched alone
  code:src/lib.rs::S::field                                 one named field
  code:src/lib.rs::S::m?body                                its body watched too
  code:src/lib.rs                                           the file's own module
  ```

  The first `::` ends the file. A tie watches its item's signature, and `?body` its every token
  too. A markdown link can't hold a space, so a page writes `<Rust%20as%20Grammar>::items`; a
  note's `links:` writes the spaces as they are, and either reads the other's.
- **Where a tie goes.** In a note, it is one of its `links:`. In a page, it is a link in a
  section's text, as `[the walker](code:crates/reef/src/outline/rust.rs::Rust::items)`, and it
  belongs to the **nearest heading above it**: a section's text runs to the next heading of any
  level, and the text before the first heading is a section of its own. A section with
  subsections holds none of theirs. A page draws a tie as its text, naming the item when
  pointed at, and leading nowhere yet.
- **When each is stamped.** The writer's checkout resolves each link from its worktree as it is,
  uncommitted edits included, and stamps it with its item's name, kind and both fingerprints,
  at the commit HEAD is at:
  - `reef note put`, the note tool and `reef note confirm` stamp a note's ties in its
    `written`, beside its paths' objects;
  - `reef page put` stamps each of a page's sections that holds a tie, a plan's or, with
    `--scope project`, its project's. A section whose text is unchanged keeps the stamp it had,
    and one that no longer holds a tie is dropped. Taking the page out takes its stamps;
  - git's post-commit hook stamps a repo doc's sections again when a commit changes its text,
    resolving them against that commit, in the project's only plan or the one the checkout
    picks. A commit that changes only the code leaves the stamps as they were.

  Outside a checkout, a note or a page is put unstamped.
- **A link that resolves to no one item refuses the put,** before anything is sent, naming the
  closest items as links to paste:

  ```text
  note `a-trap` ties code that doesn't resolve in /home/ada/reef, so nothing was put:
  - `code:src/lib.rs::S::nex` names no item of `src/lib.rs`; the closest are
    `code:src/lib.rs::S::new`, `code:src/lib.rs::S::next` and `code:src/lib.rs::S::m`
  ```

  A name that several items share, such as two traits' `m` on one type, is refused naming each
  as `<S as Tr>::m`. The post-commit hook can't refuse a commit, so it says such a link, leaves
  it out and lets the commit land.
- **`reef link ls` lists what is stamped:** each section of the plan's pages and repo docs, or
  with `--scope project` of the project's pages, or of the one page or doc named, with the
  commit it was stamped at, then each tie with its item, kind and fingerprints:

  ```sh
  reef link ls design/code-ties.md
  # design/code-ties.md#ties  (page) at 1a2b3c4d5e6f
  #   code:crates/reef/src/outline/rust.rs::Rust::items  fn <Rust as Grammar>::items  sig 9c1e…  body 04d2…
  ```

  A tie whose item changed since ends its line with how, as [Flags](#flags) says.

## Flags

Each tie is judged against its item at the newest commit ingested on the plan's branch, from
the code central reef keeps, so no repo is read (C188). What it watches of the item, its
signature or, with `?body`, its every token, is compared with its stamp:

- **The same print is fresh,** so a change to a fn's body, a comment, its format or a sibling
  variant never flags a signature tie.
- **Another print has changed.**
- **No item at the tie's path is gone,** unless one is found elsewhere, which is offered as its
  new place: **moved to** the one item of its kind with its every token under another name or
  path, or failing that the one item of its kind and its own name, as `Store::shared` finds
  `Service::shared`.

A flag says nothing before its section's own work lands:

- **A stamp isn't judged until its commit is ingested on the plan's branch,** the newest
  commit or one it reaches through the commits' parents. A stamp whose commit a rebase
  rewrote is never reached, so it isn't judged until it is stamped again.
- **A writer's uncommitted edits aren't flagged.** An item as it was at the stamp's commit is
  fresh, since the edit the section was written against hasn't landed yet.

A flagged tie is shown wherever its section is read, and never refuses a write:

```sh
reef note ls             # a-trap: A trap (stale: code:src/lib.rs::f changed)
reef note get a-trap     # # stale: code:src/lib.rs::f changed since 3398854
reef link ls             #   code:src/lib.rs::E::A  variant E::A  sig …  body …  (changed)
reef search plain        # design/a.md#variant  Variant (stale: code:src/lib.rs::E::A changed)
reef check               # error: page `design/a.md#variant`: ties `code:src/lib.rs::E::A`, …
```

The notes next_task hands a node, a note's page and a node's Notes in the app say so too, and
the app shows each section's and each note's tied code with its flags ([In the app](#in-the-app)).

**Clear one by saying it still holds,** or by editing the section, which stamps it again:

```sh
reef note confirm a-trap                  # a note's ties and paths, at this checkout
reef link confirm design/a.md#variant     # one section of a page or a repo doc
reef link confirm design/a.md             # every section of it
reef link confirm design/a.md#            # the text before its first heading
```

`reef link confirm` reads a page as the service keeps it and a repo doc from the worktree, and
resolves each link in the worktree as it is, stamping at HEAD. A link that names no item any
more refuses it, naming the closest: a section whose item moved names the new place in its
text instead.

## In the app

A reader sees the code a section describes beside it, and what changed in a flagged item (C191).
Everything here is read from the code central reef keeps, so no repo is read.

- **A tied section's heading has a mark** saying how many items it ties, and how many of them
  are flagged. The text before a page's first heading, a section of its own, has its mark
  above the page.
- **The mark opens the section's code** in a panel at the docs pane's right edge, in the main
  area, the sidebar or the docs' own page. It lists each item with its kind and its file, a
  flagged one saying how it changed. Escape or its × closes it.
- **A note's page lists its tied items** under a **Code** heading below its text.
- **An item opens its source** at the newest commit ingested where its section is judged,
  highlighted as a page's code is, naming its path in its crate, its lines in its file and the
  commit.
- **A flagged item opens its diff since its stamp first:** from the item at the commit its tie
  was stamped at to the item today, the item it moved to, or nothing once it went, numbered as
  its file's lines are.
- **Confirm, on an item that changed, stamps that tie alone again** at the commit it showed, so
  the section's other flags stand. The tie keeps that commit as its own, which `reef link ls`
  names after its fingerprints, and a later change to the item diffs from it. A confirm is
  refused once a newer commit is ingested, since the code shown has moved on, and an item that
  went or moved wants its section's link edited instead. `reef link confirm`, or an edit of the
  section, stamps every tie of it at the checkout again, its own commits with them.

```sh
reef link ls design/a.md
# design/a.md#calling  (page) at 1a2b3c4d5e6f
#   code:src/lib.rs::f  fn f  sig …  body …  at 7f8e9d0c1b2a
#   code:src/lib.rs::g  fn g  sig …  body …  (changed)
```

### The code graph

**Code** in a plan's bar draws the code of its branch as one graph (C194): every crate, closed
at first, each opening in place to its modules and each module to its items, with the edges
between the nearest boxes shown that hold their ends, each arrow counting the edges it stands for
(C203). A crate is a package's directory and a name, so two packages' `tests/remote.rs` are two
crates. Each box counts the ties naming it, or the items it holds, and how many are flagged, and
an item's panel lists its source, the sections and notes that tie it, the tests that reach it
and its edges, each opening its way in place. See [the app](app.md).

Its search field lists what is typed as it is typed (C206): first the crates, modules and items
a name or a path names whole or starts with, then the items code search finds by their words
and meaning ([Searching code](search.md#searching-code)), each with its kind, its path and a few
words of its text, the words it matched marked. A click opens one in place, selected and
centred, an impl block opening its type and a module's own item its module. Enter opens the
first, and Escape clears the field.

A fn's calls draw in the graph's place (C208): a right-click on its box, or **Calls** in its
panel, draws every fn it reaches by its calls, 3 calls deep at first, each once in its crate and
module, with the fn itself at the top. Calls through a trait's own fn go on to each impl's of it,
and **Maybe calls** follows the calls a resolver left with several fns, drawn faint. The bar
picks a depth from 1 to 8. Past 250 fns the rest fold into their modules, counted, and a click
on a folded box draws them. A fn whose calls go past the depth or the cap shows `+N calls`, and a
click on that pill, or a right-click on its box, draws them in place. × or Escape goes back to
the whole graph as it was.

**Code** in the graph's bar draws each fn's source in its box (C209), under its pills in place
of its signature. The source is highlighted as the docs highlight code, numbered as its file
numbers its lines, and a line past 100 characters is cut. Each call's arrow then leaves its box
from the side facing the fn it calls, level with the line the call is written on, so two calls
on two lines draw two arrows. It enters a fn drawing its source level with the line that
declares it. Uses and implements still draw one arrow between two boxes. A fn's calls graph
inlines its code too, and the browser keeps the choice for the plan.

A value draws its way through the calls it is passed to, in the graph's place (C210). A fn's
panel lists its params and `let`s under **Values**, and a click on one follows it:

- **Into each fn it is passed to,** as the param it becomes, which names the arrow, and on from
  there, across crates. That covers a value passed plain, borrowed, cloned or converted, as a
  part of it, moved into a struct or a closure, among a macro's tokens, or through a call that
  gives it back.
- **Back out where a fn gives it back,** into the `let` the call's result is bound to, an arrow
  named `↩` and the `let`, and on from that `let`.
- **A receiver's steps are maybe steps,** as are a call's that a resolver left with several fns.
  **Maybe steps** in the bar follows them, drawn faint.

A `let` that copies the value into another is not followed. With **Code** on, each line reading
the value is lit. The bar picks a depth, folds past 250 fns and opens in place as a fn's calls
do, and × or Escape goes back to the whole graph. A file's values are sent with its items, so a
commit ingested by a reef older than C210 has none until it is ingested again.

## At commit

The agent that changed the code knows best whether a section that ties it still holds, so it
deals with each one as it finishes the node, and people see only what it left (C189).

```sh
reef link changed
# `reef/central/C44` changed code these sections tie, and they weren't edited or confirmed since:
# - doc `docs/a.md#one`: `code:src/lib.rs::S::m` changed. Edit it, or if it still holds, `reef link confirm docs/a.md#one`
# - note `calling-m`: `code:src/lib.rs::S::m` gone. Edit it: a link that names no item can't be confirmed
```

- **Found from the node's own diff.** `reef link changed` reads the node this worktree is on
  from its start, carried over what the base branch brought in, to the worktree as a seal takes
  it, and resolves each tie whose file changed on both sides, so nothing waits on an ingest. It
  reads the plan's pages' and repo docs' sections, its project's pages' and the notes the plan
  reads.
- **Only what the tie watches.** A tie is listed when the node changed its item's signature,
  or its every token for a `?body` tie, or took the item away. A change to a fn's body or a
  comment alone lists nothing under a signature tie, and an item the node added has no older
  section to be behind.
- **Until the section is stamped against the change.** An edit of the section, a page or note
  put, a commit of a repo doc, or a confirm stamps it again from the worktree, and it is listed
  no more. A tie whose item went needs an edit, since its link no longer resolves.
- **next_task's finishing steps ask for it,** after the work and before the node is marked done
  and committed.
- **Stop holds a loop's turn once** at the node's end, naming each section still listed with
  what clears it, beside any background work still running. The turn a block continues is never
  held again, so what is left stays flagged for people, as [Flags](#flags) has it.

## Suggested

A tie written by hand is one its writer remembered to write. `reef link suggest` finds the ones
a text asks for, and the agent accepts or leaves each (C190):

```sh
reef link suggest
# the text `reef/central/C44` wrote names these items, which it doesn't tie yet:
# - doc `docs/a.md#one`: `S::m` is `code:src/lib.rs::S::m`. If it describes it, `reef link accept docs/a.md#one 'S::m' code:src/lib.rs::S::m`
# - note `calling-m`: `m` is `code:src/lib.rs::S::m`, which `reef/central/C44` changed. If it describes it, `reef link accept note:calling-m 'm' code:src/lib.rs::S::m`
```

- **Two sources.** A name in backticks that resolves to exactly one item of the repo, and a name
  that resolves to several of which the node this worktree is on changed exactly one. Any other
  name two items answer to is never offered, since a wrong tie is a false flag later.
- **How a name resolves.** An item's plain name, after any of the modules above it in order:
  `Resolver::resolve`, `tie::Resolver::resolve` or `reef::Resolver::resolve`, as a `pub use`
  names it, but never `resolve` alone. A name of one part is a type's or a constant's,
  capitalised, or one with an `_`, since a plain word in backticks is far more often a key or a
  command. `<T as Tr>::m` is a trait's method on a type, `Type.member` reads as `Type::member`, a
  trailing `()` is dropped, and a file's own module is named with one module above it at least,
  `reef_service::tied`. A name with a space, a slash or generics, a span in a link or a fence,
  and a name std gives alone, such as `String`, is none.
- **What it reads.** With no place, the node's own text: the sections of repo docs its diff
  changed, the plan's and its project's pages edited since it started, every section of each
  (central reef keeps no older text of a page), and the notes that link it. A book reef exports
  the plan to is left out, its text being the plan's, and so are Claude Code's own files under
  `.claude/`, which `reef skill` writes. Name one place to read it whole:

  ```sh
  reef link suggest docs/src/internals/knowledge.md          # every section of a doc
  reef link suggest design/a.md#ties                         # one section of a page
  reef link suggest design/b.md --scope project              # a project's page
  reef link suggest note:calling-m                           # a note
  ```

  The repo's items are read from the node's worktree as a seal takes it, or the worktree as it
  is where no node was started.
- **`reef link accept` writes the link and stamps it.** A page's or a doc's section has its first
  writing of the name in backticks, outside a link, made the link, `` [`S::m`](code:src/lib.rs::S::m) ``:
  a page is put, which stamps it, and a doc is written in the worktree and its sections stamped
  there, as `reef link confirm` stamps them. A note gains the link in its `links:` and is put in
  its own scope. Nothing is kept of an offer left alone.
- **next_task's finishing steps ask for it** once what the node taught is put, before the
  commit. Stop holds nothing for it.
