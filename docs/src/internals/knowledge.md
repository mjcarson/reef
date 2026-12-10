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
- **An in-house BM25** (`index::bm25`): per field (title, description, body, boosted 3, 2 and
  1), postings of `(slot, tf)` sorted by slot and exact lengths, k1 1.2 and b 0.75, tantivy's
  idf. A query sums, over its terms and the fields holding them, each field's boost times BM25,
  into a score per slot, and keeps the best in a heap no larger than its limit.
- **Replaced in place.** A source read again takes its old documents' postings out, leaving
  their slots empty, and adds its new ones at the end, so the next search sees them at once and
  the statistics stay exact. Once more than 1,024 slots are empty and they outnumber the live
  documents, the live ones are added again into fresh slots, in the order they were in.
- **Built lazily, from the store alone** (`Service::build_index`), on a project's first search,
  under the project's index lock, which every other search of it waits for. It reads each
  plan's nodes, pages and notes, each node's decisions, sixteen nodes' at a time since a node's
  decisions are a partition of their own, then the project's pages and notes and every user's
  own notes. A restart loses nothing a search needs.
- **Kept current on the write path** (`Service::touched`). Each write that applies names what it
  touched, beside the change it publishes: nodes put or removed, a whole plan written or moved
  into, a page or note of a plan, its project or a user, a node's decisions, or a plan, project
  or user removed. Under the project's index lock, the index reads that again from the store
  and swaps its documents in. A write's store locks are let go before it gets there, so two
  writes' updates may arrive in either order; reading again means the last to run reads the
  newest rows. A user's own note, which the change stream never names, and a user removed reach
  every project's index.
- **An index not built is left alone, and one that fails is dropped.** A project with no index
  yet reads the write on its first search, since its slot is made before its build reads. An
  index whose re-read fails is dropped with a warning, so the next search builds it again.
  A project removed drops its index.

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
  kind and status keep only nodes, an unwritten kind generic and an unwritten status todo, and a
  note's type keeps only notes.
- **A node is titled as text lists name it,** `Feature 170 A project's knowledge indexed`, which
  `documents::node` keeps in its facets, while its indexed title keeps its id first.
- **Snippets from the analyzer's ranges** (`index::snippet`). Of a hit's description and body,
  the field with a window of at most 160 bytes holding the most distinct query terms, then the
  most matches, the description winning a tie. The snippet opens up to 40 bytes before the
  window, at a word's start, and runs 160 bytes to a word's end, with `…` where it cut. Its
  whitespace runs become one space and markdown's `**` is dropped, and each matched word's byte
  range in it is a mark, which the CLI prints in bold. A hit only its title matched opens its
  description, else its body. English Snowball only changes a word's end, so a snippet stems
  only the words whose first letter starts a query term (`Analyzer::each_starting`).

## Search by meaning

A search also ranks by meaning once a project's documents are embedded (C178), as X8's spike
chose (`design/knowledge.md#what-x8-found`): bge-small-en-v1.5 on candle on the CPU, its ranking
fused with BM25's by Reciprocal Rank Fusion. The model is `reef_service::semantic`, the vectors
`index::vectors`, the fusion `index::fuse`, and the worker that keeps them in step
`service/semantic.rs`.

- **The model** (`semantic::model::Bge`) is a BERT encoder of 384 dimensions, pooled by its
  `[CLS]` token and L2-normalised, embedding four windows a pass, sorted by length so a batch is
  little padding. A query is led by bge's retrieval instruction; a window is not. It sits behind
  the `semantic::Embedder` trait, which the tests give a toy of their own (`Concepts`, a
  dimension a group of words that mean the same).
- **Its files are kept in shoal** (`semantic::weights`): `config.json`, `tokenizer.json` and
  `model.safetensors` of `BAAI/bge-small-en-v1.5` at a pinned revision, each checked against its
  pinned SHA-256 wherever it is read from, in a bucket of their own, `Models`, so no host keeps
  the files and every service over a cluster reads one copy. Each file is cut into chunks of at
  most 8 MiB, each an object at `BAAI/bge-small-en-v1.5/<revision>/<file>/<n>`, since a pool with
  no devices to stripe across, as the in-process pool's, keeps every object inline in its rows. A
  file is read chunk by chunk until one isn't there, and checked whole, so one cut off partway is
  written again. A service that finds none reads them from `[search] model`, else downloads them
  from Hugging Face, then keeps them. The model is built from their bytes. An external node
  binds `Models` to a pool as it binds `Attachments`, which `reef-shoal`'s checks require.
