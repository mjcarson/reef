# Requirements

What central reef holds to, decided before its milestones and the spikes that settled them,
toward its [Goals](goals.md).

1. **Local first, shared later.** A single-user server on localhost reads repos from local
   paths and runs shoal standalone. Users, sign-in and remote repos are an optional later group
   ([M10](milestones/m10.md)).
2. **Shoal is the source of truth.** Nodes are written through a `reef` CLI and MCP tools that
   take the same YAML keys as today's frontmatter, and through the app. mdbook plans import into
   it and export back.
3. **Terminal first.** A reef MCP server and a Stop hook feed the user's normal Claude Code
   session. reef never owns the session: it clears the context between nodes by typing `/clear`
   into the session's own zellij or tmux pane, or asks the user to
   ([X4](design/feed-loop.md#what-x4-found)). Answering Claude's questions and approving its
   plans in the app comes later and is optional ([M9](milestones/m9.md)).
4. **This plan lives in central reef.** It is `reef/central`, and `plan/`, apart from `docs/`,
   is its export, written back over itself by `reef export plan --replace` in the change that
   edits it ([C29](milestones/m6.md)).
5. **The user orders the work.** Whether a node is ready still comes from its `needs`. Among
   ready nodes, a queue the user orders decides what Claude takes next. The queue is per
   project and spans its plans. It is set from the CLI first and by dragging in the app later
   ([M5](milestones/m5.md)).
6. **The UI is a Dioxus 0.7 fullstack app.** `reef-app` runs on axum. The same server answers a
   plain JSON API for the CLI, the MCP server and the hook. Both go through one service layer,
   the only code that touches shoal. The app draws the plan with Dioxus components of its own
   ([C55](design/app.md#the-canvas-in-dioxus)), from reef-draw as reef-view does, after first
   mounting the existing viewer ([X6](design/app.md#what-x6-found)). mdbook-reef and its viewer
   stay, as the static mode.
7. **reef keeps each node's changes.** Commits are squashed regularly, so git is only read and
   never used to store them. reef's CLI reads it in the node's local checkout, and nothing is
   pushed or fetched. A node's diff runs from where it started, carried over what its base
   branch brought in since. Nodes worked on at the same time each get their own worktree
   ([X3](design/code-and-comments.md#what-x3-found)).
8. **Shoal in-process, unless an external node is configured.** The server starts shoal itself
   by default, and connects to a separate shoal node when its config names one
   ([X1](design/architecture.md#shoal-in-the-build)).
