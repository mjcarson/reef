---
name: boxed-stream-futures
type: gotcha
description: a Service method that streams `self.method(..)` futures through `stream::iter(..).map(..).buffered(n)` breaks axum's routes with "lifetime bound not satisfied" (rust#100013); box each future first
---
In reef-service, `stream::iter(ids).map(|id| self.read(plan, id)).buffered(16)` inside any
`Service` method reached from an api.rs route fails the whole crate's build at the `.route(...)`
lines with "lifetime bound not satisfied" (rust#100013), far from the cause. Collect the futures
boxed first, `Vec<BoxFuture<'_, _>>` via `futures_util::FutureExt::boxed`, then
`stream::iter(reads).buffered(n).try_collect()` (C170's `plan_documents`).

**Why:** the closure's higher-ranked lifetime leaks into every handler future's `Send` proof.

**How to apply:** when a reef-service build suddenly errors on api.rs routes after an async
change, look for a combinator closure returning a borrowing future, and box it.
