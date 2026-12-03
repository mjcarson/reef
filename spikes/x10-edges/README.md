# X10: a Rust code graph's edges, priced

M20's code graph ([C192](../../plan/src/design/code-ties.md#the-code-graph)) keeps contains,
calls, uses and implements edges between the items C186 ingests, and C195 finds the tests a
change needs by following call edges. Contains comes from the parse. Calls and uses need names
resolved, which tree-sitter only guesses at. X10 prices three ways of resolving them, on this
repo and on shoal, and chooses one:

- **tree-sitter name matching**, with no build
- **rustdoc's JSON**, which needs nightly and the crates to check
- **rust-analyzer's SCIP index**, which needs the workspace's build scripts and proc macros built

It is a workspace of its own on stable, which reef's root workspace excludes. It reads code with
the outline's tree-sitter and tree-sitter-rust versions, reuses X9's crate paths and git reader
(`../x9-ties`), and reads SCIP with the `scip` crate.

## The call sites

A call site is found by tree-sitter in a fn's body, the caller being the innermost fn around it:

- **path**: a call on a path, such as `foo()`, `a::b::foo()`, `Type::new()` or `Self::m()`
- **method**: a call on a field expression, such as `x.m()`
- **macro**: `name (`, `path::name (` or `.name (` in a macro call's tokens, which tree-sitter
  doesn't read as expressions; `macro_rules!` bodies are skipped

Implicit calls (operators, `?`, `Deref`, `Drop`, `for`, `.await`), the calls a macro writes, and
a `dyn` call's impls are left out: no way here sees them as written.

| Repo | Commit | Files | Lines | Items | Path | Method | Macro | All |
|---|---|---:|---:|---:|---:|---:|---:|---:|
| reef (`crates/`, `central/`, `xtask/`) | `163dcb3` | 368 | 236k | 10,052 | 24,454 | 42,618 | 18,239 | 85,311 |
| shoal (every member) | `dbfb82e` | 874 | 599k | 26,858 | 70,768 | 110,919 | 31,324 | 213,011 |

## The ways

Each makes an edge from a site to the repo's fns, or says the callee is outside the repo, a
local (a closure or fn value), a ctor (a tuple struct or variant built), or nothing.

1. **names**: a path call resolved by the file's `use` lines and module paths, `pub use` lines
   followed along the way, then by its written path's ending; a method call by its name alone.
2. **typed**: names, with a method call's receiver typed from the parse: `self`, params by their
   written types, fields, `let`s by their types or their values, what a path or method call
   returns, `?` and `unwrap`. A typed receiver narrows the method to its type's own and its
   traits'. An untyped one whose name std defines as a method (2,163 names, read from the
   sysroot's sources by `x10-edges std-names`) is std's.
3. **rustdoc**: typed, with rustdoc's JSON (`--document-private-items`) answering what it knows:
   module members and `pub use` targets, a type's impls, and params', returns' and fields' types
   as resolved paths. rustdoc never reads a body, keeps no private `use`, lists no impl in its
   module, and never sees `cfg(test)` code or `tests/`, so a path is placed by the parse's `use`
   lines and walked through rustdoc's tree, a method's module is found by its span, and the
   typed way's answer stands where rustdoc has none.
4. **scip**: the SCIP occurrence at the site's name, its symbol mapped to the item holding its
   definition by file and line. A workspace's index holds the path crates it reaches too, so
   reef's root and central indexes are merged by symbol.

Each ts way has two modes: `unique` makes an edge only where one fn is left, and `all` makes one
to every fn left.

## The judging

`x10-edges sample` draws, with a seeded generator (seed 10), 85 sites a repo from strata by kind
and by who claims an edge there:

| Stratum | What it holds | Path | Method | Macro |
|---|---|---:|---:|---:|
| a | scip makes an edge | 16 | 16 | 10 |
| n | scip has no occurrence at the site | 4 | 4 | 4 |
| b | scip says outside, local or ctor, another way makes an edge | 8 | 8 | 6 |
| c | no way makes one | 3 | 3 | 3 |

`runs/<repo>/sample.md` shows each site blind: its lines, its caller, and every fn of the repo
with its callee's name, never which way said what. Each was judged in `judged.toml` (170 sites,
a reason each) by reading the code. The truth is the repo's fn the site calls: an impl's method
where the receiver's type is known, the trait's own fn where it is generic or `dyn`. Every site
where a judgment and scip disagree was then read again (`runs/disagreements.md`).

The ts ways' rules were shaped on both repos by reading where they disagreed with scip, then
frozen before the sample was drawn. The faults the sample then found were left in, so the
figures are the resolver as judged.

