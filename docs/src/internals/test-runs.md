# Test runs

A test run is reported to central reef as it goes, so the app can show how far a node's tests
have got. The service runs no tests: a client runs `cargo test` on the user's own machine and
reports to the routes in [the JSON API](api.md), `POST /api/v1/test-runs` to open a run and
`POST /api/v1/test-runs/{run}` for each report.

- **Kept in memory while it runs,** as runners' sessions are. A report for a run the service
  doesn't hold, as after a restart, is answered 404, and its client opens it again with
  everything it holds.
- **Kept in the store once it ends** (C108). A run on a node that ended, passed, failed or
  stopped, is kept in shoal with its node (`TestRunRow`), as a listing gives it: each failure
  named, its output left out. A node keeps its latest 64. Each command's last finished run is
  kept with its project too (`TestCommandRow`), and read back into memory on the project's first
  open, report or listing after a restart, so the next run of the command is estimated as
  before and listed with the project's runs. A store write that fails is logged, and the run's
  answer stands, as its client's reports are best-effort too.
- **Each test that ends is kept on its run's node** (C108). An open and a report carry `ended`,
  each test that ended since the last report by its binary's place, its name and whether it
  passed, failed or was ignored. A run on a node keeps each as that test's last result there
  (`TestResultRow`), by its package, target and name, a later result writing over an earlier
  one. A run on no node keeps none. For nextest's one binary, the package and target come from
  the binary id its test's name starts with, `reef-service::api memory::a_case` giving package
  `reef-service`, target `api` and test `memory::a_case`.
- **A criterion's `test:` finds its tests' results** (`reef_api::test_result`). Each
  `<path>.rs::<test>` in it, split on `;` and `,`, a trailing `(…)` note left out, names a test;
  a browser check, a file alone and free text name none. The directory before the path's `src/`
  or `tests/` is the package. A `src/` file's test is in its module (`src/test_run/libtest.rs`
  is `test_run::libtest`, a `lib.rs`, `main.rs` or `mod.rs` naming no module of its own), a file
  directly in `tests/` is the integration test of its stem, and a deeper `tests/` file is a
  suite's shared cases, any module's test whose name ends with the path. A criterion's tests
  together read failed if any failed, else passed if any passed, else ignored.
- **A run names its client's id for it:** 1 to 64 lowercase letters, digits and dashes. Opening
  an id the service holds replaces that run.
- **On the node its checkout is on, or on none.** A run names its project, and the plan and node
  of its checkout if it is on one. A node needs its plan, and must be a node of it.
- **At the commit its checkout's HEAD is at** (C196). A run names the commit in `commit` as it
  opens, read where it starts, so a map's age can be told from its run. A checkout with no
  commit yet, and a run kept before C196, name none. The record is one JSON field, so it took no
  change to a table.
- **Each binary's counts, times and state.** A report gives every test binary as it stands:
  how many tests it holds, whether that total is only a guess, how many passed, failed and were
  ignored, and whether it is waiting, running, done or won't run. Its times, and how long the run
  has gone, are milliseconds since the run started by the client's clock, so a host whose clock
  disagrees with the service's still times its binaries right.
- **Failures come once each,** a report giving those since the last. A run keeps its first 200,
  each output cut to its last 8,000 characters, where the panic is, though its binaries count
  every one. Reading the run gives each output; a project's listing leaves them out.
- **A run that ended stays ended.** Passed, failed or stopped, a later report keeps what it adds
  but not a state that says it runs again. One whose client hasn't reported in a minute reads as
  gone.
- **Told as `test-run-changed`,** naming the run and the plan of its node. A run on no node
  reaches every plan's followers.
- **A project keeps its latest 32 runs,** letting go of the oldest that ended or went silent,
  and the last run of each command that ended passed or failed, for at most 64 commands, which a
  later run of that command is estimated from.
