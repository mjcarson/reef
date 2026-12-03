# X9's sample, to judge by hand

Seed 9: up to 15 flags a bin, 2 a tie, and 8 from each variant's margin.

## t230@35c4c4e (F, F)

- section: `docs/src/internals/app.md#the-app`
- item: `central/reef-service/src/api.rs::router` (fn)
- commit: `35c4c4e` End the loop's node once from the Stop hook, naming what comes next

```markdown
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
```

```diff
(the item's text is the same on both sides)
```

Other items changed in the file: ["~edit_loop"]

## t225@da76de3 (F, F)

- section: `docs/src/internals/app.md#the-app`
- item: `central/reef-app/src/calls.rs::node_chapter` (fn)
- commit: `da76de3` The activity calendar (C142)

```markdown
  suspend the page again. A session or run that goes silent reads as gone only once its
  project is next read, as the sessions panel's does.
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
```

```diff
(the item's text is the same on both sides)
```

Other items changed in the file: ["+activity_counts", "~activity_pages", "~plan_activity"]

## t96@e2e7030 (F, F)

- section: `design/store.md#design-choices-10`
- item: `central/reef-service/src/schema.rs::PlanRow` (struct)
- commit: `e2e7030` Name a plan's docs, and answer them as a book of chapters (C122)

```markdown
### Design choices

- **A table of its own, not a field of `PlanRow`.** `PlanRow` has no JSON field, so a branch in
  it would change the row and need a fresh data directory. A plan with no row follows its
  project's own branch, as every plan did before.
- **A change is judged under the plan's write lock.** The store hands the caller's check the
  plan as it stands and both branches, and writes the row only if the plan's docs at the new
  branch add no problem. The row is written `if_absent` for a plan with none, else over the
  version read.
- **Every checked write reads the branch under the same lock.** A put, a whole-plan write and a
  page edit each read the plan's branch row inside the lock their check runs under, so none is
  judged at a branch a change replaced meanwhile.
- **Kept in the plan's history**, under `plan/<plan>`, as an `Edited::Branched` naming both
  sides.
- **The branches it followed before are kept with it** ([C97](../milestones/m11.md)), the latest last, so a
  checkout still on one picks the plan and is told where it went. `--merged` reads where the
```

```diff
(the item's text is the same on both sides)
```

Other items changed in the file: ["+PlanDocsRow", "~Reef", "~tests", "~tests::SCHEMA_ID", "~tests::TABLES"]

## t65@e2e7030 (F, F)

- section: `design/architecture.md#what-c151-found`
- item: `crates/reef/src/cli.rs::Cli::from_args` (fn)
- commit: `e2e7030` Name a plan's docs, and answer them as a book of chapters (C122)

```markdown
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

```

```diff
(the item's text is the same on both sides)
```

Other items changed in the file: ["~PlanCommand", "~listed", "+outline", "+plan_docs", "+print_book", "~run", "~tests", "~tests::arguments_go_where_they_mean_something", "~tests::info"]

## t426@bf012aa (F, F)

- section: `docs/src/internals/store.md#the-store`
- item: `central/reef-service/src/client.rs::ShoalBackend` (struct)
- commit: `bf012aa` Keep finished test runs with their node (C108)

```markdown
# The store

`Store<B: Backend>` reads and writes plans, their nodes and their pages by version. Its logic (each plan's lock,
the versions, the full-key checks) is written once, over a backend that only reads rows and makes
conditional writes the way shoal does: `ShoalBackend`, or `MemoryBackend`, its in-memory twin,
which needs no shoal and builds on stable. `tests/store.rs` runs every case against both, so shoal
is the twin's oracle.

With `embedded`, it runs every case on a three-node cluster as well (C52), each case on a fresh
cluster of its own. Those cases are ignored unless asked for, since the 107 take about two and a
half minutes:

```sh
reef test -p reef-service --features embedded --test store -- --include-ignored cluster::
reef test -p reef-service --features embedded --test store -- --include-ignored a_cluster_serves_with_a_node_down
```
```

```diff
(the item's text is the same on both sides)
```

Other items changed in the file: ["~<ShoalBackend as Backend>::delete_rows", "+<ShoalBackend as Backend>::test_commands", "+<ShoalBackend as Backend>::test_results", "+<ShoalBackend as Backend>::test_runs", "+<ShoalBackend as Backend>::write_test_command", "+<ShoalBackend as Backend>::write_test_results", "+<ShoalBackend as Backend>::write_test_run", "~impl Backend for ShoalBackend"]

## t361@909c76a (F, F)

- section: `docs/src/internals/schema.md#the-schema`
- item: `central/reef-service/src/schema.rs::PlanDocsRow` (struct)
- commit: `909c76a` Preferences set for everyone working a project (C151)

```markdown
| `RemoteRow` | the constant `"remotes"` | the project's name | a `version`, and the remote as JSON: its URL, branch, clone's path and the commit last fetched, and each other branch a plan follows with its commit last fetched |
| `EditRow` | (project, subject: `node/<plan>/<id>`, `page/<plan>/<path>`, `note/<plan>/<name>` (the plan empty for a project's page or note, and the user's name, under the empty project, for a user's own), `plan/<plan>`, `queue`, `project` or `loops`; or the empty project's `users`, which keeps each act on a user, each project or plan removed and each preference set for everyone) | `u64::MAX` less the edit's stamp, padded, then the store's random number | the edit or act as JSON: who made it, when, the version it left and what it changed |
| `PlanBranchRow` | project | plan name | a `version`, and what the plan follows as JSON: its branch, or none for its project's own |
| `ActivityRow` | (project, plan), or a `NoteRow`'s pair for a project's or a user's own notes, a project's own pages' beside them | the write's `EditRow` key | one write to the plan's nodes, pages or notes as JSON: who made it, when, whether it wrote the whole plan, the nodes, pages and notes it touched, and the nodes it took to done |
| `PlanDocsRow` | project | plan name | a `version`, and the docs the plan names as JSON: a folder or a summary, or none for its root node and pages |
| `AttachmentRow` | (project, `plan/id`) | name | a `version`, and the attachment as JSON: its kind, size, SHA-256, the path of its object, who attached it and when |
| `TestRunRow` | (project, `plan/id`) | the run's id | a test run that ended on the node as JSON, as a listing gives it: its command, host, checkout, times, state, binaries, and each failure's name without its output (C108) |
| `TestCommandRow` | project | the command as a JSON array | the command's last finished run as JSON, as a listing gives it, which a later run of it is estimated from (C108) |
| `TestResultRow` | (project, `plan/id`) | the test's last path segment, package, target and name, tab-separated | a test's last result on the node as JSON: its package, target and name, how it ended, and the run that told it and when (C108) |
| `EveryonePreferencesRow` | project | plan name, or empty for the project's every plan | a `version`, and every preference an admin set for everyone working the project or the plan as JSON, each with who set it and when (C151) |
| `NoteRow` | (project, plan), the plan empty for the project's own notes, and the project empty and the plan the user's name for a user's own | the note's name | a `version`, and the note as JSON: its name, type, description, links, whether it is promoted, and its body (C167, C168) |
| `PromotionRow` | (project, plan), the plan empty for the project's register entries | an item's link, `note:<name>`, `node:<ID>` or a page's path, or an entry's `<plan>/<ID>` | a `version`, and as JSON an item's flag to promote a page, the project's version it was forked from or last promoted to, and its review once a merge listed it, or a register entry's kind, number, name, whether it was done, its what or why, and the plan, node and commit it came from (C174) |
| `VectorRow` | (project, scope, shard): a plan's under (project, plan), the project's under (project, `""`), a user's own under (`""`, user), each scope spread over 16 shards by its link's SHA-256 | the document's link | the model's name and revision, the hash of the text its windows were cut from, and each window's vector, 384 `f32` each (C178) |

Beside the tables, two buckets, each bound to a pool the in-process pool binds itself and an
external node's `shoal.yml` must bind ([An external shoal node](../central/deploy/external-shoal.md)):
```

```diff
(the item's text is the same on both sides)
```

Other items changed in the file: ["+EVERY_PLAN", "+EveryonePreferencesRow", "~Reef", "~tests", "~tests::SCHEMA_ID", "~tests::TABLES"]

## t393@048cb98 (F, F)

- section: `docs/src/internals/service.md#the-service`
- item: `central/reef-service/src/store.rs::Store::write_plan` (fn)
- commit: `048cb98` Keep comments on a node's work, threaded, a row each in its plan

```markdown
  group that isn't a node, so a group goes in with its members. A stale put refuses the whole
  batch as `Checked::Stale` before it is checked. A batch is written in place, not atomically:
  a write refused partway, which only another process could cause, is an error naming what was
  written.
- **A whole plan is checked too** (`Service::write_plan`). An import into an empty plan is
  refused if it has any problem, before a revision is reserved.
- **Docs come from the plan's pages, over the project's working tree.** A stored node's links
  resolve from its repo's root, so a link to a doc or heading that isn't there refuses the write,
  and a node can take its why and what from a doc. A plan keeps markdown pages of its own, which
  lie over the repo: a page hides the repo's file at its path. A link that leaves the repo
  (``doc `../x.md` leaves the repo``) refuses it too, and no doc is read through a symlink that
  leads out of the repo. A project registered by its git URL reads its docs from the service's
  clone at the commit last fetched instead ([Projects from remote
  repos](remotes.md)).
- **A page edit is checked as a node write is** (`Service::edit_page`): taking out a page a node
  links to, or the heading it names, or the section its why came from, is refused.
```

```diff
(the item's text is the same on both sides)
```

Other items changed in the file: ["~Store", "~Store::new", "~impl Store#2"]

## t445@da76de3 (F, F)

- section: `docs/src/internals/store.md#the-store`
- item: `central/reef-service/src/store/activity.rs::Store::plan_updated` (fn, watches the body)
- commit: `da76de3` The activity calendar (C142)

```markdown
- **Each write to a plan's nodes or pages keeps one entry in the plan's activity** (C119,
  `ActivityRow`): when, who, the nodes and pages it touched, and the nodes it took to done, set
  done or added done. `keep_edits` tells it from the write's `node/…` and `page/…` subjects, a
  start's left out. It is kept under the write's own key, in the first bundle of its edits, and
  fails with them. `Store::plan_updated` reads the newest entry, else the plan's listing.
  `Store::plan_done` reads a window from its end back, a page at a time, stopping at the first
  entry older than its start, and counts only the nodes done now, so one set back isn't counted.
  A node moved in done counts in neither plan, since its going done was its old plan's.
  `Store::plan_activity_counts` (C142) reads a window the same way (`each_in_window`), counting
  each entry's nodes in the cell whose span holds it. `counts::Window` builds the cells with
  jiff, its zone database built in: a day starts at its zone's start of day, an hour at that
  hour read the compatible way, and each ends where the next starts, so a skipped hour spans
  nothing and a repeated one both. `Store::plan_activity_within` reads a page of a window's
  writes, starting past its end unless a cursor names where, and naming no cursor once an entry
  falls before its start. `Store::fill_activity` (C143) tells the entries of a plan's writes
  from before C119 from its nodes' and pages' histories (`whole_history`): the edit rows under
```

```diff
(the item's text is the same on both sides)
```

Other items changed in the file: ["+Store::each_in_window", "~Store::plan_activity", "+Store::plan_activity_counts", "+Store::plan_activity_within", "~Store::plan_done", "~impl Store", "~tests", "+tests::a_window_reads_only_its_own_writes", "+tests::a_windows_counts_count_its_writes_nodes", "+tests::plant"]

## t383@c367109 (F, F)

- section: `docs/src/internals/service.md#the-service`
- item: `central/reef-service/src/service.rs::Service::write_plan` (fn, watches the body)
- commit: `c367109` Let a link name a node, and put a node's body through reef

```markdown
  group that isn't a node, so a group goes in with its members. A stale put refuses the whole
  batch as `Checked::Stale` before it is checked. A batch is written in place, not atomically:
  a write refused partway, which only another process could cause, is an error naming what was
  written.
- **A whole plan is checked too** (`Service::write_plan`). An import into an empty plan is
  refused if it has any problem, before a revision is reserved.
- **Docs come from the plan's pages, over the project's working tree.** A stored node's links
  resolve from its repo's root, so a link to a doc or heading that isn't there refuses the write,
  and a node can take its why and what from a doc. A plan keeps markdown pages of its own, which
  lie over the repo: a page hides the repo's file at its path. A link that leaves the repo
  (``doc `../x.md` leaves the repo``) refuses it too, and no doc is read through a symlink that
  leads out of the repo. A project registered by its git URL reads its docs from the service's
  clone at the commit last fetched instead ([Projects from remote
  repos](remotes.md)).
- **A page edit is checked as a node write is** (`Service::edit_page`): taking out a page a node
  links to, or the heading it names, or the section its why came from, is refused.
```

```diff
(the item's text is the same on both sides)
```

Other items changed in the file: ["~Service::check", "~Service::next_over", "~added", "+checked", "~impl Service#2"]

## t450@696f91a (F, F)

- section: `docs/src/internals/store.md#the-store`
- item: `central/reef-service/src/store/counts.rs::Window` (struct)
- commit: `696f91a` Nodes lit by who and when (C183)

```markdown
  `Store::plan_done` reads a window from its end back, a page at a time, stopping at the first
  entry older than its start, and counts only the nodes done now, so one set back isn't counted.
  A node moved in done counts in neither plan, since its going done was its old plan's.
  `Store::plan_activity_counts` (C142) reads a window the same way (`each_in_window`), counting
  each entry's nodes in the cell whose span holds it. `counts::Window` builds the cells with
  jiff, its zone database built in: a day starts at its zone's start of day, an hour at that
  hour read the compatible way, and each ends where the next starts, so a skipped hour spans
  nothing and a repeated one both. `Store::plan_activity_within` reads a page of a window's
  writes, starting past its end unless a cursor names where, and naming no cursor once an entry
  falls before its start. `Store::fill_activity` (C143) tells the entries of a plan's writes
  from before C119 from its nodes' and pages' histories (`whole_history`): the edit rows under
  one key make one write's `Pending`s, which `activity_rows` tells as `keep_edits` would.
  `node_writes` walks a node's history from the newest back, its status after each write its
  status now, then each status edit's `from`, and leaves out what a move copied in from the
  plan it sat in before. Each entry whose key the plan has none under is kept `if_absent`
  (`Backend::insert_activity`). reef-serve runs `Service::fill_activity` over every plan as it
```

```diff
(the item's text is the same on both sides)
```

Other items changed in the file: ["+days_span", "~tests", "+tests::a_span_of_days_runs_from_its_first_days_start_to_past_its_last"]

## t417@cb92ce6 (F, F)

- section: `docs/src/internals/store.md#removing-a-plan`
- item: `central/reef-service/src/store/removing.rs::Store::settings_rows` (fn, watches the body)
- commit: `cb92ce6` A plan's notes (C167)

```markdown
## Removing a plan

`Store::remove_plan` (C164) removes one plan the same way, through the same steps
(`Store::find`, `named_rows`, `naming_rows`, `settings_rows`, `drop_entries_and_revisions`),
narrowed to the plan. It runs under the registrations' lock, the project's queue, work, comment
and decision locks, the plan's write lock, then the loops' and the users'.

- **Refused while a loop over every plan holds one of its nodes,** its own or a member's: before
  anything goes, it answers `PlanRemoved::Held` naming the loop's pane and the node.
- **Its rows are found as a project's plan's are,** its work records being those whose node is
  `<plan>/…`, its queue rows those of the plan, and its nodes those the project's loops name in
  it too. Its histories go (`node/<plan>/…`, `page/<plan>/…`, `plan/<plan>`, `queue/<plan>`),
  and so does every entry of the project's `queue` history whose edits all name its nodes,
  since each copies one of `queue/<plan>`. The project's `project` and `loops` histories and
  its commands' last runs stay.
- **Then the loops held to it alone and every user's overrides for it** (`Scope::Plan`), and
```

```diff
(the item's text is the same on both sides)
```

Other items changed in the file: ["~Named", "~Store::named_in", "~Store::named_rows", "~Store::naming_rows", "~impl Store"]

## t112@d6adab2 (F, F)

- section: `docs/src/internals/api.md#the-json-api`
- item: `central/reef-service/src/api.rs::serve` (fn, watches the body)
- commit: `d6adab2` Hold a node's review comments pending until the review is submitted

```markdown
  moved and the plans that follow it, and reaches only those, and a `queue-changed` names the
  plan whose queue it edited. One from an older service names no
  plans, and reaches every plan, as a `project-removed` does. A `plan-removed` is the plan's own
  change, so it reaches that plan's followers and the project's.
- **One layer signs callers in.** `api::serve` wraps the router in `auth::guard`, as reef-app
  wraps its whole router. It reads a token from `Authorization: Bearer`, else the `reef_sign_in`
  cookie, and hands each route its `Caller`. Everything but signing in, saying who is calling,
  the users' routes, the client's and the app's static files needs a user, on loopback too: a
  page a browser opens is sent to `/sign-in?next=…`, and anything else is answered 401 with
  `WWW-Authenticate: Bearer`. A change stream opened with a token ends once the token signs
  nobody in: revoked, expired, or its user removed or given a new password by an admin.
- **Every answer names the client it hands out.** While the service has a `reef` to hand its
  users (`served::Served`), every answer the router gives carries `reef-client: <commit>
  <committed>`, the build's commit and that commit's time in seconds since the epoch, so a
  client sees a newer build on whatever it calls next. The service finds it once, as it opens:
  `[client] reef`, else `bin/reef` two directories up from its own binary, which is a reefadm
```

```diff
(the item's text is the same on both sides)
```

Other items changed in the file: ["+PendingQuery", "+PendingQuery::pending", "+impl PendingQuery", "+mark_review", "~mark_thread", "+node_review", "~node_threads", "~resolve_thread", "~router", "~thread", "~threads"]

## t352@2b056b1 (F, F)

- section: `docs/src/internals/schema.md#the-schema`
- item: `central/reef-service/src/schema.rs::CommentRow` (struct)
- commit: `2b056b1` Promoted on merge (C174)

```markdown
| `QueueRow` | project | rank | the plan and id of the node queued, and the `seq` it was written at |
| `WorkRow` | project | `plan/id` | a `version`, and the node's work record as JSON: its worktree, branch, base branch, start, start tree, fork and pin, who started it, and each capture's SHAs and who sent it |
| `RevisionRow` | (project, `plan/id`) | number, padded | a `version`, and the revision as JSON: its SHAs, conflicts, files without their hunks, and who sent its capture |
| `RevisionFileRow` | (project, `plan/id`, number) | path | the file's diff as JSON, its hunks and lines |
| `CommentRow` | (project, plan) | number, padded | a `version`, and the comment as JSON: its node, time, author and body, and a thread's target, trail, state, resolutions and marks, a reply's thread, or a review's state and who marked it |
| `LoopRow` | the constant `"loops"` | the pane's key | a `version`, and the loop as JSON: its project, plan, session, node, the node it acted on, the plans put up for approval, the nodes worked in auto mode, its state, when it started, who started it and changed it last, and why reef's injector last stepped aside between its nodes |
| `DecisionRow` | (project, `plan/id`) | number, padded | a `version`, and the decision as JSON: its call, session, where and when it was asked and answered, what it asked, what came of it, and whose session asked it |
| `UserRow` | the constant `"users"` | name | a `version`, and the user as JSON: their password's argon2id hash, whether they are an admin, when they were added and by whom, and every preference they set (C136), none for a row kept before |
| `TokenRow` | the constant `"tokens"` | the token's SHA-256 | a `version`, and what it signs in as JSON: its user, kind, label, and when it was issued and expires |
| `RemoteRow` | the constant `"remotes"` | the project's name | a `version`, and the remote as JSON: its URL, branch, clone's path and the commit last fetched, and each other branch a plan follows with its commit last fetched |
| `EditRow` | (project, subject: `node/<plan>/<id>`, `page/<plan>/<path>`, `note/<plan>/<name>` (the plan empty for a project's page or note, and the user's name, under the empty project, for a user's own), `plan/<plan>`, `queue`, `project` or `loops`; or the empty project's `users`, which keeps each act on a user, each project or plan removed and each preference set for everyone) | `u64::MAX` less the edit's stamp, padded, then the store's random number | the edit or act as JSON: who made it, when, the version it left and what it changed |
| `PlanBranchRow` | project | plan name | a `version`, and what the plan follows as JSON: its branch, or none for its project's own |
| `ActivityRow` | (project, plan), or a `NoteRow`'s pair for a project's or a user's own notes, a project's own pages' beside them | the write's `EditRow` key | one write to the plan's nodes, pages or notes as JSON: who made it, when, whether it wrote the whole plan, the nodes, pages and notes it touched, and the nodes it took to done |
| `PlanDocsRow` | project | plan name | a `version`, and the docs the plan names as JSON: a folder or a summary, or none for its root node and pages |
| `AttachmentRow` | (project, `plan/id`) | name | a `version`, and the attachment as JSON: its kind, size, SHA-256, the path of its object, who attached it and when |
| `TestRunRow` | (project, `plan/id`) | the run's id | a test run that ended on the node as JSON, as a listing gives it: its command, host, checkout, times, state, binaries, and each failure's name without its output (C108) |
```

```diff
(the item's text is the same on both sides)
```

Other items changed in the file: ["+PromotionRow", "~Reef", "~tests", "~tests::SCHEMA_ID", "~tests::TABLES"]

## t161@71ee55f (F, F)

- section: `docs/src/internals/api.md#the-json-api`
- item: `crates/reef-api/src/note.rs::NoteEdit` (enum)
- commit: `71ee55f` Project and personal notes (C168)

```markdown
| `POST …/plans/{plan}/pages` `PageEdit` | `PageEdited`: 200, 409 if stale, 422 if it would add a problem; a `fork` of a project's page, or a `flag` to promote one of the plan's, too (C174) |
| `GET …/plans/{plan}/pages/{*path}` | the `StoredPage`, or 404 |
| `GET …/plans/{plan}/page-history/{*path}?older=&limit=` | a `HistoryPage` of the page's `Logged` edits, newest first |
| `GET …/plans/{plan}/notes` | the notes it reads: a `NoteListing` of each `StoredNote` by name, its own, its project's and the caller's own, the nearest of each name, each with its `scope` (C167, C168) |
| `POST …/plans/{plan}/notes` `NoteEdit` | `NoteEdited`: 200, 409 if stale, 422 if it would add a problem, 400 for a name that isn't kebab-case; a `fork` of a project's note too, stale if the project's moved on from the version it names (C174) |
| `PATCH …/plans/{plan}/notes` `NoteEdits` | `NotesEdited`, a batch judged against the whole plan as one change, so notes linking each other land together: 200 with each note's version, 409 if any is stale, 422 if it would add a problem, 400 for a note named twice or a name that isn't kebab-case (C176) |
| `GET …/plans/{plan}/notes/{name}` | the nearest `StoredNote` of the name it reads, or 404 |
| `GET …/plans/{plan}/notes/{name}/history?older=&limit=` | a `HistoryPage` of its own note's `Logged` edits, newest first |
| `GET /api/v1/projects/{project}/notes` | its own notes, which every plan of it reads: a `NoteListing` (C168) |
| `POST /api/v1/projects/{project}/notes` `NoteEdit` | `NoteEdited`: 200, 409 if stale, 422 if it would add a problem, as taking out one any plan links does, 400 for a name that isn't kebab-case |
| `PATCH /api/v1/projects/{project}/notes` `NoteEdits` | `NotesEdited`, a batch judged within the project's notes as one change: 200, 409 if any is stale, 422 if it would add a problem, 400 for a note named twice (C176) |
| `GET /api/v1/projects/{project}/notes/{name}` | the `StoredNote`, or 404 |
| `GET /api/v1/projects/{project}/notes/{name}/history?older=&limit=` | a `HistoryPage` of the note's edits, newest first |
| `GET …/plans/{plan}/promotions?all=` | what its merge left to promote or leave: a `PromotionListing` of each `PromotionItem`, its open ones unless `all=true`, in link order, with its kind, how it stood against the project's (`ListedAs`), why a flagged one was held, its state, its title and who decided it (C174) |
| `POST …/plans/{plan}/promotions` `Promote` | `Promoted`: 200 if promoted to the project or left, 404 if the plan has no such item or it can't be left, 422 if the project's copy would add a problem |
| `GET /api/v1/projects/{project}/registers` | the features and issues its plans promoted: a `RegisterListing` of each `RegisterEntry`, by plan and node (C174) |
```

```diff
+/// One change to a scope's notes
-/// One change to a plan's notes
 #[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
 #[serde(rename_all = "kebab-case")]
 pub enum NoteEdit {
…
         /// The version its writer read, or `None` for a new note
         read: Option<u64>,
     },
+    /// Takes a note out of its scope
-    /// Takes a note out of the plan
     Remove {
         /// The note's name
         name: String,
```

Other items changed in the file: ["+<NoteScope as std::fmt::Display>::fmt", "+<NotesOf as std::fmt::Display>::fmt", "+NOTE_SCOPES", "+NoteScope", "+NoteScope::as_str", "+NoteScope::parse", "+NotesOf", "+NotesOf::scope", "~StoredNote", "+impl NoteScope", "+impl NotesOf", "+impl std::fmt::Display for NoteScope"] and 3 more

## t151@a67fb2e (F, F)

- section: `docs/src/internals/api.md#the-json-api`
- item: `crates/reef-api/src/loops.rs::Loop` (struct)
- commit: `a67fb2e` Clear between nodes by typing into the session's pane, never over a draft

```markdown
| `GET …/plans/{plan}/comments/{n}` | the `Thread`, or 404 |
| `POST …/plans/{plan}/comments/{n}/replies` `NewReply` | `Commented`: 200, or 422 if no thread starts at `n` |
| `PUT …/plans/{plan}/comments/{n}/state` `MarkThread` | `Marked`: 200, 409 if stale, 422 if no thread starts at `n` |
| `POST …/plans/{plan}/comments/{n}/resolution` `ResolveThread` | `Resolved`: 200, 409 if stale, 422 if no thread starts at `n` or the project has no such revision |
| `GET /api/v1/loops` | every `Loop`, by pane |
| `POST /api/v1/loops` `EditLoop` | `LoopEdited`: 200 if written, 409 if the pane's loop feeds another project or plan or another loop holds the node, 422 if the pane has no loop or the node isn't the loop's or in its plan |
| `GET /api/v1/projects/{project}/loops` | every `Loop` feeding the project, by pane, each naming who started it and changed it last |
| `GET /api/v1/projects/{project}/loops/history?older=&limit=` | a `HistoryPage` of the acts on its loops and sessions, newest first |
| `POST /api/v1/test-runs` `OpenRun` | the `TestRun` opened, 400 for an id a path can't hold or a node with no plan or not in it, 404 if the project or plan isn't there |
| `GET /api/v1/test-runs/{run}` | the `TestRun`, each failure with its output, or 404 |
| `POST /api/v1/test-runs/{run}` `RunReport` | the `TestRun` as reported, or 404 if the service doesn't hold it, so its client opens it again |
| `GET /api/v1/projects/{project}/test-runs` | every `TestRun` it keeps, newest first, each failure's output left out |
| `GET /api/v1/changes?project=&plan=` | server-sent events, one a `Change` |
| `POST /api/v1/tokens` `SignIn` | `IssuedToken`: 201, 401 if no user has that name and password, the same words for either, or 429 with `Retry-After` if too many failed lately |
| `GET /api/v1/tokens?user=` | every `TokenInfo` of the caller's, the one it sent marked `current`, or of the user an admin names; 401 or 403 otherwise |
| `DELETE /api/v1/tokens/current` | `SignedOut`: the token the caller sent revoked, or 401 if it sent none |
```

```diff
(the item's text is the same on both sides)
```

Other items changed in the file: ["+Pane::typed", "~impl Pane"]

## t66@4503bd5 (T, T)

- section: `design/architecture.md#what-c151-found`
- item: `crates/reef/src/cli.rs::run` (fn)
- commit: `4503bd5` Fetched on a push (C78)

```markdown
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

```

```diff
         Command::Project(ProjectCommand::Fetch { pick }) => {
             project_fetch(&client, cwd, &pick, out).await
         }
+        Command::Project(ProjectCommand::Hook { remove, pick }) => {
+            project_hook(&client, cwd, remove, &pick, out).await
+        }
         Command::Project(ProjectCommand::Ls) => project_ls(&client, out).await,
         Command::Project(ProjectCommand::Rm { name, yes }) => {
             project_rm(&client, &name, yes, interactive, out).await
```

## t459@e8b271b (T, T)

- section: `docs/src/internals/store.md#the-store`
- item: `central/reef-service/src/store/note.rs::Store::edit_note_checked` (fn, watches the body)
- commit: `e8b271b` Project pages (C169)

```markdown
  leaves the pages where they are rather than copying them, and each table is pruned only of
  the revisions it doesn't read. A page edit (`Store::edit_page_checked`) is one row's
  conditional write in the pages' revision. A plan's pages hold at most 32 MiB, and a bulk write
  is sent in bundles of at most 256 rows and 16 MiB, under shoal's 64 MiB frame.
- **A plan's notes are a row each** (`Store::edit_note_checked`, C167), in the plan's partition
  by name, outside its revisions, so an edit of one is one row's conditional write over the
  version read, judged with the plan's nodes, pages and notes under its write lock. Every
  other checked write reads the notes under the same lock, so a page, heading or node a note
  links can't be taken out. A whole-plan write that carries notes writes them once its revision
  is current: each new or changed note put, each it lacks deleted. A write killed partway
  leaves the notes it wrote, and running it again writes the rest. Each edit is kept under
  `note/<plan>/<name>` and in the plan's activity.
- **A project's notes and a user's own are partitions of the same table** (`NoteHome`,
  `Store::edit_wide_note_checked`, C168). A project's sit under the empty plan name, which no
  plan can take, and a user's under the empty project name, which no project can take, with
  the user's name in the plan's place. Their histories and activity are kept as a plan's are,
```

```diff
             // and its project's notes, which its links may name too (C168)
             project_notes: self.project_note_names(&plan.project).await?,
             project_notes_after: None,
+            // and its project's pages, under its own, whose headings its links may name (C169)
+            project_pages: self.project_page_writes(&plan.project).await?,
+            project_pages_after: None,
         };
         let problems = check(proposal).await?;
         if !problems.is_empty() {
```

## t379@e72e917 (T, T)

- section: `docs/src/internals/service.md#the-service`
- item: `central/reef-service/src/service.rs::Service::doc_page` (fn, watches the body)
- commit: `e72e917` Keep a plan's design pages with it, over its repo's files

```markdown
- **The check runs under the plan's write lock**, through `Store::put_checked` and
  `Store::write_plan_checked`, so two writes that are fine alone can't break the plan together.
  It builds the plan off the async threads, since its docs are files.
- **`check` and `payload`** give a plan's problems and the viewer's payload. The payload's doc
  links are absolute paths under the plan's `docs/` (`reef_api::paths::docs`), where `doc_page`
  renders each doc as the page mdbook would write for it: a `<main>` holding the doc, each
  heading under mdbook's id, so the viewer's *Read here* cuts its section out unchanged. Only
  markdown is served, so an image a doc shows doesn't load there.
- **Each applied write is a change.** A project registered, a plan listed, a batch put, a page
  edited or a whole plan written goes to every subscriber of `Service::changes`, after the write's lock is let go,
  so two writers' changes to one plan can arrive in either order; each put names its node's new
  version. `Service::end_changes` closes every subscriber, as a server does before it stops.
- **Each project's knowledge is indexed in memory** ([The knowledge index](knowledge.md)), built
  from the store on its first search and brought up to date by each write that applies, beside
  the change it publishes (C170).

```