`x10-edges score` weighs each stratum's sites by its size over its draws. Precision is the share
of a way's edges that are the truth, recall the share of the sites calling a repo fn whose fn
the way found. Intervals are 95% Wilson intervals over the weighted sample's effective size.

## Results

### On the judged sample

| Way | reef precision | reef recall | shoal precision | shoal recall |
|---|---:|---:|---:|---:|
| names-unique | 71% (54-83) | 75% (60-85) | 93% (77-98) | 56% (42-70) |
| names-all | 30% (16-51) | 100% (92-100) | 8% (1-37) | 97% (88-100) |
| typed-unique | 100% (91-100) | 95% (85-99) | 100% (90-100) | 83% (69-91) |
| typed-all | 91% (79-97) | 100% (92-100) | 78% (63-88) | 96% (85-99) |
| rustdoc-unique | 100% (91-100) | 95% (85-99) | 100% (90-100) | 86% (72-93) |
| rustdoc-all | 91% (79-97) | 100% (92-100) | 81% (66-90) | 95% (84-98) |
| scip | 100% (92-100) | 99% (90-100) | 100% (91-100) | 96% (86-99) |

By kind, typed-unique's recall on shoal is 94% on path sites, 77% on method sites and 71% on
macro sites; scip's is 98%, 95% and 97% (`runs/score.md`).

### Against scip on every site

Not a truth, but over all 298k sites rather than 170:

| Way | reef: scip's edges found | reef: its edges scip's | shoal: scip's edges found | shoal: its edges scip's |
|---|---:|---:|---:|---:|
| names-unique | 70% | 73% | 65% | 90% |
| names-all | 98% | 23% | 96% | 6% |
| typed-unique | 92% | 97% | 83% | 97% |
| typed-all | 96% | 78% | 91% | 51% |
| rustdoc-unique | 93% | 97% | 85% | 97% |
| rustdoc-all | 97% | 78% | 93% | 53% |

### What each costs

`tools.sh` timed each tool on this machine, sequentially, wall seconds and peak RSS in KiB
(`runs/times.txt`); `x10-edges update` timed the parse over the same five commits
(`runs/<repo>/update.md`). This repo is its two workspaces together, and a commit reruns each it
touches: a change under `crates/` touches both, since central reaches them by path.

| Way | From nothing: reef | shoal | After a commit: reef | shoal | Peak memory | Needs |
|---|---:|---:|---:|---:|---:|---|
| typed, names | 0.7 s | 1.8 s | 51-123 ms | 195-281 ms | 64 MiB, 149 MiB | the parse, each blob's kept |
| rustdoc | 51 s | 34 s | 5-19 s | 4-22 s | 2.8 GiB | nightly, every dependency checked |
| scip | 180 s | 122 s | 153-171 s | 117 s | 9.1 GiB | a toolchain, build scripts and proc macros run |

- **The parse's update** parses the blobs a commit changed (1 to 17 Rust files here), builds
  the index and the resolver's maps again, and resolves every site (43 ms on this repo, 175 ms
  on shoal). Resolving only the sites a commit could change, those in its files or calling a
  name an item of theirs has, takes it to 8-98 ms and 22-185 ms.
- **rustdoc** rechecks in 1-5 s with nothing changed, and a commit costs the changed crates and
  their dependents. Reading its JSON and tying it to the parse's items takes 0.5 s and 1.4 s.
- **SCIP has no incremental mode:** with nothing changed it takes 18 s, 155 s and 117 s again,
  as long as from nothing less the build scripts. Reading the indexes takes 0.1 s and 0.4 s.

## What each way misses

