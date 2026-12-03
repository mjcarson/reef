# Joining a central reef

This guide sets up a user's machine for a central reef someone else runs. It fetches the CLI
from the server, signs in, and sets a checkout of a project's repo up for Claude Code. The
recording joins europa, the central reef that holds reef's own plan and shoal's, as `demo`.

![Fetching reef from europa, signing in, and setting a checkout of shoal up for Claude Code](../media/casts/join-central.cast)

## What your admin hands you

- **The server's URL,** such as `https://europa2:11443`. Its port for other hosts is
  `[api.tls]`'s, 12443 unless it was deployed with another.
- **Its CA certificate,** if its certificate is reef's own rather than one the system trusts.
  reefadm leaves it at `/etc/reef/reef-ca.pem` on the server ([Certificates](../central/deploy/certificates.md)).
- **A user and a password.** An admin adds you with `reef user add NAME`
  ([Users and tokens](../central/admin/users.md)).

## Fetch the CLI

```sh
mkdir -p ~/.local/bin ~/.config/reef && cp ~/Downloads/europa-ca.pem ~/.config/reef/
curl --cacert ~/.config/reef/europa-ca.pem -o ~/.local/bin/reef https://europa2:11443/api/v1/client/reef
chmod +x ~/.local/bin/reef && reef version
```

The server hands out the `reef` its release was built with, a static binary for any x86-64
Linux, with no sign-in needed. It keeps itself at the server's version: once the server is
upgraded, the next `reef` you run replaces itself ([Keeping reef up to date](../central/using/updates.md)).
`~/.local/bin` must be on your `PATH`.

The one binary is the CLI, Claude Code's MCP server (`reef mcp`) and its hooks (`reef hook
…`). Without a server to fetch it from, build it on stable Rust:
`cargo install --locked --git https://github.com/mjcarson/reef --branch CentralizedPlanner reef`.

## Point it at the server and sign in

```sh
cat > ~/.config/reef/config.toml <<EOF
[api]
url = "https://europa2:11443"
ca = "$HOME/.config/reef/europa-ca.pem"
EOF
reef login --user demo             # asks for the password
reef whoami                        # `demo`, at https://europa2:11443
```

`reef login` keeps a token, never the password, in `~/.config/reef/credentials.toml`, readable
only by you ([Signing in](../central/using/sign-in.md)). Every `reef` you run, Claude Code's
included, signs in with it.

## Find your project

```sh
git clone https://github.com/mjcarson/shoal && cd shoal
reef project show                  # shoal  https://github.com/mjcarson/shoal (`main` at 6a82d7f)
reef plan ls --long                # its plans, what each is at, and who works on what
reef next                          # what is ready to start, the queue's first
```

reef finds the project from the URLs your checkout's remotes fetch from, so any clone works,
whatever its path or scheme. Where a project has several plans, the checkout's branch picks one
([Finding work](../central/using/finding-work.md)).

## Set the checkout up for Claude Code

```sh
reef claude install
git add .mcp.json .claude/settings.json .claude/skills/reef
git commit -m "Set the repo up for reef"
```

It writes reef's MCP server into `.mcp.json`, its hooks into `.claude/settings.json`, the skill
that says how to keep the plan in step with the work into `.claude/skills/reef`, and git's
post-commit, post-rewrite and post-merge hooks, which capture each commit as the work of the node
it is for and send its code to central reef. Commit the first three, so every clone and worktree has them
([Setting a repo up for Claude Code](../central/projects/claude.md)). Then, in Claude Code,
`! reef start` feeds the session the queue's nodes one at a time
([With Claude Code](../central/using/claude-code.md)).

## Open the app

The server's URL in a browser is the app: every project and plan, live. Sign in with the same
user and password.

![europa's front page: each project, its plans, what is in progress and who is on it](../media/shots/app-explorer.png)

[The app](../central/using/app.md) walks through it, and [A first plan](tour.md) makes a plan
of your own.
