# X12: a value followed through calls, priced

C210 draws a value's chain: from a fn's param or a `let`, into each fn it is passed to, as which
param, onward, and back out where a fn returns it into a caller's `let`. No call keeps its
arguments and no fn its params in order (C192's facts keep params only as unordered locals), so
nothing could say where a value goes. X12 reads the facts a chain needs with tree-sitter, beside
C192's own, on this repo and on shoal. It judges the steps they make on a sample by hand, prices
their size and the time they add to an ingest, and chooses C210's facts and targets.

It is a workspace of its own, which reef's root workspace excludes. It reads each repo at a
pinned commit through reef's own ingest path: `code::code_files`, `outline::rust::facts_of`, and
`edges::sites` for every call site resolved as C192 resolves it. The commits are this repo at
`2587252` and shoal at `dbfb82e2` (X10's and X11's).

## The facts

`src/values.rs` walks each file's tree a second time, as C192's walk visits it, so its fns line
up with C192's `Fn` facts in order. Each pair is checked by name: every file of both repos lined
up, and every call it found is a site C192 resolved.

- **A fn's params in order:** `self`, then each pattern's names, a `_` keeping its place.
- **A fn's return points:** its body's tail, into each branch of an `if` or a `match`, and each
  `return` outside a closure.
- **Each call's values:** its receiver's reads and each argument's reads, by position. A macro's
  `name (` splits its token group on top-level commas.
- **Each binder:** a `let`, an `if let`, a `match` or a `for`, with its names, what its value
  reads, and the call its value is the result of. The value is seen through `?`, `.await`,
  `unwrap`, `expect`, `context` and the pass-through methods.
- **A read** is a local's name, its byte, and its *form*, how the expression holds it:
  - `plain`: the value itself.
  - `ref`: `&x` or `*x`.
  - `clone`: a pass-through method, from a fixed list: `clone`, `to_owned`, `to_string`, `into`,
    `as_ref`, `as_str`, `as_path`, `iter`, `lock` and the like. `T::from` and `Arc::clone` too.
  - `field`: `x.f`, `x[i]` and `x.unwrap()`.
  - `struct`: inside a struct, a tuple, a variant, an array or `vec!` that is built.
  - `closure`: inside a closure, whatever its body makes of it.
  - `computed`: anything else.
  
  A read in a slot of a call nested in the expression keeps that call. What the call returns
  holds the value only if its callee gives that param back. A read nested deeper is computed.

`src/chains.rs` resolves each read to its binding: the innermost of C192's locals in scope there,
or a fn's `self`. It then follows it:

- **Into:** a slot reading a binding as the value steps into each fn the call resolves to, as the
  param at that slot. A method's receiver is the fn's `self`, and a path call's first argument
  is `self` where the fn takes one.
- **Through a binder:** a binder reading it as the value derives every name it binds.
- **Out:** a fn gives back a param if a return point reads it, or a binding derived from it, as
  the value. That is worked out to a fixpoint, since a call nested in a return gives back only
  what its own callee does.

| | reef | shoal |
|---|---:|---:|
| Rust files read | 519 | 872 (2 don't parse) |
| Fns | 9,014 | 16,672 |
| Calls, every one a C192 site | 113,658 | 211,795 |
| Binders | 34,621 | 63,066 |
| Params given back | 1,814 | 3,985 |

## The units judged

A unit is one place a value could go, found by name and scope alone. Which form the facts read
plays no part in it:

- **Into:** a binding, and a slot of a call in its scope where an identifier names it. The call
  must be one C192 resolves to some fn of the repo, since a step's callee is C192's call edge,
  whose own recall X10 and C192 measured.
- **Let:** the same, where the slot names a binder whose value names the binding.
- **Returns:** a fn's param that its return points name, directly or through its binders.

`x12-values sample` draws six units a stratum a repo with a seeded generator (seed 12), 192 in
all. The strata are by syntax: `plain`, `ref-clone`, `field`, `struct`, `computed`, `receiver`,
`closure`, `let` and `macro`. A computed slot the facts follow through a call is its own stratum,
`through`. Each of receiver, closure, let and macro is split by whether the facts follow the
value there, the rest of each being `<stratum>-not`. The returns units are split into
`returns-kept` and `returns-computed`.

| Stratum | reef | shoal | Stratum | reef | shoal |
|---|---:|---:|---|---:|---:|
| plain | 11,637 | 18,536 | receiver | 11,519 | 20,026 |
| ref-clone | 10,230 | 13,516 | receiver-not | 565 | 1,850 |
| field | 3,674 | 4,044 | closure | 2,799 | 6,317 |
| struct | 1,439 | 2,563 | closure-not | 1,079 | 2,082 |
| through | 523 | 909 | let | 8,552 | 15,849 |
| computed | 2,738 | 6,909 | let-not | 17,311 | 33,621 |
| macro | 6,791 | 10,026 | returns-kept | 1,814 | 3,985 |
| macro-not | 3,319 | 6,987 | returns-computed | 8,753 | 10,440 |

`runs/<repo>/sample.md` shows each unit blind, never what the facts said. It gives:
- the value and the line it is bound on;
- the call's lines;
- every fn of the repo named like the callee, with its params numbered.

Each unit was judged in `judged.toml`, a reason each, by reading the code:
- **An into unit's truth** is `<link>@<index>`, the repo fn and the param the value becomes
  (`self` being 0); `external`; or `none`, where the slot holds something computed from it.
- **A returns unit's** is `yes` or `no`.
- **The rule, fixed before judging:** a param or a return holds the value if it is the value, a
  borrow of it or of a part, a clone or conversion of it, or a struct, tuple, collection or
  closure holding it. A value computed from it is never the value.

The walk's rules were shaped on both repos by reading each stratum's units. They were then frozen
before the sample was drawn. The faults the sample found were left in, as X10 left its own.

## Results

`x12-values score` weighs each stratum's units by its size over its draws, as X10 did. Intervals
are 95% Wilson intervals over the weighted sample's effective size (`runs/score.md`).

- **A call step** is a call C192 resolves to one fn.
- **Maybe steps** count each fn of a call resolved to several.

| | reef precision | reef recall | shoal precision | shoal recall |
|---|---:|---:|---:|---:|
| Every stratum's call steps, as read | 89% (75-96) | 75% (60-86) | 97% (85-99) | 74% (58-85) |
| Every stratum's maybe steps, as read | 74% (54-87) | 78% (63-88) | 91% (76-97) | 80% (65-90) |
| The followed strata's call steps | 100% (84-100) | 46% (32-62) | 100% (84-100) | 42% (28-57) |
| Every step of the followed and maybe-drawn strata, maybe edges too | 74% (51-89) | 64% (48-77) | 91% (73-97) | 60% (45-74) |
| A param given back by a return | 100% (61-100) | 100% (61-100) | 100% (61-100) | 100% (61-100) |

By stratum, call steps right of those claimed:

| Stratum | reef | shoal | Verdict |
|---|---:|---:|---|
| plain | 5/5 | 6/6 | followed |
| ref-clone | 6/6 | 6/6 | followed |
| field | 6/6 | 5/5 | followed |
| through | 6/6 | 6/6 | followed |
| macro | 5/5 | 6/6 | followed |
| struct | 6/6 | 5/6 | left out |
| receiver | 5/6 | 4/4 | drawn as maybe steps (+15, +18 points of recall) |
| closure | 4/6 | 4/6 | left out |
| let | 4/6 | 6/6 | left out |

## What the facts miss

Of 38 disagreements (`runs/disagreements.md`), 12 are steps that shouldn't be and 26 are values
not followed.

**Steps that shouldn't be.** Seven are the value facts' own:

- **A closure's own binding (4).** A closure passed as an argument holds what it captures, but
  the walk counts its own params and `let`s too: `cancel(|(owner, _)| ..)` steps `owner` into
  `cancel`. A capture should be only a binding bound outside the closure. With that fixed,
  closure's call steps are 4/4 on both repos.
- **A call nested in a macro's tokens (2).** `vec![f(x)]` reads `x` as held by the `vec`, since
  token groups aren't read as calls. With that fixed, struct is 5/5 on shoal.
- **A give-back that holds on one path (1).** `edit_loop` returns a new loop holding a clone of
  its pane when a loop starts, but the stored loop for a release. The facts are
  flow-insensitive.

The other five are C192's call edges: a trait's own fn where the receiver's type is a concrete
impl, and maybe edges beside the right one.

**Values not followed (26):**

- **Through two calls or more (15):** builders, getters, guards and adapters, such as
  `client.listing(id).copies(..)`, `self.camera.write().initial(..)`, `build_config(&dir).scans(..)`,
  or a builder's `.write_timeout(t)` then `.start()`. A write into `self`, as a builder stores
  its argument, isn't a fact at all.
- **A macro's tokens past a lone local, a borrow, a field or a clone (3):** `Some(&x)`,
  `f(&x)`, `x.get(..)`.
- **A collection an iterator's closure builds, or a slice of it (3):** `.map(|one| ..).collect()`,
  `chunks`.
- **A callee keeping what it is passed only through calls of its own (3):** `canonicalize`,
  `Graph::build` and `merge` aren't read as giving it back.
- **A local closure called (1)**, and **a `match` building a binder's tuple (1).**

## What they cost

`x12-values price` (`runs/<repo>/price.md`) times on one thread of a Ryzen 9 9950X, each the
median of five rounds.

| | reef | shoal |
|---|---:|---:|
| C192's facts, bincode | 17.8 MiB | 34.6 MiB |
| The value facts as the spike keeps them | 19.3 MiB (109%) | 36.2 MiB (105%) |
| As C210 would keep them: reads by local index, no names or lines | 5.3 MiB (30%) | 9.6 MiB (28%) |
| Steps: call, maybe | 44,761, 5,276 | 64,933, 28,107 |
| The whole repo's parse and C192's walk | 891 ms | 1,631 ms |
| The value walk, parsed already | 383 ms | 728 ms |
| Every use, give-back and step, built over the whole repo | 127 ms | 246 ms |
| A commit's value walk and cache, last ten first-parent commits | 24.3 ms (0 to 69.4) | 11.5 ms (0 to 108.4) |

- **The value walk costs about 45% of the parse and C192's walk:** 383 against 891 ms, and 728
  against 1,631.
- **On C204's ten one-file commits it adds 2.3 ms (0.0 to 10.7) a file** (`runs/reef/c204.md`).
- **The slowest replayed commit adds 108 ms:** shoal's `cde32061e9`, 26 files, whose own parse
  and facts take 198 ms. The spike's walk is a pass of its own, which reads each nested
  expression again; folded into C192's walk it would share the traversal. That was not
  measured.
- **A chain is cheap once the steps are built.** From each of 54,265 and 95,678 starts, every
  param and binder's name, 8 calls deep:

  | | p50 | p99 | max |
  |---|---:|---:|---:|
  | reef: fns reached, call steps; with maybe steps | 0; 0 | 63; 127 | 435; 443 |
  | shoal: fns reached, call steps; with maybe steps | 0; 0 | 47; 113 | 313; 543 |
  | A chain's walk, maybe steps too, ms: reef; shoal | 0; 0 | 0.13; 0.15 | 0.9; 0.9 |

## The choice

The rule was set before the figures:

- **A stratum C210 follows** is one whose call steps are at least 90% precise on each repo whose
  sample claims any.
- **One under that** is left out, or drawn as maybe steps if its recall gain is large. That means
  15 points on a repo, as X10's rule made a hybrid of a way that far ahead.
- **C210's targets** are the pooled figures, each rounded down to 5 points, as X10 set C192's. A
  precision of 100% is set at 95%, since one miss in six moves it 17 points.
- **The facts fit the hook** if the slowest commit's added time keeps C204's slowest one-commit
  ingest (175 ms) within 250 ms, at most 75 ms added. Otherwise C210 builds the steps on the
  service, from facts it is sent.

What the rule gives:

- **Followed as call steps:** plain, ref-clone, field, through and macro.
- **Drawn as maybe steps:** receivers, for 15 and 18 points of recall. Their one wrong call step
  is C192's: a trait's own fn where the impl's was meant.
- **Left out:** closures, structs built and binders, each for one fault or two. C210 fixes the
  closure's and the macro's faults and scores again on this sample. A stratum then at 90% or more
  on both repos is followed: by the counts above, closure and struct would be, and let still not.
- **C210's targets, on this sample:**
  - Call steps at least 95% precise on both repos.
  - They find at least 45% of this repo's values and 40% of shoal's.
  - With the receivers' maybe steps, at least 60% of each.
  - A return gives its param back at least 95% precisely.
- **The facts C210 keeps,** per blob in C192's facts:
  - each fn's params in order, as locals;
  - each call's receiver's and arguments' reads, each a local, its form and the nested call it is
    read through;
  - each binder's reads and the call its value is the result of;
  - each fn's return points' reads.

  As C210 would keep them, that is 30% and 28% of C192's facts.
- **The steps are built on the service.** The walk itself adds 0 to 11 ms on C204's files. But
  the slowest replayed commit adds 108 ms, past 75. Building every step again takes 127 and
  246 ms over the whole repo. So the client sends each blob's value facts as it sends its items,
  and the service builds the uses, the give-backs and the steps off the hook.
- **No cap of its own.** A chain reaches 63 and 47 fns at p99 on call steps (127 and 113 with maybe
  steps), so C208's 250-fn cap, with its folding, holds nearly every chain.

## Running it

```sh
cargo build --release
./target/release/x12-values stats --name reef --repo ../.. --rev 2587252        # counts and strata
./target/release/x12-values peek --name reef --repo ../.. --rev 2587252 --stratum let   # shaping
./target/release/x12-values sample --name reef --repo ../.. --rev 2587252 --first 1
./target/release/x12-values sample --name shoal --repo ../../../shoal --rev dbfb82e2 --first 101
./target/release/x12-values links --name shoal --repo ../../../shoal --rev dbfb82e2 --grep ClusterBuilder::start
./target/release/x12-values score                                                 # runs/score.md
./target/release/x12-values price --name reef --repo ../.. --rev 2587252
./target/release/x12-values price --name shoal --repo ../../../shoal --rev dbfb82e2
./target/release/x12-values c204 --repo ../..                                      # runs/reef/c204.md
```

The sample is drawn again identically from the same commits and code, so `judged.toml` holds for
it. A change to the walk or the strata changes the draw. `links` prints the links of a repo's fns
holding some text, which names a truth past the 30 candidates a unit lists.

The tests (`tests/values.rs`, `tests/chains.rs`) check each form a read is held in:
- a call's receiver and its arguments;
- params in order with `_` and tuple patterns;
- binders and the calls they are the results of;
- return points, and a read through a nested call;
- fns lining up with C192's;
- and a chain's steps into params, through a binder, through a call giving back, and back out.

Run them from this directory with `reef test --release`.