```diff
     /// Renders one of a plan's docs as the page its links lead to, or `None` if no doc of the
     /// plan's is written to that page
     ///
+    /// The page is the one mdbook would write for the doc: `docs/design.html` for the plan's
+    /// page or the repo's file `docs/design.md`, its `<main>` holding the doc with each heading
+    /// under the id mdbook gives it. A page the plan keeps hides the repo's file at its path. Its
+    /// links lead under [`paths::docs`], as the payload's do. A page whose path leaves the repo,
+    /// or whose doc a symlink leads out of it to, is not found.
-    /// The page is the one mdbook would write for the doc: `docs/design.html` for the repo's
-    /// `docs/design.md`, its `<main>` holding the doc with each heading under the id mdbook
-    /// gives it. Its links lead under [`paths::docs`], as the payload's do. A page whose path
-    /// leaves the repo, or whose doc a symlink leads out of it to, is not found.
     ///
     /// # Arguments
     ///
…
             return Err(NotListed(plan.clone()).into());
         }
         let docs = paths::docs(plan);
+        // the plan's pages the page could be written from, read alone rather than with the rest
+        let page = reef_render::paths::join("", page);
+        let mut pages = MemSource::new();
+        for md in reef_render::paths::md_of(&page) {
+            // a path no page can have, such as one that climbs out, is left to the repo to refuse
+            if check_page_path(&md).is_err() {
+                continue;
+            }
+            if let Some(stored) = self.store.page(plan, &md).await? {
+                pages.insert(stored.path, stored.text);
+            }
+        }
+        // read and render it off the async threads, since its doc may be a file
-        let page = page.to_string();
-        // read and render it off the async threads, since its doc is a file
         let html = tokio::task::spawn_blocking(move || {
+            let source = Layered::new(pages, RepoSource::new(repo));
-            let source = RepoSource::new(repo);
             page_of(&source, &page).map(|html| html.replace(ROOT, &docs))
         })
         .await?;
```

## t469@cb92ce6 (T, T)

- section: `docs/src/internals/store.md#the-store`
- item: `central/reef-service/tests/store.rs` (file)
- commit: `cb92ce6` A plan's notes (C167)

```markdown

`Store<B: Backend>` reads and writes plans, their nodes and their pages by version. Its logic (each plan's lock,
the versions, the full-key checks) is written once, over a backend that only reads rows and makes
conditional writes the way shoal does: `ShoalBackend`, or `MemoryBackend`, its in-memory twin,
which needs no shoal and builds on stable. `tests/store.rs` runs every case against both, so shoal
is the twin's oracle.

With `embedded`, it runs every case on a three-node cluster as well (C52), each case on a fresh
cluster of its own. Those cases are ignored unless asked for, since the 107 take about two and a
half minutes:

```sh
reef test -p reef-service --features embedded --test store -- --include-ignored cluster::
reef test -p reef-service --features embedded --test store -- --include-ignored a_cluster_serves_with_a_node_down
```

```

```diff
     killed_capture_serves_none_of_its_files,
     an_attachment_reads_back_and_a_killed_put_leaves_it,
     a_moved_node_takes_its_attachments,
+    a_note_reads_back_and_a_stale_or_killed_edit_leaves_it,
+    a_plans_activity_names_its_notes,
+    a_whole_plans_write_replaces_its_notes,
+    a_notes_edit_is_judged_beside_the_notes_it_lands_with,
+    removing_a_plan_takes_its_notes,
     a_moved_node_takes_its_test_runs,
     a_node_keeps_its_latest_ended_runs,
     a_projects_commands_last_runs_are_kept_until_let_go,
```

## t468@2b056b1 (T, T)

- section: `docs/src/internals/store.md#the-store`
- item: `central/reef-service/tests/common/faulty.rs` (file)
- commit: `2b056b1` Promoted on merge (C174)

```markdown
  be registered.
- **A whole plan is written as a new revision** (`Store::write_plan`): named `pending` on the
  plan's row, its rows written, then made current by one conditional write, and the revision it
  replaced pruned. A write killed midway leaves the old revision current and whole, and the next
  write prunes what it left. `tests/common/faulty.rs` kills writes where a case asks it to.
- **A plan's pages are a revision of their own.** A whole-plan write that carries pages writes
  them under its new revision and makes them current in the same flip, so an import lands whole.
  The plan's row names the pages' revision apart from its nodes', so a batch of node writes
  leaves the pages where they are rather than copying them, and each table is pruned only of
  the revisions it doesn't read. A page edit (`Store::edit_page_checked`) is one row's
  conditional write in the pages' revision. A plan's pages hold at most 32 MiB, and a bulk write
  is sent in bundles of at most 256 rows and 16 MiB, under shoal's 64 MiB frame.
- **A plan's notes are a row each** (`Store::edit_note_checked`, C167), in the plan's partition
  by name, outside its revisions, so an edit of one is one row's conditional write over the
  version read, judged with the plan's nodes, pages and notes under its write lock. Every
  other checked write reads the notes under the same lock, so a page, heading or node a note
```

```diff
 use reef_service::schema::{
     ActivityRow, AttachmentRow, CommentRow, DecisionRow, EditRow, EveryonePreferencesRow, LoopRow,
     NodeKey, NodeRow, NoteRow, PageKey, PageRow, PlanBranchRow, PlanDocsRow, PlanRow, ProjectRow,
+    PromotionRow, QueueRow, RemoteRow, RevisionFileRow, RevisionRow, TestCommandRow, TestResultRow,
+    TestRunRow, TokenRow, UserRow, WorkRow,
-    QueueRow, RemoteRow, RevisionFileRow, RevisionRow, TestCommandRow, TestResultRow, TestRunRow,
-    TokenRow, UserRow, WorkRow,
 };
 use reef_service::{Backend, Expect, Pointers, Refusal, RevisionKey, RowKey, Written};
 use std::sync::atomic::{AtomicBool, Ordering};
…
     /// * `row` - The row to delete, as it was read
     async fn delete_note(&self, row: &NoteRow) -> anyhow::Result<Written> {
         self.inner.delete_note(row).await
+    }
+
+    /// Reads the promotion rows stored in a plan's partition, or a project's register entries
+    ///
+    /// # Arguments
+    ///
+    /// * `project` - The project's name
+    /// * `plan` - The plan's name within its project, or the empty plan's
+    /// * `key` - The one row's key, or `None` for all of them
+    async fn promotions(
+        &self,
+        project: &str,
+        plan: &str,
+        key: Option<&str>,
+    ) -> anyhow::Result<Vec<PromotionRow>> {
+        self.inner.promotions(project, plan, key).await
+    }
+
+    /// Writes one promotion row, if the condition holds of the row stored under its key
+    ///
+    /// # Arguments
+    ///
+    /// * `row` - The row to write
+    /// * `expect` - What must be stored under its key for it to be written
+    async fn write_promotion(&self, row: PromotionRow, expect: Expect) -> anyhow::Result<Written> {
+        self.inner.write_promotion(row, expect).await
+    }
+
+    /// Deletes one promotion row, if it is still at the version it was read at
+    ///
+    /// # Arguments
+    ///
+    /// * `row` - The row to delete, as it was read
+    async fn delete_promotion(&self, row: &PromotionRow) -> anyhow::Result<Written> {
+        self.inner.delete_promotion(row).await
     }
 }
```

## t423@bfc4123 (T, T)

- section: `docs/src/internals/store.md#removing-a-project`
- item: `central/reef-service/src/store/activity.rs::Store::fill_activity` (fn, watches the body)
- commit: `bfc4123` An admin removes a project (C79)

```markdown
  revisions' files, its revisions, decisions, test runs, results and history, every page's,
  plan's and the project's history; then the rows its names were found in: activity, comments,
  work records, commands' runs, branches, docs, the queue's rows and every revision's nodes and
  pages; then its loops and every user's overrides for it or its plans; then its plans' rows,
  a remote project's clone (`remote::remove_clone`, which deletes only a clone in
  `[remotes] clones`), its remote's row, and its own row last. A removal killed partway leaves
  it listed, and removing it again finds what is left.
- **Only its own rows go.** A row read from a partition whose key hashed the same as another's
  is left where it is.
- **What else might write into it waits or finds it gone.** `fill_activity` keeps its entries
  under the plan's read lock and only while it is listed, and a test run's rows are kept under a
  lock the removal holds, only while its plan or project is. `Service::remove_project` holds the
  project's fetch lock, drops its test runs and sessions from memory, keeps a
  `project-removed` entry in the admins' log (`users`, under the empty project) and publishes
  `Change::ProjectRemoved`.

```

```diff
             .into_iter()
             .filter(|row| !present.contains(&row.key))
             .collect();
+        // under the plan's read lock, and only while it is listed, so a plan its project's removal
+        // took gets no entry back
+        let _read = self.reading(plan).await;
+        if self.backend.plan(plan).await?.is_none() {
+            return Ok(0);
+        }
         // each kept only where none is stored, a few at a time, since a write landing meanwhile
         // writes its own over whatever is
         stream::iter(missing)
```

## t439@cb92ce6 (T, T)

- section: `docs/src/internals/store.md#the-store`
- item: `central/reef-service/src/store.rs::Store::write_plan` (fn, watches the body)
- commit: `cb92ce6` A plan's notes (C167)

```markdown
- **A project names a repo** (`Store::add_project`), located at its main worktree's root, so a
  linked worktree is its main repo. A name or a repo another project has is refused, and
  `Store::find_project` finds the project a working directory belongs to. A plan's project must
  be registered.
- **A whole plan is written as a new revision** (`Store::write_plan`): named `pending` on the
  plan's row, its rows written, then made current by one conditional write, and the revision it
  replaced pruned. A write killed midway leaves the old revision current and whole, and the next
  write prunes what it left. `tests/common/faulty.rs` kills writes where a case asks it to.
- **A plan's pages are a revision of their own.** A whole-plan write that carries pages writes
  them under its new revision and makes them current in the same flip, so an import lands whole.
  The plan's row names the pages' revision apart from its nodes', so a batch of node writes
  leaves the pages where they are rather than copying them, and each table is pruned only of
  the revisions it doesn't read. A page edit (`Store::edit_page_checked`) is one row's
  conditional write in the pages' revision. A plan's pages hold at most 32 MiB, and a bulk write
  is sent in bundles of at most 256 rows and 16 MiB, under shoal's 64 MiB frame.
- **A plan's notes are a row each** (`Store::edit_note_checked`, C167), in the plan's partition
```

```diff
     /// * `write` - Every node of the plan, each a node of its own, and its pages if they change
     #[instrument(name = "Store::write_plan", skip_all, err(Debug))]
     pub async fn write_plan(&self, plan: &PlanName, write: PlanWrite) -> anyhow::Result<Rewritten> {
+        let PlanWrite {
+            nodes,
+            pages,
+            notes,
+        } = write;
+        // every node, page and note must be one the store can keep, under a name no other has
-        let PlanWrite { nodes, pages } = write;
-        // every node and page must be one the store can keep, under a name no other has
         check_plan_nodes(plan, &nodes)?;
         if let Some(pages) = &pages {
             check_pages(pages)?;
         }
+        if let Some(notes) = &notes {
+            note::check_notes(notes)?;
+        }
         // one write to this plan at a time
         let _write = self.writing(plan).await;
         let row = self.plan_row(plan).await?;
…
             None => None,
         };
         // 3 to 6. write the new revision, make it current and prune the old one
+        let rewritten = self
+            .rewrite(plan, row, recovered, moved_on(nodes, &old), pages)
+            .await?;
+        // then its notes, if it carries them (C167)
+        if let Some(notes) = notes {
+            self.replace_notes(plan, notes, &mut Vec::new()).await?;
+        }
+        Ok(rewritten)
-        self.rewrite(plan, row, recovered, moved_on(nodes, &old), pages)
-            .await
     }
```

## t66@e2e7030 (T, T)

- section: `design/architecture.md#what-c151-found`
- item: `crates/reef/src/cli.rs::run` (fn)
- commit: `e2e7030` Name a plan's docs, and answer them as a book of chapters (C122)

```markdown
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

```

```diff
             true => plan_merged(&client, cwd, &name, &pick, out).await,
             false => plan_branch(&client, cwd, &name, branch, &pick, out).await,
         },
+        Command::Plan(PlanCommand::Docs {
+            name,
+            path,
+            clear,
+            pick,
+        }) => plan_docs(&client, cwd, &name, path, clear, &pick, out).await,
         Command::Node(NodeCommand::Put { file, pick }) => {
             // the YAML first, so a file that can't be read asks nothing of the service
             let text = node::read_input(cwd, file.as_deref())?;
```

## t87@909c76a (T, T)

- section: `design/knowledge.md#design-choices-1`
- item: `crates/reefadm/src/schema.rs` (file)
- commit: `909c76a` Preferences set for everyone working a project (C151)

```markdown

- **A row in its plan's partition, sorted by name.** Its spec is kept as JSON in one field, as
  `NodeRow.spec` is, so a key added later changes no table. The table is appended last to
  `TABLES`, so no other table's fingerprint moves and no data directory is replaced. Its
  schema id moves in `schema.rs`, in reef-serve's version test and in reefadm's `schema.rs`.
- **Its keys:**
  - `name`: kebab-case, unique in its scope.
  - `type`.
  - `description`: one line, which a list and a search hit show.
  - `body`: markdown.
  - `links`.
  - `promote`.
- **Six types:** `gotcha`, `recipe`, `finding`, `decision`, `reference` and `feedback`. An
  unknown type is a problem.
- **Links name what it bears on, in markdown's own schemes:** `node:<ID>` a node, `note:<name>`
  another note, a path ending `.md`, with an optional `#anchor`, a page, and any other path a
```

```diff
     fn this_commits_pin_reads() {
         let source = include_str!("../../../central/reef-service/src/schema.rs");
         let pin = Schema::from_pin(source).unwrap();
+        assert_eq!(pin.id, 10812648101066159485);
-        assert_eq!(pin.id, 3920583476411593669);
         assert_eq!(
             pin.tables[0],
             ("ProjectRow".to_string(), 12832186597557680855)
         );
         assert_eq!(
             pin.tables.last().map(|(name, _)| name.as_str()),
+            Some("EveryonePreferencesRow")
-            Some("TestResultRow")
         );
+        assert_eq!(pin.tables.len(), 25);
-        assert_eq!(pin.tables.len(), 24);
         // and a file with no pin says so
         assert!(Schema::from_pin("fn main() {}").is_err());
     }
```

## t62@443574a (T, T)

- section: `design/architecture.md#design-choices-9`
- item: `crates/reef/src/cli.rs::run` (fn)
- commit: `443574a` Register projects by their git URLs, and read their docs at the commit fetched

```markdown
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
```

```diff
     let credentials = conf.credentials.clone();
     let client = Client::new(&conf)?;
     match cli.command {
+        Command::Project(ProjectCommand::Add {
+            name,
+            repo,
+            url: None,
+            ..
+        }) => project_add(&client, cwd, &name, repo.as_deref(), out).await,
+        Command::Project(ProjectCommand::Add {
+            name,
+            url: Some(url),
+            branch,
+            ..
+        }) => project_add_remote(&client, &name, &url, branch.as_deref(), out).await,
+        Command::Project(ProjectCommand::Fetch { pick }) => {
+            project_fetch(&client, cwd, &pick, out).await
-        Command::Project(ProjectCommand::Add { name, repo }) => {
-            project_add(&client, cwd, &name, repo.as_deref(), out).await
         }
         Command::Project(ProjectCommand::Ls) => project_ls(&client, out).await,
         Command::Project(ProjectCommand::Show { pick }) => {
…
             // the markdown first, so a file that can't be read asks nothing of the service
             let text = node::read_input(cwd, file.as_deref())?;
             let plan = picked_plan(&client, cwd, &pick).await?;
+            page::put(&client, &plan, &path, &text, cwd, out).await
-            page::put(&client, &plan, &path, &text, out).await
         }
         Command::Page(PageCommand::Rm { path, pick }) => {
             let plan = picked_plan(&client, cwd, &pick).await?;
```

## t62@51cb8bf (T, T)

- section: `design/architecture.md#design-choices-9`
- item: `crates/reef/src/cli.rs::run` (fn)
- commit: `51cb8bf` Export a plan from central reef as a book that imports back the same

```markdown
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
```

```diff
             replace,
             pick,
         } => import::import(&client, cwd, &book, &pick, replace, out).await,
+        Command::Export { dir, pick } => export::export(&client, cwd, &dir, &pick, out).await,
         Command::Mcp { pick } => {
             // the protocol owns standard output, so nothing is printed to `out`
             let tools = Tools::new(client, cwd.to_path_buf(), pick);
```

## t306@a456901 (T, T)

- section: `docs/src/internals/knowledge.md#search`
- item: `central/reef-service/src/service/knowledge.rs::Service::search` (fn)
- commit: `a456901` Notes that may be stale (C177)

```markdown
## Search

`Service::search` takes a project, the plan searched or none for every plan, a `SearchQuery`
and who asks, and answers each `SearchHit` best first (C171). `reef search`, the MCP tool and
the two routes all run it ([Searching](../central/using/search.md)).

- **Checked first.** `SearchQuery::checked` reads its filters and limit, refusing a query with
  no word, a kind or type reef doesn't know, a node's filter with a note's, or a limit outside 1
  to 100, as a `BadSearch` the API answers with 400. The CLI checks the same before it asks.
- **Scoped as a read is** (`index::query::Filter`). A plan's search keeps its own documents, the
  project's and the asker's, and asks the index whether a nearer scope has a document of the
  same source: a project's page or note that the plan has its own of is left out, as is an
  asker's note that the plan or the project names. A search of every plan keeps each plan's, and
  only the project's notes hide the asker's.
- **Filters only pick.** `Bm25::ranked` scores every live document, so a filter, asked only of a
  document that would make the top, changes which are returned and never their scores. A node's
```

```diff
             user,
             wanted: &wanted,
         };
+        let mut hits = self
+            .with_index(project, |index| query::hits(index, &query.q, &filter))
+            .await?;
+        // each note hit flagged if its paths changed since it was written (C177)
+        self.judge_hits(project, plan, user, &mut hits).await;
+        Ok(hits)
-        self.with_index(project, |index| query::hits(index, &query.q, &filter))
-            .await
     }
```

## t87@05ad051 (T, T)

- section: `design/knowledge.md#design-choices-1`
- item: `crates/reefadm/src/schema.rs` (file)
- commit: `05ad051` Attach screenshots and casts to a node (C133)

```markdown

- **A row in its plan's partition, sorted by name.** Its spec is kept as JSON in one field, as
  `NodeRow.spec` is, so a key added later changes no table. The table is appended last to
  `TABLES`, so no other table's fingerprint moves and no data directory is replaced. Its
  schema id moves in `schema.rs`, in reef-serve's version test and in reefadm's `schema.rs`.
- **Its keys:**
  - `name`: kebab-case, unique in its scope.
  - `type`.
  - `description`: one line, which a list and a search hit show.
  - `body`: markdown.
  - `links`.
  - `promote`.
- **Six types:** `gotcha`, `recipe`, `finding`, `decision`, `reference` and `feedback`. An
  unknown type is a problem.
- **Links name what it bears on, in markdown's own schemes:** `node:<ID>` a node, `note:<name>`
  another note, a path ending `.md`, with an optional `#anchor`, a page, and any other path a
```

```diff
     fn this_commits_pin_reads() {
         let source = include_str!("../../../central/reef-service/src/schema.rs");
         let pin = Schema::from_pin(source).unwrap();
+        assert_eq!(pin.id, 12424145776316150985);
-        assert_eq!(pin.id, 14478251474438974043);
         assert_eq!(
             pin.tables[0],
             ("ProjectRow".to_string(), 12832186597557680855)
         );
         assert_eq!(
             pin.tables.last().map(|(name, _)| name.as_str()),
+            Some("AttachmentsStripeMeta")
-            Some("PlanDocsRow")
         );
+        assert_eq!(pin.tables.len(), 21);
-        assert_eq!(pin.tables.len(), 18);
         // and a file with no pin says so
         assert!(Schema::from_pin("fn main() {}").is_err());
     }
```

## t80@b30fa4a (T, T)

- section: `design/code-ties.md#design-choices-8`
- item: `central/reef-app/src/canvas/diagram.rs::Diagram` (fn)
- commit: `b30fa4a` Scoped queue and comment badges (C158)

```markdown
- **Edges as [X10](../overview.md) chooses:** contains, calls, uses and implements. Contains comes
  from the parse alone. Calls and uses need names resolved, which tree-sitter can only guess at,
  and rust-analyzer's SCIP or rustdoc's JSON know at the cost of a build. X10 prices each on
  this repo and on shoal: precision and recall on a hand-checked sample of call edges, build
  time, and an update's cost after a commit.
- **Updated per commit,** for the blobs it changed, without a whole re-ingest.
- **One level at a time.** About 10k items is far past the 366 nodes the canvas has drawn. So
  the view opens crates, then a crate's modules, then a module's items with their edges, their
  outside neighbours faded.
- **The canvas made generic first** ([C193](../overview.md)). `reef-draw`'s `Scene`, `markup` and
  the app's `Diagram` take a graph whose boxes give their own label, kind and badges, so the
  code graph reuses the layout, camera, groups and search, and the plan draws as before.
- **Badged by ties and flags.** A click shows the item's source, its sections and its tests in
  the sidebar.
- **X10's findings go here,** as *What X10 found*.

```

```diff
     uid: String,
     hits: Hits,
 ) -> Element {
+    // the plan's live test runs by node, its queued nodes' spots and its nodes' open threads,
+    // which only a plan's page has
-    // the plan's live test runs by node, and its queued nodes' places, which only a plan's
-    // page has
     let runs = try_use_context::<BoxRuns>();
+    let queued = try_use_context::<QueueSpots>();
+    let comments = try_use_context::<CommentCounts>();
-    let queued = try_use_context::<QueuePlaces>();
     let Some(Shown(d)) = shown.read().clone() else {
         return rsx! {};
     };
…
         .map(|BoxRuns(runs)| runs.read().clone())
         .unwrap_or_default();
     let queued = queued
+        .map(|QueueSpots(spots)| spots.read().clone())
+        .unwrap_or_default();
+    let comments = comments
+        .map(|CommentCounts(counts)| counts.read().clone())
-        .map(|QueuePlaces(places)| places.read().clone())
         .unwrap_or_default();
+    // an item's badges: its spot in the queue, by its node's id, and its node's open threads,
+    // a collapsed group's members' added so a thread inside it still shows
+    let badges = |i: usize| -> Vec<Badge> {
+        let item = &d.scene.vis.items[i];
+        let spot = queued.get(&d.graph.node(item.node).id).copied();
+        let of = |n: usize| {
+            comments
+                .get(&d.graph.node(n).id)
+                .copied()
+                .unwrap_or_default()
+        };
+        let mut counts = of(item.node);
+        if item.collapsed {
+            for member in d.graph.descendants(item.node) {
+                counts.add(of(member));
+            }
+        }
+        badge_row(spot, counts)
-    // an item's place in the queue, by its node's id
-    let place = |i: usize| -> Option<usize> {
-        queued
-            .get(&d.graph.node(d.scene.vis.items[i].node).id)
-            .copied()
     };
     let sel = *sel.read();
     let lit = lit.read().clone().unwrap_or_default();
…
         .filter(|&i| vis.items[i].open)
         .collect();
     frames.sort_by_key(|&i| depth(i));
+    // each with its badges: its spot in the queue if the group itself is queued, and its own
+    // open threads
+    let frames: Vec<(usize, Vec<Badge>)> = frames.into_iter().map(|i| (i, badges(i))).collect();
-    // each with its place in the queue, if the group itself is queued
-    let frames: Vec<(usize, Option<usize>)> = frames.into_iter().map(|i| (i, place(i))).collect();
     // each box, with the live run on its node, which a collapsed group's own bar leaves out, and
+    // its badges
+    let boxes: Vec<(usize, Option<BoxRun>, Vec<Badge>)> = (0..vis.items.len())
-    // its place in the queue
-    let boxes: Vec<(usize, Option<BoxRun>, Option<usize>)> = (0..vis.items.len())
         .filter(|&i| !vis.items[i].open)
         .map(|i| {
             let item = &vis.items[i];
…
                 true => None,
                 false => runs.get(&d.graph.node(item.node).id).cloned(),
             };
+            (i, run, badges(i))
-            (i, run, place(i))
         })
         .collect();
     // each arrow drawn, highlighted with the selection and lit with the hover
…
         })
         .collect();
     rsx! {
+        for (i, badges) in frames {
-        for (i, queued) in frames {
             Frame {
                 d: Shown(d.clone()),
… (cut)
```

## t84@ade48a7 (T, T)

- section: `design/knowledge.md#context`
- item: `crates/reef-draw/src/view.rs::search` (fn, watches the body)
- commit: `ade48a7` A node's kind (C145)

```markdown
- **Design docs** are a plan's pages, lying over its repo's files.
- **Gotchas, recipes and references** an agent learns live in Claude Code's auto-memory,
  `~/.claude/projects/<repo>/memory`, a file per fact on one machine for one user, or nowhere.

Each is held per plan: a page's rows are partitioned by project, plan and revision, and a
node's rows by its plan. Merging a plan's branch (`reef plan branch --merged`) only re-points
the plan at the branch its own went into ([Plans' branches](store.md#plans-branches)). So
nothing a branch learned becomes the project's, and removing the plan deletes it.

The only search is the canvas box, `reef_draw::search`, a ranked substring match over a node's
id, title and kind tag. Shoal has no full-text index, and reef reads it by known partitions
only ([The store](store.md#context)).

[M18](../overview.md) keeps this knowledge per plan, per project and per user. It promotes it when a
plan merges, searches it by BM25 and by pattern, and hands it to agents as they work.

```

```diff
 /// The nodes a search finds, best first: an exact id, then ids or titles that start with the
+/// text, then ones holding it, each within the view's root before those outside it. A node's
+/// title is matched as a text list prints it too, after its kind's tag (`Feature 138 …`)
-/// text, then ones holding it, each within the view's root before those outside it
 ///
 /// # Arguments
 ///
…
             let n = g.node(i);
             let id = n.id.to_lowercase();
             let title = n.title.to_lowercase();
+            // the node as a text list names it, its kind's tag first
+            let listed = n.kind.listed(&n.title).to_lowercase();
             let rank = if id == t {
                 0
+            } else if id.starts_with(&t) || title.starts_with(&t) || listed.starts_with(&t) {
-            } else if id.starts_with(&t) || title.starts_with(&t) {
                 1
+            } else if title.contains(&t) || id.contains(&t) || listed.contains(&t) {
-            } else if title.contains(&t) || id.contains(&t) {
                 2
             } else {
                 return None;
```

## t24@458f710 (S, S)

- section: `design/architecture.md#a-model-any-source-can-feed`
- item: `crates/mdbook-reef/src/plan.rs` (file)
- commit: `458f710` Move rendering and doc resolution into reef-render

```markdown
## A model any source can feed

`Graph::build(Vec<Node>)` in `reef-model` is already independent of where nodes come from, and
`Payload { nodes }` is what the viewer reads. What sits above it is not:

- `Plan::load` in `crates/mdbook-reef/src/plan.rs` walks files with `std::fs`;
- the why, the what and the design choices are taken from linked docs read off disk;
- links follow mdbook's path conventions (`paths.rs`), and every node's provenance is a file and
  line.

```

```diff
 //! Finding a book's nodes, checking them, and rendering them for the viewer.
 
+use pulldown_cmark::{CodeBlockKind, Event, Parser, Tag, TagEnd};
+use reef_model::spec::parse_node_file;
+use reef_model::{Diagnostic, Graph, Layout, Node, ViewSpec};
+use reef_render::paths;
+use reef_render::{DocSource, FsSource, ROOT, Renderer, Sections, is_reef, md_options};
+use std::collections::HashSet;
-use crate::extract::{self, has_text};
-use crate::paths::{self, Target};
-use pulldown_cmark::{CodeBlockKind, CowStr, Event, Options, Parser, Tag, TagEnd};
-use reef_model::spec::{frontmatter_is_yaml, parse_node_file};
-use reef_model::{Diagnostic, Graph, Layout, Link, Node, Payload, PerfDoc, ViewSpec};
-use std::cell::RefCell;
-use std::collections::{HashMap, HashSet};
 use std::ops::Range;
+use std::path::Path;
-use std::path::{Path, PathBuf};
 
-/// Where links in rendered node bodies start. Each page replaces it with its way back to the
-/// book's root, so a body is rendered once however many pages show it.
-pub const ROOT: &str = "reef-root:/";
-
 /// `[preprocessor.reef]` in `book.toml`.
+#[derive(Debug, Clone, Default, serde::Deserialize)]
-#[derive(Debug, Clone, serde::Deserialize)]
 #[serde(default, rename_all = "kebab-case")]
 pub struct Config {
     /// Directories under `src` to look for nodes in. Default: all of `src`.
     pub roots: Vec<String>,
+    /// The doc sections a node's why, what, design choices and measurements are taken from.
+    #[serde(flatten)]
+    pub sections: Sections,
-    /// The subsections of a doc whose first paragraph or list says why a node's work is needed,
-    /// or the first cells of a table row (`| **Impact** | ... |`) whose second cell does.
-    pub why_sections: Vec<String>,
-    /// The subsections of a doc whose first paragraph or list says what finishing a node's
-    /// work will do, or the first cells of a table row whose second cell does.
-    #[serde(alias = "description-sections")]
-    pub what_sections: Vec<String>,
-    /// The subsections of a doc that hold a node's design choices.
-    pub design_sections: Vec<String>,
-    /// The subsections of a doc that hold the work's measurements. A linked heading without one
-    /// shows its tables instead.
-    pub performance_sections: Vec<String>,
 }
 
+/// A book's plan: its nodes checked as one graph, with the problems found in them
-impl Default for Config {
-    fn default() -> Self {
-        let v = |xs: &[&str]| xs.iter().map(|s| s.to_string()).collect();
-        Config {
-            roots: Vec::new(),
-            why_sections: v(&["Why", "Context", "Motivation", "Problem", "Symptom", "Question", "The question", "Impact"]),
-            what_sections: v(&["What it does", "What", "Summary", "Overview", "The fix"]),
-            design_sections: v(&["Design choices", "Design", "Decisions", "The fix"]),
-            performance_sections: v(&["Performance", "Results", "Benchmark", "Benchmarks", "Measurements"]),
-        }
-    }
-}
-
 pub struct Plan {
+    /// Every node, checked and briefed
-    pub src: PathBuf,
-    pub config: Config,
     pub graph: Graph,
+    /// The problems found, each with where it was written
     pub diags: Vec<Diagnostic>,
+    /// Renders the nodes against the book's docs
+    pub renderer: Renderer<Box<dyn DocSource>>,
-    headings: RefCell<HashMap<String, Option<Vec<(String, String, u8)>>>>,
 }
 
-pub fn md_options() -> Options {
-    Options::ENABLE_TABLES
-        | Options::ENABLE_FOOTNOTES
-        | Options::ENABLE_STRIKETHROUGH
-        | Options::ENABLE_TASKLISTS
-        | Options::ENABLE_HEADING_ATTRIBUTES
-}
… (cut)
```

