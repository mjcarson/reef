# The app

`reef-app` is a Dioxus 0.7.10 fullstack app. Its front page explores every project's plans, each
summed up, and each plan opens at `/plans/{project}/{plan}`, or as its docs under `docs/`, drawn by reef-view linked into the client's
wasm, with the node the viewer selects in a panel beside it that edits its YAML. A plan's page
follows the change stream, so each put shows up live. Its server functions sit under `/app/`,
each a call on the service, and its server mounts `api::router` beside them, so one port serves
the pages and the JSON API alike.

- **The front page is a plan explorer** (C121, `explorer.rs`). `calls::explorer` reads every
  project's plans summed up, `Service::plan_summaries` once a project, on the server as the
  page renders, so it reads right before the script runs; its answer carries the server's clock,
  which the page's relative times count on from, so the server's render and the browser's
  agree. The page then follows one change stream that names no project
  (`live::use_explorer_changes`), since plain HTTP/1.1 opens six connections a host. Each change
  of a kind a summary shows, a put, a start, a loop, a session or a test run, is counted by the
  project its JSON names, and reads that project's plans alone again (`calls::plan_summaries`);
  a project registered, a gap, a reconnect or the stream's first opening, since the server read
  the page before it, reads every project again. Each answer says when its read began, and a
  project shows the read that began last, its own or the page's. Each read again is a plain
  resource, which keeps what it showed until its answer lands, where a server future would
  suspend the page again. A session or run that goes silent reads as gone only once its
  project is next read, as the sessions panel's does.
- **The embedding page charts the embedding queues** (C207, `embedding.rs`) at `/embedding`,
  linked from the front page's header and the menu under the bar's name. [`calls::embedding`](code:central/reef-app/src/calls.rs::embedding)
  answers `Service::embedding_progress` over the minutes picked, from 15 to 24 hours, or a zoom's
  own times, for every project or the one picked. Its tiles sum the queues shown, and four panels
  chart each queue's windows and documents waiting, its windows embedded a second and its batch
  time with reef-draw's time series charts (`reef_draw::series`, its `series` feature, which
  reef-view leaves out so the committed bundle is unchanged). Each chart follows the pointer as
  the sidebar's performance charts do, writing a crosshair into its overlay and a tooltip beside
  the pointer, and draws them again under a still pointer when a read draws the chart again. A
  legend click hides series by their labels, so a queue that comes or goes keeps the rest hidden.
  A drag zooms every panel at once: the charts show the zoom from what they hold, and the read of
  the zoom's own times fills it in finer. The page reads again every 5 s, as often as the service
  samples, on a timer it re-arms after each read lands, rather than over the change stream, which
  a sample every few seconds would flood; a zoom holds its times still, so it stops reading.
- **A plan's docs read as a book** (C123, `docs.rs`) at `/plans/{project}/{plan}/docs/{path}`,
  `#anchor` naming a heading. `calls::book` answers the chapters C122's `Service::read` reads.
  `calls::chapter` answers one doc as reef-model's `ChapterText`, and `calls::node_chapter`
  answers the root node's body of a plan that names no docs. Both come from
  `reef_render::render_runs`: runs of HTML with mdbook's heading ids, where each
  ```` ```reef ```` fence is a `Run::View` of its `ViewSpec`, or a `Run::Unread` saying why it
  can't be read. `render_page` is the same runs' HTML in a `<main>`, views left out. The view
  draws each HTML run as rendered. A chapter with views reads the plan's payload once, and draws
  each view as a `Canvas` given the fence's spec, inline at its height. `layout = "page"` fills
  the column, as reef.css fills mdbook's. A view is keyed by its spec, so a chapter read again
  keeps it as the reader left it. A click on a link whose page a chapter is served as pushes
  that chapter's route instead of loading the page. A `data-goto` link calls the view's
  `on_node`, which on this route opens `/plans/{project}/{plan}#{id}`, where the canvas shows
  that node once it is fitted. Clicks inside a view are the view's own. The book and the chapter
  are client resources over the plan's change stream (`live::use_changes`), whose kinds include
  a page put, a branch fetched and the docs named. A chapter newly opened, or a new anchor,
  scrolls to its heading or its top, and one read again after a change stays where it was. The
  chapter bar is keyed by the open chapter, so sections folded by hand unfold again for the next
  one, as mdbook draws each page's bar afresh.
- **Code is highlighted by the service** (C126). reef-render's `highlight` feature, which only
  reef-service turns on, writes a fenced block whose language bat's syntaxes know (syntect and
  two-face, over pure-Rust regexes) as spans of its scopes' atoms, each class prefixed `hl-`,
  in a `code` marked `reef-hl`. A chapter's runs, a doc's page and a node's body all pass
  through it, so the docs view, both panes, a doc's section and a body show it alike, and a
  block in no language or an unknown one is written as before. The theme colours six kinds,
  after mdbook's light highlight and Tomorrow Night for dark: comments, strings, keywords,
  numbers and types, titles, and keys and variables. mdbook-reef and the CLI build without it.
