# Registers

A node's [kind](nodes.md#a-nodes-kind) lets a page list the plan's work as shoal's books keep
theirs: its features delivered and planned, its issues resolved and open. A fence naming a kind
draws a register of the plan's nodes of that kind:

````markdown
# Features

```reef
register = "feature"
```
````

It draws two lists, the kind's done nodes first, each under its heading with how many it
holds:

| Kind | Done | Open |
|------|------|------|
| feature | Delivered | Planned |
| issue | Resolved | Open |
| optimization | Taken | Open |
| spike | Reported | Open |
| question | Decided | Open |
| milestone | Delivered | Ahead |
| refactor, docs, chore | Done | Open |

Each row gives the node's number, for a numbered kind, its name, linked to its node, its
status, and its what if it is done or its why if it is open. A numbered kind's rows are in
number order, any other kind's in the plan's. A node that isn't done is open, whatever else its
status says, so blocked and in-progress work is listed with the rest, its badge telling it
apart.

A register takes its kind alone: `register` beside a view's keys (`root`, `focus`…) is a
problem, and so is a word that names no kind. It draws in a book's page, where each name leads
to the chapter its node is written in, and in central reef's docs, where each name opens its
node.

## A plan's registers

On central reef a plan's docs end with a **Registers** part, a chapter for each kind its nodes
have, generic aside, at `registers/<kind>.md`. Each chapter is the fence above under its kind's
name, and follows the plan: a node set done moves to its done list with no reload. A plan page
at that path replaces the chapter, and is listed there instead of with the pages. A summary the
plan names may list a register's chapter itself, and the part then leaves it out.

`reef export` writes the same chapters into the book, listed last in its summary under
`# Registers` ([Keeping an export in git](../central/projects/export.md)), so a book built
from an export has them too.
