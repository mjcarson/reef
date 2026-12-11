# The app

## Context

mdbook turns a directory of markdown into static pages. Centralized reef has no such directory,
and needs screens with live state: picking a project and a plan, a queue the user drags into
order, a node's diff, comment threads, and a node editor. That is an app, not a book. It is a
Dioxus 0.7 fullstack app, `reef-app`, on axum: the same server and runtime as the shoal client,
which is tokio.

## The viewer inside the app

`reef-view` already lays out, draws and searches the plan, and its sidebar already renders the
why and what, acceptance criteria and performance charts. It is Rust compiled to wasm with
wasm-bindgen, so it can live in a Dioxus app, with four changes:

1. **Auto-start behind a default feature.** Today it mounts every `div.reef` on page load, from
   `script.reef-data` (`crates/reef-view/src/lib.rs`). Linked into the app's wasm without the
   gate, it would start a second viewer.
2. **A `mount(element, payload, view)` entry point** that returns a handle.
3. **A handle that swaps payloads**, keeping open groups, the selection and the scroll, so the
   app can refresh live.
4. **A selection callback, and storage keyed per plan.** The app opens the selected node in its
   own panel, and each plan remembers its own open groups.

X6 made the first two, and a swap that starts the view again from its spec. [C12](../milestones/m4.md)
made the rest: `Handle::swap` draws a newer revision where the old one was, `Handle::swap_plan`
draws another plan from its own view, `Handle::on_select` reports the selection, and `mount`
takes the plan's name, which its saved groups are kept under.

### Design choices

- **Linked into the app's wasm.** reef-app depends on reef-view with `default-features = false`
  and calls `reef_view::mount` from Rust. Linked in, the viewer adds 174 KiB gzipped to the
  app's wasm. `reef.js` beside it would add 306 KiB and a second runtime.