- **A tied section opens its code** (C191, `code.rs`). A chapter's `ChapterText.code` lists each
  tied section's items, and the service marks each such heading with a `button[data-code]`,
  which `DocsView`'s click handler turns into `code_open`, the chapter and anchor whose
  `CodeSide` panel shows beside the page; the panel is only drawn while that chapter shows and
  still ties the section. A note's page draws its items in `ChapterBody` below its runs
  instead. Both list them with `TiedItems`, each opened as an `ItemView` over
  `calls::tied_source`, a flagged one's hunks drawn by the Changes tab's `Diff` with no node, so
  its lines take no comment. **Confirm** calls `calls::confirm_tie` with the head it showed,
  then reads the item again and bumps `DocsView`'s `confirmed`, which reads the chapter and its
  marks again, since a stamp sends nothing down the change stream; a note's confirm is a note
  put, which does.
- **Either pane of a plan's page shows the docs** (C124, `panes.rs`). `PlanPage` makes the plan's
  `Panes`, what the main area shows (Graph, Docs or Timeline), what the sidebar holds (Node, for
  no view, Graph, Docs or Timeline since C181) and the chapter each has open, kept in local
  storage as JSON under `reef-app-panes:{plan}` (`Kept`). They are read after hydration, and again for each plan the route moves to, since
  the page isn't drawn afresh for it; a route naming a node opens the graph. `Panes` is the
  plan's `Canvas`'s prop, not a context, so a fence's canvas never sees it, and `View` holds it.
  Both docs panes are drawn inside that canvas's stage: `MainDocs` in the diagram's place, with
  no toolbar or legend, and `DocsSide` as an `aside.reef-side`, so the sidebar's width and grip
  serve either. The diagram unmounts while the docs show and its `View` stays, camera and open
  groups with it. `resized` and `fit` wait for the diagram, and `stage_size` measures the stage
  meanwhile, since the SVG element is gone. `goto` there only selects; **Show in diagram** brings
  the diagram back and asks for the node, which the canvas shows once its SVG mounts and it is
  fitted, as it does a node a route names. Selecting a node shows its tabs over the docs the
  sidebar holds (`Panes::tabs`, which isn't kept), and its × or Escape closes the docs in it too. `DocsView` takes `on_open`, which a pane gives to
  keep a chapter opened as its own: its links are router `Link`s with `onclick_only`, so a click
  with a modifier still opens the chapter's own route in a tab. Clicks inside a view are told
  by `.reef-app-fence`, since inside the canvas every click is in a `.reef`. Keys pressed in
  the docs' text, or while the docs fill the main area, are the page's, but Escape. **Graph** on the docs' own route keeps the main area's choice as the graph
  before it goes.
- **The chapter bar pops out** (C179). `DocsView` draws a menu row above the page, its toggle
  at the top left, and takes `bar` (open or not) and `on_bar` from its owner, which keeps them:
  `Kept` holds `main_bar` and `side_bar`, the main area's open and the sidebar's closed by
  default, and the docs' own route has the main area's through `use_panes`. The bar is a `nav`
  that clips, and its `.reef-app-book-bar-in` scrolls. Beside the page it slides by its
  `margin-left`, and the page takes its width. `side` marks the sidebar's docs, whose `aside` is
  a size container: under 600px, twice the bar's 300px, reef-app's CSS places the bar
  absolutely to the aside's left, over the graph, and slides its inner part in from behind the
  sidebar's edge. The aside is `overflow: visible` for that, and `.reef-app-book` stays
  unpositioned, so its `overflow: hidden` doesn't clip the bar. Two variables keep the bar
  inside: `Stage` writes `--reef-stage-w` from its `onresize`, and `SideSlot` writes a floating
  panel's `--reef-float-x`. With no room, the bar covers the sidebar's edge, and the toggle,
  positioned above it, still closes it. The slide runs only after a toggle in that view
  (`.slides`), so the kept state read after hydration, or a resize across 600px, doesn't animate.
- **A plan's timeline is a third main pane** (C141, `activity.rs`). `Main::Timeline` is kept in
  `Kept` as the others are, and `Stage` draws `MainTimeline` in the diagram's place for it, so
  everything that waits for the board while the docs show waits for it here too.
  `calls::plan_activity` reads C140's `Service::plan_activity` from the newest write, page after
  page until it holds the count asked for, as `node_history` reads a node's, and answers the
  server's clock as the read began beside them. `Writes` counts relative times on from that
  clock with the explorer's `use_clock`. The resource reads the plan's change count, which
  counts page edits too, so any write reads it again, and the last read stands meanwhile.
  Titles come from the view's graph, so a node it no longer has is a plain `code`, not a button.
  A node's id calls `View::goto`, which only selects it while the board is hidden, and a page's
  path opens the docs beside the timeline (`Panes::open_docs`). `PlanTimeline` is drawn by
  `MainTimeline` in the main area and by `SideTimeline` in the sidebar (C181).
- **Any view goes to the sidebar** (C181, `panes.rs`, `canvas/mod.rs`). `Side` holds the view the
  sidebar holds, and `Kept`'s pure methods keep a view in one pane: `to_side` moves the main
  area's to the sidebar and turns the main area to `Main::next`, `pick_main` swaps a view the
  sidebar holds with the main area's, the docs carrying their chapter either way (`main_at` and
  `side_at`), and `open_docs` opens a chapter beside what shows. `from_stored` lets go of a
  sidebar holding what the main area shows, as the docs in both panes could before. `ToSide` is
  the corner button, which `Stage` draws over the main area; the bar's `PaneSwitch` marks the
  view the sidebar holds by `data-held`. `Stage` draws `SideGraph` for the graph: an aside with
  its own head, the one `Board`, and the selected node's `Sidebar` below it, which leaves out
  its dock button there. `View::board_shown` and `board_now` mean the board shows in either pane,
  and `board_in_main` gates the toolbar, the legend and the hint. `free_width` gives the board in
  the sidebar its whole width. `resized` recentres a board moved between the panes from the free
  width it was last laid out with (`seen_free`, kept fresh by `keep_free` as the sidebar changes)
  to the new one, so the free part's middle stays its middle. `close_side` closes the split's
  node alone, and `close_sidebar` the whole sidebar.
