---
id: central
title: Centralized reef
collapsed: false
nodes:
- id: X1
  kind: spike
  title: Shoal in reef's build and processes
  status: done
  docs:
  - design/architecture.md#shoal-in-the-build
  description:
    why: Shoal's server needs nightly, a patched glommio, `target-cpu=native` and locked memory, while reef is stable and its server is a dx-built Dioxus fullstack binary.
    what: reef runs shoal in-process by default and connects to an external node when one is configured, and no stable or wasm crate pulls in shoal.
    details: Tried in `spikes/x1-shoal`. One Dioxus 0.7.10 fullstack server, built with an `embedded` feature passed to dx's server build alone, picks the mode at start from whether a node's address is set. `node.sh` runs the external node, shoal's node program over the same tables. A restart costs the same in both modes, since shoal is ready in 40 ms. The findings are in the architecture page's *What X1 found*.
  performance:
    labels:
    - In-process
    - External node
    metrics:
    - name: dx serve restart, edit to a round trip, s
      key: dx-restart-s
      unit: s
      before:
      - 1.76
      - 1.74
      - 1.77
      after:
      - 1.76
      - 1.73
      - 1.77
    - name: shoal start to ready, s
      key: shoal-ready-s
      unit: s
      before:
      - 0.04
      - 0.035
      - 0.045
      after: 0.028
    note: Five rounds of `spikes/x1-shoal/restart.sh` a side, on a 32-thread machine with dx 0.7.10 and nightly 1.100, in debug builds without debuginfo. Each round changes a constant in the server's code and is timed to the first round trip answered by the new build. Both sides are the same build with `embedded`; built on stable without it, external-only restarted in 1.49 s (1.29 to 1.52). Shoal's start is the pool's `start` and `ready` in-process, five rounds, and an external node's launch to `SHOAL_NODE_SERVING`, once; a restart of the app doesn't restart an external node.
  acceptance:
  - feature: A scratch Dioxus fullstack server starts standalone shoal and round-trips a row
    status: met
  - feature: The same build connects to an external node when one is configured, and starts shoal in-process when none is
    status: met
  - integration: '`cargo tree` of the stable workspace and of the wasm client shows no shoal'
    status: met
  - perf: A `dx serve` restart with shoal inside is timed
    status: met
    metric: dx-restart-s
- id: X2
  kind: spike
  title: reef's rows in shoal, priced
  status: done
  docs:
  - design/store.md#rows-and-versions
  description:
    why: With no client scans or transactions on shoal's `ScanSupport` branch, nobody knows how reef lists plans, stops two writers clobbering a node, or imports a plan atomically.
    what: 'The layout is chosen and tried: listing partitions, each spec as one JSON field, versions by conditional write under a per-plan lock, revisions behind the plan''s own row. The 202-node plan loads in 0.29 ms.'
    details: Tried in `spikes/x2-rows`, which imports the example book into an in-process pool, reads it back as the book's graph, and times it. Each command starts its own pool, so a run killed midway is followed by one that opens what it left on disk. The findings are in the store page's *What X2 found*.
  performance:
    labels:
    - Book on disk
    - Shoal
    metrics:
    - name: Load the 202-node plan, ms
      key: plan-load-ms
      unit: ms
      before:
      - 2.311
      - 2.24
      - 2.563
      after:
      - 0.285
      - 0.265
      - 0.297
    - name: Load it with its specs as YAML, ms
      key: plan-load-yaml-ms
      unit: ms
      after:
      - 1.204
      - 1.177
      - 1.289
    - name: Load it cold, in a fresh process, ms
      key: plan-load-cold-ms
      unit: ms
      after:
      - 0.808
      - 0.777
      - 0.881
    - name: Rewrite it as a revision, ms
      key: plan-rewrite-ms
      unit: ms
      after:
      - 2.19
      - 1.948
      - 2.359
    - name: Prune the revision it replaced, ms
      key: plan-prune-ms
      unit: ms
      after:
      - 2.022
      - 1.709
      - 2.413
    - name: Put one node, ms
      key: node-put-ms
      unit: ms
      after:
      - 0.151
      - 0.117
      - 0.192
    note: '`spikes/x2-rows` `bench --rounds 10`: ten timed rounds after three warm-up rounds, on a Ryzen 9 9950X with an NVMe disk (XFS), a two-shard in-process pool with 256 MiB, nightly 1.100, release build. A load from shoal is the plan row''s get, the revision''s get, decoding every spec and `Graph::build`. The book''s is mdbook-reef''s walk, parse and `Graph::build`, without rendering. A cold load is a fresh process''s first, off the archive. A rewrite reads the old versions, reserves the revision, writes its 202 rows in one bundle and flips. A prune lists the old revision''s keys, deletes its 202 rows and clears `retired`. A put reads the plan''s row and writes one node over its version.'
  acceptance:
  - feature: A stale `if_matches` write is refused
    status: met
    test: spikes/x2-rows/tests/rows.rs::stale_put_is_refused
  - feature: An import killed midway leaves the old revision readable
    status: met
    test: spikes/x2-rows/tests/rows.rs::killed_import_keeps_old_revision
  - feature: A put made during an import waits on the plan's lock and is refused as stale, never written and lost
    status: met
    test: spikes/x2-rows/tests/rows.rs::put_during_import_is_refused_not_lost
  - integration: 'The rows read back build the book''s graph: the same nodes, order, groups and specs'
    status: met
    test: spikes/x2-rows/tests/rows.rs::rows_build_the_books_graph
  - perf: The example book's 202-node plan is loaded and timed
    status: met
    metric: plan-load-ms
- id: X3
  kind: spike
  title: Capturing a node's changes
  status: done
  docs:
  - design/code-and-comments.md#capturing-a-nodes-changes
  description:
    why: Commits are squashed regularly, so git can't hold a node's changes, and nobody knows how reef picks out one node's changes while several are worked on at once.
    what: A node's diff runs from its start, carried over what its base branch brought in, to its worktree. Nodes at once get worktrees, and Stop seals the draft git's hooks keep.
    details: Tried in `spikes/x3-capture`. Six rules for the base of a node's diff ran on 13 scratch repos with no remote, worked with real git. Real git hooks ran in two worktrees. Three headless Claude Code 2.1.330 sessions ran at once, one through `claude -w`. The captures were extracted from each local checkout by the CLI, never pushed or fetched. gix runs every step but the snapshot, which stays `git add -A` and `git write-tree`. The findings are in the code-and-comments page's *What X3 found*.
  performance:
    labels:
    - git CLI
    - gix
    metrics:
    - name: Read X2's commit's diff, ms
      key: git-diff-ms
      unit: ms
      before:
      - 2.78
      - 2.64
      - 3.02
      after:
      - 0.99
      - 0.98
      - 1.03
    - name: Capture a node, process start to stored, ms
      key: node-capture-ms
      unit: ms
      before:
      - 11.76
      - 11.56
      - 12.49
      after:
      - 9.77
      - 9.49
      - 10.04
    - name: Snapshot a worktree as a tree, ms
      key: snapshot-ms
      unit: ms
      before:
      - 2.54
      - 2.45
      - 3.22
    note: One sitting on a Ryzen 9 9950X, release build, in a clone of reef on tmpfs with no remote, checked out at X2's commit. The same steps' medians moved 20 to 30% between sittings, so only one sitting's figures compare. A diff is `x3-capture bench` reading X2's commit `31155d8` (16 files, +5886 -20) from its parent, ten timed rounds after three warm-up rounds. The CLI starts a process each round, and gix opens the repo each round. A capture is `x3-capture capture` of X2's commit and one edit, from its process start to a stored revision, over ten runs after three. Its gix side is the hybrid, gix for every step but the snapshot. The snapshot is the clone's 215 files with one edit and one untracked file, through git's CLI with either backend.
  acceptance:
  - feature: Two nodes worked at once in two worktrees each capture only their own changes
    status: met
    test: spikes/x3-capture/tests/capture.rs::parallel_worktrees_capture_their_own
  - feature: A stub hook captures a node when it is marked done, and a squash afterwards loses nothing
    status: met
    test: spikes/x3-capture/tests/capture.rs::squash_loses_nothing
  - feature: The rule is tried on a scratch repo through amend and rebase before a capture
    status: met
    test: spikes/x3-capture/tests/rules.rs::the_matrix_holds
  - feature: A capture reads only the local checkout, with nothing pushed, fetched or read from a remote
    status: met
    test: spikes/x3-capture/tests/capture.rs::a_dead_remote_is_never_touched
  - integration: The hybrid, gix for every step but the snapshot, takes every case's capture exactly as git's CLI does
    status: met
    test: spikes/x3-capture/tests/rules.rs::hybrid_agrees_on_every_case
  - perf: A capture is timed through the CLI and through gix
    status: met
    metric: node-capture-ms
- id: X4
  kind: spike
  title: The terminal feed loop, tried
  status: done
  docs:
  - design/feed-loop.md#the-terminal-loop
  description:
    why: 'None of it was proven: a Stop hook keeping Claude going, Claude entering plan mode itself, MCP tools in plan mode, or clearing context between nodes when no hook can.'
    what: Claude plans each node in plan mode by itself, and read-only tools work there. The hook acts once per finished node, and typing `/clear` into the session's own zellij or tmux pane starts each node fresh.
    details: 'Tried in `spikes/x4-loop`: a stub reef MCP server built with rmcp 3.11, and stub hooks, fed eight nodes in three sessions of Claude Code 2.1.329 (Opus 5.5, auto mode). One ran inside zellij and two in plain tmux, with a stand-in user answering and approving through tmux. The timelines are in `spikes/x4-loop/runs/`, and the findings are in the feed-loop page''s *What X4 found*.'
  performance:
    labels:
    - Not cleared
    - Cleared
    metrics:
    - name: Context the next node starts with, ktok
      key: context-carried-ktok
      unit: ktok
      before:
      - 57.0
      - 49.1
      - 57.2
      after:
      - 44.2
      - 44.1
      - 44.2
    - name: Context a node adds, from its claim to its end, ktok
      key: context-per-node-ktok
      unit: ktok
      after:
      - 12.8
      - 7.5
      - 21.7
    - name: Stop to the next node's next_task, injected, s
      key: inject-next-s
      unit: s
      after:
      - 14.2
      - 13.3
      - 15.1
    note: 'From the status line''s `current_usage` (input, cache writes and cache reads) in `spikes/x4-loop`''s runs, with Claude Code 2.1.329, Opus 5.5 at xhigh effort and a 1M window. A fresh session is at 44.0k before its first tool call. The next node''s context covers three transitions: A''s injected `/clear` in zellij, A''s typed `/clear` and "next", and B''s injected `/clear` in tmux. *Not cleared* is the node''s end, which is what the next node starts from without a clear; in run C it started 0.5k above. *Cleared* is the first figure after the clear. A node''s own context runs from the first figure after next_task to the last before the next node, over the six nodes with no clear mid-node. Stop to next_task is one transition in zellij and one in tmux. 8 s of it is the injector waiting for a turn that `initialUserMessage` never starts.'
  acceptance:
  - feature: Blocking starts the next node only after the current one is done, and never twice under `stop_hook_active`
    status: met
    test: spikes/x4-loop/src/hook.rs::tests::never_acts_twice_for_one_node
  - feature: Plan mode, AskUserQuestion and ExitPlanMode approval all work in the terminal
    status: met
  - feature: The finding records which reef tools plan mode allows
    status: met
  - feature: Each node starts with a cleared context, reef typing `/clear` into the user's own zellij pane
    status: met
  - feature: 'A way with no multiplexer clears between nodes: the user types `/clear` and one word'
    status: met
  - perf: A node starts with a fresh session's context (44.0k), not what the last node left
    metric: context-carried-ktok
    at-most: 45.0
- id: X6
  kind: spike
  title: reef-view inside Dioxus 0.7
  status: done
  docs:
  - design/app.md#the-viewer-inside-the-app
  description:
    why: reef pins wasm-bindgen 0.2.130 with its own wasm-bindgen-cli while dx brings its own, and reef-view starts itself from a script tag. Nobody knows if one app can hold both.
    what: reef-app links reef-view into its wasm, the page-load start off, and draws through `mount(element, payload, view)`. Its handle swaps payloads live. Both builds bind with wasm-bindgen 0.2.130.
    details: Tried in `spikes/x6-view`, a Dioxus 0.7.10 fullstack app. Its server reads a book into the viewer's payload and serves the book's rendered pages, and its client mounts reef-view and swaps payloads. `check.py` drives it in headless Chromium. reef-view gained `mount`, a `Handle` that swaps payloads, and the default `autostart` feature. The findings are in the app page's *What X6 found*.
  performance:
    labels:
    - Without reef-view
    - With reef-view
    metrics:
    - name: The app's client wasm, KiB
      key: app-wasm-kib
      unit: KiB
      before: 2446.5
      after: 2925.5
    - name: The same, gzipped, KiB
      key: app-wasm-gz-kib
      unit: KiB
      before: 657.5
      after: 831.5
    note: The `_bg.wasm` of `spikes/x6-view`'s client from `dx build --release`, one build a side, with dx 0.7.10, its wasm-opt `-Oz` (binaryen 129) and nightly 1.100. *Without* is the same app with reef-view taken out and its `draw` stubbed. Gzipped with `gzip -9`. For comparison, `reef.js` loaded beside the app instead is 815.9 KiB, 305.6 KiB gzipped.
  acceptance:
  - feature: A minimal Dioxus 0.7 app draws the example book's plan through `mount`
    status: met
    test: spikes/x6-view/check.py
  - feature: Saved view state, *Read here* doc fetches and the sidebar all work inside it
    status: met
    test: spikes/x6-view/check.py
  - feature: A second payload redraws without a reload
    status: met
    test: spikes/x6-view/check.py
  - integration: '`dx build` and `cargo xtask wasm` agree on one wasm-bindgen version, or the finding says which pin moves'
    status: met
- id: C66
  kind: issue
  title: A double-click opens a collapsed group in reef-view
  status: done
  description:
    why: reef-view takes the pointer on a press, so the browser sends the double-click to the diagram's SVG, and a double-click on a collapsed group finds no box and does nothing.
    what: A double-click on a collapsed group opens it in the static mode's viewer, as it does in reef-app's canvas.
    details: Found while building C55, whose canvas opens the box the double-click's press landed on. The viewer now keeps what its last press landed on and opens that, if it is a collapsed group still drawn. A double-click on a toggle still does nothing more, since each press toggled it. reef.js is rebuilt from it. On the example book's plan page, with every group collapsed, a double-click on the first collapsed group drew 43 boxes and then 43 with the old bundle, and 43 and then 49 with the new one, in headless Chromium. `check.py`'s step 9 does the same through `mount`, and a double-click on a toggle leaves 43.
  acceptance:
  - feature: A double-click on a collapsed group in the example book opens it
    status: met
    test: spikes/x6-view/check.py
- id: C100
  kind: feature
  title: A node's menu on the canvas
  status: done
  needs:
  - C25
  - C55
  docs:
  - design/app.md#the-node-menu
  description:
    why: Queuing a node, setting its status or opening one of its tabs means selecting it and working through the sidebar, and a right-click on a box opens the browser's own menu.
    what: Right-clicking a box or group on a plan's canvas opens a menu that queues it first or last or takes it off, sets its status, opens its sidebar at a tab, and copies its id.
    details: |
      `central/reef-app/src/canvas/menu.rs`: `NodeMenu`, opened by `View::menu`. The SVG now keeps
      what a non-primary press landed on as its `last_hit` too, and its `oncontextmenu` opens the menu
      for a box, group frame or group head (`Hit::Item` or `Hit::Toggle`), preventing the browser's
      menu; a right-click on nothing leaves the browser's alone. The menu is HTML beside `ChartTip`,
      placed as it is and kept inside the view, so the boxes' markup and `tests/diagram.rs`'s parity
      are unchanged. A fixed backdrop under it closes it on the next press, wheel or right-click, so a
      press outside never selects or pans; Escape closes it from the menu or the canvas, before the
      canvas's Escape deselects, and closing gives the view the keyboard back.

      Its items: Queue first, Queue last (`QueueEdit::Add` at `Top`/`Bottom`) and, for a queued node,
      Off the queue, through the page's `Queue` as the sidebar's buttons are; a status chip each for
      to do, in progress, blocked and done, the node's own marked, none for a group; a button for each
      sidebar tab (`Tab::ALL`), which selects the node at that tab; and Copy id, through `dom::copy`
      (`navigator.clipboard`, with web-sys's `Navigator` and `Clipboard` features), which says so
      where the page has no clipboard. A status pick stays open until it is answered and says why
      where it wrote nothing.

      `calls::set_status` (`POST /app/status`) reads the plan, refuses a group (`StatusSet::Group`)
      and a node the plan lacks, writes nothing for a status the node has (`Unchanged`), and otherwise
      puts the node back over the version it read with the new status, as `reef status` does,
      answering `Applied`, `Stale` or `Refused`. `tests/app.rs::a_status_is_set_over_the_version_read`
      covers it. `check.py::c100_the_node_menu` right-clicks W1 to queue it last, then first, then
      off, checking the panel and `reef queue ls` each time; finds G1's head offering the queue and no
      status; closes a menu with Escape and with a press on another box, which selects nothing; blocks
      L1 and sets it back to do, read through `reef node get`; opens W2's Comments tab; and reads L1's
      id back from the clipboard.
  acceptance:
  - feature: Right-clicking a node opens its menu in place of the browser's, and Queue first or Queue last puts it at that end of the plan's queue, `reef queue ls` agreeing
    status: met
    test: central/reef-app/check.py::c100_the_node_menu
  - feature: The menu takes a queued node off the queue, and offers that only for a queued node
    status: met
    test: central/reef-app/check.py::c100_the_node_menu
  - feature: The menu sets a node's status, and a group's menu offers no status
    status: met
    test: central/reef-app/check.py::c100_the_node_menu
  - integration: A status set through the app is written over the version read, an unchanged one writes nothing, and a group's is refused
    status: met
    test: central/reef-app/tests/app.rs::a_status_is_set_over_the_version_read
  - feature: The menu opens the node's sidebar at the tab picked, and copies the node's id
    status: met
    test: central/reef-app/check.py::c100_the_node_menu
  - feature: Escape, or a press outside the menu, closes it and selects nothing
    status: met
    test: central/reef-app/check.py::c100_the_node_menu
- id: C101
  kind: feature
  title: A semantic Changes view
  status: done
  needs:
  - C33
  - C35
  docs:
  - design/app.md#the-semantic-changes-view
  description:
    why: The Changes tab shows a revision a file at a time as git's hunks, so reviewing it means opening every file and working out which type or function each hunk changes.
    what: The Changes tab groups each file's changes by struct, enum or trait with its methods, then loose functions, each tagged new, changed or removed, with a toggle back to the classic view.
    details: |
      **Outlined when captured.** `crates/reef/src/outline/`: `outline_files` runs in
      `capture::take` right after `Checkout::diff`, which stays equal to git's oracle, reading each
      side's blob through `Checkout::blob`. A `Grammar` a language (`rust.rs`, through
      tree-sitter 0.27.2 and tree-sitter-rust 0.24.2, pinned) walks a side's tree into items:
      structs, enums, unions and traits, impl blocks owned by their type's last name with the trait
      they implement, their members, inline modules owning their loose items, and loose fns,
      consts, statics, types and macros, each starting at the attributes and comments written above
      it. Items are matched across sides by owner, kind, name, trait and occurrence; one on a side
      alone is new or removed if it holds a changed line. A side with a syntax error, a binary,
      symlinked, non-UTF-8 or over-1-MiB side, or more than 500 changed items leaves the file
      without an outline.

      **Kept as JSON.** `reef_api::outline` holds `Outline`, `Item`, `Owner` and `Span`, and the
      pure `attribute` (each line to its deepest item, a blank change to the change beside it),
      `groups` (by owner, a type's tag its definition's) and `segments`. `FileDiff` and
      `FileSummary` gain a serde-defaulted `outline`, so rows needed no schema change; the store's
      `file_row` drops it with a too-large file's hunks. The capture recounts its kept items with
      `attribute` over them alone, as the app draws them.

      **The view.** `central/reef-app/src/side/outline.rs`: `OutlineFile` lists a file's groups
      from the revision's listing and fetches its hunks once one opens; `OutlineView` draws each
      open group's members with their own runs of lines through `diff::hunk_table`, which the
      classic `Diff` now shares, so threads and the comment box work alike, and a thread on a line
      no item holds keeps the "Other lines" group. "Show in diff" opens the group holding its line,
      once (`Review.applied`). `View::diff_mode` holds the Semantic/Classic toggle at the tab's top
      right, kept in localStorage. `check.py`'s C33, C35, C36 and C56 pick Classic first.
  performance:
    labels:
    - Diff alone
    - Diff and outline
    metrics:
    - name: C100's diff read for a capture, ms
      key: capture-diff-ms
      unit: ms
      before:
      - 1.214
      - 1.21
      - 1.234
      after:
      - 19.738
      - 19.667
      - 19.847
    note: '`cargo run --release -p reef --example diff_bench -- --commit b51a32b --rounds 20` on this machine: C100''s commit from its parent, 13 files +788 −22, of which 7 Rust files outline into 22 items, the checkout open, 3 warm-up rounds then 20 timed. Medians with the lowest and highest. Outlining alone took 18.4 ms (18.3–18.6).'
  acceptance:
  - unit: A Rust file's outline names each changed item with its owner, trait and lines, glues its attributes and comments, and is left out when either side doesn't parse
    status: met
    test: crates/reef/src/outline/mod.rs::tests::edits_outline_by_their_items
  - unit: A line goes to its deepest item, a blank line to the change beside it, and a type's group takes its definition's tag
    status: met
    test: crates/reef-api/src/outline.rs::tests::lines_go_to_their_deepest_item
  - integration: A capture keeps each Rust file's outline with the file and its summary, and a file too large to keep has none
    status: met
    test: central/reef-service/tests/cli.rs::a_capture_outlines_its_rust_files
  - integration: An outlined file draws its groups, kinds, tags and counts, each member with only its own lines, and every thread on its lines once
    status: met
    test: central/reef-app/tests/outline.rs::an_open_group_draws_its_members_lines
  - feature: The Changes tab opens in the semantic view, each Rust file's changes grouped by type and loose function and tagged, and a group opens to lines that take comments
    status: met
    test: central/reef-app/check.py::c101_semantic_changes
  - feature: A toggle at the tab's top right switches to the classic view and back, kept across nodes and reloads
    status: met
    test: central/reef-app/check.py::c101_semantic_changes
  - perf: Reading C100's commit's diff and outlining it, as a capture does, takes at most 50 ms
    metric: capture-diff-ms
    at-most: 50.0