- **Mount the viewer first; a native port is optional.** [C55](../milestones/m4.md) rebuilds
  the canvas and sidebar as Dioxus components over `reef-model` and `reef-layout`, but only once
  the app works with the mounted viewer. It has since done so
  ([The canvas in Dioxus](#the-canvas-in-dioxus)), and the app no longer links reef-view.
- **Two sidebars until then.** The viewer's sidebar keeps the why, the what, acceptance and
  performance. The Dioxus node panel beside it holds the editor. C55 made them one sidebar,
  whose tabs M7's Changes and Comments join ([C33](../milestones/m7.md),
  [C35](../milestones/m7.md)).
- **mdbook-reef keeps the viewer as it is.** The static mode builds with the auto-start feature,
  and its committed `reef.js` is unchanged in behaviour.

### What X6 found

Tried in `spikes/x6-view`, a scratch Dioxus 0.7.10 fullstack app. Its server reads a book into
the viewer's payload and serves the book's rendered pages, and its client mounts reef-view and
swaps payloads. `check.py` drives it in headless Chromium.

- **One wasm-bindgen, and no pin moves.** Dioxus 0.7.10 resolves wasm-bindgen 0.2.130, the
  version reef-view pins. dx takes its CLI's version from the lockfile and downloads its own
  0.2.130. `cargo xtask wasm` runs the 0.2.130 on the PATH. A Dioxus that needs a newer one
  won't resolve against the `=0.2.130` pin, so the pin, xtask's CLI and `reef.js` move together.
- **The page-load start has to be off.** Linked in, reef-view's `#[wasm_bindgen(start)]` becomes
  the module's start. dx's loader then never calls the app's `main`. It now sits behind the
  default `autostart` feature.
- **`mount(el: HtmlElement, payload: Payload, view: ViewSpec) -> Handle`**, a plain Rust call.
  - The element is an empty `div.reef.reef-page` from Dioxus, reached through its `onmounted`
    data's `try_as_web_event()`.
  - A `use_effect` on the payload's resource mounts the viewer the first time and calls
    `Handle::swap(payload)` after that.
  - Dioxus leaves the div's children alone, since its rsx gives it none, and the classes the
    viewer adds survive re-renders.
- **A payload swaps live, but the view starts again.** A newer revision redraws with no reload,
  and so does a different plan.
  - The swap resets the view from its spec, so open groups and the selection are lost.
  - The spec's `root` is kept: in a plan without that group, the whole plan is drawn.
- **Saved view state works, keyed by the path.** Opened groups survive a reload, under
  `reef:{pathname}:{index}`.
  - Every plan drawn at one path shares that key.
  - A second `mount_all` call starts its index at 0 again.
- ***Read here* needs absolute links.** `docs.rs` resolves a link against the window's URL, so a
  payload's `ROOT` becomes the path the service serves rendered pages from (`/book/example/`),
  never a prefix relative to the page. The sidebar's why, what, acceptance and perf charts work
  unchanged.
- **reef.css needs `--fg`, `--bg` and `--links`,** which mdbook's themes define and it reads
  with no fallback. Without `--bg` the sidebar is transparent. mdbook hashes its copy's name,
  and `asset!` refuses a file outside the crate, so the spike's server serves mdbook-reef's
  `assets/reef.css` itself.
- **An unmounted viewer keeps listening.** Its element gone, it still drew it again on a filter
  change. Its closures are forgotten, and its two observers and two `document` listeners stay, so
  each remount leaks a viewer ([C58](../milestones/m4.md)).
- **`reef.js` depends on the caller's `RUSTFLAGS`.** The committed bundle was built with
  `-Ctarget-cpu=native` exported, which leaves wasm32 without reference types. Built without it,
  as dx builds the app's copy, the glue uses an externref table instead
  ([C59](../milestones/m4.md)).
- **Head styles in a component with no props.** `document::Style` warns when its props change,
  and a plain `style` element in rsx gets a hydration marker in its text that breaks its first
  rule.

## The canvas in Dioxus

### Context

The mounted viewer wrote its own toolbar, SVG and sidebar as HTML strings, so the app couldn't
style or extend them as components, and the editor sat in a second panel beside the viewer's
sidebar. [C55](../milestones/m4.md) draws all of it with Dioxus.

### Design choices

- **reef-draw holds what both viewers draw.** reef-view's pure half, its box sizes, layout
  input, markup, criteria and charts, and the view's camera and search, moved into `reef-draw`
  ([C65](../milestones/m4.md)). reef-view writes its markup; the canvas draws the same elements
  in rsx, checked against it by `tests/diagram.rs`. Boxes are the same size and in the same
  place in both, given the same font.
- **State by id, and a canvas per plan.** Open groups, the selection and the filter are held by
  id, so a newer revision draws where the old one was. The plan's page keys the canvas by
  plan, so another plan starts afresh. Together they do what `Handle::swap` and
  `Handle::swap_plan` did.
- **One sidebar, with tabs.** The node's header, then **Details**, which is what reef-view's
  sidebar shows, **Changes**, which is the node's captured revisions ([C33](../milestones/m7.md)),
  **Comments**, which is its threads ([C35](../milestones/m7.md)), **Decisions** ([C76](../milestones/m9.md)),
  **History**, which is who made each edit of it ([C50](../milestones/m10.md)), **Timeline**, which is
  everything that happened to it ([C90](../milestones/m10.md)), and **Edit**, which is C20's editor. The
  tabs wrap onto a second line where the sidebar is too narrow for them.
- **The boxes say what was hit.** Each box, group head and toggle writes what a press or a move
  landed on to a signal, as the event bubbles, and the SVG's own handler takes it. Nothing reads
  the DOM to find the target, and nothing stops the event.
- **Markup where it is markup.** A node's rendered markdown, and the charts' SVG from reef-draw,
  go in as inner HTML. A chart's view (hidden series, a zoomed range) is a signal; what the
  pointer shows over it, its crosshair and the metric it lights, is written into its SVG, so a
  hover never draws the chart again.
- **mdbook keeps reef-view.** The static mode still builds reef.js from reef-view, drawing from
  reef-draw too.

### What C55 found

- **A key on a nested component is dropped.** Dioxus 0.7.10 reads a key only on the first node
  of an rsx block, so the canvas is the root of a block of its own inside the stage.
- **dioxus-html's `title` is the document's.** Made in the HTML namespace, it gives no tooltip
  in an SVG. A local `dioxus_elements` module adds `svgtitle`, made in SVG's namespace.
- **The SVG holds the pointer from a press,** so the browser sends the click and double-click
  that follow it to the SVG, not to the box. The canvas opens the box the press landed on.
  reef-view looked for the box under the double-click and found none, so its double-click never
  opened a collapsed group. It now opens the box its last press landed on too
  ([C66](../overview.md)).
- **What the server rendered is what hydration keeps.** The sidebar's width, read from local
  storage as its signal started, never reached the stage's style, and the arrows' marker, named
  from a timer, differed from the server's, so no arrow had a head. Storage is now read in an
  effect once the page is live, and the marker's name is fixed.
- **Chrome sends `pointerover` when the page changes under a still pointer.** Lighting a box's
  lineage on it lit the group a click had just collapsed. The canvas lights on `pointermove`,
  as reef-view does, and a new layout lets the hover go.

## The shell

### Design choices

- **A project and plan picker** as the app's front page, then each plan full-window.
- **Server functions call `reef-service`**, and the same axum router mounts the JSON API's
  routes ([C53](../milestones/m3.md)), so one port serves both.
- **Live refresh from the change stream.** When Claude puts a node, the app reads the plan
  again and draws the new revision where the old one was.
- **The app listens where the CLI looks.** Its server is reef-service's `api::serve_router` on
  `[api] address`, plain HTTP on loopback, and over TLS beside it where `[api.tls]` says
  ([C51](../milestones/m10.md)), rather than `dioxus::serve`, which listens on `PORT` or 8080. It takes
  reef-serve's place: only one process can open shoal's data directory. Under `dx serve`, dx names
  the address and proxies its own port to it.
- **Plans at `/plans/{project}/{plan}`, server functions under `/app/`,** so neither meets the
  JSON API's `/api/v1`. The server serves reef.css at `/reef.css` from mdbook-reef's assets.
- **Signed in as reef-serve is** ([C48](../milestones/m10.md)). The whole router sits under the service's one
  layer ([Users and sign-in](architecture.md#users-and-sign-in)), so a browser that isn't signed in
  lands on the service's sign-in page and never loads the app. Once it is, the bar names whom the
  server takes it for, read through `/app/me` as the page renders, and shows nothing while
  sign-in is off.
- **A menu under the user's name** ([C184](../overview.md)). The name, the last control of every
  page's bar, is a button opening a menu under it, its right edge at the name's: **Account**,
  **Preferences** and **Sign out**, under a head saying whom the browser is signed in as, which
  the bar no longer spells out. It is the plan switch's kind of menu, fixed to the window so the
  bar's sideways scroll never clips it: its first item takes the focus, Escape closes it and
  hands the focus back to the name, and a backdrop under it takes a press outside, closing it on
  its click, so a link under the press isn't followed. Sign out stays a plain post to the
  sign-out path.
- **A lapsed sign-in offers the way back.** A browser whose token was revoked or expired finds its
  change stream closed and its calls answered 401: the bar says live updates stopped, and a call
  that failed says it needs signing in, each linking the sign-in page, which comes back to the
  same route.
- **An account page at `/account`** ([C77](../milestones/m10.md)), which the menu's Account opens: your
  password, changed with your current one; your tokens, by id, kind, label and dates, this
  browser's marked and each other revoked from there; and, for an admin, every user, whose
  password they set or whom they remove, asked to confirm first. Its server functions,
  `/app/account` and the posts under it, call the service as the JSON API's routes do
  ([Managing users and tokens](architecture.md#managing-users-and-tokens)). No password field sits
  in a `form`, so nothing typed is sent before the page's script runs.
- **A preferences page at `/preferences`** ([C184](../overview.md)), which the menu's Preferences
  opens, and which the account page held before: your preferences ([C136](../milestones/m8.md)), each key
  reef knows picked for everything you work, and each override listed with the project or plan
  it is for, cleared from there and added from the row beneath; and those set for everyone
  working a project or a plan, with who set each, which an admin sets and clears there
  ([C151](../milestones/m8.md), [A user's preferences](architecture.md#a-users-preferences)). It reads them
  through `/app/preferences`, so the account page no longer walks every project for the places
  an override names.
- **A plan page's bar is one row** ([C165](../overview.md)), however many plans its project has and
  however narrow the window. The plan switch's tabs fill the room the bar's other controls leave
  them, in the project's order, and those past it fold into a **+N** menu that lists each with
  the branch it follows; the shown plan's tab never folds, taking the row's last slot if it
  would. The switch measures its tabs as its room changes, so a server render, which can't
  measure, shows them all. Below 1500 px the bar tightens its gaps, and below 1000 px tightens
  them again, shows **← Plans** as its arrow alone and narrows the views' switch
  ([C199](../overview.md)). In a crowded bar the plan's name and the search give way first, then the
  shown plan's tab drops its branch, which its title still names; past that it scrolls sideways
  rather than wrap.
- **The bar names a plan's branch, and doesn't change it** ([C180](../overview.md)). A plan is made
  for one branch, so the switch's tabs and its **+N** menu name the branch each plan follows,
  read again live as `reef plan branch` moves one, and moving a plan is the CLI's alone.

## Docs in central mode

The viewer's *Read here* fetches a linked doc's rendered mdbook page and cuts out the section
under the anchor's heading, inside the page's `<main>`. Centralized reef has no rendered pages.
A node's doc is a markdown file in its project's repo, or a page stored with the plan
([C28](../milestones/m6.md)).

### Design choices

- **The service renders docs as pages.** It renders a linked file or plan page as HTML with a
  `<main>` and mdbook's heading ids, so the viewer's `docs.rs` works unchanged. The payload's
  links are absolute paths to them, since `docs.rs` resolves a link against the window's URL
  ([X6](#what-x6-found)).
- **Pages sit under their plan.** A plan's docs are served at
  `/api/v1/projects/{project}/plans/{plan}/docs/`, each at the page mdbook would write for it
  (`docs/design.html` for `docs/design.md`), so a plan's own pages can sit beside its repo's
  ([C28](../milestones/m6.md)).
- **A plan's pages lie over its repo.** A plan keeps markdown pages of its own, named by paths
  in the same space as the repo's files, and read first: a page hides the repo's file at its
  path. Check, briefs, the payload's links and the served pages all read through the one
  layered source, so a link names a page as it names a file ([C28](../milestones/m6.md)).
- **A book's pages keep their paths from its `src`.** Import makes each markdown file of a book
  that isn't a node's file a page at its path from `src`: `plan/src/design/app.md` is the page
  `design/app.md`, and a node's link to it is `design/app.md#…`. A page's links to other pages
  are left as written, since they keep their places, and its other links lead to the repo's
  files from where the page now is. Export writes each page back at its path under `src`.
- **A page edit is checked as a node write is.** Taking out a page a node links to, or the
  heading it names, or the section its why came from, adds a problem and is refused. An edit
  names the version its writer read, and the app reads an open section again after each change.
- **A link can name a node.** `node:C28`, or `node:M6#rows` at a heading of its body, written in
  a page or a node, opens that node in the sidebar: its anchor carries `data-goto`, which both
  viewers' sidebars follow, so a link to a node needs no page of its own. Import turns a link
  into a node's file into one naming the node that heads the file, so it outlives the book, a
  link naming a node the plan lacks is a problem, and export writes each back to the file its
  node lands in ([C68](../milestones/m6.md)).
- **The same section for Claude.** next_task returns the doc section as markdown, so Claude reads
  the same design the user sees.
- **Links that leave the repo are refused.** Check refuses a link that climbs out with `..`, and
  no doc is read or served through a symlink that leads out of the repo.
- **Only markdown is served.** An image or other file a doc links to doesn't load in its page.
- **Pages come from the plan, other docs from the working tree.** A plan's pages are its own,
  versioned with it. Any other doc shown is the checked-out branch's, which can differ from the
  commit a node was done on.

## The queue panel

The user orders a project's ready work, and the terminal sets that order first
([C24](../milestones/m5.md)). The app shows the queue beside the plan and reorders it by dragging
([C25](../milestones/m5.md)).

### Design choices

- **One queue a project, beside the canvas, outside the plan's key.** The panel is a column in
  the plan's page, so moving between a project's plans keeps it, and the canvas's sidebar
  reaches it through context the page provides.
- **Followed on the project's stream.** Whether an entry is ready moves with any of the
  project's plans, so the queue is read again on any change to the project, not only on its own
  `queue-changed`. The canvas still follows its own plan's stream.
- **A drag is one move**, which writes the one row of the entry moved: after the entry it was
  dropped below, or at the top. The place is worked out by name from the queue as the drag
  began, so a change read mid-drag can't put it elsewhere.
- **Pointer events, as the canvas's drags are**: capture on the entry's grip and a movement
  threshold, so touch works too, rather than HTML drag and drop, which touch never fires. The
  arrow keys move a focused entry a place, Home and End to either end, and Delete takes it off.
- **The sidebar queues the selected node** first or last, moving it if it is queued already, and
  takes it off. A sidebar drawn outside a plan's page has no queue, and no buttons.
- **Each entry says who placed it,** "queued by ada" or "moved by Claude, for ada", from the
  queue's history ([C50](../milestones/m10.md)), and nothing for an entry nobody known placed.
- **Its place on the canvas** ([C138](../overview.md)). Each queued node's box carries a badge at its
  top right, across from the done tick, and its tooltip says it in words. A group queued whole
  carries it on its box collapsed, or on its frame's head open, and a group queued as its
  members badges each. The canvas reads the spots from the queue the page already shares, as a
  memo by id, so the badges redraw on the panel's own reads, with no stream of their own. A
  press on a badge lands on what it sits on, a frame's selecting the group rather than
  collapsing it. Only the app draws it: a book has no queue, so reef-view draws none.
- **The badge says how near the work is** ([C158](../overview.md)). The canvas walks the queue in
  the order the loop takes it: the work in progress reads `queue | active` and is done first,
  then the first entry the loop could take is `queue | next`, and each after it its place
  (`queue | 3`), counted from the work in progress. An entry is taken once it is ready, or once
  the entries taken before it finish every need it waits on, a group need once its members not
  done are, so a node queued ahead of its need is counted after it. One waiting on a need the
  queue doesn't hold reads `queue | waiting`, and a blocked one `queue | blocked`, and neither
  is counted. A done entry the queue still holds shows no badge. The walk needs the plan's
  groups, which the listing doesn't carry, so each canvas works the spots out from the page's
  queue with the plan it draws, and a canvas of another plan draws none.
- **Comments on the canvas** ([C158](../overview.md)). Beside the queue's badge, to its left, a box
  counts its open, published threads by who they wait on: `comments | N` for those waiting on
  Claude, and `questions | N`, in an attention colour, for those whose last word is Claude's,
  waiting on the user. A collapsed group's box adds its members' threads to its own, so a
  question inside it still shows, and an open group's frame counts only its own. The counts are
  a memo over the threads the canvas already reads, so they follow the plan's comment stream.
- **Badges are scoped labels**, as GitLab draws them: the scope white on a half filled with its
  colour, the value on a light half inside the same filled border, with no `:` between. They sit
  side by side along a box's top edge, right to left from just past its right corner. The queue's
  colour says its state (in progress, next, waiting its turn, waiting on a need, blocked), and the two comment scopes have
  colours of their own, in both themes.
- **Compact when crowded** ([C158](../overview.md)). Boxes in a rank sit about 25 px apart, and three
  whole badges are wider than the widest box, so a row that would run past its box's left edge
  draws its comment badges compact: the count alone on its scope's colour, the label in its
  tooltip. The queue's badge stays whole. So no row reaches a neighbour's, and a wide box keeps
  the labels. A badge row can still cover an incoming arrow's head on the box's top edge.
- **A click on an entry shows its node** ([C144](../overview.md)). A click anywhere on an entry but
  its grip and its ×, or Enter on a focused one, selects its node on the canvas, opening any
  collapsed group hiding it and panning to it, as a docs link naming a node does. The panel is
  outside the canvas, so the page's queue carries the node picked, which the plan page's own
  canvas takes and shows. A fence drawn in the docs finds the same queue but leaves it be. With
  the docs in the main area the node is only selected, so the docs stay in the diagram's place.
  A press on the grip, a drag let go, and the × show nothing.
- **Done entries can be hidden** ([C139](../overview.md)). A Hide done switch in the panel's head
  leaves done entries out of the list as they go done, a group queued whole among them, and the
  head says how many it hides ("3 done hidden"). It is off at first, and the browser keeps it
  under `reef:queue-hide-done`, as it keeps the sidebar's width. It only hides: the queue keeps
  the entries, `reef queue ls` lists them all, and the × still takes one off. Each entry shown
  keeps its place in the whole queue, so the panel's numbers and `reef queue ls` agree, with a
  gap where a done entry is hidden. A drag drops after the shown entry it lands below, and the
  arrow keys step over hidden entries, so a move never lands between two entries out of sight.
- **An entry's state is a badge** ([C139](../overview.md)): a pill, as the sidebar's status is,
  filled with the state's colour from the `--reef-*` variables the canvas uses. Ready is the
  links' blue, waiting the boxes' border grey, in progress amber, blocked and missing red, and
  done green. Its text is dark or light on each fill, so it reads at 4.5:1 or more in the light
  and dark themes.

## The node menu

A right-click on a box or a group opens a menu of what can be done to that node without
selecting it first: queue it, set its status, open its sidebar at a tab, or copy its id
([C100](../overview.md)).

### Design choices

- **Opened by what the press landed on.** A right-click's press records its box, group frame or
  group head, as every press does, and the SVG keeps it as its last hit. `contextmenu` then opens
  the menu for that node and prevents the browser's own. A press on nothing leaves the browser's
  menu alone.
- **Drawn beside the diagram, not in it.** The menu is HTML inside the view, placed at the
  pointer and kept inside the view as the charts' tooltip is, so the boxes' markup stays what
  reef-view draws.
- **A backdrop closes it.** A backdrop over the window under the menu takes the next press,
  wheel or right-click and closes the menu, so a press outside it never selects or pans. Escape
  closes it too.
- **The queue as the sidebar queues it.** Queue first and Queue last put the node at either end
  of its plan's queue, moving it if it is queued already, and Off the queue shows for a queued
  node alone. A menu drawn outside a plan's page has no queue, and none of them.
- **A group queued as its members** ([C131](../milestones/m15.md)). Queue first or last on a group queues
  each of its pieces of work that isn't done, a group within it as its own, in plan order at
  the end picked, so each is an entry to drag or take off alone. They go in one
  `QueueEdit::AddAll`: the first at the end, each after the one before, under one lock, one
  history entry and one `queue-changed`, so the panel redraws once. A group with every member
  done greys both out, and Off the queue shows for a group only where the group itself was
  queued.
- **Queue last leaves a group's queued members in place** ([C217](../milestones/m15.md)). Queue first
  moves every member not done to the top, each queued already moved up there rather than
  queued twice. Queue last adds only the members not queued yet, as an entry or through a group
  queued whole, so work the user placed earlier keeps its place. A group whose members not done
  are all queued has nothing to add, so Queue last greys out and its title says so. Needs are
  offered as before, and a member left ahead of a need added after it waits, as any entry
  queued ahead of its needs does. Queue last on a single node still moves it, since it was
  named.
- **Its needs offered with it** ([C132](../milestones/m15.md)). Queue first or last on a node that waits
  on needs not done or queued ahead of it asks whether to queue them too, naming each in plan
  order. The needs are those of what it is queued as, its groups' included, then theirs in
  turn, down to the first done or queued ahead of it, a group need as its members not done, as
  C131 queues a group. In progress counts as not done, and a group's optional members are
  queued with the rest. Queued last, every entry queued already is ahead of it, a need in a
  group queued whole included; queued first, none is, so a need queued further down is offered
  and moved up. Yes sends one `AddAll` of the needs then the node, No the edit it would have
  sent alone, and Cancel, Escape or a press outside sends nothing. A node with nothing to ask
  about is queued at once. The question sits over the plan's page rather than in the menu, so
  it outlives the menu that asked it, and the sidebar asks alike. The needs are found when the
  button is pressed, so drawing the sidebar never walks the plan.
- **Status written as `reef status` writes it.** The app's server reads the node, sets its
  status and puts it back over the version it read, checked as any put is. A group's status is
  its members', so a group's menu offers none.
- **Open in the sidebar** selects the node at the tab picked, and **Copy id** writes the bare id
  to the clipboard.

## The Changes tab

A node's changes are kept as revisions of its files, hunks and lines ([C32](../milestones/m7.md)). The
Changes tab shows them beside what the plan says of the node ([C33](../milestones/m7.md)).

### Design choices

- **A revision's files, then a file's lines when it opens.** The tab reads the node's
  revisions, each listing its files without their hunks, and shows the latest unless another
  is picked. A file's hunks are fetched and drawn only once it is opened, so a node with many
  changes opens at once.
- **A table a file, as git shows it.** Each hunk is headed `@@ -a,b +c,d @@`, and each line
  is a row numbered on the sides it is on, with git's sign and its text as written. A missing
  final newline, a mode change, a binary file and one too large to keep its lines are said in
  words.
- **Drawn whole.** X2's commit's `Cargo.lock`, 3,609 lines, opens in 83 ms in a release build,
  so a file is drawn whole, each line a plain function's rows rather than a component's scope.
  Time grows with a file's lines, so a much larger file is where a line budget would go.
- **Followed apart from the plan.** The plan's stream bumps a counter of its own for a
  revision captured, which the tab reads its revisions again on, so a capture neither reads
  the plan's payload again nor forgets the docs read. A file left open stays open in the newer
  revision.
- **Kept across tabs, let go with the node.** The revision picked and the files open stay
  while another tab is shown, and are let go when another node is selected.

## The semantic Changes view

The Changes tab shows a revision as git does, a file at a time, so a reviewer opens every file and
works out which type or function each hunk touches. Its semantic view, the default, groups each
file's changes by what they change ([C101](../overview.md)), and a toggle at the tab's top right goes
back to the classic view.

### Design choices

- **Outlined when captured.** The service keeps hunks with three lines of context and never reads
  git again, so it can't tell which item a line is in. `reef node capture` still has both blobs:
  it parses each side, finds the items a change touched, and sends them as the file's outline,
  kept in the file's row and its summary as JSON, so no schema changed. A revision captured
  before has none and shows its plain diff.
- **tree-sitter, not syn.** Other languages will follow Rust, and tree-sitter has a grammar for
  each, so a language is a grammar crate and one table of the node kinds that are items and those
  that own them. It compiles C into the CLI, which the gix-over-git2 choice had avoided for
  libgit2's build; ring already builds C there.
- **A file that doesn't parse shows its plain diff.** tree-sitter recovers from errors, but its
  recovery can end an impl's body early, which would show its methods removed and added again.
  An error on either side, a binary or symlinked side, one over 1 MiB, or more than 500 changed
  items leaves the file without an outline.
- **File, then type, then loose items.** A file lists its structs, enums, unions, traits and
  inline mods, each with its definition and the methods of its impl blocks in that file, then its
  loose functions and items, then its other lines, such as its imports, in the order the diff
  reaches them.
- **Tagged new, changed or removed.** An item on one side only is new or removed, if it holds a
  changed line, and one on both with a changed line is changed. A type's group takes its
  definition's tag, else new or removed when every member is, else changed. Items are matched by
  owner, kind, name and the trait an impl implements, so `From<A>` and `From<B>` stay apart.
- **A line goes to its deepest item.** Attributes and comments directly above an item are its
  own, so a changed doc comment tags its item. A blank line added or removed goes to the changed
  line beside it, so adding a method doesn't tag its impl changed too. The capture counts each
  item's lines with the same function the app draws them by, so the two agree.
- **Groups open to their lines.** A file's groups show at once from the revision's listing, and
  its hunks are fetched once one of them is opened. A group's lines are the runs of its hunks'
  lines that are its own, each drawn as the classic view draws a line, so comments are written
  and shown on them as there. "Show in diff" opens the group that holds the line.
- **The mode is the viewer's.** Semantic or classic is kept in the browser, across nodes and
  reloads.

## Comment threads

The user reviews a node's work in the app as a merge request is reviewed: on the lines of its
diff, and on the node as a whole ([C35](../milestones/m7.md)), over the threads C34 keeps.

### Design choices

- **The plan's threads, read once for the canvas.** The canvas reads every thread of the plan,
  again after each comment, mark or follow the plan's stream announces and after each write
  the page makes, and gives them to the toolbar and the sidebar through context. The toolbar's list,
  the Comments tab and the diff's threads show the same, from one read a change.
- **A line's numbers start a thread on it.** One handler on the diff's table finds the line a
  click on its numbers landed on, by its side and number, and opens a box under it. A thread
  is drawn under its line in each revision it was followed to, where its line was in that
  revision ([C36](../milestones/m7.md)), so an older revision picked still shows it where it was then.
  Two attributes a row and a lookup a line moved X2's `Cargo.lock` from 83 ms to 92 ms to open.
- **The Comments tab, general threads first.** Its count says how many of the node's threads
  are open. The threads on the node come first, then a box for a new one, then those on its
  lines, open before resolved, each named where its line is now, with a way to it: the Changes
  tab at the latest revision its line was followed to, its file open and the line brought into
  view.
- **Outdated, said and drawn.** A thread whose line a later revision lost is named where its
  line was last, "outdated in r*N*", with an outdated tag before its state and a dashed edge.
  It is drawn in the revisions up to the one that lost its line, and in none after.
- **A plan-wide list in the toolbar.** "Comments N" counts the plan's open threads, and lists
  each by its node, where it is, and the first line of its text. An entry selects its node and
  brings its thread into view in the Comments tab.
- **Shown as the service rendered it.** A comment's body comes rendered, raw HTML escaped, so
  the app shows its HTML as it is. A mark sends the version it read, and a stale one says so
  and shows the thread as it now is.
- **A review, as a merge request has** ([C73](../milestones/m8.md)). Every comment box has a second button,
  *Start a review*, or *Add to review* once the node has one open, beside *Comment now*. A
  comment written in a review is drawn with a *pending* tag and a dotted edge, with no Resolve,
  and a reply to a pending thread is only added to its review. The canvas reads the plan's open
  reviews with its threads, pending ones included.
- **The review bar heads the Comments tab** while the node has a review open: how many comments
  are pending in it, *Submit review*, which publishes them all at once, and *Discard*. Each is
  sent over the version read. The open counts, in the tab and the toolbar, leave pending threads
  out until they are published.
- **Who wrote it, in each comment's head** ([C50](../milestones/m10.md)): "ada", "Claude, for ada" or
  "Claude", and nothing for a comment kept before reef knew its users. A thread's foot says who
  marked it last, "resolved by bob", by hand or by the capture whose trailer resolved it.

## The Decisions tab

Every plan a node's sessions asked approval for and every question they asked is kept with the
node, with what came of it ([C75](../milestones/m9.md)). The node's sidebar shows them beside its changes
and comments ([C76](../milestones/m9.md)).

### Design choices

- **A tab of the node's sidebar,** after Comments, since a decision belongs to the node it
  shaped, however its session ran: in a terminal or under a runner.
- **Read with the node's work.** `decisions-recorded` bumps the plan's work counter, as a
  capture or a comment does, so the tab reads them again without reading the plan, and a
  decision kept while the tab is open shows up there.
- **In the order kept, a card each,** numbered, with its verdict, and where and when it was
  answered: in reef's app, or in the terminal.
- **A plan as the service rendered it,** raw HTML escaped. Its rejection's feedback is quoted
  above it, and only the last approved plan is unfolded, so the plan a node was built from is
  the one open.
- **A question shows every choice it offered,** the ones picked ticked. Several picks are
  joined by `, ` as Claude Code joins them, so an answer whose parts are all labels is read as
  those picks, and any other as the user's own words, shown as written.

## The History tab

Who made each edit of the node, what it changed and when ([C50](../milestones/m10.md)).

### Design choices

- **A tab of the node's sidebar,** after Decisions, since a node's edits are the plan's changes,
  however they were made: in the app, the terminal or Claude's tools.
- **Read again on each change to the plan,** as the editor reads the node, so an edit made
  while the tab is open shows up there.
- **A line an edit, newest first:** when, who if anyone known, the version it left the node at,
  and what it changed, as `reef node log` says it. A whole plan's write is tagged, so an
  import reads apart from an edit of the node alone.
- **200 at a time** ([C88](../milestones/m10.md)). "Older edits" reads 200 more, from the newest each time,
  so an edit while older ones are shown leaves no gap among them.

## The Timeline tab

Everything that happened to the node, newest first, in one list ([C90](../milestones/m10.md)): its edits,
each start, each capture, and each comment, thread mark and resolution, which before took
reading four tabs.

### Design choices

- **A tab of its own, after History,** which stays for the edits alone, as `reef node log` prints
  them.
- **Merged on the server, from four reads.** The node's history gives its edits and starts, its
  revisions its captures, and its threads its comments, marks and resolutions; one server
  function merges them by time, so the client draws one list.
- **Every start is in the history.** A work record keeps only a node's latest start, so each
  start keeps a `started` entry in the node's history as it lands, naming who, where and whether
  it started again. A start recorded before that is added from the record, unless an entry names
  it.
- **Paged as History is.** While older edits are kept, nothing older than the oldest edit read is
  shown, so a capture or a comment never sits above a gap of edits.
- **Read again on any change to the node:** a plan's change, and a start, a capture, a comment or
  a mark, so each shows live.
- **A capture's line opens Changes at its revision, and a comment's opens Comments.** A comment
  pending in a review is left out, as everything but its reviewer's Comments tab leaves it out.

## The sessions panel

A runner the user started, `reef loop run`, runs a loop's sessions headless, and central reef
relays them ([The loop in the app](feed-loop.md#later-the-loop-in-the-app)). The app shows each
session's transcript as it comes, starts, pauses and stops the runner's loop, and answers what
the session waits on ([C45](../milestones/m9.md)). A Claude Code session the user is in shows there too,
once `! reef attach`, or `! reef start`, typed in it attaches it ([C84](../milestones/m8.md)).

### Design choices

- **A column beside the canvas, opened from the bar.** The panel sits in the plan's page beside
  the canvas, outside the plan's key, so moving between a project's plans keeps it. The bar's
  *Sessions* button counts the live sessions and the prompts waiting on the app, so a question
  is seen with the panel shut.
- **Followed on the project's stream, on a counter of its own.** `session-changed` and
  `loop-changed` read the runners again, and the open transcript after what it holds, without
  reading the queue or the plan.
- **A transcript is read after what it holds.** Each read asks for the entries after the last
  one held, and the list follows its end as they come. A session keeps its last 2,000 entries,
  so a read that finds its entries let go starts again from the oldest kept.
- **Each session a row, a terminal's own to read.** A runner shows its host, its checkout, where
  its session stands and its loop's node, with *Start a loop*, *Resume*, *Pause* and *Stop* as
  its loop allows. A terminal's session attached with `! reef attach` shows the same, and its
  pane, with no buttons: its picked transcript shows no cards and no reply box, and says it is
  answered in its terminal, since only its terminal drives it ([C84](../milestones/m8.md)). A terminal's
  loop with no session attached on its pane is listed beside, to read.
- **Each prompt a card.** A tool's permission shows its input, to allow or to deny with what
  Claude is told. A reply box shows while Claude's turn has ended mid-node.
- **A question as Claude asked it** ([C46](../milestones/m9.md)). Each of Claude's questions shows with
  its header and choices, radio buttons or checkboxes as it allows, and a box for an answer in
  the user's own words, which wins over a pick. *Answer* waits until every question has one,
  and sends each keyed by its question's text, several picks joined by `, ` in the order
  offered, as Claude Code's own dialog sends them. *Don't answer* tells Claude the user chose
  not to. The transcript keeps each question with its choices, and the answer given.
- **A plan to approve, or to reject with feedback** ([C47](../milestones/m9.md)). The plan shows as the
  service rendered it, raw HTML escaped as a comment's body is. *Approve* lets ExitPlanMode run.
  *Reject with feedback* waits for what to change, and denies ExitPlanMode with it, which Claude
  plans again from and asks again, so the revised plan comes back as a card of its own. The
  transcript keeps each version of the plan, folded, beside the answer it got.
- **Ended runners folded away.** The live runners come first; one that let go or went silent is
  listed under *Ended*, still there to read its transcript.

## The plan explorer

The front page lists each project's plans by name and branch, so which plans have work going on,
who is on them and how far they moved today means opening each one. The explorer shows each plan
at a glance ([C119](../milestones/m15.md), [C120](../milestones/m15.md), [C121](../milestones/m15.md)).

### Design choices

- **The front page lists plans.** Each project shows how many plans it has and how many are
  active, then its plans: the active ones first, then the rest by their last update.
- **Active means work going on now:** a node in progress, a live session, or a test run building
  or running. A plan written to yesterday with none of those is idle.
- **One state of work of three.** A plan reads *testing* while a run builds or runs, else
  *sessions* while a session is live, else *no sessions*.
- **Who is working on what.** Each node in progress names who started its work record, and each
  live session names its user and its loop's node. Sign-in is always required
  ([C128](../milestones/m15.md)), so every author is known; what was written before keeps none.
- **A plan's activity is kept plan-wide.** History is a partition per node and a plan's row
  carries no times, so each write to a plan's nodes or pages also keeps an entry in a partition of
  the plan's own: when, who, which nodes, and which went done. It is a table of its own, so no
  data directory is replaced for it. *Done in the last 24 hours* counts the nodes done now that
  went done in that window, so one set back isn't counted. A plan with no entry yet answers its
  listing as its last update.
- **One summary a plan, from one route.** The page reads each project's plans summed up in one
  call, rather than a read per node, work record or session.
- **One change stream for the page,** not one a project, since plain HTTP/1.1 opens six
  connections a host. Each change is counted by the project its JSON names, and reads only that
  project's plans again; a project registered, a gap, a reconnect or the stream's first opening
  reads every project again, the last since the server read the page before the stream opened.
  A session's every report is a change, so reading every project on each would read all of them
  as often as the busiest one reports.
- **Rendered on the server with every summary,** so the page reads right before its script
  runs. A read again keeps what the page showed until its answer lands, rather than suspending
  the page.
- **Times are relative, exact on hover.** They count on from the server's clock as it read the
  page, so the server's render and the browser's agree, and tick every 30 seconds.
- **An admin removes a project from its card** ([C79](../milestones/m10.md)). **Remove** asks
  **Yes, remove** or **Keep** first, as a user's removal on the account page does, and the card
  goes when `project-removed` reads every project again. Nobody else sees it, and a project
  removed between the page's listing and its plans' read is left out rather than failing it.

## A plan's docs

A plan has no docs of its own to say what it is for, its goals and its requirements: its pages
are a flat list by path, and the app shows a doc only as a node's section cut out of its page. A
plan names its docs, and reads them as a book beside the graph or in its place
([C122](../milestones/m15.md), [C123](../milestones/m15.md), [C124](../milestones/m15.md)).

### Design choices

- **A plan names its docs:** a folder, or a summary in mdbook's format, named by
  `reef plan docs <plan> <PATH>` and cleared by `--clear`, through `PUT …/plans/{plan}/book`,
  and kept in a row of its own. A path ending `.md` is a summary and any other a folder, `.` the
  root. Either lies in the layered source, the plan's pages over the repo's files
  ([Docs in central mode](#docs-in-central-mode)). `GET …/book` answers the tree of chapters,
  each with the page it is served as.
- **A folder is a book.** Its markdown files and folders make a tree of chapters: a folder's
  `README.md` or `index.md` is its section's own page, then its other files, then its folders,
  each by name. A `SUMMARY.md` in a folder orders it in mdbook's format instead. Each chapter is
  titled by its first heading, else its file's name.
- **A summary may be a page,** anywhere but the book's root, where export writes its own.
- **A plan that names none** reads its root node's body, its first node in written order that
  is in no group, then its pages by path, as export's fresh summary lists them.
- **Checked as links are.** Naming a folder or summary that isn't there is refused, and so is a
  page edit or a branch change that takes a chapter away: one a summary lists, the summary
  itself, or a named folder's last doc. Taking a page out of a folder just shrinks the book. A
  fetch can't be refused, so a chapter it took away is a problem `check` lists, read as a
  draft.
- **mdbook's look, drawn by the app.** A folding chapter bar on the left, the page, and its prev
  and next, with mdbook's content width, headings, tables and code, written in the app's own
  styles rather than an mdbook build in a frame. The service answers a chapter as runs of HTML and
  views, mdbook's heading ids kept, so a ```` ```reef ```` fence draws as a live view of the plan.
  A fenced block with a language is highlighted by it, as mdbook's are
  ([C126](../milestones/m15.md)): the service writes it as spans of its scopes, and the app's theme
  colours them in the light theme and the dark, while a block in no language or one no syntax
  knows stays plain.
- **Links stay inside the docs.** A link to another chapter opens it in the view, a heading's
  anchor scrolls to it, a `node:` link opens that node, and a link outside the book opens its
  served page. A chapter has a route of its own, `/plans/{project}/{plan}/docs/{path}`, where
  a `node:` link opens the plan's page with the node shown, `/plans/{project}/{plan}#{id}`
  ([C123](../milestones/m15.md)).
- **Either pane shows the docs.** The main area flips between Graph and Docs, and the sidebar
  shows the docs beside a node's tabs, with or without a node selected. Each pane's choice and its
  open chapter are kept per plan ([C124](../milestones/m15.md)):
  - The plan's bar holds **Graph | Docs | Timeline | Code** for the main area, and the main area's
    corner button moves the docs to the sidebar ([Any view in the sidebar](#any-view-in-the-sidebar)).
    The sidebar holding them has a switch from the selected node's tabs to the docs and back.
  - The docs take the diagram's place inside the plan's canvas, so its camera, open groups and
    selection stand, and the sidebar beside them is the one the graph has.
  - A node picked shows its tabs in the sidebar, whether on the graph or by a `node:` link in
    either pane, and a link selects it on the graph where the graph shows; the docs keep their
    chapter for the switch back.
  - A chapter opened in a pane is the pane's, so the route stays the plan's, and a Ctrl-click
    still opens the chapter's own route. A route naming a node opens the graph, so a `node:`
    link on the docs' own page shows it there.
- **A chapter bar that pops out** ([C179](../milestones/m15.md)). A toggle at the page's top left, in
  the menu row above it as mdbook's, slides the bar out from the left and back in either pane.
  The main area's opens beside the page, which gives up its width. The sidebar's does too while
  the sidebar is at least twice the bar's 300 pixels; narrower, it slides out from the sidebar's
  left edge over the graph, and resizing the sidebar past that moves an open bar between the two.
  It stays inside the stage, or the window for a floating sidebar, covering the sidebar's own
  edge where there is no room, with the toggle kept above it. Each pane keeps its bar open or
  closed per plan, the main area's open and the sidebar's closed at first, and picking a chapter
  leaves it as it is. The docs' own route has the main area's.
- **Followed live.** A page edit, or a fetch of the plan's branch, reads the chapter bar and the
  open chapter again.

### Any view in the sidebar

Only the docs could go to the sidebar, by a **Docs in sidebar** button in the plan's bar, so the
graph couldn't sit beside the docs or the timeline, nor the timeline beside the graph. Any of the
three goes there now ([C181](../overview.md)), and the code graph, a fourth, since
[C194](../overview.md).

- **A corner button moves what the main area shows.** It sits over the main area's top right,
  left of a docked sidebar, whichever view shows, and moves that view to the sidebar. The main
  area turns to the next of them in the bar's order, wrapping round: the docs after the graph,
  the timeline after the docs, the code after the timeline, and the graph after the code. A view
  the sidebar held before is let go, unless it is that next one. The bar's **Docs in sidebar** is
  gone.
- **A view shows in one pane at a time.** The sidebar holds one view, or none, kept per plan with
  the panes' other choices. The bar marks the one it holds, and picking that one **swaps the
  two**: the main area shows it, and the sidebar takes what the main area showed. That is the
  only way back to the main area; the sidebar's × closes it.
- **The docs take their chapter.** Moved or swapped, the docs open at the chapter they had, and
  each pane keeps its chapter bar open or closed as its own.
- **The graph splits the sidebar.** The graph in the sidebar is the main area's own diagram, so
  it pans, zooms and selects as it does there, and the camera's scale, the open groups and the
  selection carry over as it moves. Its head holds zoom, Fit, the button that floats the sidebar,
  and ×. A node selected on it, or by a link, shows its tabs below it, the graph keeping the top
  45%. The node's ×, or Escape, closes the tabs alone, and Escape again the sidebar. The middle
  of the part of the diagram the sidebar leaves free stays in the middle as it moves.
- **The docs and the timeline hold the sidebar as the docs did.** A node selected shows its tabs
  in their place, and the sidebar's switch names the node and the view it holds.
- **The docs open beside what shows.** A note, a search hit, a review item or a timeline's page
  opens in the main area's docs while they show there, else in the sidebar's when it holds the
  docs or no view, else in the main area in place of what it shows, beside the graph or the
  timeline the sidebar holds.

## A plan's timeline

The app shows one node's edits at a time, in its History tab, so what changed across a plan
today, and who changed it, means opening node after node. A plan's writes are kept plan-wide and
read a page at a time ([A plan's activity](store.md#a-plans-activity)), and the plan's page
shows them as a timeline in the graph's place ([C141](../overview.md)).

### Design choices

- **A third choice for the main area.** **Timeline** sits in the plan's bar beside **Graph** and
  **Docs**, and is kept per plan as they are. It takes the diagram's place as the docs do, so
  the camera, open groups and selection stand while it shows, and it moves to the sidebar as they
  do ([Any view in the sidebar](#any-view-in-the-sidebar)).
- **A write a line, newest first,** as `reef plan log` prints them ([C140](../overview.md)): when,
  relative and exact on hover as the explorer's times are, who, a whole plan's write tagged, then
  each node it changed, with its id, the version it left it at, its title and what it changed,
  and each page it edited. A node it took to done carries the done badge.
- **Titles are the plan's own now,** from the graph drawn, so a node removed or moved since is
  named by its id alone, with nothing to open.
- **Its links open beside it.** A node's id selects the node with its sidebar open, as a
  `node:` link in the docs does, and **Show in diagram** there brings the graph back. A page's
  path opens it in the docs beside the timeline, the sidebar's or, with the timeline in the
  sidebar, the main area's, so the timeline stays as it was. A page the write removed has nothing
  to open.
- **200 at a time,** "Older changes" reading 200 more, from the newest each time as History does,
  so a write while older ones are shown leaves no gap among them.
- **Read again on each change to the plan,** to its nodes or its pages, so a write from the
  terminal shows at the top while the timeline is open.
- **The server's clock.** Each read answers the server's time as it began, and relative times
  count on from it in the client, told again every 30 seconds, as the explorer's do.

## A plan's activity calendar

The timeline lists a plan's writes one by one, so how busy it has been from day to day, and when
in the day its work happens, can't be seen at a glance. The timeline opens on a calendar of its
node changes, a cell a day or a cell an hour, counted on the server in the viewer's time zone
([C142](../../../overview.md)).

### Design choices

- **By day as GitHub draws it, by hour to see when.** By day a column is a week and a row a
  weekday, Sunday first, over the last 53 weeks, the months named above. **Hours** draws a
  column a day and a row an hour over the last 28 days. The browser keeps the choice, one for
  every plan.
- **Node changes are the count.** Each node a write changed counts one, so an import counts
  every node it wrote, and a write of pages alone counts none, though it shows among its day's
  writes below.
- **Counted on the server, in the browser's zone.** `GET …/activity/counts` takes the zone by
  its IANA name, which the browser's `Intl` names, and counts with jiff, the zone database built
  into reef so a host without one knows every zone. Each cell names its day, hour and weekday
  and carries its span in real time, so the calendar lays it out with no time zone sums of its
  own. It reads the window's entries a page at a time, as a plan's done nodes are read, rather
  than the browser paging through every write.
- **A change of clocks bends an hour, not the grid.** Each cell starts where its day or hour
  starts in the zone and ends where the next starts, so the hour a spring-forward skips spans
  nothing, the hour a fall-back repeats spans both, and every day keeps 24 rows.
- **Five shades, the brightest kept for outliers.** An empty cell is grey; the rest step from
  blue to bright green at the quartiles of the window's cells with any, and at Q3 + 1.5×IQR, so
  one import's day sits alone in the brightest shade rather than washing every other day out
  to the palest. A count on a cut takes the lower step, and a window whose busy cells all hold
  one count shades them in the middle. Each theme has its own five, lightness rising into the
  dark theme and falling into the light one, each apart from the next and from the empty cell.
- **Each cell says itself, and filters the timeline.** Hovering a cell says its count and its
  day or hour exactly. Pressing it shows only the writes within its span, read on the server as
  the timeline is, 200 at a time; pressing it again, or **All changes**, shows every write.
  Switching Days or Hours lets go of the cell.

## Nodes lit by who and when

The timeline names who made each change, but the graph can't show whose work a node is or when
it was done: who added a node, or took it to done, is read only in its History tab or line by
line in the timeline. Four filters in the bar's one search field light the nodes a user added,
or took to done, within a span of days, and fade the rest until they are taken out
([C183](../overview.md)).

### Design choices

- **Four keys, added apart from finished.** `CreatedBy:` and `CompletedBy:` name a user, and
  `CreatedWhen:` and `CompletedWhen:` a span of days. Each is typed as C182's filters are, a
  pill once picked or ended by a space, its key read in any case. They light the canvas rather
  than narrow the hits: the ranked and grepped hits stay as they were, and the pop-over's
  matches on the graph keep to the nodes lit, so Enter goes to one of them.
- **Filters typed together all hold.** A `Created` user and span hold of the one write that
  added a node, and a `Completed` user and span of the one that took it to done. Where both
  kinds are typed a node is lit only if both say so, so `CreatedBy:ada CompletedWhen:…` lights
  the nodes ada added that anyone finished within the span.
- **A write is its user's, Claude's for them included.** Who made it is the user its token
  signed in, so a write Claude made for ada is ada's, as the timeline says "Claude, for ada". A
  write no signed-in user made is no one's, so a server with sign-in off lights no user's.
- **Added is added, and finished is done now.** A node a write added counts while the plan
  still has it, and one moved in from another plan wasn't added in this one. A node taken to
  done counts while it is done, as a window's done nodes are counted
  ([A plan's activity](store.md#a-plans-activity)), so one set back since isn't lit.
- **Days in the browser's zone, offered around today.** A span is one day, `2026-11-28`, or two
  either side of `..`, either left open: `2026-11-28..`, `..2026-11-30`. The server reads its
  days in the zone the browser's `Intl` names, as the calendar's counts are. Typing a `…When:`
  key offers today, yesterday, the last 7 days, the last 30 days and the month so far, each
  written as its dates, so a pill says the days it holds.
- **Users offered from the plan's writers.** Typing a `…By:` key offers the users whose writes
  the plan's activity holds, the newest writer first, read the first time a user is typed for.
  No list of users is open to one who isn't an admin, and a name typed by hand is taken as it
  is.
- **Read on the server from the plan's writes, again on each change.**
  `GET …/activity/nodes?user=&tz=&from=&to=` names the nodes a user's writes within a span added
  and took to done, in the plan's order, from the span's entries alone. The app reads it once
  for the `Created` filters and once for the `Completed` ones, and again on each change to the
  plan, so a node taken to done from the terminal lights at once.
- **Faded as a muted kind is.** The nodes lit, the groups holding one and the arrows between two
  lit keep their look, and the rest fade, nothing laid out again and each still pressed and
  selected as before. A hover's lineage lights over the filters while the pointer is on a box,
  and the selected box never fades. A ```` ```reef ```` fence's view in the docs is never
  faded.

## The floating sidebar

The sidebar is fixed to the canvas's right edge at its full height: only its width changes, and
it covers the graph behind it. It floats free as a panel, and docks back ([C125](../milestones/m15.md)).

### Design choices

- **Docked or floating, on the plan's page.** *Detach*, a button beside the sidebar's ×,
  floats it where it was, in the docked sidebar's own box. The panel moves by a slim head above
  its content and resizes from every edge and corner. The graph takes back the width it freed
  (`View::free_width`), and so do the docs in the main area. A fence's view in a chapter keeps
  its sidebar docked, since it sits in the text.
- **Drawn in one place.** The sidebar is drawn in the same slot docked or floating, so floating
  or docking it never draws it afresh, and its tabs keep their state, an editor's draft among
  them.
- **Docked again** by the same button, *Dock* while it floats, or by dropping the panel's head
  within 48 pixels of the stage's right edge. A zone shows there while the head is dragged, and
  lights, as wide as the docked sidebar, while the pointer is near. It docks at its last docked
  width.
- **Kept in the window.** A move or a resize stops at the window's edges and at a least size of
  240 by 160 pixels. It is measured from where the drag began, so a stop never drifts, and a
  window resize brings the panel back into view.
- **Kept per browser.** Docked or floating, and the panel's place and size, are kept in
  localStorage under `reef:side-float:page`, beside the docked width, and forgotten on docking.
- **From the keyboard too.** Its edges and corners are separators, and its head a grip, that
  the arrows move and resize 32 pixels at a time, as the docked edge's grip is.

## Screenshots and casts

A node's description and criteria are text alone, so what a behavior looks like now, or that
finished work does what its criteria say, can only be told. A node carries screenshots and
asciinema casts to show it ([C133](../milestones/m15.md)), kept as the store's
[Attachments](store.md#attachments) say.

### Design choices

- **Named as `attach:<name>`,** as a node is named as `node:<ID>`. In a node's markdown,
  `![alt](attach:shot.png)` draws a PNG or JPEG inline and a cast's image draws its player; a
  link leads to the file. A criterion names those that show it met in its `evidence`, a name or a
  list. A page has none, so an `attach:` link in one is a problem.
- **Three kinds, checked by their bytes.** `.png`, `.jpg`/`.jpeg` and `.cast` (asciicast 2 or 3).
  The name says the kind and the bytes must be it, so nothing is served as what it isn't. A name
  is 1 to 100 ASCII letters, digits, `.`, `_` or `-`, starting with a letter or digit, so it is
  one segment of a path in a URL and in a book's folder. Each holds at most 8 MiB, which the CLI
  checks before sending and the API refuses past with 413.
- **Checked as links are.** A put or batch that names an attachment its node lacks adds a
  problem, judged against the attachments of the nodes it writes; `check` reads every node's
  that names one. A whole-plan write is judged by its book's own check, which reads the book's
  files, and its import puts them once its nodes are in.
- **A placeholder, as links have.** The renderer writes each attachment as
  `reef-attached:/<id>/<name>`, which the service fills with `…/plans/{plan}/attachments/` and a
  book's page with its way back to `attachments/`, as `reef-root:/` is filled.
- **asciinema's own player, vendored.** Its bundle, 3.17.0 from npm, sits beside reef.css in
  mdbook-reef's assets; the app serves it beside reef.css, and `mdbook-reef install` writes it
  into a book. reef-draw's `web::cast::mount_all` mounts it in each `.reef-cast` once, fitted to
  its width, in either viewer, and turns a body's image of a cast, as mdbook draws it, into one.
  With no player loaded a cast is a link to it.
- **Served to be shown.** An attachment's bytes go out as their kind with `nosniff`, a policy
  that runs nothing, and its SHA-256 as its `ETag`, checked again each time it is shown.
- **A book keeps them as files.** Export writes `src/attachments/<ID>/<name>`, each whose bytes
  differ, and removes those the plan lost; import puts them back. The book's check finds every
  name among them, and mdbook-reef leads a node's body's `attach:` links to them.
- **Taken from the terminal and from Claude.** `reef attachment put|ls|get|rm`, and
  `reef accept --attach`, which attaches and names the evidence in the criterion's put; the MCP
  `accept` takes `attach`, and `attach` attaches one for a node's text, each a path from the
  repo's root.
- **Expanded in a pop-up over the page** ([C166](../overview.md)). A plain click on a criterion's
  thumbnail, or on a picture a node's text draws, shows it over the same tab, dimmed around,
  fitted to the window and never past its own size, its name and a close button under it.
  Escape, a click outside the picture or the button closes it, and Escape closes nothing else.
  The thumbnail still links its file in a new tab, for a middle-click, a modified click or a page
  with no script. reef-draw's `web::zoom` wires it, so the app's sidebar, a book's viewer and a
  node's own page in a book share one pop-up, which hears the page's clicks and keys first.

## Kinds on the canvas

A box says a node's status, readiness and progress, but not whether it is a feature, an issue
or a spike, and the toolbar's chips hide only kinds of acceptance criteria. A node's kind
([A node's kind](architecture.md#a-nodes-kind)) is drawn as a badge, and the toolbar's chips
mute nodes by it ([M17](../overview.md)).

### Design choices

- **A scoped badge, as GitLab's labels are.** A numbered kind is two halves: the kind's name
  filled in its colour, beside its number on the colour's tint, the whole framed in the colour
  (`Feature │ 138`). An unnumbered kind is the one part, filled. A generic node draws none.
- **Drawn first.** On a box it is first in the pill row, which `sizes()` counts, so a box is
  laid out to hold it, and the box's top right stays free for a queued node's badge
  ([C138](../overview.md)). A group's frame draws it in its label, before the title, and the sidebar
  in `.reef-badges`, before the id. `markup::diagram` and `markup::sidebar` draw it for a book,
  and the app's `NodeBox`, `Frame` and sidebar mirror them.
- **A colour per kind.** Each kind takes `--reef-kind-<kind>` from reef.css, with its text's
  colour, set for the light and the dark theme alike, so every badge is readable on either.
  Its classes take the prefix `kind-`, since `.k-*` is a criterion's.
- **Kind chips in the toolbar.** The toolbar holds one chip per kind the plan's nodes have, in
  its colour, plus generic if any node is untyped. A chip switched off adds `reef-mute-<kind>`
  to the canvas's root, and CSS fades each `.reef-node.kind-<kind>`, as `.reef-node.ghost` is
  faded, and each arrow whose two ends are muted, which carries its ends' kinds as classes. So
  muting needs no new layout, and a muted node can still be clicked, opened and searched. An
  open group's frame fades with its kind too, and a selected box shows whole. An arrow's two
  ends each set a property when muted and its opacity is their product, so no rule names a
  pair of kinds.
- **Kept and followed.** The kinds shown are kept in localStorage under `reef:kinds`, and a
  stored kind the plan lacks is ignored. Every view on a book's page follows a change, as
  `ACC_EVENT` makes them follow the criteria filter now, and so does every canvas on an app's
  page, through the same `reef-kinds` event.
- **The criteria chips leave the toolbar.** `AccFilter` and reef-view's `accept::toolbar` go.
  The criteria filter, still kept under `reef:acceptance`, stays in the sidebar's Acceptance
  chips, which toggle it already.
