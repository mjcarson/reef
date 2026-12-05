# Remote projects

A project can be registered by its git URL rather than a directory on the service's host, for a
service its users don't share a disk with. The service keeps a clone of the branch it was
registered by and of each branch a plan of it follows, and reads each plan's docs from its clone
at the commit it last fetched of that plan's branch. A node's changes still
come from the user's own checkout, as `reef take --here` and `reef node capture` read them there.
How to register one, reach a private repo and fetch it is in [By its git
URL](../central/projects/register.md#by-its-git-url).

- **The clone is bare and keeps history**, made by `git init --bare` in `[remotes] clones` and
  filled by the fetch every later fetch runs: each branch with its whole history, over its own
  ref, so a force-push is followed. A walk back from a tip reaches the commit a note was written
  at, so notes are judged as on a local project (C185). A clone made shallow before then, by a
  depth-1 fetch, is deepened by its next fetch with `--unshallow`, which git refuses for a clone
  that is whole already. Its directory is named by its project and the moment it was made, so a
  registration retried after a failure never meets the clone that one left. It needs git 2.29.
- **Each branch a plan follows is fetched on its own**, after the registered one, so one deleted
  from the remote holds up no other: it keeps the commit last fetched, and the fetch's answer
  says it failed. The registered branch failing fails the fetch, as it always has. The remote's
  row keeps each other branch's tip beside the registered one's, as a map in its JSON, so a row
  written before plans followed branches reads back with none.
- **A plan's branch is a row of its own** (`PlanBranchRow`), so `PlanRow` didn't change. A plan
  with none reads the registered branch. Setting a branch the clone lacks fetches it first, under
  the project's fetch lock, and one the remote hasn't is refused as `no-branch`.
- **Docs are read from git's objects at the commit the remote's row keeps for the plan's
  branch**, through gix, never a working tree. Every read of one moment sees one commit, and a
  fetch lands for readers only once its commit is written. A symlink is followed while it stays
  in the tree, and a submodule's files aren't read.
- **A fetch is asked for, or on an interval.** `reef project fetch` (`POST …/fetch`) fetches one
  project; `[remotes] fetch_every`, five minutes unless set, fetches every remote project, and
  the first round runs as the server starts. Each branch that moved is a `project-fetched` naming
  the plans that follow it, so only those plans' followers hear of it, and only their pages in the
  app reload.
- **A push is a fetch too** (C78). `reef project hook` (`PUT …/push-secret`) makes a project a
  push secret, 32 random bytes as hex, kept in the remote's row beside its tips, as JSON, so old
  rows read back with none. It is written under the project's fetch lock, and a fetch carries it
  over, since it writes the record it read. Its forge posts each push to `POST …/push`, the one
  write route the guard lets through with no token. The service judges the delivery by its
  `X-Hub-Signature-256` (or Gitea's, Forgejo's or Gogs's bare hex), an HMAC-SHA256 of the raw
  body that ring checks in constant time, or by GitLab's `X-Gitlab-Token`, compared by its
  SHA-256. A project that isn't there, is local or keeps no secret gets the same 401 as a bad
  signature. A signed delivery fetches the project as `reef project fetch` does, in a task of
  its own, so a forge that hangs up after its 10 s doesn't cut the fetch off. The body is held
  to axum's 2 MiB.
- **A private remote fetches with a personal access token** (C159). `reef project token`
  (`PUT …/token`, a `NewToken`) or a registration's `remote.token` gives a project one, the
  registrant's or an admin's to set, as a push secret is. It is checked first with
  `git ls-remote --heads` outside the fetch lock, so a token that doesn't reach the repo is a 502
  with git's message, and kept nowhere. Only an https remote, or plain http to a loopback host,
  takes one. `seal::TokenKey` seals it with ring's ChaCha20-Poly1305 under a random 96-bit nonce,
  its project and URL (`"{project}\n{url}"`) the associated data, so a sealed token copied into
  another remote's row opens for none. The key is 32 random bytes as hex in `[remotes] token_key`,
  made 0600 on the server's first start, outside the store's data, and its id is its SHA-256's
  first 8 hex digits. The row keeps a `SealedToken`, hex of nonce, ciphertext and tag, with the
  key's id, the username, and who set it when, beside the push secret, so old rows read back with
  none; a fetch carries it over, and `Remote` shows who and when alone. Each fetch, branch
  listing and registration opens it and hands git `GIT_CONFIG_COUNT=3`: `credential.helper` and
  `http.extraHeader` emptied, then `http.extraHeader=Authorization: Basic <user:token>`, as
  `actions/checkout` passes one, so no argument holds it. One sealed under a key the service
  doesn't have, or that doesn't open under the one it names, fails the fetch saying to set it
  again.
- **A link is checked against what was fetched.** A node linking a doc that isn't pushed and
  fetched yet is refused, so push, then `reef project fetch`, before linking a new doc.
- **A clone of the repo finds the project.** Every `reef` sends the URLs its checkout's remotes
  fetch from, users and passwords left out, and the service matches them by host and path,
  whatever their scheme, user, port, trailing `/` or `.git`. A directory in a local project's repo
  on the service's host finds that project first.
- **Git runs as the service's account.** A private remote without a token is reached through
  that account's ssh keys or credential helpers. A URL with a password, a user over http(s), or a relative path is
  refused, as is any transport but file, git, ssh, http and https, since every caller sees a
  project's URL and `ext::` would run a command. Git never prompts, and stops after 5 minutes.
- **A path on the service's host is an admin's to name,** with sign-in required, and
  `[remotes] hosts`, if set, names the only hosts a remote may be cloned from.
- **A removed project's clone goes with it** ([Removing a project](store.md#removing-a-project)),
  and only if it is a directory `[remotes] clones` holds, named as a clone is, so a local
  project's repo is never deleted.
- **Known limits:** moving `[remotes] clones` leaves the paths projects keep behind; a doc kept in LFS reads as its pointer; and with sign-in
  off, anyone who can reach the loopback port can have the service clone any repo its account
  can read, or read any directory with `--repo`.
