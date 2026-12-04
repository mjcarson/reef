---
name: hook-routes-older-service
type: gotcha
description: A hook (Stop, post-commit) that reads a service route newer than the deployed reef-serve must use the client's `get_if_served` form (e.g. `ties_if_served`), or every node's end prints a 404 page of route-match text
links:
- node:C189
- crates/reef/src/client.rs
- crates/reef/src/hook.rs
promote: true
---
The installed `reef` and central's `reef-serve` are upgraded separately: the client in
`~/.cargo/bin` can be newer than the service it talks to. A route the service doesn't have yet
answers with the app's page as a 404, and `Client::send` turns that into an error whose text is
Dioxus's route-match dump ("Failed to parse route Route did not match: ...").

C189 found this live (2026-12-04): `reef link changed` against a service at C176, which predates
C187's `ties` route, failed that way. Stop calls the same code at every node's end, so every loop
would have shown that dump.

**How to apply:** where a hook or the loop reads a route added recently, use the `_if_served`
form (`Client::get_if_served`, as `notes`, `search` and `ties_if_served` do), and treat `None` as
"this service keeps none of it". Keep the plain form, which errors, for commands a person runs
to read that one thing, such as `reef link ls`.
