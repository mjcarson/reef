# A first plan on central reef

This guide makes a plan and works through it from the CLI. It puts a group of three nodes, has
a bad put refused, queues and starts a node, and finishes it. The recording runs it on europa as
`demo`, in a plan of its own in shoal's project, `shoal/tour`, so shoal's own plan is never
touched.

![A plan made on europa, its nodes put and checked, a node queued, started and finished](../media/casts/tour-central.cast)

It starts in a checkout signed in to the server, as [Joining a central reef](join.md) leaves
one.

## A plan

```sh
reef plan new tour --branch main
reef plan ls
```

A project holds any number of plans, and each follows a branch of the project's repo: the
branch whose docs it reads, and the one a checkout on it picks. `tour` follows `main`, so a
checkout of `main` works in it without naming it. Elsewhere, `--plan tour` names it
([Making a plan](../central/projects/plans.md)).

## Nodes

A node is YAML with the keys a book's frontmatter takes. A group can hold its members inline,
and each goes in as a node of its own:

```yaml
id: docs
title: Docs for the scan API
nodes:
  - id: T1
    title: T1 The scan API's reference
    description:
      why: The scan API has no reference page.
      what: Each scan call has a page with its arguments and errors.
    acceptance:
      - feature: Every public scan call has a reference page
  - id: T2
    title: T2 A scan tutorial
    needs: [T1]
    description:
      why: A new user has no worked example of a scan.
      what: A tutorial takes a scan from its first call to its last page.
```

```sh
reef node put ~/tour.yaml          # put `docs`, `T1` and `T2` at version 1
```

## Every write is checked

A put is checked against the whole plan, and one that would add a problem writes nothing. T3
names a need the plan doesn't have:

```text
$ reef node put ~/t3.yaml
reef: the put was refused, since it would add these problems to `shoal/tour`:
  shoal/tour/T3: needs `T9`, which is not a node
```

Fixed, it goes in, and `reef check` finds nothing wrong. To change a node, get it, edit it and
put it back. Its `# version:` line makes a put over someone else's change fail as stale rather
than lose it ([Changing the plan](../central/using/changing.md)).

## What is ready, and in what order

```sh
reef next                          # T1 ready; T2 waits on T1, T3 on T2
reef queue add T2 --top            # take T2 first, once it is ready
reef queue ls
```

Ready is derived: a node is ready once everything it needs is done. The queue is your order of
work over it. `next` and a terminal loop take the queue's ready entries first
([Finding work](../central/using/finding-work.md)).

## Work, and finishing it

```sh
reef take T1 --here                # T1 started in this checkout, and in progress
reef accept T1 1 met --test "by hand: each call's page read through"
reef status T1 done
reef next                          # T2 is ready, queued first
reef node log T1                   # who changed it, when, and how
```

`take --here` records where T1's work starts, so the commits made for it are captured as its
own and the app shows their changes ([Recording work](../central/using/recording.md)). Each
criterion is set met or unmet with the test, screenshot or cast that shows it, and done marks
the node finished. A group is done when its members are.

## In the app

The same plan in europa's app, T1 done with its criterion met, T2 ready and first in the queue:

![shoal/tour in europa's app, T1's sidebar open](../media/shots/app-tour.png)

Claude Code does all of this through reef's MCP tools, and `! reef start` feeds a session the
queue's nodes one at a time ([With Claude Code](../central/using/claude-code.md)).