- **Windows** (`semantic::windows`): a document's title, description and body, its empty fields
  left out, joined by newlines, cut by bge's own tokenizer into windows of at most 510
  wordpieces, each after the first led by the title where it is at most 64 wordpieces. A
  document scores by its best window.
- **Vectors in memory** (`index::Vectors`), keyed by scope and link as BM25's documents are,
  never by BM25's slot, which a re-add or a compaction moves. Each document keeps its windows'
  vectors in one buffer and the hash of its text by the model (`semantic::text_hash`). A search
  scans every window brute force, about 2 ms over shoal/scans' 17,737. Dead windows are
  compacted once past 1,024 and outnumbering the live ones.
- **Vectors in the store** (`VectorRow`, `store/vectors.rs`): a row a document, in its scope's
  partitions, a plan's under the project and plan, the project's under the project and `""`, a
  user's own under `""` and the user, spread over 16 shards by a hash of the link so no read is
  bigger than a frame holds. A row names its model and text hash and is written over whatever
  its key held. A plan's, project's or user's removal takes its rows.
- **`index::Index`** wraps a project's `Bm25` and its vectors, so every write's documents pass
  through both. A document put is queued; one taken out drops its vectors at once and queues
  its row's removal, lending its vectors by text hash to a document of the same text put in the
  same write, such as a node moved to another plan.
- **The worker** (`Service::search_by_meaning`), which reef-serve and reef-app's server race
  beside what they serve, loads the model in the background, trying again every ten minutes,
  then waits to be woken by each index built and each write. Each pass
  (`Service::embed_pending`) of a project reads its kept rows first, once: a row whose model
  and hash match its live document is taken as it is, and one with no live document is dropped.
  Then it judges the queued documents 256 at a time under the index's lock, passing over those
  whose vectors hold their text's hash, taking a twin's vectors by hash, or a kept row's that
  matches, such as a user's note another project embedded. The rest are embedded sixteen at a
  time off the async threads, kept, and swapped in only where the document still holds the text
  they were cut from. A write never waits on the model.
- **A search** (`Service::search`) embeds its query only once its project holds vectors, then
  fuses BM25's best 100 and the vectors' best 100 (`query::fused`), both kept by the same
  `Filter`, so a hit by meaning is scoped as any other. Each document scores `1 / (60 + rank)` in
  each ranking it is in. A tie goes to the better rank, then to BM25's ranking, so a document
  not embedded yet that its words found isn't passed over. A hit's score is then its fused
  score, and one only its meaning found has no mark in its snippet, which opens its text. A query
  that can't be embedded is searched by BM25 alone.
- **glibc's malloc is tuned** (`semantic::tune_malloc`) by both servers' `main`, before any
  thread starts and unless `[search] semantic` is off: a 32 MiB mmap threshold, a trim threshold
  of `i32::MAX` and a 256 MiB top pad, so candle's tensors stop being mapped and faulted in afresh
  each op (note `candle-malloc`). X8's one arena is left out, since it slows every other
  thread's allocations.
- **What they free is given back on a timer** (`malloc::keep_trimming`, C213). With no trim
  threshold, every thread's arena kept its peak for good, so reef-serve's resident memory climbed
  to the sum of them. So every 30 s a thread of each server's calls `malloc_trim`, keeping the
  main heap's 256 MiB top pad as glibc's own trimming does: trimmed to nothing, the main heap
  faulted again on nearly every candle op. A thread arena's top is never trimmed, so each arena
  may still keep up to one 64 MiB heap of its last peak.

## Code search

Code is searched apart from knowledge (C206), as X11's spike chose
(`design/code-view.md#what-x11-found`): BM25 fused with bge-small's vectors of each item's
whole source. The documents are `index::code`, the indexes `service/code_search.rs`.