## t296@a7e8e2c (S, S)

- section: `docs/src/internals/knowledge.md#promotion`
- item: `crates/reef-api/src/history.rs::Edited` (enum)
- commit: `a7e8e2c` Move nodes between plans, everything of theirs with them (C99)

```markdown
  `Service::promote` takes (`promote_item`).
  - **Notes go in rounds** until a round promotes none, so notes that link each other land
    together. Pages go after notes, since a project's page's note links name the project's.
  - **Each write is judged as a project's note or page edit is.** It goes through
    `Store::edit_wide_note_from` or `edit_project_page_from`, which keep an `Edited::Promoted`
    beside the write's own edit in the project item's history.
  - **A promoted item's review is marked promoted,** its base set to the project's new version.
  - **A flagged conflict or taken item, or one refused, is held,** its review's `held` saying why.
- **A feature or an issue becomes a register entry** (`Store::keep_register_entry`). The
  `PromotionRow` is written under the empty plan's name, keyed `<plan>/<ID>`, under the projects'
  lock. An `Edited::Promoted` goes in the node's own history.
- **Forks and flags are a plan's own writes.**
  - `NoteEdit::Fork` and `PageEdit::Fork` are judged as new puts in the plan. They are stale if
    the project's item isn't at `from`. The plan's write lock keeps the base, and a note's spec
    is flagged by the store.
  - `PageEdit::Flag` writes only the item's row, and keeps a `promote` key's edit in the page's
```

```diff
         #[serde(default, skip_serializing_if = "Option::is_none")]
         to: Option<String>,
     },
+    /// The node moved from one plan of its project to another, its work and comments with it
+    Relisted {
+        /// The plan it left
+        from: String,
+        /// The plan it joined
+        to: String,
+    },
     /// A kind of edit a newer reef kept, which this one can't read
     #[serde(other)]
     Other,
```

## t394@e72e917 (S, S)

- section: `docs/src/internals/service.md#the-service`
- item: `central/reef-service/src/store.rs::Store::write_plan_checked` (fn, watches the body)
- commit: `e72e917` Keep a plan's design pages with it, over its repo's files

```markdown
  node can't be removed while a page links it. `reef import` writes each link into a book's
  node file so, naming the node that heads the file, and `reef export` writes each back to the
  file its node lands in (C68).
- **The check runs under the plan's write lock**, through `Store::put_checked` and
  `Store::write_plan_checked`, so two writes that are fine alone can't break the plan together.
  It builds the plan off the async threads, since its docs are files.
- **`check` and `payload`** give a plan's problems and the viewer's payload. The payload's doc
  links are absolute paths under the plan's `docs/` (`reef_api::paths::docs`), where `doc_page`
  renders each doc as the page mdbook would write for it: a `<main>` holding the doc, each
  heading under mdbook's id, so the viewer's *Read here* cuts its section out unchanged. Only
  markdown is served, so an image a doc shows doesn't load there.
- **Each applied write is a change.** A project registered, a plan listed, a batch put, a page
  edited or a whole plan written goes to every subscriber of `Service::changes`, after the write's lock is let go,
  so two writers' changes to one plan can arrive in either order; each put names its node's new
  version. `Service::end_changes` closes every subscriber, as a server does before it stops.
- **Each project's knowledge is indexed in memory** ([The knowledge index](knowledge.md)), built
```

```diff
     /// Writes a whole plan as a new revision, if a check finds no problem it would add
     ///
     /// Under the plan's write lock, this prunes what a killed write left, reads the current
+    /// revision and pages, and hands `check` the plan as it stands and as this write would make
+    /// it. A check that finds problems refuses the write before a revision is reserved, so
+    /// nothing is written. Otherwise the plan is written as `write_plan` writes it.
-    /// revision, and hands `check` the plan as it stands and as these nodes would make it. A
-    /// check that finds problems refuses the write before a revision is reserved, so nothing
-    /// is written. Otherwise the nodes are written as `write_plan` writes them.
     ///
     /// The check runs under the plan's write lock, so it must not read or write this plan
     /// through the store, or it waits forever.
…
     /// # Arguments
     ///
     /// * `plan` - The plan's full name
+    /// * `write` - Every node of the plan, each a node of its own, and its pages if they change
-    /// * `nodes` - Every node of the plan, each a node of its own
     /// * `check` - Finds the problems the write would add, or none
     #[instrument(name = "Store::write_plan_checked", skip_all, err(Debug))]
     pub async fn write_plan_checked<F, Fut>(
         &self,
         plan: &PlanName,
+        write: PlanWrite,
-        mut nodes: Vec<NodeWrite>,
         check: F,
     ) -> anyhow::Result<Rewrite>
     where
         F: FnOnce(Proposal) -> Fut + Send,
         Fut: Future<Output = anyhow::Result<Vec<Diagnostic>>> + Send,
     {
+        let PlanWrite { mut nodes, pages } = write;
+        // every node and page must be one the store can keep, under a name no other has
-        // every node must be one the store can keep, under an id no other node has
         check_plan_nodes(plan, &nodes)?;
+        if let Some(pages) = &pages {
+            check_pages(pages)?;
+        }
         // one write to this plan at a time, so the check judges the plan this lands on
         let _write = self.writing(plan).await;
         let row = self.plan_row(plan).await?;
…
             .iter()
             .map(|node| (node.spec.id.clone(), node.version))
             .collect();
+        // and the pages as they stand, whose versions each page carries on
+        let stood = self.page_revision(plan, row.pages_current, None).await?;
+        let old_pages: HashMap<String, u64> = stood
+            .iter()
+            .map(|page| (page.path.clone(), page.version))
+            .collect();
+        // judge the plan as this write would make it, and write nothing if it adds a problem
-        // judge the plan as these nodes would make it, and write nothing if it adds a problem
         in_written_order(&mut nodes);
         let before = records(plan, current.into_iter().map(NodeWrite::from).collect())?;
         let proposal = Proposal {
             before,
             after: records(plan, nodes.clone())?,
+            pages: stood.into_iter().map(PageWrite::from).collect(),
+            pages_after: pages.clone(),
         };
         let problems = check(proposal).await?;
         if !problems.is_empty() {
             return Ok(Rewrite::Refused(problems));
         }
         // write the new revision, make it current and prune the old one
+        let pages = pages.map(|pages| pages_moved_on(pages, &old_pages));
         let rewritten = self
+            .rewrite(plan, row, recovered, moved_on(nodes, &old), pages)
-            .rewrite(plan, row, recovered, moved_on(nodes, &old))
             .await?;
         Ok(Rewrite::Applied(rewritten))
     }
```

## t32@f0c228d (S, S)

- section: `design/architecture.md#design-choices-2`
- item: `central/reef-service/src/schema.rs::tests::SCHEMA_ID` (const)
- commit: `f0c228d` Keep each plan's activity, and answer its last update and nodes done (C119)

```markdown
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
```

```diff
     /// The schema's structural id, which moves with any change to a row, a table or a projection
+    const SCHEMA_ID: u64 = 3127319649985226656;
-    const SCHEMA_ID: u64 = 13509127152932721421;
```

## t105@0d877dd (S, S)

- section: `design/store.md#design-choices-8`
- item: `crates/reef-api/src/history.rs::Edited` (enum)
- commit: `0d877dd` Name who registered, looped, attached and managed users (C89)

```markdown

- **A table of its own, not a field of `ProjectRow` or `PlanRow`,** neither of which has a JSON
  field, so a field there would change a row and need a fresh data directory. The project's
  every plan's row sits under the empty plan name, which no plan has, so one partition read
  gives every one that covers a plan of the project.
- **Each row keeps every preference set there,** as one JSON field, each with who set it and
  when, so one is set or cleared by one write: `if_absent` for a project or plan with no row, else
  over the version read. A row left empty by a clear stays, holding nothing.
- **Written under the registrations' lock,** which a project's or a plan's removal holds
  throughout. The project is checked as registered, and the plan as listed, under it, so nothing
  is written back into one going.
- **Gone with what they are for.** A project's removal deletes every row of its partition, and a
  plan's removal its own row, with the plan's branch and docs, leaving the project's.
- **Kept in the users' log,** an `Edited::PreferredForEveryone` in the users' subject beside the
  acts on users and the removals, since admins set them and read that log.

```

```diff
         #[serde(default, skip_serializing_if = "std::ops::Not::not")]
         again: bool,
     },
+    /// An act on a pane's loop, or on the session running in it
+    Loop {
+        /// The pane whose loop or session it was
+        pane: Pane,
+        /// What was done
+        act: LoopAct,
+    },
+    /// An act on one of reef's users
+    User {
+        /// The user's name
+        name: String,
+        /// What was done
+        act: UserAct,
+    },
     /// A kind of edit a newer reef kept, which this one can't read
     #[serde(other)]
     Other,
```

## t102@210b475 (S, S)

- section: `design/store.md#design-choices-14`
- item: `crates/reef-api/src/history.rs::Edited` (enum)
- commit: `210b475` Show a node's timeline, and keep each start in its history (C90)

```markdown
- **Writes take the plan's write lock.** A removal is refused while the node's text or evidence
  names the attachment, which a put of the node changes under the same lock. A put needs the
  node in the plan's current revision. A removed node keeps its attachments, as it keeps its
  work record.
- **Kept in the node's history,** as `Edited::Attached` and `Edited::Detached`, with no version,
  since an attachment leaves the node's spec as it was. Each is a change,
  `attachments-changed`, to the node's plan.
- **A move copies the rows alone.** The objects are named by the rows, so the rows move to the
  other plan's keys and the bytes stay where they are.
- **An inline pool.** The in-process pool binds the bucket to a pool of one copy and no devices,
  `inline: 8MiB`, so each object is a row of the bucket's own tables, logged and archived with
  the rest. An external node binds it in its `shoal.yml`, without which shoal won't start;
  `reef-shoal` checks for it first.
- **Joined the schema last.** The table and the bucket were appended after every other field, so
  no table's fingerprint moved and an existing data directory opens: C133's binary read back a
  copy of one the release before it wrote, and attached a cast there.
```

```diff
         /// The node taken off
         node: NodeName,
     },
+    /// The node's work was started, by `reef start`, which leaves its version as it was
+    Started {
+        /// When its work record says it started, in milliseconds since the epoch
+        started_at: u64,
+        /// The branch checked out where it started, or `None` on a detached HEAD
+        #[serde(default, skip_serializing_if = "Option::is_none")]
+        branch: Option<String>,
+        /// The commit HEAD was at
+        start: String,
+        /// Whether it was started before, so this start replaced that one
+        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
+        again: bool,
+    },
     /// A kind of edit a newer reef kept, which this one can't read
     #[serde(other)]
     Other,
```

## t86@d9fe508 (S, S)

- section: `design/knowledge.md#design-choices-1`
- item: `central/reef-service/src/schema.rs::tests::TABLES` (const)
- commit: `d9fe508` Keep each pane's terminal loop, handed to every session that starts there

```markdown
### Design choices

- **A row in its plan's partition, sorted by name.** Its spec is kept as JSON in one field, as
  `NodeRow.spec` is, so a key added later changes no table. The table is appended last to
  `TABLES`, so no other table's fingerprint moves and no data directory is replaced. Its
  schema id moves in `schema.rs`, in reef-serve's version test and in reefadm's `schema.rs`.
- **Its keys:**
  - `name`: kebab-case, unique in its scope.
  - `type`.
  - `description`: one line, which a list and a search hit show.
  - `body`: markdown.
  - `links`.
  - `promote`.
- **Six types:** `gotcha`, `recipe`, `finding`, `decision`, `reference` and `feedback`. An
  unknown type is a problem.
- **Links name what it bears on, in markdown's own schemes:** `node:<ID>` a node, `note:<name>`
```

```diff
         ("RevisionRow", 17497476575540100941),
         ("RevisionFileRow", 2270476186678581084),
         ("CommentRow", 11872189191251839750),
+        ("LoopRow", 8656995277351789761),
     ];
```

## t137@5cde8e3 (S, S)

- section: `docs/src/internals/api.md#the-json-api`
- item: `crates/reef-api/src/comment.rs::Thread` (struct)
- commit: `5cde8e3` Name who made each edit, comment and work record, and show it in the app (C50)

```markdown
| `POST …/plans/{plan}/work/{id}/captures` `AddCapture` | `Captured`: 200 if kept or unchanged, the node's threads followed to its latest revision and its trailers' threads resolved, 409 if started again since, 422 if not started |
| `GET …/plans/{plan}/work/{id}/revisions` | every `Revision` of the node, oldest first, its files without their hunks |
| `GET …/plans/{plan}/work/{id}/revisions/{n}` | the `Revision`, or 404 |
| `GET …/plans/{plan}/work/{id}/revisions/{n}/files/{*path}` | the `FileDiff`, its hunks and lines, or 404 if the revision doesn't list it |
| `GET …/plans/{plan}/comments` | every `Thread` of the plan, by number, its comments rendered, a line's with where it was `followed` and the revision it went `outdated` in |
| `GET …/plans/{plan}/nodes/{id}/comments` | every `Thread` on the node, by number |
| `POST …/plans/{plan}/nodes/{id}/comments` `NewThread` | `Commented`: 200, 422 if the node is not in its plan or the line not in its revisions |
| `GET …/plans/{plan}/comments/{n}` | the `Thread`, or 404 |
| `POST …/plans/{plan}/comments/{n}/replies` `NewReply` | `Commented`: 200, or 422 if no thread starts at `n` |
| `PUT …/plans/{plan}/comments/{n}/state` `MarkThread` | `Marked`: 200, 409 if stale, 422 if no thread starts at `n` |
| `POST …/plans/{plan}/comments/{n}/resolution` `ResolveThread` | `Resolved`: 200, 409 if stale, 422 if no thread starts at `n` or the project has no such revision |
| `GET /api/v1/loops` | every `Loop`, by pane |
| `POST /api/v1/loops` `EditLoop` | `LoopEdited`: 200 if written, 409 if the pane's loop feeds another project or plan or another loop holds the node, 422 if the pane has no loop or the node isn't the loop's or in its plan |
| `GET /api/v1/projects/{project}/loops` | every `Loop` feeding the project, by pane, each naming who started it and changed it last |
| `GET /api/v1/projects/{project}/loops/history?older=&limit=` | a `HistoryPage` of the acts on its loops and sessions, newest first |
| `POST /api/v1/test-runs` `OpenRun` | the `TestRun` opened, 400 for an id a path can't hold or a node with no plan or not in it, 404 if the project or plan isn't there |
```

```diff
     /// Each change linked to it as one that answered it, oldest first
     #[serde(default, skip_serializing_if = "Vec::is_empty")]
     pub resolutions: Vec<Resolution>,
+    /// Each time it was marked open or resolved by hand, oldest first
+    #[serde(default, skip_serializing_if = "Vec::is_empty")]
+    pub marks: Vec<ThreadMark>,
     /// Whether its first comment is pending in a review not yet submitted, so it is shown only
     /// where pending threads are asked for, and can't be resolved
     #[serde(default, skip_serializing_if = "std::ops::Not::not")]
```

## t7@b30fa4a (S, S)

- section: `design/app.md#design-choices-20`
- item: `central/reef-app/src/canvas/diagram.rs::Frame` (fn)
- commit: `b30fa4a` Scoped queue and comment badges (C158)

```markdown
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
```

```diff
+/// An open group's frame, header and count, and its badges: its spot in the queue if it is
+/// queued whole, and its own open threads
-/// An open group's frame, header and count, and its place in the queue if it is queued whole
 ///
 /// # Arguments
 ///
…
 /// * `i` - The group's item
 /// * `lit` - Whether the pointer's hover lights it
 /// * `hits` - Where it says it was pressed
+/// * `badges` - Its badges, right to left along its head's top edge
-/// * `queued` - Its place in the plan's queue, if the group itself is queued
 #[component]
+fn Frame(d: Shown, i: usize, lit: bool, hits: Hits, badges: Vec<Badge>) -> Element {
-fn Frame(d: Shown, i: usize, lit: bool, hits: Hits, queued: Option<usize>) -> Element {
     let (g, it, r) = (&d.0.graph, &d.0.scene.vis.items[i], d.0.scene.out.rects[i]);
     let n = g.node(it.node);
     let (done, total) = g.progress(it.node);
…
                 text_anchor: "end",
                 "{done}/{total}"
             }
+            // along the head's top edge from its right corner, outside the head, so a press
+            // selects the group
+            BadgeRow {
+                right: r.right() + BADGE_OVERHANG,
+                y: r.y,
+                room: w + BADGE_OVERHANG,
+                badges,
-            // on the head's top right corner, outside the head, so a press selects the group
-            if let Some(place) = queued {
-                QueuedBadge { x: r.right(), y: r.y, place }
             }
         }
     }
```

## t32@fd88cbd (S, S)

- section: `design/architecture.md#design-choices-2`
- item: `central/reef-service/src/schema.rs::tests::SCHEMA_ID` (const)
- commit: `fd88cbd` Read each plan's docs at the branch it follows (C92)

```markdown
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
```

```diff
     /// The schema's structural id, which moves with any change to a row, a table or a projection
+    const SCHEMA_ID: u64 = 13509127152932721421;
-    const SCHEMA_ID: u64 = 12512966910162319123;
```

## t432@e2e7030 (S, S)

- section: `docs/src/internals/store.md#the-store`
- item: `central/reef-service/src/store.rs::Proposal` (struct)
- commit: `e2e7030` Name a plan's docs, and answer them as a book of chapters (C122)

```markdown
- **A project's own pages are page rows under the empty plan name** (`Store::project_pages`,
  `Store::edit_project_page_checked`, C169), at revision 0, which no plan's revision is, since a
  project has no plan row. Each edit is one row's conditional write over the version read, kept
  under `page//<path>` and in the activity under the empty plan's name. Every checked write of a
  plan reads them under the plan's write lock, beside its own pages (`Proposal::project_pages`),
  so a doc link may lead to one, and `Store::snapshot` reads them with the plan's. An edit holds
  the projects' lock and every plan's write lock, and is judged against each plan as it stands
  with the project's pages before and after, so one that takes out a page or heading any plan
  links is refused. Its links to notes are judged against the project's notes, and a project
  note's removal against them too. Removing a plan leaves them; removing the project takes
  them, with every page's history its partition and activity name.
- **A project's queue is one row an entry** (`Store::edit_queue`), sorted by a rank string
  (`rank`), so an edit writes one row. A move writes its new row, then deletes its old one; of a
  node's two rows the later write wins, and the next edit prunes the other. A rank grown past 32
  characters spreads the queue anew, an entry at a time, last first. An `AddAll` of several
  nodes of one plan (C131) places them a node at a time under the one lock, the first where
```

```diff
     /// The branch the plan follows, read under its write lock, whose docs the check reads, or
     /// `None` for its project's own
     pub branch: Option<String>,
+    /// The docs the plan names, read under the same lock, whose chapters the check reads, or
+    /// `None` for none (C122)
+    pub docs: Option<String>,
 }
```

## t436@5cde8e3 (S, S)

- section: `docs/src/internals/store.md#the-store`
- item: `central/reef-service/src/store.rs::Store::edit_queue` (fn, watches the body)
- commit: `5cde8e3` Name who made each edit, comment and work record, and show it in the app (C50)

```markdown
  with the project's pages before and after, so one that takes out a page or heading any plan
  links is refused. Its links to notes are judged against the project's notes, and a project
  note's removal against them too. Removing a plan leaves them; removing the project takes
  them, with every page's history its partition and activity name.
- **A project's queue is one row an entry** (`Store::edit_queue`), sorted by a rank string
  (`rank`), so an edit writes one row. A move writes its new row, then deletes its old one; of a
  node's two rows the later write wins, and the next edit prunes the other. A rank grown past 32
  characters spreads the queue anew, an entry at a time, last first. An `AddAll` of several
  nodes of one plan (C131) places them a node at a time under the one lock, the first where
  asked and each after the one before, and keeps them as one history entry.
- **Each plan's entries are a queue of their own** (C94), in the same partition. A place is
  found among the node's own plan's entries, then its rank is made between the two rows beside
  that place in the whole partition, since the rank is the partition's sort key and two plans'
  rows must never share one. A node beside another plan's entry is refused. Each edit is kept
  under `queue/<plan>` and under the project's `queue`, so the project's history still spans
  every plan.
```

```diff
     /// The store keeps rows; it doesn't check the nodes named are in their plans. The service
     /// does.
     ///
+    /// An edit that changed the queue keeps an entry in its history, under the queue's lock.
+    ///
     /// # Arguments
     ///
     /// * `project` - The project whose queue to edit
     /// * `edit` - The edit
+    /// * `author` - Who edits it
     #[instrument(name = "Store::edit_queue", skip_all, err(Debug))]
+    pub async fn edit_queue(
+        &self,
+        project: &str,
+        edit: QueueEdit,
+        author: &Author,
+    ) -> anyhow::Result<Queued> {
-    pub async fn edit_queue(&self, project: &str, edit: QueueEdit) -> anyhow::Result<Queued> {
         // every node the edit names is of this project's
         let named = std::iter::once(edit.node()).chain(edit.place().and_then(Place::anchor));
         for node in named {
…
                 return Err(Unkeepable(message).into());
             }
         }
+        // one write to a project's queue at a time, its history kept under the same lock
-        // one write to a project's queue at a time
         let lock = self.queue_lock(project);
         let _write = lock.lock().await;
+        let (queued, edited) = self.edit_queue_held(project, &edit).await?;
+        if let Some(edited) = edited {
+            let pending = history::Pending {
+                subject: crate::schema::QUEUE_SUBJECT.to_string(),
+                version: None,
+                edits: vec![edited],
-        // the queue as it stands, after pruning what a killed write left
-        let read = self.queue_rows(project).await?;
-        let mut seq = read.iter().map(|row| row.seq).max().unwrap_or(0);
-        let (mut rows, leftovers) = settle(read);
-        self.prune_queue(leftovers).await?;
-        let node = edit.node();
-        let queued = rows.iter().any(|row| is_entry_of(row, node));
-        let at = match &edit {
-            // taking a node off deletes its one row
-            QueueEdit::Remove { .. } => {
-                let Some(i) = rows.iter().position(|row| is_entry_of(row, node)) else {
-                    return Ok(Queued::NotQueued { node: node.clone() });
-                };
-                let row = rows.remove(i);
-                self.delete_row(&row).await?;
-                return Ok(Queued::Applied {
-                    queue: ranked_all(&rows)?,
-                });
-            }
-            // a move is of a node already queued
-            QueueEdit::Move { .. } if !queued => {
-                return Ok(Queued::NotQueued { node: node.clone() });
-            }
-            QueueEdit::Add { at, .. } | QueueEdit::Move { at, .. } => at,
-        };
-        // a queued node placed beside itself stays where it is
-        if queued && at.anchor() == Some(node) {
-            return Ok(Queued::Applied {
-                queue: ranked_all(&rows)?,
-            });
-        }
-        // at most twice: once as the queue stands, and once spread anew if that was too long
-        let mut spread = false;
-        loop {
-            // where the node goes among the other entries
-            let old = rows.iter().position(|row| is_entry_of(row, node));
-            let others: Vec<&QueueRow> =
-                rows.iter().filter(|row| !is_entry_of(row, node)).collect();
-            let index = match place_index(&others, at) {
-                Ok(index) => index,
-                Err(anchor) => return Ok(Queued::NotQueued { node: anchor }),
             };
+            self.keep_edits(project, author, false, vec![pending]).await;
-            // a node placed where it already is changes nothing
-            if old == Some(index) {
-                return Ok(Queued::Applied {
… (cut)
```

## t85@d9fe508 (S, S)

- section: `design/knowledge.md#design-choices-1`
- item: `central/reef-service/src/schema.rs` (file)
- commit: `d9fe508` Keep each pane's terminal loop, handed to every session that starts there

```markdown

- **A row in its plan's partition, sorted by name.** Its spec is kept as JSON in one field, as
  `NodeRow.spec` is, so a key added later changes no table. The table is appended last to
  `TABLES`, so no other table's fingerprint moves and no data directory is replaced. Its
  schema id moves in `schema.rs`, in reef-serve's version test and in reefadm's `schema.rs`.
- **Its keys:**
  - `name`: kebab-case, unique in its scope.
  - `type`.
  - `description`: one line, which a list and a search hit show.
  - `body`: markdown.
  - `links`.
  - `promote`.
- **Six types:** `gotcha`, `recipe`, `finding`, `decision`, `reference` and `feedback`. An
  unknown type is a problem.
- **Links name what it bears on, in markdown's own schemes:** `node:<ID>` a node, `note:<name>`
  another note, a path ending `.md`, with an optional `#anchor`, a page, and any other path a
```

```diff
 //! reef's shoal schema: projects, plans, each revision's nodes and pages, each project's queue,
+//! its nodes' work records, each node's captured revisions and their files, each plan's
+//! comments, and the terminal loops
-//! its nodes' work records, and each node's captured revisions and their files
 //!
 //! Shoal on its `ScanSupport` branch has no client table scans, so everything reef lists sits in
 //! a partition whose key it already knows. All projects share one constant partition, a project's
 //! plans sit in that project's, a plan's nodes and its pages each sit in a partition of their
 //! revision, and a project's queue and its work records each sit in a partition of their own. A
 //! node's revisions sit in the node's partition, and each revision's files in the revision's.
+//! Every loop shares one constant partition, as projects do, sorted by the pane it feeds.
 //! Sort keys are a single `String` there, so each table sorts by a name, an id, a path, a rank, a
 //! node's name within its project, or a revision's number padded to sort as a number does.
 //!
…
 /// The one partition every project is listed in
 pub const PROJECTS: &str = "projects";
 
+/// The one partition every loop is kept in
+pub const LOOPS: &str = "loops";
+
 /// A project: a name and the repo its plans describe
 #[derive(
     Debug, Clone, PartialEq, Archive, Serialize, Deserialize, ShoalSortedTable, DeepSizeOf,
…
     pub record: String,
 }
 
+/// One terminal loop: the pane its session runs in, the project it feeds it from, the node it
+/// holds and whether it is paused
+///
+/// Every loop shares one partition, sorted by its pane's key, so one pane keeps one loop, and a
+/// node another loop holds is found by reading one partition. Its record is one JSON field, as a
+/// work record is, so what a loop keeps can change without changing this table. A start writes
+/// the row `if_absent`, every other change over the version read, and a stop deletes it by
+/// version.
+#[derive(
+    Debug, Clone, PartialEq, Archive, Serialize, Deserialize, ShoalSortedTable, DeepSizeOf,
+)]
+#[rkyv(derive(Debug))]
+#[shoal_table(db = "Reef")]
+pub struct LoopRow {
+    /// The listing partition, always [`LOOPS`]
+    #[shoal(partition)]
+    pub list: String,
+    /// The pane's key, such as `zellij:reef:0`, which sorts the listing
+    #[shoal(sort)]
+    pub pane: String,
+    /// Bumped by every write of this row, so a later write can name the one it read
+    #[shoal(filter)]
+    pub version: u64,
+    /// The loop as JSON, its pane and version left to the fields beside it
+    pub record: String,
+}
+
 /// reef's database
 ///
 /// With `embedded` this is the full schema, which also generates the client. Without it only the
…
     pub revision_files: PersistentSortedTable<RevisionFileRow, FileSystem>,
     /// Each plan's comments, by number
     pub comments: PersistentSortedTable<CommentRow, FileSystem>,
+    /// Every terminal loop, by pane
+    pub loops: PersistentSortedTable<LoopRow, FileSystem>,
 }
 
 #[cfg(test)]
…
     use shoal::shared::traits::QuerySupport;
 
     /// The schema's structural id, which moves with any change to a row, a table or a projection
+    const SCHEMA_ID: u64 = 8077356931606017743;
-    const SCHEMA_ID: u64 = 12274217948300618264;
 
     /// Each table's fingerprint, in the order the schema serves them
     const TABLES: &[(&str, u64)] = &[
…
         ("RevisionRow", 17497476575540100941),
         ("RevisionFileRow", 2270476186678581084),
         ("CommentRow", 11872189191251839750),
+        ("LoopRow", 8656995277351789761),
     ];
 
     /// The schema is pinned, so changing it is a deliberate act that needs a fresh data directory
```

## t102@a7e8e2c (S, S)

- section: `design/store.md#design-choices-14`
- item: `crates/reef-api/src/history.rs::Edited` (enum)
- commit: `a7e8e2c` Move nodes between plans, everything of theirs with them (C99)

```markdown
- **Writes take the plan's write lock.** A removal is refused while the node's text or evidence
  names the attachment, which a put of the node changes under the same lock. A put needs the
  node in the plan's current revision. A removed node keeps its attachments, as it keeps its
  work record.
- **Kept in the node's history,** as `Edited::Attached` and `Edited::Detached`, with no version,
  since an attachment leaves the node's spec as it was. Each is a change,
  `attachments-changed`, to the node's plan.
- **A move copies the rows alone.** The objects are named by the rows, so the rows move to the
  other plan's keys and the bytes stay where they are.
- **An inline pool.** The in-process pool binds the bucket to a pool of one copy and no devices,
  `inline: 8MiB`, so each object is a row of the bucket's own tables, logged and archived with
  the rest. An external node binds it in its `shoal.yml`, without which shoal won't start;
  `reef-shoal` checks for it first.
- **Joined the schema last.** The table and the bucket were appended after every other field, so
  no table's fingerprint moved and an existing data directory opens: C133's binary read back a
  copy of one the release before it wrote, and attached a cast there.
```

```diff
         #[serde(default, skip_serializing_if = "Option::is_none")]
         to: Option<String>,
     },
+    /// The node moved from one plan of its project to another, its work and comments with it
+    Relisted {
+        /// The plan it left
+        from: String,
+        /// The plan it joined
+        to: String,
+    },
     /// A kind of edit a newer reef kept, which this one can't read
     #[serde(other)]
     Other,
```

## t237@d9fe508 (S, S)

- section: `docs/src/internals/central.md#the-central-workspace`
- item: `crates/reef/src/lib.rs` (file)
- commit: `d9fe508` Keep each pane's terminal loop, handed to every session that starts there

```markdown
               pages
```

The service's data types, and the JSON API's requests, answers, routes and changes, are
`reef-api`'s, in reef's stable workspace (`crates/reef-api`), so the API's clients need neither
shoal nor this workspace. One is `reef` (`crates/reef`), the terminal's client: `reef project
add|fetch|ls|show`, `reef plan new|ls`, `reef node put|get|rm`, `reef page ls|get|put|rm`, `reef
status`, `reef accept`, `reef check`, `reef next`, `reef queue add|move|rm|ls`, `reef take --here`
and `reef work`, which record and show where a node's work happens, `reef node capture`, which keeps
a node's changes in its worktree as a revision and resolves the comments its commits'
`Reef-Resolves` trailers name, `reef comment ls|reply|resolve`, which list a plan's open threads,
reply in one and resolve one by hand, `reef start`, `reef stop` and `reef loop pause|ls`, which
keep the terminal loop of the pane a session runs in, `--width` setting how many nodes it works at
once, the start asking for its first node and attaching the session, `reef take`, which takes
that loop's next node and starts it, as the MCP tool next_task does, or the next group for a loop
wider than one, or a done node again for a round of its open comments, `reef take <node>`, which
```