- **The app shows each run** (C105): one on a node as a bar on its box while it runs, and
  whole in its Tests tab, and one on no node in the project's sessions panel. A node's runs that
  ended show on its Timeline, its Tests tab lists those the store kept, and each criterion
  naming a test that ran says how it last ended (C108).
- **A running run says when it should end,** as its `eta`: `ends_ms`, in milliseconds since it
  started by its client's clock, and `rough`. The service works it out afresh on each open and
  report. It counts each binary still to run at its time in its command's last finished run, by
  its package and target. The running binary counts at that time less its time so far, or at its
  own rate so far where that says longer. A binary that run lacks, or one that died in it, takes
  this run's rate, the time its binaries have run over the tests that ended, else that run's
  rate, and makes the estimate rough. So does a command with no finished run. A run that is
  building, has ended or has gone says none, as does a first run before any of its tests ends.

## The client: `reef test`

`reef test [ARGS]` (`crates/reef/src/test_run`) runs `cargo test [ARGS]` as typed and reads its
output as it comes.

- **Built and listed first.** `cargo test <cargo's args> --no-run --message-format=json` builds
  every test binary. Each `compiler-artifact` built as a test names its executable, package and
  target, and is run with `--list --format terse` and libtest's arguments as soon as it is built,
  from its package's directory, so a filter, `--ignored`, `--skip` and `--exact` name what the
  run will run, and its count is how many it names. Where libtest's output will be marks (cargo's
  `-q`, or libtest's `-q` or `--format terse`), it is listed again with `--ignored` too, unless
  `--ignored` or `--include-ignored` has it run those, since neither the marks nor the terse
  listing say which tests it ignores. A target its manifest gives `harness = false` isn't
  libtest's, so it is never run to list it, and its count is a guess. Each package with doc tests gets a binary of them, guessed
  from the project's last finished run of the same command until their `running N tests` line.
  The build is skipped for `--no-run`, `--doc` and a `--message-format` of the user's own.
- **The build shows what cargo shows while it builds,** but not its own `Executable` lines,
  nor its errors, which the run that follows says again. Rendered warnings come with that run,
  which replays them for every fresh unit. The build's `Finished` line is kept and shown in
  place of the run's own, so it says how long the build took, after the warnings, as
  `cargo test` would.
- **A pty where a terminal watches.** With `reef test`'s standard output and error both a
  terminal, cargo writes both its streams to one pty, sized as the terminal and resized with it,
  output processing off so its bytes pass as written. Elsewhere, as under a tool, each stream has
  a pipe, and goes to `reef test`'s own. cargo keeps the terminal's standard input and process
  group, so Ctrl-C reaches it as ever. `reef test` passes on any interrupt, terminate or hangup
  it gets, but for an interrupt while it runs in its terminal's foreground group: the terminal
  sent cargo that Ctrl-C too, and a second would have nextest kill its tests at once rather
  than let them end.
- **What is read.** cargo's `Running <target> (<path>)`, matched to a built binary by its
  executable's file name, and `Doc-tests <crate>`; libtest's `running N tests`, each
  `test <name> ... ok|FAILED|ignored`, the `---- <name> stdout ----` blocks under `failures:`,
  and `test result:`, whose counts have the last word. Lines are read as a terminal shows them,
  escapes left out and a carriage return's overdrawn text gone. With `--nocapture`, a failure's
  output is what it printed between its name and its `FAILED`.
- **Each test that ends is told by name,** passed, failed or ignored, in the next report's
  `ended`. A quiet run's marks (`-q`) name no test, so its binary's tests are told when its
  `test result:` comes: its failures by the names under `failures:`, and the rest from its
  listing, ignored if its listing of those ignored names them, else passed. That is only where
  its counts bear the listing out: as many tests as were listed, as many failures as it named,
  and as many ignored as were listed so, or none where they weren't listed. Otherwise only its
  failures are told, as they are for a quiet run's doc tests, which have no listing.