- **The timeline opens on a calendar** (C142, `calendar.rs`). `calls::activity_counts` asks
  `Service::plan_activity_counts` for the default window by day or by hour in the browser's
  zone, which `dom::time_zone` reads from `Intl.DateTimeFormat().resolvedOptions()` (UTC on the
  server, which never draws it). The cells come with their day, hour, weekday and span, so
  `place` lays them out with no time zone sums: by day a column is `(i + first weekday) / 7`,
  by hour `i / 24`. `Steps::of` cuts the non-empty counts at their quartiles, linearly
  interpolated, and at Q3 + 1.5×IQR, a count on a cut taking the lower step, and one count
  throughout the middle step. A cell pressed sets `Picked`, its span, which `MainTimeline`'s
  activity resource passes to `calls::plan_activity` as `from` and `to`, so
  `Service::plan_activity_within` reads only those writes, paged as the whole timeline is.
  Days or Hours sits in local storage under `reef-app-calendar`, read in an effect as the panes
  are, and switching lets go of the cell picked.
- **The sidebar floats on a plan's page** (C125, `canvas/float.rs`). `View::floating` holds
  the panel's place and size in the window's pixels, `None` while it is docked, and only a canvas
  with `Panes` floats it (`View::floats`), so a fence's view keeps its sidebar docked. *Detach*
  takes the docked sidebar's own box from the stage's bounds and `side_width`. While it floats,
  `free_width` gives the whole stage, so fitting, zooming and showing a node centre in it, and
  the canvas drops `reef-has-side`, so the docs in the main area take the whole width too. The
  stage draws the sidebar in one `SideSlot` either way, `display: contents` while docked and a
  `position: fixed` `.reef-float` while floating, holding a head and eight edge and corner
  grips. Floating or docking never mounts the sidebar afresh, so its tabs keep their state, an
  editor's draft among them. Each grip captures the pointer as the docked edge's does and
  drags `Rect::dragged` from the box it had at the press, so a stop at the window's edge or at
  the least size, 240 × 160, never drifts, and the arrows step it 32 pixels through the same
  function. A head dropped within 48 pixels of the stage's right edge (`near_dock`) docks it,
  while `DockZone` lights at the docked width, and since `side_w` is left alone while it floats,
  it docks at its last docked width. The box is kept as JSON under `reef:side-float:page`,
  forgotten on docking, read after hydration and kept in the window, and the stage's `onresize`
  keeps it there as the window changes.
- **The editor saves as `reef node put` does,** through `reef_api::puts_for`, at the version it
  read: another writer's change since comes back stale with the newer version, and a save that
  would add a problem comes back with check's messages.
- **The Changes tab shows a node's captured revisions,** the latest unless another is picked,
  and a file's diff once it is opened, fetched then and drawn as a table of its hunks. A
  capture the plan's stream announces reads the tab again (`live::WorkChanges`) without
  reading the plan again.
- **Its semantic view groups a file by its outline** (C101). The service keeps hunks with three
  lines of context and never reads git, so `reef node capture` parses both sides of each file a
  grammar reads with tree-sitter (`reef::outline`), matches their items, and sends the ones a
  change touched as the file's `outline`, kept in its row and its summary. `reef_api::outline`
  puts each line in its deepest item, the capture to count and the app to draw, so the two
  agree, and groups items by owner: a type with its impl blocks' members, a module with its
  loose items. `side::outline` lists a file's groups from the revision's listing and fetches
  its hunks once one opens, each item's lines drawn by `diff::hunk_table`, as the classic view
  draws them, so comments work alike. A language is a tree-sitter grammar crate and a `Grammar`
  that names its item nodes; Rust's is the only one yet. `View::diff_mode` keeps the toggle's
  pick in the browser.
