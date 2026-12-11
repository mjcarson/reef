---
name: code-graph-timing
type: recipe
description: How C194, C203, C208 and C209 timed the code graph's layout (code-graph-layout-ms, code-graph-open-ms, code-calls-layout-ms, code-inline-layout-ms) in the browser and natively, and the sizes this repo's graphs reach
links:
- node:C209
- node:C194
- node:C203
- node:C208
- node:C211
- central/reef-app/examples/code_layout.rs
- central/reef-app/check.py
- note:browser-checks
written:
  commit: 7e404efd06650976512e54f27eb014cf0c36f63e
  paths:
    central/reef-app/check.py: 3655b86165e8beb0b360655e47ae7ba94eb280da
    central/reef-app/examples/code_layout.rs: 00424d11b2fdaed107d44a62398a4d3abfff7706
---
**In the browser (the recorded figure):** build the app with `env -u RUSTFLAGS dx build --release @server --platform server --features embedded` in `central/reef-app`, then `check.py --release --only=c203_the_largest`. The check clones this repo at HEAD into the check's work (`git clone --local`), ingests it as project `reefself` (about 8 s with the debug CLI), reads every crate open through `/app/code-graph`, a POST whose JSON body is `{"project","plan","open","code"}` since [C211](node:C211) (`open` is a line per crate or module id), picks the three modules with the most items, then opens the page ten times with those and their crates kept open in `reef-app-code:reefself/self` (`{"open":{"crates":[…],"modules":[…]}}`), reading each layout's `data-layout-ms` from `.reef-app-code` once its `data-open` counts them all. It prints `C203 timing: {...}` with median, lo and hi, and saves the answer it timed as `c203-open.json` in the check's work. A debug build passes it untimed. C194's `c194_the_largest_module_lays_out`, which timed one module's level, is gone with the levels.

**Natively:** `cargo run --release -p reef-app --example code_layout -- <work>/c203-open.json 10` in `central/`. It lays the answer out as the app does, every group open, no root and no ghosts, each arrow counting its edges, labels at 7 px a character. Copy the JSON out of the check's work first: the next `check.py` run wipes it.

**Sizes at C203 (2026-12-05, this repo at a5ac1f0):** 16,446 items, 83 crates, 695 modules. The three largest modules by items are `reef_service::schema` (282), `reef::cli` (275) and `reef_service::api` (274); with their two crates open they draw as 1,180 boxes and 3,738 arrows, laid out in 21.9 ms (21.2 to 24.2) in the browser, release, and 17.3 ms natively. At C194 (this repo at C193), one module's level was far smaller: `reef::cli` drawn with the 331 items around it as 607 boxes and 875 arrows took 3.0 ms in the browser and 0.9 ms natively, and `reef_service::api`'s level, 739 boxes and 1,629 arrows, 5.1 ms natively.

**A fn's calls (C208, `code-calls-layout-ms`):** `check.py --release --only=c208_the_widest` reuses C203's `reefself` ingest, then finds the fn whose calls reach the most fns 8 calls deep by walking the graph with every crate and module open in the check (a solid arrow between fn boxes is a call, a dashed one into a fn inside a trait's box is reversed as the trait's step to an impl's fn). That read goes through `self_graph` (`app_post`); before [C211](node:C211) moved the open set into a POST's body, its query with every module open passed HTTP/2's 16 KB of headers and the browser's fetch got 431, so it went over urllib's HTTP/1.1. It keeps `{"calls":{"from":…,"depth":8,"maybe":false,"open":[]}}` under `reef-app-code:reefself/self`, opens the page ten times, reads `data-layout-ms` once `.reef-app-code`'s `data-calls` names the fn, prints `C208 timing: {...}`, and saves the answer as `c208-widest.json`, which `examples/code_layout.rs` times unchanged. At C208 (2026-12-06, this repo at ec81ddd: 8,897 fns, 731 modules) the widest is `reef::cli::run`, reaching 1,426 fns (the check's own walk counts 1,416); capped at 250 with 1,177 folded, it is 405 boxes and 736 arrows, laid out in 3.4 ms (3.1 to 5.4) in the browser, release, 10.5 ms in a debug build, and 1.3 ms natively.

**A fn's code inlined (C209, `code-inline-layout-ms`):** `check.py --release --only=c209_the_largest` reuses C203's `reefself` ingest, keeps the largest module by items open in its crate with `"inline_code": true` under `reef-app-code:reefself/self`, and times ten openings with code hidden, then ten inlined, then ten of C205's three largest modules inlined, reporting that last alone. It also reads the answer with code five times from the browser (`answer-ms`) and saves it as `c209-inline.json`, which `examples/code_layout.rs` times a third way ("code inlined") when the answer carries code. `/app/code-graph` and `/app/code-calls` take a `code` argument since C209, a JSON body's `"code": false` (or `true`) since C211's POSTs, so a direct read in check.py passes it; a read without it is refused. At C209 (2026-12-06, this repo at 03194ce: 17,298 items, 86 crates, 733 modules) the largest module is `reef_api::code` (300 items): 448 boxes, 852 arrows and 613 lines of code, laid out in 3.3 ms (3.2 to 3.6) inlined against 3.0 ms hidden in the browser, release, and 1.7 ms natively; the three modules inlined, 3,698 lines and 3,775 arrows, in 20.6 ms; the answer with code in 28.6 ms, 197 KB. A debug build lays the largest module out in about 10 ms and answers in about 255 ms, syntect being slow unoptimised.

**Why:** the layout is far inside 100 ms; a slow-looking page is more likely the check (see browser-checks' hydration bullet) or a debug build's index read than the layout.
**How to apply:** rerun both after a change to reef-layout, `Scene::of` or what the code graph draws, and record figures under `code-graph-open-ms`, or `code-calls-layout-ms` for a fn's calls.
