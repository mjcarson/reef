---
name: reef-js-line-shift
type: gotcha
description: Adding code to reef-draw above existing functions, or a whole new module, changes the reef.js bundle, forcing a rebuild of three committed copies; add new fns at the end of a file, and a new module behind a feature reef-view leaves off
links:
- node:C209
- crates/reef-layout/src/lib.rs
- code:crates/reef-layout/src/lib.rs::layout_ported
- code:crates/reef-draw/src/view.rs::Scene::with_code
- note:browser-checks
- node:C182
- crates/reef-draw/src/view.rs
- node:C193
- node:C205
- crates/reef-draw/src/boxes.rs
- xtask/src/main.rs
- code:crates/reef-draw/src/view.rs::Scene::with_rows
- code:crates/reef-draw/src/markup.rs::rows_sized
- code:crates/reef-draw/src/markup.rs::rows_svg
- node:C207
- crates/reef-draw/src/lib.rs
- crates/reef-draw/Cargo.toml
- node:C212
written:
  commit: 34dc532e7f117e53a09ed664e566b7616d08cc49
  paths:
    crates/reef-draw/Cargo.toml: bbbf619dde42b71f0eb1d267b4957eb8842becbb
    crates/reef-draw/src/boxes.rs: 7f1c925f30354727dc8487196a3eceb7803d61a6
    crates/reef-draw/src/lib.rs: 85d6a8b80dec26c5844cde299fb7fe2834332c72
    crates/reef-draw/src/view.rs: 297c1559c914fd788f80bf2c898e4cc759184325
    crates/reef-layout/src/lib.rs: 6c57fca869460bc70821b09a861e60430c6ff838
    xtask/src/main.rs: c013ee379bdf78a486bf273346bc20ac8267dc02
  code:
    code:crates/reef-draw/src/markup.rs::rows_sized:
      name: rows_sized
      kind: fn
      sig: 8cd4c35f0f528d1a
      body: 2bf28a3bbdd3c1ed
    code:crates/reef-draw/src/markup.rs::rows_svg:
      name: rows_svg
      kind: fn
      sig: 9c8c0f96161b32e2
      body: 11a934e0f1113c2e
    code:crates/reef-draw/src/view.rs::Scene::with_code:
      name: Scene::with_code
      kind: fn
      sig: 91e1858ca834ff0c
      body: 5a821e80efad4cfd
    code:crates/reef-draw/src/view.rs::Scene::with_rows:
      name: Scene::with_rows
      kind: fn
      sig: 7d2a9d7efac4b79f
      body: 9f4753a19deb70a0
    code:crates/reef-layout/src/lib.rs::layout_ported:
      name: layout_ported
      kind: fn
      sig: ca466e44b8ce4dbe
      body: 1c1950618c03d117
---
`cargo xtask wasm` builds `crates/mdbook-reef/assets/reef.js` byte-for-byte reproducibly, and the repo keeps `example-book/reef.js` and `plan/reef.js` identical to it. Inserting even an unused `pub fn` into a reef-draw file shifts the line numbers of code below it, and the panic locations baked into reef-view's wasm change (4 bytes differed on C28, 2026-11-22), so the bundle no longer matches the committed copies.

Moving reef-view's own code counts too. On C182 (2026-12-03), `search` was made to call a new `search_where` placed at the end of `crates/reef-draw/src/view.rs`, ranking the same way. That changed the bundle (10 lines of reef.js), although an unchanged checkout rebuilt it byte for byte. Leaving `search` untouched and giving `search_where` its own copy of the ranking, just before the file's `#[cfg(test)] mod tests`, kept the bundle identical, since test code isn't in the wasm.

**The committed bundle is built without wasm-opt (found C193, 2026-12-04).** `cargo xtask wasm` runs `wasm-opt -Os` whenever one is on PATH, and with binaryen 129's or 123's the bundle came out 807 and 812 KiB against the committed 889 KiB, so an unchanged checkout no longer matched. Build with no wasm-opt on PATH to reproduce it. C193's change to every drawing path (`Scene::of`, `markup::diagram` over `Boxes`) did change the bundle, and the same example-book pages drew identical markup under the old and new bundle (Playwright, at load, with a group opened and with a box selected).

