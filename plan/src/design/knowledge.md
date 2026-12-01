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
- **Links name what it bears on:** node ids, page paths with an optional anchor, repo paths,
  and other notes. A link to a missing node, page, heading or note is a problem. Taking out a
  page or heading that a note links is refused, as it is for a node's doc link. A repo path
  isn't checked, since a note may outlive it ([C177](../overview.md)).
- **Linked as `note:<name>`** in a node's or a page's markdown, as `node:<ID>` links a node.
- **Put, read, listed and removed** by `reef note`, an MCP tool and a route. Each write is
  checked against the whole plan, as a node's put is.
- **Kept in history** under `note/<name>`, as a node's is under its id, and in the plan's
  activity.
- **Exported as files.** `reef export` writes each note to `notes/<name>.md`, with its keys as
  frontmatter and its body after. Import reads them back, so plain grep on a checkout finds
  them too.
- **A fact, not work.** Work found along the way is still a node. A note says what is so.

## Scopes

A note lives and dies with its plan unless it is kept wider ([C168](../overview.md)).

### Design choices

- **The project's notes under the empty plan name.** A project note is kept under `EVERY_PLAN`,
  which no plan can take, as `EveryonePreferencesRow` keeps everyone's preferences. A plan's
  read takes its own partition and its project's, both by known keys.
- **Personal notes in their user's partition,** keyed by user alone. They follow the user
  into every project, and no other user's read, list or search reaches them.
- **The nearest scope wins a name:** a plan's note hides the project's note of the same name,
  and the project's hides the user's.
- **What outlives what:** removing a plan leaves its project's notes, and removing a project
  removes them. Personal notes outlive any project.

## Project pages

A plan's design pages are its own, so the design a merged branch wrote is out of reach for
later plans ([C169](../overview.md)).

### Design choices

- **Kept as a plan's pages are,** in revisions, under the empty plan name.
- **Layered under the plan's.** A plan reads its own pages, over its project's, over its
  repo's files at its branch, so a plan's page at a path hides the project's.
- **Checked from every plan.** A project page's edit is checked against each plan of the
  project, so taking out a page or heading that any plan's node links is refused.
- **`reef page --project`** lists, reads, puts and removes them.

## Promotion

What a plan learned becomes the project's when its branch merges into the project's
([C174](../overview.md)).

### Design choices

- **Triggered by a branch change onto the project's own branch.** A plan moved onto the branch
  its project follows is promoted, whether by `reef plan branch <plan> --merged` or by any
  other branch change. A merge into any other branch promotes nothing.
- **Flagged ones go at once.** Notes and pages marked `promote` are copied to the project in the
  same write, each naming the plan, node and commit it came from.
- **The rest are listed for review:** the plan's other notes, its design pages, its done
  features and its known issues. `reef promote ls` lists them, and `reef promote` decides each
  one, or `--leave` leaves it. The app does the same. A decided item isn't listed again.
- **Copied, never pointed at,** as moving nodes copies ([Moving nodes](store.md#moving-nodes)),
  so removing the plan leaves what was promoted.
- **A promoted feature or issue becomes a register entry:** a row keeping its kind, number,
  name, what or why, and where it came from. The project's registers then list the work of
  plans since removed.
- **By hand at any time.** `reef note promote <name>` promotes one note once it is known to
  hold beyond its plan.
- **Kept in history,** under the plan's `plan/<plan>` and under each promoted item's own.

## The index

Shoal can't search text, and reef reads it by known partitions only, so the index is the
service's own ([C170](../overview.md), [X7](../overview.md)).

### Design choices

- **In memory, in reef-serve.** reef-serve is one process, and a shoal cluster is only its
  store. One index per project serves every request and is rebuilt from the store alone after
  a restart.
- **Built lazily, on a project's first search.** It reads each plan's nodes, pages, decisions
  and notes, and the project's notes and its users' notes, by their known partitions.
- **Kept current on the write path.** Each put, page edit, note write, kept decision and
  promotion updates the documents it touched, so the next search sees it with no rebuild.
- **A document for each thing a hit should open:**
  - a node, with its title, why, what, details, body and criteria as fields;
  - a page section, named `path#anchor` from its heading;
  - each *Design choices* bullet on its own, with its bold lead as its title;
  - each session decision;
  - each note.
- **X7 chooses the engine:** an in-house BM25 over an inverted index, or tantivy in RAM. They
  are measured over reef/central and shoal's plan for build time, query latency, memory,
  compile cost and ranking.

## Search

([C171](../overview.md), [C172](../overview.md), [X8](../overview.md))

### Design choices

- **BM25, titles over bodies.** Fields are weighted: title, then description, then body.
  Terms are lowercased and stemmed, so "decisions" finds "decision".
- **Scoped as a read is.** A plan's search sees its own knowledge, its project's and its
  user's. `--all-plans` searches every plan of the project. Another user's personal notes
  never appear.
- **Filtered** by scope, plan, node kind, note type and status.
- **Each hit leads with its link,** such as `node:C12`, `design/store.md#plans-branches` or
  `note:<name>`, then its title and a snippet with the matched terms.
- **Grep over the same documents.** `reef grep` matches a regex or a literal line by line,
  takes ripgrep's `-i`, `-F`, `-w` and `-C`, and prints as ripgrep does, each line led by its
  link and line number.
- **Read-only MCP tools.** `search` and `grep` are read-only, so a session in plan mode
  searches without a prompt. The CLI, the tools and the route print the same text.
- **Names stay with the canvas box.** Typo-tolerant matching of ids and titles stays in
  `reef_draw::search`. Semantic search waits on X8.

## In the app

([C173](../overview.md))

### Design choices

- **A Notes part in the Docs pane,** after the Registers part. It lists the plan's notes, the
  project's and the user's, by type, and follows writes without a reload, as the registers do.
- **A node's sidebar lists the notes that link it.**
- **A search panel** ranks the project's knowledge as `reef search` does, with a grep mode
  beside it. Each hit opens its node, page section or note, and the panel follows writes live.

## Notes in the loop

([C175](../overview.md), [C176](../overview.md))

### Design choices

- **next_task hands a node its notes.** It lists the notes that link the node, its docs or its
  paths, then the best few hits for its title and why, each by name and description, before
  the steps that finish it.
- **SessionStart gives the index:** the project's and the user's notes, one line each, within a
  cap, as Claude Code loads its own `MEMORY.md`.
- **A finish step asks what was learned:** any gotcha, recipe or finding worth a note, marked
  `promote` if it holds beyond the plan.
- **The skill says which goes where:**
  - project knowledge, which any session in any checkout would want, goes to reef;
  - what holds only on this machine goes to Claude's memory;
  - work found goes to a node.
- **Memories brought in.** `reef note import <DIR>` reads Claude Code memory files and lists
  what it would put. Their `name`, `description`, `metadata.type` and `[[links]]` become the
  note's keys. `--apply` puts the chosen ones as one batch.

### Open questions

- Which engine serves the index best ([X7](../overview.md)).
- Whether embeddings find what agents ask enough better than BM25 to be worth a model
  ([X8](../overview.md)).
- How a note that names a path learns that the path changed ([C177](../overview.md)).
