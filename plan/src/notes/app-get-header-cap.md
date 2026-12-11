---
name: app-get-header-cap
type: gotcha
description: A reef-app `#[get]` server fn's arguments ride in its URL, which hyper's HTTP/2 server refuses past 16 KB of headers with 431 (HTTP/1.1 takes it); an argument that can grow goes in a `#[post]`'s JSON body
links:
- node:C211
- central/reef-app/src/calls.rs
- central/reef-app/check.py
- code:central/reef-app/src/calls.rs::code_graph
- code:central/reef-app/src/calls.rs::code_calls
promote: true
written:
  commit: 7e404efd06650976512e54f27eb014cf0c36f63e
  paths:
    central/reef-app/check.py: 3655b86165e8beb0b360655e47ae7ba94eb280da
    central/reef-app/src/calls.rs: a407c7e627516b0894241324aec5e0795a7e2e38
  code:
    code:central/reef-app/src/calls.rs::code_calls:
      name: code_calls
      kind: fn
      sig: 4a7cbca928cad023
      body: dc0bf4ec42473e37
    code:central/reef-app/src/calls.rs::code_graph:
      name: code_graph
      kind: fn
      sig: b1371438cc802c9f
      body: 2ca21593b7831119
---
A Dioxus 0.7 `#[get("/app/x?a&b")]` server fn sends every argument in the query, and the app is served by `axum::serve` over `TlsListener`, which offers h2 by ALPN with hyper 1.x's default `max_header_list_size` of 16 KB and no way to raise it there. A browser speaks h2 to it, so a query past about 16 KB answers 431 in the browser while urllib, curl or a Rust test over HTTP/1.1 reads it fine. [C211](node:C211) found it on the Code view's open set (400 module ids, 21.5 KB: 431).

`#[post("/app/x")]` with the same signature sends the arguments as a JSON object of the fn's named args (`{"a": …, "b": …}`, an `Option` as `null`), with no 16 KB cap (axum's `Json` takes 2 MB), as `/app/search`, `/app/code-graph` and `/app/code-calls` do. The Rust callers don't change. A direct read in check.py posts that body (`app_post(path, args)`, or `fetch(path, {method: 'POST', headers: {'content-type': 'application/json'}, body: JSON.stringify(args)})`).

**Why:** a GET whose argument grows with use (an open set, a list of ids) works in every test until a long-used reader's set passes 16 KB, and then fails for good in the browser alone.
**How to apply:** give any app call whose argument isn't bounded small a `#[post]`. To check a browser read goes over h2, read `nextHopProtocol` from `performance.getEntriesByType('resource')`. A GET with a 20,000-character query (C211's check uses `/app/code-find`) still answers 431, which shows the cap is in place.