- **Two pipes can arrive out of order,** so a libtest line waits for cargo to name its binary, and
  cargo's line naming the next waits for the running binary's result. A binary that says
  `running N tests` while the last still owes its result shows the last one died: it ends, not
  run if it had tests left, and the run fails.
- **Reports are best-effort, beside the tests.** The run opens on the project the working
  directory picks, and the node `reef work` finds there. Where that fails, `reef test` says so
  once on standard error and only runs the tests. Each change is reported, at most one each half
  second and at least one each 15 seconds, with the failures since the last report that went. A
  failed report is dropped, and a 404 opens the run again with everything held. The last report
  is given 3 seconds once cargo exits.
- **It exits with cargo's code,** or, where a signal ended cargo, ends by that signal too, so a
  shell stops what it was running, as it would have for cargo.
- **Claude runs it too.** `reef claude install` puts `Bash(reef test:*)` in the local settings'
  allow rules, after the user's own, so a session runs it with no prompt. The skill says to run
  the tests with it wherever `cargo test` would run, and next_task's first finishing step says
  it again, since the session that does a plan may have only the plan to go on.

### With nextest: `reef test --nextest`

`reef test --nextest [ARGS]` (`crates/reef/src/test_run/nextest.rs`) runs
`cargo nextest run [ARGS]` as typed, its `--nextest` first, before or after a `+toolchain`. It is
run the same way, through a pty or pipes, with the same reports and exit code. Only the reading
differs.

- **Nothing is built or listed first.** nextest prints `Starting N tests across M binaries`
  before any test runs, and the run is building until it does. nextest runs no doc tests, so
  none are guessed.
- **The run is one binary,** package `nextest`, target `all binaries`, of the N tests nextest
  starts. nextest runs every binary's tests at once and never says how many each holds. One
  binary keeps the total right from the start, and keeps the ETA, which counts binaries as
  running one after another, right too: its last time less its time so far, or its rate.
- **Each try is told as it ends,** a later try after an earlier one, so the last stands as the
  test's result on its node.
- **Each test's last try is its result,** from its status line,
  `[TRY n] WORD [ d.ddds] [(i/N)] <binary-id> <test>`. `PASS` and `LEAK` pass. `FAIL`,
  `LEAK-FAIL`, `TIMEOUT`, `ABORT` and any `SIG…` fail. `SKIP`, `SLOW` and the rest end nothing,
  since skipped tests aren't among the N. A test retried counts once, by its last try. A failure
  is named `<binary-id> <test>`, such as `fixture::more more_one`.
- **A failure's output is the blocks nextest shows under it,** `stdout ───` and `stderr ───`
  with their headers, their shared indent taken out. A block ends at the next line of nextest's
  own: a status line, a rule, its progress display, `Cancelling`, or its summary. A plain `FAIL`
  is told when its output ends. A `TRY n FAIL` is held until its test tries again or the run
  ends, so a failure is never told that a later try passed.
- **The summary has the last word:** `R[/N] tests run: X passed` sets X passed and R − X
  failed. The binary is done if every test it started ended, else not run, as one fail-fast
  cancelled is. The status lines it lists after it are left out.
- **Only standard error is read,** where nextest writes everything of its own. Standard output
  carries only what a test prints with `--no-capture`, whose failures have no output.
- **Through a pty, lines end where a terminal wraps them.** nextest's progress display pads
  each line it draws to the terminal's width, rather than ending it with a newline, and moves
  the cursor up to draw itself again. So a pty's output is split as a terminal shows it, at the
  pty's width (`Rows`). A line ends at a newline, at a cursor moved to another row, or at a wrap
  from a row its padding filled. A row its text filled to the edge, as a long test name does,
  goes on into the next.

### Coverage: `reef test --map`

`reef test --map [ARGS]` (`crates/reef/src/test_run/map.rs`) runs `cargo nextest run [ARGS]`
under coverage, as `--nextest` does, and keeps the items each test ran in central reef at the
commit HEAD is at (C196). The run is read and reported as a nextest run, its command
`cargo nextest run --map …`, so its slower runs keep an estimate of their own.

