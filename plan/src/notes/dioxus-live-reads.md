---
name: dioxus-live-reads
type: gotcha
description: reef-app live pages — use_server_future suspends again on every restart; a server-rendered read races the live-only change stream, so changes before the EventSource opens are lost unless the first `open` bumps a re-read
links:
- note:browser-checks
---
Two traps found building the front page explorer (C121, 2026-11-28):

- **`use_server_future(...)?` suspends on every restart, not just the first read** (dioxus-hooks 0.7.10 `Resource::suspend` checks the state, not the value). A live re-read through it blanks the page back to its suspense fallback. Keep the server future dependency-free for the SSR read, and re-read with a plain `use_resource` that answers `None` while its counter is 0; a restarted `use_resource` keeps its old value until the new one lands.
- **SSR reads before the change stream subscribes.** The stream is live-only and opens in a `use_effect` after hydration, so a write between the server's read and the EventSource's `open` is lost. C121's check caught it: a `reef start` right after `goto("/")` never showed. Fix: `live::Counter.opened = true` bumps that counter on the stream's first `open` too. Only the explorer's counter sets it; the plan page (payload read in a client resource) may have the same gap, unverified.

**Why:** both look like flaky checks rather than design bugs; the second passed in isolation and failed only when the check moved fast.
**How to apply:** for any new live page in reef-app, read after subscribing or bump on first open, and never put reactive deps in a `use_server_future`. Related: [browser-checks](note:browser-checks).
