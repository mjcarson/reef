# Searching

`reef search` ranks what a project knows by BM25: its nodes, its pages' sections, each bullet of
a page's *Design choices*, the plans and questions sessions asked approval for, and its notes.
Each hit leads with its link, then its title, and a few words of its text under it with the
words it matched in bold.

```sh
reef search how the index is kept current     # the plan's knowledge, its project's and yours
reef search rustfmt --type gotcha             # only notes of one type
reef search scan --kind issue --status todo   # only nodes of one kind, at one status
reef search index --all-plans                 # every plan's, each hit naming its plan
reef search rows --scope project --limit 5    # one scope's alone, the best five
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
- **A node shows its status** and a note its type, after its title. A hit kept wider than the
  plan says where: `project`, or `mine` for your own. With `--all-plans`, each plan's says
  `plan <name>`.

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
| `--limit N` | the best N, from 1 to 100; 10 by default |

`--kind` and `--status` keep only nodes and `--type` only notes, so together they find nothing
and are refused. A group's status is its members', which a search doesn't work out: a group is
found by the status it writes, else as todo.

## With Claude Code

The MCP tool `mcp__reef__search` takes the same: `query`, `all_plans`, `scope`, `kind`,
`status`, `type`, `limit` and `plan`, and prints what `reef search` prints. It only reads, so a
session in plan mode searches without asking ([With Claude Code](claude-code.md)).