- id: M14
  kind: milestone
  title: Clients that keep up
  docs:
  - ../../docs/src/central/using/updates.md
  nodes:
  - id: C116
    kind: feature
    title: A static reef in every release
    status: done
    needs:
    - C115
    description:
      why: A release's `bin/reef` is a glibc build nobody downloads, and no `reef` binary knows which commit it was built from, so nothing can tell an old client from a new one.
      what: Every release ships a static musl `reef` for plain x86-64, stamped with its commit and that commit's time, which `reef version` prints.
      details: |
        - **The stamp** (`reef_api::Build`, `reef::update::BUILD`): `REEF_COMMIT` and
          `REEF_COMMITTED` (unix seconds) read with `option_env!`, and the target from
          `std::env::consts` and `cfg!(target_env)`. `reef version [--json]` prints it before any
          config is read.
        - **The build** (`reefadm::compile`): the stable build splits in two. reefadm stays a plain
          glibc build; `reef` builds for `x86_64-unknown-linux-musl` with the stamp and
          `CARGO_PROFILE_RELEASE_STRIP=symbols`. The commit's time is probed where reef's checkout
          is fetched (`git show -s --format=%ct`).
        - **The toolchain**: `musl-gcc` from `musl-tools` (ring and tree-sitter compile C), and the
          musl target added to stable.
    acceptance:
    - unit: An unstamped build prints `(not stamped)`, and a stamped one its commit and date, as text and as JSON
      status: met
      test: crates/reef/src/update.rs::tests::a_build_prints_its_stamp_or_its_lack; crates/reef-api/src/build.rs::tests::a_stamp_needs_the_commit_and_its_time
    - unit: reefadm builds reefadm for glibc and reef for musl with the stamp and the strip, and installs `bin/reef` from the musl target
      status: met
      test: crates/reefadm/src/compile.rs::tests::the_central_builds_take_the_class_in_a_directory_of_its_own; crates/reefadm/tests/steps.rs::a_team_server_deploys_on_a_fresh_host
    - unit: A host without musl-gcc or stable's musl target gets them, and a ready host installs nothing
      status: met
      test: crates/reefadm/src/toolchain.rs::tests::a_ready_host_installs_nothing; crates/reefadm/src/toolchain.rs::tests::a_bare_host_gets_everything_after_asking
    - feature: A musl build here is static and `reef version --json` prints its stamp
      status: met
      test: 'by hand: REEF_COMMIT=dc5e68c… REEF_COMMITTED=1795809468 CARGO_PROFILE_RELEASE_STRIP=symbols cargo +stable build --release --locked --target x86_64-unknown-linux-musl -p reef built in 24 s; file says static-pie linked, stripped, ldd says statically linked, and reef version --json printed the commit and time; that binary read europa''s project over HTTPS'
  - id: C117
    kind: feature
    title: Central reef serves its client
    status: done
    needs:
    - C116
    description:
      why: A new machine has to build `reef` from source to reach central reef, and a client can't tell whether the server it calls has a newer one.
      what: Central reef serves the stamped `reef` from its release, and its build, to anyone, and names that build in a header on every API response.
      details: |
        - **Finding it** (`reef_service::served::Served::find`, beside shoal's `client.rs`):
          `[client] reef`, else `bin/reef` beside the running release's, asked `version --json` once
          with a timeout and kept only if stamped. Otherwise it keeps why (`NoClient`), which
          reef-serve and reef-app print as they start, with the build they serve when they do.
        - **Routes**: `GET /api/v1/client` answers the `Build`, `GET /api/v1/client/reef` the bytes.
          Both answer without a token, so a machine can fetch it before signing in.
        - **The header**: `reef-client: <commit> <committed>` on every API response, when a client
          is served.
        - **Config**: a `[client]` table, `reef` for the service, `update` for the CLI, since the two
          may share one file.
    acceptance:
    - integration: A service given a stamped client serves its build and its bytes, and names it in a header on API responses
      status: met
      test: central/reef-service/tests/sign_in.rs::memory::the_served_client_is_its_build_its_bytes_and_a_header
    - integration: Both client routes answer without a token on a server that requires sign-in
      status: met
      test: central/reef-service/tests/sign_in.rs::memory::the_client_routes_answer_without_a_token
    - integration: With no client, the route says not found and responses carry no header
      status: met
      test: central/reef-service/tests/sign_in.rs::memory::with_no_client_the_route_says_not_found
    - unit: An unstamped build is refused as the served client
      status: met
      test: central/reef-service/src/served.rs::tests::only_a_stamped_client_is_served
  - id: C118
    kind: feature
    title: reef updates itself
    status: done
    needs:
    - C117
    description:
      why: After central reef is upgraded every user must reinstall `reef` by hand, and an old one only finds out through a missing route.
      what: A stamped `reef` that sees its server serve a newer build replaces itself in the background, and `reef update` does it by hand, a reefadm release's own copy left to reefadm.
      details: |
        - **Noticing** (`update::Watch`): `Client::send_as` reads `reef-client` off every answer. A
          stamped build older than it, with `[client] update` on, a binary reef may replace and no
          install of that commit failed within the hour, spawns `reef update --auto` once a process
          (an `AtomicBool`), in its own process group, `--conf` and `--credentials` passed on, its
          stderr `update.log`, and a thread reaps it so a long-lived `reef mcp` leaves no zombie.
        - **`reef update [--check] [--force]`**: newer only by commit time; an older build, or the
          same, with `--force`; an unstamped build by hand always. Hidden `--auto` is quiet and
          newer-only, takes `update.lock` with `File::try_lock`, and keeps `update.toml` so a failed
          commit waits an hour. Hidden `--into PATH` aims it at another file, for the tests.
        - **An old server**: `GET /api/v1/client` answering 404, 401, or 200 with no JSON (reef-app's
          page) is no client.
        - **Installing** (`update::install`): streamed with `Response::chunk()` to
          `.reef-update-<pid>` beside the target, its length checked, chmod 0755 and fsync, run with
          `version --json` to check its commit, then renamed over the target, a link followed. Any
          failure removes the new file. A run that hits `ETXTBSY` (a fork elsewhere holding the
          file just written) is tried again, here and in C117's `Served::read`, whose test hit it.
        - **A reefadm release's own `reef`** (`may_replace`): `releases/<name>/bin/reef` with
          `release.toml` beside `bin`, through any link, is refused, saying to run `reefadm upgrade`.
        - **Replaced while running**: `update::own_exe` strips Linux's ` (deleted)`; the updater's,
          the follower's and the injector's spawns use it.
        - **The skill**: SessionStart adds to its context, when the repo's `.claude/skills/reef`
          isn't the one this binary writes (`skill::stale`), to suggest `reef claude install`.

        **Tried live** (2026-11-27): `reefadm --host` deployed a temp commit of this tree to an
        ubuntu:26.04 LXD container, whose reef-app said it hands out its release's `reef`. A second
        container fetched it with curl and no token, signed in, and ran it. After `reefadm upgrade`
        to a later commit, its next `reef whoami` updated it in the background within a second
        (`update.log`). A copy with `[client] update = false` and an unstamped build stayed put,
        and the unstamped one updated by `reef update` by hand. The server's previous release's
        `reef` stayed put and `reef update` there said to use `reefadm upgrade`. A `reef mcp`
        running across a swap (`/proc` naming its binary ` (deleted)`) still answered, and under
        strace spawned its updater from the stripped path.
    acceptance:
    - unit: Builds order by commit time, stamped or not, older, equal and newer
      status: met
      test: crates/reef/src/update.rs::tests::builds_order_by_their_commits_time
    - unit: The header reads as a commit and its time, and anything else as nothing
      status: met
      test: crates/reef/src/update.rs::tests::the_header_reads_as_a_commit_and_its_time; crates/reef-api/src/build.rs::tests::a_stamp_needs_the_commit_and_its_time
    - unit: A binary in a reefadm release is never replaced
      status: met
      test: crates/reef/src/update.rs::tests::a_releases_own_reef_is_never_replaced
    - unit: A replaced binary's path drops Linux's ` (deleted)`
      status: met
      test: crates/reef/src/update.rs::tests::a_replaced_binary_drops_deleted
    - unit: An install swaps in a binary that says the wanted commit, and refuses one that doesn't, leaving the original
      status: met
      test: crates/reef/src/update.rs::tests::an_install_swaps_in_the_commit_wanted_and_refuses_another
    - integration: '`reef update --force` against a server with a client swaps the target'
      status: met
      test: central/reef-service/tests/cli.rs::update_swaps_a_binary_for_the_served_client; central/reef-service/tests/cli.rs::update_says_when_the_service_hands_out_no_client
    - feature: A stamped reef on another host follows its server's upgrade by itself, and reefadm's own copy, an unstamped build and `update = false` stay put
      status: met
      test: 'by hand: two ubuntu:26.04 LXD containers; reefadm --host deploy then upgrade of c1 to a later temp commit; c2''s curl-fetched reef updated itself on its next whoami (update.log), a copy with update = false, an unstamped build and c1''s previous release''s reef stayed put (sha256 unchanged), and a reef mcp running across a swap answered and spawned its updater from the stripped path under strace'
- id: C138
  kind: feature
  title: A queued node's badge on the canvas
  status: done
  needs:
  - C25
  - C55
  docs:
  - design/app.md#the-queue-panel
  description:
    why: The canvas doesn't show which nodes are queued, so to see where queued work sits in the plan the user reads the queue panel and looks for each entry's box by name.
    what: Each queued node's box on the app's canvas carries a badge with its place in the queue, and the badges follow the queue as it changes.
    details: |
      The badge sits at the box's top right corner, across from the done tick, and shows the
      entry's place in the plan's queue as the panel beside the canvas numbers it (`1`, `2`, ...),
      since the plan's page lists the plan's own queue (C96). Its tooltip says the same in words
      ("2nd in the plan's queue"). A group queued whole (C22) shows the badge on its box when
      collapsed, and on its frame's head when open. A group queued as its members (C131) gives
      each member its own badge.

      `use_queue` shares `QueuePlaces`, a memo of each of the plan's queued nodes' place by id
      over the listing the panel draws, beside the `Queue` it already provides, so the badges
      redraw on the same `queue-changed` the panel follows, with no stream of their own. A press
      on a box's badge lands on its box, as any press on the box does, and a press on a frame's
      badge, drawn outside its head, selects the group rather than collapsing it.

      Only the app draws it. mdbook's static viewer has no queue, so reef-view draws no badge, and
      `tests/diagram.rs` compares the boxes leaving it out.
  acceptance:
  - unit: Each node's place in the queue is found from the queue's entries, a group queued whole marking the group itself
    status: met
    test: central/reef-app/src/queue.rs::tests::a_queued_nodes_place_is_found_from_the_entries
  - feature: A queued node's box shows a badge with its place in the queue, and a node not queued shows none
    status: met
    test: central/reef-app/check.py
  - feature: Queuing, moving or taking off a node, from the panel, the node menu or `reef queue`, moves its badge without a reload
    status: met
    test: central/reef-app/check.py
  - feature: A group queued whole shows its badge on its box when collapsed and on its frame's head when open
    status: met
    test: central/reef-app/check.py
- id: C139
  kind: feature
  title: Done entries hidden from the queue, states as badges
  status: done
  needs:
  - C25
  docs:
  - design/app.md#the-queue-panel
  description:
    why: A queued node stays in the queue panel once it is done, so the work still to do is mixed in with finished entries, and each entry's state is small coloured text that is hard to scan.
    what: A toggle in the queue panel hides done entries as they go done and brings them back when switched off, and each entry's state shows as a badge filled with its state's colour.
    details: |
      **Hide done.** A "Hide done" switch in the panel's head. While it is on, entries whose
      state is done are left out of the list as they go done, a group queued whole among them, and
      the head says how many it hides ("3 done hidden"). It is off at first, so the panel shows
      what it shows now, and the browser keeps it with `dom::store` under `reef:queue-hide-done`,
      as it keeps the sidebar's width. It only hides: the queue keeps the entries, `reef queue ls`
      lists them all, and the × still takes one off.

      Each entry keeps its place in the whole queue, so the panel's numbers, C138's badges and
      `reef queue ls` agree, with a gap where a done entry is hidden. A drag drops after the shown
      entry it lands below, and the arrow keys step over hidden entries, so a move never lands
      between two entries the user can't see.

      **State badges.** `reef-app-queue-state` becomes a pill, as the sidebar's `.reef-badge`
      is, filled with the state's colour from the `--reef-*` variables the canvas uses: ready,
      waiting, in progress, blocked and missing, and done. Its text keeps a readable contrast on
      the fill in the light and dark themes. The entry's `data-state` stays as it is for checks.
  acceptance:
  - unit: Hiding done entries leaves the rest in order at their places in the whole queue, and a move among the shown entries lands after the shown entry it was dropped below
    status: met
    test: central/reef-app/src/queue.rs::tests::hiding_done_keeps_places_and_moves_land_among_the_shown
  - feature: The queue panel's Hide done switch leaves done entries out and says how many it hides, and is kept across a reload
    status: met
    test: central/reef-app/check.py::c139_hide_done_and_state_badges
    evidence:
    - reef-app-queue-hide-done.png
  - feature: A queued node set done while Hide done is on leaves the list without a reload, and comes back when it is set back
    status: met
    test: central/reef-app/check.py::c139_hide_done_and_state_badges
  - feature: Each entry's state shows as a badge filled with its state's colour, readable in the light and dark themes
    status: met
    test: central/reef-app/check.py::c139_hide_done_and_state_badges
    evidence:
    - reef-app-queue-states.png
    - reef-app-queue-states-dark.png
- id: M16
  kind: milestone
  title: A plan's timeline
  description:
    why: The app shows one node's edits at a time, in its sidebar, so what changed across a plan, who changed it and how busy it has been day to day can't be seen without opening node after node.
    what: A plan's page shows a timeline of every change to its nodes, newest first, under a calendar of its activity shaded from blue to bright green by the day or by the hour.
  nodes:
  - id: C140
    kind: feature
    title: A plan's changes, paged
    status: done
    needs:
    - C119
    docs:
    - design/store.md#a-plans-activity
    description:
      why: A plan's activity entries name the nodes each write touched, but no route reads them, so seeing what changed across a plan means reading every node's history in turn.
      what: One route pages a plan's writes newest first, each with when, who, and what it changed of each node and page, and `reef plan log` prints them as `reef node log` prints a node's.
      details: |
        `GET /api/v1/projects/{p}/plans/{plan}/activity`, 200 writes at a time with an `older`
        cursor, as a node's history pages (C88). Each entry is a write's `Activity` row joined with
        the edits its nodes' and pages' histories keep under the same key, so a write that set a
        node done says `status todo → done` there, as `reef node log` says it. A whole-plan write
        is tagged, as History tags it.
    acceptance:
    - integration: A plan's activity pages newest first, 200 at a time, each write naming its author, its nodes and pages, and what it changed of each
      status: met
      test: central/reef-service/tests/common/history_cases.rs::a_plans_activity_pages_newest_first
    - integration: A write that changed two nodes is one entry carrying both nodes' changes
      status: met
      test: central/reef-service/tests/common/history_cases.rs::a_write_of_two_nodes_is_one_entry
    - feature: '`reef plan log` prints a plan''s writes newest first, and the page before with the cursor the page ends naming'
      status: met
      test: central/reef-service/tests/cli.rs::a_plans_log_pages_back
  - id: C141
    kind: feature
    title: A plan's timeline in the app
    status: done
    needs:
    - C140
    - C124
    docs:
    - design/app.md#a-plans-timeline
    description:
      why: The app has no view of a plan's changes together, so what moved in a plan today, and who moved it, means opening each node's History tab.
      what: The plan page's main area can show a timeline of the plan's writes beside Graph and Docs, newest first, each naming who changed which nodes and how, and it updates as the plan changes.
      details: |
        A third switch, Timeline, in the plan bar beside Graph and Docs (`Main::Timeline` in
        `central/reef-app/src/panes.rs`), kept per plan as the other panes' choices are, drawn by
        `MainTimeline` (`central/reef-app/src/activity.rs`) over `calls::plan_activity`.

        A line per write: when, relative and exact on hover as the explorer's times are, who, an
        import's tag, then each node it changed, its id, the version it left, its title and what
        changed, and each page it edited. A node it took to done carries the done badge. A node's
        id selects it on the graph with its sidebar open, as a `node:` link from the docs does, and
        a page opens in the sidebar's docs, beside the timeline.

        200 at a time, "Older changes" reading 200 more, from the newest each time as History
        does, so a change while older ones are shown leaves no gap. Read again on each change to
        the plan.
    acceptance:
    - feature: The plan bar's Timeline switch shows the plan's writes newest first, each with when, who and what it changed of each node, and is kept across a reload
      status: met
      test: central/reef-app/check.py::c141_the_timeline_shows_the_plans_writes
    - feature: A node changed from the terminal shows at the top of an open timeline without a reload
      status: met
      test: central/reef-app/check.py::c141_a_write_from_the_terminal_shows_live
    - feature: A node's id on the timeline selects it on the graph with its sidebar open
      status: met
      test: central/reef-app/check.py::c141_a_node_id_selects_it_on_the_graph
    - feature: Older changes reads the 200 writes before, with no gap or repeat
      status: met
      test: central/reef-app/check.py::c141_older_changes_page_back
  - id: C142
    kind: feature
    title: The activity calendar
    status: done
    needs:
    - C141
    docs:
    - design/app.md#a-plans-activity-calendar
    description:
      why: The timeline lists writes one by one, so how busy a plan has been from day to day, and when in the day its work happens, can't be seen at a glance.
      what: The timeline opens on a calendar of the plan's activity, a cell a day over the last year, shaded from blue to bright green as more nodes change, with a toggle to show it by the hour.
      details: |
        **By day**, as GitHub's contribution graph: a column a week and a row a weekday over the
        last 53 weeks, the months named above. **By hour**, the Days | Hours toggle: a column a
        day and a row an hour of the day over the last 28 days, so when in the day work happens
        shows. The browser keeps the toggle's choice, one for every plan.

        Activity is node changes: each node a write changed counts one, in the viewer's time zone.
        A day with none is an empty cell; the rest shade in five steps from blue to bright green,
        cut at the quartiles of the window's cells with any and at Q3 + 1.5×IQR, so one import's
        day takes the brightest alone and doesn't wash out the rest. A legend reads Less to More,
        and each theme has its own five shades.

        Hovering a cell says its count and its day or hour exactly. Pressing one shows only that
        day's or hour's writes in the timeline below, read on the server within its span
        (`Service::plan_activity_within`), and pressing it again, or All changes, shows them all.

        The counts come from one route, `GET .../activity/counts?by=&tz=&from=&to=`, by day or by
        hour over a window of days in an IANA time zone, counted with jiff's built-in zone
        database. It reads the window's entries a page at a time as `Store::plan_done` does,
        rather than the browser paging through every write. Each cell carries its span, so an hour
        a change of clocks skips spans nothing and one it repeats spans both.
    acceptance:
    - unit: Counting a window's writes by day or by hour in a time zone counts each node a write changed, and puts a write just after local midnight in the new day
      status: met
      test: central/reef-service/src/store/counts.rs::tests::counting_by_day_and_by_hour_in_a_time_zone_counts_node_changes
    - unit: A cell with no changes shades empty, and the rest in five steps from blue to bright green by the window's quartiles
      status: met
      test: central/reef-app/src/calendar.rs::tests::cells_shade_in_five_steps_by_the_windows_quartiles
    - integration: The counts route answers a plan's node changes for each day of a window, and for each hour
      status: met
      test: central/reef-service/tests/common/api_cases.rs::a_plans_activity_counts_are_served
    - feature: The timeline's calendar draws the last year a cell a day, shaded from blue to bright green, with each cell's count on hover
      status: met
      test: central/reef-app/check.py::c142_the_calendar_draws_the_last_year
    - feature: The Hours toggle redraws the calendar a cell an hour over the last 28 days, and is kept across a reload
      status: met
      test: central/reef-app/check.py::c142_the_hours_toggle_is_kept
    - feature: Pressing a cell shows only that day's or hour's writes in the timeline, and pressing it again shows them all
      status: met
      test: central/reef-app/check.py::c142_pressing_a_cell_filters_the_timeline
  - id: C143
    kind: chore
    title: C143 A plan's activity from before C119
    status: done
    needs:
    - C119
    helps:
    - C141
    - C142
    docs:
    - design/store.md#a-plans-activity
    description:
      why: A plan's activity is kept only since C119 landed on 2026-11-28, so its timeline and calendar would start there, and almost none of reef/central's history would show.
      what: A plan's writes from before C119 get activity entries made from its nodes' and pages' histories, so its timeline and calendar reach back to its oldest kept edit.
      details: |
        A write's edit rows share its key across every subject it changed, so the edits under one
        key in a plan's node and page histories make one entry: its time and author, whether it
        wrote the whole plan, its nodes and pages, and the nodes it took to done, told as
        `keep_edits` tells them. Each is kept `if_absent` under that key, so a second run, or a
        write that has an entry already, adds nothing. It reads the histories of the nodes and
        pages the plan has now, so a node removed before C119 is left out.
    acceptance:
    - integration: A plan whose writes before C119 are in its histories answers them in its activity, one entry per write with its author, nodes, pages and the nodes it took to done
      status: met
      test: central/reef-service/tests/common/history_cases.rs::a_plans_writes_before_c119_are_told_from_their_histories
    - integration: Running it again, or over writes that have entries already, adds no entry
      status: met
      test: central/reef-service/tests/common/history_cases.rs::a_second_fill_in_adds_no_entry
- id: C144
  kind: feature
  title: A queue entry's click shows its node
  status: done
  needs:
  - C25
  docs:
  - design/app.md#the-queue-panel
  description:
    why: Clicking an entry in the app's queue panel does nothing, so to read a queued node's sidebar or see where it sits in the plan the user hunts for its box on the canvas by name.
    what: Clicking a queue entry, or pressing Enter on a focused one, selects its node on the canvas, opening any collapsed group hiding it and panning to it, and its sidebar shows the node's tabs.
    details: |
      The canvas already does this for a docs link that names a node: `View::goto` opens the
      groups hiding it, selects it, centres the camera on it and flashes it. The queue panel sits
      outside the canvas, beside it in `PlanPage` and outside the plan's key, so it can't reach the
      canvas's `View` through context. The `Queue` the page provides can carry the node a click
      picked, as a signal, and the canvas runs `goto` on it and puts it back to `None`. Only the
      plan page's own canvas follows it (`view.panes.is_some()`), since a fence drawn in the docs
      panes finds the same `Queue` in context.

      - **What a click is.** A click anywhere on the entry but its grip and its × shows the node.
        A press on the grip that never moved, and a drag let go, show nothing, since the click a
        captured pointer fires lands on the grip and bubbles to the entry. Taking the entry off
        with × shows nothing either.
      - **Enter** on a focused entry does the same, beside the arrow keys, Home, End and Delete it
        answers now.
      - **With the docs in the main area** it is only selected, as a docs link's node is, so the
        docs stay in the diagram's place. With the docs in the sidebar, the node's tabs take their
        place, as `View::select` does now.
      - An entry whose node is missing from the plan selects nothing.
      - The entry is shown as clickable (`cursor: pointer`).

      Marking the entry whose node is selected, in the panel, is left open: the panel would need
      the canvas's selection lifted out to the page.
  acceptance:
  - feature: Clicking a queue entry selects its node on the canvas, opening the collapsed group that hides it and panning to it, and the sidebar shows its tabs
    status: met
    test: central/reef-app/check.py
  - feature: Enter on a focused entry selects its node too, and a press on its grip, a drag of it, or its × selects nothing
    status: met
    test: central/reef-app/check.py
  - feature: With the docs in the main area a click only selects the node, leaving the docs there, and with the docs in the sidebar the node's tabs take their place
    status: met
    test: central/reef-app/check.py
- id: M17
  kind: milestone
  title: Nodes by kind
  docs:
  - design/architecture.md#a-nodes-kind
  description:
    why: A node's kind lives only in its id prefix and its why's wording, so features, issues and optimizations can't be told apart on the canvas, picked out, or listed as shoal's docs list them.
    what: Every node can carry a kind, numbered and named where it is a feature, issue, optimization, spike, question or milestone. The kind is drawn as a scoped badge, filtered from the toolbar, and listed in the plan's registers.
  nodes:
  - id: C145
    kind: feature
    title: A node's kind
    status: done
    docs:
    - design/architecture.md#a-nodes-kind
    description:
      why: A node's kind is told only by its id prefix and the wording of its why, so nothing can draw, filter or list nodes by kind, and a number like shoal's "Item 346" is just text in a title.
      what: A node's `kind` names it a feature, issue, optimization, spike, question or milestone, each with a number and a name, or a refactor, docs, chore or generic node. Check refuses a kind it can't read and a number used twice.
      details: |
        `NodeKind` in reef-model, whose YAML forms, defaults and checks are as the design
        section says. Text lists print the tag. The skill's reference (both skills' assets, then
        `reef skill`), `docs/src/book/nodes.md` and `docs/src/central/projects/nodes.md`
        describe it. The SKILL.md title rule changes: a numbered node's title is its name alone.
    acceptance:
    - unit: '`kind: feature` takes its number from the id''s digits and its name from the title, with a leading id dropped, and `kind: { issue: 346, name: … }` gives both.'
      status: met
      test: crates/reef-model/src/kind.rs::tests (the_short_form_takes_the_ids_number_and_the_titles_name, the_long_form_gives_both)
    - unit: A kind reads back as written, in its short form when its number and name are the defaults, and a node with none writes no `kind`.
      status: met
      test: crates/reef-model/src/kind.rs::tests::a_kind_reads_back_as_written, spec.rs::tests::prints_canonical_yaml
    - unit: An unknown kind, a numbered kind with no number to take, and two nodes of one kind with the same number are each a problem `check` lists.
      status: met
      test: crates/reef-model/src/graph.rs::tests::kinds_are_checked, kind.rs::tests::what_is_not_a_kind_is_refused, crates/reef-render/src/book.rs::tests::a_books_kinds_are_checked
    - integration: A node put with a kind through the CLI and MCP is got back with it, its history names the key in place, and export writes it to the node's frontmatter.
      status: met
      test: central/reef-service/tests/cli.rs::a_kind_is_got_back_logged_in_place_and_exported, tests/mcp.rs::a_kind_put_through_the_tools_is_got_back
    - feature: The skill's reference, the book's nodes page and the central nodes page say what each kind is for and how its number and name are written.
      status: met
      test: crates/reef/assets/skill/reference.md#kind and crates/mdbook-reef/assets/skill/reference.md#kind, docs/src/book/nodes.md#a-nodes-kind, docs/src/central/projects/nodes.md; mdbook build docs
  - id: C146
    kind: feature
    title: A kind's badge
    status: done
    needs:
    - C145
    docs:
    - design/app.md#kinds-on-the-canvas
    description:
      why: Nothing on a box or in the sidebar says what kind of work a node is, so a feature and a bug fix look alike, and the number rides in the title as text.
      what: A node shows its kind as a badge like GitLab's scoped labels, its kind filled in its colour beside its number. It is drawn on its box, on a group's frame and in the sidebar's head, in the app and in a book.
      details: |
        - Drawn in `markup::diagram` and `markup::sidebar` (`crates/reef-draw/src/markup.rs`),
          and mirrored in the app's `NodeBox`, `Frame` (`canvas/diagram.rs`) and `side/mod.rs`.
        - `reef.js` is rebuilt by `cargo xtask wasm`, with new code appended at the end of the
          file, so the old code's panic lines don't shift.
        - It leaves the box's top right free for C138's badge.
    acceptance:
    - unit: The markup's box, frame and sidebar draw a numbered kind in two halves, an unnumbered kind as its name alone, and a generic node with no badge, the box sized to hold it.
      status: met
      test: crates/reef-draw/src/markup.rs::tests::a_kind_draws_as_a_badge
    - integration: The app's canvas draws the same badges as `markup::diagram` (`central/reef-app/tests/diagram.rs`).
      status: met
      test: central/reef-app/tests/diagram.rs::the_plan_draws_kinds_on_boxes_and_frames, every_view_draws_as_reef_view_does
    - feature: Each kind's badge is readable in the light and dark themes, on the canvas and in the sidebar, in the app and in a book.
      status: met
      test: central/reef-app/check.py::c146_a_kinds_badge
      evidence:
      - reef-app-kinds-light.png
      - reef-app-kinds-dark.png
      - reef-app-kind-sidebar-light.png
      - reef-app-kind-sidebar-dark.png
      - reef-book-kinds-light.png
      - reef-book-kinds-coal.png
      - reef-book-kind-sidebar-light.png
      - reef-book-kind-sidebar-coal.png
  - id: C147
    kind: feature
    title: Kind chips mute the rest
    status: done
    needs:
    - C145
    helps:
    - C146
    docs:
    - design/app.md#kinds-on-the-canvas
    description:
      why: The toolbar's chips only hide kinds of acceptance criteria, so finding a plan's issues or optimizations means reading every box.
      what: The toolbar holds one chip per kind the plan has, in the app and in a book. Switching one off mutes that kind's nodes on the canvas so the rest stand out.
      details: |
        - It replaces `AccFilter` (`central/reef-app/src/canvas/toolbar.rs`) and
          `accept::toolbar` in reef-view.
        - It adds a `reef_draw` kind filter modelled on `accept::Filter`.
        - The criteria filter stays reachable from the sidebar's Acceptance chips.
    acceptance:
    - unit: The kind filter toggles, is stored as the shown kinds and reads back, and a stored kind the plan lacks is ignored.
      status: met
      test: crates/reef-draw/src/kinds.rs::tests
    - feature: Switching a kind's chip off mutes its nodes and the arrows between them, with no new layout, and switching it on brings them back.
      status: met
      test: central/reef-app/check.py::c147_kind_chips_mute_the_rest
      evidence:
      - reef-app-kinds-muted.png
    - feature: The chips' state is kept across a reload, and every view on a book's page follows it.
      status: met
      test: central/reef-app/check.py::c147_kind_chips_mute_the_rest
      evidence:
      - reef-book-kinds-muted.png
    - feature: The criteria chips leave the toolbar, and the sidebar's Acceptance chips still hide and show each kind of criteria.
      status: met
      test: central/reef-app/check.py::c147_kind_chips_mute_the_rest
      evidence:
      - reef-app-acc-sidebar-chips.png
  - id: C148
    kind: feature
    title: A plan's registers
    status: done
    needs:
    - C145
    docs:
    - design/architecture.md#a-nodes-kind
    description:
      why: A plan's finished features, fixed issues and taken optimizations are kept only as nodes on the canvas. No page lists them, as shoal's delivered-features, resolved-issues and optimizations pages do.
      what: A ```` ```reef ```` fence naming a kind draws a register of the plan's nodes of that kind, done and open. A plan's docs end with a generated chapter per kind, in the app and in its export.
      details: |
        - The fence is rendered by reef-render, for mdbook-reef and the service's chapters
          alike.
        - `register` with view keys (`root`, `focus`…) is a problem.
        - The registers follow the plan live.
    acceptance:
    - unit: A register fence draws its kind's nodes in number order under its done and open headings, each name a node link and each text the node's `what` or `why`.
      status: met
      test: crates/reef-render/src/registers.rs::tests (a_register_lists_its_kind_done_then_open, an_unnumbered_kind_keeps_plan_order, register_with_view_keys_is_a_problem, an_unknown_register_kind_is_a_problem), crates/reef-render/src/markdown.rs::tests::runs_draw_a_register_from_the_plan
    - integration: A plan's book ends with a Registers part holding a chapter for each kind its nodes have, and a plan page at the same path replaces it.
      status: met
      test: central/reef-service/tests/common/service_cases.rs::a_plans_book_ends_with_its_registers (tests/service.rs, memory and shoal), crates/reef-render/src/registers.rs::tests::with_registers_reads_under_a_page_and_lists_nothing
    - integration: '`reef export plan` writes the registers as pages its SUMMARY lists, and mdbook-reef draws the fence in a static book.'
      status: met
      test: central/reef-service/tests/cli.rs::export_writes_the_registers_its_summary_lists, crates/reef/src/export.rs::tests::registers_are_written_and_listed_last, crates/mdbook-reef/src/plan.rs::tests::a_register_fence_draws_in_a_static_book, central/reef-app/check.py::c148_an_exported_book_draws_the_registers
      evidence:
      - reef-book-registers-light.png
      - reef-book-registers-coal.png
    - feature: The app's Docs pane shows a plan's registers, and a node set done moves to its register's done list without a reload.
      status: met
      test: central/reef-app/check.py::c148_the_docs_end_with_the_registers
      evidence:
      - reef-app-registers-light.png
      - reef-app-registers-dark.png
      - reef-app-registers-moved.png
  - id: C149
    kind: feature
    title: reef/central given kinds
    status: done
    needs:
    - C145
    helps:
    - C146
    - C147
    - C148
    docs:
    - design/architecture.md#a-nodes-kind
    description:
      why: With no kinds on its existing nodes, reef's own plan shows no badges and its registers stay empty, though 116 of its nodes are features, 12 fixes and 6 spikes.
      what: Every node in reef/central carries its kind, numbered from its id. A numbered node's title is its name alone.
      details: |
        The classification, from the 2026-11-28 survey:

        - issues: C58, C62, C63, C66, C67, C68, C74, C80, C82, C85, C114, C129;
        - spikes: X1–X6;
        - optimization: C64;
        - milestones: M1–M17;
        - refactor: C1, C3, C55, C65, C70;
        - docs: C81, C83;
        - chore: C29, C44, C59, C86, C127, C143;
        - generic: the root `central`;
        - every other node, C145–C150 among them: feature.

        Unnumbered kinds keep the id prefix in their titles. A node a session holds is tagged
        once that session ends. It is done by puts, so each node's history shows the change.

        reef/central is held by europa's central reef, and europa's reef-serve and the stamped
        `reef` here drop `kind` until they run C145's commit. So before the first put, the user
        pushes the branch and europa is upgraded (`reefadm --host europa2 -y upgrade`), after which
        the stamped `reef` replaces itself on its next server call.
    acceptance:
    - integration: '`reef check` passes with every node but the root given a kind, and no two nodes of a kind share a number.'
      status: met
      test: reef check
    - feature: '`reef export plan --replace` writes each node''s kind to `plan/`, and the plan''s canvas and registers show them.'
      status: met
      test: reef export plan --replace; mdbook-reef check plan
      evidence:
      - c149-canvas.png
      - c149-register-feature.png
      - c149-register-issue.png
  - id: C150
    kind: feature
    title: Kinds read from numbered titles
    status: done
    optional: true
    needs:
    - C145
    docs:
    - design/architecture.md#a-nodes-kind
    description:
      why: 'A plan taken from shoal''s books carries its numbers only in its titles ("Item 346: …", "O171 …", "F125 …"), so it would be given kinds node by node.'
      what: '`reef node kinds` proposes a kind for each node whose id or title follows shoal''s numbering (Item/I, F, O, X, Q, M), and `--apply` puts them.'
      details: |
        The parsing follows `label_key` in `crates/mdbook-reef/src/import.rs:436`.
    acceptance:
    - unit: '"Item 346: paced reads…", "O171 A node''s syncs…", "F125. Archive reads in runs" and an id like X17 each give their kind, number and name, and a title with no such prefix gives none.'
      status: met
      test: crates/reef-model/src/kind.rs::tests::shoals_numbering_gives_a_kind
    - integration: '`reef node kinds` lists what it would set and changes nothing, and `--apply` puts those kinds, each node''s version moving once.'
      status: met
      test: central/reef-service/tests/cli.rs::kinds_are_listed_then_put_from_numbered_titles
- id: C158
  kind: feature
  title: Scoped queue and comment badges
  status: done
  needs:
  - C138
  docs:
  - design/app.md#the-queue-panel
  description:
    why: A queued box's badge shows its raw place counted over done entries too, so it says nothing of how near the node is to being worked, and the canvas hides which nodes have comments waiting.
    what: A box's badges read like GitLab scoped labels, queue active, next, its place in the loop's order, waiting or blocked, beside comments waiting on Claude and Claude's questions waiting on the user.
    details: |
      The canvas walks the queue in the order the loop takes it. The work in progress reads
      `queue | active` and is finished first; then the first entry the loop could take reads
      `queue | next`, and each taken after it its place (`queue | 3`), counted from the work in
      progress. An entry is taken once it is ready, or once the entries taken before it finish
      every need it waits on, a group need once its members not done are, so a node queued
      ahead of its need comes after it. One waiting on a need the queue doesn't hold reads
      `queue | waiting`, and a blocked one `queue | blocked`, and neither is counted. Done and
      missing entries show nothing. The walk needs the plan's groups, so each canvas works the
      spots out from the page's queue with the graph it draws.

      Beside it, `comments | N` counts the node's open, published threads waiting on Claude, and
      `questions | N`, in an attention colour, counts those whose last word is Claude's, waiting
      on the user. A collapsed group's box counts its members' threads too. Each badge is drawn
      as a GitLab scoped label: the scope white on a filled half, the value on a light half, side
      by side along the box's top edge, right to left.

      Boxes in a rank sit about 25 px apart and three whole badges are wider than the widest box,
      so the first browser run had one box's row covering its neighbour's. A row that would run
      past its box's left edge now draws its comment badges compact, the count alone on the
      scope's colour with the label in its tooltip, and the queue's badge stays whole.
  acceptance:
  - unit: Each queued node's spot is found by walking the queue in the loop's order, in progress as active, the first taken after it as next, the rest by their place, an entry counted once the entries before it finish its needs, and one waiting on a need the queue doesn't hold, or blocked, said so and not counted
    status: met
    test: central/reef-app/src/queue.rs::tests::a_queued_nodes_spot_is_found_from_the_entries
  - unit: A node's open threads are counted as comments waiting on Claude or questions waiting on the user
    status: met
    test: central/reef-app/src/side/threads.rs::tests::a_nodes_threads_are_counted_by_who_they_wait_on
  - unit: A box draws its queue, comments and questions badges as two-tone labels along its top edge, right to left, its comment badges compact when the row is too wide for the box, and a collapsed group counts its members' threads
    status: met
    test: central/reef-app/tests/diagram.rs::a_box_draws_its_comment_badges
  - feature: The queue badge says active, next, a place, waiting or blocked, and follows the queue and a node's start with no reload
    status: met
    test: central/reef-app/check.py
    evidence:
    - reef-app-scoped-badges.png
  - feature: A node's comments badge counts threads waiting on Claude, whole where its box has room and compact where it hasn't, and Claude's reply turns it into a questions badge in another colour
    status: met
    test: central/reef-app/check.py
- id: C160
  kind: issue
  title: The CLI's own-plan tests read attachments
  status: done
  needs:
  - C133
  description:
    why: Since this repo's export holds attachments (C157's and C158's screenshots), two CLI tests that import `plan/` fail at HEAD; `read_tree` reads every file as UTF-8, and the import's answer now says "and N attachments".
    what: '`export_replace_writes_this_plan_back_as_it_was` and `imported_pages_outlive_the_book` pass again over a plan whose export holds attachments, comparing files as bytes and reading the import''s answer as it is now.'
  acceptance:
  - integration: Both tests pass over this repo's own `plan/`, attachments and all
    status: met
    test: central/reef-service/tests/cli.rs::export_replace_writes_this_plan_back_as_it_was, central/reef-service/tests/cli.rs::imported_pages_outlive_the_book
- id: C165
  kind: issue
  title: The plan page's bar stays one row with many plans
  status: done
  docs:
  - design/app.md#the-shell
  description:
    why: With many plans in a project, the plan page's bar grows a row for each line the plan switch's tabs wrap to, and the Sessions button stretches tall and narrow beside them.
    what: The bar stays one row tall however many plans the project has, every plan still reachable from it, and the Sessions button keeps its usual size with its label on one line.
    details: |
      Asked by the user (2026-11-30). In `central/reef-app/src/app.rs`, `.reef-app-bar` is a flex
      row that doesn't wrap, while `.reef-app-plan-switch` wraps its tabs onto as many lines as they
      need, so the bar is as tall as the tabs' lines. The Sessions button (`SessionsButton` in
      `session.rs`, `.reef-app-sessions-toggle`) is a flex item free to shrink with no
      `white-space: nowrap`, so its label, count and "N waiting" wrap a word to a line as the tabs
      take the row's width.

      Settled when planned (2026-12-01): the tabs past the row fold into a **+N** menu, the shown
      plan's tab always in the row (`plan_switch.rs`, its `fold` measured as the row's room
      changes). Even one plan's bar needed about 1,395 px, so below 1500 px the bar drops "signed
      in as" and "follows", narrows the branch picker and tightens its gaps, and past that (900 px)
      it scrolls sideways rather than wrap.
  acceptance:
  - feature: A project with a dozen plans shows its plan page's bar one row tall at 1280 px and at 900 px wide, the same height as with one plan
    status: met
    test: central/reef-app/check.py::c165_the_bar_stays_one_row_with_many_plans
    evidence:
    - reef-app-c165-1280.png
    - reef-app-c165-900.png
  - feature: Every plan of such a project is reachable from the bar, and the one shown is always visible in it
    status: met
    test: central/reef-app/check.py::c165_the_bar_stays_one_row_with_many_plans
    evidence:
    - reef-app-c165-menu.png
  - feature: The Sessions button keeps its label, count and waiting count on one line, at the height of the bar's other controls, however many plans there are
    status: met
    test: central/reef-app/check.py::c165_the_bar_stays_one_row_with_many_plans
    evidence:
    - reef-app-c165-1280.png
- id: C166
  title: A picture expanded in a pop-up
  status: done
  needs:
  - C133
  docs:
  - design/app.md#screenshots-and-casts
  description:
    why: A criterion's screenshot is a thumbnail that opens the picture in a new tab, so seeing it at full size leaves the plan, and the reader gets back by closing that tab.
    what: Clicking a node's picture, a criterion's evidence or one its text shows, expands it in a pop-up over the same tab, in the app and an exported book, and closing it leaves the node as it was.
    details: |
      The pop-up dims the page and shows the picture fitted to the window, never past its own
      size, with its name and a close button. Escape, a click outside the picture or the button
      closes it, and Escape then closes only the pop-up, not the sidebar under it.

      The thumbnail keeps its link to the file, so a middle-click, a modified click or a viewer
      with no script still opens it in a new tab. Only a plain click opens the pop-up. A picture
      in a node's text, drawn inline at the sidebar's width, opens the same way.

      reef-draw's `web` module wires it, as `web::cast::mount_all` mounts casts, so the app's
      sidebar and a book's viewer share one pop-up.
  acceptance:
  - unit: A criterion's picture is drawn as a thumbnail marked for the pop-up, still linking its file.
    status: met
    test: crates/reef-draw/src/accept.rs::tests::evidence_draws_each_screenshot_and_cast
  - feature: In the app, clicking a criterion's evidence thumbnail expands the picture over the same tab, with no new tab, and Escape, a click outside it or its close button closes it, leaving the sidebar open.
    status: met
    test: central/reef-app/check.py::c166_a_criterions_picture_expands_in_a_pop_up
    evidence:
    - reef-app-c166-zoom.png
  - feature: A picture in a node's text expands the same way, in the app and in an exported book's viewer.
    status: met
    test: central/reef-app/check.py::c166_a_picture_in_text_expands_in_the_app_and_a_book
    evidence:
    - reef-app-c166-book.png
- id: M18
  kind: milestone
  title: A project's knowledge
  docs:
  - design/knowledge.md
  description:
    why: What a plan learns, its design choices, findings, gotchas and finished work, is held per plan or in one machine's Claude memory, and nothing searches it but node titles.
    what: Notes, pages and register entries are kept per plan, project and user, promoted when a plan merges, searched by BM25 and grep, and handed to agents as they work.
  nodes:
  - id: X7
    kind: spike
    title: Search over a project's text, priced
    status: done
    docs:
    - design/knowledge.md#the-index
    description:
      why: reef has no text search and shoal no full-text index, so whether an in-house BM25 index or tantivy in reef-serve serves a project's knowledge better is unknown.
      what: An in-house BM25 index chosen over tantivy, ranking within 0.03 MRR of it, its queries 4 to 15 times faster, its updates 40 times faster and no crate added, at 2.5 times tantivy's memory.
      details: Tried in `spikes/x7-search` over reef/central (958 documents) and shoal/scans (10,326), both engines with one analyzer and one BM25, on build, query, update, grep, memory, compile cost and twenty ranked queries; the findings are in [What X7 found](design/knowledge.md#what-x7-found). It set C170's target at 100 ms (`index-build-ms`) and C171's at 0.02 ms (`search-ms`).
    performance:
      labels:
      - tantivy
      - In-house BM25
      metrics:
      - name: Build reef/central's index (958 documents), ms
        key: index-build-ms
        unit: ms
        before:
        - 45.036
        - 43.871
        - 47.648
        after:
        - 35.845
        - 35.656
        - 37.267
      - name: Build shoal/scans' index (10,326 documents), ms
        key: index-build-shoal-ms
        unit: ms
        before:
        - 465.278
        - 459.732
        - 468.441
        after:
        - 392.634
        - 390.357
        - 396.674
      - name: Build shoal's corpus copied ×1, ×4, ×16, ms
        key: index-build-sweep-ms
        unit: ms
        x: documents
        points:
        - - 10326.0
          - 466.582
          - 392.451
        - - 41304.0
          - 1826.189
          - 1592.997
        - - 165216.0
          - 7322.195
          - 6297.533
      - name: A query's p99 over shoal's corpus copied ×1, ×4, ×16, ms
        key: search-sweep-p99-ms
        unit: ms
        x: documents
        points:
        - - 10326.0
          - 0.8838
          - 0.08985
        - - 41304.0
          - 2.824
          - 0.343
        - - 165216.0
          - 10.015
          - 1.403
      - name: shoal's corpus copied ×1, ×4, ×16 in memory, MiB
        key: index-memory-sweep-mib
        unit: MiB
        x: documents
        points:
        - - 10326.0
          - 13.53
          - 34.3
        - - 41304.0
          - 45.812
          - 132.944
        - - 165216.0
          - 175.341
          - 528.28
      - name: A query's p50 over reef/central, ms
        key: search-ms
        unit: ms
        before: 0.1201
        after: 0.007935
      - name: A query's p99 over reef/central, ms
        key: search-p99-ms
        unit: ms
        before: 0.2002
        after: 0.01251
      - name: A query's p50 over shoal/scans, ms
        key: search-shoal-ms
        unit: ms
        before: 0.3929
        after: 0.05553
      - name: A query's p99 over shoal/scans, ms
        key: search-shoal-p99-ms
        unit: ms
        before: 0.8922
        after: 0.08926
      - name: One node replaced until a search finds it, reef/central, ms
        key: index-update-ms
        unit: ms
        before:
        - 1.22
        - 1.209
        - 1.601
        after:
        - 0.03039
        - 0.03005
        - 0.03151
      - name: One grep pattern over reef/central, ms
        key: grep-ms
        unit: ms
        before:
        - 1.867
        - 1.864
        - 1.881
        after:
        - 1.036
        - 1.033
        - 1.039
      - name: One grep pattern over shoal/scans, ms
        key: grep-shoal-ms
        unit: ms
        before:
        - 20.414
        - 20.287
        - 20.473
        after:
        - 11.444
        - 11.379
        - 11.729
      - name: reef/central's index in memory, MiB
        key: index-memory-mib
        unit: MiB
        before: 3.53
        after: 3.61
      - name: shoal/scans' index in memory, MiB
        key: index-memory-shoal-mib
        unit: MiB
        before: 13.544
        after: 34.3
      - name: A cold release build of the spike, s
        key: compile-s
        unit: s
        before:
        - 17.5
        - 17.4
        - 17.5
        after:
        - 4.8
        - 4.7
        - 4.8
      - name: Its release binary, MiB
        key: binary-mib
        unit: MiB
        before: 11.4
        after: 4.14
      - name: MRR@10 over the twenty queries
        key: rank-mrr
        better: higher
        before: 0.442
        after: 0.419
      - name: Queries answered in the top 5, of twenty
        key: rank-hits-5
        better: higher
        before: 11.0
        after: 11.0
      note: '`spikes/x7-search` `bench`: three warm-up rounds, then ten timed, `[median, lo, hi]` over the rounds. A query''s p50 and p99 are pooled over its twenty queries and ten rounds, each the top 10 with their links. Ryzen 9 9950X (16 cores, 32 threads), 59 GiB RAM, release builds by nightly rustc 1.100 with `-C target-cpu=native`, tantivy 0.27.0. Both index with one analyzer (lowercased, frostem''s English Snowball) and score one BM25 (k1 1.2, b 0.75, title, description and body boosted 3, 2 and 1). tantivy runs in RAM, with one writer thread and a 50 MB budget, frequencies without positions, and each hit''s link read from its doc store. Memory is the live heap a build adds, by a counting allocator, with the writer kept; the in-house index keeps its documents'' text for grep. An update replaces one node''s document until a search finds it first. Grep is six patterns (literal, `-i`, regex), each over every line, averaged over the six. The sweep copies shoal''s corpus ×1, ×4 and ×16. Compile is `compile.sh`: three cold release builds of the spike with each engine alone. Ranking is `x7-search rank` over `queries.toml`, written to `runs/rank.md`.'
    acceptance:
    - perf: A whole project's index build is measured on both engines (index-build-ms)
      status: met
      test: spikes/x7-search bench
      metric: index-build-ms
    - perf: A query's p50 and p99 are measured on both engines (search-ms), and grep over the same text (grep-ms)
      status: met
      test: spikes/x7-search bench
      metric: search-ms
    - feature: Twenty queries with known answers are ranked by both engines, each hit's place recorded
      status: met
      test: spikes/x7-search/runs/rank.md
    - feature: The findings and the choice are written in the knowledge page's *What X7 found*
      status: met
      test: design/knowledge.md#what-x7-found
  - id: C167
    kind: feature
    title: A plan's notes
    status: done
    docs:
    - design/knowledge.md#notes
    description:
      why: Gotchas, recipes and findings an agent learns are kept in one machine's Claude memory or a page's prose, so other sessions, users and plans never find them.
      what: A plan keeps notes, each one fact with a name, type, description, body and links, put, read, listed and removed by CLI, MCP tool and route, with history.
    acceptance:
    - unit: A note's YAML reads back as written, and an unknown type, a taken name and a link to a missing node, page or note are each a problem `check` lists
      status: met
      test: crates/reef-model/src/note.rs::a_note_reads_back_as_written, crates/reef-render/src/notes.rs::each_problem_of_a_note_is_its_own
    - integration: A note put through `reef note put` and the MCP tool is got back, listed by type, and its history names who changed what
      status: met
      test: central/reef-service/tests/cli.rs::note_commands_put_get_list_and_log, central/reef-service/tests/mcp.rs::the_note_tools_print_what_note_prints
    - integration: Taking out a page or heading a note links is refused, as for a node's doc link
      status: met
      test: central/reef-service/tests/common/service_cases.rs::notes_are_checked_against_the_plan
    - integration: '`reef export` writes each note to `notes/<name>.md` with its frontmatter, and import reads it back with nothing added'
      status: met
      test: central/reef-service/tests/cli.rs::export_writes_notes_and_import_reads_them_back
  - id: C168
    kind: feature
    title: Project and personal notes
    status: done
    needs:
    - C167
    docs:
    - design/knowledge.md#scopes
    description:
      why: A note lives and dies with its plan, so what one branch learned is lost to the rest, and a user's own working preferences can't follow them between projects.
      what: A note may be kept for the whole project, read under every plan of it, or for one user alone, private to them across every project.
      details: There is no search yet, so criterion 2 is met for reads, listings and histories. Search keeping to the reader's own notes is C171's, whose criterion says a search never returns another user's personal notes.
    acceptance:
    - integration: A project note is listed under each of its plans, and a plan's note of the same name hides it there
      status: met
      test: central/reef-service/tests/common/note_cases.rs::project_notes_are_read_under_every_plan, central/reef-service/tests/common/service_cases.rs::wide_notes_are_judged_from_every_plan
    - integration: A personal note is listed only to its user, in every project, and no other user's read, list or search returns it
      status: met
      test: central/reef-service/tests/common/sign_in_cases.rs::personal_notes_are_their_users_alone, central/reef-service/tests/common/note_cases.rs::a_users_notes_follow_them_and_no_one_else
    - integration: Removing a plan leaves the project's notes, and removing a project removes them
      status: met
      test: central/reef-service/tests/common/note_cases.rs::removing_a_plan_leaves_its_projects_notes_and_removing_the_project_takes_them, central/reef-service/tests/common/remove_cases.rs::a_removed_project_takes_every_row_with_it
  - id: C169
    kind: feature
    title: Project pages
    status: done
    docs:
    - design/knowledge.md#project-pages
    description:
      why: A plan's design pages are its own, so once its branch merges, the design it wrote is out of reach for every later plan unless copied by hand.
      what: A project keeps pages of its own, read under every plan's pages and over the repo's files, and put and listed with `reef page --scope project`.
    acceptance:
    - integration: A plan's page at a path lies over the project's page there, which lies over the repo's file
      status: met
      test: central/reef-service/tests/common/service_cases.rs::project_pages_lie_between_a_plans_pages_and_the_repo
    - integration: A node's doc link to a project page passes check, and taking that page out is refused
      status: met
      test: central/reef-service/tests/common/service_cases.rs::project_pages_are_checked_from_every_plan
    - feature: The Docs pane and export show a project page wherever a plan's summary lists it
      status: met
      test: central/reef-app/check.py::c169_a_project_page_shows_where_a_summary_lists_it, central/reef-service/tests/cli.rs::export_writes_the_project_pages_a_summary_lists
      evidence:
      - reef-app-c169-edited.png
  - id: C170
    kind: feature
    title: A project's knowledge indexed
    status: done
    needs:
    - X7
    - C168
    - C169
    docs:
    - design/knowledge.md#the-index
    description:
      why: Nodes, page sections, design choices, decisions and notes are stored apart, in partitions only their plan's key reaches, with no index to find text across them.
      what: reef-serve keeps an index per project of every plan's nodes, page sections, design-choice bullets, session decisions and notes, and the project's and users', current with every write.
      details: '`reef_service::index` holds X7''s in-house BM25 and the documents it indexes, each under its plan''s, the project''s or a user''s scope. `Service::search` builds a project''s index from the store on its first search, and each write that applies re-reads what it touched into it. It has no front door of its own: C171 adds the CLI, the route and the MCP tool.'
    performance:
      labels:
      - X7's spike
      - reef-serve
      metrics:
      - name: Build reef/central's index on its first search, from an in-process shoal pool, ms
        key: index-build-ms
        unit: ms
        before:
        - 35.845
        - 35.656
        - 37.267
        after:
        - 40.292
        - 39.954
        - 44.689
      - name: Build reef/central's index on its first search, from the in-memory twin, ms
        key: index-build-twin-ms
        unit: ms
        before:
        - 35.845
        - 35.656
        - 37.267
        after:
        - 37.635
        - 37.482
        - 37.873
      - name: Index reef/central's documents already in hand, ms
        key: index-only-ms
        unit: ms
        before:
        - 35.845
        - 35.656
        - 37.267
        after:
        - 34.709
        - 34.613
        - 34.767
      note: 'X7''s side is its spike''s in-house index built from a corpus in hand (958 documents, 20 of them Claude Code memory files standing in for notes), the index alone in every row. reef-serve''s is `central/reef-service/examples/index_bench.rs`, which read reef/central from europa''s central reef (956 documents: 203 nodes, 116 sections, 520 design choices, 117 decisions; europa''s 28da463 keeps no notes or project pages yet), wrote it into a fresh store, and timed three warm-up rounds then ten, as `[median, lo, hi]`. A build is the first `Service::search` of a fresh service over the store: every plan''s nodes, pages and notes, each node''s decisions sixteen at a time, the project''s pages and notes and every user''s own notes read, then indexed. The pool is two shards in process. The index alone is `Bm25::build` of the documents the bench made. Ryzen 9 9950X, release builds by nightly rustc with `-C target-cpu=native`.'
    acceptance:
    - unit: A page is a document a section, and each design-choice bullet one of its own, each named by `path#anchor`
      status: met
      test: central/reef-service/src/index/documents.rs::a_page_is_a_document_a_section_and_a_choice
    - integration: A node put, a page edited and a note removed are seen by the next search with no rebuild
      status: met
      test: central/reef-service/tests/common/knowledge_cases.rs::writes_are_searched_with_no_rebuild
    - integration: The index is built from the store alone, on a project's first search after a start
      status: met
      test: central/reef-service/tests/common/knowledge_cases.rs::the_index_is_built_from_the_store_after_a_start
    - perf: The whole index of reef/central is built within 100 ms, the target X7 set at about 3 times its in-house median of 36 ms (index-build-ms)
      metric: index-build-ms
      at-most: 100.0
  - id: C171
    kind: feature
    title: Ranked search
    status: done
    needs:
    - C170
    docs:
    - design/knowledge.md#search
    description:
      why: Finding what is known about a subject means reading pages and nodes one by one, and the canvas searches ids and titles only.
      what: '`reef search`, an MCP `search` tool and two routes rank a project''s knowledge by BM25, titles over bodies, scoped as a read is and filtered by scope, kind, status and type, each hit led by its link with a snippet.'
      details: X7 chose an in-house BM25 index over tantivy ([What X7 found](design/knowledge.md#what-x7-found)), so there is no tantivy `SnippetGenerator` to lean on. C171 cuts its own snippets from the byte ranges the shared analyzer gives each query term in the hit's description and body (`reef_service::index::snippet`), and scopes and filters hits in `index::query`, so a filter never changes a score. `Service::search` takes the plan searched, or none for every plan, and a `reef_api::SearchQuery`; the routes are `GET …/plans/{plan}/search` and `GET …/projects/{project}/search`.
    performance:
      labels:
      - X7's spike
      - reef-serve
      metrics:
      - name: A query's top 10 from reef/central's index, in process, p50 ms
        key: search-ms
        unit: ms
        before: 0.008
        after: 0.0107
      - name: A query's top 10 from reef/central's index, in process, p99 ms
        key: search-p99-ms
        unit: ms
        before: 0.013
        after: 0.0154
      note: 'X7''s side is its spike''s in-house index, its p50 and p99 pooled over its twenty queries and ten rounds. reef-serve''s is `central/reef-service/examples/index_bench.rs`, which read reef/central from europa''s central reef (958 documents: 203 nodes, 116 sections, 521 design choices, 118 decisions; europa''s 28da463 keeps no notes or project pages yet), built the index from them, and asked X7''s twenty queries (`spikes/x7-search/queries.toml`) of it each round, three warm-up rounds then ten, each query''s `Bm25::search` top 10 timed and the 200 times pooled. The hits with their snippets, as a search makes them, took p50 0.242 and p99 0.433 ms (0.336 and 0.449 before snippets stemmed only the words starting as a query term does), and `Service::search` of the plan, scoped, filtered and snippeted, p50 0.244 and p99 0.434 ms over the twin and 0.358 and 0.556 ms over an in-process shoal pool of two shards. Ryzen 9 9950X, release builds by nightly rustc with `-C target-cpu=native`.'
    acceptance:
    - unit: A term in a title outranks the same term in a body, and inflected forms match, "decisions" finding "decision"
      status: met
      test: central/reef-service/src/index/query.rs::a_title_outranks_a_body_and_inflections_match
    - integration: The CLI and MCP tool print the same hits, each led by `node:C12`, `design/store.md#plans-branches` or `note:<name>`
      status: met
      test: central/reef-service/tests/mcp.rs::the_search_tool_prints_what_search_prints, central/reef-service/tests/cli.rs::search_prints_ranked_hits
    - integration: A plan's search sees its own, its project's and its user's knowledge, `--all-plans` every plan's, and never another user's personal notes
      status: met
      test: central/reef-service/tests/common/knowledge_cases.rs::a_search_is_scoped_as_a_read, central/reef-service/tests/common/sign_in_cases.rs::searches_find_only_their_askers_notes
    - feature: The MCP tool is read-only, so a session in plan mode searches without a prompt
      status: met
      test: central/reef-service/tests/mcp.rs::read_only_tools_say_so_and_writes_say_why_they_fail
    - perf: A query over reef/central answers within 0.02 ms, the index's own top 10 in process, the target X7 set at about 2.5 times its in-house p50 of 0.008 ms (search-ms)
      metric: search-ms
      at-most: 0.02
  - id: C172
    kind: feature
    title: Grep over the knowledge
    status: done
    needs:
    - C170
    docs:
    - design/knowledge.md#search
    description:
      why: An exact name, path or error text is found by pattern, and BM25's tokens drop the punctuation and case such a search needs.
      what: '`reef grep`, an MCP `grep` tool and a route match a regex or literal against the same documents line by line, printed as ripgrep prints, each line led by its link.'
    acceptance:
    - unit: '`-i`, `-F`, `-w` and `-C N` behave as ripgrep''s, and a bad pattern is an error naming where'
      status: met
      test: central/reef-service/src/index/grep.rs::tests
    - integration: 'It takes search''s scopes and filters, and prints `note:schema-pins:3: …` lines'
      status: met
      test: central/reef-service/tests/cli.rs::grep_prints_lines_as_ripgrep
    - feature: The MCP tool is read-only and runs in plan mode without a prompt
      status: met
      test: central/reef-service/tests/mcp.rs::read_only_tools_say_so_and_writes_say_why_they_fail
  - id: C173
    kind: feature
    title: Knowledge in the app
    status: done
    needs:
    - C171
    - C172
    docs:
    - design/knowledge.md#in-the-app
    description:
      why: The app shows no notes, and its only search is the canvas's id-and-title box, so a user can't search the docs, notes or decisions from it.
      what: The Docs pane ends with a Notes part, a node's sidebar lists the notes that link it, a `note:<name>` link opens its note's page in the app and in an exported book, and the plan bar's search, with a grep mode, opens each hit's node, page section or note.
    acceptance:
    - feature: The Notes part lists the plan's, the project's and the user's notes by type, and follows writes without a reload
      status: met
      test: central/reef-app/check.py::c173_the_notes_part_lists_every_scope_and_follows_writes, central/reef-service/tests/common/service_cases.rs::a_plans_book_ends_with_its_notes (tests/service.rs, memory and shoal), central/reef-service/tests/common/sign_in_cases.rs::own_notes_are_told_only_to_their_users_streams, crates/reef-render/src/note_pages.rs::tests
      evidence:
      - reef-app-notes-light.png
      - reef-app-notes-dark.png
      - reef-app-notes-followed.png
    - feature: A node's sidebar lists the notes that link it
      status: met
      test: central/reef-app/check.py::c173_a_nodes_sidebar_lists_its_notes
      evidence:
      - reef-app-node-notes-light.png
      - reef-app-node-notes-dark.png
    - feature: A `note:<name>` link in a node's or a page's text, in the app and in an exported book, opens the note it names
      status: met
      test: central/reef-app/check.py::c173_a_note_link_opens_its_note, central/reef-app/check.py::c173_an_exported_book_opens_note_links, crates/reef-render/src/markdown.rs::tests::note_links_lead_to_their_pages, crates/mdbook-reef/src/notes.rs::tests, central/reef-service/tests/cli.rs::export_writes_the_project_notes_its_plan_links
      evidence:
      - reef-app-note-link-sidebar.png
      - reef-app-note-link-docs.png
      - reef-book-note-light.png
      - reef-book-note-coal.png
    - feature: A search's hit opens its node, page section or note, and the panel follows writes live
      status: met
      test: central/reef-app/check.py::c173_search_hits_open_and_follow_writes
      evidence:
      - reef-app-search-light.png
      - reef-app-search-dark.png
      - reef-app-search-grep.png
  - id: C174
    kind: feature
    title: Promoted on merge
    status: done
    needs:
    - C168
    - C169
    docs:
    - design/knowledge.md#promotion
    description:
      why: When a plan's branch merges, its notes, pages and finished work stay in a plan later plans don't read, and are lost if the plan is removed.
      what: A merge into the project's branch moves notes and pages marked `promote` to the project, over the project's own where the plan's is a fork of it, and lists the rest of its notes, pages, done features and issues to promote or leave.
    acceptance:
    - integration: '`reef plan branch <plan> --merged` onto the project''s branch copies each `promote` note and page to the project, naming the plan and node it came from, kept in history'
      status: met
      test: central/reef-service/tests/common/promotion_cases.rs::a_merge_promotes_flagged_notes_and_pages, central/reef-service/tests/cli.rs::promotion_from_the_command_line
    - integration: The merge leaves a review list, which `reef promote ls` lists and `reef promote` or `--leave` decides an item at a time, a decided item not listed again
      status: met
      test: central/reef-service/tests/common/promotion_cases.rs::a_merge_lists_the_rest_for_review_once, central/reef-service/tests/cli.rs::promotion_from_the_command_line
    - integration: A promoted feature or issue is kept as a project register entry, which survives the plan's removal
      status: met
      test: central/reef-service/tests/common/promotion_cases.rs::promoted_work_outlives_its_plan
    - integration: '`reef note promote <name>` promotes one note by hand at any time'
      status: met
      test: central/reef-service/tests/common/promotion_cases.rs::a_note_is_promoted_by_hand, central/reef-service/tests/cli.rs::promotion_from_the_command_line
    - feature: The app lists a merged plan's review items, and promotes or leaves each
      status: met
      test: central/reef-app/check.py::c174_the_review_panel_promotes_and_leaves
      evidence:
      - reef-app-review-bar.png
      - reef-app-review-light.png
      - reef-app-review-dark.png
      - reef-app-review-decided.png
      - reef-app-review-register.png
    - integration: A promoted note or page whose name the project has goes over the project's when it is a fork of the project's version now, and is held for review as new or a conflict otherwise
      status: met
      test: central/reef-service/tests/common/promotion_cases.rs::forks_update_the_project_unless_it_moved, central/reef-service/tests/common/promotion_cases.rs::a_note_taken_out_and_added_again_is_new
  - id: C175
    kind: feature
    title: Notes in the loop
    status: done
    needs:
    - C171
    docs:
    - design/knowledge.md#notes-in-the-loop
    description:
      why: An agent starting a node knows nothing a past session learned unless it thinks to search, and the skill never asks it to record what it learned.
      what: next_task hands each node the notes linking it, its docs or paths, then the best hits for its text, SessionStart the notes' index, and the skill says what goes to reef or Claude's memory.
      details: 'Tried live on 2026-12-02 (Claude Code 2.1.333, Sonnet at low effort, one tmux loop over an in-memory twin): N1''s session, asked by its finishing steps, put the gotcha `gen-sh-run-from-root` linking `node:N1` and `gen.sh`; N2''s next_task listed it under the notes that bear on it, since N2''s text names `gen.sh`, and N2''s plan cited it. Both sessions started with the index. SessionStart''s index lists every note the session''s plan reads, its own beside the project''s and the user''s, as decided while planning.'
    acceptance:
    - integration: next_task's reply lists the notes linking the node first, then up to five found by its title and why, each by name and description
      status: met
      test: central/reef-service/tests/mcp.rs::next_task_hands_a_node_its_notes
    - integration: SessionStart's context holds the project's and the user's notes, one line each, within a cap
      status: met
      test: central/reef-service/tests/hooks.rs::session_start_lists_the_notes_the_plan_reads
    - feature: The skill says to search before planning, to record project knowledge as notes, `promote` marking what outlives the plan, and to keep per-machine facts in Claude's memory, finish_steps asks for it, and `crates/reef/tests/skill.rs` passes
      status: met
      test: crates/reef/tests/skill.rs::the_skill_says_where_knowledge_goes
    - feature: Tried live in a loop, a note put by one node's session is handed to the next node it bears on
      status: met
      test: 'live loop: N1''s note handed to N2 (C175''s details)'
      evidence:
      - c175-n2-next-task.png
      - c175-n2-plan.png
  - id: C176
    kind: feature
    title: Claude memories brought in
    status: done
    needs:
    - C168
    docs:
    - design/knowledge.md#notes-in-the-loop
    description:
      why: This repo's project knowledge, such as the schema pins and the ETXTBSY retries, sits in one user's Claude memory on one machine, unseen by other sessions and users.
      what: '`reef note import <DIR>` reads Claude Code memory files, lists what it would put and `--apply` puts them, and this repo''s project knowledge becomes reef/central notes.'
    acceptance:
    - unit: A memory file's `name`, `description`, `metadata.type` and `[[links]]` become a note's name, description, type and links
      status: met
      test: crates/reef/src/memories.rs::a_memory_becomes_a_note
    - integration: '`reef note import` lists what it would put and changes nothing, and `--apply` puts the chosen notes as one batch'
      status: met
      test: central/reef-service/tests/cli.rs::memories_are_imported_as_notes, central/reef-service/tests/common/note_cases.rs::a_batch_of_notes_lands_together, central/reef-service/tests/common/api_cases.rs::note_batches_answer_with_their_status
    - feature: reef/central holds this repo's project-knowledge memories as notes, and Claude's memory index keeps only per-machine facts
      status: met
      test: 'live: reef note import ~/.claude/projects/-home-mcarson-projects-reef/memory (staged, 18 memories) --apply into reef/central on europa at 306b94f'
      evidence:
      - c176-memories-brought-in.cast
  - id: X8
    kind: spike
    title: Semantic search, tried
    status: done
    optional: true
    needs:
    - C171
    docs:
    - design/knowledge.md#search
    description:
      why: BM25 misses a query worded unlike its answer, and whether embeddings find what agents ask enough better to be worth a model and its memory is unknown.
      what: BM25 fused with bge-small embeddings chosen, finding 0.850 of sixty agent-style queries' answers in its top 5 against BM25's 0.650, never losing one, at 30 ms a query.
      details: 'Tried in `spikes/x8-semantic` over X7''s corpora (reef/central, 958 documents; shoal/scans, 10,326): X7''s BM25, model2vec''s static potion-retrieval-32M, and bge-small-en-v1.5 and bge-base-en-v1.5 on candle on the CPU, each alone and fused with BM25 by Reciprocal Rank Fusion. Sixty queries: X7''s twenty, and forty written from documents drawn at random, committed before any ranking. The findings are in [What X8 found](design/knowledge.md#what-x8-found); C178 builds the choice. Embedding is the cost: bge-small took 22 minutes of CPU over shoal/scans, so C178 keeps vectors in the store and embeds only what a write changes.'
    performance:
      labels:
      - BM25
      - Embeddings or hybrid
      metrics:
      - name: Recall at 5 over sixty queries, BM25 + bge-small
        key: recall-at-5
        better: higher
        before: 0.65
        after: 0.85
      - name: Recall at 5 over sixty queries, bge-small alone
        key: recall-at-5-bge-small
        better: higher
        before: 0.65
        after: 0.8333
      - name: Recall at 5 over sixty queries, bge-base alone
        key: recall-at-5-bge-base
        better: higher
        before: 0.65
        after: 0.8667
      - name: Recall at 5 over sixty queries, potion alone
        key: recall-at-5-potion
        better: higher
        before: 0.65
        after: 0.5667
      - name: Recall at 5 over sixty queries, BM25 + bge-base
        key: recall-at-5-bm25-bge-base
        better: higher
        before: 0.65
        after: 0.7833
      - name: Recall at 5 over sixty queries, BM25 + potion
        key: recall-at-5-bm25-potion
        better: higher
        before: 0.65
        after: 0.7167
      - name: MRR@10 over sixty queries, BM25 + bge-small
        key: mrr-at-10
        better: higher
        before: 0.528
        after: 0.639
      - name: Index reef/central (958 documents), ms
        key: embed-build-ms
        unit: ms
        before:
        - 35.845
        - 35.656
        - 37.267
        after:
        - 104647.6
        - 104583.3
        - 105471.0
      - name: Index shoal/scans (10,326 documents), ms
        key: embed-build-shoal-ms
        unit: ms
        before:
        - 392.634
        - 390.357
        - 396.674
        after: 1299578.4
      - name: A query's p50 over reef/central, ms
        key: hybrid-search-ms
        unit: ms
        before: 0.0077
        after: 27.89
      - name: A query's p99 over reef/central, ms
        key: hybrid-search-p99-ms
        unit: ms
        before: 0.0131
        after: 30.34
      - name: A query's p50 over shoal/scans, ms
        key: hybrid-search-shoal-ms
        unit: ms
        before: 0.0508
        after: 29.79
      - name: A query's p99 over shoal/scans, ms
        key: hybrid-search-shoal-p99-ms
        unit: ms
        before: 0.0769
        after: 32.02
      - name: One node updated until a search finds it, reef/central, ms
        key: embed-update-ms
        unit: ms
        before:
        - 0.03039
        - 0.03005
        - 0.03151
        after:
        - 140.93
        - 137.15
        - 185.09
      - name: reef/central's index and model in memory, MiB
        key: hybrid-memory-mib
        unit: MiB
        before: 3.61
        after: 137.14
      - name: shoal/scans' index and model in memory, MiB
        key: hybrid-memory-shoal-mib
        unit: MiB
        before: 34.3
        after: 191.58
      - name: A cold release build of the spike, s
        key: compile-s
        unit: s
        before:
        - 5.0
        - 4.9
        - 5.0
        after:
        - 26.8
        - 26.7
        - 26.8
      - name: Its release binary, MiB
        key: binary-mib
        unit: MiB
        before: 4.15
        after: 15.72
      note: '`spikes/x8-semantic` on a Ryzen 9 9950X (16 cores, 32 threads), 59 GiB RAM, release builds by nightly rustc 1.100 with `-C target-cpu=native`, the CPU alone, bge on candle 0.11 with glibc''s malloc tuned (32 MiB mmap threshold, one arena), four windows a pass. Recall@5 is the share of sixty queries (X7''s twenty, and forty written from documents drawn at random, half questions, half phrases) whose one answer is in the top 5, from `x8-semantic rank` (`runs/rank.md`); every engine but BM25 is the model or hybrid its name says. BM25 is X7''s in-house index, reproducing X7''s 11 of 20. A document is cut into windows of at most 510 wordpieces and scored by its best; a hybrid fuses BM25''s top 100 and the model''s by Reciprocal Rank Fusion, k 60. Queries are `x8-semantic bench`: each project''s thirty alone, three warm-up rounds then ten, p50 and p99 pooled, BM25''s top 10 before and the hybrid''s after, its query embedded. Indexing is the whole corpus cut and embedded, reef''s over three rounds `[median, lo, hi]` and shoal''s one run; its before, and an update''s, are X7''s in-house figures. An update is the median-length node cut, embedded and replaced, then searched for by its title, ten rounds after three. Memory is BM25''s index (X7''s figure) before, and that plus the live heap the loaded model adds and its vectors after. Compile is `compile.sh`: three cold release builds of X7''s in-house build and of this spike, which also carries potion''s model2vec.'
    acceptance:
    - perf: Recall at five measured for BM25, embeddings and the hybrid on the same queries (recall-at-5)
      status: met
      test: spikes/x8-semantic rank (runs/rank.md)
      metric: recall-at-5
    - feature: The findings are written in the knowledge page's *What X8 found*
      status: met
      test: design/knowledge.md#what-x8-found
  - id: C177
    kind: feature
    title: Notes that may be stale
    status: done
    optional: true
    needs:
    - C167
    docs:
    - design/knowledge.md#notes
    description:
      why: A note naming a file or function can outlive it, and nothing tells a reader that what it says may no longer hold.
      what: A note keeps the commit it was written at, and one whose linked paths changed or went since is flagged in listings, search hits and check.
    acceptance:
    - integration: A note linking a path changed since its commit is flagged stale, and one whose path is gone says so
      status: met
      test: central/reef-service/tests/cli.rs::a_note_linking_a_changed_path_is_flagged_stale, central/reef-service/src/written.rs::tests
    - integration: Putting the note again, or `reef note confirm <name>`, clears the flag at the current commit
      status: met
      test: central/reef-service/tests/cli.rs::putting_or_confirming_a_note_clears_its_stale_flag, central/reef-service/tests/mcp.rs::the_note_tools_print_what_note_prints
  - id: C178
    kind: feature
    title: Search by meaning
    status: done
    optional: true
    needs:
    - X8
    docs:
    - design/knowledge.md#search
    description:
      why: BM25 misses what is asked in other words than its answer. On X8's sixty agent-style queries it found 0.650 of the answers in its top 5, where BM25 fused with bge-small found 0.850.
      what: reef-serve keeps bge-small-en-v1.5 vectors of each document's windows in the store and the model in a shoal bucket of its own, embeds what a write changes apart from it, and fuses BM25's top 100 with theirs into every search.
      details: 'X8 chose it ([What X8 found](design/knowledge.md#what-x8-found)): Reciprocal Rank Fusion (k 60) of BM25''s top 100 and the model''s, each document cut into windows of at most 510 wordpieces and scored by its best, run on candle with glibc''s malloc tuned. Built as `reef_service::semantic` (the model, its pinned weights, its windows), `index::vectors` and `index::fuse`, `index::Index` wrapping each project''s BM25 and vectors, the `VectorRow` table, and a worker (`Service::search_by_meaning`) that reef-serve and reef-app''s server race beside what they serve. The open questions, settled: the weights are kept in shoal, in a `Models` bucket of their own, each file in 8 MiB chunks a pool with no devices keeps inline, fetched once from Hugging Face at a pinned revision and checked by SHA-256, or imported from `[search] model` on a host with no network; an external node binds `Models` as it binds `Attachments`. ONNX Runtime stays untried. A fusion weighted toward the model stays the design page''s open question. Two choices the build made: a tie in the fusion leans to BM25''s ranking, so a document found by its words before it is embedded isn''t passed over; and hits by meaning have no floor, so once a project is embedded a search lists its nearest by meaning to any words. glibc''s one arena, which X8 also set, is left out, since it slows every other thread, and isn''t needed: reef/central embedded at 39 minor faults a window.'
    performance:
      labels:
      - X8's spike
      - reef-serve
      metrics:
      - name: Recall at 5 over X8's sixty queries, BM25 + bge-small
        key: recall-at-5
        better: higher
        before: 0.85
        after: 0.85
      - name: Recall at 5 over X8's sixty queries, BM25 alone
        key: recall-at-5-bm25
        better: higher
        before: 0.65
        after: 0.65
      - name: A query's p50 over shoal/scans, its query embedded, ms
        key: hybrid-search-shoal-ms
        unit: ms
        before: 29.79
        after: 30.27
      - name: A query's p99 over shoal/scans, its query embedded, ms
        key: hybrid-search-shoal-p99-ms
        unit: ms
        before: 32.02
        after: 32.34
      - name: A query's p50 over reef/central, its query embedded, ms
        key: hybrid-search-ms
        unit: ms
        before: 27.89
        after: 27.96
      - name: A query's p99 over reef/central, its query embedded, ms
        key: hybrid-search-p99-ms
        unit: ms
        before: 30.34
        after: 30.96
      - name: One node updated until a search finds it, reef/central, ms
        key: embed-update-ms
        unit: ms
        before:
        - 140.93
        - 137.15
        - 185.09
        after:
        - 149.35
        - 136.27
        - 178.15
      - name: One node updated until a search finds it, shoal/scans, ms
        key: embed-update-shoal-ms
        unit: ms
        before:
        - 74.13
        - 70.26
        - 80.05
        after:
        - 78.86
        - 72.95
        - 82.64
      - name: reef/central's 1,527 windows embedded, s
        key: embed-build-s
        unit: s
        before: 104.6
        after: 98.6
      - name: shoal/scans' 17,737 windows embedded, s
        key: embed-build-shoal-s
        unit: s
        before: 1299.6
        after: 1300.7
      note: 'reef-service''s `examples/semantic_bench.rs` against X8''s `x8-semantic bench` and `rank`, on the same Ryzen 9 9950X (16 cores, 32 threads), release builds by nightly rustc 1.100 with `-C target-cpu=native`, the CPU alone, candle 0.11 on its default threads, glibc''s malloc tuned as reef-serve tunes it (`tune_malloc`: 32 MiB mmap threshold, no trim, 256 MiB top pad, no one arena; X8 also kept one arena). The corpora are X7''s as `x7-search fetch` wrote them on 2026-12-01 (958 and 10,326 documents), each made a document of reef-service''s index, cut by its own `semantic::windows` and embedded by its own `Bge`; recall is where `query::fused` and `query::hits` place each of X8''s sixty answers (`spikes/x8-semantic/queries.toml`), 51 and 39 in the top 5, as X8 found. A query is each project''s thirty asked three warm-up rounds then ten, embedded and fused into a top 10 with snippets, p50 and p99 pooled over 300. An update is the median-length node given a new line, cut, embedded, swapped into the vectors and BM25, and searched for by its title, three warm-up rounds then ten, `[median, lo, hi]`. Embedding is one run each: reef''s alone, 39 minor faults a window; shoal''s while cargo built and ran tests beside it, 4 a window.'
    acceptance:
    - perf: Recall at 5 over X8's sixty queries is at least 0.80 (recall-at-5)
      metric: recall-at-5
      at-least: 0.8
    - perf: A search's p99 over shoal/scans, its query embedded, is within 50 ms (hybrid-search-shoal-p99-ms)
      metric: hybrid-search-shoal-p99-ms
      at-most: 50.0
    - integration: A document put is found by meaning once its windows are embedded, and searches until then answer by BM25 alone
      status: met
      test: central/reef-service/tests/common/knowledge_cases.rs::a_put_is_found_by_meaning_once_embedded
    - integration: Vectors outlive a restart, so reef-serve embeds again only the documents changed since they were kept
      status: met
      test: central/reef-service/tests/common/knowledge_cases.rs::vectors_outlive_a_restart, central/reef-service/tests/common/knowledge_cases.rs::the_model_is_kept_in_the_store
  - id: C185
    kind: issue
    title: Stale notes in a shallow clone
    status: done
    needs:
    - C177
    docs:
    - design/knowledge.md#notes-that-may-be-stale
    description:
      why: A URL project's depth-1 clone can't reach a note's commit, so C177 never flags its notes.
      what: A note on a URL project is flagged once its linked paths change, as it would be on a local project.
      details: |
        Confirmed on a URL project before the fix: the acceptance test's two notes, one written at
        the commit before the clone's first fetch and one at that first commit, were neither flagged
        after a fetch brought a change to the paths they link. A remote project's clone was fetched
        `--depth=1` (`central/reef-service/src/remote.rs`), so it held its branch's tip alone, and
        gix's walk stops at a shallow commit, so `written.rs` reached no note's commit but the tip's,
        and that one only until the next fetch.

        `remote::fetch` now fetches its branch's whole history, so the clone holds it as an ordinary
        bare clone would. A clone made shallow before C185 is deepened by its next fetch with
        `--unshallow`, passed only while `remote::is_shallow` says so, since git refuses it for a
        whole clone. `written.rs` didn't change.
    acceptance:
    - integration: On a URL project, a note whose linked path changes in a later fetched commit is flagged
      status: met
      test: central/reef-service/tests/cli.rs::a_note_on_a_url_project_is_flagged_once_its_path_changes, central/reef-service/tests/remote.rs::a_shallow_clone_is_deepened_by_its_next_fetch
  - id: C201
    kind: issue
    title: A node's note link draws apart in its book and its plan
    status: done
    optional: true
    needs:
    - C167
    description:
      why: The CLI suite's `imported_pages_outlive_the_book` and `export_replace_writes_this_plan_back_as_it_was` fail at 7a66983, since this plan's book draws C186's `note:schema-pins` link under `docs/plan/src/notes/` and the plan as served under `docs/notes/`.
      what: A node's `note:` link draws the same from its book as from the plan it was imported into, and both tests pass again.
      details: |
        Found on C186 (2026-12-03): both fail the same with C186's change stashed, on node `C186`,
        whose details are the only node text in `plan/` that links a note, since X9's export. The
        book's href is `/api/v1/projects/reef/plans/central/docs/plan/src/notes/schema-pins.html`,
        the plan's `/api/v1/projects/reef/plans/central/docs/notes/schema-pins.html`. Either
        mdbook-reef draws a book's note link under its `src`, or the test's `serve_all`
        (`central/reef-service/tests/cli.rs`) doesn't serve a book's note links as the service
        serves them.

        Found on C195 (2026-12-04, at ba936c9 with C195's change stashed, and with it): both now
        stop earlier, at the import, which is refused since note `ingest-timing` links
        `docs/src/central/deploy/config.md`, a repo doc the test's twin repo lacks ("doc ... not
        found"). The note came with C192's export (273e07d).

        As fixed (2026-12-05): reef drew the link the same in both. The book and the service both
        draw it with `note_anchor` as `reef-root:/notes/<name>.html`, which is the note's page from a
        book's root and from a plan's docs. The test was wrong in two places, both in `cli.rs`.
        `served` counted only `pages_of`'s pages as served at the same path, and `pages_of` leaves
        notes out, so the test put a note link under the book's `src`. Its `draws_as_the_book` now
        counts each note's file as a page too. And `this_plan` copied into the twin repo only the
        repo files that nodes' docs link, so a new `notes_outside` copies each `.md` file a note
        links, the only note links checked against a file. A third failure showed once those passed:
        the committed `plan/` held `code:` links mangled into `../../../design/code:…`, because C185's
        `reef export plan --replace` ran on the installed reef (306b94f), which is older than C187's
        `code:` links. Exported again with this checkout's build, the book round-trips (note
        `plan-export-from-checkout`).
    acceptance:
    - integration: The CLI suite's two book tests pass, with a node that links a note in the book
      status: met
      test: central/reef-service/tests/cli.rs::imported_pages_outlive_the_book
- id: M19
  kind: milestone
  title: A tidier plan bar
  docs:
  - design/app.md#the-shell
  description:
    why: The plan page's bar has gained a control for each feature added, a branch picker, a docs-in-sidebar toggle, two searches, a name and a Sign out, some confusing and some doing one job twice.
    what: The bar holds the plan's name and switch, the main area's views, one search field and a menu under the user's name.
  nodes:
  - id: C180
    kind: issue
    title: No branch picker in the plan bar
    status: done
    docs:
    - design/app.md#the-shell
    description:
      why: The plan bar's "follows" picker moves the plan to another branch, as `reef plan branch` does, though a plan is made for one branch. Picking one has failed each time it was tried.
      what: The plan bar shows the branch the plan follows with no way to change it there; moving a plan to another branch stays `reef plan branch`'s.
      details: |
        The picker is `BranchPicker` in `central/reef-app/src/app.rs`, which lists the repo's
        branches through `calls::branches` and moves the plan through `calls::set_plan_branch`. The
        plan switch's tabs and its +N menu already name the branch each plan follows
        (`central/reef-app/src/plan_switch.rs`), so the bar keeps saying it.

        Take the picker, its "follows" word and its narrow-bar styles out of the bar, and the two
        server functions with them if nothing else calls them. The error the picker gave wasn't
        recorded: if `reef plan branch` fails the same way, that is a bug of its own, with a node of
        its own. `design/app.md#the-shell` names the picker in its 1500 px rule; update it.
    acceptance:
    - feature: The plan bar has no branch picker, and its plan switch still names the branch each plan follows
      status: met
      test: central/reef-app/check.py::c180_the_bar_follows_a_branch_moved_by_the_cli
      evidence:
      - reef-app-bar-branch.png
    - feature: A plan moved with `reef plan branch` shows its new branch in an open plan page's bar, live
      status: met
      test: central/reef-app/check.py::c180_the_bar_follows_a_branch_moved_by_the_cli
  - id: C181
    kind: feature
    title: Any view in the sidebar
    status: done
    needs:
    - C124
    - C141
    docs:
    - design/app.md#a-plans-docs
    - design/app.md#any-view-in-the-sidebar
    description:
      why: Only the docs can go to the sidebar, by a "Docs in sidebar" button in the plan bar, so the graph can't sit beside the docs or the timeline, nor the timeline beside the graph.
      what: A button on the main area moves the view it shows, the graph, the docs or the timeline, to the sidebar, and the main area turns to the next of the three, wrapping round. The bar's "Docs in sidebar" button is gone.
      details: |
        The order is the bar's: Graph, Docs, Timeline. Moving the graph to the sidebar shows the
        docs in the main area, moving the docs shows the timeline, and moving the timeline shows the
        graph. Since [C194](overview.md) the code graph is a fourth view after the timeline, so moving
        the timeline shows the code, and moving the code shows the graph.

        Today the bar's `PaneSwitch` (`central/reef-app/src/panes.rs`) holds Graph | Docs |
        Timeline for the main area and the "Docs in sidebar" toggle, and the sidebar's `SidePanes`
        switches between the selected node's tabs and the docs. `Side` gains the graph and the
        timeline beside `Node` and `Docs`, kept per plan under `reef-app-panes:{project}/{plan}` as
        the panes' other choices are, and the sidebar's switch names the node's tabs and whichever
        view it holds.

        The docs and the timeline are drawn inside the plan's canvas, in the diagram's place, so
        the graph's camera, open groups and selection stand while they show. The graph in the
        sidebar keeps them the same way.

        Settled with the user in this node's plan:
        - The graph in the sidebar splits it: the graph keeps the top, and a node selected on it,
          or by a link, shows its tabs below. The node's × or Escape closes the tabs alone.
        - Picking, in the bar's switch, the view the sidebar holds swaps the two: the main area
          shows it, and the sidebar takes what the main area showed. The docs take their chapter.
        - That swap is the only way back to the main area; the sidebar's × closes it.
        - The button is one corner button over the main area's top right, whichever view shows.

        `Kept`'s pure methods (`to_side`, `pick_main`, `open_docs`) hold the rules, and a note,
        search hit, review item or timeline page opens in the docs beside what shows
        ([Any view in the sidebar](../../../design/app.md#any-view-in-the-sidebar)).
    acceptance:
    - feature: The plan bar has no "Docs in sidebar" button
      status: met
      test: central/reef-app/check.py::c181_the_bar_has_no_docs_in_sidebar
      evidence:
      - reef-app-c181-graph-side.png
    - feature: A button on the main area moves the graph, the docs, the timeline or, since C194, the code to the sidebar, and the main area then shows the next of them, wrapping (graph to docs, docs to timeline, timeline to code, code to graph)
      status: met
      test: central/reef-app/check.py::c181_the_corner_button_moves_each_view
      evidence:
      - reef-app-c181-docs-side.png
      - reef-app-c181-timeline-side.png
      - reef-app-c181-timeline-side-dark.png
    - feature: The graph in the sidebar pans, zooms and selects nodes as it does in the main area
      status: met
      test: central/reef-app/check.py::c181_the_graph_in_the_sidebar_pans_zooms_and_selects
      evidence:
      - reef-app-c181-graph-split.png
      - reef-app-c181-graph-split-dark.png
    - feature: What the sidebar holds is kept per plan across a reload, as the panes' other choices are
      status: met
      test: central/reef-app/check.py::c181_the_sidebar_is_kept_across_reloads
  - id: C182
    kind: feature
    title: One search field
    status: done
    needs:
    - C173
    docs:
    - design/knowledge.md#in-the-app
    description:
      why: The plan page has two searches, the canvas toolbar's "Search nodes" and the bar's "Search docs, notes" (C173), each with its own results and its own ways to narrow them, so a reader must know which one finds what.
      what: One field in the plan bar searches nodes, docs and notes together, narrowed as GitLab's search is by filters typed in the field, such as `kind:feature` or `status:done`, each offered as you type.
      details: |
        The canvas's search (`Search` in `central/reef-app/src/canvas/toolbar.rs`) matches the drawn
        graph's ids and titles as `reef_draw::search` does, and `/` focuses it. C173's
        (`central/reef-app/src/search.rs`) ranks or greps the project's nodes, page sections, design
        choices, session decisions and notes, with Ranked | Grep, All plans, and selects for scope,
        kind of node, status and type of note in its pop-over.

        The one field takes `/`, and its pop-over keeps both: the graph's own matches, to go to a
        node at once, and the ranked or grepped hits. The pop-over's selects become filters typed in
        the field as tokens, such as `kind:`, `status:`, `type:`, `scope:`, `in:` for nodes, docs or
        notes, and `plan:all`, as GitLab's filtered search writes them: typing a key, or picking one
        offered, offers its values, and each token can be taken out again. A ```reef fence's view in
        the docs, which has no plan bar, keeps its own toolbar search.
    acceptance:
    - feature: The plan page has one search field, in its bar, and `/` focuses it; the plan page's canvas toolbar has none
      status: met
      test: central/reef-app/check.py::c182_one_search_field
      evidence:
      - app-search.png
    - feature: One search finds the plan's nodes, its docs' sections and its notes, and Enter goes to its first node match on the graph
      status: met
      test: central/reef-app/check.py::c182_one_search_field
    - feature: Filters typed in the field, such as `kind:feature` or `status:done`, narrow the hits; typing offers each key and its values, and a filter is taken out as GitLab's are
      status: met
      test: central/reef-app/check.py::c182_one_search_field
      evidence:
      - reef-app-search-one-dark.png
  - id: C183
    kind: feature
    title: Nodes lit by who and when
    status: done
    needs:
    - C182
    docs:
    - design/app.md#nodes-lit-by-who-and-when
    description:
      why: The graph can't show whose work a node is or when it was done; who added a node or took it to done, and when, is read only in its History tab or line by line in the timeline.
      what: 'The search field''s CreatedBy:, CreatedWhen:, CompletedBy: and CompletedWhen: filters light the nodes on the graph a user added or took to done, within a span of days, and fade the rest.'
      details: |
        The plan's writes say who wrote each change and when, and which nodes each took to done, as
        the timeline (C141) and its calendar (C142) read them; since C183 each also names the nodes
        it added. Four filters in the one search field (C182) name a user (`CreatedBy:`,
        `CompletedBy:`, offered from the plan's writers) and a span of days in the browser's zone
        (`CreatedWhen:`, `CompletedWhen:`, a day or a range with either end open, offered around
        today), and the graph lights the nodes whose adding or finishing they hold until they are
        taken out. `GET …/activity/nodes` answers them from the plan's writes.
    acceptance:
    - feature: A filter naming a user lights the nodes that user added, or took to done, on the graph, and fades the rest
      status: met
      test: central/reef-app/check.py::c183_nodes_lit_by_who_and_when
      evidence:
      - reef-app-lit-by-who-light.png
    - feature: A filter naming a span of dates lights the nodes added, or taken to done, within it, alone or with a user's
      status: met
      test: central/reef-app/check.py::c183_nodes_lit_by_who_and_when
      evidence:
      - reef-app-lit-by-who-dark.png
    - integration: The server answers which of a plan's nodes a user added or took to done, within a span, from the plan's writes
      status: met
      test: central/reef-service/tests/common/api_cases.rs::a_plans_worked_nodes_are_served
  - id: C184
    kind: feature
    title: A menu under the user's name
    status: done
    needs:
    - C136
    docs:
    - design/app.md#the-shell
    description:
      why: The bar's top right spells out "signed in as" before the name, which links to the account page, with a Sign out button beside it, taking room the bar is short of; the preferences are found only partway down the account page.
      what: The user's name at the bar's top right opens a menu of Account, Preferences, which opens a page of its own, and Sign out.
      details: |
        `SignedInAs` (`central/reef-app/src/sign_in.rs`) draws the name, its link to `/account` and
        the Sign out form, in the bars of the explorer, the plan page, the docs' own page and the
        account page. The menu takes their place in each, and Sign out stays a POST to the sign-out
        path. The bar's "Live updates stopped: sign in again" stays beside the name.

        The account page holds your password, your tokens and your preferences (C136). The
        preferences move to a page of their own, `/preferences`, which the menu opens, and the
        account page keeps the password, the tokens and an admin's users.
    acceptance:
    - feature: Clicking the user's name at the bar's top right opens a menu of Account, Preferences and Sign out, in every page's bar, and Esc or a click outside closes it
      status: met
      test: 'central/reef-app/check.py::c184_a_menu_under_the_users_name (the explorer, a plan page, its docs, /account and /preferences: the name, its bar''s last control, opens Account, Preferences, Sign out under it, inside the window, Account focused; Escape closes it and focuses the name; a press on a link outside closes it without following the link)'
      evidence:
      - reef-app-user-menu.png
    - feature: Sign out in the menu signs the browser out, as the bar's button did
      status: met
      test: central/reef-app/check.py::c48_a_browser_signs_in_and_reaches_its_plan and c51_a_cross_origin_write_is_refused (each signs out from the menu, landing on /sign-in, the old cookie signing nothing in)
    - feature: Preferences opens a page of its own with each preference and override the account page listed, and the account page no longer lists them
      status: met
      test: central/reef-app/check.py::c184_a_menu_under_the_users_name (Preferences opens /preferences with Your preferences, Overrides and For everyone; /account lists none) and c136/c151 run on /preferences; central/reef-app/tests/sign_in.rs::one_layer_guards_the_app_and_the_api (/preferences renders the mode row, /account doesn't, /app/preferences answers the places)
      evidence:
      - reef-app-preferences-page.png
  - id: C199
    kind: issue
    title: The bar overflows at 900 px with a waiting session
    status: done
    docs:
    - design/app.md#the-shell
    description:
      why: At 900 px, the plan bar of a project with many plans and a session waiting scrolls sideways in a full run of check.py, cutting off the user's name, though a lone plan's bar fits; C165's one-row check fails.
      what: That bar fits one row at 900 px as a lone plan's does, and C165's check passes again in a full run.
      details: |
        Found on C182 (2026-12-03). `check.py --only=c165` fails the same way at 6b5f04c (C181)
        and with C182, at 55 px over (61 in a full run, with 49 plans). Every control in the bar
        sits at its least width then: ← Plans 61, the plan's name 48, the panes' switch 204, the
        plan switch 243 (the shown plan's tab with its branch, and its +N button), the search 40,
        Sessions with "1 waiting" 170 and the user's 123, with six gaps of 8 px and 24 px of
        padding. C179's full run passed C165, and C180 and C181 changed the bar after it.

        C184 (2026-12-03) put Sign out in a menu under the user's name, which takes 73 px of the
        bar, not 123. Since then `--only=c165,c184,c48` passes C165 whole, its 900 px bar one row,
        but C184's first full run, with 49 plans, still had it 11 px over at 900 px.

        [C194](overview.md) (2026-12-04) added **Code** to the panes' switch, which is 261 px now,
        57 more, so C194's full run had the 900 px bar 63 px over, the user's control at 69 px.

        Fixed (2026-12-11), both ways the user picked. Below 1000 px the bar's gaps are 0.4rem,
        **← Plans** shows its arrow alone (13 px) and the views' switch narrows to 241 px. In a
        crowded bar, the plan's name and the search shrink first (`flex-shrink: 1000`), then the
        shown plan's tab drops its branch, which its title still names: `plan_switch::fold` returns
        `Fold { tabs, bare }`, and the switch asks for its whole shown tab as its `flex-basis` with
        the tab without its branch as its `min-width`. A shrink factor under 1 (first tried, 0.001)
        doesn't work: once the only unfrozen item's factors sum below 1, flex hands out only that
        fraction of the overflow, so the bar scrolled with the switch at its basis. C165's full run
        (50 plans) has the 900 px bar one row with the branch kept, the search 14 px above its
        least; a scratch run had it drop at 760 px and the lone plan's at 700. The full run's one
        failure was C48's old cookie, [C202](overview.md), which passed on its own after.
    acceptance:
    - feature: '`c165_the_bar_stays_one_row_with_many_plans` in central/reef-app/check.py passes in a full run, the bar one row at 900 px with a dozen plans and a session waiting'
      status: met
      test: central/reef-app/check.py::c165_the_bar_stays_one_row_with_many_plans
      evidence:
      - reef-app-c165-900.png
  - id: C200
    kind: issue
    title: The plan bar overflows at 900 px with a session waiting
    status: done
    needs:
    - C199
    docs:
    - design/app.md#the-shell
    description:
      why: 'A duplicate of C199, put on C183 before C199 was found: the plan bar scrolls past 900 px with a dozen plans and a session waiting, failing check.py''s C165.'
      what: Nothing beyond C199; this node is to be removed with `reef node rm C200`.
      details: |
        C183 confirmed C199's failure: `--only=c165` fails at 55 px over on a build of 09fe536
        (C182's commit) and on C183's, and at 61 px in C183's full run. The figures are C199's.
    acceptance:
    - feature: C199 is done, or this node is removed as its duplicate
      status: met
      test: central/reef-app/check.py::c165_the_bar_stays_one_row_with_many_plans
  - id: C202
    kind: issue
    title: An old cookie now and then signs in again just after signing out
    status: done
    docs:
    - design/architecture.md#design-choices-4
    description:
      why: '`check.py`''s C48 check fails now and then: right after Sign out lands on `/sign-in`, a page opened with the cookie kept from before still reaches `/plans/check/first`, so a signed-out token can briefly still sign in.'
      what: Once Sign out lands on the sign-in page, the cookie it signed out signs nothing in, every time, and C48's check passes in every run.
      details: |
        Found on C194 (2026-12-04): C48 failed in a full run and in one of two runs of
        `check.py --only=c48`, passing in the other, with `'old cookie': '/plans/check/first'`
        where it wants `/sign-in?next=…`. C193's full run passed it. The check signs out from the
        menu under the name (`sign_out`), waits for `**/sign-in**`, puts the old cookie back and
        opens the plan at once, so the token's revocation seems to land after the sign-in page shows
        rather than before. Nothing C194 changed touches signing in or out.

        **Cause (2026-12-11):** a race in the service's token cache (`Tokens` in
        `central/reef-service/src/service/users.rs`). `Service::sign_out` forgot the token's cache
        entry and then dropped its row, forgetting only before the drop. The page's websocket,
        opened as Sign out posts, reached `Service::signed_in` between the two. It missed the cache,
        read the row before the drop, and remembered the token after the forget, so the revoked
        token was trusted for `TOKEN_TRUST` (60 s). In a debug build logging each step, the old code
        failed C48 on its 6th run: the websocket's lookup remembered the token between Sign out's
        forget and its drop. A websocket request landed in that window in 3 of 10 runs.

        **Fix:** `Tokens` counts its forgets. `signed_in` notes the count before it reads the store,
        and `remember` writes nothing if a forget came since. `sign_out` also forgets after the
        drop, as revoking by id and `revoke_all` already did. With the fix, C48 passed 20 runs in a
        row: ten with the diagnostics, then ten on the committed code. The unit test
        `a_lookup_begun_before_a_forget_remembers_nothing` covers the guard.
    acceptance:
    - feature: '`c48_a_browser_signs_in_and_reaches_its_plan` in central/reef-app/check.py passes in ten runs in a row, the old cookie landing on sign-in each time'
      status: met
      test: central/reef-app/check.py::c48_a_browser_signs_in_and_reaches_its_plan
- id: M20
  kind: milestone
  title: Docs tied to code
  docs:
  - design/code-ties.md
  description:
    why: A note or page that describes code can drift from it unseen. C177 flags a note only by whole files, so any edit of a linked file flags it.
    what: Sections of notes and pages are tied to Rust items held in central reef. A section is flagged only when its item's interface changes, the agent clears flags as it commits, the code shows as a graph, and a change runs only the tests that reach it.
  nodes:
  - id: X9
    kind: spike
    title: Which code changes stale a doc
    status: done
    docs:
    - design/code-ties.md#fingerprints
    description:
      why: A tie that flags on every edit of its file buries real staleness, and how often each kind of change hits real ties is unknown.
      what: How often file, token and signature changes flag this repo's ties is known per 100 commits, with a sample judged by hand, and C186's fingerprints are fixed.
      details: |
        Ties don't exist yet, so the spike writes them by hand: one for each item that this repo's
        notes and design pages name. It replays the repo's history over them and counts the flags
        per 100 commits that each of three triggers would raise:
        - any change to the item's file, as C177 judges a note today
        - any change to the item's tokens, whitespace and comments dropped
        - any change to the item's signature

        A sample of each trigger's flags is judged by hand: did the section really need a look?
        The findings fix the fingerprints C186 keeps, and go in the design page's
        *Fingerprints*, as *What X9 found*.
    acceptance:
    - feature: The findings are written in the design page's *What X9 found*, under *Fingerprints*
      status: met
      test: spikes/x9-ties/runs/score.md, spikes/x9-ties/tests/fingerprint.rs
  - id: X10
    kind: spike
    title: A Rust code graph's edges, priced
    status: done
    docs:
    - design/code-ties.md#the-code-graph
    description:
      why: Calls and uses between items need names resolved, which tree-sitter only guesses at, and what rust-analyzer or rustdoc would cost to know them is unknown.
      what: Tree-sitter name matching, rust-analyzer's SCIP and rustdoc JSON are priced on this repo and on shoal, and one is chosen for C192's edges.
      details: |
        Each way is measured on this repo and on shoal:
        - precision and recall on a sample of call edges checked by hand
        - the time to build the edges from nothing
        - the cost of an update after one commit

        The findings go in the design page's *The code graph*, as *What X10 found*.
    acceptance:
    - feature: The findings are written in the design page's *What X10 found*, and one way is chosen
      status: met
      test: spikes/x10-edges/runs/score.md, spikes/x10-edges/tests/edges.rs
  - id: C186
    kind: feature
    title: A commit's Rust code in central reef
    status: done
    needs:
    - X9
    - C101
    docs:
    - design/code-ties.md#code-in-central-reef
    description:
      why: Showing, judging and graphing code needs its items at a commit, and the service has at best a depth-1 clone, which it never parses.
      what: Every commit's Rust items, with their crate paths, kinds, spans, source and fingerprints, are held in central reef, and a plan reads the newest commit ingested on its branch.
      details: |
        `reef code ingest`, which git's post-commit, post-rewrite and post-merge hooks run on every
        commit, a fast-forward's included, sends each Rust item to central reef with:
        - its path within its crate
        - its kind and span
        - its source text
        - its signature and body fingerprints, as [Fingerprints](../../../design/code-ties.md#fingerprints)
          has them since X9: tokens with comments and attributes dropped, and a signature that
          leaves out a fn's block, a struct's private fields and a constant's value

        An enum's variants and a struct's named fields are items too, each with a fingerprint of
        its own, so a tie can watch one member without its siblings. X9 found sections naming one
        variant of `Edited` flagged 50 times by others.

        Items are stored by file blob, so an ingest sends only the files that changed. Each commit
        keeps its parents, so the service can walk history with no repo. A plan reads the newest
        commit ingested on its branch.

        The outline's `Grammar::items` already finds every item. It is extended to name an item by
        its file's module path, as `NamedTest::place` finds it, and not only its inline modules.
        X9's walker (`spikes/x9-ties/src/items.rs`) shows the fingerprints over the same
        tree-sitter. The post-commit hook drafts only the node a worktree is on
        (`crates/reef/src/hook.rs`), so the ingest is a path of its own there. A new store table
        moves the schema id pinned in three places ([schema-pins](note:schema-pins)).

        As built: `Grammar::code` and `Grammar::modules` beside `items`
        (`crates/reef/src/outline/rust/`), the ingest and `reef code ls`/`show` in
        `crates/reef/src/code.rs`, and three tables, `CodeBlobRow`, `CodeCommitRow` and
        `CodeBranchRow`, appended last, so the data directory carries over. A blob's text is kept
        once and each item's source is its lines of it; a commit keeps each file's module path, since
        where a file sits names it. Blobs are keyed by the walker's version too, and a fingerprint is
        the first 8 bytes of a SHA-256, so it is the same on every build.
    performance:
      metrics:
      - name: A whole ingest of this repo, ms
        key: code-ingest-whole-ms
        unit: ms
        after:
        - 1055.2
        - 1054.4
        - 1061.9
      - name: One commit's ingest, ms
        key: code-ingest-ms
        unit: ms
        after:
        - 51.1
        - 18.1
        - 63.8
      note: |
        One sitting on an AMD Ryzen 9 9950X, against a release `reef-serve` built with `embedded` on
        scratch data, shoal in-process on one core, and a release `reef`, each timed from the
        process's start to its answer, `find-project` and sign-in included. The whole ingest is of
        this repo at 7a66983 (452 Rust files, all sent), three rounds, each into a fresh project of
        its own clone. A commit's ingest is ten commits that each add a fn to one file of a clone
        already ingested, `cli.rs` and `api.rs` among them, one blob sent each.
    acceptance:
    - unit: Every item is found with its module path and its source
      status: met
      test: crates/reef/src/outline/rust/code.rs::tests::every_item_is_found_with_its_module_path_and_its_source, crates/reef/src/outline/rust/modules.rs::tests::each_file_is_named_by_its_nearest_package
    - unit: Fingerprints ignore whitespace, comments and attributes, and a signature's also ignores a fn's body, a private field and a constant's value
      status: met
      test: crates/reef/src/outline/rust/code.rs::tests::fingerprints_ignore_whitespace_comments_and_attributes, crates/reef/src/outline/rust/code.rs::tests::a_signature_ignores_a_body_a_private_field_and_a_value
    - unit: Each enum variant and named struct field is an item with a fingerprint of its own
      status: met
      test: crates/reef/src/outline/rust/code.rs::tests::each_variant_and_named_field_is_an_item_of_its_own
    - integration: A second ingest sends only the changed blobs, and reads the same as a whole one
      status: met
      test: central/reef-service/tests/cli.rs::a_second_ingest_sends_only_changed_blobs_and_reads_as_a_whole_one, central/reef-service/tests/hooks.rs::git_hooks_ingest_every_commits_code
    - integration: Items and their source are served with no repo on the service's machine
      status: met
      test: central/reef-service/tests/cli.rs::code_is_served_with_no_repo
    - perf: A whole ingest of this repo takes at most 10 s
      metric: code-ingest-whole-ms
      at-most: 10000.0
    - perf: One commit's ingest takes at most 250 ms
      metric: code-ingest-ms
      at-most: 250.0
  - id: C187
    kind: feature
    title: Sections tied to code
    status: done
    needs:
    - C186
    - C177
    docs:
    - design/code-ties.md#ties
    description:
      why: Nothing ties a note or a page's section to the item it describes, so nothing can tell when that item changes.
      what: A note's links and a page section's text name Rust items by `code:` links, and each tie is stamped with its item's fingerprints when it is written.
      details: |
        A link is `code:<path>::<item>`, such as
        `code:crates/reef/src/outline/rust.rs::Rust::items`. `<T as Trait>::m` picks a trait's
        method, `T::Variant` or `T::field` one member of a type, which the tie watches alone, and
        `?body` asks the tie to watch the body.

        It goes in a note's `links:`, or in the text of a page section, where a section is the span
        of a heading.

        The writer's checkout stamps it, as C177's notes are stamped:
        - A note's `written` gains each item's fingerprints.
        - Store pages keep their stamps in a new `TieRow`, keyed by project, plan, page and anchor.
        - The post-commit hook stamps a repo doc's section again when a commit changes its text.

        As built: `reef_model::code` reads a link (`CodeLink`, its name percent-decoded so a markdown
        link writes `<T%20as%20Trait>::m`) and holds a tie's stamp (`Tie`: the item's name as
        resolved, its kind and both prints, whatever it watches), with `Fingerprint` and `ItemKind`
        moved there from reef-api. `reef_api::code::resolve` finds one item, or offers the three
        closest plain names by edit distance, or each item a shared plain name finds. A section is the
        text under its nearest heading, up to the next of any level, and the lead text is anchor
        `""` (`reef_render::markdown::sections`); a page draws a tie as a span leading nowhere until
        C191. The CLI resolves from the worktree on disk for notes and pages, and from the commit's
        tree in post-commit (`crates/reef/src/tie.rs`), refusing an unresolved link before anything is
        sent, while the hook says it and leaves it out. `TieRow` joins the schema last, keyed by
        `<home>\n<path>\n<anchor>` in the plan's partition, a project's pages under the empty plan;
        `Store::put_ties` keeps a section whose text print is unchanged, stamps any other anew and
        drops a stored one not sent, and a page's removal drops its rows. `reef link ls` lists them.
    acceptance:
    - unit: A `code:` link parses, one naming a variant or field included, and one naming no item is a problem that names the closest items
      status: met
      test: crates/reef-model/src/code.rs::tests::a_code_link_parses, crates/reef-api/src/code.rs::tests::a_link_naming_no_item_names_the_closest, crates/reef-render/src/markdown.rs::tests::a_section_runs_to_the_next_heading_of_any_level
    - integration: A put stamps its ties
      status: met
      test: central/reef-service/tests/cli.rs::a_put_stamps_its_ties
    - integration: A commit that changes a repo doc's section stamps it again
      status: met
      test: central/reef-service/tests/hooks.rs::a_commit_that_changes_a_docs_section_stamps_it_again
  - id: C188
    kind: feature
    title: Sections flagged when their code changes
    status: done
    needs:
    - C187
    docs:
    - design/code-ties.md#judging
    description:
      why: A tie's stamp says nothing until something compares it with the code as it is now.
      what: A section whose watched fingerprint differs at the plan's newest ingested commit is flagged changed, gone or moved wherever it is read, until it is confirmed.
      details: |
        A section is not judged until its writer's commit has been ingested on the plan's branch.
        Its flag says:
        - *changed*
        - *gone*
        - *moved*, when the same body is found under another name or path, or failing that the one
          item of the same kind and name, which X9 found 2 of 16 moves by

        It shows in `ls`, `get`, search hits, next_task's notes, the app and `check`, and it never
        refuses a write. `reef link confirm`, or the note tool's `confirm`, clears it.

        A stamp whose commit a rebase rewrote is never reached by the branch's newest commit, so it
        isn't judged until it is stamped again; C177's notes have the same gap.

        As built: the rules are `reef_service::tied` (`judge_tie`, `Places::moved_to` and check's
        messages), and the store reads are `service/judging.rs`. Those reads find the newest commit
        through `plan_code`, or the project's own branch, and walk back over the ingested commits'
        parents. A `CodeCache` keeps the parents in memory, and the places of the newest commit's
        items, which are read only when a tie's item is gone. As with C177, an item as it was at the
        stamp's commit is fresh, so a writer's uncommitted edit isn't flagged. A flag is a
        `FlaggedTie` (`reef_model::code`). It is carried by `StoredNote.flagged`,
        `SearchHit.flagged`, `StoredTies.flagged` and `BookNote.flagged`. It is said beside C177's
        stale paths in `note ls` and `get`, search hits, `recall::line` and a note's page and badge
        in the app, and at the end of its tie's line in `reef link ls`. `check` lists each as a
        note's, page's or doc's problem. A page section's flags reach the app with C191's sidebar.
        `reef link confirm <PATH>[#ANCHOR]` resolves a page's or a repo doc's sections in the
        worktree and sends `TiesPut.confirm`, which stamps the named sections anew even where their
        text is unchanged.
    acceptance:
    - integration: A signature tie flags on a changed parameter, and not on a changed body, comment or format
      status: met
      test: central/reef-service/tests/cli.rs::a_signature_tie_flags_on_a_changed_parameter_alone, central/reef-service/src/tied.rs::tests::a_tie_flags_what_it_watches
    - integration: A body tie flags on a token change only
      status: met
      test: central/reef-service/tests/cli.rs::a_body_tie_flags_on_a_token_change_alone
    - integration: A tie naming a variant or field flags on that member alone, not its siblings
      status: met
      test: central/reef-service/tests/cli.rs::a_member_tie_flags_on_its_member_alone
    - integration: A moved or renamed item is offered as the tie's new place
      status: met
      test: central/reef-service/tests/cli.rs::a_moved_item_is_offered_as_its_ties_new_place, central/reef-service/src/tied.rs::tests::a_gone_item_is_found_where_it_alone_matches
    - integration: Confirming a section clears its flag
      status: met
      test: central/reef-service/tests/cli.rs::confirming_a_section_clears_its_flag
    - integration: A section isn't judged before its writer's commit is ingested
      status: met
      test: central/reef-service/tests/cli.rs::a_section_isnt_judged_before_its_writers_commit_is_ingested, central/reef-service/src/tied.rs::tests::what_cant_be_told_yet_flags_nothing
  - id: C189
    kind: feature
    title: Ties kept current at commit
    status: done
    needs:
    - C188
    - C175
    docs:
    - design/code-ties.md#ties-at-commit
    description:
      why: Flags left for people to clear add work to every change, and the agent that changed the code knows best whether a section still holds.
      what: Finishing a node lists the sections tied to items its diff changed, and the agent updates or confirms each before the commit, so people see only what is left.
      details: |
        Finishing a node lists the sections tied to items its diff changed in a way their ties
        watch. next_task's finishing steps say to update or confirm them. Stop holds the turn once,
        naming those still unconfirmed and unchanged, and never twice.

        As built, all on the client, from the node's own checkout. Nothing waits on an ingest, and
        the service gains no route:
        - **`reef link changed`** lists the sections that wait (`reef::tie::untended`). It reads the
          node's two sides from `capture::sides`: the base a capture diffs from, and the worktree
          written as a seal writes it. It finds the paths a grammar reads whose blob changed, and
          resolves each tie on them on both sides with a `Resolver` over the trees' blobs. The ties
          are the plan's pages' and repo docs' sections, its project's pages' and the notes the plan
          reads.
        - **`tie::waiting`** is the rule, by `CodeLink::watched`, which `reef_service::tied` now
          shares. An item the node added waits on nothing, and neither does one whose watched print
          is as the node found it, or one whose stamp already holds the print it watches now (an
          edit, a put or a confirm since). Anything else is `changed`, or `gone`, which needs an edit
          since its link no longer resolves.
        - **Each listed section names what clears it:** `reef link confirm <path>#<anchor>
          [--scope project]` or `reef note confirm <name> [--scope …]`.
        - **next_task's steps** carry `task::tied` after the work and before the node is marked
          done.
        - **Stop** (`hook::held_open`) holds a loop's turn once, at the node's end, on a turn no Stop
          hook kept going, and joins this reason to C155's background work in the one block. A
          failure to read the stamps is said, and holds nothing. A service older than ties keeps no
          stamps (`Client::ties_if_served`), so nothing waits against it.
        - A round's steps were left as they were, since Stop's hold covers a round too.
    acceptance:
    - integration: A signature change holds Stop once, and holds it no more once the section is confirmed
      status: met
      test: central/reef-service/tests/hooks.rs::a_signature_change_holds_stop_once_until_its_sections_are_confirmed
    - integration: A change to a body or a comment alone holds nothing
      status: met
      test: central/reef-service/tests/hooks.rs::a_body_or_comment_change_holds_nothing, crates/reef/src/tie.rs::tests::a_tie_waits_on_what_the_node_changed_of_what_it_watches
    - unit: next_task's finishing steps name the tied sections
      status: met
      test: crates/reef/src/task.rs::tests::a_nodes_steps_name_its_tied_sections, crates/reef/tests/skill.rs::the_skill_says_to_keep_tied_sections_in_step
  - id: C190
    kind: feature
    title: Ties suggested
    status: done
    needs:
    - C187
    docs:
    - design/code-ties.md#suggested-ties
    description:
      why: A tie written by hand is one its writer remembered, and most sections that name an item never get one.
      what: '`reef link suggest` offers a tie for each backticked name in a node''s own text that resolves to exactly one item of the repo, or to several of which the node changed one, and `reef link accept` writes the link and stamps it.'
      details: |
        It offers:
        - backticked names that resolve to exactly one item
        - items a node changed that the node's own new notes or sections name

        As built: a name finds an item by its plain name after any of the modules above it in
        order, so a `pub use` that lifts an item past modules (`index::Index`) finds it too and
        makes the name ambiguous where another crate has one. A name of one part must be
        capitalised or hold an `_`, and the node's changes only choose among the items a name
        finds, which run on C190's own text took its offers from about ninety, mostly noise, to
        about sixty, nearly all right. A bare run reads the node's own
        text: changed sections of repo docs its diff changed (not the plan's export nor
        `.claude/`), every
        section of pages edited since it started, and notes linking it; a place
        (`PATH[#ANCHOR]`, `note:<NAME>`) reads that whole. Accepting makes the section's first
        backticked writing of the name the link (a page put, a doc written and stamped from the
        worktree) or adds it to a note's `links:`. Offers left alone are forgotten, so Stop holds
        nothing for them; next_task's steps ask for them after the note and before the commit.
        The command group is `reef link`, renamed from `reef tie` with it.
    acceptance:
    - unit: An offer is made only for a name that resolves to exactly one item
      status: met
      test: crates/reef/src/tie/suggest.rs::tests::an_offer_is_made_only_for_a_name_of_one_item
    - integration: An accepted offer is stamped
      status: met
      test: central/reef-service/tests/hooks.rs::an_accepted_offer_is_stamped
  - id: C191
    kind: feature
    title: A section's code in the app
    status: done
    needs:
    - C188
    - C173
    docs:
    - design/code-ties.md#a-sections-code-in-the-app
    description:
      why: A reader of a note or a page can't see the code it describes, nor what changed in a flagged item since the section was written.
      what: A note's page and a page section's sidebar list their tied items, each opening its source highlighted, and a flagged one its diff since its stamp with a Confirm button.
      details: |
        Each item opens its source from the store, highlighted with C126's syntect
        (`reef-render/src/highlight.rs`). No repo is read.

        As built:
        - **The section's sidebar** is a panel at the docs pane's right edge, opened by a mark in
          each tied heading: how many items it ties, and how many are flagged. A note's page
          lists its items under **Code** below its text.
        - **The code comes with the chapter.** `Service::chapter` fills `ChapterText.code`, each
          tied section's `SectionCode` of `TiedItem`s, and `reef_render::tied::mark_headings`
          puts the marks in the headings. `service/tied_code.rs` finds where a chapter keeps its
          ties: the plan's page, its project's, a repo doc, or a note's page's nearest note.
        - **An item opens through `calls::tied_source`.** Its source is read at the judged head,
          highlighted by its file's extension. A flagged one's diff runs from its stamp's commit to
          today with `reef_api::diff::line_hunks`, the CLI's capture differ moved into reef-api
          behind its `diff` feature, numbered as its file's lines are. It is drawn by the Changes
          tab's `Diff`, which takes no comment without a node.
        - **Confirm stamps one tie** (`calls::confirm_tie`) at the commit it showed, refused once a
          newer one is ingested, and for a gone or moved item. The tie keeps that commit as its
          own, in a new `Tie.commit`, which judging takes over its section's or note's. So its
          siblings stay flagged, a later change diffs from it, and `reef link ls` names it.
          - A section's is one row rewritten by `Store::confirm_tie`.
          - A note's is a put over the version read, in its own scope.

          A checkout's stamp has no own commit, so `reef link confirm` or an edit resets it.
    acceptance:
    - feature: The tied items are listed, and each opens highlighted
      status: met
      test: central/reef-app/check.py::c191_tied_items_open_highlighted, central/reef-app/tests/app.rs::a_chapter_lists_its_tied_code_and_opens_it_highlighted, central/reef-app/tests/code.rs::a_sections_items_are_listed_flagged, crates/reef-render/src/tied.rs::tests::marks_go_in_their_headings
      evidence:
      - reef-app-code-light.png
      - reef-app-code-dark.png
      - reef-app-code-note.png
    - feature: A flagged item shows its diff since its stamp, and can be confirmed
      status: met
      test: central/reef-app/check.py::c191_a_flagged_item_shows_its_diff_and_confirms, central/reef-app/tests/app.rs::a_flagged_item_shows_its_diff_and_confirms, central/reef-app/tests/code.rs::a_changed_item_draws_its_diff_confirm_and_source, central/reef-app/tests/code.rs::a_gone_item_wants_an_edit_and_offers_no_confirm
      evidence:
      - reef-app-code-flagged-light.png
      - reef-app-code-flagged-dark.png
      - reef-app-code-confirmed.png
    - integration: The code is read from the store alone
      status: met
      test: central/reef-app/tests/app.rs::tied_code_is_read_from_the_store_alone
  - id: C192
    kind: feature
    title: Edges between items
    status: done
    needs:
    - X10
    - C186
    docs:
    - design/code-ties.md#the-code-graph
    description:
      why: The code graph and the tests found by reach need edges between items, and an ingest keeps only the items.
      what: Each ingest keeps the contains, calls, uses and implements edges between items, resolved from the parse as X10 chose, with maybe edges where a call leaves several fns, and the service serves an item's callers and callees.
      details: |
        X10 chose the parse ([What X10 found](../../../design/code-ties.md#what-x10-found)): its typed
        way, in `spikes/x10-edges/src/resolve.rs`. A call resolves by its file's `use` lines and
        module paths, `pub use` lines followed, and a method by its receiver's type, read from
        `self`, params, fields, `let`s, what a call returns, `?` and `unwrap`. An untyped receiver's
        method whose name std defines is std's (`x10-edges std-names`). Uses and implements resolve
        their types' paths as calls do.

        - A site left with one fn is a call edge, and one left with several a maybe edge to each,
          which the graph draws faint and reach follows.
        - The CLI resolves a commit's edges as it ingests it, every other blob's parse kept in a
          cache by blob. It resolves again the changed blobs' sites and each site whose callee's
          name an item of theirs has, before or after: X10 measured 8-98 ms a commit on this repo
          and 22-185 ms on shoal.
        - Fix what X10 found the parse getting wrong: a `let`'s name is in scope only after its
          statement, a closure's params are locals, a tuple or tuple-struct pattern's names take
          their types, and a path's last resort reaches only the crates the caller's crate depends
          on.

        The targets, on X10's judged sample (`spikes/x10-edges/judged.toml`, scored by
        `x10-edges score`): call edges at least 95% precise on both repos, finding at least 90% of
        this repo's calls and 80% of shoal's; with the maybe edges, at least 95% of each.

        As built ([As built](../../../design/code-ties.md#as-built)): the facts, the resolver, each crate's
        reach and the incremental update in `crates/reef/src/outline/rust/` (`facts.rs`,
        `resolve.rs`, `reach.rs`, `edges.rs`), behind `Grammar::edges`; the ingest sends them and
        `reef code edges` reads an item's both ways (`crates/reef/src/code.rs`). Each file's edges
        out are a set kept once by its SHA-256 (`CodeEdgesRow`), and each commit keeps its files'
        sets' ids (`CodeCommitEdgesRow`), both appended last, so the data directory carries over.
        X10's rule for what a commit resolves again missed a field's type changed and a re-export
        moved, so a changed file's names are those of the items it added, removed or reshaped and of
        its changed `use` and `mod` lines, and a reference resolves again where it writes one or its
        item reads its types through one. An outcome kept into a changed file moves to its item's
        new place. On X10's sample: call edges 100% precise on both repos, finding 100% of this
        repo's calls and 88% of shoal's, and with the maybe edges 100% and 98%
        (`spikes/x10-edges/runs/c192.md`). Over this repo's last 30 commits, each update read as a
        whole resolve.
    performance:
      labels:
      - C186
      - With edges
      metrics:
      - name: One commit's ingest, ms
        key: code-ingest-ms
        unit: ms
        before:
        - 51.1
        - 18.1
        - 63.8
        after:
        - 120.1
        - 64.0
        - 133.3
      - name: A whole ingest of this repo, ms
        key: code-ingest-whole-ms
        unit: ms
        before:
        - 1055.2
        - 1054.4
        - 1061.9
        after:
        - 1513.9
        - 1512.3
        - 1521.2
      note: |
        One sitting on an AMD Ryzen 9 9950X, as C186 measured, against a release `reef-serve` built
        with `embedded` on scratch data, shoal in-process on one core, and a release `reef`, each
        timed from the process's start to its answer, `find-project` and sign-in included. The
        before figures are C186's. The whole ingest is of this repo at 7a66983 (452 Rust files, all
        sent, 56,692 edges), three rounds, each into a fresh project of its own clone. A commit's
        ingest is ten commits that each add a fn to one file of a clone already ingested, `cli.rs`
        and `api.rs` among them, one blob and one edge set sent each but for those two, which an
        aborted run had sent already; each resolved 3 to 3,507 of its 154,710 references again.
    acceptance:
    - integration: The edges meet X10's targets on its sample checked by hand
      status: met
      test: crates/reef/tests/x10_sample.rs::the_edges_meet_x10s_targets, crates/reef/src/outline/rust/edges.rs::tests::edges_are_resolved_by_names_and_types
    - integration: A commit updates the edges without a whole ingest again
      status: met
      test: central/reef-service/tests/cli.rs::a_commit_updates_the_edges_without_a_whole_ingest, crates/reef/src/outline/rust/edges.rs::tests::a_commit_updates_the_edges_as_a_whole_resolve_would, crates/reef/tests/edges_history.rs::incremental_edges_match_a_whole_resolve_over_this_repos_history
    - perf: One commit's ingest, edges included, takes at most 250 ms (code-ingest-ms)
      metric: code-ingest-ms
      at-most: 250.0
  - id: C193
    kind: refactor
    title: C193 The canvas drawn over any graph
    status: done
    docs:
    - design/code-ties.md#the-code-graph
    description:
      why: '`reef-draw`''s `Scene` and `markup`, and the app''s `Diagram`, read a plan''s fields, so the canvas can draw nothing but a plan.'
      what: The canvas draws any graph whose boxes give their own label, kind and badges, with the layout, camera, groups and search it gives the plan.
    acceptance:
    - feature: The plan canvas draws as before (`central/reef-app/check.py`)
      status: met
      test: central/reef-app/check.py
    - unit: A graph that isn't a plan lays out and draws
      status: met
      test: crates/reef-draw/src/boxes.rs::tests::a_graph_that_isnt_a_plan_lays_out_and_draws
  - id: C194
    kind: feature
    title: The code graph
    status: done
    needs:
    - C192
    - C193
    - C191
    docs:
    - design/code-ties.md#the-code-graph
    description:
      why: A code base of about 10k items can't be followed file by file, and nothing shows how its items connect.
      what: A Code view, a fourth beside Graph, Docs and Timeline, opens crates, then modules, then a module's items with their edges, the rest faded around them, badged by ties and flags, and a click shows an item's source, sections and the tests that reach it.
      details: |
        The Code view is a `Main` pane variant. It goes one level at a time: crates, then modules,
        then a module's items with their edges and their outside neighbours faded. This repo has
        about 10k items, and the canvas has been tried on up to 366 nodes.

        Settled with the user in this node's plan:
        - Code joins C181's turn, after the timeline, so it moves to the sidebar as the other views
          do.
        - An item's tests are every test fn that reaches it, found live by a walk back over the
          commit's edges; [C195](overview.md) keeps them per ingest and adds the step from a trait's
          fn to its impls'.

        As built ([As built](../../../design/code-ties.md#as-built)):
        - **The service** indexes a commit's code once (`central/reef-service/src/code_graph.rs`,
          `Index`), a crate being a package's directory and its modules' first segment, and keeps
          the newest commit's per project. `Service::code_graph` answers one level
          (`reef_api::CodeGraph`): its focus box, holding what it opens, then the boxes outside
          joined to them by a call, a use or an implements, each badged by the ties of the plan's
          pages, its project's and the reader's notes naming it. `Service::code_item` answers an
          item's panel: its source highlighted, its sections, the tests reaching it
          (`Index::tests_reaching`) and its edges.
        - **The app** (`central/reef-app/src/code_graph/`) draws a level with `Scene::of`, its focus
          the root and its neighbours ghosts, through the canvas's own `Diagram`, so reef-draw,
          reef-model, reef-layout and reef.js are unchanged. Its state is made once in `Canvas`, so
          the level, camera and selection carry over between the panes, and the level and the item
          are kept per plan. A section in the panel opens in the docs beside the graph, and a test or
          an edge's other end opens its module with it selected.
    performance:
      labels:
      - Before
      - Code graph
      metrics:
      - name: The largest module's layout, ms
        key: code-graph-layout-ms
        unit: ms
        after:
        - 3.0
        - 2.8
        - 5.7
      note: |
        `check.py --release --only=c194_the_largest` against a release build of the app on an AMD
        Ryzen 9 9950X, headless Chromium: this repo at C193 (04a5f0b, 15,712 items, 82 crates, 675
        modules) cloned and ingested, its largest module by items, `reef::cli` (275 items, drawn with
        the 331 items around it as 607 boxes and 875 arrows), opened ten times on a fresh page each,
        each layout's `data-layout-ms` read: `Scene::of`, timed as the plan's layout is. Natively
        (`cargo run --release -p reef-app --example code_layout`), `reef::cli` takes 0.9 ms and
        `reef_service::api`, the most arrows at 739 boxes and 1,629, 5.1 ms.
    acceptance:
    - feature: Each level opens
      status: met
      test: central/reef-app/check.py::c203_crates_and_modules_open_in_place, central/reef-app/check.py::c194_code_moves_to_the_sidebar, central/reef-app/tests/app.rs::the_code_graph_opens_crates_and_modules_in_place, central/reef-service/src/code_graph.rs::tests::an_open_module_holds_its_items
      evidence:
      - reef-app-c194-crates-light.png
      - reef-app-c194-crate.png
      - reef-app-c194-module-light.png
      - reef-app-c194-module-dark.png
    - feature: Tied and flagged items are badged, and a click shows an item's source, sections and tests in the sidebar
      status: met
      test: central/reef-app/check.py::c194_items_are_badged_and_open, central/reef-app/tests/app.rs::an_item_shows_its_source_sections_and_tests, central/reef-app/tests/diagram.rs::the_code_graph_draws_open_crates_and_counted_arrows, central/reef-service/src/code_graph.rs::tests::tests_reaching_an_item
      evidence:
      - reef-app-c194-item-light.png
      - reef-app-c194-item-dark.png
      - reef-app-c194-section-docs.png
      - reef-app-c194-side.png
    - perf: The largest module of this repo lays out in at most 100 ms (code-graph-layout-ms)
      metric: code-graph-layout-ms
      at-most: 100.0
  - id: C195
    kind: feature
    title: Tests found by reach
    status: done
    needs:
    - C192
    docs:
    - design/code-ties.md#tests-and-the-code-they-reach
    description:
      why: A change can't run only the tests it needs while nothing says which tests reach which items, and C194's walk back misses a test that reaches an impl's method through its trait's own fn.
      what: Each test fn's reach, through call, maybe and use edges and from a trait's own fn to its impls', is kept for each branch's newest commit as its ingest lands, and an item names the tests that reach it from what was kept.
      details: |
        [C194](overview.md) finds the tests that reach an item live, when its panel opens: a walk back
        over the commit's calls, maybe calls and uses, stepping only through fns
        (`Index::tests_reaching`, `central/reef-service/src/code_graph.rs`). What is left here is
        the step it doesn't take and keeping the result:

        - A generic or `dyn` call's edge goes to the trait's own fn, so reach steps from it to each
          impl's of it, by the implements edges.
        - Each ingest keeps each test fn's reach, so `reef test --affected` ([C197](overview.md)) and
          the panel read it rather than walk.

        X10 found that with the maybe edges ([C192](overview.md)) the parse finds 96-100% of the calls
        it can see. What no edge sees, an operator's impl, a `Drop`, a `Deref` or the calls a macro
        writes, is coverage's ([C196](overview.md)).

        Settled with the user in this node's plan: reach is kept in the store for each branch's
        newest ingested commit, written over as the branch moves on, and any other commit's is walked
        as it is read. Sized from X10's call sites first (about 7 MB for this repo, 86% of it in 165
        broad tests sharing one core), so keeping every commit's would store most of it again on
        most commits.

        As built ([Reach as built](../../../design/code-ties.md#reach-as-built)):
        - **The walk** goes forward from each test fn (`Index::reach_of`,
          `central/reef-service/src/code_graph/reach.rs`), and C194's walk back is gone:
          `Index::tests_reaching` reads the index's reach.
        - **The store** keeps a commit's reach as one range of its project's partition in a new
          table, `CodeReachRow` (`central/reef-service/src/store/reach.rs`), added after every other
          table, so europa's upgrade reads it as added. Its own row, written last, says how many
          test rows it has, and the walk's and edges' versions.
        - **The service** keeps it in a task the edges' route starts once it has answered
          (`Service::keep_reach`, `central/reef-service/src/service/reach.rs`), one at a time for
          each project, letting go of every commit's that is no branch's newest;
          `Service::reach_settled` waits for the keeps pending, for tests and for C197.
        - **This repo at C194** (`this_repos_reach_is_kept_timed`, release): 1,161 test fns,
          686,367 items reached in all (median 32, p90 3,462), 14.9 MB a kept commit, twice X10's
          estimate, since the uses edges and the trait step widen the broad tests. The keep takes
          241 ms after the ingest answers, and the kept reach reads back in 32 ms. C197's broad tests
          reach about 3,500 items each, so they will run on most changes.
    acceptance:
    - integration: A test that reaches an impl's method only through its trait's own fn is named
      status: met
      test: central/reef-service/tests/cli.rs::an_impls_method_is_reached_through_its_traits_fn, central/reef-service/src/code_graph/reach.rs::tests::an_impls_method_is_reached_through_its_traits_fn
    - integration: Each ingest keeps each test fn's reach, and an item's tests are read from it
      status: met
      test: central/reef-service/tests/cli.rs::each_ingest_keeps_its_tests_reach, central/reef-service/tests/common/code_cases.rs::reach_is_kept_for_a_commit_and_let_go
  - id: C196
    kind: feature
    title: Tests found by coverage
    status: done
    needs:
    - C186
    - C107
    docs:
    - design/code-ties.md#tests-and-the-code-they-reach
    description:
      why: Reach through call edges misses calls it can't see, such as a trait object's, and test runs record no commit, so a map's age is unknown.
      what: '`reef test --map` runs the suite under nextest with coverage and keeps the items each test ran at HEAD''s commit, newest per branch, and every test run records its commit.'
      details: |
        It runs under nextest with `-C instrument-coverage` and a profile for each process.
        llvm-cov's exported regions are matched to item spans, and each test keeps the items it
        ran at that commit.

        Settled with the user in this node's plan: a dirty worktree is mapped anyway, kept at HEAD
        and marked dirty, and central keeps each branch's newest map, keeping one letting go of the
        one its branch kept before.

        As built ([Coverage as built](../../../design/code-ties.md#coverage-as-built)):
        - **The client** (`crates/reef/src/test_run/map.rs`): `--map` finds the toolchain's
          `llvm-profdata` and `llvm-cov` first, else says `rustup component add llvm-tools` and
          runs nothing. A rustc wrapper instruments only the checkout's own crates, since
          `RUSTFLAGS` would have replaced central's `-Ctarget-cpu=native`, and the build goes to
          `<target>/reef-map/target`. A target runner gives each test's processes a profile
          directory of its own, from nextest's `NEXTEST_BINARY_ID` and `NEXTEST_TEST_NAME`. Each
          test's profiles are merged into a sparse text profile as it ends; one `llvm-cov export`
          a binary places each function in the innermost item holding its first code region.
        - **The store** keeps a map as one range of its project's partition in a new table,
          `CodeCoverageRow`, added after every other (`central/reef-service/src/store/coverage.rs`):
          a row a test, keyed by nextest's binary id and name, with its own fn and items by file,
          then the commit's own row. `PUT` and `GET .../code/commits/{commit}/coverage` keep and
          read it.
        - **Runs record their commit** as `commit` on `OpenRun` and `TestRun`, a JSON field of the
          rows they are kept in, so no table changed.
        - **Live on this repo**, a debug `reef`: reef-api's 102 tests to 419 items in 9.2 s cold and
          1.2 s warm; the CLI crate's lib, 223 tests to 1,057 items in 27.5 s cold and 9.8 s warm.
          europa's central is older than maps, and `reef test --map` says so, naming what it made.
    acceptance:
    - integration: The map is kept
      status: met
      test: central/reef-service/tests/test_runs.rs::the_map_is_kept (ignored without cargo-nextest and llvm-tools; run with -- --include-ignored), central/reef-service/tests/common/code_cases.rs::coverage_is_kept_for_a_commit_and_let_go, crates/reef/src/test_run/map.rs::tests::functions_are_matched_to_their_innermost_items
    - integration: Test runs record their commit
      status: met
      test: central/reef-service/tests/test_runs.rs::test_runs_record_their_commit, crates/reef-api/src/test_run.rs::tests::a_run_kept_before_commits_reads_with_none
    - integration: With no llvm tools, it says what to install and runs nothing
      status: met
      test: central/reef-service/tests/test_runs.rs::with_no_llvm_tools_the_map_runs_nothing, crates/reef/src/test_run/map.rs::tests::missing_tools_name_the_component_to_install
  - id: C197
    kind: feature
    title: Only the tests a change needs
    status: done
    needs:
    - C195
    - C196
    docs:
    - design/code-ties.md#tests-and-the-code-they-reach
    description:
      why: A change to one fn reruns the whole suite.
      what: '`reef test --affected` runs under nextest only the tests whose reach or coverage holds an item changed since the base, with fallbacks by package, and says which maps it read and how old each is.'
      details: |
        Settled with the user in this node's plan:
        - **Changed tests only,** not every test of a changed test file: a test whose own fn
          changed or is new runs, a changed helper reaches its tests through the maps, and a test
          no map knows always runs.
        - **The fallback by package:** a changed file no map speaks for runs its package's tests
          and its dependents'; a cargo file runs the whole suite; a file outside every package the
          run builds, such as `docs/` and `plan/`, is left out.
        - **Safety by replay, coverage as the truth:** this repo's commits were each committed
          green, so whole runs at them would fail almost nothing. So at each of the last 100,
          `reef-api` is mapped, and each test that ran an item the commit changed must be chosen
          from its parent, by reach and the parent's map.

        As built ([Affected as built](../../../design/code-ties.md#affected-as-built)):
        - **The client** (`crates/reef/src/test_run/affected.rs`): the base is `--affected=`'s,
          else the node's start carried forward, else HEAD. Each changed line names its innermost
          item on its side; a field names its type, a holder's own line every item it holds, blank
          lines and comments nothing. nextest lists the tests, the user's filters applied, and one
          filterset runs those chosen.
        - **Each map is read against its own commit too,** so an older map runs more, never fewer.
        - **The service** answers `POST …/code/maps`, the reach and the coverage map that stand
          for HEAD, its own else its branch's newest, and `POST …/code/commits/{commit}/reaching`,
          the tests reaching a set of items, with every test fn (`service/affected.rs`). No table.
        - **A changed macro's definition falls back to its package,** found in the replay: a test
          macro's edit, `suite!` in `tests/store.rs`, had run both workspaces whole.
        - **Replayed** over the 100 commits from 5dfab76 to aefcc7d
          ([affected-replay](note:affected-replay)): 35 changed an item a `reef-api` test ran,
          253 such tests, and none was left out; reach alone left out 8, serde tagging tests whose
          code a derive writes, which the parent's map chose.
    performance:
      labels:
      - Every test
      - Affected
      metrics:
      - name: The repo's test fns run on the median commit, %
        key: affected-share
        unit: '%'
        before: 100.0
        after:
        - 26.4
        - 0.0
        - 70.0
      - name: reef-api's tests run on the median commit, %
        key: affected-share-reef-api
        unit: '%'
        before: 100.0
        after:
        - 0.0
        - 0.0
        - 23.8
      note: |
        `the_last_100_commits_replayed` (`central/reef-service/tests/cli.rs`) over this repo's 100
        commits from 5dfab76 to aefcc7d, each chosen from its parent: before, `reef test` ran every
        test; after, each figure is `[median, p10, p90]` over the commits. The repo's are test fns of
        both workspaces' members chosen by reach and the fallbacks, the whole suite on 8 commits
        (7 a `Cargo.lock`, one a package's `Cargo.toml`), mean 34.5%. `reef-api`'s are its tests
        chosen with reach and the parent's map, mean 11.7%, and a median of 11.1% on the 35 commits
        that changed an item one of them ran. 631 s in a debug build, 2026-12-05.
    acceptance:
    - integration: A change to one fn runs only the tests that reach it
      status: met
      test: central/reef-service/tests/test_runs.rs::a_change_to_one_fn_runs_only_the_tests_that_reach_it (ignored without cargo-nextest; run with -- --include-ignored), central/reef-service/tests/cli.rs::the_tests_reaching_an_item_are_read, crates/reef/src/test_run/affected.rs::tests::a_fns_line_names_the_fn
    - integration: A changed file with no map runs its package's tests and its dependents', a cargo file the whole suite
      status: met
      test: central/reef-service/tests/test_runs.rs::a_changed_file_with_no_map_runs_the_whole_suite (ignored without cargo-nextest; run with -- --include-ignored), crates/reef/src/test_run/affected.rs::tests::unmapped_files_fall_back_by_package, crates/reef/src/test_run/affected.rs::tests::a_macros_definition_falls_back_to_its_package
    - integration: Replaying the last 100 commits leaves out no test that ran an item the commit changed, by `reef-api`'s maps at it and its parent
      status: met
      test: 'central/reef-service/tests/cli.rs::the_last_100_commits_replayed (ignored: needs cargo-nextest, llvm-tools and shoal beside reef; run with -- --ignored --nocapture), central/reef-service/tests/test_runs.rs::a_map_selects_what_reach_misses'
    - perf: It runs at most half of the repo's test fns on the median commit (affected-share)
      metric: affected-share
      at-most: 50.0
- id: M21
  kind: milestone
  title: The code view
  needs:
  - M20
  docs:
  - design/code-view.md
  description:
    why: The Code view swaps its whole level on each click, so a flow must be held in one's head, and it can't find code by meaning nor show signatures or where values go.
    what: Crates and modules open in place, fns show their signatures and async, code is searched by words and meaning, and a fn's calls and a value's path are graphed.
  nodes:
  - id: C203
    kind: feature
    title: Crates and modules opened in place
    status: done
    docs:
    - design/code-view.md#opened-in-place
    description:
      why: A click on a crate or module swaps the whole level for the next, so a flow across modules has to be held in the reader's head.
      what: The Code view is one canvas whose crates and modules open and close in place, arrows joining what is shown, and going to an item, Find's best hit by name and path among them, opens its way to it.
      details: |
        Settled with the user in this node's plan: **Find** searches every crate, module and item
        of the commit by name and path in the service (`/app/code-find`, exact, then prefix, then
        contained, shortest paths first), and Enter goes to the best hit, opening its way, until
        [C206](overview.md) searches code by words and meaning.

        As built ([As built](../../../design/code-view.md#as-built)): the app sends the crates and modules
        open (`CodeOpen`, a line per id) and the service answers every crate, each open crate's
        modules and each open module's items, each edge drawn between the nearest boxes shown that
        hold its ends and counted. A click flips a box in the open set and keeps it where it was on
        screen; going to an item opens its crate and module, closing nothing, selects it and centres
        on it. A selection fades all but its arrows and their ends. The open set, the selection and
        the camera are kept per plan. reef-draw, reef-model, reef-layout and reef.js are unchanged.
    performance:
      labels:
      - Before
      - Opened in place
      metrics:
      - name: This repo's crates with its three largest modules open, laid out, ms
        key: code-graph-open-ms
        unit: ms
        after:
        - 21.9
        - 21.2
        - 24.2
      note: |
        `check.py --release --only=c203_the_largest` against a release build of the app on an AMD
        Ryzen 9 9950X, headless Chromium: this repo at C203's start (a5ac1f0, 16,446 items, 83
        crates, 695 modules) cloned and ingested, its three largest modules by items
        (`reef_service::schema` 282, `reef::cli` 275, `reef_service::api` 274) kept open with their
        two crates, drawn as 1,180 boxes and 3,738 arrows, the page opened ten times afresh, each
        layout's `data-layout-ms` read: `Scene::of` and the arrows' counts, timed as the plan's
        layout is. An earlier run of the same build gave 21.7 ms (21.1 to 27.9). Natively
        (`cargo run --release -p reef-app --example code_layout` on the same answer, which the check
        saves as `c203-open.json`), it takes 17.3 ms (17.2 to 17.5).
    acceptance:
    - feature: A click opens a crate or module in place and a second closes it, the rest of the graph as it was
      status: met
      test: central/reef-app/check.py::c203_crates_and_modules_open_in_place, central/reef-app/tests/app.rs::the_code_graph_opens_crates_and_modules_in_place, central/reef-service/src/code_graph.rs::tests::an_open_crate_holds_its_modules, central/reef-service/src/code_graph.rs::tests::an_open_module_holds_its_items
      evidence:
      - reef-app-c203-closed-light.png
      - reef-app-c203-crate.png
      - reef-app-c203-module-light.png
      - reef-app-c203-module-dark.png
    - feature: An edge's other end, a test or a search hit opens its crate and module in place, selected, nothing closing
      status: met
      test: central/reef-app/check.py::c203_going_to_an_item_opens_its_way, central/reef-app/check.py::c194_items_are_badged_and_open, central/reef-app/tests/app.rs::code_find_opens_an_items_way, central/reef-service/src/code_graph.rs::tests::found_by_name_and_path
      evidence:
      - reef-app-c203-found.png
      - reef-app-c203-edge.png
    - feature: A selected item's arrows and the boxes at their ends are drawn full, the rest faded
      status: met
      test: central/reef-app/check.py::c203_a_selection_lights_its_arrows
      evidence:
      - reef-app-c203-picked-light.png
      - reef-app-c203-picked-dark.png
    - unit: An arrow joins the nearest shown boxes holding an edge's ends, counting each edge it stands for
      status: met
      test: central/reef-service/src/code_graph.rs::tests::an_arrow_joins_the_nearest_shown_boxes_counting_its_edges, central/reef-app/tests/diagram.rs::the_code_graph_draws_open_crates_and_counted_arrows
    - perf: This repo's crates with its three largest modules open lay out in at most 100 ms (code-graph-open-ms)
      metric: code-graph-open-ms
      at-most: 100.0
  - id: C204
    kind: feature
    title: A fn's signature kept
    status: done
    docs:
    - design/code-view.md#signatures
    description:
      why: An ingested fn keeps only its name, span and fingerprints, so nothing can say whether it is async, nor what it takes or returns.
      what: Each fn, method and trait fn keeps its async, const and unsafe, its params in order with their types, and its return type, served with its item and in the graph.
      details: |
        Settled with the user in this node's plan: a service refuses code read by a walker newer
        than its own (`known_version`), since an older service keeps a newer walker's items without
        what it adds, under the newer version, so the upgraded service would never be sent them.

        As built ([As built](../../../design/code-view.md#as-built-1)): the walker's `signature` reads
        each `function_item` and `function_signature_item` into `CodeItem`'s `signature`
        (`Signature`, `Param` in `crates/reef-api/src/code.rs`), each type on one line; the facts'
        walk reads none. `CODE_VERSION` is 2. `Index::item_node` gives a fn's `CodeNode` its
        signature, and a file's items and an item's panel carry the kept `CodeItem`. Every item's
        fingerprints are pinned as they were before the change.
    performance:
      labels:
      - Before
      - With signatures
      metrics:
      - name: One commit's ingest, ms
        key: code-ingest-ms
        unit: ms
        before:
        - 121.3
        - 84.2
        - 174.6
        after:
        - 127.0
        - 97.3
        - 162.6
      - name: A whole ingest of this repo, ms
        key: code-ingest-whole-ms
        unit: ms
        before:
        - 1510.8
        - 1471.5
        - 1527.4
        after:
        - 1510.8
        - 1507.3
        - 1513.5
      note: |
        One sitting on an AMD Ryzen 9 9950X, as C186 and C192 measured: a release `reef-serve`
        built with `embedded` on scratch data, shoal in-process on one core, `[search] semantic =
        false`, and a release `reef` built at C204's start (before) and with it (after), each
        ingest timed from the process's start to its answer. Whole: this repo at 7a66983 (452 Rust
        files, all sent, 56,680 edges), three rounds, each a fresh clone in a project of its own.
        One commit: ten commits each appending a fn to one file of a fresh clone already ingested
        (`cli.rs`, `api.rs`, `outline/rust.rs`, `client.rs`, reef-model's and reef-api's `lib.rs`,
        `store.rs`, `git.rs`, `book.rs`, `service.rs`), one blob and one edge set sent each, 1 to
        3,506 of 154,709 references resolved again. A second run of the new `reef` over the same
        ten in another clone gave 133.4 ms (71.9 to 175.7): the spread between commits is far wider
        than the change. C192 measured 120.1 ms (64.0 to 133.3) over ten commits of its own.
    acceptance:
    - unit: The walker reads async, const, unsafe, each param's pattern and type in order, and the return type, for free fns, methods, trait fns and trait impls' fns
      status: met
      test: crates/reef/src/outline/rust/code.rs::tests::a_fns_signature_is_kept_as_written, crates/reef/src/outline/rust/code.rs::tests::a_type_reads_on_one_line, crates/reef-api/src/code.rs::tests::a_signature_reads_back
    - integration: An ingest keeps a fn's signature, and a level's boxes and its panel serve it
      status: met
      test: central/reef-service/tests/cli.rs::an_ingest_keeps_a_fns_signature_and_serves_it
    - unit: Every item's fingerprints are as before, so no tie moves
      status: met
      test: crates/reef/src/outline/rust/code.rs::tests::every_items_fingerprints_are_as_before, crates/reef/src/outline/rust/code.rs::tests::fingerprints_are_stable
    - perf: One commit's ingest stays within 250 ms (code-ingest-ms)
      metric: code-ingest-ms
      at-most: 250.0
  - id: C205
    kind: feature
    title: Signatures and async drawn
    status: done
    needs:
    - C204
    docs:
    - design/code-view.md#signatures
    description:
      why: A fn's box shows its name alone, so what goes in and out of it, and whether it is async, takes opening its source.
      what: Each fn's box lists its params' names and types and its return type under its pills, which a toggle hides, and an async, const or unsafe fn is marked by a pill in its box and in its panel's heading.
      details: |
        Settled with the user in this node's plan: the rows sit **below the pill row**, after a rule
        across the box, so the name, the kind's badge and the pills draw exactly as before, and
        async, const and unsafe are **pills**, which stay when the toggle hides the rows.

        As built ([As built](../../../design/code-view.md#signatures)): `Boxes::rows` gives a box's rows,
        none by default, and `Scene::with_rows` lays a view out as `Scene::of` does once
        `markup::rows_sized` has made each box room for its rows, returning them beside the scene.
        Rows are sized by their characters in 11 px monospace, widen a box to at most 40, and a
        longer row's type is cut with `…`, its whole text its tooltip. The app's canvas draws them as
        `markup::rows_svg` does. reef-view's code (`Scene::of`, `sizes`, `diagram`, `BoxSize`,
        `Scene`) is unchanged, and so is reef.js, byte for byte.
    performance:
      labels:
      - Signatures hidden
      - Signatures drawn
      metrics:
      - name: This repo's crates with its three largest modules open, laid out, ms
        key: code-graph-open-ms
        unit: ms
        before:
        - 16.7
        - 16.4
        - 17.6
        after:
        - 16.9
        - 16.3
        - 18.1
      note: |
        `check.py --release --only=c203_the_largest,c205` against a release build of the app on an
        AMD Ryzen 9 9950X, headless Chromium: this repo at C205's start (f12fb76, 16,500 items, 83
        crates, 695 modules) cloned and ingested, its three largest modules by items
        (`reef_service::schema` 282, `reef_api::code` 277, `reef::cli` 275) kept open with their
        three crates, drawn as 1,241 boxes and 3,429 arrows, 354 signature rows when drawn. The page
        was opened ten times afresh with signatures hidden, then ten with them drawn, in one
        sitting, each layout's `data-layout-ms` read (`c205_signatures_drawn_lay_out`). C203's own
        check in the same run gave 17.4 ms (16.7 to 26.2) with them drawn. Natively
        (`cargo run --release -p reef-app --example code_layout` on the same answer), both take
        14.2 ms (14.1 to 14.4 hidden, 14.2 to 14.3 drawn).
    acceptance:
    - feature: Each fn's box lists its params' names and types and its return type, and a toggle hides them
      status: met
      test: central/reef-app/check.py::c205_fn_boxes_list_their_signatures, central/reef-app/tests/diagram.rs::the_code_graph_draws_signatures_as_reef_draw_does
      evidence:
      - reef-app-c205-signatures-light.png
      - reef-app-c205-signatures-dark.png
      - reef-app-c205-hidden.png
    - feature: An async fn is marked async in its box and its panel's heading, as const and unsafe fns are
      status: met
      test: central/reef-app/check.py::c205_fn_boxes_list_their_signatures, central/reef-app/tests/diagram.rs::the_code_graph_draws_signatures_as_reef_draw_does, central/reef-app/src/code_graph/mod.rs::marks
      evidence:
      - reef-app-c205-async-panel.png
    - unit: reef-draw sizes and draws a box's rows under its pills, and a plan's boxes draw as before
      status: met
      test: crates/reef-draw/src/boxes.rs::tests::a_boxs_rows_are_sized_and_drawn_under_its_pills, crates/reef-draw/src/boxes.rs::tests::a_plans_boxes_draw_as_before
    - feature: The plan canvas draws as before (`central/reef-app/check.py`), and reef.js is unchanged
      status: met
      test: 'central/reef-app/check.py (full run: 216 pass, C165''s known C199 failure aside), central/reef-app/tests/diagram.rs::every_view_draws_as_reef_view_does, cargo xtask wasm (reef.js byte-identical)'
    - perf: This repo's crates with its three largest modules open, signatures drawn, lay out in at most 100 ms (code-graph-open-ms)
      test: central/reef-app/check.py::c205_signatures_drawn_lay_out
      metric: code-graph-open-ms
      at-most: 100.0
  - id: X11
    kind: spike
    title: A model for searching code, priced
    status: done
    docs:
    - design/code-view.md#code-search
    description:
      why: Knowledge search's bge-small was chosen for prose, and whether it or a code-trained model finds code by meaning, and what embedding whole sources costs, is unknown.
      what: BM25 fused with bge-small is chosen for C206, finding 0.863 of eighty code queries at 5 against BM25's 0.750. CodeRankEmbed found 0.900, but took past 50 ms to embed a query.
      details: |
        Tried in `spikes/x11-code` over every item reef's ingest reads: this repo's 12,488 at
        `bd96cd5` and shoal's 25,172 at `dbfb82e2`, by the ingest's own path. The engines were:
        - X7's BM25, with camel-case names split into their words;
        - three models on candle on the CPU, with malloc tuned
          ([candle-malloc](note:candle-malloc)): bge-small-en-v1.5, nomic-ai/CodeRankEmbed, and
          jinaai/jina-embeddings-v2-base-code, which the spike ports
          ([jina-code-qk-post-norm](note:jina-code-qk-post-norm));
        - each model alone, and fused with BM25 as knowledge search fuses them.

        Each item is its path then its own source, cut into windows of at most 510 wordpieces, and
        scored by its best. There were eighty queries, forty a repo, written from items drawn at
        random and committed before any ranking (b2cf648). Half were worded as a doc comment would
        put it and half as a body does it, and each named every item that answers it.

        The rule was fixed before the runs. coderank's hybrid ranked best, and jina-code's was within
        0.03 of it. Both models were left out, since a query took each past 50 ms at p99, which left
        bge-small. The findings are in [What X11 found](design/code-view.md#what-x11-found), and
        the way to run it again in [code-search-models](note:code-search-models).
    performance:
      labels:
      - BM25
      - With the model
      metrics:
      - name: Recall at 5 over eighty code queries, BM25 + bge-small
        key: code-recall-at-5
        better: higher
        before: 0.75
        after: 0.8625
      - name: Recall at 5 over eighty code queries, BM25 + coderank
        key: code-recall-at-5-bm25-coderank
        better: higher
        before: 0.75
        after: 0.9
      - name: Recall at 5 over eighty code queries, BM25 + jina-code
        key: code-recall-at-5-bm25-jina-code
        better: higher
        before: 0.75
        after: 0.875
      - name: Recall at 5 over eighty code queries, bge-small alone
        key: code-recall-at-5-bge-small
        better: higher
        before: 0.75
        after: 0.8125
      - name: Recall at 5 over eighty code queries, coderank alone
        key: code-recall-at-5-coderank
        better: higher
        before: 0.75
        after: 0.9
      - name: Recall at 5 over eighty code queries, jina-code alone
        key: code-recall-at-5-jina-code
        better: higher
        before: 0.75
        after: 0.7875
      - name: MRR@10 over eighty code queries, BM25 + bge-small
        key: code-mrr-at-10
        better: higher
        before: 0.6364
        after: 0.6928
      - name: MRR@10 over eighty code queries, BM25 + coderank
        key: code-mrr-at-10-bm25-coderank
        better: higher
        before: 0.6364
        after: 0.7547
      - name: MRR@10 over eighty code queries, coderank alone
        key: code-mrr-at-10-coderank
        better: higher
        before: 0.6364
        after: 0.8119
      - name: A code search's p99 over this repo, BM25 + bge-small, ms
        key: code-search-p99-ms
        unit: ms
        before: 0.1426
        after: 38.62
      - name: A code search's p99 over shoal, BM25 + bge-small, ms
        key: code-search-shoal-p99-ms
        unit: ms
        before: 0.2784
        after: 50.57
      - name: A code search's p99 over this repo, BM25 + coderank, ms
        key: code-search-p99-ms-coderank
        unit: ms
        before: 0.1429
        after: 68.48
      - name: A code search's p99 over this repo, BM25 + jina-code, ms
        key: code-search-p99-ms-jina-code
        unit: ms
        before: 0.1432
        after: 55.71
      - name: A query embedded, p99 over shoal, bge-small, ms
        key: code-query-embed-p99-ms
        unit: ms
        after: 43.28
      - name: A query embedded, p99 over shoal, coderank, ms
        key: code-query-embed-p99-ms-coderank
        unit: ms
        after: 62.13
      - name: A query embedded, p99 over shoal, jina-code, ms
        key: code-query-embed-p99-ms-jina-code
        unit: ms
        after: 52.92
      - name: Windows embedded a second, bge-small
        key: code-embed-windows-per-s
        better: higher
        after:
        - 17.82
        - 17.81
        - 17.86
      - name: Windows embedded a second, coderank
        key: code-embed-windows-per-s-coderank
        better: higher
        after:
        - 10.74
        - 10.71
        - 10.76
      - name: Windows embedded a second, jina-code
        key: code-embed-windows-per-s-jina-code
        better: higher
        after:
        - 9.34
        - 9.34
        - 9.35
      - name: shoal's 31,530 windows embedded from nothing, bge-small, s
        key: code-embed-shoal-s
        unit: s
        after: 1705.2
      - name: shoal's 31,530 windows embedded from nothing, coderank, s
        key: code-embed-shoal-s-coderank
        unit: s
        after: 2819.2
      - name: shoal's 31,530 windows embedded from nothing, jina-code, s
        key: code-embed-shoal-s-jina-code
        unit: s
        after: 3244.9
      - name: This repo's 15,925 windows embedded from nothing, bge-small, s
        key: code-embed-s
        unit: s
        after: 893.7
      note: '`spikes/x11-code` on a Ryzen 9 9950X (16 cores, 32 threads), 59 GiB RAM, release builds by nightly rustc 1.100 with `-C target-cpu=native`, the CPU alone, each model on candle 0.11.1 with glibc''s malloc tuned (32 MiB mmap threshold, no trim, 256 MiB top pad), four windows a pass. Recall@5 is the share of eighty queries (forty over this repo at `bd96cd5`, forty over shoal at `dbfb82e2`) with any of their answers in the top 5, and MRR@10 the mean of 1 over the first answer''s place, from `x11-code rank` (`runs/rank.md`). BM25 is X7''s in-house index with camel case split; a hybrid fuses BM25''s top 100 and the model''s by Reciprocal Rank Fusion, k 60. Each item is its path and own source, cut into windows of at most 510 wordpieces, scored by its best. Searches and query embeddings are `x11-code bench`: each project''s forty queries alone, three rounds thrown away then ten, p50 and p99 pooled; a search''s before is BM25''s alone. The rate is three passes over 512 of the repo''s windows drawn by seed 11, `[median, lo, hi]`; a repo from nothing is `x11-code embed`, one pass over every window with the machine otherwise idle.'
    acceptance:
    - feature: The findings are written in the design page's *What X11 found*, and one model is chosen
      status: met
      test: spikes/x11-code/runs/rank.md
  - id: C206
    kind: feature
    title: Code searched by words and meaning
    status: done
    needs:
    - X11
    - C203
    docs:
    - design/code-view.md#code-search
    description:
      why: Code is found only by its name on the open level, so a fn whose doc or body does what is wanted, under a name that says otherwise, stays unfound.
      what: Every item at the plan's head is searched by BM25 over its path, signature, docs and source, fused with bge-small's vectors over its whole source, from the CLI, the search tool and the Code view.
      details: |
        X11 chose bge-small ([What X11 found](design/code-view.md#what-x11-found)), the model
        knowledge search loads already, so code search adds no weights. CodeRankEmbed ranked
        higher, but a query's embedding took it past 50 ms at p99.

        Built as X11's spike searched (`spikes/x11-code`):
        - an item's text is its path, then its own source;
        - it is cut into windows of at most 510 wordpieces by bge's tokenizer, as knowledge search
          cuts a document, each later window led by the item's path and signature;
        - an item scores by its best window;
        - BM25's top 100 and the model's are fused by Reciprocal Rank Fusion (k 60), with
          knowledge search's tie order;
        - camel-case names are kept whole and followed by their parts, in items and queries alike
          (`split.rs`).

        X11 embedded this repo's 15,925 windows from nothing in 15 minutes and shoal's 31,530 in
        28, at 17.8 windows a second. Its hybrid answered in 38.6 ms at p99 over this repo, and
        50.6 ms over shoal.
    performance:
      labels:
      - BM25 alone
      - BM25 + bge-small
      metrics:
      - name: code-recall-at-5, all eighty queries
        key: code-recall-at-5
        better: higher
        before: 0.75
        after: 0.8625
      - name: code-recall-at-5, this repo's forty
        key: code-recall-at-5-reef
        better: higher
        before: 0.7
        after: 0.825
      - name: code-recall-at-5, shoal's forty
        key: code-recall-at-5-shoal
        better: higher
        before: 0.8
        after: 0.9
      - name: code-recall-at-5, the forty worded as a doc comment
        key: code-recall-at-5-doc
        better: higher
        before: 0.8
        after: 0.85
      - name: code-recall-at-5, the forty worded as a body
        key: code-recall-at-5-body
        better: higher
        before: 0.7
        after: 0.875
      - name: code-search-p99-ms, this repo
        key: code-search-p99-ms
        unit: ms
        before: 1.004
        after: 42.789
      - name: code-search-p99-ms, shoal
        key: code-search-shoal-p99-ms
        unit: ms
        before: 0.976
        after: 50.56
      note: |
        `examples/code_search_bench.rs` (C206) over X11's commits, this repo at `bd96cd5` (12,488
        items in 15,925 windows) and shoal at `dbfb82e2` (25,172 in 31,530), each item a document
        of reef-service's own code index, ranked by `index::code::ranked` as a search ranks, on a
        Ryzen 9 9950X with malloc tuned. Recall at 5 is over X11's eighty judged queries
        (`spikes/x11-code/queries.toml`), forty a repo, half worded as a doc comment and half as a
        body: a query counts where any of its answers is in the top 5. It matches X11's spike
        exactly. The latency is each repo's forty queries, three warm-up rounds then ten timed, each
        the query embedded and its top 10 made with snippets, p99 pooled over 400, from a second run
        with the vectors cached and nothing else running; BM25 alone is its top 10 with snippets.
        Embedding from nothing, beside other builds and tests, took 15.2 minutes for this repo and 30
        for shoal, at 17.5 windows a
        second.
    acceptance:
    - integration: An item is found by a word of its doc comment, a word of its body and a part of its CamelCase or snake_case name
      status: met
      test: central/reef-service/tests/cli.rs::code_is_found_by_its_words_and_its_names_parts, central/reef-service/src/index/code.rs::tests::items_are_ranked_by_their_words, central/reef-service/src/index/analyze.rs::tests::code_splits_camel_case_into_parts, central/reef-service/src/index/code.rs::tests::items_are_named_as_ties_name_them, central/reef-service/src/index/code.rs::tests::heads_and_docs_are_read, central/reef-service/src/index/code.rs::tests::containers_are_outlines
    - integration: A query worded unlike an item's text finds it by meaning, and a commit embeds only the items it changed
      status: met
      test: central/reef-service/tests/cli.rs::code_is_found_by_meaning_and_a_commit_embeds_what_it_changed, central/reef-service/tests/common/knowledge_cases.rs::code_vectors_outlive_a_restart, central/reef-service/src/semantic/windows.rs::tests::code_windows_are_led_by_path_and_head, central/reef-service/src/semantic.rs::tests::a_knowledge_hash_is_pinned
    - integration: Knowledge searches list no code, and `--in code` lists only code
      status: met
      test: central/reef-service/tests/cli.rs::knowledge_searches_list_no_code, central/reef-service/tests/mcp.rs::the_search_tool_prints_what_search_prints
    - feature: The Code view's search lists items by words and meaning, and a hit opens in place, selected
      status: met
      test: central/reef-app/check.py::c206_code_search_lists_and_opens, central/reef-app/tests/app.rs::code_find_lists_what_code_search_finds, central/reef-app/tests/app.rs::code_find_opens_an_items_way, central/reef-service/src/code_graph.rs::tests::named_lists_whole_names_and_prefixes, central/reef-service/src/code_graph.rs::tests::a_hit_targets_what_it_opens
      evidence:
      - reef-app-c206-listed.png
      - reef-app-c206-meaning.png
    - perf: On X11's judged queries the wanted item is in the top 5 at least as often as X11 found for bge-small fused with BM25, 0.8625 (code-recall-at-5)
      metric: code-recall-at-5
      at-least: 0.8625
    - perf: A code search of this repo answers in at most 50 ms at p99 (code-search-p99-ms)
      metric: code-search-p99-ms
      at-most: 50.0
  - id: C207
    kind: feature
    title: Embedding's progress, charted
    status: done
    needs:
    - C206
    docs:
    - design/code-view.md#embedding-progress
    description:
      why: Embedding a repo's whole source from nothing takes many minutes, and nothing shows how deep the queue is, how fast it drains, or when search by meaning will be whole.
      what: A page charts the embedding queue's depth, its rate and each batch's time, by project and source, as Grafana's panels do, live, with the time left to empty.
    acceptance:
    - feature: While a repo's code embeds, the page shows its queue's depth falling, its rate and the time left, updated live
      status: met
      test: central/reef-app/check.py::c207_embedding_progress_falls_live
      evidence:
      - reef-app-c207-draining.png
      - reef-app-c207-drained.png
      - reef-app-c207-dark.png
    - feature: Each chart shows every series' figure on hover, hides a series by its legend and zooms by a drag, over a range picked from 15 minutes to 24 hours
      status: met
      test: central/reef-app/check.py::c207_charts_hover_hide_and_zoom
      evidence:
      - reef-app-c207-hover.png
      - reef-app-c207-zoomed.png
      - reef-app-c207-day.png
    - integration: The service samples each project's queue depth and rate by source across an embedding run
      status: met
      test: central/reef-service/tests/cli.rs::embedding_is_sampled_by_project_and_source_across_a_run
    - unit: reef-draw draws a time series chart with a crosshair, a legend and a zoom
      status: met
      test: crates/reef-draw/src/series.rs::tests
  - id: C208
    kind: feature
    title: Everything a fn calls, graphed
    status: done
    needs:
    - C203
    docs:
    - design/code-view.md#calls-from-a-fn
    description:
      why: Following what a fn does means opening each callee in turn, and the graph shows only one module's items' edges.
      what: From any fn, a graph draws every fn it reaches by calls to a depth picked, inside their crates and modules opened in place, the start at the top.
      details: |
        Settled with the user in this node's plan: a right-click on a fn's box, or **Calls** in its
        panel, draws its calls (a double-click would land after the first click's panel moved the
        box), and the walk draws at most 250 fns before folding the rest into their modules. The
        depth starts at 3, picked from 1 to 8, and opening a fn draws its own calls a call deep.

        As built ([As built](../../../design/code-view.md#as-built-4)): `Index::calls` walks breadth-first
        through calls, a trait's own fn on to each impl's and maybe calls when asked, and draws the
        start and the walk's first fns in their crates and modules in walk order, so the start is
        on the top layer. Past the cap, a module drawing none of its fns is a closed box, as is a
        crate, and an open one has an `N folded` box; a click on either draws what it folds. A fn's
        `+N calls` pill, a right-click or its panel's **Open its calls** draws its calls in place.
        The bar picks the depth and maybe calls, and × or Escape goes back to the whole graph.

        Found here: the Code view's open set past 16 KB gets 431 over HTTP/2, filed as
        [C211](overview.md).
    performance:
      labels:
      - Before
      - Calls graphed
      metrics:
      - name: The calls of this repo's fn reaching the most fns, 8 calls deep, laid out, ms
        key: code-calls-layout-ms
        unit: ms
        after:
        - 3.4
        - 3.1
        - 5.4
      note: |
        `check.py --release --only=c208_the_widest` against a release build of the app on an AMD
        Ryzen 9 9950X, headless Chromium: this repo at C208's start (ec81ddd, 8,897 fns, 731
        modules) cloned and ingested, the fn whose calls reach the most fns 8 calls deep found by
        walking the graph with every crate and module open (`reef::cli::run`, reaching 1,426), its
        calls kept as the page's state and the page opened ten times afresh, each layout's
        `data-layout-ms` read: `Scene::with_rows` with signatures drawn and the arrows' counts, timed
        as the plan's layout is. Capped at 250 fns, with 1,177 folded, it draws as 405 boxes and 736
        arrows. A debug build took 10.5 ms (9.4 to 25.6). Natively
        (`cargo run --release -p reef-app --example code_layout` on the same answer, which the check
        saves as `c208-widest.json`), it takes 1.3 ms (1.3 to 1.3), and 1.1 ms with signatures hidden.
    acceptance:
    - feature: Starting at a fn draws every fn it calls to the depth picked, each once, grouped by crate and module
      status: met
      test: central/reef-app/check.py::c208_calls_from_a_fn_open_in_place, central/reef-app/tests/app.rs::code_calls_draw_a_fns_reach_by_crate_and_module, central/reef-app/tests/diagram.rs::a_calls_graph_lays_out_its_start_at_the_top, central/reef-service/src/code_graph/calls.rs::tests::a_calls_graph_draws_each_fn_once_in_its_crate_and_module
      evidence:
      - reef-app-c208-calls-light.png
      - reef-app-c208-calls-dark.png
    - integration: The service's calls from a fn walk call edges, through a trait's fn to its impls', and maybe edges when asked
      status: met
      test: central/reef-service/tests/cli.rs::calls_from_a_fn_walk_through_traits_and_maybe_edges, central/reef-service/src/code_graph/calls.rs::tests::the_walk_steps_through_a_traits_fn_and_maybe_calls_when_asked, central/reef-service/src/code_graph/calls.rs::tests::maybe_calls_are_drawn_dashed_when_asked
    - feature: A fn past the depth or the cap opens its own calls in place
      status: met
      test: central/reef-app/check.py::c208_calls_from_a_fn_open_in_place, central/reef-service/src/code_graph/calls.rs::tests::past_the_cap_fns_fold_into_their_modules, central/reef-service/src/code_graph/calls.rs::tests::a_fn_or_a_module_opened_draws_its_fns_in_place, central/reef-app/tests/app.rs::code_calls_draw_a_fns_reach_by_crate_and_module
      evidence:
      - reef-app-c208-opened.png
      - reef-app-c208-widest.png
    - perf: The calls of this repo's fn reaching the most fns lay out in at most 100 ms (code-calls-layout-ms)
      metric: code-calls-layout-ms
      at-most: 100.0
  - id: C209
    kind: feature
    title: Code inlined, each call's arrow from its line
    status: done
    needs:
    - C205
    docs:
    - design/code-view.md#code-inlined
    description:
      why: Arrows leave a box from the centre of its side, so with a fn's code in view nothing shows which line makes which call.
      what: With code inlined, each fn's box shows its highlighted source, and each call's arrow leaves from the line of the call, entering its callee at its signature.
      details: |
        Settled in this node's plan: code is inlined for fns alone, in place of their signature's
        rows, in the whole graph and in a fn's calls graph. Only calls leave from their lines; uses
        and implements still leave a box as a whole, and every arrow into a box drawing code enters
        at the line declaring it. An arrow leaves from the side facing its other end, out level with
        its line, then down a leg beside the box.

        As built ([As built](../../../design/code-view.md#code-inlined)): `reef_layout::layout_ported`
        lays out as `layout` does, then moves each ported end; the service keeps each call's lines
        on the index and on each arrow from a fn drawn as itself, and with `code` asked gives each
        fn's box its lines, highlighted line by line into the theme's six kinds by
        `reef_render::highlight::lines`; reef-draw's `Scene::with_code` sizes the code under the
        pills and splits each arrow from a box drawing code into one a line. reef.js is unchanged:
        built from this change and from its start in the same sitting, the two bundles are byte for
        byte the same.

        Found along the way: `layout` routes one graph differently between calls ([C212](overview.md)).
    performance:
      labels:
      - Code hidden
      - Code inlined
      metrics:
      - name: This repo's largest module open in its crate, its fns' code inlined, laid out, ms
        key: code-inline-layout-ms
        unit: ms
        before:
        - 3.0
        - 2.9
        - 4.4
        after:
        - 3.3
        - 3.2
        - 3.6
      note: |
        `check.py --release --only=c203_the_largest,c209` against a release build of the app on an
        AMD Ryzen 9 9950X, headless Chromium: this repo at C209's start (03194ce, 17,298 items, 86
        crates, 733 modules) cloned and ingested, its largest module by items (`reef_api::code`, 300
        items) kept open in its crate, drawn as 448 boxes; 847 arrows with code hidden, and 852
        arrows and 613 lines of code with it inlined. The page was opened ten times afresh with
        code hidden, then ten with it inlined, in one sitting, each layout's `data-layout-ms` read
        (`c209_the_largest_module_inlined_lays_out`). In the same run C205's three largest modules
        (`reef_api::code`, `reef_service::schema`, `reef::cli`) with their code inlined, 1,276 boxes,
        3,775 arrows and 3,698 lines, laid out in 20.6 ms (19.3 to 21.4), C203's check gave 19.8 ms
        for them hidden, and the service answered the largest module with its code in 28.6 ms (27.2
        to 34.4, five reads, 197 KB). Natively (`cargo run --release -p reef-app --example
        code_layout` on the same answer), 1.5 ms hidden and 1.7 ms inlined.
    acceptance:
    - feature: With code inlined, each fn's box shows its source highlighted, numbered as its file
      status: met
      test: central/reef-app/check.py::c209_code_inlined_draws_each_call_from_its_line, central/reef-app/tests/diagram.rs::the_code_graph_draws_code_as_reef_draw_does, central/reef-service/tests/cli.rs::a_graph_asked_with_code_carries_each_fns_lines, central/reef-service/src/code_graph/inlined.rs::tests::a_fns_code_is_numbered_and_headed, crates/reef-render/src/highlight.rs::tests::a_rust_fn_is_highlighted_line_by_line, crates/reef-draw/src/boxes.rs::tests::a_boxs_code_is_sized_numbered_and_ported
      evidence:
      - reef-app-c209-code-light.png
      - reef-app-c209-code-dark.png
    - feature: Each call's arrow leaves its box from the line of the call, two calls on two lines drawing two arrows
      status: met
      test: central/reef-app/check.py::c209_code_inlined_draws_each_call_from_its_line, crates/reef-draw/src/boxes.rs::tests::two_calls_on_two_lines_draw_two_arrows, central/reef-service/src/code_graph.rs::tests::an_arrow_keeps_its_calls_lines, central/reef-app/tests/diagram.rs::the_code_graph_draws_code_as_reef_draw_does
      evidence:
      - reef-app-c209-code-light.png
    - unit: reef-layout routes an edge from a port at an offset along its box's side, and boxes with no ports lay out as before
      status: met
      test: crates/reef-layout/src/tests.rs::a_port_starts_its_route_at_its_offset, crates/reef-layout/src/tests.rs::a_ported_end_in_a_group_drops_beside_its_box, crates/reef-layout/src/tests.rs::no_ports_lay_out_as_before, crates/reef-draw/src/boxes.rs::tests::a_plans_boxes_lay_out_as_before_with_code
    - perf: This repo's largest module with code inlined lays out in at most 100 ms (code-inline-layout-ms)
      test: central/reef-app/check.py::c209_the_largest_module_inlined_lays_out
      metric: code-inline-layout-ms
      at-most: 100.0
  - id: X12
    kind: spike
    title: A value followed through calls, priced
    status: done
    docs:
    - design/code-view.md#following-a-value
    description:
      why: No call keeps its arguments, nor a fn its params' order, so nothing can say where a value goes, and how well tree-sitter alone could is unknown.
      what: The facts a value's chain through calls needs are found with tree-sitter on this repo and shoal, judged on a sample by hand and priced, and C210's facts and targets chosen.
      details: |
        A chain starts at a fn's param or a `let`, steps into each call the value is passed to, as
        the callee's param at that position, and back out where a fn returns it into a caller's
        `let`. The spike extends X10's typed facts (`crates/reef/src/outline/rust/facts.rs`) with
        each call's arguments by position and the locals each reads, a fn's params in order, and
        what a call's result is bound to, and measures on each repo:
        - each step's precision and recall on a sample of chains checked by hand, by stratum: a
          plain local, a field, a reference or a clone, a method's receiver, a closure's capture, a
          value moved into a struct
        - the facts' size, and the time they add to a commit's ingest against C186's 250 ms

        The findings go in the design page's *Following a value*, as *What X12 found*.
    acceptance:
    - feature: The findings are written in the design page's *What X12 found*, and C210's facts and targets are chosen
      status: met
      test: spikes/x12-values/runs/score.md, spikes/x12-values/tests/values.rs, spikes/x12-values/tests/chains.rs
  - id: C210
    kind: feature
    title: A value followed through its calls
    status: done
    needs:
    - X12
    - C208
    - C209
    docs:
    - design/code-view.md#following-a-value
    description:
      why: Where a value goes once a fn hands it on can be found only by reading each callee in turn.
      what: Picking a fn's param or a `let` draws the fns the value passes through, as which param, and back to where it is returned, its lines lit when code is inlined.
      details: |
        X12 chose the facts (design/code-view.md, What X12 found). Each blob's facts keep:
        - each fn's params in order, as locals;
        - each call's receiver's and arguments' reads, each a local, how the slot holds it, and the
          call nested in the slot it is read through;
        - each binder's reads, and the call its value is the result of;
        - each fn's return points' reads.

        The client walks them at ingest and sends them with each blob's items. The service builds the
        uses, the params each fn gives back (to a fixpoint) and the steps, off the hook.

        Call steps follow a value passed plain, borrowed, copied, as a part, through a call giving it
        back, or among a macro's tokens; a receiver's are maybe steps. X12 found two faults, which this
        fixes before scoring again on X12's sample:
        - a closure argument's own params and lets were read as its captures;
        - a call nested in a macro's tokens was read with the macro's form.

        Closures and structs built are followed once they meet 90% there.

        As built ([As built](../../../design/code-view.md#as-built-6)):
        - **The walk:** `crates/reef/src/outline/rust/values.rs`, run over the parse that finds a
          blob's items (`Rust::code_values`). `CodeBlob` carries `CodeValues`, so `CODE_VERSION` is
          3; each call edge keeps its calls' sites, so `EDGES_VERSION` is 2.
        - **The steps:** `central/reef-service/src/code_graph/values.rs` (`Chains`, `Index::values`),
          built the first time a value is asked for, and by the task the edges route spawns.
        - **What is followed:** closures and structs met the 90% rule once the faults were fixed. A
          receiver among a macro's tokens is a call step, as X12's macro stratum held it.
        - **Drawn:** `/app/code-calls` takes `value`; arrows carry labels, fns their lit lines, and a
          fn's panel lists its values.
        - **The text limit:** settled with the user in this node's work, a blob keeps 2 MiB of text,
          up from 1. 12 of shoal's sampled units were in a 1.74 MB file no ingest read.
        - **On X12's sample:** call steps are 100% precise on both repos, finding 50% and 45%; with
          maybe steps, 68% and 65%; give-backs 100% (`spikes/x12-values/runs/c210.md`).
    performance:
      labels:
      - Before
      - With value facts
      metrics:
      - name: One commit's ingest, ms
        key: code-ingest-ms
        unit: ms
        before:
        - 130.5
        - 63.0
        - 198.0
        after:
        - 143.5
        - 69.0
        - 239.0
      - name: A whole ingest of this repo, ms
        key: code-ingest-whole-ms
        unit: ms
        before:
        - 1500.0
        - 1469.0
        - 1516.0
        after:
        - 2198.0
        - 2173.0
        - 2207.0
      note: |
        One sitting on an AMD Ryzen 9 9950X, as C204 measured: a release `reef-serve` built with
        `embedded` on scratch data, shoal in-process on one core, `[search] semantic = false`, and a
        release `reef` built at C210's start (before) and with it (after), each ingest timed from the
        process's start to its answer. One commit: C204's ten commits, each appending a fn to one file
        of a fresh clone of this repo at 7a66983 ingested whole first, timed twice, 20 ingests a
        binary. Every one of the after's 20 stays within 250 ms; its slowest, `cli.rs` and `api.rs`,
        take 237 and 239. Whole: three fresh clones a binary, twice, six ingests each.
    acceptance:
    - integration: On X12's sample checked by hand (spikes/x12-values/judged.toml), call steps are at least 95% precise on both repos and find at least 45% of this repo's values and 40% of shoal's, at least 60% of each with the receivers' maybe steps, and a return gives its param back at least 95% precisely
      status: met
      test: central/reef-service/tests/x12_sample.rs::c210s_steps_meet_x12s_targets
    - feature: Picking a param draws its chain across crates, each arrow named by the param the value becomes
      status: met
      test: central/reef-app/check.py::c210_a_value_followed_through_its_calls, central/reef-service/tests/cli.rs::a_param_followed_crosses_crates_named_by_each_param, central/reef-app/tests/diagram.rs::a_values_graph_names_its_arrows_and_lights_its_lines
      evidence:
      - reef-app-c210-value-light.png
      - reef-app-c210-value-dark.png
    - feature: With code inlined, each line that reads the value is lit
      status: met
      test: central/reef-app/check.py::c210_a_value_followed_through_its_calls, central/reef-app/tests/diagram.rs::a_values_graph_names_its_arrows_and_lights_its_lines
      evidence:
      - reef-app-c210-lit-light.png
      - reef-app-c210-lit-dark.png
    - perf: One commit's ingest, its value facts included, stays within 250 ms (code-ingest-ms)
      metric: code-ingest-ms
      at-most: 250.0
  - id: C211
    kind: issue
    title: A large open set breaks the Code view over HTTP/2
    status: done
    docs:
    - design/code-view.md#opened-in-place
    description:
      why: The Code view sends its open set in `/app/code-graph`'s query, and hyper's HTTP/2 server refuses more than 16 KB of headers with 431, so a reader who has opened a few hundred modules gets no graph.
      what: A reader's open set of any size reads the code graph in a browser over HTTP/2, as it does over HTTP/1.1, the set carried in the call's POST body rather than its query.
      details: |
        Found on [C208](overview.md) (2026-12-06), whose browser check had to read the graph with every
        module open over urllib's HTTP/1.1 for that reason. Against check.py's server (debug build),
        a browser's `fetch` of `/app/code-graph?project&plan&open` with 100 module ids (5.3 KB) answered
        200, and with 400 (21.5 KB) or 800 (43.1 KB) answered 431, while HTTP/1.1 answered all three.
        hyper 1.x's HTTP/2 server keeps `max_header_list_size` at 16 KB by default
        (`proto/h2/server.rs`), and the app is served by `axum::serve` over `TlsListener`, which
        offers h2 by ALPN and sets none of it.

        The open set only grows unless a reader closes things: going to an item, a test, an edge's
        other end or a search hit opens its crate and module and closes nothing (`CodeView::goto`),
        and the set is kept per plan in the browser, so a long-used plan's Code view can stop
        loading for good until its kept state is cleared.

        **As built (2026-12-11):** `/app/code-graph` and `/app/code-calls` (whose `CodeCalls::open`
        grows the same way) are `#[post]` server fns, so Dioxus sends their arguments as a JSON body,
        which has no 16 KB cap. `/app/search` already reads the same way. Their signatures are
        unchanged, so the Code view's read and the Rust tests call them as before. check.py's direct
        reads post the same body (`app_post`, `self_graph`). `c211_a_large_open_set_shows_over_http2`
        keeps this repo's 754 modules, padded to 800 with ids the commit lacks, open with every crate
        closed. The page's read carries a 33,792-byte body over `h2` and answers 200, and the view
        counts all 754 open. A GET with a 20,000-character query still answers 431, so the cap is
        still there and the body is what passes. Raising hyper's `max_header_list_size` was ruled
        out, since it is still a cap and `axum::serve` exposes no h2 settings. The work also fixed
        `reef-app/tests/app.rs`'s calls of `code_graph` and `code_calls`, which had not compiled
        since C209 added `code` and C210 added `value`.
    acceptance:
    - integration: A code graph read whose open set is past 16 KB answers in a browser over HTTP/2
      status: met
      test: central/reef-app/check.py::c211_a_large_open_set_shows_over_http2
    - feature: A plan whose kept open set holds 800 modules shows its Code view
      status: met
      test: central/reef-app/check.py::c211_a_large_open_set_shows_over_http2
      evidence:
      - reef-app-c211-open-800.png
  - id: C212
    kind: issue
    title: One graph laid out twice routes its arrows differently
    status: done
    description:
      why: reef-layout spreads the arrows' ends along a box's side in a hash map's order, so laying out one graph twice can place them differently, and a redraw can move them.
      what: Laying out one graph gives the same routes every time, for any graph.
      details: |
        Found on [C209](overview.md) (2026-12-06). Calling `reef_layout::layout` five times on each
        of `crates/reef-layout/src/tests.rs`'s random graphs (40 seeds, top to bottom) gave other
        routes for 11 of them. `spread_ports` collects each side's ends in a
        `HashMap<(usize, bool), Vec<(usize, f64)>>` and spreads the sides in its iteration order,
        which is random per map. Where an edge's both ends are spread, the second side sorts its
        ends by the neighbouring point the first one may have moved, so the order changes the result.
        The `deterministic` test passes only because its one graph (seed 7, 40 boxes) happens not to
        show it. Spreading the sides in key order, such as from a `BTreeMap`, would fix it, and
        changes reef.js, so its three copies are rebuilt.

        C209's `no_ports_lay_out_as_before` compares the ports pass alone against `layout`'s output,
        rather than two layouts, for this reason.
    acceptance:
    - unit: Each of `tests.rs`'s random graphs, laid out again and again, gets the same routes every time
      status: met
      test: crates/reef-layout/src/tests.rs::one_graph_laid_out_again_routes_the_same
---
# Centralized reef

reef keeps a plan as markdown inside a project's docs. This book plans the move to a
centralized planner that holds every project's plans outside the projects themselves, in shoal.

Its [Goals](goals.md) say what the move is for, and its [Requirements](requirements.md) what
it holds to on the way.

The spikes below settle what the milestones can't decide alone: how shoal fits reef's build
([X1](design/architecture.md#shoal-in-the-build)), reef's rows in shoal
([X2](design/store.md#rows-and-versions)), how a node's changes are captured
([X3](design/code-and-comments.md#capturing-a-nodes-changes)), whether the terminal loop works
([X4](design/feed-loop.md#the-terminal-loop)), and whether the viewer runs inside Dioxus
([X6](design/app.md#the-viewer-inside-the-app)).

```reef
root = "central"
page = "plan.md"
height = "75vh"
```