- **The documents** (`index::code::file_documents`) are every item an ingest kept but variants
  and fields, each a [`Kind::Code`](code:central/reef-service/src/index/documents.rs::Kind::Code) document of `Source::Code(<file>)` in `Scope::Project`, linked
  `code:<file>::<name>` or `code:<file>`. Its title is its path, its description its doc comments
  and its head on one line, and its body its own source: a container keeps its own lines, each
  searched item inside it left as its head. `facets.listed` is `<kind> <path>`, an impl block's
  its path alone, and `facets.head` leads its later windows.
- **BM25** ([`Index::build_code`](code:central/reef-service/src/index/project.rs::Index::build_code)) splits with [`Analyzer::code`](code:central/reef-service/src/index/analyze.rs::Analyzer::code), which follows each camel-case run
  with its parts and their byte ranges, in documents and queries alike, so a snippet marks a
  part. Knowledge's analyzer is unchanged.
- **Windows** ([`semantic::windows`](code:central/reef-service/src/semantic/windows.rs)): an item's text is `path\nsource`, each later window led by
  `path head`, whose wordpieces are counted on their own, as it isn't the text's opening.
  Knowledge's text, windows and [`text_hash`](code:central/reef-service/src/semantic.rs::text_hash) are byte-identical to before, so no kept vector was
  embedded again.
- **One index per project and branch** (`CodeSearch`), built on the first code search of a plan
  following the branch, its blobs read once as the code graph reads them, and moved to a new
  head in place: a file whose blob or module changed is read again and `replace_source`d, a gone
  one `remove_source`d, and a walker's new version reads every file. A search moves its index
  inline if it is behind; the worker moves each at the start of its code pass, woken by
  `add_code_commit` when the branch's index is built.
- **Let go once no search uses it** (C214). The server's minute sweep lets go of an index no
  search has used for an hour, though ingests move it until then, so a branch no longer searched
  holds nothing. shoal's holds about 150 MiB, and building it peaks 250 MiB above that. Its next
  search builds it again and reads its rows back by hash, embedding only items whose rows went
  meanwhile.
- **Vectors kept by text hash** in the `vectors` table under `(project, "#code")`, which no
  plan's name can be, each row linked by its hash as 16 hex digits, so there is no schema change.
  Items of one text share a row across commits and branches. On load every `#code` row of the
  project is read, and each item takes the row of its hash. A row whose hash no built index holds
  goes: on load, once an item embedded again no longer holds its old text, and once an item
  taken out leaves its text to none. A project's removal takes them, and its indexes go with it.
- **Behind knowledge.** `embed_pending` runs the knowledge pass, then the code pass, sixteen
  items a batch; before each batch it asks whether any knowledge index has work and gives way
  if so, and the write's own wake runs the worker again at once.
- **A search** ([`Service::search`](code:central/reef-service/src/service/knowledge.rs::Service::search) with `in code`, `search_code`) reads the branch a plan
  follows, else the project's own, and ranks by `index::code::ranked`, which the bench calls
  too: BM25's best 100 and the vectors' fused by RRF, k 60, through [`query::fused`](code:central/reef-service/src/index/query.rs::fused), or BM25's
  alone before any item is embedded. Each hit is given the plan searched, so nothing prints a
  scope for it. [`Service::code_find`](code:central/reef-service/src/service/code_graph.rs::Service::code_find) lists the Code view's names first ([`code_graph::Index::named`](code:central/reef-service/src/code_graph.rs::Index::named)),
  then the search's hits each as the box it opens ([`Index::target`](code:central/reef-service/src/code_graph.rs::Index::target)).

## Embedding progress

How deep each project's embedding queues are, how fast the worker drains them and how long its
batches take are sampled by the service (C207, `service/embedding.rs`), and the app's embedding
page charts them (`design/code-view.md#embedding-progress`). Nothing is kept in the store: the
last day's samples live in the process that took them, so a restart starts afresh, and each
server of a cluster samples its own worker.

- **A queue is a project's documents or its code** ([`reef_api::embedding::Queue`](code:crates/reef-api/src/embedding.rs::Queue)), as the
  worker drains them: its knowledge index, or every built branch of its code. A user's own notes
  sit in every project's index, so they count once a project.
- **The worker tallies each batch** it embeds: its windows (its vectors' length over the model's
  dimensions) and how long [`embed_documents`](code:central/reef-service/src/service/semantic.rs::embed_documents) took off the async threads, by queue, until the
  next sample takes them. A batch whose documents all took kept or lent vectors embedded nothing
  and isn't tallied.
