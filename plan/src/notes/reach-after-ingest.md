---
name: reach-after-ingest
type: gotcha
description: A commit's tests' reach is kept in a task the edges' route starts after it answers, so a test reading the kept reach or the code graph after an ingest must await `Service::reach_settled()` first
links:
- node:C195
- node:C197
- central/reef-service/src/service/reach.rs
- code:central/reef-service/src/service/reach.rs::Service::reach_settled
- code:central/reef-service/src/service/reach.rs::Service::keep_reach
---
`PUT .../code/commits/{commit}/edges` answers once the edges are kept, then keeps the commit's tests' reach in a spawned task (`Service::keep_reach`), so the post-commit hook's ingest waits on none of it. A test that runs `reef code ingest` and reads `store().commit_reach(..)` straight after can find none yet. The route counts each keep as pending before it answers, so `cx.ax.service.reach_settled().await` after the ingest is deterministic: no sleep or poll is needed.

**Why:** C195's keep builds the commit's whole index and walks every test fn, which on this repo takes seconds in a debug build, too long for the hook's 250 ms.
**How to apply:** after any ingest in a test that reads reach, call `reach_settled()`. A reader that doesn't wait still gets right answers: the index walks the reach itself where none is kept. reef-serve installs no tracing subscriber, so `keep_reach`'s `info!` line prints nowhere; read figures from a test instead (`this_repos_reach_is_kept_timed`).