- **The toolchain's llvm-tools, first.** `llvm-profdata` and `llvm-cov` are looked for in the
  toolchain's `<sysroot>/lib/rustlib/<host>/bin`, the `+toolchain` the command line names
  included, since that LLVM is the one rustc writes profiles for. Where either is missing it
  says to run `rustup component add llvm-tools`, and runs nothing: nothing is built, and no run
  is opened.
- **Only the checkout's own crates are instrumented,** by a rustc wrapper (`RUSTC_WRAPPER`)
  that adds `-C instrument-coverage` to each crate whose `CARGO_MANIFEST_DIR` is in the checkout,
  never to a build script or a proc-macro. A wrapper the user set already runs in turn.
  `RUSTFLAGS` would have replaced the rustflags a config gives, as central's
  `-Ctarget-cpu=native`, which gxhash needs, and instrumented every registry crate as well.
- **Built apart,** in `<target>/reef-map/target`: the target dir is a `--target-dir` on the
  command line, else `CARGO_TARGET_DIR`, else cargo's metadata's. Cargo's fingerprint never sees
  a rustc wrapper, so a plain build must never reuse an instrumented one.
- **A profile for each test.** nextest runs each test through a target runner
  (`CARGO_TARGET_<HOST>_RUNNER`), a script that reads the `NEXTEST_BINARY_ID` and
  `NEXTEST_TEST_NAME` nextest gives each test's process. It points `LLVM_PROFILE_FILE` at
  `<target>/reef-map/profiles/<run>/<binary-id>/<test>/%m.profraw`, so each process of the test,
  a bin it spawns included, writes there, one file a binary. It names the test's binary and its
  `NEXTEST_BIN_EXE_*` in an `objects` file beside them. Then it puts back the wrapper and the
  runner variable the user had, and `exec`s, so a test that runs cargo itself builds as it
  would have. nextest's listings run through it too, with no test name, and just `exec`.
- **Merged as each test ends.** Every half second the tests the run's reader saw end are merged,
  a few at once, by `llvm-profdata merge -sparse --text` into the test's `ran.proftext`, which
  names only the functions with a counter above 0. Their raw profiles are removed, so they
  never pile up. Once nextest exits, every test's are merged once more, so a test that ended
  last, or was tried again, is whole.
- **Placed once a binary.** All the tests' profiles are merged into one, and each binary any
  test named is exported once by `llvm-cov export -format=text -skip-expansions`. Each function
  is placed by its first code region, in the innermost item whose span holds that line, as
  `Grammar::code` reads the worktree's file: the fewest lines, the later of two alike, so a
  closure lands in its fn and a fn that spans its whole file isn't taken for the file's module.
  A test's items are the functions its profile names, by their names as the export gives them.
- **A test's own fn** is found among its items as a criterion's test is (`NamedTest::matches`),
  from its binary's id and its name.
- **Kept at HEAD** by `PUT …/code/commits/{commit}/coverage`, on the project the checkout picks,
  with its branch, the run's id and whether the worktree is dirty: a worktree with changes HEAD
  lacks is mapped anyway, its items read from the worktree that was built. It says
  `reef: kept the coverage of N tests at <sha>: M items in all`, or why it isn't kept: a stopped
  run, no test that ran, or a service that doesn't answer. A failed test's coverage is kept as
  any other's. The run's profiles are removed either way, and the build is kept for the next
  map. It exits with nextest's code.
- **Central keeps the newest map per branch** ([`CodeCoverageRow`](code:central/reef-service/src/schema.rs::CodeCoverageRow), `store/coverage.rs`). A
  commit's rows are one range of its project's partition: its own, written last, saying how it
  was made, when, by whom and how many tests it holds, so a map cut short reads as none, then one
  a test, keyed by its binary's id and its name, holding its own fn and the names of the items
  it ran by file. Keeping a map lets go of every other its branch kept; maps made on a detached
  HEAD stand for the branch none names. `GET …/coverage` reads one back, with its items in one
  table and each test's by their places in it.