```diff
 //!   linked to it.
 //! - **The queue** ([`queue`]): the user's order of work across a project's plans, added to,
 //!   moved, taken off and listed, each entry with what next makes of it.
+//! - **The loop** ([`loops`]): the terminal loop of the pane a session runs in, started,
+//!   paused, stopped and listed, and handed to each session that starts in its pane by the
+//!   SessionStart hook.
 //! - **Import** ([`import`]): a book's plan read from its files, checked, and written into a
 //!   plan as one revision, each inline member a node of its own, each page the plan's own, and
 //!   each link leading where it did.
…
 pub mod export;
 pub mod git;
 pub mod import;
+pub mod loops;
 pub mod mcp;
 pub mod node;
 pub mod page;
```

## t153@418343e (M, M)

- section: `docs/src/internals/api.md#the-json-api`
- item: `crates/reef-api/src/node.rs::Checked` (enum)
- commit: `418343e` Serve the service as a JSON API on axum
- moved by body, from `central/reef-service/src/store.rs::Checked`

```markdown
| `GET …/plans/{plan}` | its `PlanInfo`, naming the revision readers load and the branch it follows |
| `DELETE …/plans/{plan}` | `PlanRemoved`: 200 with how many nodes it had, 404 if its project lists no plan of the name, 409 if a loop over every plan of the project holds one of its nodes, naming its pane and the node, 401 or 403 unless an admin asks (C164) |
| `PUT …/plans/{plan}/branch` `PlanBranch` | `Branched`: 200 if it follows the branch now, its `promotion` saying what a change onto the project's own branch promoted and listed (C174), or 422 if the repo has no such branch or the plan's links would break there |
| `GET …/plans/{plan}/nodes` | its `Listing` |
| `POST …/plans/{plan}/nodes` `Puts` | `Checked`: 200, 409 if stale, 422 if it would add a problem |
| `GET …/plans/{plan}/nodes/{id}` | the `StoredNode` |
| `POST …/plans/{plan}/move` `MoveNodes` | `Moved`: 200 if they moved to the plan named, everything of theirs with them, 404 if one isn't in the plan, 409 if the other plan has its id or a loop holds it, 422 if either plan would gain a problem |
| `GET …/plans/{plan}/nodes/{id}/history?older=&limit=` | a `HistoryPage` of the node's `Logged` edits, newest first, a node removed included |
| `PUT …/plans/{plan}/revision` `PlanWrite` | `Rewrite`: 200, or 422 if it would add a problem |
| `GET …/plans/{plan}/payload` | the viewer's `Payload` |
| `GET …/plans/{plan}/check` | its problems, as check prints them |
| `GET …/plans/{plan}/docs/{*path}` | a doc as its HTML page (`docs/design.html` for `docs/design.md`), the plan's page or the repo's file, or 404 |
| `GET …/plans/{plan}/book` | its docs as a `Book`: what it was read from (`folder`, `summary` or `plan`), a summary's title, and its items, each a `chapter` with its title, doc, node, served `page`, mdbook number and own items, a `part` or a `separator`; or 404 if the plan isn't listed |
| `PUT …/plans/{plan}/book` `PlanDocs` | `DocsNamed`: 200 if it reads those docs now, 422 if they aren't there or would add a problem, or 404 if the plan isn't listed |
| `GET …/plans/{plan}/pages` | its own pages: a `PageListing` |
| `POST …/plans/{plan}/pages` `PageEdit` | `PageEdited`: 200, 409 if stale, 422 if it would add a problem; a `fork` of a project's page, or a `flag` to promote one of the plan's, too (C174) |
```

```diff
 /// What came of a checked batch of puts
+#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
+#[serde(rename_all = "kebab-case")]
-#[derive(Debug, Clone, PartialEq, Eq)]
 pub enum Checked {
     /// Every put was written
     Applied {
```

## t9@e355e3e (M, M)

- section: `design/app.md#design-choices-20`
- item: `crates/reef-draw/src/markup.rs::diagram` (fn, watches the body)
- commit: `e355e3e` Draw both viewers from reef-draw, apart from reef-view's DOM
- moved by rename, from `crates/reef-view/src/markup.rs::diagram`

```markdown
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
```

```diff
(the item's text is the same on both sides)
```

## t154@418343e (M, M)

- section: `docs/src/internals/api.md#the-json-api`
- item: `crates/reef-api/src/node.rs::Listing` (struct)
- commit: `418343e` Serve the service as a JSON API on axum
- moved by body, from `central/reef-service/src/store.rs::Listing`

```markdown
| `GET /api/v1/projects/{project}/plan-summaries` | every `PlanSummary`, in its listing's order: the plan's `PlanInfo`, the commit its docs are read at, its nodes by status with its groups left out, its last update, its nodes done in the last 24 hours, each node in progress with who started its work, its live sessions and runs, its state (`testing`, `sessions` or `no-sessions`) and whether it is `active` |
| `GET …/plans/{plan}` | its `PlanInfo`, naming the revision readers load and the branch it follows |
| `DELETE …/plans/{plan}` | `PlanRemoved`: 200 with how many nodes it had, 404 if its project lists no plan of the name, 409 if a loop over every plan of the project holds one of its nodes, naming its pane and the node, 401 or 403 unless an admin asks (C164) |
| `PUT …/plans/{plan}/branch` `PlanBranch` | `Branched`: 200 if it follows the branch now, its `promotion` saying what a change onto the project's own branch promoted and listed (C174), or 422 if the repo has no such branch or the plan's links would break there |
| `GET …/plans/{plan}/nodes` | its `Listing` |
| `POST …/plans/{plan}/nodes` `Puts` | `Checked`: 200, 409 if stale, 422 if it would add a problem |
| `GET …/plans/{plan}/nodes/{id}` | the `StoredNode` |
| `POST …/plans/{plan}/move` `MoveNodes` | `Moved`: 200 if they moved to the plan named, everything of theirs with them, 404 if one isn't in the plan, 409 if the other plan has its id or a loop holds it, 422 if either plan would gain a problem |
| `GET …/plans/{plan}/nodes/{id}/history?older=&limit=` | a `HistoryPage` of the node's `Logged` edits, newest first, a node removed included |
| `PUT …/plans/{plan}/revision` `PlanWrite` | `Rewrite`: 200, or 422 if it would add a problem |
| `GET …/plans/{plan}/payload` | the viewer's `Payload` |
| `GET …/plans/{plan}/check` | its problems, as check prints them |
| `GET …/plans/{plan}/docs/{*path}` | a doc as its HTML page (`docs/design.html` for `docs/design.md`), the plan's page or the repo's file, or 404 |
| `GET …/plans/{plan}/book` | its docs as a `Book`: what it was read from (`folder`, `summary` or `plan`), a summary's title, and its items, each a `chapter` with its title, doc, node, served `page`, mdbook number and own items, a `part` or a `separator`; or 404 if the plan isn't listed |
| `PUT …/plans/{plan}/book` `PlanDocs` | `DocsNamed`: 200 if it reads those docs now, 422 if they aren't there or would add a problem, or 404 if the plan isn't listed |
| `GET …/plans/{plan}/pages` | its own pages: a `PageListing` |
```

```diff
 /// A plan's current revision, as a reader got it
+#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
-#[derive(Debug, Clone, PartialEq)]
 pub struct Listing {
     /// The revision that was current
     pub revision: u64,
```

## t159@418343e (M, M)

- section: `docs/src/internals/api.md#the-json-api`
- item: `crates/reef-api/src/node.rs::Rewrite` (enum)
- commit: `418343e` Serve the service as a JSON API on axum
- moved by body, from `central/reef-service/src/store.rs::Rewrite`

```markdown
| `POST …/plans/{plan}/nodes` `Puts` | `Checked`: 200, 409 if stale, 422 if it would add a problem |
| `GET …/plans/{plan}/nodes/{id}` | the `StoredNode` |
| `POST …/plans/{plan}/move` `MoveNodes` | `Moved`: 200 if they moved to the plan named, everything of theirs with them, 404 if one isn't in the plan, 409 if the other plan has its id or a loop holds it, 422 if either plan would gain a problem |
| `GET …/plans/{plan}/nodes/{id}/history?older=&limit=` | a `HistoryPage` of the node's `Logged` edits, newest first, a node removed included |
| `PUT …/plans/{plan}/revision` `PlanWrite` | `Rewrite`: 200, or 422 if it would add a problem |
| `GET …/plans/{plan}/payload` | the viewer's `Payload` |
| `GET …/plans/{plan}/check` | its problems, as check prints them |
| `GET …/plans/{plan}/docs/{*path}` | a doc as its HTML page (`docs/design.html` for `docs/design.md`), the plan's page or the repo's file, or 404 |
| `GET …/plans/{plan}/book` | its docs as a `Book`: what it was read from (`folder`, `summary` or `plan`), a summary's title, and its items, each a `chapter` with its title, doc, node, served `page`, mdbook number and own items, a `part` or a `separator`; or 404 if the plan isn't listed |
| `PUT …/plans/{plan}/book` `PlanDocs` | `DocsNamed`: 200 if it reads those docs now, 422 if they aren't there or would add a problem, or 404 if the plan isn't listed |
| `GET …/plans/{plan}/pages` | its own pages: a `PageListing` |
| `POST …/plans/{plan}/pages` `PageEdit` | `PageEdited`: 200, 409 if stale, 422 if it would add a problem; a `fork` of a project's page, or a `flag` to promote one of the plan's, too (C174) |
| `GET …/plans/{plan}/pages/{*path}` | the `StoredPage`, or 404 |
| `GET …/plans/{plan}/page-history/{*path}?older=&limit=` | a `HistoryPage` of the page's `Logged` edits, newest first |
| `GET …/plans/{plan}/notes` | the notes it reads: a `NoteListing` of each `StoredNote` by name, its own, its project's and the caller's own, the nearest of each name, each with its `scope` (C167, C168) |
| `POST …/plans/{plan}/notes` `NoteEdit` | `NoteEdited`: 200, 409 if stale, 422 if it would add a problem, 400 for a name that isn't kebab-case; a `fork` of a project's note too, stale if the project's moved on from the version it names (C174) |
```

```diff
 /// What came of a checked whole-plan write
+#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
+#[serde(rename_all = "kebab-case")]
-#[derive(Debug, Clone, PartialEq, Eq)]
 pub enum Rewrite {
     /// The plan was written as a new revision, made current
     Applied(Rewritten),
```

## t26@458f710 (M, M)

- section: `design/architecture.md#a-model-any-source-can-feed`
- item: `crates/reef-render/src/paths.rs` (file)
- commit: `458f710` Move rendering and doc resolution into reef-render
- moved by rename, from `crates/mdbook-reef/src/paths.rs::`

```markdown
## A model any source can feed

`Graph::build(Vec<Node>)` in `reef-model` is already independent of where nodes come from, and
`Payload { nodes }` is what the viewer reads. What sits above it is not:

- `Plan::load` in `crates/mdbook-reef/src/plan.rs` walks files with `std::fs`;
- the why, the what and the design choices are taken from linked docs read off disk;
- links follow mdbook's path conventions (`paths.rs`), and every node's provenance is a file and
  line.

```

```diff
     /// Left as written: a URL, a mail link, an absolute path.
     External(String),
     /// A file in the book, relative to `src` with `/` separators, and the anchor after it.
+    Internal {
+        /// The file, relative to `src`
+        path: String,
+        /// The heading id after the `#`, if any
+        anchor: Option<String>,
+    },
-    Internal { path: String, anchor: Option<String> },
 }
 
 /// Resolve `link`, as written in `from` (relative to `src`).
