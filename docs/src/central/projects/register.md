# Registering a project

## By its git URL

On a team server, register a project by its URL. The service keeps a clone of the branch it was
registered by, and of each other branch a plan follows ([Making a plan](plans.md#a-plan-follows-a-branch)),
and reads each plan's docs from the commit it last fetched of that plan's branch, so it needs
nobody's disk:

```sh
reef project add shop --url git@github.com:acme/shop.git              # its default branch
reef project add shop --url https://github.com/acme/shop --branch dev # or a branch of your choice
reef project ls                    # shop  git@github.com:acme/shop.git (`main` at 6376987), registered by ada
reef project show                  # from a checkout: the project it belongs to
```

- **Any signed-in user can register a remote project.** Only an admin can register a remote
  that is a path on the server's host, `file://` or bare.
- **`[remotes] hosts`, if the config sets it,** lists the only hosts a remote may be cloned
  from.
- **A URL can't carry a user or a password,** nor be relative, nor use any transport but file,
  git, ssh, http and https.
- **Every checkout finds it.** The CLI sends the URLs its checkout's remotes fetch from, and the
  service matches them by host and path, whatever their scheme, user, port or trailing `.git`.
  So `git@github.com:acme/shop.git` and `https://github.com/acme/shop` are one project.

## Fetching

- **On an interval:** every remote project is fetched every `[remotes] fetch_every`, five
  minutes unless the config says otherwise, and once as the server starts.
- **On request:** run `reef project fetch` from a checkout, or `reef project fetch --project
  shop` from anywhere.
- **A doc link is checked against what was fetched.** Before linking a new doc, push it to the
  branch the plan follows, then `reef project fetch`. Until then a node linking it is refused. A
  doc that isn't merged yet can be a [page](pages.md) of the plan instead.
- **Each branch is fetched on its own.** `reef project fetch` says where each branch a plan
  follows moved to, and one deleted from the remote keeps where it was last fetched.
- **The app reloads** a plan's page when the branch it follows moves.

## By a directory on the server

For one person on one machine, or a repo that lives on the server's own host, register the
directory instead:

```sh
reef project add reef                         # the repo that holds the working directory
reef project add shop --repo /srv/git/shop    # or a directory named
```

The service reads its docs from that working tree as it stands, so nothing needs pushing. A plan
that follows another branch reads a worktree with that branch checked out, or else the branch's
last commit. Only
an admin may do this. A checkout on another host can't find a project
registered this way, since that project has no URL to match.

## Removing a project

An admin removes a project with everything it keeps:

```sh
reef project rm shop               # asks for `shop` to be typed on the terminal first
reef project rm shop --yes         # with no terminal to type it on, as a script does
```

- **Everything of it goes:** its plans with their nodes and pages, its queue, every work
  record, captured revision, comment, decision, attachment and test run, every history, the
  loops taking its nodes and every user's overrides for it or its plans. It can't be undone, so
  nothing goes until its name is typed or `--yes` is passed.
- **A remote project's clone goes too.** The repo a local project was registered by is never
  touched, and nor is the remote a clone was fetched from.
- **The app's front page** shows an admin **Remove** on each project's card, which asks
  **Yes, remove** or **Keep** first.
- **The admins' log keeps it.** `reef user log` says who removed it, and which plans went.
- **Its name is free again.** A project registered under it starts with none of the old one's
  plans ([Known limits](../limits.md)).
- **A removal cut off partway** leaves the project listed, with what it hadn't reached yet:
  remove it again to finish.
