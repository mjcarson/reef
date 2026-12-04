---
name: code-graph-timing
type: recipe
description: How C194 timed the code graph's layout (code-graph-layout-ms) in the browser and natively, and the sizes this repo's levels reach
links:
- node:C194
- central/reef-app/examples/code_layout.rs
- central/reef-app/check.py
- note:browser-checks
---
**In the browser (the recorded figure):** build the app with `env -u RUSTFLAGS dx build --release @server --platform server --features embedded` in `central/reef-app`, then `check.py --release --only=c194_the_largest`. The check clones this repo at HEAD into the check's work (`git clone --local`), ingests it as project `reefself` (about 8 s with the debug CLI), finds the module with the most items through `/app/code-graph`, then opens it ten times with the level kept in `reef-app-code:reefself/self`, reading each layout's `data-layout-ms` from `.reef-app-code`. It prints `C194 timing: {...}` with median, lo and hi. A debug build passes it untimed (10.4 ms median at C194).

**Natively:** save a level as `/app/code-graph?project&plan&level&at` answers it (JSON), then `cargo run --release -p reef-app --example code_layout -- level.json 10` in `central/`. It lays the level out as the app does, every group open, focus as root and ghosts on, labels at 7 px a character.

**Sizes at C194 (2026-12-04, this repo at C193):** 15,712 items, 82 crates (each integration test is one), 675 modules. Largest by items: `reef::cli` (275 items, 607 boxes with its 331 outside, 875 arrows): 3.0 ms in the browser (release), 0.9 ms natively. Most arrows: `reef_service::api` (739 boxes, 1,629 arrows): 5.1 ms natively. `reef_service::schema`: 749 boxes, 0.7 ms.

**Why:** the layout is far inside C194's 100 ms; a slow-looking page is more likely the check (see browser-checks' hydration bullet) or a debug build's index read than the layout.
**How to apply:** rerun both after a change to reef-layout, `Scene::of` or what a level draws, and record figures under the `code-graph-layout-ms` key.
