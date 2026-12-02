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

## Promoted entries

A plan's register lists its own nodes, so once the plan is removed, its delivered features and
known issues would go with it. Promoting a done feature or an issue keeps it as one of its
project's register entries ([Promotion](../central/using/promotion.md)). An entry keeps what
the node was when it was promoted:

- its kind, number and name;
- whether it was done, and its what if it was, else its why;
- the plan, node and commit it came from.

On central reef, each plan's register of a kind lists the entries other plans promoted after its
own nodes, under **From merged plans**, each with the plan and node it came from. The entries of
the plan's own nodes it still has aren't listed twice. A plan with no node of a kind still gets
that kind's chapter if another plan promoted an entry of it. Removing a plan leaves its entries,
and removing the project removes them.

```sh
reef register ls                 # feature 12  Rows  (from app/C12, done)
reef register ls --kind issue
```

`reef export` leaves them out, since a book's registers are drawn from its own nodes.
