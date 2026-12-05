# Projects and remotes

- **Who registers what:** any signed-in user registers a project by a remote URL. Only an admin
  registers a directory on the server's host, or a remote that is a path there (`file://` or
  bare).
- **`[remotes] hosts`** limits the hosts any remote may be cloned from. Set it on a server whose
  account can read more than its users should.
- **`[remotes] fetch_every`** sets how often every remote project is fetched: `30s`, `5m`, `1h`,
  or `0s` for only when asked. Each fetch is of one branch, with its whole history, and git
  gives up after 5 minutes, so a repo whose history takes longer to fetch can't be registered.
- **A forge's push webhook** fetches its project within seconds of each push, once the user who
  registered the project, or an admin, gives it a secret with `reef project hook`
  ([A push webhook](../projects/register.md#a-push-webhook)). The forge posts to the
  `[api.tls]` listener, so it must reach that address and trust its certificate. With every
  forge posting, `fetch_every` can be an hour or more, left on to catch a delivery that failed.
- **A clone goes with its project.** Clones sit in `[remotes] clones`, named by project and the
  moment each was made, and removing a project deletes its clone
  ([Removing a project](../projects/register.md#removing-a-project)). Nothing else in that
  directory is ever touched.
- **Never move `[remotes] clones`.** Each project keeps its clone's path, so a moved directory
  strands them.
- **Private remotes** are reached by a personal access token each, which the user who registered
  the project or an admin sets with `reef project token` or on its card in the app, or through
  the `reef` account's ssh keys or git credential helpers ([Private repos](../projects/private-repos.md)).
  A token is sealed under `[remotes] token_key`, which never leaves the server: one lost or
  replaced makes every token fail its fetch until it is set again, saying so.
