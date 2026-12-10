# Knowledge

## Context

What a plan learns is kept in many places. None of them can be searched, and none outlives
the plan:

- **Design choices** are in a page section's *Design choices*, in a node's `decisions`, and in
  the plans and questions sessions asked approval for. Those are kept per node from
  transcripts and shown in the Decisions tab.
- **Findings** are in pages' *What X found* sections.
- **Known issues and delivered features** are nodes of the `issue` and `feature` kinds, which a
  plan's registers list ([A node's kind](architecture.md#a-nodes-kind)).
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

### Design choices

- **Notes are a record of their own.** Knowledge that is neither work nor a design doc is a
  note: one fact, typed and linked. Issues, features, pages, design choices and session
  decisions stay where they are kept and are indexed there, never copied into notes.
- **Three scopes:** a plan's own, its project's (read under every plan of it), and a user's own
  (private to them, across every project).
- **Promotion on merge, flagged then reviewed.** A merge into the project's branch promotes what
  was marked `promote` and lists the rest for the user to promote or leave.
- **Beside Claude's memory, not instead of it.** reef holds what the project's sessions and
  users share. Claude Code's memory keeps what holds on one machine: its paths, its tunnels,
  its disk. The skill says which goes where.

## Notes

A note is one fact that a session or a user wants the next to know ([C167](../overview.md)). It
might be a trap and its way round, how to run or check something, or what trying something
found. It might also be a choice made outside any page, a pointer to an outside resource, or
how the user wants work done.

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
  another note, a path ending `.md`, with an optional `#anchor`, a page, and any other path a
  file of the repo. A link to a missing node, page, heading or note is a problem. Taking out a
  page or heading that a note links is refused, as it is for a node's doc link, and so is
  removing a node it links. A repo path is never a problem, since a note may outlive it, but
  one that changed since the note was written flags it as one that may be stale
  ([Notes that may be stale](#notes-that-may-be-stale)).
- **Linked as `note:<name>`** in a node's or a page's markdown, as `node:<ID>` links a node. A
  link to a missing note is a problem, so a note so linked can't be taken out. It is drawn as a
  link to the note's page in the plan's book, `notes/<name>.html`, in the app and in an
  exported book alike ([C173](../overview.md)).
- **Put, read, listed and removed** by `reef note`, two MCP tools and a route. `notes` reads,
  so plan mode runs it without a prompt, and `note` puts or removes one. Each write is checked
  against the whole plan, as a node's put is, and every other write is checked beside the
  plan's notes, read under the same lock.
- **A whole plan's write carries them.** An import's notes are judged with its nodes and pages
  in one write, so notes that link each other, or the nodes the import adds, land together. They
  are written once the revision is current, and a write killed partway is finished by running
  it again.
- **Kept in history** under `note/<name>`, as a node's is under its id, and in the plan's
  activity.
- **Exported as files.** `reef export` writes each note to `src/notes/<name>.md`, with its
  keys as frontmatter and its body after, listed in no summary, so mdbook leaves it be. Import
  reads them back as notes, never as pages, so plain grep on a checkout finds them too. A page
  at a note's path is a problem, since both would be written there.
- **A fact, not work.** Work found along the way is still a node. A note says what is so.

## Scopes

A note lives and dies with its plan unless it is kept wider ([C168](../overview.md)).

### Design choices

- **The project's notes under the empty plan name.** A project note is kept under `EVERY_PLAN`,
  which no plan can take, as `EveryonePreferencesRow` keeps everyone's preferences. A plan's
  read takes its own partition and its project's, both by known keys.
- **Personal notes in their user's partition,** under the empty project name, which no project
  can take, keyed by user alone. They follow the user into every project, and no other user's
  read, list or search reaches them. So neither scope needed a table of its own, and no schema
  pin moved.
- **Histories and activity kept the same way,** under `note/<plan>/<name>` and the scope's own
  pair, so removing a project or a user finds each note's history from its partition and its
  activity, a note taken out earlier included.
- **The nearest scope wins a name:** a plan's note hides the project's note of the same name,
  and the project's hides the user's.
- **`--scope plan|project|mine`**, since `--project` already picks a command's project. Without
  it, `ls` and `get` read every scope and mark a wider note, and `put`, `rm` and `log` take the
  plan's own. `get` prints a wider note's `# scope:` line, which a `put` without `--scope` reads
  back.
- **A plan's text may link a project's note, never a user's,** since a plan's check must judge
  the same for every reader. Taking out a project's note is judged against every plan of the
  project, under each plan's write lock, so one any plan links is refused, naming the plan.
- **A wider note judges only its `note:` links,** within its own scope. Its links to nodes and
  pages are kept as written, as a repo path is, so a note promoted from a plan outlives it.
- **What outlives what:** removing a plan leaves its project's notes, and removing a project
  removes them. Personal notes outlive any project, and go with their user, so a new user of
  the same name never meets them.
- **A user's own notes' edits are told to that user alone.** The change stream is shared by
  every reader, so each is an `own-notes-changed` naming its user, which the stream sends only
  to a reader signed in as them ([C173](../overview.md)). A project's note's edit is told to each of
  its plans.

## Project pages

A plan's design pages are its own, so the design a merged branch wrote is out of reach for
later plans ([C169](../overview.md)).

### Design choices

- **Kept as a plan's pages are, under the empty plan name.** A page row each, in the page
  table's partition for the empty plan at revision 0, which no plan's revision is. A project
  has no plan row, so each edit is written in place over the version read, as a plan's page
  edit is. No table was added, and no schema pin moved.
- **Layered under the plan's.** A plan reads its own pages, over its project's, over its
  repo's files at its branch, so a plan's page at a path hides the project's. A node's doc
  link, a summary's chapter and the Docs pane all read the page the plan sees.
- **Checked from every plan.** A put can take out a heading as a removal takes out a page, so
  every edit holds the projects' lock and every plan's write lock, and is judged against each
  plan as it stands. Taking out a page or heading that any plan's node, page, note or summary
  links is refused, naming the plan, unless the plan's own page at the path hides it.
- **A project's page judges only its links to notes,** against the project's notes, so a project
  note one links can't be taken out. Its links to nodes and pages are kept as written, as a
  wider note's are, so a page promoted from a plan outlives it.
- **`reef page --scope plan|project`** lists, reads, puts and removes them, as `reef note` names a
  note's scope. Without it, `ls` and `get` read every page the plan sees, the project's marked,
  and `get` prints a `<!-- scope: project -->` line that a put without `--scope` reads back.
- **Exported where a summary lists them.** Export writes a project's page that the plan's book,
  or with `--replace` the book's own summary, lists, so the book holds every chapter it lists.
  Import leaves out a file still as the project keeps it, so an export imported back adds
  nothing, and keeps one edited in the book as the plan's own.

## Promotion

What a plan learned becomes the project's when its branch merges into the project's
([C174](../overview.md)).

### Design choices

- **Triggered by a branch change onto the project's own branch.** A plan moved onto the branch
  its project follows is promoted, whether by `reef plan branch <plan> --merged`, `--clear` or
  any other branch change. That branch is a remote project's registered one, or the one a local
  project's main worktree has checked out. A merge into any other branch promotes nothing.
- **After the branch change, never inside it.** The change holds only the plan's write lock,
  while a project's note or page write takes the projects' lock and every plan's, so the
  promotion runs once the change has landed, each write taking its own locks.
- **Listed first, then flagged ones go.** Every item with something to promote and no review yet
  is listed before anything is written. So a decided item is never listed again, and a promotion
  killed partway leaves its flagged items open rather than lost. Notes and pages marked
  `promote` are then copied to the project, notes in rounds so those that link each other land
  together, each copy's history naming the plan, the node and the commit it came from.
- **An edit is told from a new item of the same name.** A plan's copy forked from the project's
  keeps the project's version it was read at, its base, and a promotion moves the base to the
  project's new version. The plan's item stands against the project's of its name in one of
  five ways:
  - *same*: it says what the project's says, so it isn't listed;
  - *new*: the project has none of its name;
  - *update*: its base is the project's version now, so it goes over the project's;
  - *conflict*: its base is older, so the project changed since;
  - *taken*: it has no base, where the project has one.

  A flagged conflict or taken item, or one whose write is refused, is held on the list with why.
  A choice by hand replaces the project's, whose history keeps the one it was.
- **A fork is a put over what `get` read.** A project's note or page `get` printed, put with
  `--scope plan`, is the plan's own copy, flagged to promote, its version line naming its base.
  It is stale where the project's has moved on.
- **A page's flag lies beside it.** A page row has no field for one, so a page is flagged by
  `reef page put --promote`, kept in the plan's promotion rows. It isn't exported.
- **The rest are listed for review:** the plan's other notes, its pages, its done features and
  its issues. `reef promote ls` lists them, and `reef promote` decides each one, or `--leave`
  leaves it. The app's Review panel does the same.
- **Copied, never pointed at,** as moving nodes copies ([Moving nodes](store.md#moving-nodes)),
  so removing the plan leaves what was promoted.
- **A promoted feature or issue becomes a register entry:** a row keeping its kind, number,
  name, what or why, and where it came from, under the empty plan's name. Each plan's register
  of that kind lists the entries other plans promoted under **From merged plans**, so the
  project's registers list the work of plans since removed. `reef register ls` lists them.
- **One table for both** (`PromotionRow`). A plan's items, keyed by their links, keep a page's
  flag, an item's base and its review, and its project's entries are kept under the empty plan's
  name. It joined the schema last, so no other table's fingerprint moved. Taking a note or a page
  out drops its row, so one added again at its name is new.
- **By hand at any time.** `reef note promote <name>`, or `reef promote` of any item, promotes
  it whether or not its plan merged, and it is listed as decided.
- **Kept in history,** under the plan's `plan/<plan>` for each item listed, held, promoted or
  left, and under each promoted item's own: the project's note or page, or the node.

## The index

Shoal can't search text, and reef reads it by known partitions only, so the index is the
service's own ([C170](../overview.md), [X7](../overview.md)).

### Design choices

- **In memory, in reef-serve.** reef-serve is one process, and a shoal cluster is only its
  store. One index per project serves every request and is rebuilt from the store alone after
  a restart.
- **Built lazily, on a project's first search.** It reads each plan's nodes, pages, decisions
  and notes, the project's pages and notes, and every user's own notes, by their known
  partitions. A node's decisions are a partition each, so they are read a few at a time. A
  book's `SUMMARY.md` is a table of contents, not knowledge, and is left out.
- **Kept current on the write path.** Each put, page edit, note write, kept decision, move and
  removal names what it touched, and the index reads that again from the store under its own
  lock and swaps its documents in, so the next search sees it with no rebuild. A write's store
  locks are let go before it gets there, so two writes' updates may arrive in either order;
  reading again, rather than indexing what each write held, means the last to run reads the
  newest rows. A build holds the same lock, so an update waits for it.
- **An index not built is left alone, and one that fails is dropped.** A project with no index
  yet reads the write on its first search. An index whose re-read fails is dropped, so the next
  search builds it again rather than search what may be stale.
- **A document for each thing a hit should open:**
  - a node, with its title, why, what, details, body and criteria as fields;
  - a page section, named `path#anchor` from its heading, and a page's text before its first
    heading, named `path`;
  - each *Design choices* bullet on its own, named `path#anchor:<n>`, with its bold lead as
    its title;
  - each session decision, named `node:<ID>#decision-<n>`;
  - each note, named `note:<name>`.
- **Each kept under its scope:** a plan's, the project's or a user's. A link is unique only
  within one, since two plans may each have a `node:C12`, and a plan's page or note may hide the
  project's of the same path or name. A node carries its kind and status, and a note its type,
  for search's filters.
- **Every user's own notes in every project's index,** since they follow their user into every
  project. A search leaves out every user's notes but its asker's.
- **An in-house BM25 over an inverted index, not tantivy** ([X7](../overview.md)). Each field keeps
  postings of `(doc, tf)` and its lengths. A replace takes the old document's postings out and
  adds the new one, so the next search sees it at once. It ranks as tantivy does, answers 4 to
  15 times faster and adds no engine to reef-serve, only English Snowball's stemmer. It holds
  2.5 times tantivy's memory, mostly the text it keeps for grep.
- **Compacted once its tombstones outnumber its documents.** A replace leaves an empty slot, so
  once more than 1,024 slots are empty and they outnumber the live documents, the live ones are
  added again into fresh slots, in the order they were in.

### What X7 found

`spikes/x7-search` read reef/central (958 documents, 1.4 MiB of text) and shoal/scans (10,326
documents, 16.8 MiB) from central reef into the documents above. It indexed them both ways with
one analyzer (lowercased, English Snowball) and one scoring: BM25 with k1 1.2 and b 0.75, the
title, description and body boosted 3, 2 and 1. Medians of ten rounds on a Ryzen 9 9950X, release
builds; a query is its top 10 with their links, and its p50 and p99 are pooled over twenty queries
and ten rounds:

| | tantivy | In-house BM25 |
|---|---:|---:|
| Build, reef/central | 45.0 ms | 35.8 ms |
| Build, shoal/scans | 465 ms | 393 ms |
| A query's p50 and p99, reef/central | 0.120, 0.200 ms | 0.008, 0.013 ms |
| A query's p50 and p99, shoal/scans | 0.393, 0.892 ms | 0.056, 0.089 ms |
| A query's p99, shoal ×16 (165,216 documents) | 10.0 ms | 1.40 ms |
| One node replaced until a search finds it | 1.22 ms | 0.030 ms |
| One grep pattern, reef/central and shoal/scans | 1.87, 20.4 ms | 1.04, 11.4 ms |
| Memory, reef/central, shoal/scans and shoal ×16 | 3.5, 13.5, 175 MiB | 3.6, 34.3, 528 MiB |
| A cold release build, and its binary | 17.5 s, 11.4 MiB | 4.8 s, 4.1 MiB |
| MRR@10, and answers in the top 5, of twenty queries | 0.442, 11 | 0.419, 11 |

- **Ranking is the same.** Both score the same BM25. They differ only where tantivy rounds a
  field's length above 40 terms to one of 256 steps. One query in twenty swapped its top two,
  and three moved one place lower down.
- **Most misses found the answer's neighbour:** its node (X3, F148), or another page on the same
  subject. Text ranking can't tell them apart, and [X8](../overview.md) asks whether embeddings can.
- **The in-house index is faster at everything it does.** A query is 4 to 15 times faster. An
  update is 40 to 90 times faster, since tantivy's is a commit and a reader reload of about
  1.2 ms at any size. A build is about 1.2 times faster. Grep reads the in-house index's kept
  text 1.8 times faster than tantivy's doc store gives its text back.
- **tantivy holds less memory.** It compresses its postings and its store. The in-house index
  keeps plain postings and every document's text for grep: 2.5 times tantivy's memory on shoal,
  and 3 times at ×16. Kept compressed, or read back from the store, that text would cost a grep
  more time.
- **tantivy costs a cold build 12.7 s more, 7 MiB more binary and 102 crates.** 38 of those
  crates are new to central's lockfile, zstd's C among them.
- **The choice: in-house.** The two ranked within 0.05 MRR, so the cheaper engine wins on compile
  cost, memory and update latency, provided its p99 on shoal ×16 stays under 10 ms. The in-house
  index wins two of the three, and every timing. Its p99 on shoal ×16 is 1.4 ms, where tantivy's
  is 10.0 ms. [C171](../overview.md) writes its own snippets, from the analyzer's term ranges.
- **Targets:** [C170](../overview.md) builds reef/central's index within 100 ms (`index-build-ms`),
  about 3 times the in-house median. [C171](../overview.md) answers a query over it within 0.02 ms,
  the index's own top 10 in process (`search-ms`), about 2.5 times its p50.

## Search

([C171](../overview.md), [C172](../overview.md), [X8](../overview.md), [C178](../overview.md))

### Design choices

- **BM25, titles over bodies.** Fields are weighted: title, then description, then body.
  Terms are lowercased and stemmed, so "decisions" finds "decision".
- **Scoped as a read is.** A plan's search sees its own knowledge, its project's and its
  user's, and the nearest scope wins a name: a plan's page or note hides the project's at its
  path or name, and the project's note hides the user's. `--all-plans` searches every plan of
  the project, where no one plan is nearest, so only the project's notes hide the user's, and
  each plan's hit names its plan. Another user's personal notes never appear.
- **Filtered, never rescored,** by scope, node kind, node status, note type and kind of
  document (`in`: nodes, docs, notes or decisions, [C182](../overview.md)), within the plan searched.
  Every document counts toward the scores, so a filter only leaves hits out. A node's kind or
  status with a note's type finds nothing, and so does either with an `in` that keeps to other
  documents, so together they are refused. A node's status is the one it writes, an unwritten
  one todo, since the index doesn't work out a group's from its members.
- **Each hit leads with its link,** such as `node:C12`, `design/store.md#plans-branches` or
  `note:<name>`, then its title and a snippet with the matched terms. A node is titled as text
  lists name it (`Feature 171 Ranked search`), and a title the link says already is left out.
  A search answers its best 10 unless it asks for up to 100.
- **Grep over the same documents** ([C172](../overview.md)). `reef grep` matches a regex or a literal
  line by line, takes ripgrep's `-i`, `-F`, `-w` and `-C`, and prints as ripgrep does, each line
  led by its link and line number: `note:schema-pins:3:…` for a match, `…-4-…` for context, and
  `--` between groups that don't meet.
- **What was written, numbered from 1.** Grep reads a node's title, why, what and details and
  body, a note's name, description and body, and a section's heading and text, in turn. It reads
  only the body of a design choice, a session decision and a page's opening. Their other fields
  are made from other text: a section's description is the headings above it, which would match
  under every section of a page.
- **ripgrep's own semantics, run in reef-serve.** The `regex` crate matches over the index's
  kept text, under its read lock. `-w` wraps the pattern in half word boundaries, as ripgrep 14
  on does, so `-w -- -foo` matches `-foo`. The pattern is compiled as written before `-w` wraps
  it, so a bad one is refused with a caret under its fault in the asker's own pattern.
- **A stable order, cut at a limit:**
  - by scope, a plan's own first;
  - then pages by path, nodes by id with each node's decisions after it, and notes by name, with
    numbers compared as numbers;
  - at most 100 matching lines, or up to 1,000 asked for, and a cut grep says how many matched;
  - `--all-plans` leads a plan's own line with its plan, `central/node:C12:3:…`, since two plans
    may each have a `node:C12`.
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
  words before it is embedded is never passed over for one found by meaning alone.
- **Hits by meaning have no floor.** Once a project's documents are embedded, a search lists the
  nearest by meaning to any words, as X8 measured the fusion, so a word nothing holds still lists
  hits. A hit only its meaning found has no word to mark, so its snippet opens its text.
- **The model is kept in shoal, in a bucket of its own.** Its three files, pinned to a revision
  and each checked against its SHA-256, sit in the `Models` bucket, so every service over a
  cluster reads one copy and no host keeps them. Each is cut into chunks of at most 8 MiB, since
  a pool with no devices keeps every object inline, and is checked whole as it is read back. An
  external node binds the bucket to a pool as it binds `Attachments`. The first service to find
  none fetches them from Hugging Face, or imports them from `[search] model` on a host with no
  network, and keeps them. A service loads it in the background, and searches rank by BM25 alone
  meanwhile.
- **Vectors kept in the store, by text hash.** A row a document, in its scope's partitions,
  spread over 16 shards so no read outgrows a frame, naming its model and the hash of its text.
  A project's index reads its rows once built, and a row whose model and hash match its document
  is taken as it is, so a restart embeds only what changed since, and a write that leaves a
  document's text as it was, such as a status set, embeds nothing.
- **Embedded apart from the write.** A write queues what it put and drops the vectors of what it
  took out, at once, and wakes a worker, which embeds a few documents at a time off the async
  threads and swaps each in only if its document still holds the text it embedded. A document
  of the same text lends its vectors, so a node moved embeds nothing. A write never waits on
  the model, and a search finds what isn't embedded yet by its words.
- **candle on the CPU, malloc tuned for it.** Both servers tune glibc's malloc before any thread
  starts: a 32 MiB mmap threshold, no trimming and a 256 MiB top pad. X8's one arena is left
  out, since it would slow every other thread's allocations, and isn't needed: reef/central's
  embedding took 39 minor faults a window. ONNX Runtime stays untried, as it brings a C++
  library.
- **What the tuning keeps, given back on a timer** ([C213](../milestones/m10.md)). With no trimming, every
  thread's arena kept its peak for good: on europa, reef-serve ran past 768M within 20 minutes
  and lived on 0.35 to 2.7G of swap. So each server trims every 30 s, keeping the main heap's
  top pad as glibc's own trimming does, which costs embedding 78 faults a window where it took
  39. A scratch server's shoal ingests then left it at 794M, where untrimmed it climbed to 2,420M.
  mimalloc kept a freed peak too until collected by hand, so glibc stays.

### What X8 found

`spikes/x8-semantic` searched X7's corpora, reef/central's 958 documents and shoal/scans'
10,326, with X7's BM25 and three embedding models:
- model2vec's static `potion-retrieval-32M`;
- `bge-small-en-v1.5` and `bge-base-en-v1.5`, on candle on the CPU.

Each document was cut into windows of at most 510 wordpieces, and scored by its best window. A
hybrid fused BM25's top 100 with a model's by Reciprocal Rank Fusion (k 60). Sixty queries each
wanted one document. Twenty were X7's. Forty were written from documents drawn at random, half
as questions and half as short phrases, and committed before any engine ran. The machine was a
Ryzen 9 9950X, using 32 threads.

| | BM25 | BM25 + bge-small | bge-small | bge-base | potion |
|---|---:|---:|---:|---:|---:|
| Recall@5, all sixty | 0.650 | 0.850 | 0.833 | 0.867 | 0.567 |
| Recall@5: X7's 20, X8's 40 | 0.550, 0.700 | 0.900, 0.825 | 0.750, 0.875 | 0.800, 0.900 | 0.450, 0.625 |
| Recall@5: reef, shoal | 0.533, 0.767 | 0.733, 0.967 | 0.900, 0.767 | 0.900, 0.833 | 0.633, 0.500 |
| Into the top 5, out of it, against BM25 | | 12, 0 | 15, 4 | 15, 2 | 7, 12 |
| Indexing reef/central | 36 ms | 105 s | 105 s | 178 s | 0.13 s |
| Indexing shoal/scans | 393 ms | 21.7 min | 21.7 min | 37.3 min | 1.5 s |
| A query's p99 over shoal | 0.077 ms | 32.0 ms | 31.9 ms | 63.6 ms | 3.0 ms |
| One node updated, reef | 0.03 ms | 141 ms | 141 ms | 237 ms | 0.5 ms |
| The model's heap, and shoal's vectors | | 131, 26 MiB | 131, 26 MiB | 420, 52 MiB | 134, 35 MiB |

BM25's index times are X7's.

- **Embeddings find what BM25 misses by its wording.** bge found X7's misses (X3's finding,
  C118, SHQL's LIMIT, slow start after idle) first to third, the neighbours text ranking
  couldn't tell apart.
- **The hybrid never lost what BM25 found.** BM25 + bge-small kept all 39 of BM25's top-5
  answers and added 12. An exact sign test puts that at p 0.0005.
- **Reciprocal Rank Fusion gives up a model's lone wins.** A document only the model ranks
  first scores 1/61, below any that both engines rank near their top 60.
  - On reef, where BM25's top 100 often lacked the answer, the hybrid fell to 0.733 against
    bge-small's 0.900.
  - On shoal's technical words, it rose to 0.967 where either alone found 0.767.

  A fusion weighted toward the model might keep both. Tuned on these sixty queries, though, it
  would only fit them.
- **potion and bge-base aren't worth having.**
  - The static model ranked below BM25.
  - bge-base found two more answers alone than bge-small, which is within noise at sixty
    queries, and fewer fused. It took 3.3 times the weights, 1.7 times the embedding and a query
    p99 of 63 ms.
- **candle on the CPU is the cost.** bge-small embeds about 14 windows a second, and a query's
  30 ms is nearly all embedding the query: the scan of 17,737 vectors is about 2 ms.
  - candle allocates every op's output anew, and glibc's malloc mapped and unmapped each one,
    faulting its pages in again. It was 1.7 times faster with its mmap threshold at 32 MiB and
    one arena.
  - ONNX Runtime would likely be faster, at the cost of a C++ library. It wasn't tried.
  - The spike's cold build took 26.8 s where X7's in-house build took 5.0 s. Its binary was
    15.7 MiB against 4.15 MiB, and it added 62 crates new to central's lockfile.
- **So vectors can't be built on a project's first search,** as BM25's index is. They have to
  be kept in the store, and only what a write changes embedded, with BM25 answering alone until
  it is.
- **The choice: BM25 fused with bge-small** ([C178](../overview.md)). The rule was fixed before the
  runs:
  - build if embeddings or the hybrid raise recall@5 by at least 0.10 over BM25;
  - choose the cheapest model within 0.03 of the best;
  - provided its query p99 over shoal is within 50 ms.

  bge-base alone was best, at 0.867. BM25 + bge-small, at 0.850, is the cheapest within 0.03:
  0.200 over BM25, with a p99 of 32 ms. bge-small alone fell 0.034 short of the best.

## In the app

([C173](../overview.md))

### Design choices

- **Each note is a page of the plan's book,** at `notes/<name>.md`, where export writes its file.
  A `note:<name>` link leads to it in every renderer, so a link and its page can't disagree.
  - The page is drawn from the note's keys by one generator in reef-render, which the app and
    mdbook-reef share: its name, its type, whose it is, its description, its body and its links.
  - The note's body and links are written from the docs' root, so they are written from one
    folder up.
- **A Notes part in the Docs pane,** after the Registers part. It lists the notes the plan
  reads, its own, its project's and the reader's, the nearest of each name, with a section for
  each type in the reference's order.
  - Its sections have no page of their own, so each folds its notes.
  - It follows writes without a reload. The plan's stream counts `notes-changed` and
    `own-notes-changed` apart from the plan's own changes, so a note's edit reads the book
    again without reading the plan.
- **A node's sidebar lists the notes whose links name it,** by type, name and description. A
  name, like a `note:` link in a node's text, opens the note's page in the sidebar's docs,
  beside whatever the main area shows.
- **One search field in the plan bar** ([C182](../overview.md)), its hits in a pop-over over the
  stage. It ranks the project's knowledge as `reef search` does, with a grep mode beside it, and
  `/` focuses it. The canvas's toolbar on the plan page has no search of its own, while a
  ```` ```reef ```` fence's view in the docs keeps its own.
  - The pop-over lists the plan's own nodes the words find first, as a book's view finds them,
    and Enter goes to the first of them on the graph. The ranked or grepped hits follow.
  - The CLI's filters are typed in the field as tokens, as GitLab's filtered search takes them:
    `kind:`, `status:`, `type:`, `scope:`, `in:` (nodes, docs, notes or decisions, which the
    CLI's `--in` takes too) and `plan:all` for every plan. Typing offers each key, then its
    values. A token picked, or ended by a space, is a pill, which its `×` or a Backspace in an
    empty field takes out. A key holds one value, so the filters stay the CLI's.
  - `CreatedBy:`, `CreatedWhen:`, `CompletedBy:` and `CompletedWhen:` light the canvas's nodes
    by who added them or took them to done, and when, rather than narrow the hits
    ([Nodes lit by who and when](app.md#nodes-lit-by-who-and-when), [C183](../overview.md)).
  - Each hit opens what it names. A node is shown on the canvas, and a decision at its node's
    Decisions tab. A page section, design choice or note opens in the sidebar's docs, and
    another plan's hit opens that plan.
  - It searches again on every write the index reads, in any plan of the project.
- **An exported book opens the notes it links.** Export writes the plan's own notes and each
  project note its text links, marked `# scope: project`, and import leaves out one still as
  the project keeps it, as project pages are.
  - mdbook-reef draws each note file as its page, under a Notes part it adds after the
    summary's chapters, a section for each type, and leads each `note:` link to it.
  - A user's own notes are never written, since no plan's text links one.

## Notes in the loop

([C175](../overview.md), [C176](../overview.md))

### Design choices

- **next_task hands a node its notes.** It lists the notes that link the node, its docs or its
  paths, then the best few hits for its title and why, each by name and description, before
  the steps that finish it.
  - A note bears on a node by a `node:` link to it, a page link to one of its docs (the same
    heading where both name one), or a repo path its text names whole, so a directory bears on
    the files under it and `crates/reef` never on `crates/reef-api`.
  - The hits are notes alone, at most five, from the plan's search for the title and why less
    English's commonest words: the index keeps no stop words, so without them every note
    sharing a "the" would be found. It reads 100 hits, since notes rank among nodes and pages.
  - Worked out in the client from the notes and search routes, so no route was added, and a
    service older than either gives nothing for that part.
- **SessionStart gives the index:** every note the session's plan reads, its own, its project's
  and the user's, one line each by type and name, within 6,000 bytes, as Claude Code loads its
  own `MEMORY.md`. The plan is the pane's loop's, else the checkout's, and where none is picked,
  the project's and the user's notes. A plan's own were added beside the project's and the
  user's since a plan that never merges, as reef/central doesn't, keeps its knowledge there.
- **A finish step asks what was learned:** any gotcha, recipe or finding worth a note, marked
  `promote` if it holds beyond the plan, before the commit, so an export holds it.
- **The skill says which goes where:**
  - project knowledge, which any session in any checkout would want, goes to reef;
  - what holds only on this machine goes to Claude's memory;
  - work found goes to a node.
- **Memories brought in.** `reef note import <DIR>` reads Claude Code memory files and lists
  what it would put. Their `name`, `description`, `metadata.type` and `[[links]]` become the
  note's keys. `--apply` puts the chosen ones as one batch.
  - Claude's `user` and `feedback` become `feedback`, `reference` stays and `project` becomes
    `finding`, while a memory typed with a note's own type keeps it.
  - A `[[name]]` naming a memory brought in, or a note the scope may link, becomes a `note:` link
    and a markdown link in the body. One naming neither is dropped to plain text and listed, since
    a link to a missing note is a problem.
  - The batch is `PATCH` on the scope's notes route, judged as one write and landed in order, so
    memories that link each other in a cycle land together where one put at a time is refused. A
    note's single edit is a batch of one.
  - A memory already as its note says is `same` and left out, so running it again puts only
    what changed, and finishes a batch cut off partway.

### Open questions

- Whether a fusion weighted toward the model keeps both engines' wins, judged on queries other
  than X8's ([C178](../overview.md)). X8 found embeddings worth a model ([What X8 found](#what-x8-found)).

## Notes that may be stale

A note naming a file can outlive what it says of it, and nothing told a reader so
([C177](../overview.md)). So each note linking a repo path keeps what it was written against, and one
whose paths changed or went since is flagged wherever it is read.

### Design choices

- **Stamped by the writer's checkout, not the service.** A note is mostly put just before its
  node's commit, often linking the files that commit changes, and a remote project's service
  sees a commit only once it is pushed and fetched. A stamp of the service's own commit would
  flag such a note the moment its own work landed.
- **The stamp is a key, `written`:** the commit HEAD was at, and each linked repo path's git
  object as the writer's worktree had it, uncommitted and untracked edits included, as a start's
  snapshot writes it. As a key, it rides the row's JSON, the API, promotion, forks, export and
  import with nothing of its own, and no table changed. Every put and confirm writes it anew
  over whatever the text says. A note linking no repo path keeps none, since nothing can make it
  stale.
- **A repo path is a link to a file of the repo,** read without a leading `./`, a trailing `/`
  or a `#` heading. One from the root, a home or with `..` names nothing in the repo, so it is
  never judged.
- **Judged at the commit the plan is read at,** the clone's last fetch of its branch, a local
  branch's tip or a working tree's HEAD, by the service, off the async threads:
  - a path the writer's worktree had nothing at is never judged;
  - one holding what the writer read is fresh;
  - a note whose commit the plan's hasn't reached, its writer's work not fetched yet, is not
    judged;
  - one as that commit held it is fresh, the writer's own edits not landed yet;
  - anything else **changed**, or with nothing at the path **gone**.
- **One walk a read.** The commits notes were written at are found by one walk back from the
  plan's commit, stopping once each is found, or after 200,000 commits.
- **A URL project's clone keeps its history** ([C185](../overview.md)). Fetched at depth 1, it held
  its branch's tip alone, so a note written at an earlier commit was never in it, and one
  written at the tip fell behind the shallow boundary at the next fetch: neither was ever
  judged. Each fetch now brings its branch's whole history, as an ordinary clone holds it, and
  a clone made shallow before is deepened by its next fetch, so a note on a URL project is
  judged as on a local one. The cost is the repo's history on the service's disk.
- **Flagged wherever a note is read:** `reef note ls` (`(stale: <path> changed)`), `get`'s
  `# stale:` comments, which a put passes over, search hits, the notes next_task hands a node,
  the session's index, the note's page and a node's Notes in the app, and `reef check`. A
  project's notes read alone are judged at its own branch, and a user's own, read alone, at
  none. A stamp from another repo is never reached, so a user's note from another project is
  never judged.
- **A problem check lists, never one a write is refused for.** The stale paths of a plan's own
  notes follow its other problems in `reef check` alone. A write is judged by the plan's
  problems without them, so a flag can't hold up work, and a repo that can't be read flags
  nothing.
- **Cleared by saying it still holds.** `reef note confirm <name>`, or the note tool's
  `confirm`, puts the note back as it stands, stamped at this checkout, and putting it again
  does the same. Either is kept in its history as an edit of `written`.
- **Notes written before stamps** keep none, so they aren't judged until they are put again or
  confirmed.