- **Comments are threads on a diff's lines or on the node.** A click on a line's numbers opens a
  box under it, and its threads show under it, in each revision their line was followed to.
  The Comments tab holds the node's threads, a box for a general one, and how many are open,
  and the toolbar counts and lists the plan's open threads, each named where its line is now
  and marked if it is outdated. A thread a change resolved names that revision and its commit,
  or what it was reopened after. The canvas reads the plan's threads once a change, for all
  three.

- **A right-click opens a node's menu** (C100). The SVG keeps what each press landed on, a
  right-click's too, and its `contextmenu` opens the menu for that box, group or group head,
  preventing the browser's own; on nothing, the browser's shows. The menu is HTML beside the
  diagram, placed as the charts' tooltip is, so the boxes' markup stays reef-view's. A fixed
  backdrop under it closes it on the next press, wheel or right-click. Its queue items call
  `Queue::edit` with the edits `Queue::actions` builds, as the sidebar's buttons do: an `Add`
  for a node, and for a group one `AddAll` of `reef_model::queue::queued_as`, its pieces of
  work not done in plan order (C131). `queuing` builds them from the queue `Queue::actions`
  follows: at the bottom it drops each member held already, as an entry or through a group
  queued whole, so Queue last leaves those in place, and a group with none left is
  `Err(NothingToQueue::AllQueued)`, which greys the button out and titles it (C217). Each
  goes through `Queue::queue` first (C132), which reads the queue as last read and asks `queuing_with_needs` whether to send it at once.
  `reef_model::queue::needs_to_queue` walks the needs not done of what the node is queued as,
  its groups' included, a group need as its members, and theirs in turn, stopping at one
  queued ahead: at the bottom any entry queued, or in a group queued whole, and at the top
  none. Any it finds go in `Queue::asking`, which `QueueQuestion` shows over the plan's page,
  so it outlives the menu. Yes sends one `AddAll` of the needs then the node, and No the edit
  alone. The walk runs on the click, not when the sidebar draws. Its status is set by `calls::set_status`,
  which puts the node back over the version it read, as `reef status` does, and refuses a group.
- **A node's Decisions tab** lists every plan its sessions asked approval for, with its verdict
  and feedback, and every question with the choice picked, each saying where and when it was
  answered, and follows the plan's stream for new ones.
- **The sessions panel** opens from the bar, whose button counts the live sessions and the
  prompts waiting. It lists each runner, its state and its loop's node, with buttons that start,
  pause and stop the loop, and a terminal's loops to read. The picked runner's transcript follows
  the project's stream, and each prompt it waits on is a card to answer, beside a box for a
  reply when Claude's turn ends mid-node. A question's card offers its choices and a box for the
  user's own words, and a plan's shows the plan to approve, or to reject with feedback that
  Claude plans again from.
- **Test runs are read once for the page** (C105, `test_runs.rs`). The runners' stream counts
  `test-run-changed` on a counter of its own, `ProjectChanges::runs`, which its first opening
  bumps too, and `use_test_runs` reads `calls::test_runs`, the project's runs with each
  failure's output left out, again on each. It shares them as `TestRuns`, and as `BoxRuns`, a
  memo of the newest live run on each of the plan's nodes, which `Diagram` draws as a bar in
  each box's foot, inside its padding, so reef-draw's sizes and markup stay as they were. The
  service tells no change when a run goes silent, so while one is live the runs are read again
  65 seconds after each read lands. The Tests tab reads its run whole with `calls::test_run`,
  again only when that run's elapsed time, state or failures change, and the sessions panel
  lists the runs on no node.
- **A queued node's badge is read from the page's queue** (C138, C158, `queue.rs`). `use_queue`
  shares `QueuePlaces`, a memo of the listing the panel draws with the page's plan, so the
  badges follow its reads with no stream of their own. Each `Canvas` turns it into
  `QueueSpots` with `spots_for` and the graph it draws, none for a canvas of another plan, and
  `Diagram` reads those. `places` walks the queue in the loop's order: entries in progress are
  `Active` and finished first, then the first entry that is ready, or whose `WaitsOn` needs
  are each finished (a group need once its leaves not done are, a member once its group queued
  whole is), is taken, again and again, the first `Next` and the rest their `Place`. What is
  never taken is `Waiting`, and a blocked entry `Blocked`.
- **A box's comment badges are read from the canvas's threads** (C158, `side/threads.rs`).
  `use_threads` shares `CommentCounts`, a memo of each node's open, published threads by who
  they wait on: `wants_answer` counts a comment for Claude, and Claude's word last a question
  for the user. `Diagram` adds a collapsed group's members' counts to its own.
