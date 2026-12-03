# Architecture

## Context

reef today is one book at a time. `mdbook-reef` walks a book's `src`, parses each node's
frontmatter, renders its markdown, resolves its doc links on disk, and embeds the whole plan as
JSON in every page that draws it. The viewer, `reef-view`, reads that JSON from the page and
recomputes status and readiness in the browser. Centralized reef keeps the model and the viewer.
It replaces where the nodes come from and who serves them.

The crates, once this plan is done:

| Crate | Builds on | Does |
|---|---|---|
| `reef-model` | stable, native and wasm | nodes, the checked graph, views (unchanged) |
| `reef-layout` | stable | the layout (unchanged) |
| `reef-render` | stable | markdown rendering, doc links, why/what extraction over a `DocSource` ([C1](#a-model-any-source-can-feed)); a book's node files read, and the links in a node moved to another file ([C26](../milestones/m6.md)) |
| `reef-view` | stable, wasm | the viewer, plus a `mount` entry point ([C12](app.md#the-viewer-inside-the-app)) |
| `mdbook-reef` | stable | the static mode, now over `reef-render`'s filesystem source |
| `reef-api` | stable | the service's data types, and the JSON API's requests, answers, paths and changes ([C53](../milestones/m3.md)) |
| `reef` | stable | the CLI, the MCP server and the hooks, all HTTP clients of the JSON API, and the only code that reads a node's checkout ([C30](../milestones/m7.md)) |
| `reef-service` | nightly; stable built external-only | the store and the model: the only code that touches shoal, in-process or external ([C57](../milestones/m2.md)); the JSON API's router, and `reef-serve`, which serves it alone |
| `reef-app` | nightly; stable built external-only | the Dioxus fullstack app on axum, which also mounts the JSON API |
| `reef-shoal` | nightly | the external node: shoal's node program over reef's schema ([C57](../milestones/m2.md)) |

## Shoal in the build

reef builds against shoal's `ScanSupport` branch, a local checkout used by path. Shoal is not on
crates.io, and its glommio is a path dependency too. Shoal's server needs nightly Rust
(`#![feature(trivial_bounds)]` in shoal-core), a patched glommio checked out at `../glommio`,
`-Ctarget-cpu=native` for gxhash, and locked memory. reef's workspace is stable, `mdbook-reef`
should stay publishable, and the viewer's wasm build must never pull shoal in.

Shoal's client half needs none of that. `shoal` with `default-features = false` and a
`#[shoal::db(client)]` schema builds on stable 1.98, with or without `-Ctarget-cpu=native`. Its
tree holds tokio, kanal and gxhash, but no glommio and no shoal-core.

Shoal can run inside a tokio program (`ShoalPool::<Db>::start(conf)` then `pool.ready(timeout)`,
as `shoal/examples/tmdb.rs` does), or as a node program, a three-line binary calling
`shoal::server::node::main::<Db>()`, that clients reach over the network. Either way the client
is the same: an in-process pool is reached over loopback TCP too.

### Design choices

- **Both: in-process unless an external node is configured.** With no node's address in its
  config, reef-service starts a pool in its own process and connects to the address it binds.
  With one, it connects to that node. Only start-up differs, so the rest of the service sees one
  client. A restart costs the same either way ([What X1 found](#what-x1-found)).
- **Only `reef-service`, `reef-app` and `reef-shoal` depend on shoal.** Every other crate stays
  stable, and `cargo tree` of the stable workspace and of the wasm build shows no shoal.
- **The engine is a feature, `embedded`, given to the server build alone.** It turns on
  `shoal/server` and swaps `#[shoal::db(client)]` for `#[shoal::db]`. It can't be a Cargo
  default, because dx keeps default features on in the wasm build too, so dx builds the server
  with `@server --platform server --features embedded`. Without it, the service is external-only
  and builds on stable.
- **One schema, two halves.** reef's tables and its one `#[shoal::db]` struct are a module of
  reef-service: the whole schema with `embedded`, the client half alone without it. reef-shoal
  depends on reef-service with `embedded`, for the schema and for the config checks
  ([C10](../milestones/m2.md)), so the client and the node can't disagree on the fingerprint.
- **reef's config names shoal.** It is TOML at `$REEF_CONFIG`, else
  `$XDG_CONFIG_HOME/reef/config.toml`. Under `[shoal]`, an `address` means an external node, and
  `data`, `cores` and `memory` set the in-process pool's data directory, shards and per-shard
  budget. An external node reads a shoal config of its own (`reef-shoal serve --conf shoal.yml`).
- **A separate `central/` workspace, on nightly.** It holds reef-service, reef-app and reef-shoal,
  and uses the stable crates by path. A workspace with an `embedded` feature locks shoal-core and
  glommio even while the feature is off, so it needs both checkouts beside it. The stable
  workspace and the committed `reef.js` build stay as they are.
- **`-Ctarget-cpu=native` for the host only.** It goes in `central/.cargo/config.toml` under
  `[target.x86_64-unknown-linux-gnu]`, never in an exported `RUSTFLAGS`, which dx passes to the
  wasm build too.

### What X1 found

Tried in `spikes/x1-shoal`, a scratch Dioxus 0.7.10 fullstack server that runs shoal either way
and answers a round trip on a plain JSON route and through a server function.

- **A restart costs the same in both modes.** A `dx serve` restart, from an edit to the first
  round trip from the new build, took 1.76 s in both modes (five rounds each). An in-process
  pool is ready 40 ms after it starts, which is lost in dx's rebuild and relaunch. Built on stable
  without the engine, external-only took 1.49 s.
- **Data survives the server being killed.** dx kills its server on every rebuild. A row written
  before survives SIGKILL and SIGTERM alike, and an external node's stop and start. The data
  directory's lock is a file lock, released with the process.
- **Killing dx alone orphans its server.** The orphan keeps the data directory locked, and the
  next start fails with `StorageDirectoryLocked`. Anything that runs `dx serve` stops its whole
  process group.
- **`dioxus::serve` runs its closure again after a hot-patch**, so the store opens once and
  never starts a second pool. `--hot-patch` itself failed to build the wasm client under dx
  0.7.10 ("exceptions proposal not enabled"), so it is untried with shoal.
- **An exported `RUSTFLAGS=-Ctarget-cpu=native` breaks the wasm client.** wasm32 then reports no
  target features. wasm-bindgen leaves its externref table out, and its CLI fails to find
  `__externref_table_alloc`. dx keeps the host-only flag from `.cargo/config.toml`.
- **The pool starts on a thread of its own.** `start` and `ready` block, and shoal's error can
  carry a panic payload that isn't `Sync`. `cores` must be set, or a shard is pinned to every CPU
  but cpu 0.
- **Dioxus's logger wins.** `dioxus::serve` installs its subscriber before the closure runs, so
  an in-process pool doesn't call shoal's `trace::setup`, and its spans go to Dioxus's logger.
- **Shoal's data paths must be absolute.** A relative one fails to open with EBADF, and `SHOAL_*`
  variables can't set a nested key, so an external node's config is written out with the path
  filled in ([C10](../milestones/m2.md)).
- **A get that finds nothing is an error.** `send_one` reports it as `QueryDidNotSucceed`
  (shoal's known issue 55), which the store reads as no row ([C7](../milestones/m2.md)).
- **The JSON API shares the app's port.** A plain axum route on `dioxus::server::router` answers
  beside the server functions ([C13](../milestones/m4.md)).

## A model any source can feed

`Graph::build(Vec<Node>)` in `reef-model` is already independent of where nodes come from, and
`Payload { nodes }` is what the viewer reads. What sits above it is not:

- `Plan::load` in `crates/mdbook-reef/src/plan.rs` walks files with `std::fs`;
- the why, the what and the design choices are taken from linked docs read off disk;
- links follow mdbook's path conventions (`paths.rs`), and every node's provenance is a file and
  line.

### Design choices

- **`reef-render` gets the rendering and doc resolution**, over a `DocSource` trait that reads a
  doc by path and lists its headings. It has a filesystem source, which mdbook-reef uses, and an
  in-memory one. The service reads a project's repo through `RepoSource`, which no link may
  leave ([C14](app.md#docs-in-central-mode)), with the plan's own pages `Layered` over it
  ([C28](../milestones/m6.md)).
- **The example book is the test.** Its payload JSON must be byte-identical before and after
  the move, and `mdbook-reef check` must print the same.
- **Names, not just ids.** A node's full name is `project/plan/id` ([C2](../milestones/m1.md)).
  A bare id still resolves within its own plan, so stored specs read like frontmatter. `needs`
  across plans are not supported at first.

## A node's kind

A node's kind, whether it is a feature, a fix, an optimization or a spike, is told only by its
id's prefix and the wording of its why, so nothing can draw it, filter by it or list by it, and a
number like shoal's "Item 346" is just text in a title. shoal's book keeps its work as numbered
registers instead: F1–F169 delivered features, Items 1–455 known and resolved issues, O1–O197
optimizations, X spikes, Q questions and M milestones, each page kept for good. A node carries
its kind, and a plan's book lists its nodes by kind ([M17](../overview.md)). How the kind is drawn
and filtered is in [Kinds on the canvas](app.md#kinds-on-the-canvas).

### Design choices

- **`NodeKind`, in reef-model.** Six kinds are numbered, each holding a number and a name:
  `Feature`, `Issue`, `Optimization`, `Spike`, `Question` and `Milestone`. Four are not:
  `Refactor`, `Docs`, `Chore` and `Generic`. `Generic` is a node's kind when it names none.
  `reef_model::Kind` already names a criterion's kind, so this one is `NodeKind`.
- **A short form and a long one.** `kind: feature` takes its number from the id's digits (C138
  is Feature 138, X4 Spike 4, M16 Milestone 16), so nothing is renumbered, and its name from the
  title, with a leading id dropped. `kind: { issue: 346, name: Paced reads go out together }`
  gives both. A kind is written back in the short form when its number and name are those
  defaults, and a node with none writes no `kind`.
- **The name is the title.** A numbered node's title is its name alone, since the badge carries
  the number, and with `title` left out the title is the name its kind gives. Text lists (`next`,
  `queue ls`, search) print the tag before it: `Feature 138 A queued node's badge on the
  canvas`. An unnumbered kind's node keeps its title as it is.
- **Checked as any key is.** An unknown kind, a numbered kind with no number to take (an id
  with no digits, and none written), and two nodes of one kind sharing a number are each a
  problem. Any kind may go on a group, a milestone's most often.
- **Kept in the spec's JSON.** `NodeSpec` is stored as JSON in `NodeRow.spec`, so `kind` needs
  no column, and `NodeRow` and `SCHEMA_ID` are unchanged. `KEY_ORDER` in `store/history.rs`
  names `kind`, so a node's history shows a change to it in place.
- **An older reef drops it.** A binary from before it reads a node without `kind` and puts it
  back without it, so reef's own install is a reinstall and a restart before any node is given
  one (`docs/src/internals/own-plan.md`).
- **A register fence.** A ```` ```reef ```` fence with `register = "<kind>"` draws a table of
  the plan's nodes of that kind, split into done and open: Features Delivered and Planned,
  Issues Resolved and Open, Optimizations Taken and Open, Spikes Reported and Open, Questions
  Decided and Open, Milestones Delivered and Ahead. A numbered kind's rows are in number order,
  an unnumbered kind's in the plan's, under Done and Open. Each row gives the number, the name
  as a `node:` link, a status badge, and the node's `what` if it is done or its `why` if it is
  open. `register` with a view's keys (`root`, `focus`…) is a problem.
- **Drawn from the built plan, by reef-render** ([C148](../overview.md)). `registers::html` draws
  it from a `Graph` whose whys and whats are rendered: the service builds the plan, as its
  payload is built, for a chapter that holds one and puts the register in a run of HTML, so the
  Docs pane, which reads its open chapter again on every node put, follows it with no change of
  its own. mdbook-reef draws it in place of the fence, each name leading to the chapter its node
  is written in, with no blank line so it stays one HTML block. A list with nothing in it says
  "None yet."
- **The plan's book ends with its registers.** A plan's docs end with a generated Registers
  part, one chapter per kind its nodes have, at `registers/<kind>.md`, and a plan page at that
  path replaces its chapter. The app's Docs pane shows them, following the plan live, and
  `reef export` writes them as pages its SUMMARY lists, which mdbook-reef draws in a static
  book. A generic node is in none.
- **Read under the plan's docs** ([C148](../overview.md)). `WithRegisters` reads each register's
  chapter, the fence under its kind's plural, beneath the plan's pages and its repo, so a page
  or a file at its path replaces it, and lists it in no folder, so a folder book never takes it
  for one of its own. Check reads a named summary through it, so one may list a register, and
  the part then leaves that chapter out. Export writes each as that text, listed last under
  `# Registers`, and import leaves out a file that says just that, so a round trip adds no
  page.
- **The node stays the record.** A register only lists. A node's body and its doc page stay its
  long-term record, as a shoal feature's or resolved issue's page is, and a done node is never
  removed.
- **Kinds read from numbered titles** ([C150](../overview.md)). A plan taken from shoal's books
  carries its numbers in its titles, so `reef node kinds` reads them: a title that opens with
  `Item 346`, or `I`, `F`, `O`, `X`, `Q` or `M` and a number that a break follows, names its
  kind, and else an id that is such a letter and number alone (`X17`).
  `reef_model::kind::numbered_by` reads them, uppercase only, as mdbook-reef's `label_key`
  does. It lists what it would set, and `--apply` puts every node it lists as one batch, so
  each node's version moves once and a number two nodes would share puts none. A node given a
  kind is titled by its name, the rest of its title, since its badge carries the number. A node
  that writes a kind, `generic` too, is left as it is.

## One service, two front doors

The app, the CLI, the MCP server and the hooks all change the same plans. If each touched shoal,
versions, validation, atomic writes and derived state would each be written several times.

### Design choices

- **One service layer.** `reef-service` is the only code that opens shoal. Each put is checked
  against the whole plan with `mdbook-reef check`'s rules, and a put that breaks the plan is
  refused with check's message.
- **A write is refused only if it adds a problem.** The plan is built as it stands and as the
  write would leave it, and only problems found after that weren't found before refuse it.
  A stored node's problems sit at its name, with no line, so they hold still across writes,
  and a fix gets through on a plan that already has other problems.
- **Puts come in batches, checked as one change.** A group with no members is work that says
  neither why nor what, and a member alone names a group that isn't a node, so neither could
  go in first. Each put names the version its writer read. The check runs under the plan's
  write lock, so two writes fine alone can't break the plan together.
- **Docs come from the project's working tree, or its fetched commit.** A stored node's links
  resolve from its repo's root, where import puts them ([C26](../milestones/m6.md)), so a link to a missing
  doc or heading is refused, and a why or a what can still come from a doc. A project registered
  by its git URL ([C49](../milestones/m10.md)) reads them from the service's bare clone at the commit last
  fetched, through gix, so every read of one moment sees one commit, and a fetch lands whole.
- **Two front doors onto it.** A plain JSON API on axum (typed in `reef-api`) for the CLI, the
  MCP server and the hooks; Dioxus server functions for the app. Both run in one axum server,
  and the CLI never depends on the app's wire format.
- **The service's data types are the API's.** A node as read, written and put, the outcome of a
  put or a whole-plan write, a project and a plan live in `reef-api` with serde, and reef-service
  re-exports them, so the service, the JSON API and the app's server functions share one set.
  A change to one of them changes the wire.
- **Changes are server-sent events,** live only: a client reads what it needs, then follows the
  stream, and one that falls behind is told how many changes it missed.
- **Each new kind of data adds three things:** an operation on the service, a JSON route and a
  server function. This holds for the queue, work records, comments and the loop's state.
- **Every caller signed in, plain HTTP on localhost, and TLS beside it.** One layer
  signs callers in for both front doors ([Users and sign-in](#users-and-sign-in)), and refuses
  writes from other origins. The loopback port serves plain HTTP to this host, and other hosts
  are served over TLS on a listener beside it ([Served beyond localhost](#served-beyond-localhost)).

## Users and sign-in

Beyond one machine, reef can't tell who is editing, and anyone who reaches its port can read and
write every plan ([C48](../milestones/m10.md)). Users sign in, and one axum layer guards both front doors. It
comes first in [M10](../milestones/m10.md), since an author on every write ([C50](../milestones/m10.md)) and serving beyond
localhost ([C51](../milestones/m10.md)) both build on it.

### Design choices

- **Always on, loopback too** ([C128](../milestones/m15.md)). Every caller signs in, and nothing in reef's
  config turns it off: `[auth] required = false` is refused as the config is loaded, naming the
  key, and `true` is read and changes nothing. Until C128 sign-in was off unless the config asked
  for it, so a single user's server, reef's own among them, ran with no login, and every write
  there named nobody.
- **One layer for both front doors.** `auth::guard` in reef-service wraps the JSON API in
  reef-serve, and reef-app's whole router: its pages, its server functions, the JSON API it
  mounts and Dioxus's static files. It finds who is calling, from `Authorization: Bearer` or the
  sign-in cookie, and hands every route a `Caller`, which the app's server functions read through
  Dioxus's request context.
- **Everything is guarded but signing in.** A caller who isn't signed in reaches only the sign-in
  page and its form, the token route, `/api/v1/me`, the users' routes, which judge their callers
  themselves, the client's routes ([C117](../overview.md)), and the app's stylesheet and static files. A page a browser
  opens is sent to `/sign-in?next=…`. The app's server functions, the JSON API, a fetched doc
  and the change stream are answered 401, with `WWW-Authenticate: Bearer`.
- **Users in shoal, passwords as argon2id hashes.** A user is a row under their name, and a token
  a row under its SHA-256 ([Users and tokens](store.md#users-and-tokens)). Hashing runs off the
  async threads, two at a time, since each takes 19 MiB and a core.
- **A password is traded for a token once.** `reef login` asks for the password on the terminal
  with echo off, or reads `--password-file`, and keeps only the token the service issues, 32
  random bytes shown once. The CLI, the MCP server, the hooks and a runner's sessions send it as
  `Authorization: Bearer`, read again for each request, so a process started before the login
  sends it too.
- **Tokens kept a server each, in a file of the user's own.**
  `$XDG_CONFIG_HOME/reef/credentials.toml`, readable by its owner alone, keyed by the server's
  root. `--credentials` names another file, `$REEF_TOKEN` gives a token outright, and
  `$REEF_CREDENTIALS` names a file, in that order, so a test or a script decides for itself.
- **A browser signs in on the service's own page.** `/sign-in` is plain HTML reef-service
  serves, so reef-serve has one too, under a policy that lets no script run. Its form sets an
  HttpOnly, SameSite=Strict cookie for 30 days, `Secure` when it is set over TLS, and goes on
  only to a path of this origin.
- **The first user comes from the service's own host,** over loopback, and is an admin. After
  that only an admin adds or lists users. `reefadm deploy`, a team server's and a user's alike,
  and `reefadm upgrade` or `deploy --adopt` of a server with no user, add the first admin and sign
  them in from the host, its password asked before the build, and take an older config's
  `required = false` out.
- **Nothing is backdated.** What was written before C128 keeps no author, and the tests and
  `check.py` each sign in as a user of their own.
- **A wrong name and a wrong password are told alike.** A name no user has is checked against a
  hash made for the purpose, so it takes as long, and both get the same words.
- **Tokens looked up are trusted for a minute,** in the service's memory, so a request costs no
  read of shoal. reef-service is shoal's only writer, so a revoke drops its token at once.
- **What sign-in leaves to later.** A cookie ignores ports, so a page on another loopback port is
  same-site and its posts carry the cookie: [C51](../milestones/m10.md)'s origin check refuses them
  ([Served beyond localhost](#served-beyond-localhost)). Changing a password, removing a user,
  listing and revoking tokens and slowing repeated failures came with [C77](../milestones/m10.md)
  ([Managing users and tokens](#managing-users-and-tokens)), and every write's author came with
  [C50](../milestones/m10.md) ([Who did what](#who-did-what)).

### What C48 found

- **Thirteen tables overflow a shard's stack in a debug build.** glommio starts each of shoal's
  shards on a thread with std's default 2 MiB stack, and adding `UserRow` and `TokenRow` pushed an
  unoptimised shard past it, so every embedded test aborted. The servers set `RUST_MIN_STACK` to
  8 MiB first thing in `main`, before any thread starts, and `central/.cargo/config.toml` does
  the same for `cargo test` and `cargo run`.
- **No fresh data directory.** A data directory the binary before C48 wrote read back under
  C48's, which added the two tables beside it.
- **Server functions run while a page renders see the guard's caller,** since Dioxus's request
  context carries the request's extensions, so the bar says whom the server takes the browser for
  from the first paint.
- **The sign-in page's policy blocks a script's fetch,** as `default-src 'none'` should, so
  nothing injected into the page could call the API with its cookie.

## Served beyond localhost

reef bound loopback alone, spoke plain HTTP, and checked no request's origin, so another host
couldn't reach it, and any page a browser opened could post to it on localhost. Anyone who
reached it could also have it read or clone what was on its host ([C51](../milestones/m10.md)).

### Design choices

- **Plain HTTP on loopback, TLS beside it.** `[api] address` stays plain HTTP and loopback only,
  for the service's own host: its CLI, hooks and MCP server, and its first admin. `[api.tls]`
  adds a second listener on any address that speaks TLS with the PEM chain and key it names,
  through rustls over ring. reef's own unit, and every test that binds loopback, run as before.
- **TLS only with sign-in required.** Other hosts reaching a service that answers anyone would
  let anyone on the network write, so `tls::bind` refused `[api.tls]` unless `[auth] required`
  was set. Since [C128](../milestones/m15.md) every caller signs in, so the check is gone.
- **One router on both listeners, each request knowing its peer.** `api::serve_router` serves
  it on both, under one stop, for reef-serve and reef-app alike. Every request carries a `Peer`:
  the address it came from, so the first user is still added from a loopback peer alone, and
  whether it came over TLS, so the sign-in cookie is `Secure` there.
- **Handshakes run beside each other.** `TlsListener` hands axum a connection once its
  handshake is done, and runs each handshake as a task of its own, at most 128 at once, under
  10 s, so a client that opens a connection and says nothing never holds up the next.
- **Writes judged by their origin, with no token.** As Go's `CrossOriginProtection` judges
  them, every write a browser sends, with sign-in on or off: a `Sec-Fetch-Site` of `same-origin`
  or `none` goes on, and any other is refused 403; without one, an `Origin` must name the
  scheme the connection speaks and the host and port the request was sent to. A request with
  neither is no browser's, as the CLI's, and goes on, and so does every read, which no page of
  another origin can read the answer to without CORS. One check in the guard covers the JSON
  API, the app's server functions, whose decoder reads a body of any type, and the sign-in form.
- **The CLI calls a root.** `[api] url` names the service on another host, and wins over
  `address`, and `[api] ca` a PEM root its certificate is trusted by beside the system's. A
  login is kept by the root, one spelling of it. The service accepts both keys and leaves them
  be, so one file serves both.
- **What is on the service's host is an admin's.** Registering a project by a directory, or by a remote that names a path on the host, `file://` or bare, takes an
  admin, judged before the path is looked at. `[remotes] hosts`, if set, names the only hosts a
  remote may be cloned from, for every caller, so nobody points the service's git at its
  internal network.
- **What it leaves to later.** A renewed certificate is read at the next restart. There is no
  HSTS, since the loopback port is plain HTTP on a name a browser may share, and no reading of a
  reverse proxy's forwarded headers. With sign-in off, a page whose name a DNS rebinding points
  at loopback is the plain port's own origin, which [C80](../milestones/m10.md) closes.

### What C51 found

- **Tried live on a scratch `reef-serve`,** TLS on every interface beside a loopback port, over a
  data directory of its own:
  - the first user, asked for over TLS from the host's LAN address, was refused as not from its
    host, and added over loopback;
  - a `reef` on `[api] url` by the host's name signed in, registered a project, put and read a
    node, and kept its login by the `https://` root;
  - a put naming another origin, another port or plain `http` was refused 403, and one naming the
    service's own origin, or none, was applied;
  - a user who isn't an admin was refused a directory, `/etc` and a `file://` remote, and a
    remote off `[remotes] hosts` was refused for an admin too.
- **A self-signed certificate must be a leaf.** `openssl req -x509` marks its certificate a CA,
  which rustls refuses as a server's own (`CaUsedAsEndEntity`); one made with
  `basicConstraints=critical,CA:FALSE` is served.
- **The app's own writes pass the check unchanged.** Every browser check of the app's drags,
  saves, comments and sessions passed with it on, since Chromium says `Sec-Fetch-Site:
  same-origin` for each, and a form a page on another loopback port posts, the cookie and all,
  is answered 403.
- **A refused certificate is a connect error too,** so the CLI says the service isn't running
  only when the connection was refused, and gives every cause otherwise.
- **No fresh data directory.** C51 adds no table and changes no row, so the schema is as it was,
  and the scratch server's plan read back across its restarts.

## Managing users and tokens

C48 gave reef users and tokens, but a password couldn't be changed, a user couldn't be removed, a
token could be revoked only by its own logout, a sole admin who lost their password couldn't be got
back, an open change stream outlived its token, and nothing slowed a guesser ([C77](../milestones/m10.md)).

### Design choices

- **A token is named by an id cut from its hash,** the first 16 hex digits of its SHA-256, so a
  listing shows no token and nothing a token could be rebuilt from. Everyone lists their own
  tokens, the one they sent marked, and revokes any of them; an admin lists and revokes anyone's.
  An id the caller may not see is answered as no token at all, 404.
- **Your own password needs your current one, and leaves your tokens,** so hooks and other
  machines keep working, and `reef token revoke --others` is there if it leaked. An admin setting
  another user's needs no current one, and revokes every token of theirs, since whoever held the
  old password shouldn't stay signed in.
- **An admin removes a user, never the last admin.** The user's row goes under the users' lock,
  over its version, then every token of theirs. A token issued before its user was added signs
  nobody in, so a new user given an old name inherits nothing, even from a removal whose token
  deletes stopped partway ([Users and tokens](store.md#users-and-tokens)).
- **A revoke reaches whatever trusted the token.** Each revoke, removal and admin reset drops the
  user's tokens from the minute-long lookup cache, before and after the rows go, and bumps a
  counter every open change stream watches, so a stream opened with a token that signs nobody in
  ends at once, and its browser's reconnect is refused. Each stream also looks every minute, for a
  browser token's expiry.
- **Failures slowed by name and by address, before any hash.** A name may fail 5 times and an
  address 20, an IPv6 one by its /64, which one host can fill; then each try waits, from a
  second, doubling to 5 minutes, answered 429 with `Retry-After`, its password unchecked even when
  right. Each try counts as a failure as it is let through, and a success takes it back, so a
  burst sent at once is judged as if one came after another. A success clears the name, failures
  lapse an hour after the last, and at most 4096 keys of each kind are kept, the lapsed and then
  the oldest going first. The token route, the sign-in form and your own password change share it.
  Slowing rather than locking out means a guesser can't keep a user out for long.
- **A lost admin is recovered from the store, never over the API.** `reef-serve recover NAME`
  opens the store as the service does, asks for a new password twice with echo off, sets it, makes
  the user an admin and revokes their tokens, or adds them as an admin if no user has the name.
  Whoever can open the store holds the data already; a loopback caller may not, since any user of
  the host reaches loopback. An in-process pool locks the data directory, so the service is
  stopped first, and the command says so when it isn't. With shoal on a node of its own it runs
  beside the service, which then trusts a revoked token for up to a minute.
- **One prompt for both binaries.** Asking for a password on the terminal with echo off moved from
  the CLI into `reef_api::prompt`, behind a `prompt` feature the browser's build never turns on.
- **The app's account page** ([The shell](app.md#the-shell)) holds your password, your tokens
  and, for an admin, every user, through server functions that call the service's own methods, as
  the JSON API's routes do.

### What C77 found

- **Tried live on a scratch `reef-serve`,** sign-in required, over a data directory the binary
  before C77 wrote, which read back unchanged, since C77 adds no table and changes no row:
  - a wrong current password was refused and the right one changed ada's, her token still
    signing in; a second login and `reef token revoke --others` left one token;
  - bob's change stream, opened with his token, ended 16 ms after an admin revoked it, and his put
    was refused;
  - five wrong logins for bob, then the right password, answered 429 with `Retry-After: 1`;
  - an admin removed bob, and the last admin stayed;
  - `reef-serve recover ada`, run while the service held the data, said to stop it first; run
    after, it set ada's password, made her an admin and revoked her token, and a name nobody had
    was added as an admin.
- **shoal's lock error reaches the binary by its name.** The pool passes shoal's start error on in
  its `Debug` form, so `recover` knows a held data directory by `StorageDirectoryLocked`, as well
  as by shoal's words for it.
- **A page's buttons do nothing before its script runs,** so the browser check clicks until a
  field opens before it types. No password field sits in a `form`, so an early submit sends
  nothing.

## Who did what

With several users, edits, comments and work records said nothing of whose they were
([C50](../milestones/m10.md)). Each now carries its author, and the app shows it.

### Design choices

- **The author comes from the token, never the body.** The guard's `Caller` names the user its
  token or cookie signs in, and `Caller::author` hands that to every write the JSON API and the
  app's server functions make. Since [C128](../milestones/m15.md) every caller signs in, so every write names
  its user; one written before keeps none.
- **Claude says so, for its user.** Claude writes with the user's own token, so reef's MCP
  server sends `reef-writer: claude` on every request, and its writes read "Claude, for ada". The
  header can only add that to the token's user, never name another. Hooks and the terminal's own
  commands are the user's.
- **An author keeps when its user was added,** beside the name, so a name reused after its user
  was removed can be told from the one it named before, though nothing shows it yet.
- **Records with JSON keep it there; the rest keep a history.** Comments, thread and review
  marks, resolutions, work starts, captures, revisions and decisions name their author in their
  records, so no row changed. A node's, a page's and a queue's rows have no record, so each of
  their edits is a row of a new table ([History](store.md#history)), and their histories are
  read at `…/nodes/{id}/history`, `…/page-history/{*path}` and `…/queue/history`.
- **A history is best-effort.** An entry is kept once its write lands, and one that fails to keep
  leaves the write standing with a gap, rather than refusing a write that happened.
- **Shown where each thing is.** A comment's head names its writer, a thread's foot who marked
  it, the Changes tab who captured a revision, a decision who asked it, a queue entry who placed
  it, and a node's History tab every edit of it. The CLI prints the same with `reef node log`,
  `reef page log`, `reef queue log`, `reef comment ls` and `reef queue ls`.
- **Every act names its author** ([C89](../milestones/m10.md)), as an edit does. A project's registration and
  a plan's listing are entries of their own subjects, joined into the listings a person reads
  (`project ls`, `plan ls`, the projects' page), never the service's own reads, which want no
  extra read. A loop keeps who started it and who changed it last, and each act that changed it
  keeps an entry in its project's loops' history (`reef loop log`): a start, a resume, a pause, a
  stop, a hand-off, a take, a letting go, a join. A node's end acted on, a hand-off to the session
  the loop had, and a join from the pane that joined already keep none. A session, kept only in
  memory, says who attached it, an order from the app who gave it, and its attach, its letting
  go and the app's answers and replies join the loops' history, which outlives the process.
- **Acts on users are logged for admins.** Adding and removing users, setting a password, revoking
  a token, and a recovery on the server, which names nobody, keep entries under the empty
  project, which no project's name can be: `reef user log`, `GET /api/v1/user-history` and the
  account page. It isn't under `/users`, where a user named `history` would lose a route. Signing
  in and out keeps nothing. A user says who added them, which a password set later keeps.
- **Who did it travels with the asker.** User admin and project registration were judged by an
  `Asker`, which now carries its writer, so `Asker::author` names who asked without a new
  argument; every other act takes the author from the caller, as an edit does.

### What C50 and C89 found

- **No fresh data directory.** `EditRow` joined the schema last, and every other table's
  fingerprint stayed as it was.
- **A store opened again starts its clock over,** so an edit within the millisecond of the last
  one before a restart could take its key. Each store's keys end with a number it draws when it
  opens, so it can't.
- **Still no fresh data directory** (C89). Every author it adds sits in a row's JSON, serde
  defaulted, or in the edits' table under a subject of its own, so old rows read back naming
  nobody and the schema's pin is as it was.

## A user's preferences

reef worked every user's nodes the same way, each planned in plan mode ([C134](../milestones/m8.md)), and a
user who wanted auto mode for everything had no way to say so ([C136](../milestones/m8.md)). Each user now
keeps preferences, set for everything they work or again for a project or a plan, and read as
each node starts.

### Design choices

- **Keys reef knows, each with a default.** A preference is a key and a value, and reef knows
  each key, the values it takes and its default (`reef_api::preference::KEYS`), so a user who
  sets nothing gets reef as it worked before. An unknown key, or a value its key doesn't take, is
  refused with what it takes, so a typo never silently does nothing. The first key is `mode`:
  `plan`, the default, or `auto`.
- **Kept in the user's own row.** A user's preferences sit in their row's JSON
  ([Users and tokens](store.md#users-and-tokens)), so they need no table of their own, no schema
  pin moves, and a removed user's go with them. A row kept before reads as having none. Each is
  set or cleared under the users' lock, over the version read, and keeps who set it and when.
- **Your own, overridden for a project or a plan.** The most specific wins: the node's plan's
  override, else its project's, else the user's own, else the default, and clearing one falls
  back to the next one out. An override needs its project registered, or its plan listed.
  Removing a project ([C79](../milestones/m10.md)) drops every user's overrides for it and its plans, under
  the same lock, and keeps their own.
- **Nobody else's.** `GET` and `PUT /api/v1/preferences` read and set the caller's own, named by
  their token alone, so one user's preferences never change how reef works for another.
  `reef preference ls`, `set` and `clear` speak them, a bare `--project` or `--plan` picking
  the checkout's as other commands do, and so does the app's preferences page ([C184](../overview.md)).
- **Each change names its author** ([C89](../milestones/m10.md)): it keeps who set it and when, and an entry
  in the users' log. Setting the value a preference holds, or clearing one never set, writes and
  logs nothing.
- **Read at a node's start, by its hold.** The loops' store reads the holder's preferences fresh
  from their row at each hold, and records on the loop which nodes it holds are worked in auto
  mode, the members' included, each by its own plan's preference (`Loop::auto`). Every hold sets
  them afresh, so a change takes effect at the next node, never part way through one, and a
  node begun in plan mode finishes in it.
- **Whose preferences: the user who takes the node.** A hold's author is whoever sends it:
  next_task, `reef take` and the waiter all run as the session's own `reef`. So a loop one user
  started, worked in another's session, works its nodes the way that session's user prefers, and
  a group's members take the mode of the session that took the group, beneath what an admin set
  for everyone working the node's project or plan ([C151](../milestones/m8.md)).
- **An admin sets one for everyone working a project or a plan** ([C151](../milestones/m8.md)). reef has
  admins and no maintainer role, so an admin sets and clears them, judged with the same check as
  a project's removal, before anything is said of the project or plan, and never for everything.
  They sit beneath each user's own overrides and above their own for everything: the user's plan
  override, else their project's, else everyone's for the plan, else everyone's for the project,
  else the user's own, else the default. So a project that wants every node planned says so once,
  and a user can still say otherwise for that project or plan.
- **Kept in a table of their own, logged where admins read.** `ProjectRow` and `PlanRow` have no
  JSON field, so `EveryonePreferencesRow` keeps them, a row in the project's partition for its
  every plan and one for each plan, written under the registrations' lock over the version read,
  and dropped with the project or plan. Each change is an entry in the users' log, as a removal
  is. Every caller reads them all beside their own (`Preferences::everyone`), with who set each,
  so the CLI, the hooks and the preferences page resolve a plan's mode as a hold does, and the hold
  reads them fresh from the project's rows.
- **The hooks switch to the node's mode.** C134's PreToolUse asks for next_task while it would
  hand out a node the session isn't in the mode for, and PermissionRequest allows it with a
  `setMode` naming the node's mode, `plan` or `auto`. A node held already is worked in the mode
  its hold recorded, and one not held yet in the mode its holder's preferences pick, which the
  hold then records the same way. A node worked in auto mode holds no write back. A service that
  can't say leaves the node planned.
- **What Claude is told follows.** next_task's reply, a round's and a member's say to work the
  node in auto mode with no plan to approve, and the first step that finishes it is the node's
  own work rather than an approved plan's. SessionStart's context and `reef join`'s line name no
  mode, and the skill's loop says to plan unless next_task says auto mode.
- **A runner starts each session in its node's mode.** With no `--permission-mode`, `reef loop
  run` starts a session for a node worked in auto mode with `--permission-mode auto`, and any
  other as Claude Code starts one, which the hooks put in plan mode at next_task: a session
  started in plan mode would be asked about next_task itself. A run that names a mode starts
  every session in it, and the hooks still put each in its node's mode.

### What C136 found

- **A hook puts a session in auto mode as it does in plan mode.** PermissionRequest's allow
  with `setMode: auto` moved a session Claude Code 2.1.332 started in manual mode to auto mode,
  its status line reading `auto mode on` 3 s after `! reef start`, with nothing typed.
- **Tried live** against the in-memory twin in plain tmux, with Sonnet 5.5 at low effort, two
  trivial nodes and auto mode preferred for everything. N1's next_task was asked for, to work it
  in auto mode, allowed into auto mode, and handed out to be worked with no plan, and N1 was done
  and committed with no plan mode and nothing to approve. The preference was cleared while N1
  was under way, and N1 finished in auto mode. N2's next_task was asked for, to plan it: the
  session went to plan mode with its full reminder, and N2's plan came up for approval.
- **The runner's read had to move between threads.** The hooks' read of what next_task would
  take held the checkout's gix repo, which isn't `Sync`, across a call to the service, and the
  runner's session start, spawned on the runtime, now makes it too. It reads the members'
  branches from the service first, then the checkout, with nothing awaited between.
- **No fresh data directory.** No table was added and no row changed shape: a user's
  preferences and a loop's auto nodes are serde-defaulted JSON in rows kept already, so the
  schema's pin is as it was.

### What C151 found

- **A new table moves only its own pin.** Adding `EveryonePreferencesRow` after every other
  table moved the schema's `SCHEMA_ID` and added one fingerprint, every other table's as it was,
  so a data directory written before reads back with the new table beside it.
- **The twin orders a log's entries kept within a millisecond of a reopen arbitrarily,** since
  an edit's key ends with the number each store draws as it opens. A case that reopens between
  two acts compares the admins' log's entries as a set.
- **A parse error never reaches `reef::run`.** `--everyone` with no `--project` or `--plan` is
  refused by clap's `requires`, so the CLI case checks `Cli::from_args` itself, as its
  `failing` helper parses before it runs.

## The CLI

The terminal is where Claude and the user already work, and Claude's loop must not wait for the
app.

### Design choices

- **`reef` is stable and small:** an HTTP client of the JSON API, with no shoal and no Dioxus in
  its tree.
- **It takes the same YAML as frontmatter.** `reef node put` reads a `NodeSpec`, and
  `reef node get` prints one, so the skill's rules and the reference carry over unchanged.
- **A got node's version rides in a comment.** `get` prints `# version: N` before the YAML,
  which YAML skips, and `put` reads it back as the version its writer read. So a put made after
  another writer's is refused as stale, and YAML with no version line is a new node, refused if
  its id is taken rather than written over it. A flag would be dropped between the get and the
  put; the comment travels with the text Claude edits.
- **A group goes in with its members, and `rm` removes only what it names.** A spec's inline
  `nodes:` are lifted out and put as one batch with it, each a new node in its group. `rm`
  takes several ids as one checked batch, and never removes a node it wasn't given: a group's
  members are named with it, and a node another needs goes once nothing needs it.
- **A status or a criterion is a put of its node.** `reef status` and `reef accept` read the
  node, change the one key and put it back at the version read, so they are refused as any put
  is, stale or breaking. A group's status is never set, since its members decide it, and nor is
  a performance criterion's with a target, which its metric decides. Criteria are numbered
  from 1, as check's messages number them.
- **`check` and `next` print what `mdbook-reef` prints.** The service builds the plan as check
  does, and `next`'s report is `reef_model::Next`, which both tools print, so the skill reads
  the same words in either mode.
- **The working directory picks the project:** the registered project whose repo holds it. A
  linked worktree picks its main repo's project (`git rev-parse --git-common-dir`).
  `--project` overrides. A node's plan is the project's only plan; with several, `--plan`
  names one, and without it the command lists them and stops. `next` is the exception: it
  spans the project's plans unless `--plan` narrows it.
- **The queue is the project's** ([C24](../milestones/m5.md)). `reef queue add|move|rm` takes a
  bare id in the picked plan or a full `project/plan/id`, and a node to go beside as a bare id
  in that entry's plan or a full name. Adding a queued node moves it, to the bottom unless
  `--top`, `--bottom`, `--before` or `--after` says where; a move needs one. `ls` lists each
  entry ready, waiting with the needs it waits on, in progress, blocked, done or missing.
  `next` follows the queue across the project's plans, naming nodes in full when it reads
  several, and `--plan` narrows it, leaving other plans' entries out.
- **It reads the service's own config, for `[api]`'s `address`, `url` and `ca` alone.**
  `reef_api::config` finds the file for both (`--conf`, else `$REEF_CONFIG`, else the XDG path),
  so they meet at the address one file names; on another host, `url` names the service's root
  over TLS ([Served beyond localhost](#served-beyond-localhost)). The CLI ignores every other key;
  the service checks them.
- **It says so and stops when the service isn't running.** The message names the root, the key
  that set it, and `reef-serve`, for a connection refused alone; a certificate refused, or any
  other failure, is said with every cause. Only one process can open shoal's data directory, and a
  CLI that started a nightly server from another workspace would own a process nobody stops.
- **A library under a thin binary.** `reef::run` takes the command line, the working directory
  and where to print, so the service's tests drive the real commands against a served twin.
- **`reef take --here` reads the checkout it runs in** ([C30](../milestones/m7.md)). The checkout must be the
  picked project's repo or a linked worktree of it, and the node a piece of work in its plan.
  It sends the service what it read, since the service reads no checkout, and pins the start
  first, putting the pin back if the service refuses the record. A node is started once: a
  second start says where the first was, and `--restart` replaces it. A node to do goes in
  progress, as `reef status` would put it.
- **`reef work` shows a record**, of a node named or of the one the worktree is on: the one
  started there last, in any of the project's plans, as a capture finds it.
- **`reef node capture` reads the node's changes where it is worked** ([C32](../milestones/m7.md)). Without
  an id it captures the node the worktree is on, and a node named must be worked there. It
  takes the diff from the node's start, carried over what its base branch brought in, to the
  worktree as a seal takes it, through gix for every step but the snapshot, and sends every
  file with its hunks for the service to keep as a revision. Only the local checkout is read.
- **Import and export are the CLI's** ([C26, C27](../milestones/m6.md)). `reef import` reads
  and checks the book where it is, moves each link to lead from the repo's root, and sends the
  service one whole-plan write, so the service never reads or writes a book. A plan that has
  nodes is replaced only with `--replace`, since the write drops every node the book doesn't
  have. `reef export` lists the plan and writes a new book whose files sort in its written
  order, so importing it gives the plan back.
