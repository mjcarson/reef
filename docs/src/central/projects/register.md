# Registering a project

## By its git URL

On a team server, register a project by its URL. The service keeps a clone of the branch it was
registered by, and of each other branch a plan follows ([Making a plan](plans.md#a-plan-follows-a-branch)),
and reads each plan's docs from the commit it last fetched of that plan's branch, so it needs
nobody's disk:

```sh
reef project add shop --url git@github.com:acme/shop.git              # its default branch
reef project add shop --url https://github.com/acme/shop --branch dev # or a branch of your choice
reef project add shop --url https://github.com/acme/shop --token-file - < shop.token # a private repo
reef project ls                    # shop  git@github.com:acme/shop.git (`main` at 6376987), registered by ada
reef project show                  # from a checkout: the project it belongs to
```

- **Any signed-in user can register a remote project.** Only an admin can register a remote
  that is a path on the server's host, `file://` or bare.
- **`[remotes] hosts`, if the config sets it,** lists the only hosts a remote may be cloned
  from.
- **A URL can't carry a user or a password,** nor be relative, nor use any transport but file,
  git, ssh, http and https.
- **A private repo over https takes a personal access token** with `--token`, asked for on the
  terminal, or `--token-file PATH`, read from a file's first line, or standard input's for `-`.
  `--token-user NAME` names the username it is sent as, else `x-access-token`. The user who
  registered the project, or an admin, sets it again with `reef project token`
  ([A personal access token](private-repos.md#a-personal-access-token)).
- **Every checkout finds it.** The CLI sends the URLs its checkout's remotes fetch from, and the
  service matches them by host and path, whatever their scheme, user, port or trailing `.git`.
  So `git@github.com:acme/shop.git` and `https://github.com/acme/shop` are one project.

## Fetching

- **On a push:** a project whose forge posts its pushes to reef is fetched within seconds of
  each one ([A push webhook](#a-push-webhook)).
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

### A push webhook

Give the project a push secret, then add a webhook to its repo on the forge that posts each push
to reef with that secret:

```sh
reef project hook --project shop          # a new secret, and the URL its forge posts to
reef project hook --project shop --remove # no secret: every delivery is refused
```

```text
`shop` has a new push secret:

  URL     https://reef.example.com:12443/api/v1/projects/shop/push
  secret  5f0c…e1a9
```

- **On the forge,** add a webhook for push events that posts JSON to that URL:
  - **GitHub, Gitea, Forgejo, Gogs and Bitbucket:** put the secret in the webhook's secret. The
    forge signs each delivery with it.
  - **GitLab:** put the secret in the webhook's secret token. GitLab sends it with each delivery.
- **The URL is at the address the forge reaches.** `reef project hook` prints the URL as this
  `reef` reaches the service. On the server's own host that is its loopback port, so give the
  forge the address of the `[api.tls]` listener instead, at the same path.
- **The forge must trust the service's certificate.** For a forge on the internet, serve a
  certificate from a public CA on `[api.tls]` ([Certificates](../deploy/certificates.md)).
- **The secret is shown once.** Each `reef project hook` makes a new one, and the one before it
  stops working, so update the forge's webhook to match.
- **Who may set it:** the user who registered the project, or an admin.
- **Every delivery the secret signed fetches the project.** That includes the forge's test ping
  and pushes to branches no plan follows, so the forge's delivery log shows each fetch's answer.
  A delivery the secret didn't sign is refused 401, as is one for a project that isn't there, is
  local, or has no secret, so the webhook says nothing about which projects there are.
- **The interval still runs** and catches up with any push a delivery missed, so `fetch_every`
  can be longer once every project's forge posts its pushes.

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