- **The badges are drawn as scoped labels** (C158, `canvas/diagram.rs`). `badge_row` lists a
  box's badges right to left, queue, comments, questions, each only if it has one, and
  `BadgeRow` draws them as `ScopedBadge`s along its top edge from just past its right corner:
  a filled pill for the scope with a light, inset half for the value, sized by a per-character
  estimate. A row wider than its box, from its right end to the box's left edge, is `fitted`:
  its comment badges go `compact`, their count alone on the scope's colour, so it never reaches
  a neighbour's. They are inside the box's `g`, so a press lands on the box, and on an open group's
  frame outside its head, so a press selects the group rather than collapsing it. reef-draw's
  sizes and markup stay as they were, and a canvas outside a plan's page draws none.
- **A node's kind is drawn by both viewers alike** (C146, `reef_draw::markup::KindBadge`).
  `sizes()` measures each box's badge, its name's half and its number's at the pills' font, and
  keeps it in `BoxSize::kind`, so a box's pill row and an open group's frame are laid out to hold
  it. `KindBadge::svg` is reef-view's markup, and the app's `KindMark` draws the same elements
  through the badge's own geometry (`label_x`, `number_x`, `half_path`), so `tests/diagram.rs`
  compares them as it compares the rest. The sidebar's head mirrors `kind_html`. The colours are
  reef.css's `--reef-kind-<kind>`, one palette for every theme, the number's half a
  `color-mix` of the colour into the box.
- **A kind is muted by a class on the view's root, with no new layout** (C147,
  `reef_draw::kinds`). Each box and open group's frame carries `kind-<kind>`, `kind-generic`
  for an untyped node, and each arrow `kind-from-<kind> kind-to-<kind>`, in reef-draw's markup
  and the app's `NodeBox`, `Frame` and `Arrow` alike. `KindFilter` keeps the kinds shown under
  `reef:kinds`, and a chip switched off puts `reef-mute-<kind>` on the `.reef` root, for the
  plan's kinds alone (`muted(&of_plan(g))`). reef.css fades a muted kind's boxes, and each arrow
  end whose kind is muted sets `--reef-from-muted` or `--reef-to-muted`, the arrow's opacity
  their product, so an arrow fades only when both its ends do, with no rule for each pair.
  reef-view tells the page's other views by a `reef-kinds` event, as `reef-acceptance` tells
  them of the criteria filter, and the app's canvases hear the same event through
  `dom::on_document`. The criteria chips are the sidebar's alone.
- **The canvas draws any graph, the plan being one** (C193, `reef_model::Shape`,
  `reef_draw::Boxes`). `Shape` is what a view draws: boxes in groups (`roots`, `children`,
  `parent`) and the arrows into each (`arrows_to`, solid `Needs` or dashed `Helps`). Its
  `visible` is the old `Graph::visible`, moved over whole, and `Graph`'s own `descendants`,
  `ancestors` and `is_ancestor` call the trait's. `Boxes` is how each box looks: its `id`,
  `label`, `listed`, `kind` key, `badge`, `state` class, `optional`, `done` and `count`.
  `Scene::of`, `markup::sizes`, `markup::diagram`, `search` and `search_where` take any `Boxes`,
  and `Scene::build` is the plan's way in. A box's pills come in apart from its graph, as a
  closure from a node and whether it is drawn collapsed, so the plan's acceptance `Filter` stays
  out of the trait. `accept::box_pills` gives the plan's, each `Pill` carrying its whole class.
  The app's `Drawing::graph` is an `Rc<dyn Boxes>`, so `Frame`, `NodeBox` and `Arrow` draw a
  code graph as they draw a plan. The queue, comment and run badges are looked up by `id`, and
  are drawn only where a plan's page provides them. `tests/diagram.rs` compares a non-plan
  graph's drawing with reef-draw's markup, as it does the plan's views.