- **scip never gave a wrong edge on the sample.** Its 10 misses were all sites with no
  occurrence: reef-app's server functions and code behind a feature rust-analyzer didn't turn
  on, a module mounted by `#[path]`, and two of shoal's crates outside its workspace
  (`shoal-spike-erasure`, `shoal-spike-checksum`). Its symbols name a package and not a target,
  so a fn of the same name in two of a package's test files is one symbol defined twice: 1,487
  such symbols in reef's two indexes, each read here as the definition in the site's own file.
  And `cfg`-gated twins (`dom.rs`'s `web` and `server` modules) resolve to the gate rust-analyzer
  took.
- **typed's misses are receivers it can't type:** a tuple or tuple-struct pattern (`let (_, run):
  (_, TestRun)`, `State(serves)`), a `for` loop's binding, a closure's param, a method whose
  return it can't read. Of its wrong edges and misses on the sample, three are bugs a real
  resolver fixes: a `let`'s name read as in scope in its own value (`let entries =
  entries(1, 400)`), a closure's param not read as a local, and a relative path's last resort,
  every item whose path ends with it, reaching into a crate the caller's crate doesn't depend on
  (`Kept::default` taken as reef-app's).
- **rustdoc adds little over typed** (1 to 3 points of recall), because a call's receiver is
  typed in a body rustdoc never reads. What it adds is re-exports through globs and types the
  parse names ambiguously, at a nightly build per commit, and it can't see tests, the code
  C195 starts its reach from.
- **names alone is noise for methods:** its one-fn edges find 24-38% of the method calls, and
  on this repo two thirds of them are wrong; a method's name is shared too widely to guess from.

## The choice

Rule, set before the figures: the post-commit hook ingests a commit in at most 250 ms (C186), so
a way that needs a build or a whole re-analysis can't run there unless it runs detached; among
the ways that fit, recall first, since C195's reach must not miss a test, then precision, since
the graph shows its edges; and a costly way far ahead on recall (15 points or more) makes a
hybrid.

**Tree-sitter, typed, with every fn left kept as a maybe edge.**

- **Only the parse fits the hook.** It updates in 51-123 ms after a commit on this repo,
  resolving every site again, and in 22-185 ms on shoal resolving only the sites a commit could
  change (195-281 ms resolving all), where rustdoc takes seconds and SCIP minutes and
  gigabytes. Run detached, SCIP would still lag each commit by two to three minutes and hold
  9 GiB, and it needs a toolchain and runs every build script and proc macro of the checkout.
- **Its one-fn edges are as precise as SCIP's:** 100% on both repos' samples.
- **Every fn left closes the recall gap.** Typed's one-fn edges find 95% of this repo's calls
  and 83% of shoal's, against SCIP's 99% and 96%. An edge to each fn its narrowing left finds
  100% and 96%. SCIP's lead over the one-fn edges, 4 and 13 points, is under the rule's 15, and
  the maybe edges take it away, so there is no hybrid.
- **rustdoc isn't worth its build** for 1 to 3 points, and it can't see the tests reach starts
  from.

So C192 keeps a site with one fn left as a call edge, and one with several as a maybe edge to
each. The graph draws call edges, and C195's reach follows both, and from a trait's own fn to
its impls'. Its targets, on this sample: call edges at least 95% precise on both repos, finding
at least 90% of this repo's calls and 80% of shoal's; with the maybe edges, at least 95% of
each.

## Running it

```sh
cargo build --release
./tools.sh    # clones reef and shoal into work/, times SCIP and rustdoc (work/out/times.txt)
./target/release/x10-edges std-names --library "$(rustc --print sysroot)/lib/rustlib/src/rust/library"
./target/release/x10-edges edges --repo work/reef --name reef --prefix crates/ --prefix central/ --prefix xtask/ \
    --scip work/out/reef-root.scip= --scip work/out/reef-central.scip=central \
    --rustdoc work/target-doc-reef-root/doc= --rustdoc work/target-doc-reef-central/doc=central
./target/release/x10-edges edges --repo work/shoal --name shoal \
    --scip work/out/shoal.scip= --rustdoc work/target-doc-shoal/doc=
./target/release/x10-edges sample --repo work/reef --name reef
./target/release/x10-edges sample --repo work/shoal --name shoal --first 101
./target/release/x10-edges score      # runs/score.md and runs/disagreements.md, from judged.toml
./target/release/x10-edges update --repo work/reef --name reef --prefix crates/ --prefix central/ --prefix xtask/
./target/release/x10-edges update --repo work/shoal --name shoal
```

`edges` writes `runs/<repo>/edges.json` (every site and each way's outcome, not committed) and
`runs/<repo>/sites.md`. `sample` reads it, so the samples as judged need edges written from the
same commits and tool outputs. `update` replays the last five commits through the ts ways with a
parse cache kept by blob (`runs/<repo>/update.md`). `probe` prints the SCIP symbol at a position
and its definitions.

The clones are on this machine's layout: shoal's `[patch.crates-io]` of openraft and
base2histogram names forks beside it that aren't here, so `tools.sh` drops it and crates.io's
are used, as reef's central workspace already builds shoal-core against them. Builds use the
shell's `RUSTFLAGS=-C target-cpu=native`, on 32 cores.

The tests (`tests/edges.rs`) check what a site is, how the typed way narrows a method by its
receiver and follows a re-export, how a SCIP reference maps to its definition's item, and how
rustdoc's JSON resolves a method's path by its module's span. Run them from the repo's root with
`reef test --manifest-path spikes/x10-edges/Cargo.toml`.
