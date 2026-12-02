---
name: stale-cargo-index
type: gotcha
description: cargo may keep an index cache entry from long ago (gix-dir's from 2025-12) and refuse a version that exists; delete that crate's file under ~/.cargo/registry/index/*/.cache
---
On 2026-11-29 (C70), enabling gix 0.90's `status` feature failed with "failed to select a version for the requirement `gix-dir = \"^0.32.0\"` ... candidate versions found: 0.18.0". The cause was `~/.cargo/registry/index/index.crates.io-1949cf8c6b5b557f/.cache/gi/x-/gix-dir`, written on 2025-12-27, which cargo kept trusting even after "Updating crates.io index". `curl https://index.crates.io/gi/x-/gix-dir` listed 0.32. Deleting that one cache file, and gix-status's, made cargo refetch it and lock gix-dir 0.32.0 and gix-status 0.37.0.

**How to apply:** when cargo names only old candidates of a crate that crates.io has newer versions of, remove that crate's file under `.cache/<prefix>/` and build again. It is a cache, so removing it is safe.
