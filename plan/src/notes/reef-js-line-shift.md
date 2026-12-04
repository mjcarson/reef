---
name: reef-js-line-shift
type: gotcha
description: Adding code to reef-draw above existing functions changes the reef.js bundle (panic line numbers), forcing a rebuild of three committed copies; add new fns at the end of the file
links:
- note:browser-checks
- node:C182
- crates/reef-draw/src/view.rs
- node:C193
- xtask/src/main.rs
---
`cargo xtask wasm` builds `crates/mdbook-reef/assets/reef.js` byte-for-byte reproducibly, and the repo keeps `example-book/reef.js` and `plan/reef.js` identical to it. Inserting even an unused `pub fn` into a reef-draw file shifts the line numbers of code below it, and the panic locations baked into reef-view's wasm change (4 bytes differed on C28, 2026-11-22), so the bundle no longer matches the committed copies.

Moving reef-view's own code counts too. On C182 (2026-12-03), `search` was made to call a new `search_where` placed at the end of `crates/reef-draw/src/view.rs`, ranking the same way. That changed the bundle (10 lines of reef.js), although an unchanged checkout rebuilt it byte for byte. Leaving `search` untouched and giving `search_where` its own copy of the ranking, just before the file's `#[cfg(test)] mod tests`, kept the bundle identical, since test code isn't in the wasm.

**The committed bundle is built without wasm-opt (found C193, 2026-12-04).** `cargo xtask wasm` runs `wasm-opt -Os` whenever one is on PATH, and with binaryen 129's or 123's the bundle came out 807 and 812 KiB against the committed 889 KiB, so an unchanged checkout no longer matched. Build with no wasm-opt on PATH to reproduce it. C193's change to every drawing path (`Scene::of`, `markup::diagram` over `Boxes`) did change the bundle, and the same example-book pages drew identical markup under the old and new bundle (Playwright, at load, with a group opened and with a box selected).

**Why:** a reef-app-only helper (C28's `reef_draw::web::docs::forget`) would otherwise drag in a rebuild and three changed 834 KiB bundles.
**How to apply:** when adding something to reef-draw that reef-view doesn't use, put it at the end of the file, then run `cargo xtask wasm` and check `git diff --quiet crates/mdbook-reef/assets/reef.js`. If reef-view's behaviour really changes, rebuild and run `mdbook-reef install` on both books. Related: [browser-checks](note:browser-checks).
