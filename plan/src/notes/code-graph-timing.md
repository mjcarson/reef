---
name: code-graph-timing
type: recipe
description: How C194 and C203 timed the code graph's layout (code-graph-layout-ms, code-graph-open-ms) in the browser and natively, and the sizes this repo's graphs reach
links:
- node:C194
- node:C203
- central/reef-app/examples/code_layout.rs
- central/reef-app/check.py
- note:browser-checks
written:
  commit: a5ac1f0236c18f1c9b86fb040bad96d574e698db
  paths:
    central/reef-app/check.py: f3de8b523474c1e675ea9640ea6e75121119e1f1
    central/reef-app/examples/code_layout.rs: 759824212c04442a0693da17c4b400759487e345
---
**In the browser (the recorded figure):** build the app with `env -u RUSTFLAGS dx build --release @server --platform server --features embedded` in `central/reef-app`, then `check.py --release --only=c203_the_largest`. The check clones this repo at HEAD into the check's work (`git clone --local`), ingests it as project `reefself` (about 8 s with the debug CLI), reads every crate open through `/app/code-graph?project&plan&open` (`open` is a line per crate or module id), picks the three modules with the most items, then opens the page ten times with those and their crates kept open in `reef-app-code:reefself/self` (`{"open":{"crates":[…],"modules":[…]}}`), reading each layout's `data-layout-ms` from `.reef-app-code` once its `data-open` counts them all. It prints `C203 timing: {...}` with median, lo and hi, and saves the answer it timed as `c203-open.json` in the check's work. A debug build passes it untimed. C194's `c194_the_largest_module_lays_out`, which timed one module's level, is gone with the levels.

**Natively:** `cargo run --release -p reef-app --example code_layout -- <work>/c203-open.json 10` in `central/`. It lays the answer out as the app does, every group open, no root and no ghosts, each arrow counting its edges, labels at 7 px a character. Copy the JSON out of the check's work first: the next `check.py` run wipes it.

**Sizes at C203 (2026-12-05, this repo at a5ac1f0):** 16,446 items, 83 crates, 695 modules. The three largest modules by items are `reef_service::schema` (282), `reef::cli` (275) and `reef_service::api` (274); with their two crates open they draw as 1,180 boxes and 3,738 arrows, laid out in 21.9 ms (21.2 to 24.2) in the browser, release, and 17.3 ms natively. At C194 (this repo at C193), one module's level was far smaller: `reef::cli` drawn with the 331 items around it as 607 boxes and 875 arrows took 3.0 ms in the browser and 0.9 ms natively, and `reef_service::api`'s level, 739 boxes and 1,629 arrows, 5.1 ms natively.

**Why:** the layout is far inside 100 ms; a slow-looking page is more likely the check (see browser-checks' hydration bullet) or a debug build's index read than the layout.
**How to apply:** rerun both after a change to reef-layout, `Scene::of` or what the code graph draws, and record figures under `code-graph-open-ms`.
