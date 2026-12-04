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

- **Each member is the test binary run again** as its `member_process` test, as shoal's own
  fixture does (`tests/common/cluster.rs`). It reads the `shoal.yml` the fixture wrote, starts a
  pool over reef's schema and serves until its stdin closes. Node 0 bootstraps the cluster and
  the others seed from its control port. Each signs reef's user in as the cluster's admin, and
  the fixture initializes the cluster with `cluster::initialize`.
- **Every port comes from a block below the ephemeral floor**, from 30000, so no outbound
  connection takes one. A member started again over its directory comes back at the same
  addresses.
- **Reopening the store connects again** while the members stay up, as reef-serve restarting
  would. Dropping the fixture kills every member.
- **`a_cluster_serves_with_a_node_down`** kills each member in turn and checks that what was
  written reads back and more goes in, retrying through each failover. Last, the two members
  left hold every write only once each has caught up on what it missed while it was down.
- **`reef-shoal/tests/node.rs`** runs the same over three real `reef-shoal` nodes, signing reef
  in over TLS.

- **A put names the version it read**, or `None` for a new node. One that isn't as expected
  comes back as `Put::Stale`, with whether the node exists, is missing or moved on.
- **A plan is listed with an empty current revision**, so a put always has somewhere to go.
- **Writes to a plan take its lock alone, and reads share it**, since reef-service is shoal's
  only writer, on one node or a cluster.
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
  under the same pair, so removing the project or the user finds every note's history from
  their partition and their activity. A plan reads its own notes, its project's and its
  reader's, the nearest of each name hiding the others (`Store::notes_under`). A plan's checked
  write reads its project's notes' names under its own lock, so its links may name them. A
  project's note's put holds the projects' lock, and its removal every plan's write lock too,
  judged against each plan as it stands, so one any plan links stays. A user's note's edit
  holds the users' lock, and is refused for a user who is gone, so none is left behind for a
  new user of the same name. Removing a plan leaves its project's notes; removing the project,
  or the user, takes theirs.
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
  asked and each after the one before, and keeps them as one history entry.
- **Each plan's entries are a queue of their own** (C94), in the same partition. A place is
  found among the node's own plan's entries, then its rank is made between the two rows beside
  that place in the whole partition, since the rank is the partition's sort key and two plans'
  rows must never share one. A node beside another plan's entry is refused. Each edit is kept
  under `queue/<plan>` and under the project's `queue`, so the project's history still spans
  every plan.
- **A move takes a node's rows with it** (`Store::move_nodes`, C99), under the project's queue,
  work, comment and decision locks and both plans' write locks, judged on both plans. Each step
  can run twice:
  1. its work record, revisions, their files and decisions are copied to its new name where
     none is stored, and its history is copied under its own keys;
  2. its comments are copied with new numbers, each naming the one it came from, and those
     left behind deleted;
  3. the plan it joins is written;
  4. what it left behind is deleted;
  5. its own plan is written without it;
  6. its queue entry moves to a rank just after its own.

  A node in both plans with its newest edit the same in both histories is one a killed move
  left, so running the move again finishes it.
- **A node's work record is one row** (`Store::start_work`), in its project's partition by
  `plan/id`, so the node a worktree is on is the one started there last, across the project's
  plans. A start is written where no record is, or over the version of the one it replaces, and
  is later than every start before it. A capture's SHAs (`Store::add_capture`) join the start
  its pinned commit names, and no other.
- **A node's revisions are a row each, and their files a row each** (`Store::revisions`), the
  files written first and the revision `if_absent` after them, so a revision that reads has
  every file it lists. They count from 1 for the node, through restarts. A file whose row would
  pass 32 MiB is kept without its hunks.
- **A plan's comments are a row each** (`Store::threads`), in the plan's partition by number,
  so a node's threads and the plan's are each one read. Every comment, a reply included, takes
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
  clock, always past the last it took; its key ends with a number the store drew when it opened,
  so a store opened again never takes a key the last one wrote. A history that fails to keep is
  warned of, and leaves its write standing. Only what changed is kept: a put that left its node
  as it was, or a whole-plan write's nodes and pages left so, keep nothing.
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
  one key make one write's `Pending`s, which `activity_rows` tells as `keep_edits` would.
  `node_writes` walks a node's history from the newest back, its status after each write its
  status now, then each status edit's `from`, and leaves out what a move copied in from the
  plan it sat in before. Each entry whose key the plan has none under is kept `if_absent`
  (`Backend::insert_activity`). reef-serve runs `Service::fill_activity` over every plan as it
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
  the names against them.
- **A project's code is three tables** (C186, `store/code.rs`). Each file's blob is a row in one
  of the project's 256 shards, by its id's first byte, keyed by its id and the walker's version,
  its text and items as JSON, written over whatever its key holds, since a blob never changes.
  `Store::code_lacking` reads the keys of the blobs an ingest names through the `CodeBlobKey`
  projection, never their text, and says which it lacks. A commit is a row of its shard too,
  written by `Store::add_code_commit` only once every blob it names is kept at its version, so
  a commit that reads has its files' items. A branch's newest is a row of the project's
  partition, which the latest ingest on it writes over. No lock is taken: each row is
  content-addressed or last-writer-wins. A project's removal reads every shard's keys and the
  branches' partition and deletes them; a plan's leaves them, since code is the project's.
- **A section's ties are a row of its plan's partition** (C187, `store/ties.rs`), a project's
  own pages' under the empty plan's name, keyed by its home, its page's or doc's path and its
  anchor, so one page's sections are one range, read by `Store::tie_rows`. `Store::put_ties`
  takes one page's or doc's sections that hold ties and applies one rule to either home: a
  section whose stored text fingerprint matches keeps its row unless the put's `confirm` names
  its anchor (C188), any other is written over, and a stored section of that page and home that
  wasn't sent is deleted. `Store::confirm_tie` rewrites one row for one tie confirmed in the
  app, its new stamp carrying its own commit, the section's commit, text and other ties kept
  (C191). A page's removal deletes its
  rows (`Store::drop_page_ties`), and a plan's or a project's removal its partitions'. A
  whole-plan write leaves them: a section whose heading is gone is never judged. No lock is
  taken, since each row is the last writer's stamp.
- **Every loop is a row of one partition** (`Store::edit_loop`), under its pane's key, so a
  pane keeps one loop. Every change reads them all under one lock and writes the one row, a
  start `if_absent` and anything else by version, so two loops taking one node at once are
  taken one at a time. A stop deletes the row by version.

## Removing a project

`Store::remove_project` (C79) deletes everything a project keeps, found from its name alone,
since shoal can't scan a table. It runs under the registrations' lock, the project's queue,
work, comment and decision locks, each plan's write lock by name, then the loops' and the users',
the order the other writes take them in, so no write lands while the project goes.
`Store::add_plan` holds the registrations' lock too, so a plan can't be listed in a project
meanwhile.

- **The rows are found by name.** Its plans are its partition's `PlanRow`s. A plan's nodes are
  the ids of every revision its row names, and those its comments, every entry of its activity,
  the project's work records, queue and loops name, so a node taken out of its plan that kept
  its work, attachments or history is found too. Its pages are those of every revision of pages
  and those its activity names. Each subject's history is then read whole.
- **What names a row goes after it.** Each node's attachments' objects, then their rows, its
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
  its row last, so a removal killed partway leaves it listed and removing it again finishes it.
- **`Service::remove_plan`** drops the runs on its nodes and the sessions in the panes of the
  loops that went from memory, keeps a `plan-removed` entry in the admins' log and publishes
  `Change::PlanRemoved`, which the plan's followers and the project's hear.