- **What the worker took still waits.** The keys `take_pending` hands it are held in flight
  ([`Progress::in_flight`](code:central/reef-service/src/service/embedding.rs::Progress::in_flight)) until the guard drops, as it does once they are embedded, kept, queued
  again or the pass is cancelled, so the 256 documents a knowledge pass judges at once don't drop
  out of the depth while they embed.
- **Waiting is judged as the worker judges** ([`Service::sample_embedding`](code:central/reef-service/src/service/embedding.rs::Service::sample_embedding)): a queued or taken
  document whose text no vector of its index is of, by [`text_hash`](code:central/reef-service/src/semantic.rs::text_hash), nor for code any vector of
  its project's branches, counted once a text. Before the worker reads an index's kept vectors it
  can't tell what changed, so that index's queue is counted as `unread`, not waiting, and a
  restart draws no false spike. A document whose kept row matches is still counted until the
  worker reads the row, which it does in moments.
- **A sample never waits on a lock.** Each index is read with `try_read_owned`, and one being
  written keeps its queue's last figures. The texts are hashed off the async threads under the
  read, then the reads are let go before any window is cut.
- **Windows are cut once a text,** at most 512 a sample, each count kept by its hash while it
  waits; the rest are estimated at the mean of those cut, and the figure says so.
- **Sampled every 5 s beside the worker** (`search_by_meaning` races its loop against the
  sampler's), once the model is loaded, so nothing samples while search by meaning is off.
  Before the model loads the page says it is loading.
- **A range is read in buckets** ([`Service::embedding_progress`](code:central/reef-service/src/service/embedding.rs::Service::embedding_progress)) of whole samples, at most 360 and
  starting on a whole step: a bucket's depth is its last sample's, its rate the windows embedded
  over the time its samples cover, and its batch time the mean of its batches; a bucket with no
  sample has no figures. Where each queue stands is the newest sample's depth, the rate over the
  last minute, and the time left the windows waiting over the rate of every queue shown, since
  one model embeds them all in turn.
- **Each reader sees the projects they may read,** which to any signed-in reader is every
  project, as the front page lists them.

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
  reads its heading and text. A design choice, a session decision and a page's opening read
  their bodies alone, since their titles and descriptions are made from other text: a section's
  description is the headings above it, which would match under every section of a page.
- **Scoped and filtered by search's `Filter`,** over every live document in the index, under its
  read lock.
- **In a stable order** (`index::grep::ordered`), whatever slots the index holds them in: by
  scope, a plan's own first, then pages by path, nodes by id with each node's decisions after
  it, and notes by name, comparing runs of digits as numbers. A sort that keeps equal keys in
  order keeps a page's sections in page order.
- **Cut at the limit after the order.** Every matching line is counted into `matched`, and
  documents are returned until the limit's matches are. The last kept match keeps its trailing
  context, where a line that matched shows as a match, as ripgrep's `-m` shows one. Context runs
  up to the next match, so lines shared by two matches are returned once.

## Promotion

`Service::promote_merged` runs once `Service::set_plan_branch` has changed a plan's branch onto
its project's own (C174, `service/promotion.rs`). `Service::promote` decides one item, for
`reef promote`, `reef note promote` and the app ([Promotion](../central/using/promotion.md)).

- **The project's own branch.** A plan is on it if it follows no branch, or the branch that is.
  For a remote project that is `Remote::branch`. For a local one it is the branch its main
  worktree has checked out, read by `tree::head_of` off the async threads. The commit an
  item's history names is the plan's docs' commit: the remote's fetched commit of its branch,
  or the local HEAD or branch tip.
- **After the branch write, never inside it.** The branch change holds only the plan's write
  lock. A promotion writes the project's notes and pages, which take the projects' lock and
  every plan's write lock, so it runs once the change has landed. Each step takes its own
  locks.
- **Each item classed against the project's** (`Standing::judge`). An item saying what the
  project's of its name says, its flag aside, is the same, and only its base moves. One the
  project has none of is new. One whose base is the project's version now is an update. One
  whose base is older is a conflict. One with no base, where the project has one, is taken.
- **Listed first.** `Store::edit_items` writes each listed item's review, `if_absent` in effect,
  since it leaves an item with one alone, under the plan's write lock. It keeps a
  `ReviewAct::Listed` for each in the plan's history, `plan/<plan>`. So a promotion killed
  partway leaves its flagged items open on the list, and a second merge lists nothing again.
- **Then the flagged ones**, a note or a page that is new or an update, through the same path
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
    history.
  - Taking out a note or a page drops its row (`Store::drop_item`), single or by a whole-plan
    write. So one added again at its name has no base and no review.

## Notes that may be stale

A note linking a repo path is stamped by its writer's checkout and judged by the service (C177).

- **The stamp is a key of the note,** `NoteSpec.written`, a `NoteWritten`: the commit HEAD is
  at, and each repo path's object id in the worktree as `Checkout::snapshot` writes it, `git
  add -A` on a copy of the index, so uncommitted and untracked edits count. As a key, it rides
  through the row's JSON, the API, promotion, forks, export and import with no plumbing of its
  own. `reef::note::stamp` writes it on every `put`, `confirm` and memory brought in, over
  whatever the text said, and leaves it out of a note linking no repo path.
- **A repo path** is a `NoteLink::Path` as `reef_model::repo_path` reads it: less a leading
  `./`, a trailing `/` and a `#` heading or line. One from the root, a home or with `..` is
  none.
- **Judged in `reef_service::written`,** off the async threads, at the commit the plan's
  `Docs` name: the clone's fetched commit, a local branch's tip, or a working tree's HEAD. A
  remote project's clone keeps its branches' whole history (C185), since a depth-1 clone held
  its tip alone and so reached no note's commit once a later one was fetched.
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
  path of the plan's own notes, after the plan's other problems. Only the check route reads
  that, so a stale note never refuses a write. A repo that can't be read logs a warning and
  flags nothing, so no read fails on it.
- **Said in a line each:** `ls` adds `(stale: <path> changed, …)`, `get` a `# stale:` comment
  per path that a put passes over, a search hit `stale: …` beside its type, and `recall::line`,
  which next_task and SessionStart print, `stale` beside its type.

## Ties whose code changed

A note's `code:` links and a page's or a repo doc's sections' are stamped with their items'
fingerprints (C187) and judged by the service against the code it keeps (C188).

- **Judged from the store alone,** in `reef_service::tied` and `service/judging.rs`, at the
  newest commit ingested on the plan's branch (`Service::plan_code`), or a project's own for
  its pages and notes read apart from a plan. No repo is read, so a project registered by its
  URL is judged as a local one is.
  - A tie's watched print, its item's `sig`, or `body` for `?body`, is compared with the item
    of the stamp's name in the tie's file at that commit. The same print is fresh, reached or
    not, and a file kept unread is never judged.
  - A stamp's commit is reached by a walk back over the ingested commits' parents, stopping
    once each is found, or after 200,000 commits. A commit not ingested ends the walk on its
    line, so a stamp a rebase rewrote is never reached. One not reached isn't judged.
  - An item as it was at the stamp's commit is fresh: the writer's uncommitted edits haven't
    landed.
  - Anything else is `TieChange::Changed`, or `Gone` with no item, unless `Places::moved_to`
    finds the one item of its kind with its body print, else the one of its kind and own name,
    which makes it `Moved { to }`, a link that watches what the tie does.
- **Kept in memory** (`CodeCache`): each ingested commit's parents, which never change once it
  is kept, so a walk reads each commit once per process, and the places of the newest commit's
  items, read whole only when a tie's item is gone.
- **Where it shows:** `StoredNote.flagged`, `SearchHit.flagged`, `StoredTies.flagged` and
  `BookNote.flagged`, filled beside C177's `stale` by `Service::flag_note_ties` and
  `Service::flag_sections` in the same reads, and for a section hit by `flag_section_hits`.
  `Service::check` adds a problem for each flagged tie of the plan's own notes and of its
  pages' and repo docs' sections. Code that can't be read logs a warning and flags nothing.
- **Cleared by a stamp:** a note's `confirm` or put stamps its ties again, and `reef link
  confirm` sends a page's or a doc's sections with `TiesPut.confirm` naming those to stamp anew
  though their text is unchanged.

## A section's code in the app

The app opens the items a page's sections or a note tie, from the code central reef keeps
(C191).

- **A chapter knows where its ties are,** in `service/tied_code.rs`: a note's page is the
  nearest note of its name the reader reads (`Store::note_under`), and any other chapter is the
  plan's page at its path, else its project's, else a repo doc, as `Service::chapter` reads it.
- **`ChapterText.code`** carries each tied section's `SectionCode`, its items as `TiedItem`s in
  link order and the sections in page order, or a note's under the anchor `""`, judged as
  `Service::ties` and `flag_note_ties` judge them. `reef_render::tied::mark_headings` puts each
  page section's mark, a button naming its anchor in `data-code`, inside its heading, which the
  docs view's click handler opens the section's panel from. A section whose heading is gone is
  left out, as it is never judged.
- **`Service::tied_source`** reads one tie's item where its section is judged, at
  `judged_head`, by its stamp's name, or a moved one's new place by its link. A flagged one's
  diff runs from the item at its stamp's commit to today's with `reef_api::diff::line_hunks`,
  the CLI's capture differ moved into reef-api behind its `diff` feature, and `shift` numbers
  each side from its item's first line. The source is highlighted by `highlight::code_block`
  with its file's extension as its language.
- **`Service::confirm_tie`** stamps one tie: its link resolved at the commit the reader was
  shown, which must still be the judged head, as `Tie::from` its item with `Tie.commit` set to
  that commit. A section's goes through `Store::confirm_tie`, which rewrites that one row keeping
  its commit and text; a note's through `edit_note`, or `edit_wide_note` for a project's or the
  reader's own, over the version read. Judging takes a tie's own commit over its stamp's, so its
  siblings stand as they were, and `reef link ls` names it after the tie's fingerprints. A
  checkout's stamp has none, so `reef link confirm` and an edit reset it.

## Ties at commit

A node finishes with the sections that tie its code in step (C189), judged on the client from
the node's own checkout, so nothing waits on an ingest and the service gains no route.

- **The node's two sides** come from `capture::sides`: the base a capture diffs from (the
  start's tree, carried over what the base branch brought in, as `capture::take` finds it
  through the same `based`), and the worktree written as a seal writes it. `Checkout::files_at`
  reads either tree, and only the paths a grammar reads whose blob differs are candidates. With
  none, the service is asked nothing.
- **The stamps** are the plan's sections (`ties` of `PagesOf::Plan`, its pages' and repo docs'),
  its project's pages' (`PagesOf::Project`) and the notes the plan reads (`notes` of
  `NotesOf::Plan`, each `written.code`). Each candidate tie is resolved on both sides by a
  `tie::Resolver` over the tree's blobs, an unread file on either side saying nothing.
- **`tie::waiting`** is the rule, by `CodeLink::watched`, which `reef_service::tied` judges by
  too: none for an item the node added, none where the watched print is as the node found it,
  none where the stamp holds the print it watches now (an edit or a confirm since), else
  `Changed`, or `Gone` with no item.
- **`tie::untended`** gathers the sections with any tie waiting, each a `TiedPlace` whose
  `confirm` is the command that clears it. `reef link changed` lists them with
  `tie::listed_untended`.
- **Stop** (`hook::held_open`) asks `tie::untended` only in a loop's pane, on a turn no Stop
  hook kept going, once `task::due` names the node the worktree is on. Its reason,
  `tie::held_open`, joins C155's background work's in the one block; a failure to read the
  stamps is said in Stop's lines and holds nothing.
- **`task::tied`** is the finishing step next_task prints, after the work and before the node
  is marked done.

## Suggested ties

`reef link suggest` offers the ties a text's names ask for (C190), from the writer's checkout
alone, as `tie::suggest` builds them; the service gains no route, and nothing is kept of an
offer.

- **The repo's items** are every file of the tree a grammar reads, with the module
  `code::code_files` names it, as an ingest sends it (`read_commit` now shares it). The tree is
  the node's worktree as `capture::sides` writes it, or `Checkout::snapshot` where no node was
  started. Blobs are read one at a time and parsed across the host's cores: a whole parse of
  this repo is about 0.9 s in a debug build.
- **`suggest::Names`** keys each item by its plain name, `<T as Tr>::m` by its own name too,
  and a file's own module by its module's last part. A name is split every way into the
  modules it writes and an item's own name, and finds each item whose module holds the written
  modules in order (`within`), so a `pub use` that lifts an item past modules, as
  `index::Index` does, finds it too and makes the name ambiguous where another crate has one.
  The node's changed items (`changed_names`: new, or with another body print than the base's)
  are a second `Names`, which only chooses among the items a name finds, so a member's own
  name alone never finds one because the node changed it. Run on C190's own text, that rule and
  the next took its offers from about ninety, mostly noise, to about sixty, nearly all right.
- **`suggest::code_name`** reads a span: `::` paths of identifiers, a trailing `()` and a leading
  `crate::` dropped, `Type.member` as `Type::member`, a name of one part only if it is
  capitalised or holds an `_`, and a name std's prelude gives, alone, as std's. `reef_render::markdown::sections` now carries each section's code spans
  (`links::code_spans`, none in a fence, each marked if it is a link's text) and where it
  starts.
- **`suggest::offers`** is the rule: a span outside a link whose name the repo finds one item
  for, or several of which the node changed exactly one, and never an item its text ties
  already or a span before it asked for.
- **The node's own text** (`own_texts`): sections of each `.md` its diff changed whose trimmed
  text the base's same anchor lacks, outside a book whose `book.toml` runs reef's preprocessor
  (the plan's export), under `.claude/` and past a page at its path; every section of a
  plan's or a project's page whose newest history entry is at or after the record's
  `started_at`; and each note linking `node:<ID>`.
- **`suggest::accept`** rewrites the first span of the name outside a link with
  `suggest::linked` and puts a page through `page::put`, which stamps it; writes a doc and puts
  its sections' stamps from the worktree (`tie::sections_put`, which `page_ties` now uses
  too); or adds the link to a note's `links:` and puts it through `note::put`.
- **`task::suggested`** is the finishing step next_task prints, after what the node taught is
  put and before the commit. Stop holds nothing for it, since an offer left alone is a choice.

## In the loop

`reef::recall` hands the notes to a loop's sessions (C175), on the client's side, from the
notes and search routes alone:

- **next_task** (`task::hand_out`, every path a node is handed out by) reads the node once,
  prints it, its open threads, then `recall::for_node`'s notes, then the finishing steps. A
  failed read is said in a line rather than failing next_task, since the node is started
  already, and a service with no notes or search route gives nothing for that part.
- **Bearing** (`recall::bears_on`) is judged on the note's links against the node as its node
  file prints: a `node:` link by id, a page link against each of the node's `docs` (the same
  path, and the same heading where both name one), a repo path wherever the text names it whole,
  nothing of a path before it and nothing of a name after, so `crates/reef` matches
  `crates/reef/src/x.rs` but not `crates/reef-api`. A `note:` link bears on no node.
- **The search** is the plan's, for the node's title and why less `STOP_WORDS` and one-letter
  words (`recall::query_of`). The index keeps every word and BM25 scores each shared one, so
  without the list every note sharing a "the" would be a hit. It asks for 100 hits, since notes
  rank among nodes and pages, keeps those that are notes and not listed already, and takes five.
- **The index** (`recall::for_session`, from `loops::session_start`) reads the notes of the
  plan the pane's loop is held to, else the one the checkout picks, else the project's and the
  user's own, the project's hiding the user's of a name. `recall::index` lists them by type in
  the reference's order, then name, each description cut at 150 characters, and stops before
  `INDEX_CAP`, 6,000 bytes, well inside the 10,000 characters Claude Code keeps of a hook's
  context, saying how many more there are. It comes after the loop's and the skill's lines, and
  a failure to read it is logged to standard error and adds nothing.

## Memories brought in

`reef note import` (`reef::memories`, C176) puts a folder of Claude Code's memories as notes,
read on the client's side and written by one batch route:

- **Read on the client.** `read_memory` splits each `*.md` file's frontmatter
  (`reef_model::spec::split_frontmatter`) and reads `name`, `description` and `metadata.type`,
  or the top-level `type` older memories wrote, with `serde_yaml_ng`, leaving out Claude Code's
  own keys. A file with no frontmatter or no `name`, such as `MEMORY.md`, is passed over. A
  memory's name is made kebab-case by `slug`, and its type by `note_type`: `user` becomes
  `feedback` and `project` `finding`, and any of a note's own types is kept.
- **Links settled against what the scope may link.** `wiki_links` finds each `[[name]]` outside
  code blocks and spans, `[[name|shown]]` too. `settle` keeps one that names a memory brought in
  or a note the scope's links may name (a plan's own and its project's, else the scope's own) as
  a `note:` link and `[shown](note:name)` in the body, and turns the rest into code text, so no
  link leads nowhere.
- **Compared before it puts.** Each note is `new`, `update` over the scope's own note of its name
  at the version read, keeping that note's `promote`, or `same`, which is left out. Without
  `--apply` nothing is sent.
- **One batch, one judgement.** `--apply` sends every `new` and `update` as `NoteEdits` by
  `PATCH` to the scope's notes route. `Store::edit_notes_checked` and
  `Store::edit_wide_notes_checked` take each scope's lock once, refuse the batch if any note is
  stale or named twice, fold the edits over the notes as they stand and judge the result once,
  then write each in order, each kept in its own history. So notes linking each other in a
  cycle, which one put at a time refuses, land together. The single-note edits are batches of
  one, answered as a `NoteEdited`. A batch killed partway leaves the notes it wrote, and running
  the import again finds them `same` and puts the rest.
- **One change for a batch.** A batch of several notes publishes one `notes-changed`, or
  `own-notes-changed`, naming no note, and touches the index once a note.
- **An older service** answers `PATCH` with 405, which `Client::edit_notes` reads as `None`, so
  the import says the service needs upgrading.

## Benches

`examples/index_bench.rs` reads a project from the central reef the CLI's config names, writes
it into a fresh store, and times the index built by the first search of a fresh service over it
(`index-build-ms`), and the index alone from its documents (`index-only-ms`), over the twin and,
with `embedded`, an in-process pool. It then asks X7's twenty queries
(`spikes/x7-search/queries.toml`) of the index in hand each round, their p50 and p99 pooled:
its own top 10 (`search-ms`), the same with snippets (`search-hits-ms`), and through
`Service::search` of one plan (`search-service-ms`):

```sh
cargo run --release -p reef-service --example index_bench
cargo +nightly run --release -p reef-service --features embedded --example index_bench
```

`examples/semantic_bench.rs` measures search by meaning (C178) over X7's corpora as
`x7-search fetch` wrote them, so X8's answers' links resolve, with X8's sixty queries
(`spikes/x8-semantic/queries.toml`). It embeds each document with reef-service's own cutter and
model, read from the Hugging Face cache or `--model`, caching each document's vectors under
`central/target/bench/semantic` by its text's hash, so only the first run embeds shoal/scans'
twenty minutes. It prints where each query's answer falls in the fused top 10 and BM25's,
recall at 5 for each project and all sixty (`recall-at-5`), each project's queries embedded and
fused, p50 and p99 over three warm-up rounds then ten (`hybrid-search-ms`,
`hybrid-search-shoal-ms`), one node changed until a search finds it (`embed-update-ms`), and the
minor faults the embedding took:

```sh
cargo run --release -p reef-service --example semantic_bench
cargo run --release -p reef-service --example semantic_bench -- --project reef
```

`examples/code_search_bench.rs` measures code search (C206) over X11's commits, this repo at
`bd96cd5` and shoal at `dbfb82e2`, read through reef's own ingest, with X11's eighty queries
(`spikes/x11-code/queries.toml`). It makes each item a document and its index with the
service's own code, embeds each with its own bge-small, appending each item's vectors to
`central/target/bench/code-search` by its text's hash as it goes, so only the first run embeds,
about 45 minutes of CPU. It prints where each query's answers fall in the fused top 10 and
BM25's, recall at 5 by project, by style and over all eighty (`code-recall-at-5`), and each
project's forty queries embedded and fused with snippets, p50 and p99 over three warm-up rounds
then ten (`code-search-ms`, `code-search-shoal-ms`):

```sh
cargo run --release -p reef-service --example code_search_bench
cargo run --release -p reef-service --example code_search_bench -- --project reef --rounds 20
```