- **The code graph is a fourth view** (C194, `reef-app/src/code_graph/`,
  `reef-service/src/code_graph.rs`, `service/code_graph.rs`). `Main::Code` and `Side::Code`
  join the panes, the code after the timeline in the corner button's turn. The service indexes
  a commit's code once (`code_graph::Index`), from its blobs, read a shard at a time, and its
  edges, from the edges' cache, and keeps the newest commit's per project
  (`IndexCache`, let go of by a put of the commit's edges). A crate is a package's directory
  (`package_dir`: what comes before `src/`, `tests/`, `benches/`, `examples/` or `build.rs`)
  and its modules' first segment, since nothing stores crates and names collide across packages;
  an item's module is its file's plus the inline module its name starts with.
  `Index::opened` answers a `reef_api::CodeGraph` for a `CodeOpen`, the crates and modules a
  reader has open, by id (C203): every crate as a root, an open crate holding its modules, and
  an open module whose crate is open holding its items, its types holding their members. Each
  item is told the nearest shown box holding it (its own, its type's for an impl, its module's
  frame for the module's own item, else its closed module's or crate's), and each calls, uses or
  implements edge becomes an arrow between those boxes, one per pair, `CodeArrow::count` counting
  its edges; an edge within one box, or from a group to what it holds, draws none. A module open
  in a closed crate stays in the answer's `open`, shown once its crate opens, and an id the
  commit lacks is left out. The app's call carries the set as a line per id
  (`CodeOpen::to_query`) in a POST's body, as `/app/code-calls` carries `CodeCalls::open`, since
  hyper's HTTP/2 server refuses a query past 16 KB of headers with 431, which a few hundred
  modules pass (C211). The app's `CodeBoxes` implements `Shape` and `Boxes` over it, and
  `Scene::of` with no root and no ghosts lays it out with every group open but the types folded
  on the client, so reef-draw, reef-model and reef-layout are unchanged and reef.js with them;
  `CodeBoxes::count_arrows` then sets each drawn arrow's count to the sum of the service's counts
  it stands for, which `Arrow` already draws thicker and titles. `Service::code_graph` badges
  each box from the plan's sections, its project's and the reader's notes, each tie mapped to
  its item today by `Index::tied`; `Service::code_item` gives one item's panel, its crate and
  module ids among it, its tests found by `Index::tests_reaching`, a walk back over calls, maybe
  calls and uses through fns. `Service::code_find` (`Index::found`) ranks every crate, module
  and item by name and path, exact, then prefix, then contained, shortest paths first. The app's
  `CodeView` holds what is open, the answer, the camera and the selection as signals made once in
  `Canvas` (`use_code_view`), so they carry over as the view moves between the panes, and its
  own board (`code_graph/board.rs`) draws through `Diagram` with the arrowhead `reef-arrow-code`.
  A click flips a crate or module in the open set (`CodeView::flip`), and the box clicked is
  anchored, so `settle` keeps it where it was on screen once the answer it asked for is drawn.
  `CodeView::goto` opens an item's crate and module, selects it and centres on it once an answer
  holds it, unfolding the types that fold it. A selection passes its arrows' ends and their open
  frames to `Diagram` as its `sifted` set (`board::picked`), and the board's `reef-picked` class
  fades the rest. What is open, the item selected and the camera are kept under
  `reef-app-code:{project}/{plan}` (`CodeKept`). A fn's calls (C208) are a `CodeGraph` too, read
  from `/app/code-calls` (`Service::code_calls`, `code_graph/calls.rs`) while `CodeView::calls`
  holds a `CodeCalls`: `Index::called_from` walks breadth-first through calls, a trait's own fn
  on to each impl's and maybe calls when asked, `Index::calls` draws the start and the walk's
  first 250 fns in their crates and modules in walk order, so the layout's cycle-breaking walk
  puts the start on the top layer, and folds the rest into closed boxes or a module's
  `folded:`-prefixed box, each counting them in `CodeNode::folded`. `CodeCalls::open` holds the
  fns, modules and crates opened further, which `CodeView::calls_flip` flips, keeping the box
  where it was. A right-click on a box (the board's `oncontextmenu`) or a press on a fn's
  `+N calls` pill (`CodeNode::more`) calls `CodeView::context`, and `settle` shows a new start at
  the top. A calls graph's maybe arrows are its dashed ones, faded by `.reef-app-code[data-calls]`.
  A value's graph (C210) is a calls graph whose `CodeCalls::value` names a param or `let` of its
  fn, as the item panel's **Values** (`ValueRow`, `CodeView::value_from`) lists them from
  `CodeItemView::values`. The service walks `Index::values` (`code_graph/values.rs`) over the
  steps `Chains` builds from each blob's `CodeValues` and the call sites its edges keep
  (`CodeEdge::sites`), and answers each arrow's `label` and each fn's `lit` lines.
  `CodeBoxes::marks` lays them beside the scene as `Drawing::marks`, never in `VisEdge`, so
  reef.js is unchanged: `Diagram` draws each label at the middle of its arrow's route
  (`.reef-edge-label`), and `InlinedCode` lights each line (`.reef-code-line.lit` over a
  `.reef-code-lit` band).
- **A picture expands in a pop-up shared with a book** (C166, `reef_draw::web::zoom`). A
  criterion's thumbnail carries `data-reef-zoom` as `accept::evidence_items` draws it, and still
  links its file with `target="_blank"`. A picture in a node's text is marked as it is mounted
  (`zoom::mount_all`), since mdbook draws a node page's body itself: an `img` with no link around
  it whose URL ends `attachments/<id>/<name>` with an image's name (`zoom::is_picture`), as the
  app serves them and a book keeps them. `dom::mount_attachments` mounts it beside the casts'
  players, in the sidebar's effect and as each criterion's evidence mounts, and reef-view does
  on a book's page and in `show_side`. The first mount puts one click and one keydown listener
  on the window, in the capture phase, marking `<html>` so a page wires them once: they run
  before Dioxus's handlers on its root, the view's keys and mdbook's. A plain click of the main
  button on a marked picture opens `zoom::popup` in `body`, or in the element shown full screen,
  focusing its close button. While it is open, a click anywhere but its picture closes it, Tab
  stays on the button, and no key reaches the page, so Escape closes the pop-up alone and gives
  the focus back to what had it.
- **A queue entry's click shows its node** (C144, `queue.rs`). The panel sits beside the
  canvas, outside it, so it can't reach the canvas's `View`. A click on an entry, or Enter on
  a focused one, puts the entry's node in `Queue::shown` instead. The plan page's canvas
  follows it in an effect, takes it with `Queue::take_shown` and runs `View::goto`, as a docs
  link does. That opens the groups hiding the node, selects it and centres the camera on it,
  or only selects it while the docs or the timeline fill the main area. A fence's canvas in the
  docs finds the same `Queue` but has no `Panes`, so it leaves it be, and an entry of another
  plan shows nothing. The grip and the × stop their clicks from reaching the entry. A press on
  the grip, or a drag let go, fires its click on the grip, which holds the pointer. The ×
  stops Enter too, so the key presses the button rather than showing the node.
- **The bar's search is a field and a pop-over** (C173, `search.rs`). `use_search` keeps what is
  typed, whether it is open, its mode, its scope and its filters as signals that `PlanPage`
  shares between them.
  - **The field sits in the bar.** The bar scrolls sideways and would clip the pop-over, so
    `SearchPanel` is drawn in the stage instead, over a backdrop whose click closes it.
  - **Its resource calls `calls::search` or `calls::grep`.** These are POSTs, since a
    `SearchQuery` or `GrepQuery` is the body, and each calls `Service::search` or
    `Service::grep` as the caller. The resource reads `ProjectChanges::index`, which counts every
    kind of change the knowledge index reads, in any plan of the project, so a write anywhere
    searches again.
  - **`Opens::of` tells from a hit's link and kind what it opens.** A node's hit, like a queue
    entry, can't reach the canvas's `View`. It sets `NodeAsk`, which the plan page provides, and
    the canvas takes it in an effect, runs `View::goto`, and opens the Decisions tab for a
    decision. A doc's hit sets the sidebar's chapter through `Panes`, and another plan's hit
    pushes that plan's route.
  - **Who and when filters light the canvas** (C183). `Filters` keeps a `CreatedBy:` or
    `CreatedWhen:` as `created` and a `Completed` one as `completed`, each a `WhoWhen`.
    `use_search`'s `lit` resource calls `calls::nodes_worked`, a POST of a `WorkedQuery` in the
    browser's zone, once for each, takes the `added` and the `done` ids and keeps those both
    name. It reads `changes`, so each write lights again. `Board` maps the ids to drawn items,
    a group for any node inside it, on the plan's own canvas alone (`View::panes`), classes the
    svg `reef-sift` and each item `sifted`, and app.rs's theme fades the rest unless the hover's
    `reef-dim` is on. A `…By:` key typed sets `asked`, which reads `calls::plan_authors` for its
    offers, and `dom::day_spans` writes the `…When:` offers with the browser's `Date`.
- **A merged plan's review is a bar button and a stage panel** (C174, `review.rs`).
  - **`use_review` provides `ReviewList` to both.** It holds a resource of `calls::promotions`,
    which calls `Service::promotions` for the open items, and the panel's open signal.
  - **`ReviewButton` draws nothing while no item is open,** unless its panel is, so a plan that
    never merged keeps the bar C165 measured. `ReviewPanel` sits in the stage beside
    `SessionPanel`, and is styled as it is.
  - **The list follows the plan's stream.** `use_changes` provides a fourth counter,
    `PromotionChanges`, for `promotions-changed` and `plan-branched`, which `use_review`'s
    resource reads. An item promoted or left anywhere reads the list again, and a row's own
    Promote or Leave restarts it too.
  - **Each row's buttons call `calls::promote`,** which calls `Service::promote` as the caller,
    and show a refusal in the row. Its link opens the item as a search hit does: a node through
    `NodeAsk`, and a note's or a page's path in the sidebar's docs through `Panes`.
  - **A register chapter lists other plans' promoted entries.** `Service::render_chapter` hands
    `render_runs_with` the project's entries other plans promoted. `NoteChanges` counts
    `registers-changed` too, so `DocsView` reads the book and its chapter again when an entry
    is kept.
- **Notes are pages of the book** (C173, `notes.rs`). `Service::read`, `chapter` and `doc_page`
  take the reader's user.
  - **They lay `note_pages::WithNotes` over the plan's docs.** It reads `notes/<name>.md` as
    reef-render's page of the nearest note of that name, and the book ends with
    `note_pages::append_part`.
  - **The canvas and the docs read again on note changes.** `use_changes` provides a third
    counter, `NoteChanges`, for `notes-changed` and `own-notes-changed`. `DocsView` reads the
    book and its chapter again on it, and `NodeNotes`, the Details tab's list of the notes whose
    links name the node, reads `calls::notes` again on it.
  - **reef-render draws a `note:` link** as an anchor to the note's page with `data-note`.
    `DocsView` opens one as a chapter, and the sidebar opens one in its docs.
- **Done entries hidden from the panel** (C139, `queue.rs`). `use_hide_done` reads the Hide
  done switch from `dom::load(HIDE_DONE_KEY)` in an effect once the page is live, so the
  server's markup draws it off, and `keep_hide_done` stores each flip. `shown_entries` pairs
  each entry with its place in the whole queue and leaves out the done ones while the switch is
  on. The panel numbers each `QueueItem` by that place and hands it the shown entries' order.
  So `Drag::edit`, whose rows are the shown `li`s, and `key_place` work among the shown entries
  alone: a drop lands after the shown entry above it, and an arrow key steps over hidden ones.
  The state badge is CSS alone, a pill whose `--state` fill and `--state-fg` text come from
  `--reef-*`, with `.reef-app-queue` added to the overlays that define those.
- **A node's ended runs and its tests' results are read again when a run on it ends** (C108).
  `TestRuns::ended_on` is the ids of the node's runs that ended, a memo key that changes only
  then, not on each report. The Timeline's `node_timeline` merges `Service::node_test_runs`'s
  ended runs as `Happened::Tested`, at their end; the Tests tab adds `calls::node_test_runs`,
  what the store kept, to the runs held, a held run standing over its kept copy (`node_runs`);
  and the Details tab's criteria read `calls::criterion_results`, each criterion's `test:` to
  its tests' last results, drawn as `CriterionTest`. The run picked is `TestRuns::picked`, so a
  Timeline line or a criterion's result opens the Tests tab at its run.

- **It is signed in to as reef-serve is.** Its whole router, pages, server functions and the
  JSON API, sits under `auth::guard`, and `/app/me` reads the `Caller` the guard found, so the bar
  says whom the server takes the browser for, the name opening a menu of Account, Preferences and
  Sign out (C184), once sign-in is required. A
  browser whose sign-in lapses finds its change stream closed and its calls answered 401, and
  is offered the sign-in page again, which brings it back where it was.
- **It listens where the CLI looks:** `[api] address`, loopback only, over HTTPS, so it takes
  reef-serve's place, and beside it for other hosts where `[api.tls]` says. Only one process can
  open shoal's data directory, so run one or the other. Under `dx serve`, dx names the server's
  address and proxies its own port to it over plain HTTP, the one plain port reef keeps; point
  `[api] url` at `http://` and dx's port to reach it from the CLI.
- **It speaks HTTP/2, over HTTPS on every port.** A plan's page holds three change streams
  open, the plan's, its queue's and its project's, for its runners and its test runs, and over HTTP/1.1 a browser keeps six
  connections to a host across all its tabs, so two tabs leave every other call waiting (C85).
  ALPN offers `h2` first, and a browser carries every tab's streams and calls on one
  connection, up to hyper's 200 streams at once. Browsers speak HTTP/2 only over TLS, which is
  why every port speaks it (C87); a plain-HTTP request is redirected to `https://`.
- **It is served by `api::serve_router`, not `dioxus::serve`,** which would listen on `PORT`
  or 8080. It stops on SIGINT or SIGTERM, ending the change stream first.
- **`embedded` goes to the server build alone,** since dx keeps default features on in the wasm
  build too: `@server --platform server --features embedded`. `tests/tree.rs` checks the wasm
  client's tree holds no shoal, glommio or reef-service.
- **dx passes an exported `RUSTFLAGS` to the wasm build,** where `-Ctarget-cpu=native` leaves
  wasm32 without reference types, so unset it first.

```sh
cd reef-app
env -u RUSTFLAGS dx serve @server --platform server --features embedded     # develop
env -u RUSTFLAGS dx build @server --platform server --features embedded     # build
env -u RUSTFLAGS dx build --release @server --platform server --features embedded   # timed
REEF_CONFIG=reef.toml ../target/dx/reef-app/debug/web/server                 # serve the build
reef --conf reef.toml user add "$USER" && reef --conf reef.toml login --user "$USER"   # once, its first user
cargo +nightly test -p reef-app --features embedded                          # the suite
python check.py                                                              # the browser checks
python check.py --release --only=c33,c35                                     # the diff's timing
```

`tests/app.rs` serves the app's router over shoal in-process and puts plans through the CLI.
`check.py` drives the built server in headless Chromium with Playwright: it starts the server
itself, on a config and data directory of its own under `target/tmp`, reef's own certificate
made under it too, takes that certificate unchecked in every browser context, and stops its
process group at the end. Every server asks its callers to sign in, so the server `dx serve` or
a build starts answers nobody until its first user is added from this host and signed in; the
tests and `check.py` each add a user of their own.