+///
+/// # Arguments
+///
+/// * `from` - The path the link is written in
+/// * `link` - The link as written
 pub fn resolve(from: &str, link: &str) -> Target {
     let link = link.trim();
     if link.contains("://") || link.starts_with("mailto:") || link.starts_with('/') || link.starts_with("data:") {
…
 }
 
 /// The directory part of a `src`-relative path.
+///
+/// # Arguments
+///
+/// * `path` - The path to take the directory of
 pub fn parent(path: &str) -> &str {
     path.rfind('/').map_or("", |i| &path[..i])
 }
 
 /// Join and normalise `.` and `..` in `/`-separated paths. A `..` past the root stays.
+///
+/// # Arguments
+///
+/// * `base` - The directory to start from
+/// * `rel` - The path to join onto it
 pub fn join(base: &str, rel: &str) -> String {
     let mut parts: Vec<&str> = base.split('/').filter(|s| !s.is_empty()).collect();
     for seg in rel.split('/') {
…
 }
 
 /// The page mdbook writes for a markdown file.
+///
+/// # Arguments
+///
+/// * `path` - The markdown file's path
 pub fn html_of(path: &str) -> String {
     let (dir, file) = match path.rfind('/') {
         Some(i) => (&path[..=i], &path[i + 1..]),
…
 }
 
 /// `../` once for each directory a page is nested in.
+///
+/// # Arguments
+///
+/// * `page` - The page's path from the book's root
 pub fn prefix_for(page: &str) -> String {
     "../".repeat(page.matches('/').count())
 }
 
 /// A relative path from directory `from_dir` to `to`, both relative to the same root.
+///
+/// # Arguments
+///
+/// * `from_dir` - The directory the path starts from
+/// * `to` - The path it leads to
 pub fn relative(from_dir: &str, to: &str) -> String {
     let a: Vec<&str> = from_dir.split('/').filter(|s| !s.is_empty()).collect();
     let b: Vec<&str> = to.split('/').filter(|s| !s.is_empty()).collect();
…
 
 /// The id mdbook gives a heading (`id_from_content` in mdbook-html): lowercase, alphanumerics,
 /// `_` and `-` kept, each whitespace character a `-`, everything else dropped.
+///
+/// # Arguments
+///
+/// * `text` - The heading's text
 pub fn heading_id(text: &str) -> String {
     text.trim()
… (cut)
```

## t330@458f710 (M, M)

- section: `docs/src/internals/knowledge.md#the-knowledge-index`
- item: `crates/reef-render/src/markdown.rs::heading_spans` (fn)
- commit: `458f710` Move rendering and doc resolution into reef-render
- moved by body, from `crates/mdbook-reef/src/plan.rs::heading_spans`

```markdown
  | A *Design choices* bullet | `design/knowledge.md#design-choices-5:2` | its bold lead | the headings above its section | the bullet |
  | A session decision | `node:C70#decision-1` | a plan's first heading, or its questions | what came of it | the plan, or the questions and their choices |
  | A note | `note:schema-pins` | its name | its description | its body |

  Anchors are mdbook's, from `reef_render::markdown::heading_spans`, which `reef check`
  resolves links by. A *Design choices* section is a document only of its text outside its
  bullets, such as choices written as prose. A book's `SUMMARY.md` is left out.
- **Each kept under its scope,** `Scope::Plan`, `Scope::Project` or `Scope::User`, since a
  link is unique only within one: two plans may each have a `node:C12`, and a plan's page or
  note may hide its project's. Each also names its source, the node, page, node's decisions or
  note it was made from, so a page read again replaces every section of it at once. A node
  carries its kind and status, and a note its type, for search's filters.
- **Every user's own notes are in every project's index,** since they follow their user into
  every project. `Service::search` leaves out every user's notes but its asker's.
- **One analyzer** (`index::analyze`): split on every character that isn't alphanumeric,
  lowercased, and stemmed by English Snowball (`frostem`), so "decisions" finds "decision".
```

```diff
 /// Each heading, with the id mdbook gives it and its byte range.
+///
+/// # Arguments
+///
+/// * `md` - The markdown to find headings in
 pub fn heading_spans(md: &str) -> Vec<HeadingSpan> {
     let mut out = Vec::new();
     let mut used: HashSet<String> = HashSet::new();
```

## t21@458f710 (M, M)

- section: `design/app.md#what-x6-found`
- item: `crates/reef-render/src/markdown.rs::ROOT` (const)
- commit: `458f710` Move rendering and doc resolution into reef-render
- moved by body, from `crates/mdbook-reef/src/plan.rs::ROOT`

```markdown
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
```

```diff
(the item's text is the same on both sides)
```

## t11@e355e3e (M, M)

- section: `design/app.md#design-choices-20`
- item: `crates/reef-draw/src/markup.rs::sizes` (fn, watches the body)
- commit: `e355e3e` Draw both viewers from reef-draw, apart from reef-view's DOM
- moved by rename, from `crates/reef-view/src/markup.rs::sizes`

```markdown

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
```

```diff
(the item's text is the same on both sides)
```

## t404@18c4814 (M, M)

- section: `docs/src/internals/shoal.md#reaching-shoal`
- item: `central/reef-service/src/service.rs::Service::shared` (fn, watches the body)
- commit: `18c4814` Refuse a write that adds a problem to its plan
- moved by name, from `central/reef-service/src/store.rs::Store::shared`

```markdown
clones = "/home/me/.local/share/reef/clones"   # remote projects' clones; default $XDG_DATA_HOME/reef/clones
fetch_every = "5m"            # how often every remote project is fetched, in s, m or h; "0s" never
hosts = ["github.com"]        # the hosts a remote may be cloned from; default any
```

Only one process can open a data directory. `Service::shared` opens the process's service once,
however often it is asked, since `dioxus::serve` reruns its setup after every hot-patch. Stopping an
in-process pool cleanly takes up to 3 s.

An external node is `reef-shoal`, over a shoal config of its own (`reef-shoal/shoal.example.yml`).
Its data paths must be absolute, and never on tmpfs.

`Conf::load` refuses a `[shoal]` key it can't use as written: an address with no port, a user
without a password file or the other way round, a user, a password file, an authority or a server
name with no address to connect to, and a server name with no authority.

```

```diff
+    /// Gets the process's service, opening it on first use
-    /// Gets the process's store, opening it on first use
     ///
+    /// Every later caller gets the service the first opened, whatever config it passes.
-    /// Every later caller gets the store the first opened, whatever config it passes.
     ///
     /// # Arguments
     ///
     /// * `conf` - reef's config, used only by the first call
+    #[instrument(name = "Service::shared", skip_all, err(Debug))]
+    pub async fn shared(conf: &Conf) -> anyhow::Result<&'static Service> {
-    #[instrument(name = "Store::shared", skip_all, err(Debug))]
-    pub async fn shared(conf: &Conf) -> anyhow::Result<&'static Store> {
         // open it once, and hand every later caller the same one
+        SHARED.get_or_try_init(|| Service::open(conf)).await
-        SHARED.get_or_try_init(|| Store::open(conf)).await
     }
```

## t397@418343e (M, M)

- section: `docs/src/internals/service.md#the-service`
- item: `crates/reef-api/src/node.rs::Checked` (enum)
- commit: `418343e` Serve the service as a JSON API on axum
- moved by body, from `central/reef-service/src/store.rs::Checked`

```markdown
`mdbook-reef check`'s rules.

- **A write is refused if it adds a problem.** The plan is built as it stands and as the write
  would leave it, and a problem found after that wasn't found before comes back as
  `Checked::Refused`, with check's own message. A stored node's problems sit at its name
  (``reef/central/C11: needs `X`, which is not a node``), so a fix gets through on a plan that
  already has other problems.
- **Puts come in batches** (`Service::put`), each put naming the version its writer read. A
  group with no members yet is work that says neither why nor what, and a member alone names a
  group that isn't a node, so a group goes in with its members. A stale put refuses the whole
  batch as `Checked::Stale` before it is checked. A batch is written in place, not atomically:
  a write refused partway, which only another process could cause, is an error naming what was
  written.
- **A whole plan is checked too** (`Service::write_plan`). An import into an empty plan is
  refused if it has any problem, before a revision is reserved.
- **Docs come from the plan's pages, over the project's working tree.** A stored node's links
```

```diff
 /// What came of a checked batch of puts
+#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
+#[serde(rename_all = "kebab-case")]
-#[derive(Debug, Clone, PartialEq, Eq)]
 pub enum Checked {
     /// Every put was written
     Applied {
```

## t185@418343e (M, M)

- section: `docs/src/internals/api.md#the-json-api`
- item: `crates/reef-api/src/project.rs::Project` (struct)
- commit: `418343e` Serve the service as a JSON API on axum
- moved by body, from `central/reef-service/src/store.rs::Project`

```markdown
`reef-api` type; `reef_api::paths` has every path, and builders that percent-encode ids.

| Route | Answer |
|---|---|
| `GET /api/v1/projects` | every `Project`, each with its `registered`: when, and by whom, where its history says |
| `POST /api/v1/projects` `NewProject` | `AddedProject`: 201, 409 if the name or repo is taken, or 502 if its `remote` can't be fetched |
| `DELETE /api/v1/projects/{project}` | `ProjectRemoved`: 200 with its plans, how many nodes they had, its URL and the clone deleted, 404 if no project has the name, 401 or 403 unless an admin asks (C79) |
| `GET /api/v1/find-project?dir=&remote=` | the `Project` a directory belongs to, or one of its checkout's remotes was registered by, or 404 |
| `POST /api/v1/projects/{project}/fetch` | `Fetched`: 200 whether its branches moved or not, each other branch a plan follows saying what came of its own fetch, 422 for a local project, or 502 if its registered branch can't be fetched |
| `GET /api/v1/projects/{project}/branches` | the branches its repo has: a remote's as `git ls-remote --heads` lists them now, a local repo's as it keeps them |
| `GET /api/v1/projects/{project}/plans` | every `PlanInfo`, each with its `registered`, as a project |
| `POST /api/v1/projects/{project}/plans` `NewPlan` | `AddedPlan`: 201, or 200 if it was listed |
| `GET /api/v1/projects/{project}/plan-summaries` | every `PlanSummary`, in its listing's order: the plan's `PlanInfo`, the commit its docs are read at, its nodes by status with its groups left out, its last update, its nodes done in the last 24 hours, each node in progress with who started its work, its live sessions and runs, its state (`testing`, `sessions` or `no-sessions`) and whether it is `active` |
| `GET …/plans/{plan}` | its `PlanInfo`, naming the revision readers load and the branch it follows |
| `DELETE …/plans/{plan}` | `PlanRemoved`: 200 with how many nodes it had, 404 if its project lists no plan of the name, 409 if a loop over every plan of the project holds one of its nodes, naming its pane and the node, 401 or 403 unless an admin asks (C164) |
| `PUT …/plans/{plan}/branch` `PlanBranch` | `Branched`: 200 if it follows the branch now, its `promotion` saying what a change onto the project's own branch promoted and listed (C174), or 422 if the repo has no such branch or the plan's links would break there |
```

```diff
 /// A project: a name, and the repo its plans describe
+#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
-#[derive(Debug, Clone, PartialEq, Eq)]
 pub struct Project {
     /// The project's name
     pub name: String,
```

## t174@418343e (M, M)

- section: `docs/src/internals/api.md#the-json-api`
- item: `crates/reef-api/src/project.rs::AddedProject` (enum)
- commit: `418343e` Serve the service as a JSON API on axum
- moved by body, from `central/reef-service/src/store.rs::AddedProject`

```markdown

| Route | Answer |
|---|---|
| `GET /api/v1/projects` | every `Project`, each with its `registered`: when, and by whom, where its history says |
| `POST /api/v1/projects` `NewProject` | `AddedProject`: 201, 409 if the name or repo is taken, or 502 if its `remote` can't be fetched |
| `DELETE /api/v1/projects/{project}` | `ProjectRemoved`: 200 with its plans, how many nodes they had, its URL and the clone deleted, 404 if no project has the name, 401 or 403 unless an admin asks (C79) |
| `GET /api/v1/find-project?dir=&remote=` | the `Project` a directory belongs to, or one of its checkout's remotes was registered by, or 404 |
| `POST /api/v1/projects/{project}/fetch` | `Fetched`: 200 whether its branches moved or not, each other branch a plan follows saying what came of its own fetch, 422 for a local project, or 502 if its registered branch can't be fetched |
| `GET /api/v1/projects/{project}/branches` | the branches its repo has: a remote's as `git ls-remote --heads` lists them now, a local repo's as it keeps them |
| `GET /api/v1/projects/{project}/plans` | every `PlanInfo`, each with its `registered`, as a project |
| `POST /api/v1/projects/{project}/plans` `NewPlan` | `AddedPlan`: 201, or 200 if it was listed |
| `GET /api/v1/projects/{project}/plan-summaries` | every `PlanSummary`, in its listing's order: the plan's `PlanInfo`, the commit its docs are read at, its nodes by status with its groups left out, its last update, its nodes done in the last 24 hours, each node in progress with who started its work, its live sessions and runs, its state (`testing`, `sessions` or `no-sessions`) and whether it is `active` |
| `GET …/plans/{plan}` | its `PlanInfo`, naming the revision readers load and the branch it follows |
| `DELETE …/plans/{plan}` | `PlanRemoved`: 200 with how many nodes it had, 404 if its project lists no plan of the name, 409 if a loop over every plan of the project holds one of its nodes, naming its pane and the node, 401 or 403 unless an admin asks (C164) |
| `PUT …/plans/{plan}/branch` `PlanBranch` | `Branched`: 200 if it follows the branch now, its `promotion` saying what a change onto the project's own branch promoted and listed (C174), or 422 if the repo has no such branch or the plan's links would break there |
| `GET …/plans/{plan}/nodes` | its `Listing` |
```

```diff
 /// What came of registering a project
+#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
+#[serde(rename_all = "kebab-case")]
-#[derive(Debug, Clone, PartialEq, Eq)]
 pub enum AddedProject {
     /// It was registered, its repo located
     Added(Project),
```

## t119@18c4814 (M, M)

- section: `docs/src/internals/api.md#the-json-api`
- item: `central/reef-service/src/service.rs::Service::shared` (fn)
- commit: `18c4814` Refuse a write that adds a problem to its plan
- moved by name, from `central/reef-service/src/store.rs::Store::shared`

```markdown
# The JSON API

`api::router(service)` is a plain axum 0.8 router, the version Dioxus 0.7.10 resolves, so reef-app
can mount it beside its server functions. It takes an `Arc<Service<B>>`, or the `&'static Service`
that `Service::shared` opens. Every route is one service call, and every body and answer is a
`reef-api` type; `reef_api::paths` has every path, and builders that percent-encode ids.

| Route | Answer |
|---|---|
| `GET /api/v1/projects` | every `Project`, each with its `registered`: when, and by whom, where its history says |
| `POST /api/v1/projects` `NewProject` | `AddedProject`: 201, 409 if the name or repo is taken, or 502 if its `remote` can't be fetched |
| `DELETE /api/v1/projects/{project}` | `ProjectRemoved`: 200 with its plans, how many nodes they had, its URL and the clone deleted, 404 if no project has the name, 401 or 403 unless an admin asks (C79) |
| `GET /api/v1/find-project?dir=&remote=` | the `Project` a directory belongs to, or one of its checkout's remotes was registered by, or 404 |
| `POST /api/v1/projects/{project}/fetch` | `Fetched`: 200 whether its branches moved or not, each other branch a plan follows saying what came of its own fetch, 422 for a local project, or 502 if its registered branch can't be fetched |
| `GET /api/v1/projects/{project}/branches` | the branches its repo has: a remote's as `git ls-remote --heads` lists them now, a local repo's as it keeps them |
| `GET /api/v1/projects/{project}/plans` | every `PlanInfo`, each with its `registered`, as a project |
```

```diff
+    /// Gets the process's service, opening it on first use
-    /// Gets the process's store, opening it on first use
     ///
+    /// Every later caller gets the service the first opened, whatever config it passes.
-    /// Every later caller gets the store the first opened, whatever config it passes.
     ///
     /// # Arguments
     ///
     /// * `conf` - reef's config, used only by the first call
+    #[instrument(name = "Service::shared", skip_all, err(Debug))]
+    pub async fn shared(conf: &Conf) -> anyhow::Result<&'static Service> {
-    #[instrument(name = "Store::shared", skip_all, err(Debug))]
-    pub async fn shared(conf: &Conf) -> anyhow::Result<&'static Store> {
         // open it once, and hand every later caller the same one
+        SHARED.get_or_try_init(|| Service::open(conf)).await
-        SHARED.get_or_try_init(|| Store::open(conf)).await
     }
```

## t160@418343e (M, M)

- section: `docs/src/internals/api.md#the-json-api`
- item: `crates/reef-api/src/node.rs::StoredNode` (struct)
- commit: `418343e` Serve the service as a JSON API on axum
- moved by body, from `central/reef-service/src/store.rs::StoredNode`

```markdown
| `DELETE …/plans/{plan}` | `PlanRemoved`: 200 with how many nodes it had, 404 if its project lists no plan of the name, 409 if a loop over every plan of the project holds one of its nodes, naming its pane and the node, 401 or 403 unless an admin asks (C164) |
| `PUT …/plans/{plan}/branch` `PlanBranch` | `Branched`: 200 if it follows the branch now, its `promotion` saying what a change onto the project's own branch promoted and listed (C174), or 422 if the repo has no such branch or the plan's links would break there |
| `GET …/plans/{plan}/nodes` | its `Listing` |
| `POST …/plans/{plan}/nodes` `Puts` | `Checked`: 200, 409 if stale, 422 if it would add a problem |
| `GET …/plans/{plan}/nodes/{id}` | the `StoredNode` |
| `POST …/plans/{plan}/move` `MoveNodes` | `Moved`: 200 if they moved to the plan named, everything of theirs with them, 404 if one isn't in the plan, 409 if the other plan has its id or a loop holds it, 422 if either plan would gain a problem |
| `GET …/plans/{plan}/nodes/{id}/history?older=&limit=` | a `HistoryPage` of the node's `Logged` edits, newest first, a node removed included |
| `PUT …/plans/{plan}/revision` `PlanWrite` | `Rewrite`: 200, or 422 if it would add a problem |
| `GET …/plans/{plan}/payload` | the viewer's `Payload` |
| `GET …/plans/{plan}/check` | its problems, as check prints them |
| `GET …/plans/{plan}/docs/{*path}` | a doc as its HTML page (`docs/design.html` for `docs/design.md`), the plan's page or the repo's file, or 404 |
| `GET …/plans/{plan}/book` | its docs as a `Book`: what it was read from (`folder`, `summary` or `plan`), a summary's title, and its items, each a `chapter` with its title, doc, node, served `page`, mdbook number and own items, a `part` or a `separator`; or 404 if the plan isn't listed |
| `PUT …/plans/{plan}/book` `PlanDocs` | `DocsNamed`: 200 if it reads those docs now, 422 if they aren't there or would add a problem, or 404 if the plan isn't listed |
| `GET …/plans/{plan}/pages` | its own pages: a `PageListing` |
| `POST …/plans/{plan}/pages` `PageEdit` | `PageEdited`: 200, 409 if stale, 422 if it would add a problem; a `fork` of a project's page, or a `flag` to promote one of the plan's, too (C174) |
| `GET …/plans/{plan}/pages/{*path}` | the `StoredPage`, or 404 |
```

```diff
 /// A node as a reader got it from the store
+#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
-#[derive(Debug, Clone, PartialEq)]
 pub struct StoredNode {
     /// Its spec, with no inline members
     pub spec: NodeSpec,
```

## t10@e355e3e (M, M)

- section: `design/app.md#design-choices-20`
- item: `crates/reef-draw/src/markup.rs::sidebar` (fn, watches the body)
- commit: `e355e3e` Draw both viewers from reef-draw, apart from reef-view's DOM
- moved by rename, from `crates/reef-view/src/markup.rs::sidebar`

```markdown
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
```

```diff
(the item's text is the same on both sides)
```

## t174@ac3f290 (attrs, F)

- section: `docs/src/internals/api.md#the-json-api`
- item: `crates/reef-api/src/project.rs::AddedProject` (enum)
- commit: `ac3f290` Private repos reached by a personal access token (C159)

```markdown

| Route | Answer |
|---|---|
| `GET /api/v1/projects` | every `Project`, each with its `registered`: when, and by whom, where its history says |
| `POST /api/v1/projects` `NewProject` | `AddedProject`: 201, 409 if the name or repo is taken, or 502 if its `remote` can't be fetched |
| `DELETE /api/v1/projects/{project}` | `ProjectRemoved`: 200 with its plans, how many nodes they had, its URL and the clone deleted, 404 if no project has the name, 401 or 403 unless an admin asks (C79) |
| `GET /api/v1/find-project?dir=&remote=` | the `Project` a directory belongs to, or one of its checkout's remotes was registered by, or 404 |
| `POST /api/v1/projects/{project}/fetch` | `Fetched`: 200 whether its branches moved or not, each other branch a plan follows saying what came of its own fetch, 422 for a local project, or 502 if its registered branch can't be fetched |
| `GET /api/v1/projects/{project}/branches` | the branches its repo has: a remote's as `git ls-remote --heads` lists them now, a local repo's as it keeps them |
| `GET /api/v1/projects/{project}/plans` | every `PlanInfo`, each with its `registered`, as a project |
| `POST /api/v1/projects/{project}/plans` `NewPlan` | `AddedPlan`: 201, or 200 if it was listed |
| `GET /api/v1/projects/{project}/plan-summaries` | every `PlanSummary`, in its listing's order: the plan's `PlanInfo`, the commit its docs are read at, its nodes by status with its groups left out, its last update, its nodes done in the last 24 hours, each node in progress with who started its work, its live sessions and runs, its state (`testing`, `sessions` or `no-sessions`) and whether it is `active` |
| `GET …/plans/{plan}` | its `PlanInfo`, naming the revision readers load and the branch it follows |
| `DELETE …/plans/{plan}` | `PlanRemoved`: 200 with how many nodes it had, 404 if its project lists no plan of the name, 409 if a loop over every plan of the project holds one of its nodes, naming its pane and the node, 401 or 403 unless an admin asks (C164) |
| `PUT …/plans/{plan}/branch` `PlanBranch` | `Branched`: 200 if it follows the branch now, its `promotion` saying what a change onto the project's own branch promoted and listed (C174), or 422 if the repo has no such branch or the plan's links would break there |
| `GET …/plans/{plan}/nodes` | its `Listing` |
```

```diff
 /// What came of registering a project
 #[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
 #[serde(rename_all = "kebab-case")]
+// one answer to one registration, never held in bulk, so boxing its project buys nothing
+#[allow(clippy::large_enum_variant)]
 pub enum AddedProject {
     /// It was registered, its repo located
     Added(Project),
```

Other items changed in the file: ["+<NewToken as std::fmt::Debug>::fmt", "~NewProject::remote", "+NewProject::token", "~NewRemote", "+NewToken", "+NewToken::new", "~Remote", "+TokenSet", "+TokenShown", "~impl NewProject", "+impl NewToken", "+impl std::fmt::Debug for NewToken"] and 3 more

## t473@e2e7030 (S-type, S)

- section: `docs/src/internals/store.md#the-store`
- item: `crates/reef-api/src/history.rs::Edited` (enum)
- commit: `e2e7030` Name a plan's docs, and answer them as a book of chapters (C122)

```markdown
  starts, then follows its remotes.
- **The docs each plan names are a row each** (C122, `PlanDocsRow`), in its project's
  partition, as its branch is: a plan with no row names none. `Store::set_plan_docs` judges a
  change under the plan's write lock and writes it `if_absent` or over the version read, keeping
  an `Edited::DocsNamed` under `plan/<plan>` and no activity entry. Every checked write's
  `Proposal`, and a branch change's, reads the docs under the same lock, so a write is judged
  against the book the plan reads as it lands. The table joined the schema last, so no data
  directory was replaced.
- **A node's attachments are a row each, their bytes an object each** (C133,
  `store/attachment.rs`). The rows sit in the node's partition, sorted by name, since shoal's
  buckets list no prefix. A put writes its bytes at a fresh object path, then its row, `if_absent`
  or over the version read, then deletes the object the row named before, so a put cut off
  between them leaves an object nothing names and the attachment as it was. Puts and removals take
  the plan's write lock, since a removal is refused while the node's text or evidence names it.
  Each is kept in the node's history with no version. A move copies the rows alone, and a batch's
  `Proposal` carries the attachments of each node it puts that names any, so the check judges
```

```diff
         #[serde(default, skip_serializing_if = "Option::is_none")]
         to: Option<String>,
     },
+    /// The docs the plan names were set, changed or cleared, each side `None` for none (C122)
+    DocsNamed {
+        /// The docs it named
+        #[serde(default, skip_serializing_if = "Option::is_none")]
+        from: Option<String>,
+        /// The docs it names now
+        #[serde(default, skip_serializing_if = "Option::is_none")]
+        to: Option<String>,
+    },
     /// The node moved from one plan of its project to another, its work and comments with it
     Relisted {
         /// The plan it left
```

## t102@40f5aff (S-type, S)

- section: `design/store.md#design-choices-14`
- item: `crates/reef-api/src/history.rs::Edited` (enum)
- commit: `40f5aff` An admin removes a plan (C164)

```markdown
- **Writes take the plan's write lock.** A removal is refused while the node's text or evidence
  names the attachment, which a put of the node changes under the same lock. A put needs the
  node in the plan's current revision. A removed node keeps its attachments, as it keeps its
  work record.
- **Kept in the node's history,** as `Edited::Attached` and `Edited::Detached`, with no version,
  since an attachment leaves the node's spec as it was. Each is a change,
  `attachments-changed`, to the node's plan.
- **A move copies the rows alone.** The objects are named by the rows, so the rows move to the
  other plan's keys and the bytes stay where they are.
- **An inline pool.** The in-process pool binds the bucket to a pool of one copy and no devices,
  `inline: 8MiB`, so each object is a row of the bucket's own tables, logged and archived with
  the rest. An external node binds it in its `shoal.yml`, without which shoal won't start;
  `reef-shoal` checks for it first.
- **Joined the schema last.** The table and the bucket were appended after every other field, so
  no table's fingerprint moved and an existing data directory opens: C133's binary read back a
  copy of one the release before it wrote, and attached a cast there.
```

```diff
         #[serde(default, skip_serializing_if = "Option::is_none")]
         remote: Option<String>,
     },
+    /// A plan was removed from its project, with everything it kept, which the admins' log
+    /// keeps, since the plan's own history went with it (C164)
+    PlanRemoved {
+        /// The project it was a plan of
+        project: String,
+        /// The plan's name within it
+        plan: String,
+        /// How many nodes went with it
+        #[serde(default)]
+        nodes: usize,
+    },
     /// A kind of edit a newer reef kept, which this one can't read
     #[serde(other)]
     Other,
```

## t64@cb92ce6 (S-type, S)

- section: `design/architecture.md#what-c151-found`
- item: `central/reef-service/src/schema.rs::tests::SCHEMA_ID` (const)
- commit: `cb92ce6` A plan's notes (C167)

```markdown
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

```

```diff
     /// The schema's structural id, which moves with any change to a row, a table or a projection
+    const SCHEMA_ID: u64 = 3669851495795976637;
-    const SCHEMA_ID: u64 = 10812648101066159485;
```

## t473@2b056b1 (S-type, S)

- section: `docs/src/internals/store.md#the-store`
- item: `crates/reef-api/src/history.rs::Edited` (enum)
- commit: `2b056b1` Promoted on merge (C174)

```markdown
  starts, then follows its remotes.
- **The docs each plan names are a row each** (C122, `PlanDocsRow`), in its project's
  partition, as its branch is: a plan with no row names none. `Store::set_plan_docs` judges a
  change under the plan's write lock and writes it `if_absent` or over the version read, keeping
  an `Edited::DocsNamed` under `plan/<plan>` and no activity entry. Every checked write's
  `Proposal`, and a branch change's, reads the docs under the same lock, so a write is judged
  against the book the plan reads as it lands. The table joined the schema last, so no data
  directory was replaced.
- **A node's attachments are a row each, their bytes an object each** (C133,
  `store/attachment.rs`). The rows sit in the node's partition, sorted by name, since shoal's
  buckets list no prefix. A put writes its bytes at a fresh object path, then its row, `if_absent`
  or over the version read, then deletes the object the row named before, so a put cut off
  between them leaves an object nothing names and the attachment as it was. Puts and removals take
  the plan's write lock, since a removal is refused while the node's text or evidence names it.
  Each is kept in the node's history with no version. A move copies the rows alone, and a batch's
  `Proposal` carries the attachments of each node it puts that names any, so the check judges
```

```diff
         /// The project or plan it was set for
         scope: Scope,
     },
+    /// The note, page or node was promoted to its project from a plan, kept in the project's
+    /// copy's history, or in the node's own for a feature or an issue kept as a register entry
+    /// (C174)
+    Promoted {
+        /// The plan it came from, by its name within the project
+        plan: String,
+        /// The node it came from: the node itself, a note's first `node:` link, or the first
+        /// node whose docs name a page, or `None` for none
+        #[serde(default, skip_serializing_if = "Option::is_none")]
+        node: Option<String>,
+        /// The commit the plan's docs were read at, if it knew one
+        #[serde(default, skip_serializing_if = "Option::is_none")]
+        commit: Option<String>,
+    },
+    /// An item of a plan was listed for review on its merge, held, promoted or left, kept in the
+    /// plan's own history (C174)
+    Review {
+        /// The item, as its link names it: `note:<name>`, `node:<ID>` or a page's path
+        item: String,
+        /// What was done
+        act: ReviewAct,
+    },
     /// A kind of edit a newer reef kept, which this one can't read
     #[serde(other)]
     Other,
```

## t274@fd88cbd (S-type, S)

- section: `docs/src/internals/knowledge.md#notes-that-may-be-stale`
- item: `central/reef-service/src/tree.rs::Docs` (enum)
- commit: `fd88cbd` Read each plan's docs at the branch it follows (C92)

```markdown
- **A repo path** is a `NoteLink::Path` as `reef_model::repo_path` reads it: less a leading
  `./`, a trailing `/` and a `#` heading or line. One from the root, a home or with `..` is
  none.
- **Judged in `reef_service::written`,** off the async threads, at the commit the plan's
  `Docs` name: the clone's fetched commit, a local branch's tip, or a working tree's HEAD.
  - The commits the notes were written at are found by one `rev_walk` back from that commit,
    stopping once each is found, or after 200,000 commits.
  - A path whose object is the one the writer read is fresh, reached or not.
  - A note whose commit isn't reached is not judged: its writer's work isn't fetched yet.
  - A path whose object is what that commit held is fresh too: the writer's own uncommitted
    edits haven't landed.
  - Anything else is `LinkChange::Changed`, or `Gone` with nothing at the path.
- **Where it shows:** `StoredNote.stale` and `SearchHit.stale`, filled by `Service::notes`,
  `note`, `wide_notes`, `wide_note` and `search` through `Service::judge_notes`, and
  `BookNote.stale` for the note's page. A project's notes read alone are judged at its own
  branch, and a user's own read alone at none. `Service::check` adds a problem for each stale
```

```diff
+/// Where a plan's docs are read from, which a blocking read opens
+#[derive(Debug, Clone, PartialEq, Eq, Hash)]
-/// Where a project's docs are read from, which a blocking read opens
-#[derive(Debug, Clone, PartialEq, Eq)]
 pub enum Docs {
     /// A local project's working tree, as it stands
     WorkingTree(PathBuf),
+    /// A remote project's clone, at the commit last fetched of its plan's branch
-    /// A remote project's clone, at the commit last fetched
     Commit {
         /// The bare clone
         clone: PathBuf,
         /// The commit to read at
         commit: String,
+    },
+    /// A local project's plan that follows a branch: a worktree with it checked out, else its tip
+    LocalBranch {
+        /// The root of the repo's main worktree
+        repo: PathBuf,
+        /// The branch, without `refs/heads/`
+        branch: String,
     },
 }
```

## t102@909c76a (S-type, S)

- section: `design/store.md#design-choices-14`
- item: `crates/reef-api/src/history.rs::Edited` (enum)
- commit: `909c76a` Preferences set for everyone working a project (C151)

```markdown
- **Writes take the plan's write lock.** A removal is refused while the node's text or evidence
  names the attachment, which a put of the node changes under the same lock. A put needs the
  node in the plan's current revision. A removed node keeps its attachments, as it keeps its
  work record.
- **Kept in the node's history,** as `Edited::Attached` and `Edited::Detached`, with no version,
  since an attachment leaves the node's spec as it was. Each is a change,
  `attachments-changed`, to the node's plan.
- **A move copies the rows alone.** The objects are named by the rows, so the rows move to the
  other plan's keys and the bytes stay where they are.
- **An inline pool.** The in-process pool binds the bucket to a pool of one copy and no devices,
  `inline: 8MiB`, so each object is a row of the bucket's own tables, logged and archived with
  the rest. An external node binds it in its `shoal.yml`, without which shoal won't start;
  `reef-shoal` checks for it first.
- **Joined the schema last.** The table and the bucket were appended after every other field, so
  no table's fingerprint moved and an existing data directory opens: C133's binary read back a
  copy of one the release before it wrote, and attached a cast there.
```

```diff
         #[serde(default)]
         nodes: usize,
     },
+    /// An admin set a preference for everyone working a project or a plan, or cleared one,
+    /// which the admins' log keeps (C151)
+    PreferredForEveryone {
+        /// The key
+        key: String,
+        /// The value it was set to, or `None` where it was cleared
+        #[serde(default, skip_serializing_if = "Option::is_none")]
+        value: Option<String>,
+        /// The project or plan it was set for
+        scope: Scope,
+    },
     /// A kind of edit a newer reef kept, which this one can't read
     #[serde(other)]
     Other,
```

## t499@fd88cbd (S-type, S)

- section: `note:schema-pins`
- item: `central/reef-service/src/schema.rs::tests::TABLES` (const)
- commit: `fd88cbd` Read each plan's docs at the branch it follows (C92)

```markdown
---
name: schema-pins
type: gotcha
description: reef's schema id is pinned in three tests, not one; a new table needs all three moved, and reef-service's test run stops at the first unless --no-fail-fast
links:
- note:central-tests-from-central
---
Adding a table to `central/reef-service/src/schema.rs` (C151, 2026-12-01, `EveryonePreferencesRow`) moves the schema's `SCHEMA_ID` and adds one `TABLES` fingerprint there (`schema::tests::fingerprint_is_pinned` prints both). The same id and table count are also pinned in:

- `central/reef-service/src/bin/reef-serve.rs::tests::version_prints_the_schema_and_each_table` (id, `tables.len()`, and the plain form's line count, one less)
- `crates/reefadm/src/schema.rs::tests::this_commits_pin_reads` (id, the last table's name, `tables.len()`)

A table added after every other leaves the other fingerprints as they were, which reefadm's upgrade reads as "added", so europa needs no fresh data directory.

**Why:** the reef-serve bin test failed first in `reef test -p reef-service -p reef-app`, and cargo stopped there, so no integration suite ran until a second, `--no-fail-fast`, run.
**How to apply:** grep the old id across the repo after re-pinning, and pass `--no-fail-fast` to multi-target `reef test` runs. Related: [central-tests-from-central](note:central-tests-from-central).
```

```diff
         ("TokenRow", 10275253647765591281),
         ("RemoteRow", 9724887961174009599),
         ("EditRow", 1157834751091248219),
+        ("PlanBranchRow", 17338340728770613526),
     ];
```

## t32@5cde8e3 (S-type, S)

- section: `design/architecture.md#design-choices-2`
- item: `central/reef-service/src/schema.rs::tests::SCHEMA_ID` (const)
- commit: `5cde8e3` Name who made each edit, comment and work record, and show it in the app (C50)

```markdown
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
```

```diff
     /// The schema's structural id, which moves with any change to a row, a table or a projection
+    const SCHEMA_ID: u64 = 12512966910162319123;
-    const SCHEMA_ID: u64 = 14793265169819812354;
```

## t59@909c76a (S-type, S)

- section: `design/architecture.md#design-choices-8`
- item: `crates/reef-api/src/preference.rs::Preferences` (struct)
- commit: `909c76a` Preferences set for everyone working a project (C151)

```markdown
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
```

```diff
+/// Every preference one user set, their own and each override, and those set for everyone
-/// Every preference one user set, their own and each override
 #[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
 pub struct Preferences {
     /// Each one set, the user's own first, then each project's and each plan's, by key
     #[serde(default)]
     pub set: Vec<Preference>,
+    /// Each one an admin set for everyone working a project or a plan (C151), each project's
+    /// before its plans', by key
+    #[serde(default, skip_serializing_if = "Vec::is_empty")]
+    pub everyone: Vec<Preference>,
 }
```

## t32@dea23f2 (S-type, S)

- section: `design/architecture.md#design-choices-2`
- item: `central/reef-service/src/schema.rs::tests::SCHEMA_ID` (const)
- commit: `dea23f2` Keep every session's plans and choices with their nodes, read from its transcript

```markdown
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
```

```diff
     /// The schema's structural id, which moves with any change to a row, a table or a projection
+    const SCHEMA_ID: u64 = 3071008669871081648;
-    const SCHEMA_ID: u64 = 8077356931606017743;
```

## t33@cddada1 (S-fn, S)

- section: `design/architecture.md#design-choices-2`
- item: `central/reef-service/src/store/history.rs` (file)
- commit: `cddada1` Give each plan a queue of its own (C94)

```markdown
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
```

```diff
     format!("page/{}/{path}", plan.plan)
 }
 
+/// The subject a plan's queue's edits are kept under, beside the project's queue's, which
+/// spans every plan
+///
+/// # Arguments
+///
+/// * `plan` - The plan's full name
+pub fn queue_subject(plan: &PlanName) -> String {
+    format!("{QUEUE_SUBJECT}/{}", plan.plan)
+}
+
 /// The subject a plan's listing is kept under
 ///
 /// # Arguments
…
         query: &HistoryQuery,
     ) -> anyhow::Result<HistoryPage> {
         self.history(&plan.project, &page_subject(plan, path), query)
+            .await
+    }
+
+    /// Reads a page of one plan's queue's history, newest first
+    ///
+    /// Edits kept before each plan had a queue of its own are in its project's queue's history
+    /// alone.
+    ///
+    /// # Arguments
+    ///
+    /// * `plan` - The plan's full name
+    /// * `query` - Which page to read
+    #[instrument(name = "Store::plan_queue_history", skip_all, err(Debug))]
+    pub async fn plan_queue_history(
+        &self,
+        plan: &PlanName,
+        query: &HistoryQuery,
+    ) -> anyhow::Result<HistoryPage> {
+        self.history(&plan.project, &queue_subject(plan), query)
             .await
     }
 
```

## t237@1e2a7d0 (S-fn, S)

- section: `docs/src/internals/central.md#the-central-workspace`
- item: `crates/reef/src/lib.rs` (file)
- commit: `1e2a7d0` Attach the Claude Code session the user is in, and show it in the app (C84)

```markdown
               pages
```

The service's data types, and the JSON API's requests, answers, routes and changes, are
`reef-api`'s, in reef's stable workspace (`crates/reef-api`), so the API's clients need neither
shoal nor this workspace. One is `reef` (`crates/reef`), the terminal's client: `reef project
add|fetch|ls|show`, `reef plan new|ls`, `reef node put|get|rm`, `reef page ls|get|put|rm`, `reef
status`, `reef accept`, `reef check`, `reef next`, `reef queue add|move|rm|ls`, `reef take --here`
and `reef work`, which record and show where a node's work happens, `reef node capture`, which keeps
a node's changes in its worktree as a revision and resolves the comments its commits'
`Reef-Resolves` trailers name, `reef comment ls|reply|resolve`, which list a plan's open threads,
reply in one and resolve one by hand, `reef start`, `reef stop` and `reef loop pause|ls`, which
keep the terminal loop of the pane a session runs in, `--width` setting how many nodes it works at
once, the start asking for its first node and attaching the session, `reef take`, which takes
that loop's next node and starts it, as the MCP tool next_task does, or the next group for a loop
wider than one, or a done node again for a round of its open comments, `reef take <node>`, which
```

```diff
 //!   idle and its input box empty.
 //! - **The runner** ([`run`]): `reef loop run` runs a loop's sessions headless here, a fresh one
 //!   a node, and relays each one's transcript and prompts through central reef to the app.
+//! - **The follower** ([`follow`]): `reef loop run` typed in a Claude Code session attaches that
+//!   session instead, and a follower in the background streams its on-disk transcript to the
+//!   app, until `reef loop detach` or the session's end.
 //! - **Decisions** ([`decisions`]): each plan a session asked approval for and its verdict, and
 //!   each question and the answer picked, read from its transcript, which Stop and SessionEnd
 //!   keep with the nodes they were made on.
…
 pub mod credentials;
 pub mod decisions;
 pub mod export;
+pub mod follow;
 pub mod git;
 pub mod hook;
 pub mod import;
```

## t236@048cb98 (S-fn, S)

- section: `docs/src/internals/central.md#the-central-workspace`
- item: `crates/reef-api/src/lib.rs` (file)
- commit: `048cb98` Keep comments on a node's work, threaded, a row each in its plan

```markdown
               pages
```

The service's data types, and the JSON API's requests, answers, routes and changes, are
`reef-api`'s, in reef's stable workspace (`crates/reef-api`), so the API's clients need neither
shoal nor this workspace. One is `reef` (`crates/reef`), the terminal's client: `reef project
add|fetch|ls|show`, `reef plan new|ls`, `reef node put|get|rm`, `reef page ls|get|put|rm`, `reef
status`, `reef accept`, `reef check`, `reef next`, `reef queue add|move|rm|ls`, `reef take --here`
and `reef work`, which record and show where a node's work happens, `reef node capture`, which keeps
a node's changes in its worktree as a revision and resolves the comments its commits'
`Reef-Resolves` trailers name, `reef comment ls|reply|resolve`, which list a plan's open threads,
reply in one and resolve one by hand, `reef start`, `reef stop` and `reef loop pause|ls`, which
keep the terminal loop of the pane a session runs in, `--width` setting how many nodes it works at
once, the start asking for its first node and attaching the session, `reef take`, which takes
that loop's next node and starts it, as the MCP tool next_task does, or the next group for a loop
wider than one, or a done node again for a round of its open comments, `reef take <node>`, which
```

```diff
 //!   `reef start` read it from the node's checkout, and the SHAs each capture since read.
 //! - **Revisions** ([`revision`]): each capture of a node's changes, its files, hunks and lines,
 //!   and the anchor a comment names a line by.
+//! - **Comments** ([`comment`]): threads on a line of a node's revision or on the node as a
+//!   whole, each open or resolved, and what came of a comment or a mark.
 //! - **Changes** ([`change`]): what the change stream tells of each write.
 //! - **Errors** ([`error`]): what a route answers when it can't do what was asked.
 //! - **Paths** ([`paths`]): every route's path, for the router and for clients to agree on.
…
 //! reef's config names another.
 
 pub mod change;
+pub mod comment;
 pub mod config;
 pub mod error;
 pub mod node;
…
 pub mod work;
 
 pub use change::{Change, PutNode, PutPage};
+pub use comment::{
+    COMMENT_BODY_MAX, Comment, Commented, MarkThread, Marked, NewReply, NewThread, Target, Thread,
+    ThreadState,
+};
 pub use error::{ApiError, ErrorCode};
 pub use node::{
     Checked, Listing, NodePut, NodeRemove, NodeWrite, PlanWrite, Puts, Refusal, Rewrite, Rewritten,
```

## t468@17f469e (S-fn, S)

- section: `docs/src/internals/store.md#the-store`
- item: `central/reef-service/tests/common/faulty.rs` (file)
- commit: `17f469e` Keep each project's queue in shoal, a row an entry sorted by rank

```markdown
  be registered.
- **A whole plan is written as a new revision** (`Store::write_plan`): named `pending` on the
  plan's row, its rows written, then made current by one conditional write, and the revision it
  replaced pruned. A write killed midway leaves the old revision current and whole, and the next
  write prunes what it left. `tests/common/faulty.rs` kills writes where a case asks it to.
- **A plan's pages are a revision of their own.** A whole-plan write that carries pages writes
  them under its new revision and makes them current in the same flip, so an import lands whole.
  The plan's row names the pages' revision apart from its nodes', so a batch of node writes
  leaves the pages where they are rather than copying them, and each table is pruned only of
  the revisions it doesn't read. A page edit (`Store::edit_page_checked`) is one row's
  conditional write in the pages' revision. A plan's pages hold at most 32 MiB, and a bulk write
  is sent in bundles of at most 256 rows and 16 MiB, under shoal's 64 MiB frame.
- **A plan's notes are a row each** (`Store::edit_note_checked`, C167), in the plan's partition
  by name, outside its revisions, so an edit of one is one row's conditional write over the
  version read, judged with the plan's nodes, pages and notes under its write lock. Every
  other checked write reads the notes under the same lock, so a page, heading or node a note
```

```diff
 //! so the next write must recover from both the same way.
 
 use reef_model::PlanName;
+use reef_service::schema::{NodeKey, NodeRow, PlanRow, ProjectRow, QueueRow};
-use reef_service::schema::{NodeKey, NodeRow, PlanRow, ProjectRow};
 use reef_service::{Backend, Expect, Pointers, Refusal, RevisionKey, Written};
 use std::sync::atomic::{AtomicBool, Ordering};
 use std::sync::{Arc, Mutex};
…
     node_pause: Mutex<Option<Arc<Pause>>>,
     /// Let this many writes of one node row through, then refuse the next as moved
     node_writes_left: Mutex<Option<usize>>,
+    /// Fail the next delete of a queue row, before deleting it
+    fail_queue_delete: AtomicBool,
+    /// Let this many writes of a queue row through, then fail the next before writing it
+    queue_inserts_left: Mutex<Option<usize>>,
 }
 
 impl Faults {
…
         *self.node_writes_left.lock().unwrap() = Some(writes);
     }
 
+    /// Fails the next delete of a queue row before deleting it, as a move killed between writing
+    /// its new row and deleting its old one would
+    pub fn fail_next_queue_delete(&self) {
+        self.fail_queue_delete.store(true, Ordering::SeqCst);
+    }
+
+    /// Lets `writes` writes of a queue row through, then fails the next before writing it
+    ///
+    /// # Arguments
+    ///
+    /// * `writes` - How many queue row writes to let through first
+    pub fn fail_queue_inserts_after(&self, writes: usize) {
+        *self.queue_inserts_left.lock().unwrap() = Some(writes);
+    }
+
+    /// Whether the next write of a queue row fails, counting it against the fault armed
+    fn fail_queue_insert(&self) -> bool {
+        // only an armed fault fails, once its writes have been let through
+        let mut left = self.queue_inserts_left.lock().unwrap();
+        match left.as_mut() {
+            Some(0) => {
+                *left = None;
+                true
+            }
+            Some(writes) => {
+                *writes -= 1;
+                false
+            }
+            None => false,
+        }
+    }
+
     /// Whether the next write of one node row is refused, counting it against the fault armed
     fn refuse_node_write(&self) -> bool {
         // only an armed fault refuses, once its writes have been let through
…
             anyhow::bail!("killed before pruning");
         }
         self.inner.delete_nodes(key, ids).await
+    }
+
+    /// Lists a project's queue rows
+    ///
+    /// # Arguments
+    ///
+    /// * `project` - The project's name
+    async fn queue(&self, project: &str) -> anyhow::Result<Vec<QueueRow>> {
+        self.inner.queue(project).await
+    }
+
+    /// Writes a queue row only if none is stored under its rank, failing first if asked to
+    ///
+    /// # Arguments
+    ///
+    /// * `row` - The row to write
+    async fn insert_queue(&self, row: QueueRow) -> anyhow::Result<Written> {
+        // a fault armed for this write stops it before it is written
+        if self.faults.fail_queue_insert() {
+            anyhow::bail!("killed before writing queue row `{}`", row.rank);
+        }
… (cut)
```

## t7@696f91a (S-fn, S)

- section: `design/app.md#design-choices-20`
- item: `central/reef-app/src/canvas/diagram.rs::Frame` (fn)
- commit: `696f91a` Nodes lit by who and when (C183)

```markdown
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
```

```diff
 /// * `d` - The drawing
 /// * `i` - The group's item
 /// * `lit` - Whether the pointer's hover lights it
+/// * `sifted` - Whether the search's who and when filters light a node in it (C183)
 /// * `hits` - Where it says it was pressed
 /// * `badges` - Its badges, right to left along its head's top edge
 #[component]
+fn Frame(d: Shown, i: usize, lit: bool, sifted: bool, hits: Hits, badges: Vec<Badge>) -> Element {
-fn Frame(d: Shown, i: usize, lit: bool, hits: Hits, badges: Vec<Badge>) -> Element {
     let (g, it, r) = (&d.0.graph, &d.0.scene.vis.items[i], d.0.scene.out.rects[i]);
     let n = g.node(it.node);
     let (done, total) = g.progress(it.node);
     let class = format!(
+        "reef-group {} kind-{}{}{}{}",
-        "reef-group {} kind-{}{}{}",
         status_class(g, it.node),
         n.kind.as_str(),
         if n.optional { " optional" } else { "" },
+        if lit { " lit" } else { "" },
+        if sifted { " sifted" } else { "" }
-        if lit { " lit" } else { "" }
     );
     let (x, y, w, h) = (r.x, r.y, r.w, r.h);
     let (tx, ty, cx) = (r.x + PAD_X, r.y + 20.0, r.right() - PAD_X);
```

## t237@a67fb2e (S-fn, S)

- section: `docs/src/internals/central.md#the-central-workspace`
- item: `crates/reef/src/lib.rs` (file)
- commit: `a67fb2e` Clear between nodes by typing into the session's pane, never over a draft

```markdown
               pages
```

The service's data types, and the JSON API's requests, answers, routes and changes, are
`reef-api`'s, in reef's stable workspace (`crates/reef-api`), so the API's clients need neither
shoal nor this workspace. One is `reef` (`crates/reef`), the terminal's client: `reef project
add|fetch|ls|show`, `reef plan new|ls`, `reef node put|get|rm`, `reef page ls|get|put|rm`, `reef
status`, `reef accept`, `reef check`, `reef next`, `reef queue add|move|rm|ls`, `reef take --here`
and `reef work`, which record and show where a node's work happens, `reef node capture`, which keeps
a node's changes in its worktree as a revision and resolves the comments its commits'
`Reef-Resolves` trailers name, `reef comment ls|reply|resolve`, which list a plan's open threads,
reply in one and resolve one by hand, `reef start`, `reef stop` and `reef loop pause|ls`, which
keep the terminal loop of the pane a session runs in, `--width` setting how many nodes it works at
once, the start asking for its first node and attaching the session, `reef take`, which takes
that loop's next node and starts it, as the MCP tool next_task does, or the next group for a loop
wider than one, or a done node again for a round of its open comments, `reef take <node>`, which
```

```diff
 //! - **Hooks** ([`hook`]): git's post-commit and post-rewrite, and Claude Code's PostToolUse on
 //!   reef's status tool, keep the draft of the node a worktree is on current, and Stop seals it
 //!   once the node is done.
+//! - **Clearing between nodes** ([`clear`]): once a loop's node is done, Stop's injector types
+//!   `/clear` and the next node's kickoff into the session's zellij or tmux pane, once Claude is
+//!   idle and its input box empty.
 //! - **Comments** ([`comment`]): a thread resolved by hand, the revision that answered it
 //!   linked to it.
 //! - **The queue** ([`queue`]): the user's order of work across a project's plans, added to,
…
 //! against a service they serve.
 
 pub mod capture;
+pub mod clear;
 pub mod cli;
 pub mod client;
 pub mod comment;
```

## t271@71ee55f (S-fn, S)

- section: `docs/src/internals/knowledge.md#notes-that-may-be-stale`
- item: `central/reef-service/src/service/notes.rs::Service::notes` (fn, watches the body)
- commit: `71ee55f` Project and personal notes (C168)

```markdown
  - A path whose object is the one the writer read is fresh, reached or not.
  - A note whose commit isn't reached is not judged: its writer's work isn't fetched yet.
  - A path whose object is what that commit held is fresh too: the writer's own uncommitted
    edits haven't landed.
  - Anything else is `LinkChange::Changed`, or `Gone` with nothing at the path.
- **Where it shows:** `StoredNote.stale` and `SearchHit.stale`, filled by `Service::notes`,
  `note`, `wide_notes`, `wide_note` and `search` through `Service::judge_notes`, and
  `BookNote.stale` for the note's page. A project's notes read alone are judged at its own
  branch, and a user's own read alone at none. `Service::check` adds a problem for each stale
  path of the plan's own notes, after the plan's other problems. Only the check route reads
  that, so a stale note never refuses a write. A repo that can't be read logs a warning and
  flags nothing, so no read fails on it.
- **Said in a line each:** `ls` adds `(stale: <path> changed, …)`, `get` a `# stale:` comment
  per path that a put passes over, a search hit `stale: …` beside its type, and `recall::line`,
  which next_task and SessionStart print, `stale` beside its type.

```

```diff
+    /// Lists the notes a plan reads, by name: its own, its project's and the caller's own, the
+    /// nearest of each name hiding the others
-    /// Lists a plan's notes, by name
     ///
     /// # Arguments
     ///
     /// * `plan` - The plan's full name
+    /// * `asker` - Who asks, whose own notes are read beside the plan's
     #[instrument(name = "Service::notes", skip_all, err(Debug))]
+    pub async fn notes(
+        &self,
+        plan: &PlanName,
+        asker: Asker<'_>,
+    ) -> anyhow::Result<Vec<StoredNote>> {
-    pub async fn notes(&self, plan: &PlanName) -> anyhow::Result<Vec<StoredNote>> {
         // refused if the project isn't registered, or its plan isn't listed
         self.listed(plan).await?;
+        let user = asker.user.map(|user| user.name.as_str());
+        self.store.notes_under(plan, user).await
-        self.store.notes(plan).await
     }
```

## t236@75dcad0 (S-fn, S)

- section: `docs/src/internals/central.md#the-central-workspace`
- item: `crates/reef-api/src/lib.rs` (file)
- commit: `75dcad0` Page a history past its newest 200 edits (C88)

```markdown
               pages
```

The service's data types, and the JSON API's requests, answers, routes and changes, are
`reef-api`'s, in reef's stable workspace (`crates/reef-api`), so the API's clients need neither
shoal nor this workspace. One is `reef` (`crates/reef`), the terminal's client: `reef project
add|fetch|ls|show`, `reef plan new|ls`, `reef node put|get|rm`, `reef page ls|get|put|rm`, `reef
status`, `reef accept`, `reef check`, `reef next`, `reef queue add|move|rm|ls`, `reef take --here`
and `reef work`, which record and show where a node's work happens, `reef node capture`, which keeps
a node's changes in its worktree as a revision and resolves the comments its commits'
`Reef-Resolves` trailers name, `reef comment ls|reply|resolve`, which list a plan's open threads,
reply in one and resolve one by hand, `reef start`, `reef stop` and `reef loop pause|ls`, which
keep the terminal loop of the pane a session runs in, `--width` setting how many nodes it works at
once, the start asking for its first node and attaching the session, `reef take`, which takes
that loop's next node and starts it, as the MCP tool next_task does, or the next group for a loop
wider than one, or a done node again for a round of its open comments, `reef take <node>`, which
```

```diff
     Decided, Decision, DecisionKind, DecisionsRecorded, Outcome, RecordDecisions, Via,
 };
 pub use error::{ApiError, ErrorCode};
+pub use history::{Edited, HISTORY_MAX, HistoryPage, HistoryQuery, Logged};
-pub use history::{Edited, HISTORY_MAX, Logged};
 pub use loops::{EditLoop, Loop, LoopEdit, LoopEdited, LoopState, Member, Pane};
 pub use node::{
     Checked, Listing, NodePut, NodeRemove, NodeWrite, PlanWrite, Puts, Refusal, Rewrite, Rewritten,
```

## t33@9ab1608 (S-fn, S)

- section: `design/architecture.md#design-choices-2`
- item: `central/reef-service/src/store/history.rs` (file)
- commit: `9ab1608` A plan's activity from before C119 (C143)

```markdown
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
```

```diff
     "acceptance",
 ];
 
+/// How many of a subject's edits a read of its whole history takes at a time
+const WHOLE_HISTORY_PAGE: usize = 500;
+
 /// Picks one part of a node's description: its why, its what or its details
 type Part = fn(&Description) -> &Option<String>;
 
…
     format!("{:020}.{nonce:016x}", u64::MAX - stamp)
 }
 
+/// One edit row read from a subject's history, with its key: an error for a row of another
+/// subject stored there, as a hash collision would, or one that doesn't read
+///
+/// # Arguments
+///
+/// * `project` - The project the subject belongs to
+/// * `subject` - The subject's partition, which the row was read from
+/// * `row` - The row read
+fn kept_edit(project: &str, subject: &str, row: EditRow) -> anyhow::Result<(String, Logged)> {
+    // a row of another subject whose key hashed the same is a collision, not an edit
+    anyhow::ensure!(
+        row.project == project && row.subject == subject,
+        "edit row `{}` of `{}/{}` was stored where `{project}/{subject}`'s history is: their \
+         partition keys' hashes collide",
+        row.key,
+        row.project,
+        row.subject
+    );
+    let logged = serde_json::from_str(&row.record)
+        .map_err(|error| anyhow::anyhow!("edit `{}` of `{project}/{subject}`: {error}", row.key))?;
+    Ok((row.key, logged))
+}
+
 /// A cursor this store never handed out, which a history page can't be read past
 #[derive(Debug, Clone, PartialEq, Eq)]
 pub struct BadCursor(pub String);
…
 /// # Arguments
 ///
 /// * `edits` - What the write changed of the node
+/// * `after` - The status the write leaves the node at, `None` for none or one not known
+pub fn went_done(edits: &[Edited], after: Option<Status>) -> bool {
-/// * `after` - The node as the write leaves it
-pub fn went_done(edits: &[Edited], after: &NodeWrite) -> bool {
     edits.iter().any(|edit| match edit {
         // its status set done from anything else, since an unchanged one is no edit
         Edited::Status { to, .. } => *to == Some(Status::Done),
         // or added done already
+        Edited::Added => after == Some(Status::Done),
-        Edited::Added => after.spec.status == Some(Status::Done),
         _ => false,
     })
 }
…
         pending.push(Pending {
             subject: node_subject(&node),
             version: Some(*version),
+            went_done: went_done(&edits, put.node.spec.status),
-            went_done: went_done(&edits, &put.node),
             edits,
         });
     }
…
         pending.push(Pending {
             subject: node_subject(&name),
             version: Some(*version),
+            went_done: went_done(&edits, node.spec.status),
-            went_done: went_done(&edits, node),
             edits,
         });
     }
…
         };
         let edits = rows
             .into_iter()
+            .map(|row| kept_edit(project, subject, row).map(|(_, logged)| logged))
-            .map(|row| {
-                // a row of another subject whose key hashed the same is a collision, not an edit
-                anyhow::ensure!(
-                    row.project == project && row.subject == subject,
-                    "edit row `{}` of `{}/{}` was stored where `{project}/{subject}`'s history is: \
-                     their partition keys' hashes collide",
… (cut)
```

## t380@5cde8e3 (S-fn, S)

- section: `docs/src/internals/service.md#the-service`
- item: `central/reef-service/src/service.rs::Service::edit_page` (fn, watches the body)
- commit: `5cde8e3` Name who made each edit, comment and work record, and show it in the app (C50)

```markdown
  (``doc `../x.md` leaves the repo``) refuses it too, and no doc is read through a symlink that
  leads out of the repo. A project registered by its git URL reads its docs from the service's
  clone at the commit last fetched instead ([Projects from remote
  repos](remotes.md)).
- **A page edit is checked as a node write is** (`Service::edit_page`): taking out a page a node
  links to, or the heading it names, or the section its why came from, is refused.
- **A link can name a node.** `node:C28`, or `node:M6#rows` at a heading of its body, in a page
  or in any of a node's markdown, opens that node in the sidebar (its anchor carries
  `data-goto`, which both viewers follow). One naming a node the plan lacks is a problem, so a
  node can't be removed while a page links it. `reef import` writes each link into a book's
  node file so, naming the node that heads the file, and `reef export` writes each back to the
  file its node lands in (C68).
- **The check runs under the plan's write lock**, through `Store::put_checked` and
  `Store::write_plan_checked`, so two writes that are fine alone can't break the plan together.
  It builds the plan off the async threads, since its docs are files.
- **`check` and `payload`** give a plan's problems and the viewer's payload. The payload's doc
```

```diff
     ///
     /// * `plan` - The plan's full name
     /// * `edit` - The page to write or take out, with the version its writer read
+    /// * `author` - Who edits it, from the caller's token
     #[instrument(name = "Service::edit_page", skip_all, err(Debug))]
+    pub async fn edit_page(
+        &self,
+        plan: &PlanName,
+        edit: PageEdit,
+        author: &Author,
+    ) -> anyhow::Result<PageEdited> {
-    pub async fn edit_page(&self, plan: &PlanName, edit: PageEdit) -> anyhow::Result<PageEdited> {
         // the plan's docs are its pages over its project's repo
         let docs = self.docs(plan).await?;
         let sections = self.sections.clone();
…
         // judged under the plan's write lock, against the plan the edit lands on
         let edited = self
             .store
+            .edit_page_checked(plan, edit, author, move |proposal| {
+                added(docs, sections, proposal)
+            })
-            .edit_page_checked(plan, edit, move |proposal| added(docs, sections, proposal))
             .await?;
         // tell the change stream of the page written, at its new version, or taken out
         if let PageEdited::Applied { version } = &edited {
```

## t120@65fd778 (T-body, T)

- section: `docs/src/internals/api.md#the-json-api`
- item: `central/reef-service/src/tls.rs::bind` (fn, watches the body)
- commit: `65fd778` Require sign-in on every central reef, and give each server its first admin (C128)

```markdown
  that only an admin adds users, whether sign-in is required or not, so users can be added before
  it is turned on.
- **HTTPS on localhost, and beside it for other hosts.** `Listeners::bind` makes or reads back
  reef's own certificate (`tls::own`), listens over HTTPS on a loopback address alone
  (`tls::bind_local`), and adds a listener on any address where `[api.tls]` names one
  (`tls::bind`), refused off loopback unless sign-in is required. A plain-HTTP request on
  either is answered with a redirect to `https://`. `api::serve_router` serves one router on
  both, and each request knows its `Peer`: where it came from, and whether over TLS. Only a
  proxy on this host that speaks nothing else, as `dx serve`'s, is served plain
  (`Listeners::beside_plain`).

`reef-serve` serves it alone, until reef-app mounts it. It listens before it opens shoal, so a
taken port, an address that isn't local or a certificate that can't be read stops it first. It
says where reef's own CA is, to trust, and
on SIGINT or SIGTERM it ends the change stream, waits for open requests and closes the service.

```

```diff
 /// Listens for other hosts where `[api.tls]` says, if it says anywhere, serving the certificate
 /// it names, else reef's own
 ///
+/// Names the key behind a certificate or key that can't be read.
-/// Refuses an address that isn't a loopback one with sign-in off, since other hosts would reach
-/// a service that answers anyone, and names the key behind a certificate or key that can't be
-/// read.
 ///
 /// # Arguments
 ///
…
     let Some(tls) = &conf.api.tls else {
         return Ok(None);
     };
-    // other hosts reach it only if every caller signs in
-    anyhow::ensure!(
-        tls.address.ip().is_loopback() || conf.auth.required,
-        "{} serves reef to other hosts, so every caller must sign in: set {} to true",
-        conf.key("api.tls"),
-        conf.key("auth.required")
-    );
     // the certificate and its key named, both or neither, read before anything listens
     let config = match (&tls.cert, &tls.key) {
         (Some(cert), Some(key)) => server_config(cert, key).map_err(|error| {
```

## t460@e8b271b (T-body, T)

- section: `docs/src/internals/store.md#the-store`
- item: `central/reef-service/src/store/note.rs::Store::edit_wide_note_checked` (fn, watches the body)
- commit: `e8b271b` Project pages (C169)

```markdown
  is current: each new or changed note put, each it lacks deleted. A write killed partway
  leaves the notes it wrote, and running it again writes the rest. Each edit is kept under
  `note/<plan>/<name>` and in the plan's activity.
- **A project's notes and a user's own are partitions of the same table** (`NoteHome`,
  `Store::edit_wide_note_checked`, C168). A project's sit under the empty plan name, which no
  plan can take, and a user's under the empty project name, which no project can take, with
  the user's name in the plan's place. Their histories and activity are kept as a plan's are,
  under the same pair, so removing the project or the user finds every note's history from
  their partition and their activity. A plan reads its own notes, its project's and its
  reader's, the nearest of each name hiding the others (`Store::notes_under`). A plan's checked
  write reads its project's notes' names under its own lock, so its links may name them. A
  project's note's put holds the projects' lock, and its removal every plan's write lock too,
  judged against each plan as it stands, so one any plan links stays. A user's note's edit
  holds the users' lock, and is refused for a user who is gone, so none is left behind for a
  new user of the same name. Removing a plan leaves its project's notes; removing the project,
  or the user, takes theirs.
```

```diff
     /// the projects' lock, so no other edit of the project's notes lands meanwhile. Its removal
     /// holds every plan's write lock too, and hands `check` each plan as it stands with the
     /// project's notes' names as they stand and as the removal would leave them, so taking out a
+    /// note any plan's node, page or note links is refused with that plan's problems, as is one
+    /// the project's own pages link (C169). A user's note's edit holds the users' lock, and is
+    /// refused for a user who is no longer there, so none is left for a new user of the same
+    /// name.
-    /// note any plan's node, page or note links is refused with that plan's problems. A user's
-    /// note's edit holds the users' lock, and is refused for a user who is no longer there, so
-    /// none is left for a new user of the same name.
     ///
     /// The check runs under each plan's write lock, so it must not read or write a plan through
     /// the store, or it waits forever.
…
             &scope_note_problems(&before, wide.kept()),
             scope_note_problems(&after, wide.kept()),
         );
+        // and a project's note taken out judged against the project's pages and every plan, each
+        // as it stands
-        // and a project's note taken out judged against every plan, each as it stands
         if removing {
             let names_before: BTreeSet<String> =
                 before.iter().map(|note| note.name.clone()).collect();
             let names_after: BTreeSet<String> =
                 after.iter().map(|note| note.name.clone()).collect();
+            // the project's own pages, whose links to notes name the project's (C169)
+            if let Wide::Project(project) = wide {
+                let pages = self.project_page_writes(project).await?;
+                let texts = || {
+                    pages
+                        .iter()
+                        .map(|page| (page.path.as_str(), page.text.as_str()))
+                };
+                problems.extend(added_problems(
+                    &project_page_problems(texts(), &names_before),
+                    project_page_problems(texts(), &names_after),
+                ));
+            }
             for plan in &plans {
+                let mut proposal = self.standing(plan).await?;
+                proposal.project_notes_after = Some(names_after.clone());
-                let proposal = self
-                    .standing(plan, names_before.clone(), names_after.clone())
-                    .await?;
                 let found = check(proposal).await?;
                 problems.extend(found.into_iter().map(|problem| in_plan(plan, problem)));
             }
```

## t435@05ad051 (T-body, T)

- section: `docs/src/internals/store.md#the-store`
- item: `central/reef-service/src/store.rs::Store::edit_page_checked` (fn, watches the body)
- commit: `05ad051` Attach screenshots and casts to a node (C133)

```markdown
- **A plan's pages are a revision of their own.** A whole-plan write that carries pages writes
  them under its new revision and makes them current in the same flip, so an import lands whole.
  The plan's row names the pages' revision apart from its nodes', so a batch of node writes
  leaves the pages where they are rather than copying them, and each table is pruned only of
  the revisions it doesn't read. A page edit (`Store::edit_page_checked`) is one row's
  conditional write in the pages' revision. A plan's pages hold at most 32 MiB, and a bulk write
  is sent in bundles of at most 256 rows and 16 MiB, under shoal's 64 MiB frame.
- **A plan's notes are a row each** (`Store::edit_note_checked`, C167), in the plan's partition
  by name, outside its revisions, so an edit of one is one row's conditional write over the
  version read, judged with the plan's nodes, pages and notes under its write lock. Every
  other checked write reads the notes under the same lock, so a page, heading or node a note
  links can't be taken out. A whole-plan write that carries notes writes them once its revision
  is current: each new or changed note put, each it lacks deleted. A write killed partway
  leaves the notes it wrote, and running it again writes the rest. Each edit is kept under
  `note/<plan>/<name>` and in the plan's activity.
- **A project's notes and a user's own are partitions of the same table** (`NoteHome`,
```

```diff
             // judges the plan where the write lands
             branch: self.plan_branch(plan).await?,
             docs: self.plan_docs(plan).await?,
+            // a page edit leaves every node's text as it was
+            attachments: KnownAttachments::new(),
         };
         let problems = check(proposal).await?;
         if !problems.is_empty() {
```

## t379@443574a (T-body, T)

- section: `docs/src/internals/service.md#the-service`
- item: `central/reef-service/src/service.rs::Service::doc_page` (fn, watches the body)
- commit: `443574a` Register projects by their git URLs, and read their docs at the commit fetched

```markdown
- **The check runs under the plan's write lock**, through `Store::put_checked` and
  `Store::write_plan_checked`, so two writes that are fine alone can't break the plan together.
  It builds the plan off the async threads, since its docs are files.
- **`check` and `payload`** give a plan's problems and the viewer's payload. The payload's doc
  links are absolute paths under the plan's `docs/` (`reef_api::paths::docs`), where `doc_page`
  renders each doc as the page mdbook would write for it: a `<main>` holding the doc, each
  heading under mdbook's id, so the viewer's *Read here* cuts its section out unchanged. Only
  markdown is served, so an image a doc shows doesn't load there.
- **Each applied write is a change.** A project registered, a plan listed, a batch put, a page
  edited or a whole plan written goes to every subscriber of `Service::changes`, after the write's lock is let go,
  so two writers' changes to one plan can arrive in either order; each put names its node's new
  version. `Service::end_changes` closes every subscriber, as a server does before it stops.
- **Each project's knowledge is indexed in memory** ([The knowledge index](knowledge.md)), built
  from the store on its first search and brought up to date by each write that applies, beside
  the change it publishes (C170).

```

```diff
     /// * `page` - The page's path from the root of the plan's docs
     #[instrument(name = "Service::doc_page", skip_all, err(Debug))]
     pub async fn doc_page(&self, plan: &PlanName, page: &str) -> anyhow::Result<Option<String>> {
+        // the docs of a plan its project lists, read from that project's repo
+        let repo = self.docs(plan).await?;
-        // the docs of a plan its project lists, read from that project's working tree
-        let repo = self.repo(plan).await?;
         let plans = self.store.plans(&plan.project).await?;
         if !plans.iter().any(|info| info.name == *plan) {
             return Err(NotListed(plan.clone()).into());
…
                 pages.insert(stored.path, stored.text);
             }
         }
+        // read and render it off the async threads, since its doc may be a file or a blob
-        // read and render it off the async threads, since its doc may be a file
         let html = tokio::task::spawn_blocking(move || {
+            let source = Layered::new(pages, repo.source()?);
+            anyhow::Ok(page_of(&source, &page).map(|html| html.replace(ROOT, &docs)))
-            let source = Layered::new(pages, RepoSource::new(repo));
-            page_of(&source, &page).map(|html| html.replace(ROOT, &docs))
         })
+        .await??;
-        .await?;
         Ok(html)
     }
```

## t383@fd88cbd (T-body, T)

- section: `docs/src/internals/service.md#the-service`
- item: `central/reef-service/src/service.rs::Service::write_plan` (fn, watches the body)
- commit: `fd88cbd` Read each plan's docs at the branch it follows (C92)

```markdown
  group that isn't a node, so a group goes in with its members. A stale put refuses the whole
  batch as `Checked::Stale` before it is checked. A batch is written in place, not atomically:
  a write refused partway, which only another process could cause, is an error naming what was
  written.
- **A whole plan is checked too** (`Service::write_plan`). An import into an empty plan is
  refused if it has any problem, before a revision is reserved.
- **Docs come from the plan's pages, over the project's working tree.** A stored node's links
  resolve from its repo's root, so a link to a doc or heading that isn't there refuses the write,
  and a node can take its why and what from a doc. A plan keeps markdown pages of its own, which
  lie over the repo: a page hides the repo's file at its path. A link that leaves the repo
  (``doc `../x.md` leaves the repo``) refuses it too, and no doc is read through a symlink that
  leads out of the repo. A project registered by its git URL reads its docs from the service's
  clone at the commit last fetched instead ([Projects from remote
  repos](remotes.md)).
- **A page edit is checked as a node write is** (`Service::edit_page`): taking out a page a node
  links to, or the heading it names, or the section its why came from, is refused.
```

```diff
         write: PlanWrite,
         author: &Author,
     ) -> anyhow::Result<Rewrite> {
+        // the plan's docs are its pages over its project's repo, at the branch it follows
+        let project = self.project_named(&plan.project).await?;
-        // the plan's docs are its pages over its project's repo
-        let docs = self.docs(plan).await?;
         let sections = self.sections.clone();
         // judged under the plan's write lock, against the plan it replaces
         let rewrite = self
             .store
             .write_plan_checked(plan, write, author, move |proposal| {
+                added_at(project, sections, proposal)
-                added(docs, sections, proposal)
             })
             .await?;
         // tell the change stream of the revision readers now load
```

## t435@e2e7030 (T-body, T)

- section: `docs/src/internals/store.md#the-store`
- item: `central/reef-service/src/store.rs::Store::edit_page_checked` (fn, watches the body)
- commit: `e2e7030` Name a plan's docs, and answer them as a book of chapters (C122)

```markdown
- **A plan's pages are a revision of their own.** A whole-plan write that carries pages writes
  them under its new revision and makes them current in the same flip, so an import lands whole.
  The plan's row names the pages' revision apart from its nodes', so a batch of node writes
  leaves the pages where they are rather than copying them, and each table is pruned only of
  the revisions it doesn't read. A page edit (`Store::edit_page_checked`) is one row's
  conditional write in the pages' revision. A plan's pages hold at most 32 MiB, and a bulk write
  is sent in bundles of at most 256 rows and 16 MiB, under shoal's 64 MiB frame.
- **A plan's notes are a row each** (`Store::edit_note_checked`, C167), in the plan's partition
  by name, outside its revisions, so an edit of one is one row's conditional write over the
  version read, judged with the plan's nodes, pages and notes under its write lock. Every
  other checked write reads the notes under the same lock, so a page, heading or node a note
  links can't be taken out. A whole-plan write that carries notes writes them once its revision
  is current: each new or changed note put, each it lacks deleted. A write killed partway
  leaves the notes it wrote, and running it again writes the rest. Each edit is kept under
  `note/<plan>/<name>` and in the plan's activity.
- **A project's notes and a user's own are partitions of the same table** (`NoteHome`,
```

```diff
             after: nodes,
             pages: before,
             pages_after: Some(after),
+            // read the branch it follows and the docs it names under this same lock, so the check
+            // judges the plan where the write lands
-            // the branch it follows, read under the same lock, so it is judged where it lands
             branch: self.plan_branch(plan).await?,
+            docs: self.plan_docs(plan).await?,
         };
         let problems = check(proposal).await?;
         if !problems.is_empty() {
```

## t100@f0c228d (T-body, T)

- section: `design/store.md#design-choices-13`
- item: `central/reef-service/src/store/history.rs::Store::keep_edits` (fn, watches the body)
- commit: `f0c228d` Keep each plan's activity, and answer its last update and nodes done (C119)

```markdown

- **A table of its own, a partition a plan.** An `ActivityRow` sits under its project and plan,
  keyed as an edit is, so the newest sorts first. It joined the schema last, so no other table's
  fingerprint moved, and no data directory is replaced for it.
- **Told from the write's history, under its key.** `keep_edits` already names each subject a
  write changed, so a plan's entry is told from its `node/<plan>/<id>` and `page/<plan>/<path>`
  subjects: the nodes and pages it touched, and the nodes it took to done. Every path that
  writes a plan's nodes or pages keeps one this way: a put, a batch, a whole-plan write, a page's
  edit and a move, which keeps one in each plan. A start writes a work record rather than the
  node, so it keeps none.
- **Going done is set done or added done.** A node whose status a write set done, or that a write
  added already done, went done in it. A node moved in done counts in neither plan, since its
  going done was its old plan's.
- **In the same bundle as the write's first edits, kept as they are.** It is kept once the write
  has landed and fails with its edits, so a write whose history failed to keep stands with no
  entry.
```

```diff
+    /// Keeps a write's entries in their subjects' histories, once the write has landed, and an
+    /// entry in the activity of each plan whose nodes or pages it wrote
-    /// Keeps a write's entries in their subjects' histories, once the write has landed
     ///
     /// A history that fails to keep is warned of and leaves the write standing, so this never
     /// fails the write it records. It answers the stamp the entries were kept at, if any were.
+    /// Each plan's entry shares the write's key, and goes in the first bundle of its edits.
     ///
     /// # Arguments
     ///
…
         // one stamp for the whole write, each subject in a partition of its own
         let at = self.stamp();
         let key = edit_key(at, self.edit_nonce);
+        // each plan's entry, told from the subjects of its nodes and pages
+        let activity = activity::activity_rows(project, &key, at, author, whole_plan, &pending);
         let mut rows = Vec::with_capacity(pending.len());
         for Pending {
             subject,
             version,
             edits,
+            ..
         } in pending
         {
             let logged = Logged {
…
                 }
             }
         }
+        // a bundle at a time, the plans' entries in the first, the first failure ending it with
+        // the rest left out
+        let mut activity = Some(activity);
-        // a bundle at a time, the first failure ending it with the rest left out
         for bundle in bundles(rows, |row| row.subject.len() + row.record.len()) {
+            let beside = activity.take().unwrap_or_default();
+            if let Err(error) = self.backend.write_edits(bundle, beside).await {
-            if let Err(error) = self.backend.write_edits(bundle).await {
                 tracing::warn!(
                     project,
                     error = %format!("{error:#}"),
```

## t495@e2e7030 (T-body, T)

- section: `note:schema-pins`
- item: `central/reef-service/src/bin/reef-serve.rs::tests::version_prints_the_schema_and_each_table` (fn, watches the body)
- commit: `e2e7030` Name a plan's docs, and answer them as a book of chapters (C122)

```markdown
---
name: schema-pins
type: gotcha
description: reef's schema id is pinned in three tests, not one; a new table needs all three moved, and reef-service's test run stops at the first unless --no-fail-fast
links:
- note:central-tests-from-central
---
Adding a table to `central/reef-service/src/schema.rs` (C151, 2026-12-01, `EveryonePreferencesRow`) moves the schema's `SCHEMA_ID` and adds one `TABLES` fingerprint there (`schema::tests::fingerprint_is_pinned` prints both). The same id and table count are also pinned in:

- `central/reef-service/src/bin/reef-serve.rs::tests::version_prints_the_schema_and_each_table` (id, `tables.len()`, and the plain form's line count, one less)
- `crates/reefadm/src/schema.rs::tests::this_commits_pin_reads` (id, the last table's name, `tables.len()`)

A table added after every other leaves the other fingerprints as they were, which reefadm's upgrade reads as "added", so europa needs no fresh data directory.

**Why:** the reef-serve bin test failed first in `reef test -p reef-service -p reef-app`, and cargo stopped there, so no integration suite ran until a second, `--no-fail-fast`, run.
**How to apply:** grep the old id across the repo after re-pinning, and pass `--no-fail-fast` to multi-target `reef test` runs. Related: [central-tests-from-central](note:central-tests-from-central).
```

```diff
     fn version_prints_the_schema_and_each_table() {
         // one object, the id exact past 2^53
         let printed: serde_json::Value = serde_json::from_str(&version(true)).unwrap();
+        assert_eq!(printed["schema"].as_u64(), Some(14478251474438974043));
-        assert_eq!(printed["schema"].as_u64(), Some(3127319649985226656));
         // each table as a name and its fingerprint, in the schema's order
         let tables = printed["tables"].as_array().unwrap();
         assert_eq!(
             tables[0],
             serde_json::json!(["ProjectRow", 12832186597557680855u64])
         );
+        assert_eq!(tables.len(), 18);
-        assert_eq!(tables.len(), 17);
         // and the x86-64 features it was compiled with, every x86-64 having sse2
         let features = printed["features"].as_array().unwrap();
         assert!(
…
         // and the plain form says the same a line each
         let plain = version(false);
         let mut lines = plain.lines();
+        assert_eq!(lines.next(), Some("schema 14478251474438974043"));
-        assert_eq!(lines.next(), Some("schema 3127319649985226656"));
         assert_eq!(lines.next(), Some("ProjectRow 12832186597557680855"));
+        assert_eq!(lines.count(), 17);
-        assert_eq!(lines.count(), 16);
     }
```

## t380@550daa4 (T-body, T)

- section: `docs/src/internals/service.md#the-service`
- item: `central/reef-service/src/service.rs::Service::edit_page` (fn, watches the body)
- commit: `550daa4` A project's knowledge indexed (C170)

```markdown
  (``doc `../x.md` leaves the repo``) refuses it too, and no doc is read through a symlink that
  leads out of the repo. A project registered by its git URL reads its docs from the service's
  clone at the commit last fetched instead ([Projects from remote
  repos](remotes.md)).
- **A page edit is checked as a node write is** (`Service::edit_page`): taking out a page a node
  links to, or the heading it names, or the section its why came from, is refused.
- **A link can name a node.** `node:C28`, or `node:M6#rows` at a heading of its body, in a page
  or in any of a node's markdown, opens that node in the sidebar (its anchor carries
  `data-goto`, which both viewers follow). One naming a node the plan lacks is a problem, so a
  node can't be removed while a page links it. `reef import` writes each link into a book's
  node file so, naming the node that heads the file, and `reef export` writes each back to the
  file its node lands in (C68).
- **The check runs under the plan's write lock**, through `Store::put_checked` and
  `Store::write_plan_checked`, so two writes that are fine alone can't break the plan together.
  It builds the plan off the async threads, since its docs are files.
- **`check` and `payload`** give a plan's problems and the viewer's payload. The payload's doc
```

```diff
                 added_at(project, sections, proposal)
             })
             .await?;
+        // bring the project's index up to date with the page, then tell the change stream of
+        // the page written, at its new version, or taken out
-        // tell the change stream of the page written, at its new version, or taken out
         if let PageEdited::Applied { version } = &edited {
+            self.touched(Touched::Page { plan, path: &path }).await;
             let (pages, removed) = match version {
                 Some(version) => (
                     vec![PutPage {
```

## t93@ade48a7 (T-body, T)

- section: `design/knowledge.md#design-choices-6`
- item: `crates/reef-draw/src/view.rs::search` (fn, watches the body)
- commit: `ade48a7` A node's kind (C145)

```markdown
- **Read-only MCP tools.** `search` and `grep` are read-only, so a session in plan mode
  searches without a prompt. The CLI and the tools print the same text, and the route answers
  the same hits as JSON.
- **Names stay with the canvas box.** Typo-tolerant matching of ids and titles stays in
  `reef_draw::search`. Search by meaning is [C178](../overview.md)'s, BM25 fused with bge-small as
  [X8 found](#what-x8-found), and the choices that follow say how it is built.
- **Snippets from the analyzer's ranges,** since there is no tantivy to cut them. Of a hit's
  description and body, the window of about 160 bytes with the most distinct query terms, then
  the most matches, cut at words with `…` where the text goes on. Its whitespace is one line and
  markdown's bold is dropped. Each match is a byte range in it, which the CLI prints in bold and
  the app can draw as it likes. A hit only its title matched shows its text's opening.
- **By meaning too, fused by rank** ([C178](../overview.md)). bge-small-en-v1.5 embeds each
  document's windows, of at most 510 wordpieces each, every one after the first led by its
  title, and a document scores by its best window. A search fuses BM25's best 100 and the
  vectors' best 100 by Reciprocal Rank Fusion, k 60, both filtered as a search filters, so a hit
  by meaning is scoped as any other. A tie leans to BM25's ranking, so a document found by its
```

```diff
 /// The nodes a search finds, best first: an exact id, then ids or titles that start with the
+/// text, then ones holding it, each within the view's root before those outside it. A node's
+/// title is matched as a text list prints it too, after its kind's tag (`Feature 138 …`)
-/// text, then ones holding it, each within the view's root before those outside it
 ///
 /// # Arguments
 ///
…
             let n = g.node(i);
             let id = n.id.to_lowercase();
             let title = n.title.to_lowercase();
+            // the node as a text list names it, its kind's tag first
+            let listed = n.kind.listed(&n.title).to_lowercase();
             let rank = if id == t {
                 0
+            } else if id.starts_with(&t) || title.starts_with(&t) || listed.starts_with(&t) {
-            } else if id.starts_with(&t) || title.starts_with(&t) {
                 1
+            } else if title.contains(&t) || id.contains(&t) || listed.contains(&t) {
-            } else if title.contains(&t) || id.contains(&t) {
                 2
             } else {
                 return None;
```

## t100@05ad051 (F-more, F)

- section: `design/store.md#design-choices-13`
- item: `central/reef-service/src/store/history.rs::Store::keep_edits` (fn, watches the body)
- commit: `05ad051` Attach screenshots and casts to a node (C133)

```markdown

- **A table of its own, a partition a plan.** An `ActivityRow` sits under its project and plan,
  keyed as an edit is, so the newest sorts first. It joined the schema last, so no other table's
  fingerprint moved, and no data directory is replaced for it.
- **Told from the write's history, under its key.** `keep_edits` already names each subject a
  write changed, so a plan's entry is told from its `node/<plan>/<id>` and `page/<plan>/<path>`
  subjects: the nodes and pages it touched, and the nodes it took to done. Every path that
  writes a plan's nodes or pages keeps one this way: a put, a batch, a whole-plan write, a page's
  edit and a move, which keeps one in each plan. A start writes a work record rather than the
  node, so it keeps none.
- **Going done is set done or added done.** A node whose status a write set done, or that a write
  added already done, went done in it. A node moved in done counts in neither plan, since its
  going done was its old plan's.
- **In the same bundle as the write's first edits, kept as they are.** It is kept once the write
  has landed and fails with its edits, so a write whose history failed to keep stands with no
  entry.
```

```diff
(the item's text is the same on both sides)
```

Other items changed in the file: ["~criteria_edits", "~tests", "~tests::node_edits_say_what_changed"]

## t437@da76de3 (F-more, F)

- section: `docs/src/internals/store.md#the-store`
- item: `central/reef-service/src/store.rs::Store::find_project` (fn, watches the body)
- commit: `da76de3` The activity calendar (C142)

```markdown
- **Every row read is checked against its full key**, so a partition hash collision is an
  error, never the wrong row.
- **A project names a repo** (`Store::add_project`), located at its main worktree's root, so a
  linked worktree is its main repo. A name or a repo another project has is refused, and
  `Store::find_project` finds the project a working directory belongs to. A plan's project must
  be registered.
- **A whole plan is written as a new revision** (`Store::write_plan`): named `pending` on the
  plan's row, its rows written, then made current by one conditional write, and the revision it
  replaced pruned. A write killed midway leaves the old revision current and whole, and the next
  write prunes what it left. `tests/common/faulty.rs` kills writes where a case asks it to.
- **A plan's pages are a revision of their own.** A whole-plan write that carries pages writes
  them under its new revision and makes them current in the same flip, so an import lands whole.
  The plan's row names the pages' revision apart from its nodes', so a batch of node writes
  leaves the pages where they are rather than copying them, and each table is pruned only of
  the revisions it doesn't read. A page edit (`Store::edit_page_checked`) is one row's
  conditional write in the pages' revision. A plan's pages hold at most 32 MiB, and a bulk write
```

```diff
(the item's text is the same on both sides)
```

Other items changed in the file: []

## t176@2b056b1 (F-more, F)

- section: `docs/src/internals/api.md#the-json-api`
- item: `crates/reef-api/src/project.rs::DocsNamed` (enum)
- commit: `2b056b1` Promoted on merge (C174)

```markdown
| `GET …/plans/{plan}/payload` | the viewer's `Payload` |
| `GET …/plans/{plan}/check` | its problems, as check prints them |
| `GET …/plans/{plan}/docs/{*path}` | a doc as its HTML page (`docs/design.html` for `docs/design.md`), the plan's page or the repo's file, or 404 |
| `GET …/plans/{plan}/book` | its docs as a `Book`: what it was read from (`folder`, `summary` or `plan`), a summary's title, and its items, each a `chapter` with its title, doc, node, served `page`, mdbook number and own items, a `part` or a `separator`; or 404 if the plan isn't listed |
| `PUT …/plans/{plan}/book` `PlanDocs` | `DocsNamed`: 200 if it reads those docs now, 422 if they aren't there or would add a problem, or 404 if the plan isn't listed |
| `GET …/plans/{plan}/pages` | its own pages: a `PageListing` |
| `POST …/plans/{plan}/pages` `PageEdit` | `PageEdited`: 200, 409 if stale, 422 if it would add a problem; a `fork` of a project's page, or a `flag` to promote one of the plan's, too (C174) |
| `GET …/plans/{plan}/pages/{*path}` | the `StoredPage`, or 404 |
| `GET …/plans/{plan}/page-history/{*path}?older=&limit=` | a `HistoryPage` of the page's `Logged` edits, newest first |
| `GET …/plans/{plan}/notes` | the notes it reads: a `NoteListing` of each `StoredNote` by name, its own, its project's and the caller's own, the nearest of each name, each with its `scope` (C167, C168) |
| `POST …/plans/{plan}/notes` `NoteEdit` | `NoteEdited`: 200, 409 if stale, 422 if it would add a problem, 400 for a name that isn't kebab-case; a `fork` of a project's note too, stale if the project's moved on from the version it names (C174) |
| `PATCH …/plans/{plan}/notes` `NoteEdits` | `NotesEdited`, a batch judged against the whole plan as one change, so notes linking each other land together: 200 with each note's version, 409 if any is stale, 422 if it would add a problem, 400 for a note named twice or a name that isn't kebab-case (C176) |
| `GET …/plans/{plan}/notes/{name}` | the nearest `StoredNote` of the name it reads, or 404 |
| `GET …/plans/{plan}/notes/{name}/history?older=&limit=` | a `HistoryPage` of its own note's `Logged` edits, newest first |
| `GET /api/v1/projects/{project}/notes` | its own notes, which every plan of it reads: a `NoteListing` (C168) |
| `POST /api/v1/projects/{project}/notes` `NoteEdit` | `NoteEdited`: 200, 409 if stale, 422 if it would add a problem, as taking out one any plan links does, 400 for a name that isn't kebab-case |
```

```diff
(the item's text is the same on both sides)
```

Other items changed in the file: ["~Branched"]

## t28@c367109 (F-more, F)

- section: `design/architecture.md#design-choices-1`
- item: `crates/reef-render/src/source.rs::DocSource` (trait)
- commit: `c367109` Let a link name a node, and put a node's body through reef

```markdown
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

```

```diff
(the item's text is the same on both sides)
```

Other items changed in the file: ["+MemSource::iter", "~impl MemSource"]

## t222@da76de3 (F-more, F)

- section: `docs/src/internals/app.md#the-app`
- item: `central/reef-app/src/calls.rs::book` (fn)
- commit: `da76de3` The activity calendar (C142)

```markdown
  resource, which keeps what it showed until its answer lands, where a server future would
  suspend the page again. A session or run that goes silent reads as gone only once its
  project is next read, as the sessions panel's does.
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
```

```diff
(the item's text is the same on both sides)
```

Other items changed in the file: ["+activity_counts", "~activity_pages", "~plan_activity"]

## t222@40f5aff (F-more, F)

- section: `docs/src/internals/app.md#the-app`
- item: `central/reef-app/src/calls.rs::book` (fn)
- commit: `40f5aff` An admin removes a plan (C164)

```markdown
  resource, which keeps what it showed until its answer lands, where a server future would
  suspend the page again. A session or run that goes silent reads as gone only once its
  project is next read, as the sessions panel's does.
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
```

```diff
(the item's text is the same on both sides)
```

Other items changed in the file: ["+remove_plan"]

## t68@cb92ce6 (F-more, F)

- section: `design/architecture.md#what-c48-found`
- item: `central/reef-service/src/schema.rs::UserRow` (struct)
- commit: `cb92ce6` A plan's notes (C167)

```markdown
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

```

```diff
(the item's text is the same on both sides)
```

Other items changed in the file: ["+NoteRow", "~Reef", "~tests", "~tests::SCHEMA_ID", "~tests::TABLES"]

## t372@2b056b1 (F-more, F)

- section: `docs/src/internals/schema.md#the-schema`
- item: `central/reef-service/src/schema.rs::TokenRow` (struct)
- commit: `2b056b1` Promoted on merge (C174)

```markdown
| `CommentRow` | (project, plan) | number, padded | a `version`, and the comment as JSON: its node, time, author and body, and a thread's target, trail, state, resolutions and marks, a reply's thread, or a review's state and who marked it |
| `LoopRow` | the constant `"loops"` | the pane's key | a `version`, and the loop as JSON: its project, plan, session, node, the node it acted on, the plans put up for approval, the nodes worked in auto mode, its state, when it started, who started it and changed it last, and why reef's injector last stepped aside between its nodes |
| `DecisionRow` | (project, `plan/id`) | number, padded | a `version`, and the decision as JSON: its call, session, where and when it was asked and answered, what it asked, what came of it, and whose session asked it |
| `UserRow` | the constant `"users"` | name | a `version`, and the user as JSON: their password's argon2id hash, whether they are an admin, when they were added and by whom, and every preference they set (C136), none for a row kept before |
| `TokenRow` | the constant `"tokens"` | the token's SHA-256 | a `version`, and what it signs in as JSON: its user, kind, label, and when it was issued and expires |
| `RemoteRow` | the constant `"remotes"` | the project's name | a `version`, and the remote as JSON: its URL, branch, clone's path and the commit last fetched, and each other branch a plan follows with its commit last fetched |
| `EditRow` | (project, subject: `node/<plan>/<id>`, `page/<plan>/<path>`, `note/<plan>/<name>` (the plan empty for a project's page or note, and the user's name, under the empty project, for a user's own), `plan/<plan>`, `queue`, `project` or `loops`; or the empty project's `users`, which keeps each act on a user, each project or plan removed and each preference set for everyone) | `u64::MAX` less the edit's stamp, padded, then the store's random number | the edit or act as JSON: who made it, when, the version it left and what it changed |
| `PlanBranchRow` | project | plan name | a `version`, and what the plan follows as JSON: its branch, or none for its project's own |
| `ActivityRow` | (project, plan), or a `NoteRow`'s pair for a project's or a user's own notes, a project's own pages' beside them | the write's `EditRow` key | one write to the plan's nodes, pages or notes as JSON: who made it, when, whether it wrote the whole plan, the nodes, pages and notes it touched, and the nodes it took to done |
| `PlanDocsRow` | project | plan name | a `version`, and the docs the plan names as JSON: a folder or a summary, or none for its root node and pages |
| `AttachmentRow` | (project, `plan/id`) | name | a `version`, and the attachment as JSON: its kind, size, SHA-256, the path of its object, who attached it and when |
| `TestRunRow` | (project, `plan/id`) | the run's id | a test run that ended on the node as JSON, as a listing gives it: its command, host, checkout, times, state, binaries, and each failure's name without its output (C108) |
| `TestCommandRow` | project | the command as a JSON array | the command's last finished run as JSON, as a listing gives it, which a later run of it is estimated from (C108) |
| `TestResultRow` | (project, `plan/id`) | the test's last path segment, package, target and name, tab-separated | a test's last result on the node as JSON: its package, target and name, how it ended, and the run that told it and when (C108) |
| `EveryonePreferencesRow` | project | plan name, or empty for the project's every plan | a `version`, and every preference an admin set for everyone working the project or the plan as JSON, each with who set it and when (C151) |
| `NoteRow` | (project, plan), the plan empty for the project's own notes, and the project empty and the plan the user's name for a user's own | the note's name | a `version`, and the note as JSON: its name, type, description, links, whether it is promoted, and its body (C167, C168) |
```

```diff
(the item's text is the same on both sides)
```

Other items changed in the file: ["+PromotionRow", "~Reef", "~tests", "~tests::SCHEMA_ID", "~tests::TABLES"]

## t114@65fd778 (F-more, F)

- section: `docs/src/internals/api.md#the-json-api`
- item: `central/reef-service/src/auth.rs::Caller` (struct)
- commit: `65fd778` Require sign-in on every central reef, and give each server its first admin (C128)

```markdown
  plans, and reaches every plan, as a `project-removed` does. A `plan-removed` is the plan's own
  change, so it reaches that plan's followers and the project's.
- **One layer signs callers in.** `api::serve` wraps the router in `auth::guard`, as reef-app
  wraps its whole router. It reads a token from `Authorization: Bearer`, else the `reef_sign_in`
  cookie, and hands each route its `Caller`. Everything but signing in, saying who is calling,
  the users' routes, the client's and the app's static files needs a user, on loopback too: a
  page a browser opens is sent to `/sign-in?next=…`, and anything else is answered 401 with
  `WWW-Authenticate: Bearer`. A change stream opened with a token ends once the token signs
  nobody in: revoked, expired, or its user removed or given a new password by an admin.
- **Every answer names the client it hands out.** While the service has a `reef` to hand its
  users (`served::Served`), every answer the router gives carries `reef-client: <commit>
  <committed>`, the build's commit and that commit's time in seconds since the epoch, so a
  client sees a newer build on whatever it calls next. The service finds it once, as it opens:
  `[client] reef`, else `bin/reef` two directories up from its own binary, which is a reefadm
  release's. It asks the binary `version --json` with a 10 s timeout, and serves it only if it
  is stamped. Its two routes answer without a token, so a machine fetches `reef` before it can
```

```diff
(the item's text is the same on both sides)
```

Other items changed in the file: ["~check", "~judge", "~tests", "~tests::the_guard_judges_by_path_and_accept"]

## t102@75dcad0 (F-more, F)

- section: `design/store.md#design-choices-14`
- item: `crates/reef-api/src/history.rs::Edited` (enum)
- commit: `75dcad0` Page a history past its newest 200 edits (C88)

```markdown
- **Writes take the plan's write lock.** A removal is refused while the node's text or evidence
  names the attachment, which a put of the node changes under the same lock. A put needs the
  node in the plan's current revision. A removed node keeps its attachments, as it keeps its
  work record.
- **Kept in the node's history,** as `Edited::Attached` and `Edited::Detached`, with no version,
  since an attachment leaves the node's spec as it was. Each is a change,
  `attachments-changed`, to the node's plan.
- **A move copies the rows alone.** The objects are named by the rows, so the rows move to the
  other plan's keys and the bytes stay where they are.
- **An inline pool.** The in-process pool binds the bucket to a pool of one copy and no devices,
  `inline: 8MiB`, so each object is a row of the bucket's own tables, logged and archived with
  the rest. An external node binds it in its `shoal.yml`, without which shoal won't start;
  `reef-shoal` checks for it first.
- **Joined the schema last.** The table and the bucket were appended after every other field, so
  no table's fingerprint moved and an existing data directory opens: C133's binary read back a
  copy of one the release before it wrote, and attached a cast there.
```

```diff
(the item's text is the same on both sides)
```

Other items changed in the file: ["+HistoryPage", "+HistoryQuery", "+HistoryQuery::older", "+HistoryQuery::page_size", "+impl HistoryQuery", "~tests", "+tests::pages_name_their_cursor_only_when_older_edits_remain"]

## t178@0d877dd (F-more, F)

- section: `docs/src/internals/api.md#the-json-api`
- item: `crates/reef-api/src/project.rs::NewPlan` (struct)
- commit: `0d877dd` Name who registered, looped, attached and managed users (C89)

```markdown
| `GET /api/v1/find-project?dir=&remote=` | the `Project` a directory belongs to, or one of its checkout's remotes was registered by, or 404 |
| `POST /api/v1/projects/{project}/fetch` | `Fetched`: 200 whether its branches moved or not, each other branch a plan follows saying what came of its own fetch, 422 for a local project, or 502 if its registered branch can't be fetched |
| `GET /api/v1/projects/{project}/branches` | the branches its repo has: a remote's as `git ls-remote --heads` lists them now, a local repo's as it keeps them |
| `GET /api/v1/projects/{project}/plans` | every `PlanInfo`, each with its `registered`, as a project |
| `POST /api/v1/projects/{project}/plans` `NewPlan` | `AddedPlan`: 201, or 200 if it was listed |
| `GET /api/v1/projects/{project}/plan-summaries` | every `PlanSummary`, in its listing's order: the plan's `PlanInfo`, the commit its docs are read at, its nodes by status with its groups left out, its last update, its nodes done in the last 24 hours, each node in progress with who started its work, its live sessions and runs, its state (`testing`, `sessions` or `no-sessions`) and whether it is `active` |
| `GET …/plans/{plan}` | its `PlanInfo`, naming the revision readers load and the branch it follows |
| `DELETE …/plans/{plan}` | `PlanRemoved`: 200 with how many nodes it had, 404 if its project lists no plan of the name, 409 if a loop over every plan of the project holds one of its nodes, naming its pane and the node, 401 or 403 unless an admin asks (C164) |
| `PUT …/plans/{plan}/branch` `PlanBranch` | `Branched`: 200 if it follows the branch now, its `promotion` saying what a change onto the project's own branch promoted and listed (C174), or 422 if the repo has no such branch or the plan's links would break there |
| `GET …/plans/{plan}/nodes` | its `Listing` |
| `POST …/plans/{plan}/nodes` `Puts` | `Checked`: 200, 409 if stale, 422 if it would add a problem |
| `GET …/plans/{plan}/nodes/{id}` | the `StoredNode` |
| `POST …/plans/{plan}/move` `MoveNodes` | `Moved`: 200 if they moved to the plan named, everything of theirs with them, 404 if one isn't in the plan, 409 if the other plan has its id or a loop holds it, 422 if either plan would gain a problem |
| `GET …/plans/{plan}/nodes/{id}/history?older=&limit=` | a `HistoryPage` of the node's `Logged` edits, newest first, a node removed included |
| `PUT …/plans/{plan}/revision` `PlanWrite` | `Rewrite`: 200, or 422 if it would add a problem |
| `GET …/plans/{plan}/payload` | the viewer's `Payload` |
```

```diff
(the item's text is the same on both sides)
```

Other items changed in the file: ["~PlanInfo", "~Project", "+Registered", "~tests", "~tests::a_remote_project_names_its_url_branch_and_commit", "~tests::added_project_is_externally_tagged_in_kebab_case", "~tests::plan_info_names_its_plan_in_full"]

## t454@a456901 (F-more, F)

- section: `docs/src/internals/store.md#the-store`
- item: `central/reef-service/src/store/history.rs::Store::node_history` (fn, watches the body)
- commit: `a456901` Notes that may be stale (C177)

```markdown
  the number after the plan's last, through restarts. A thread's first comment holds its target
  and state, and a mark writes it again by version; a reply is a row of its own. Where a line's
  thread was followed to sits on that row too, which a capture's follow writes by version, and
  so does each revision linked to it as one that answered it, which a resolve writes.
- **Each node's, page's and queue's edits are a row each** (`Store::node_history`), in a
  partition of the subject's own, keyed newest first, so a read with a limit takes the newest.
  A page of it reads one row past its limit, to know whether an older one is kept, and names its
  last row's key as the cursor onto the next page, which reads past that key in the partition;
  keys are unique, so no page skips or repeats an edit. A start keeps an entry in its node's
  history too, under the project's work lock, since its work record keeps only the latest.
  So do acts with no history of their own (C89): a project's registration (`project`) and a
  plan's listing (`plan/<plan>`), joined into the listings a person reads, never the service's
  own reads; each loop act that changed something (`loops`), under the loops' lock, a stop's
  entry naming what it let go of, since its row is gone; and each act on a user (`users`, under
  the empty project).
  A write's entries are kept once it has landed, under its lock, with one stamp from the store's
```

```diff
(the item's text is the same on both sides)
```

Other items changed in the file: ["~note_edits", "~tests", "~tests::note_edits_say_what_changed"]

## t46@4503bd5 (F-more, F)

- section: `design/architecture.md#design-choices-5`
- item: `central/reef-service/src/auth.rs::Peer` (struct)
- commit: `4503bd5` Fetched on a push (C78)

```markdown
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
```

```diff
(the item's text is the same on both sides)
```

Other items changed in the file: ["~is_open", "~tests", "~tests::the_guard_judges_by_path_and_accept"]

## t426@05ad051 (F-more, F)

- section: `docs/src/internals/store.md#the-store`
- item: `central/reef-service/src/client.rs::ShoalBackend` (struct)
- commit: `05ad051` Attach screenshots and casts to a node (C133)

```markdown
# The store

`Store<B: Backend>` reads and writes plans, their nodes and their pages by version. Its logic (each plan's lock,
the versions, the full-key checks) is written once, over a backend that only reads rows and makes
conditional writes the way shoal does: `ShoalBackend`, or `MemoryBackend`, its in-memory twin,
which needs no shoal and builds on stable. `tests/store.rs` runs every case against both, so shoal
is the twin's oracle.

With `embedded`, it runs every case on a three-node cluster as well (C52), each case on a fresh
cluster of its own. Those cases are ignored unless asked for, since the 107 take about two and a
half minutes:

```sh
reef test -p reef-service --features embedded --test store -- --include-ignored cluster::
reef test -p reef-service --features embedded --test store -- --include-ignored a_cluster_serves_with_a_node_down
```
```

```diff
(the item's text is the same on both sides)
```

Other items changed in the file: ["+<ShoalBackend as Backend>::attachments", "+<ShoalBackend as Backend>::delete_attachment", "+<ShoalBackend as Backend>::delete_object", "~<ShoalBackend as Backend>::delete_rows", "+<ShoalBackend as Backend>::get_object", "+<ShoalBackend as Backend>::put_object", "+<ShoalBackend as Backend>::write_attachment", "~impl Backend for ShoalBackend"]

## t365@2b056b1 (F-more, F)

- section: `docs/src/internals/schema.md#the-schema`
- item: `central/reef-service/src/schema.rs::QueueRow` (struct)
- commit: `2b056b1` Promoted on merge (C174)

```markdown
| `ProjectRow` | the constant `"projects"` | name | the repo's path |
| `PlanRow` | project | plan name | `current`, `pending` and `retired` revisions, the pages' `pages_current` and `pages_retired`, and a `version` |
| `NodeRow` | (project, plan, revision) | id | a `version`, status, group, written order, the spec as JSON, the body |
| `PageRow` | (project, plan, revision), or (project, the empty plan, 0) for a project's own pages (C169) | path | a `version`, and the page's markdown |
| `QueueRow` | project | rank | the plan and id of the node queued, and the `seq` it was written at |
| `WorkRow` | project | `plan/id` | a `version`, and the node's work record as JSON: its worktree, branch, base branch, start, start tree, fork and pin, who started it, and each capture's SHAs and who sent it |
| `RevisionRow` | (project, `plan/id`) | number, padded | a `version`, and the revision as JSON: its SHAs, conflicts, files without their hunks, and who sent its capture |
| `RevisionFileRow` | (project, `plan/id`, number) | path | the file's diff as JSON, its hunks and lines |
| `CommentRow` | (project, plan) | number, padded | a `version`, and the comment as JSON: its node, time, author and body, and a thread's target, trail, state, resolutions and marks, a reply's thread, or a review's state and who marked it |
| `LoopRow` | the constant `"loops"` | the pane's key | a `version`, and the loop as JSON: its project, plan, session, node, the node it acted on, the plans put up for approval, the nodes worked in auto mode, its state, when it started, who started it and changed it last, and why reef's injector last stepped aside between its nodes |
| `DecisionRow` | (project, `plan/id`) | number, padded | a `version`, and the decision as JSON: its call, session, where and when it was asked and answered, what it asked, what came of it, and whose session asked it |
| `UserRow` | the constant `"users"` | name | a `version`, and the user as JSON: their password's argon2id hash, whether they are an admin, when they were added and by whom, and every preference they set (C136), none for a row kept before |
| `TokenRow` | the constant `"tokens"` | the token's SHA-256 | a `version`, and what it signs in as JSON: its user, kind, label, and when it was issued and expires |
| `RemoteRow` | the constant `"remotes"` | the project's name | a `version`, and the remote as JSON: its URL, branch, clone's path and the commit last fetched, and each other branch a plan follows with its commit last fetched |
| `EditRow` | (project, subject: `node/<plan>/<id>`, `page/<plan>/<path>`, `note/<plan>/<name>` (the plan empty for a project's page or note, and the user's name, under the empty project, for a user's own), `plan/<plan>`, `queue`, `project` or `loops`; or the empty project's `users`, which keeps each act on a user, each project or plan removed and each preference set for everyone) | `u64::MAX` less the edit's stamp, padded, then the store's random number | the edit or act as JSON: who made it, when, the version it left and what it changed |
| `PlanBranchRow` | project | plan name | a `version`, and what the plan follows as JSON: its branch, or none for its project's own |
```

```diff
(the item's text is the same on both sides)
```

Other items changed in the file: ["+PromotionRow", "~Reef", "~tests", "~tests::SCHEMA_ID", "~tests::TABLES"]

## t199@bf012aa (S-kept, S)

- section: `docs/src/internals/api.md#the-json-api`
- item: `crates/reef-api/src/test_run.rs::OpenRun` (struct)
- commit: `bf012aa` Keep finished test runs with their node (C108)

```markdown
| `GET /api/v1/loops` | every `Loop`, by pane |
| `POST /api/v1/loops` `EditLoop` | `LoopEdited`: 200 if written, 409 if the pane's loop feeds another project or plan or another loop holds the node, 422 if the pane has no loop or the node isn't the loop's or in its plan |
| `GET /api/v1/projects/{project}/loops` | every `Loop` feeding the project, by pane, each naming who started it and changed it last |
| `GET /api/v1/projects/{project}/loops/history?older=&limit=` | a `HistoryPage` of the acts on its loops and sessions, newest first |
| `POST /api/v1/test-runs` `OpenRun` | the `TestRun` opened, 400 for an id a path can't hold or a node with no plan or not in it, 404 if the project or plan isn't there |
| `GET /api/v1/test-runs/{run}` | the `TestRun`, each failure with its output, or 404 |
| `POST /api/v1/test-runs/{run}` `RunReport` | the `TestRun` as reported, or 404 if the service doesn't hold it, so its client opens it again |
| `GET /api/v1/projects/{project}/test-runs` | every `TestRun` it keeps, newest first, each failure's output left out |
| `GET /api/v1/changes?project=&plan=` | server-sent events, one a `Change` |
| `POST /api/v1/tokens` `SignIn` | `IssuedToken`: 201, 401 if no user has that name and password, the same words for either, or 429 with `Retry-After` if too many failed lately |
| `GET /api/v1/tokens?user=` | every `TokenInfo` of the caller's, the one it sent marked `current`, or of the user an admin names; 401 or 403 otherwise |
| `DELETE /api/v1/tokens/current` | `SignedOut`: the token the caller sent revoked, or 401 if it sent none |
| `DELETE /api/v1/tokens/{id}` | `SignedOut`: the token revoked, or 404 unless it is the caller's, or any to an admin |
| `GET /api/v1/me` | `Me`: the user the caller's token signs in, and whether sign-in is required |
| `GET /api/v1/users` | every `User` to an admin, each naming who added them, none while there are none, 401 or 403 to anyone else |
| `GET /api/v1/notes` | the caller's own notes, which they read under every plan: a `NoteListing`; 401 unless signed in (C168) |
```

```diff
     /// The failures it holds, empty on its first open
     #[serde(default, skip_serializing_if = "Vec::is_empty")]
     pub failures: Vec<FailedTest>,
+    /// The tests that ended, every one it holds, empty on its first open
+    #[serde(default, skip_serializing_if = "Vec::is_empty")]
+    pub ended: Vec<EndedTest>,
 }
```

## t249@09fe536 (S-kept, S)

- section: `docs/src/internals/knowledge.md#grep`
- item: `crates/reef-api/src/grep.rs::GrepQuery` (struct)
- commit: `09fe536` One search field (C182)

```markdown
## Grep

`Service::grep` takes what `Service::search` takes, with a `GrepQuery` for its query, and answers
a `GrepMatches`: each document with a matched line, in order, and how many lines matched in all
(C172). `reef grep`, the MCP tool and the two routes all run it
([Searching](../central/using/search.md#grep)).

- **Checked, then compiled** (`index::grep::matcher`). `GrepQuery::checked` refuses an empty
  pattern, more than 20 lines of context, a limit outside 1 to 1,000, and the filters a search
  refuses. The pattern is then compiled by the `regex` crate, escaped for `-F`, with `-i` as
  case-insensitivity. It is compiled as written first, so regex's error shows the asker's own
  pattern with a caret under its fault, and only then wrapped for `-w` as
  `\b{start-half}(?:…)\b{end-half}`, the half word boundaries ripgrep 14 on uses. Either refusal
  is a `BadSearch`, a 400.
- **What was written, line by line** (`index::grep::written`). A node's title, description and
  body, and a note's name, description and body, are read in turn, numbered from 1. A section
```

```diff
     /// The one status a matched node may have written; an unwritten one is to do
     #[serde(default, skip_serializing_if = "Option::is_none")]
     pub status: Option<Status>,
+    /// The one kind of document a matched one may be: a node, a doc's section or design choice,
+    /// a note, or a session's decision
+    #[serde(default, rename = "in", skip_serializing_if = "Option::is_none")]
+    pub within: Option<Within>,
     /// How many matching lines to return at most, from 1 to [`GREP_MAX`], else [`GREP_LIMIT`]
     #[serde(default, skip_serializing_if = "Option::is_none")]
     pub limit: Option<usize>,
```

## t151@23da61f (S-kept, S)

- section: `docs/src/internals/api.md#the-json-api`
- item: `crates/reef-api/src/loops.rs::Loop` (struct)
- commit: `23da61f` Plan every node the loop takes in plan mode (C134)

```markdown
| `GET …/plans/{plan}/comments/{n}` | the `Thread`, or 404 |
| `POST …/plans/{plan}/comments/{n}/replies` `NewReply` | `Commented`: 200, or 422 if no thread starts at `n` |
| `PUT …/plans/{plan}/comments/{n}/state` `MarkThread` | `Marked`: 200, 409 if stale, 422 if no thread starts at `n` |
| `POST …/plans/{plan}/comments/{n}/resolution` `ResolveThread` | `Resolved`: 200, 409 if stale, 422 if no thread starts at `n` or the project has no such revision |
| `GET /api/v1/loops` | every `Loop`, by pane |
| `POST /api/v1/loops` `EditLoop` | `LoopEdited`: 200 if written, 409 if the pane's loop feeds another project or plan or another loop holds the node, 422 if the pane has no loop or the node isn't the loop's or in its plan |
| `GET /api/v1/projects/{project}/loops` | every `Loop` feeding the project, by pane, each naming who started it and changed it last |
| `GET /api/v1/projects/{project}/loops/history?older=&limit=` | a `HistoryPage` of the acts on its loops and sessions, newest first |
| `POST /api/v1/test-runs` `OpenRun` | the `TestRun` opened, 400 for an id a path can't hold or a node with no plan or not in it, 404 if the project or plan isn't there |
| `GET /api/v1/test-runs/{run}` | the `TestRun`, each failure with its output, or 404 |
| `POST /api/v1/test-runs/{run}` `RunReport` | the `TestRun` as reported, or 404 if the service doesn't hold it, so its client opens it again |
| `GET /api/v1/projects/{project}/test-runs` | every `TestRun` it keeps, newest first, each failure's output left out |
| `GET /api/v1/changes?project=&plan=` | server-sent events, one a `Change` |
| `POST /api/v1/tokens` `SignIn` | `IssuedToken`: 201, 401 if no user has that name and password, the same words for either, or 429 with `Retry-After` if too many failed lately |
| `GET /api/v1/tokens?user=` | every `TokenInfo` of the caller's, the one it sent marked `current`, or of the user an admin names; 401 or 403 otherwise |
| `DELETE /api/v1/tokens/current` | `SignedOut`: the token the caller sent revoked, or 401 if it sent none |
```

```diff
     /// acted on as well.
     #[serde(default, skip_serializing_if = "Option::is_none")]
     pub acted: Option<NodeName>,
+    /// The nodes of its group whose plans were put up for the user's approval, or `None` from
+    /// a service that keeps no such marks, which holds no work back for want of one
+    ///
+    /// Every hold empties it, a round's included, so each node and each round is planned again.
+    #[serde(default, skip_serializing_if = "Option::is_none")]
+    pub planned: Option<Vec<NodeName>>,
     /// Whether it takes the next node once this one is done
     pub state: LoopState,
     /// Bumped by every write of it
```

## t151@d0bbe6e (S-kept, S)

- section: `docs/src/internals/api.md#the-json-api`
- item: `crates/reef-api/src/loops.rs::Loop` (struct)
- commit: `d0bbe6e` A background task left running no longer holds up the loop (C155)

```markdown
| `GET …/plans/{plan}/comments/{n}` | the `Thread`, or 404 |
| `POST …/plans/{plan}/comments/{n}/replies` `NewReply` | `Commented`: 200, or 422 if no thread starts at `n` |
| `PUT …/plans/{plan}/comments/{n}/state` `MarkThread` | `Marked`: 200, 409 if stale, 422 if no thread starts at `n` |
| `POST …/plans/{plan}/comments/{n}/resolution` `ResolveThread` | `Resolved`: 200, 409 if stale, 422 if no thread starts at `n` or the project has no such revision |
| `GET /api/v1/loops` | every `Loop`, by pane |
| `POST /api/v1/loops` `EditLoop` | `LoopEdited`: 200 if written, 409 if the pane's loop feeds another project or plan or another loop holds the node, 422 if the pane has no loop or the node isn't the loop's or in its plan |
| `GET /api/v1/projects/{project}/loops` | every `Loop` feeding the project, by pane, each naming who started it and changed it last |
| `GET /api/v1/projects/{project}/loops/history?older=&limit=` | a `HistoryPage` of the acts on its loops and sessions, newest first |
| `POST /api/v1/test-runs` `OpenRun` | the `TestRun` opened, 400 for an id a path can't hold or a node with no plan or not in it, 404 if the project or plan isn't there |
| `GET /api/v1/test-runs/{run}` | the `TestRun`, each failure with its output, or 404 |
| `POST /api/v1/test-runs/{run}` `RunReport` | the `TestRun` as reported, or 404 if the service doesn't hold it, so its client opens it again |
| `GET /api/v1/projects/{project}/test-runs` | every `TestRun` it keeps, newest first, each failure's output left out |
| `GET /api/v1/changes?project=&plan=` | server-sent events, one a `Change` |
| `POST /api/v1/tokens` `SignIn` | `IssuedToken`: 201, 401 if no user has that name and password, the same words for either, or 429 with `Retry-After` if too many failed lately |
| `GET /api/v1/tokens?user=` | every `TokenInfo` of the caller's, the one it sent marked `current`, or of the user an admin names; 401 or 403 otherwise |
| `DELETE /api/v1/tokens/current` | `SignedOut`: the token the caller sent revoked, or 401 if it sent none |
```

```diff
     /// Who made its latest change, a node's end it acted on aside
     #[serde(default, skip_serializing_if = "Author::is_unknown")]
     pub changed_by: Author,
+    /// Why reef's injector stepped aside between its nodes, leaving the next to the user's
+    /// `/clear` and `next`, or `! reef start`, if it did since the loop last moved
+    ///
+    /// A start, a clear's new session, a hold and a node's end acted on each clear it.
+    #[serde(default, skip_serializing_if = "Option::is_none")]
+    pub aside: Option<Aside>,
 }
```

## t128@6db3f5e (S-kept, S)

- section: `docs/src/internals/api.md#the-json-api`
- item: `crates/reef-api/src/change.rs::Change` (enum)
- commit: `6db3f5e` Follow a comment's line through a node's later revisions

```markdown
| `POST /api/v1/test-runs` `OpenRun` | the `TestRun` opened, 400 for an id a path can't hold or a node with no plan or not in it, 404 if the project or plan isn't there |
| `GET /api/v1/test-runs/{run}` | the `TestRun`, each failure with its output, or 404 |
| `POST /api/v1/test-runs/{run}` `RunReport` | the `TestRun` as reported, or 404 if the service doesn't hold it, so its client opens it again |
| `GET /api/v1/projects/{project}/test-runs` | every `TestRun` it keeps, newest first, each failure's output left out |
| `GET /api/v1/changes?project=&plan=` | server-sent events, one a `Change` |
| `POST /api/v1/tokens` `SignIn` | `IssuedToken`: 201, 401 if no user has that name and password, the same words for either, or 429 with `Retry-After` if too many failed lately |
| `GET /api/v1/tokens?user=` | every `TokenInfo` of the caller's, the one it sent marked `current`, or of the user an admin names; 401 or 403 otherwise |
| `DELETE /api/v1/tokens/current` | `SignedOut`: the token the caller sent revoked, or 401 if it sent none |
| `DELETE /api/v1/tokens/{id}` | `SignedOut`: the token revoked, or 404 unless it is the caller's, or any to an admin |
| `GET /api/v1/me` | `Me`: the user the caller's token signs in, and whether sign-in is required |
| `GET /api/v1/users` | every `User` to an admin, each naming who added them, none while there are none, 401 or 403 to anyone else |
| `GET /api/v1/notes` | the caller's own notes, which they read under every plan: a `NoteListing`; 401 unless signed in (C168) |
| `POST /api/v1/notes` `NoteEdit` | `NoteEdited`: 200, 409 if stale, 422 if it would add a problem, 400 for a name that isn't kebab-case, 401 unless signed in |
| `PATCH /api/v1/notes` `NoteEdits` | `NotesEdited`, a batch of the caller's own: 200, 409 if any is stale, 422 if it would add a problem, 400 for a note named twice, 401 unless signed in (C176) |
| `GET /api/v1/notes/{name}` | the caller's own `StoredNote`, or 404; 401 unless signed in |
| `GET /api/v1/notes/{name}/history?older=&limit=` | a `HistoryPage` of the note's edits, newest first; 401 unless signed in |
```

```diff
         /// The version it is now at
         version: u64,
     },
+    /// A capture followed the threads on its node's lines to the node's latest revision
+    ThreadsFollowed {
+        /// The node they are on
+        node: NodeName,
+        /// The revision they were followed to
+        revision: u32,
+        /// Each thread it wrote, by number
+        threads: Vec<FollowedThread>,
+    },
     /// The stream fell behind and dropped changes, so a client should read again
     Missed {
         /// How many changes were dropped
```

## t481@86d291e (S-kept, S)

- section: `note:boxed-stream-futures`
- item: `central/reef-service/src/service.rs::Service` (struct)
- commit: `86d291e` Sign users in, and guard the app and the JSON API with one layer

```markdown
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
```

```diff
     changes: Mutex<Option<broadcast::Sender<Change>>>,
     /// The sessions of runners the user started, kept in memory
     sessions: sessions::Sessions,
+    /// Whether every caller must sign in
+    requires_sign_in: bool,
+    /// The tokens looked up lately, trusted for a minute
+    tokens: users::Tokens,
+    /// Held to hash or check a password, so only a few run at once
+    hashing: tokio::sync::Semaphore,
 }
```

## t326@f3b0924 (S-kept, S)

- section: `docs/src/internals/knowledge.md#the-knowledge-index`
- item: `central/reef-service/src/service.rs::Service` (struct)
- commit: `f3b0924` Run a loop's sessions headless from `reef loop run`, shown and answered in the app

```markdown
# The knowledge index

Shoal can't search text, and reef reads it by known partitions only, so each project's
knowledge is searched through an index the service keeps in memory (C170): `reef_service::index`,
held by `Service` and searched by `Service::search`. Its design is reef's own page
`design/knowledge.md#the-index`, and X7's spike (`spikes/x7-search`) chose its engine.

- **A document for each thing a hit should open** (`index::documents`):

  | Document | Link | Title | Description | Body |
  |---|---|---|---|---|
  | A node | `node:C170` | its id and title | its why, what and details | its body, criteria and own design choices |
  | A page section, a heading each | `design/store.md#ranks` | the heading | the headings above it | its text, to the next heading |
  | A page's text before its first heading | `design/store.md` | the path | | that text |
  | A *Design choices* bullet | `design/knowledge.md#design-choices-5:2` | its bold lead | the headings above its section | the bullet |
  | A session decision | `node:C70#decision-1` | a plan's first heading, or its questions | what came of it | the plan, or the questions and their choices |
```

```diff
     /// Where each applied write is sent, for every subscriber to the change stream, until the
     /// stream is ended
     changes: Mutex<Option<broadcast::Sender<Change>>>,
+    /// The sessions of runners the user started, kept in memory
+    sessions: sessions::Sessions,
 }
```

## t128@06aedf5 (S-kept, S)

- section: `docs/src/internals/api.md#the-json-api`
- item: `crates/reef-api/src/change.rs::Change` (enum)
- commit: `06aedf5` Keep test runs in central reef as their client reports them (C102)

```markdown
| `POST /api/v1/test-runs` `OpenRun` | the `TestRun` opened, 400 for an id a path can't hold or a node with no plan or not in it, 404 if the project or plan isn't there |
| `GET /api/v1/test-runs/{run}` | the `TestRun`, each failure with its output, or 404 |
| `POST /api/v1/test-runs/{run}` `RunReport` | the `TestRun` as reported, or 404 if the service doesn't hold it, so its client opens it again |
| `GET /api/v1/projects/{project}/test-runs` | every `TestRun` it keeps, newest first, each failure's output left out |
| `GET /api/v1/changes?project=&plan=` | server-sent events, one a `Change` |
| `POST /api/v1/tokens` `SignIn` | `IssuedToken`: 201, 401 if no user has that name and password, the same words for either, or 429 with `Retry-After` if too many failed lately |
| `GET /api/v1/tokens?user=` | every `TokenInfo` of the caller's, the one it sent marked `current`, or of the user an admin names; 401 or 403 otherwise |
| `DELETE /api/v1/tokens/current` | `SignedOut`: the token the caller sent revoked, or 401 if it sent none |
| `DELETE /api/v1/tokens/{id}` | `SignedOut`: the token revoked, or 404 unless it is the caller's, or any to an admin |
| `GET /api/v1/me` | `Me`: the user the caller's token signs in, and whether sign-in is required |
| `GET /api/v1/users` | every `User` to an admin, each naming who added them, none while there are none, 401 or 403 to anyone else |
| `GET /api/v1/notes` | the caller's own notes, which they read under every plan: a `NoteListing`; 401 unless signed in (C168) |
| `POST /api/v1/notes` `NoteEdit` | `NoteEdited`: 200, 409 if stale, 422 if it would add a problem, 400 for a name that isn't kebab-case, 401 unless signed in |
| `PATCH /api/v1/notes` `NoteEdits` | `NotesEdited`, a batch of the caller's own: 200, 409 if any is stale, 422 if it would add a problem, 400 for a note named twice, 401 unless signed in (C176) |
| `GET /api/v1/notes/{name}` | the caller's own `StoredNote`, or 404; 401 unless signed in |
| `GET /api/v1/notes/{name}/history?older=&limit=` | a `HistoryPage` of the note's edits, newest first; 401 unless signed in |
```

```diff
         /// The session's id
         session: String,
     },
+    /// A test run was opened, or opened again, or its client reported
+    TestRunChanged {
+        /// The project whose tests it runs
+        project: String,
+        /// The run's id
+        run: String,
+        /// The plan of the node its checkout is on, or `None` for a run on no node, which every
+        /// plan of the project hears of
+        #[serde(default, skip_serializing_if = "Option::is_none")]
+        plan: Option<PlanName>,
+    },
     /// The stream fell behind and dropped changes, so a client should read again
     Missed {
         /// How many changes were dropped
```

## t182@0d877dd (S-kept, S)

- section: `docs/src/internals/api.md#the-json-api`
- item: `crates/reef-api/src/project.rs::PlanInfo` (struct)
- commit: `0d877dd` Name who registered, looped, attached and managed users (C89)

```markdown
| `DELETE /api/v1/projects/{project}` | `ProjectRemoved`: 200 with its plans, how many nodes they had, its URL and the clone deleted, 404 if no project has the name, 401 or 403 unless an admin asks (C79) |
| `GET /api/v1/find-project?dir=&remote=` | the `Project` a directory belongs to, or one of its checkout's remotes was registered by, or 404 |
| `POST /api/v1/projects/{project}/fetch` | `Fetched`: 200 whether its branches moved or not, each other branch a plan follows saying what came of its own fetch, 422 for a local project, or 502 if its registered branch can't be fetched |
| `GET /api/v1/projects/{project}/branches` | the branches its repo has: a remote's as `git ls-remote --heads` lists them now, a local repo's as it keeps them |
| `GET /api/v1/projects/{project}/plans` | every `PlanInfo`, each with its `registered`, as a project |
| `POST /api/v1/projects/{project}/plans` `NewPlan` | `AddedPlan`: 201, or 200 if it was listed |
| `GET /api/v1/projects/{project}/plan-summaries` | every `PlanSummary`, in its listing's order: the plan's `PlanInfo`, the commit its docs are read at, its nodes by status with its groups left out, its last update, its nodes done in the last 24 hours, each node in progress with who started its work, its live sessions and runs, its state (`testing`, `sessions` or `no-sessions`) and whether it is `active` |
| `GET …/plans/{plan}` | its `PlanInfo`, naming the revision readers load and the branch it follows |
| `DELETE …/plans/{plan}` | `PlanRemoved`: 200 with how many nodes it had, 404 if its project lists no plan of the name, 409 if a loop over every plan of the project holds one of its nodes, naming its pane and the node, 401 or 403 unless an admin asks (C164) |
| `PUT …/plans/{plan}/branch` `PlanBranch` | `Branched`: 200 if it follows the branch now, its `promotion` saying what a change onto the project's own branch promoted and listed (C174), or 422 if the repo has no such branch or the plan's links would break there |
| `GET …/plans/{plan}/nodes` | its `Listing` |
| `POST …/plans/{plan}/nodes` `Puts` | `Checked`: 200, 409 if stale, 422 if it would add a problem |
| `GET …/plans/{plan}/nodes/{id}` | the `StoredNode` |
| `POST …/plans/{plan}/move` `MoveNodes` | `Moved`: 200 if they moved to the plan named, everything of theirs with them, 404 if one isn't in the plan, 409 if the other plan has its id or a loop holds it, 422 if either plan would gain a problem |
| `GET …/plans/{plan}/nodes/{id}/history?older=&limit=` | a `HistoryPage` of the node's `Logged` edits, newest first, a node removed included |
| `PUT …/plans/{plan}/revision` `PlanWrite` | `Rewrite`: 200, or 422 if it would add a problem |
```

```diff
     pub name: PlanName,
     /// The revision readers load
     pub revision: u64,
+    /// When it was listed and by whom, where its history says, and a listing reads it
+    #[serde(default, skip_serializing_if = "Option::is_none")]
+    pub registered: Option<Registered>,
 }
```

## t96@e72e917 (S-kept, S)

- section: `design/store.md#design-choices-10`
- item: `central/reef-service/src/schema.rs::PlanRow` (struct)
- commit: `e72e917` Keep a plan's design pages with it, over its repo's files

```markdown
### Design choices

- **A table of its own, not a field of `PlanRow`.** `PlanRow` has no JSON field, so a branch in
  it would change the row and need a fresh data directory. A plan with no row follows its
  project's own branch, as every plan did before.
- **A change is judged under the plan's write lock.** The store hands the caller's check the
  plan as it stands and both branches, and writes the row only if the plan's docs at the new
  branch add no problem. The row is written `if_absent` for a plan with none, else over the
  version read.
- **Every checked write reads the branch under the same lock.** A put, a whole-plan write and a
  page edit each read the plan's branch row inside the lock their check runs under, so none is
  judged at a branch a change replaced meanwhile.
- **Kept in the plan's history**, under `plan/<plan>`, as an `Edited::Branched` naming both
  sides.
- **The branches it followed before are kept with it** ([C97](../milestones/m11.md)), the latest last, so a
  checkout still on one picks the plan and is told where it went. `--merged` reads where the
```

```diff
+/// A plan, listed in its project's partition, and the pointers to its current revisions
-/// A plan, listed in its project's partition, and the pointer to its current revision
 ///
 /// A bulk write names its new revision in `pending` before writing any of its rows, and names
+/// the revision it replaced in `retired` when it makes its own current. One that carries pages
+/// writes them under the same revision, and names the pages' revision it replaced in
+/// `pages_retired`. Whatever a write killed midway leaves behind is named here, so the next write
+/// can prune it without a scan.
-/// the revision it replaced in `retired` when it makes its own current. Whatever a write killed
-/// midway leaves behind is named here, so the next write can prune it without a scan.
 #[derive(
     Debug, Clone, PartialEq, Archive, Serialize, Deserialize, ShoalSortedTable, DeepSizeOf,
 )]
…
     /// A revision replaced and not yet pruned, or 0
     #[shoal(update)]
     pub retired: u64,
+    /// The revision of the plan's pages readers load
+    ///
+    /// Only a whole-plan write that carries pages moves it, so a batch of node writes leaves
+    /// the pages where they are. It can name the same revision as `current`, or an older one.
+    #[shoal(update)]
+    pub pages_current: u64,
+    /// A revision of pages replaced and not yet pruned, or 0
+    #[shoal(update)]
+    pub pages_retired: u64,
     /// Bumped by every change to this row, and named by the next one
     #[shoal(filter, update)]
     pub version: u64,
```

## t37@43aaaec (pub, S)

- section: `design/architecture.md#design-choices-2`
- item: `crates/reef-model/src/graph.rs::Graph` (struct)
- commit: `43aaaec` Add acceptance criteria to nodes

```markdown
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
```

```diff
     status: Vec<Status>,
     ready: Vec<bool>,
     progress: Vec<(usize, usize)>,
+    accept: Vec<Vec<Resolved>>,
 }
```

## t481@88bc53d (pub, S)

- section: `note:boxed-stream-futures`
- item: `central/reef-service/src/service.rs::Service` (struct)
- commit: `88bc53d` Serve other hosts over TLS, and refuse writes from other origins

```markdown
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
```

```diff
     hashing: tokio::sync::Semaphore,
     /// The directory remote projects are cloned into, or `None` if this service keeps no clones
     clones: Option<PathBuf>,
+    /// The hosts a remote may be cloned from, lowercased, or empty for any
+    hosts: Vec<String>,
     /// How often every remote project is fetched, or `None` if only when asked
     fetch_every: Option<Duration>,
     /// Each remote project's fetch lock, held while its clone is fetched and its row written
```

## t377@ac3f290 (pub, S)

- section: `docs/src/internals/service.md#the-service`
- item: `central/reef-service/src/service.rs::Service` (struct)
- commit: `ac3f290` Private repos reached by a personal access token (C159)

```markdown
# The service

`Service<B: Backend>` is what the front doors call: the JSON API, and the app's server functions.
It reads and writes through a `Store`, and checks every write against the whole plan with
`mdbook-reef check`'s rules.

- **A write is refused if it adds a problem.** The plan is built as it stands and as the write
  would leave it, and a problem found after that wasn't found before comes back as
  `Checked::Refused`, with check's own message. A stored node's problems sit at its name
  (``reef/central/C11: needs `X`, which is not a node``), so a fix gets through on a plan that
  already has other problems.
- **Puts come in batches** (`Service::put`), each put naming the version its writer read. A
  group with no members yet is work that says neither why nor what, and a member alone names a
  group that isn't a node, so a group goes in with its members. A stale put refuses the whole
  batch as `Checked::Stale` before it is checked. A batch is written in place, not atomically:
  a write refused partway, which only another process could cause, is an error naming what was
```

```diff
     fetch_every: Option<Duration>,
     /// Each remote project's fetch lock, held while its clone is fetched and its row written
     fetches: Mutex<HashMap<String, Arc<tokio::sync::Mutex<()>>>>,
+    /// The key remote projects' personal access tokens are sealed under, or `None` if this
+    /// service keeps no tokens (C159)
+    sealing: Option<Arc<TokenKey>>,
     /// The `reef` this service hands its users, or why it hands them none
     client: Result<Served, NoClient>,
 }
```

## t377@06aedf5 (pub, S)

- section: `docs/src/internals/service.md#the-service`
- item: `central/reef-service/src/service.rs::Service` (struct)
- commit: `06aedf5` Keep test runs in central reef as their client reports them (C102)

```markdown
# The service

`Service<B: Backend>` is what the front doors call: the JSON API, and the app's server functions.
It reads and writes through a `Store`, and checks every write against the whole plan with
`mdbook-reef check`'s rules.

- **A write is refused if it adds a problem.** The plan is built as it stands and as the write
  would leave it, and a problem found after that wasn't found before comes back as
  `Checked::Refused`, with check's own message. A stored node's problems sit at its name
  (``reef/central/C11: needs `X`, which is not a node``), so a fix gets through on a plan that
  already has other problems.
- **Puts come in batches** (`Service::put`), each put naming the version its writer read. A
  group with no members yet is work that says neither why nor what, and a member alone names a
  group that isn't a node, so a group goes in with its members. A stale put refuses the whole
  batch as `Checked::Stale` before it is checked. A batch is written in place, not atomically:
  a write refused partway, which only another process could cause, is an error naming what was
```

```diff
     changes: Mutex<Option<broadcast::Sender<Change>>>,
     /// The sessions of runners the user started, kept in memory
     sessions: sessions::Sessions,
+    /// The test runs clients report, kept in memory
+    test_runs: test_runs::TestRuns,
     /// Whether every caller must sign in
     requires_sign_in: bool,
     /// The tokens looked up lately, trusted for a minute
```

## t391@8f8cce8 (pub, S)

- section: `docs/src/internals/service.md#the-service`
- item: `central/reef-service/src/store.rs::Store` (struct)
- commit: `8f8cce8` Register projects by repo, and find one from a worktree

```markdown
# The service

`Service<B: Backend>` is what the front doors call: the JSON API, and the app's server functions.
It reads and writes through a `Store`, and checks every write against the whole plan with
`mdbook-reef check`'s rules.

- **A write is refused if it adds a problem.** The plan is built as it stands and as the write
  would leave it, and a problem found after that wasn't found before comes back as
  `Checked::Refused`, with check's own message. A stored node's problems sit at its name
  (``reef/central/C11: needs `X`, which is not a node``), so a fix gets through on a plan that
  already has other problems.
- **Puts come in batches** (`Service::put`), each put naming the version its writer read. A
  group with no members yet is work that says neither why nor what, and a member alone names a
  group that isn't a node, so a group goes in with its members. A stale put refuses the whole
  batch as `Checked::Stale` before it is checked. A batch is written in place, not atomically:
  a write refused partway, which only another process could cause, is an error naming what was
```

```diff
     backend: B,
     /// Each plan's lock: shared by reads, held alone by writes
     locks: Mutex<HashMap<PlanName, Arc<RwLock<()>>>>,
+    /// Held to register a project, so two can't take one repo between a check and a write
+    projects: tokio::sync::Mutex<()>,
 }
```

## t326@06aedf5 (pub, S)

- section: `docs/src/internals/knowledge.md#the-knowledge-index`
- item: `central/reef-service/src/service.rs::Service` (struct)
- commit: `06aedf5` Keep test runs in central reef as their client reports them (C102)

```markdown
# The knowledge index

Shoal can't search text, and reef reads it by known partitions only, so each project's
knowledge is searched through an index the service keeps in memory (C170): `reef_service::index`,
held by `Service` and searched by `Service::search`. Its design is reef's own page
`design/knowledge.md#the-index`, and X7's spike (`spikes/x7-search`) chose its engine.

- **A document for each thing a hit should open** (`index::documents`):

  | Document | Link | Title | Description | Body |
  |---|---|---|---|---|
  | A node | `node:C170` | its id and title | its why, what and details | its body, criteria and own design choices |
  | A page section, a heading each | `design/store.md#ranks` | the heading | the headings above it | its text, to the next heading |
  | A page's text before its first heading | `design/store.md` | the path | | that text |
  | A *Design choices* bullet | `design/knowledge.md#design-choices-5:2` | its bold lead | the headings above its section | the bullet |
  | A session decision | `node:C70#decision-1` | a plan's first heading, or its questions | what came of it | the plan, or the questions and their choices |
```

```diff
     changes: Mutex<Option<broadcast::Sender<Change>>>,
     /// The sessions of runners the user started, kept in memory
     sessions: sessions::Sessions,
+    /// The test runs clients report, kept in memory
+    test_runs: test_runs::TestRuns,
     /// Whether every caller must sign in
     requires_sign_in: bool,
     /// The tokens looked up lately, trusted for a minute
```

## t326@88bc53d (pub, S)

- section: `docs/src/internals/knowledge.md#the-knowledge-index`
- item: `central/reef-service/src/service.rs::Service` (struct)
- commit: `88bc53d` Serve other hosts over TLS, and refuse writes from other origins

```markdown
# The knowledge index

Shoal can't search text, and reef reads it by known partitions only, so each project's
knowledge is searched through an index the service keeps in memory (C170): `reef_service::index`,
held by `Service` and searched by `Service::search`. Its design is reef's own page
`design/knowledge.md#the-index`, and X7's spike (`spikes/x7-search`) chose its engine.

- **A document for each thing a hit should open** (`index::documents`):

  | Document | Link | Title | Description | Body |
  |---|---|---|---|---|
  | A node | `node:C170` | its id and title | its why, what and details | its body, criteria and own design choices |
  | A page section, a heading each | `design/store.md#ranks` | the heading | the headings above it | its text, to the next heading |
  | A page's text before its first heading | `design/store.md` | the path | | that text |
  | A *Design choices* bullet | `design/knowledge.md#design-choices-5:2` | its bold lead | the headings above its section | the bullet |
  | A session decision | `node:C70#decision-1` | a plan's first heading, or its questions | what came of it | the plan, or the questions and their choices |
```

```diff
     hashing: tokio::sync::Semaphore,
     /// The directory remote projects are cloned into, or `None` if this service keeps no clones
     clones: Option<PathBuf>,
+    /// The hosts a remote may be cloned from, lowercased, or empty for any
+    hosts: Vec<String>,
     /// How often every remote project is fetched, or `None` if only when asked
     fetch_every: Option<Duration>,
     /// Each remote project's fetch lock, held while its clone is fetched and its row written
```

## t433@2c0a6df (pub, S)

- section: `docs/src/internals/store.md#the-store`
- item: `central/reef-service/src/store.rs::Store` (struct)
- commit: `2c0a6df` Keep each node's work record in shoal, a row a node by project

```markdown
# The store

`Store<B: Backend>` reads and writes plans, their nodes and their pages by version. Its logic (each plan's lock,
the versions, the full-key checks) is written once, over a backend that only reads rows and makes
conditional writes the way shoal does: `ShoalBackend`, or `MemoryBackend`, its in-memory twin,
which needs no shoal and builds on stable. `tests/store.rs` runs every case against both, so shoal
is the twin's oracle.

With `embedded`, it runs every case on a three-node cluster as well (C52), each case on a fresh
cluster of its own. Those cases are ignored unless asked for, since the 107 take about two and a
half minutes:

```sh
reef test -p reef-service --features embedded --test store -- --include-ignored cluster::
reef test -p reef-service --features embedded --test store -- --include-ignored a_cluster_serves_with_a_node_down
```
```

```diff
     projects: tokio::sync::Mutex<()>,
     /// Each project's queue lock, held alone by its writes
     queues: Mutex<HashMap<String, Arc<tokio::sync::Mutex<()>>>>,
+    /// Each project's work records' lock, held alone by their writes
+    works: Mutex<HashMap<String, Arc<tokio::sync::Mutex<()>>>>,
 }
```

