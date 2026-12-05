# Searching

`reef search` ranks what a project knows by BM25 and by meaning: its nodes, its pages' sections,
each bullet of a page's *Design choices*, the plans and questions sessions asked approval for,
and its notes. Each hit leads with its link, then its title, and a few words of its text under it
with the words it matched in bold.
For an exact name, path or error text, [`reef grep`](#grep) matches the same documents line by
line, as ripgrep does. The app's plan bar searches both ways too, each hit opening what it names
beside the plan ([The app](app.md)).

```sh
reef search how the index is kept current     # the plan's knowledge, its project's and yours
reef search rustfmt --type gotcha             # only notes of one type
reef search scan --kind issue --status todo   # only nodes of one kind, at one status
reef search index --all-plans                 # every plan's, each hit naming its plan
reef search rows --scope project --limit 5    # one scope's alone, the best five
reef search flush --in docs                   # only page sections and their design choices
reef search which fn hashes a password --in code  # the code at the plan's head instead
```

```text
node:C170  Feature 170 A project's knowledge indexed (done)
  … reef-serve keeps an **index** per project of every plan's nodes, page sections, …
design/knowledge.md#design-choices-5:2  Built lazily, on a project's first search
  … It reads each plan's nodes, pages, decisions and notes, the project's pages and …
note:schema-pins (gotcha, project)
  A new table moves the schema id pinned in schema.rs …
```

- **The link is what to open.** `node:C170` is a node (`reef node get C170`), and
  `node:C70#decision-1` the first plan its sessions asked approval for. `design/store.md#rows`
  is a page's section (`reef page get design/store.md`), `…#design-choices-5:2` the second bullet
  of a *Design choices* section, and `note:schema-pins` a note (`reef note get schema-pins`).
- **Titles outrank bodies.** A node's title, a section's heading, a choice's bold lead and a
  note's name are weighted over a node's why and what, a note's description and the headings
  above a section, and those over a body's text.
- **Words match as stems.** Text and query are split at every character that isn't a letter or
  a digit, lowercased and stemmed, so "decisions" finds "decision" and "Running" finds "run".
- **And by meaning.** central reef embeds each document with bge-small-en-v1.5 and fuses that
  ranking with BM25's, so "where are passwords kept" finds a note about argon2 hashes that shares
  none of its words ([Search by meaning](#search-by-meaning)). A hit only its meaning found has no
  word in bold, and shows its text's opening.
- **A node shows its status** and a note its type, after its title. A hit kept wider than the
  plan says where: `project`, or `mine` for your own. With `--all-plans`, each plan's says
  `plan <name>`. A note whose linked repo paths changed since it was written says which, as
  `stale: <path> changed` ([Notes that may be stale](notes.md#notes-that-may-be-stale)).

## Search by meaning

A search ranks by BM25 and by bge-small-en-v1.5's vectors of each document, fused by their
ranks, so a question asked in other words than its answer still finds it (C178). On sixty
questions an agent would ask, BM25 alone put 0.650 of the answers in its top 5 and the two
fused 0.850 ([What X8 found](../../internals/knowledge.md#search-by-meaning)).

- **Each document is embedded once,** apart from the write that changed it, so a write never
  waits for it. Until a document is embedded, a search finds it by its words alone, and once a
  project's documents are, a search finds the nearest by meaning to any words, so even a word
  nothing holds lists hits.
- **Vectors are kept in the store,** so a restart embeds only what changed since. A project's
  first embedding takes a while: about two minutes for reef's own plan on a 16-core machine.
- **The model is kept in shoal too.** The first central reef to start with search by meaning on
  fetches it from Hugging Face and keeps it there, so every server over a cluster shares it.
  `[search]` in the service's config turns it off or names a directory to import it from
  ([The config](../deploy/config.md)).

## Searching code

`reef search --in code` searches the code instead of the knowledge: every item at the head of
the branch the plan follows, as `reef code ingest` last sent it ([Code](code.md)), by its words
and by its meaning (C206). A search with no `--in` never lists code, so the notes a node is
handed aren't buried under a repo's thousands of items.

```sh
reef search which fn reads a blob --in code   # an item by what it does, under any name
reef search read_blob --in code               # or by its name, whole or a part of it
```

```text
code:crates/reef/src/code.rs::read_blob  fn reef::code::read_blob
  … * `checkout` - The checkout the **blob** is in * `grammar` - The grammar that **reads** it * `**blob**` - The **blob**'s full id pub fn **read**_**blob**(checkout: &Checkout, grammar: &dyn Grammar, **blob**: …
code:crates/reef/src/git.rs::Checkout::blob  fn reef::git::Checkout::blob
  A **blob**'s contents, as a capture **reads** a file's side to outline it # Arguments * `object` - The **blob**'s full id pub fn **blob**(&self, object: &str) -> …
```

- **Each hit leads with its tie's link,** `code:<file>::<name>`, or `code:<file>` for a file's
  own module, as `reef link accept` and a note's `links:` take it, then its kind and its path,
  its module's then its name. Its snippet is from its doc comments and signature, or its
  source, whichever holds more of the words.
- **An item is its own text:** its path, its signature, its doc comments and its source. A type,
  a trait, an impl block or a module keeps only its own lines, each item inside it left as its
  signature, so it reads as an outline of what it holds. Variants and fields are searched within
  their type.
- **Names are split as well as kept whole.** `CodeView` is found by "code", by "view" and by
  "codeview", and `read_blob` by "read" and "blob", and the snippet marks the part that matched.
- **And by meaning,** as knowledge is ([Search by meaning](#search-by-meaning)): each item's
  whole source is embedded by bge-small-en-v1.5, in windows each led by the item's path and
  signature. On X11's eighty questions about this repo's and shoal's code, BM25 alone put 0.750
  of the answers in its top 5 and the two fused 0.863 ([Code search](../../internals/knowledge.md#code-search)).
- **A commit embeds only what it changed.** Vectors are kept by their text, so an item a commit
  left as it was keeps its vectors, on every branch. A repo's first embedding takes a while,
  about fifteen minutes for this one on a 16-core machine, and waits behind the knowledge's, so
  a note put meanwhile is embedded first. Until an item is embedded, a search finds it by its
  words alone.
- **A plan's search reads its branch,** and `--all-plans` the project's own. With nothing
  ingested there, it says to run `reef code ingest`. `--scope`, `--kind`, `--status` and
  `--type` keep knowledge, so with `--in code` they are refused, and grep reads knowledge alone.
- **The Code view's search field** lists the same hits after the names it finds ([The code
  graph](code.md#the-code-graph)).

## What a search sees

A search is scoped as a read is ([Notes](notes.md#scopes)):

- **A plan's search** sees the plan's own knowledge, its project's pages and notes, and your own
  notes. The nearest scope wins a name, so a plan's page or note hides the project's at the same
  path or name, and the project's note hides yours.
- **`--all-plans`** sees every plan's beside the project's and yours. No one plan is nearest, so
  only the project's notes hide yours.
- **Nobody else's own notes** are ever a hit, and nor is anyone's for a search no one signed in
  to.

## Filters

Filters leave hits out and never change a hit's score, so what is left keeps its order:

| Flag | Keeps |
|---|---|
| `--scope plan\|project\|mine` | the plan's own, the project's, or your own |
| `--kind KIND` | nodes of a kind: feature, issue, optimization, spike, question, milestone, refactor, docs, chore or generic |
| `--status STATUS` | nodes whose written status is todo, in-progress, done or blocked; an unwritten status is todo |
| `--type TYPE` | notes of a type: gotcha, recipe, finding, decision, reference or feedback |
| `--in WHAT` | one kind of document: `nodes`, `docs` (page sections and their design choices), `notes` or `decisions` (the plans and questions sessions asked approval for); or `code`, the items at the plan's head, which only `--in code` lists ([Searching code](#searching-code)) |
| `--limit N` | the best N, from 1 to 100; 10 by default |

`--kind` and `--status` keep only nodes and `--type` only notes, so together they find nothing
and are refused, as either is with an `--in` that keeps to other documents. A group's status is its members', which a search doesn't work out: a group is
found by the status it writes, else as todo.

## Grep

Search stems words and drops punctuation, so an exact name, path or error text is found by
`reef grep`. It matches a regex, or with `-F` plain text, against each line of the same
documents, and prints each match as ripgrep prints a file's, led by its link and line number:

```sh
reef grep -F schema.rs               # every line naming it exactly
reef grep -i -w etxtbsy -C 2         # whole words, any case, two lines either side
reef grep 'C1[0-9]{2}' --type gotcha # a regex, over notes of one type
reef grep next_task --all-plans      # every plan's, each plan's own line led by its plan
```

```text
node:C1:2:A new table moves schema.rs's pin.
node:C2:3:With C2, schema.rs is read.
note:schema-pins:3:Move the pin in schema.rs,
note:schema-pins:4:reef-serve.rs and reefadm's schema.rs.
```

- **ripgrep's flags:** `-i` ignores case, `-F` matches the pattern as plain text, `-w` only
  whole words, bounded where the pattern starts or ends with a letter, digit or `_`, and `-C N`
  shows N lines either side of each match, up to 20. A pattern that starts with `-` goes after
  `--`.
- **Printed as ripgrep prints:** `link:N:text` for a match and `link-N-text` for a line of
  context. With `-C`, `--` goes between groups of lines that don't meet. With `--all-plans`, a
  plan's own line leads with its plan, `central/node:C12:3:…`, since two plans may each have a
  `node:C12`.
- **What was written, numbered from 1:**
  - a node's title, then its why, what and details, then its body and criteria;
  - a note's name, description and body, so its body opens at line 3;
  - a section's heading, then its text;
  - a design choice's, a session decision's or a page's opening's text alone.

  The headings above a section are left out, so `Knowledge` doesn't match every section under
  that heading.
- **In the same order every time:**
  1. The plan's own lines, then the project's, then yours.
  2. Within each, pages by path, then nodes by id, each node followed by its decisions, then
     notes by name.
  3. Numbers in names count as numbers, so `C9` comes before `C10`.
- **Scoped and filtered as a search is**, by `--all-plans`, `--scope`, `--kind`, `--status` and
  `--type`.
- **At most 100 matching lines**, unless `--limit` asks for up to 1,000. A cut grep ends with a
  line saying how many matched in all.
- **A pattern regex can't read is refused**, with a caret under the fault:

  ```text
  grep can't read `schema(rs` as a regex (`-F` matches it as plain text):
  regex parse error:
      schema(rs
            ^
  error: unclosed group
  ```

## With Claude Code

The MCP tool `mcp__reef__search` takes the same: `query`, `all_plans`, `scope`, `kind`,
`status`, `type`, `in`, `limit` and `plan`, and prints what `reef search` prints. It only reads, so a
session in plan mode searches without asking ([With Claude Code](claude-code.md)).

`mcp__reef__grep` takes `pattern`, `ignore_case`, `fixed_strings`, `word_regexp` and `context`
for ripgrep's `-i`, `-F`, `-w` and `-C`, and the same filters, `limit` and `plan`. It prints what
`reef grep` prints, and only reads too.