**What a reef-app-only feature can add without changing it (C205, 2026-12-05):** a default method at the end of the `Boxes` trait (`rows`), which shifted `impl Boxes for Graph` about 14 lines down, and new fns and an `impl Scene` block placed just before `markup.rs`'s and `view.rs`'s `#[cfg(test)] mod tests` (`rows_sized`, `rows_svg`, `Scene::with_rows`) left the bundle byte-identical, before and after rustfmt. What reef-view builds was left alone: `Scene::of`, `markup::sizes` and `markup::diagram` unchanged, and no field added to `BoxSize` or `Scene`, so the rows travel beside the scene (`Vec<BoxRows>` in reef-app's `Drawing`), and `Scene::with_rows` keeps its own copy of the layout's input rather than `Scene::of` calling a shared helper.

**A new module changes it too, even one reef-view never calls (C207, 2026-12-05):** `pub mod series;` in `crates/reef-draw/src/lib.rs`, its code reaching only perf's public `ChartView`, `Hover`, `nice_ticks` and `tick`, changed 277 bytes of reef.js, while lib.rs as it was at HEAD rebuilt it byte for byte. Declaring it `#[cfg(any(test, feature = "series"))]`, with `series = []` in reef-draw's features and `features = ["series"]` on reef-app's dependency alone, left the bundle identical: reef-view's wasm compiles reef-draw as before, and reef-draw's own `cargo test` still runs the module's tests.

**A clean HEAD no longer rebuilds the committed bundle (found C209, 2026-12-06):** `git stash`, then `cargo xtask wasm` with no wasm-opt on PATH, gave a reef.js whose wasm was 10 KiB larger than the committed one (2,270 functions against 2,244), with `RUSTFLAGS` set (`-C target-cpu=native`) or unset alike, so something outside the repo drifted since C193 last built it. So judge a change against HEAD built in the same sitting: build at HEAD (stashed), copy the bundle aside, `git stash pop`, build again, `cmp` the two, then `git checkout -- crates/mdbook-reef/assets/reef.js`. On C209 the two were byte-identical, with two default methods added at the end of the `Boxes` trait (`code`, `call_lines`), which moved `impl Boxes for Graph` about 25 lines, `pub` fns and types after reef-layout's `svg_path` (`layout_ported`, `Port`, `Ports`), and new fns and types before `markup.rs`'s and `view.rs`'s tests (`code_sized`, `code_svg`, `BoxCode`, `Inlined`, `Scene::with_code`).

**[C212](node:C212) rebuilt the committed bundle (2026-12-11):** its change to `layout`'s `spread_ports` (a `BTreeMap` for a `HashMap`) changed reef-view's wasm, so the three copies were rebuilt, carrying C209's drift with it (915,879 to 929,695 bytes, 644 KiB wasm; only the base64 line changed, the glue identical). Two builds in a row gave it byte for byte, so a clean HEAD rebuilds the committed bundle again, until something outside the repo drifts once more. Its example-book pages (`plan.html`, `future-work/scans/whats-left-todo.html`) drew with no page errors and identical markup across two Playwright loads once `data-layout-ms` and the marker's per-mount id (`reef-arrow-<n>-<random>`) were stripped; wait for `.reef-mounted path` with `state="attached"`, since the first match is the arrowhead in `<defs>`, never visible.

**Why:** a reef-app-only helper (C28's `reef_draw::web::docs::forget`) would otherwise drag in a rebuild and three changed 834 KiB bundles.
**How to apply:** when adding something to reef-draw that reef-view doesn't use, put it at the end of the file, or a module of it behind a feature only reef-app turns on, then run `cargo xtask wasm` and check `git diff --quiet crates/mdbook-reef/assets/reef.js`. If reef-view's behaviour really changes, rebuild and copy it over `example-book/reef.js` and `plan/reef.js` (or run `mdbook-reef install` on both books, `--no-skill` here). Related: [browser-checks](note:browser-checks).
