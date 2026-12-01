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

`examples/index_bench.rs` reads a project from the central reef the CLI's config names, writes
it into a fresh store, and times the index built by the first search of a fresh service over it
(`index-build-ms`), and the index alone from its documents (`index-only-ms`), over the twin and,
with `embedded`, an in-process pool:

```sh
cargo run --release -p reef-service --example index_bench
cargo +nightly run --release -p reef-service --features embedded --example index_bench
```
