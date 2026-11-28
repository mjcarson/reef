# Goals

reef keeps a plan as markdown inside a project's docs. Central reef holds every project's plans
outside the projects themselves, in shoal, and this plan, `reef/central`, is the work of moving
there.

## Why

- **Plans clutter a project's docs.** Milestones, spikes and found work sit beside the pages
  that describe the code, and they are a poor home for planning that runs for months.
- **reef can't show a node's code.** Showing the diff behind each node needs the plan outside
  the repository, and the diff kept outside git too, since commits are squashed regularly.
- **Nothing keeps Claude busy.** Someone has to tell Claude which node is next, every time,
  and the order of ready work is whatever the plan happens to say.

## What

A local reef server, backed by shoal, holds many projects with several concurrent plans each.
Through it:

- the user orders the ready work, and Claude takes it in that order;
- a Claude session in the terminal is fed the next node, its context cleared: it plans in plan
  mode, the user answers its questions and approves the plan, Claude implements it, then
  resolves any open comments;
- each node keeps the diff that did its work, captured when it is done, and the user comments
  on the changed lines.

How it is held to that is in [Requirements](requirements.md).