### Only what a change needs: `reef test --affected`

`reef test --affected[=BASE] [ARGS]` (`crates/reef/src/test_run/affected.rs`) runs
`cargo nextest run [ARGS]` of only the tests whose reach or coverage holds an item changed since
a base (C197). It says what it read and chose on standard error before anything runs, such as
`reef: --affected since C197's start (aefcc7d): 3 items in 2 files changed; reach at 1a2b3c4
(HEAD), coverage at 9f8e7d6 (5 commits old, dirty); running 14 of 1,161 tests`. Its run's
command is `cargo nextest run --affected …`, so its runs keep an estimate of their own.

- **The base** is the one named after `=`, else the start of the node `reef work` finds here,
  carried forward over its base branch as `reef link changed` reads it, else HEAD. The change
  ends at the worktree's snapshot, untracked files included, since cargo builds them.
- **Each changed line names its innermost item** on its own side, a removed line the base's and
  an added line the worktree's, as `Grammar::code` reads each blob. Blank lines and `//`
  comments name none. A field or a variant names its struct, enum or union too, since reach holds
  types and not fields; a line an impl, a trait or a module holds itself, such as its head, a
  `use` or a `mod`, names every item it holds. The file's own module holds all of the file's.
- **Two maps choose the tests,** each read through central reef (`POST …/code/maps`): the reach
  of the commit HEAD is at where it is ingested, else of its branch's newest ingested commit,
  read by `POST …/code/commits/{commit}/reaching` with the items; and the coverage map kept at
  HEAD, else its branch's newest, else the default branch's. Each map is read against what
  changed since its own commit as well as since the base, so an older map runs more tests, never
  fewer, and each is said with its age: HEAD, so many commits old, or not in HEAD's history.
- **The tests are nextest's listing**, `cargo nextest list --message-format json` with the
  command line's arguments but those only a run takes (`--no-fail-fast`, `--retries` and the
  rest), so the user's filters choose among them first. Its build shows on standard error.
- **A listed test runs,** for the first of these that holds:
  - its own fn, found as a criterion's test is (`NamedTest::matches`), changed or is new;
  - the coverage map holds it, and it ran an item that changed, or is one;
  - reach finds its fn, and its fn reaches an item that changed;
  - no map knows it, and anything changed;
  - a file of its package, or of one it depends on, changed that no map speaks for.
- **A changed file no map speaks for:** a file inside a package the run builds that is no Rust
  source, or a build script, runs that package's tests and its dependents', from `cargo
  metadata`'s resolve, every kind of dependency followed. So does a changed `macro_rules!`,
  since no map sees what a macro writes, and a macro is expanded only in its own crate and those
  that depend on it. A cargo file (a `Cargo.toml` of the workspace, of a package or of a
  directory above them, the workspace's `Cargo.lock`, `.cargo/` or `rust-toolchain`) runs the
  whole suite. A file outside every package the run builds, such as `docs/` and `plan/`, is
  left out.
- **The whole suite runs as typed,** saying why, where a cargo file changed, central reef
  doesn't answer or keeps no map, or the checkout has no commit. Nothing changed that a test
  notices, or no test chosen, runs nothing, opens no run, and exits 0.
- **One filterset runs those chosen,** in place of any `-E` typed, since the listing applied it:
  `(binary_id(=b) & (test(=x) | test(=y)))`, or `binary_id(=b)` where every test of a binary is
  chosen and no filter left one out. Name filters typed stay, since nextest intersects them with
  a filterset. A filterset past 100 KiB, which Linux would refuse as one argument, names each
  binary of a chosen test whole instead.
- **`--affected` with `--map` is refused,** since a map is made of the whole suite's run.
