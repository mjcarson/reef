# Known limits

What central reef can't do yet, and the plan's node for each where there is one.

- **What was written before sign-in was required names nobody.** Every caller signs in now, so
  every edit, start, capture, comment, session and test run names its user, but nothing written
  before that is backdated.
- **An author is shown by name.** A name reused after its user was removed reads as the same
  user, though the history keeps when each was added.
- **A fetch names nobody.** A remote project's fetch, by hand or on its interval, says when, not
  who asked.
- **Sign-ins aren't logged.** The users' log keeps adds, removals, passwords and revokes, but not
  who signed in or out, or when.
- **A cluster is set up by hand.** reefadm deploys shoal in reef's own process, which keeps one
  copy of the data on one disk, and backs up only that. A cluster of three keeps three
  ([A shoal cluster](deploy/shoal-cluster.md)), but is deployed, initialized and backed up by
  hand (C156).
- **A request in a failover fails.** When a cluster's node is lost, a request that reaches one
  of its tablets fails until they have elected new leaders, about ten seconds at shoal's
  defaults, and reef doesn't retry it for its caller.
- **A push secret is kept as it is.** A forge's signature is checked with the secret itself, so
  the store keeps it unhashed beside the remote's other fields, and a backup holds it.
- **A token key can't be rotated.** Every project's personal access token is sealed under
  `[remotes] token_key`, and a new key opens none of them, so replacing it means setting each
  token again with `reef project token`.
- **A token is readable while git runs.** The service hands it to git in its environment, which
  no other account can read, but the service's own account, and root, can read it from
  `/proc` while a fetch runs.
- **A token goes over https alone,** or plain http to the service's own host. A private repo
  reached over ssh still needs the `reef` account's own key.
- **A push past 2 MiB is refused.** A delivery whose body is larger is answered 413 and fetches
  nothing, so its push is seen at the next fetch on the interval.
- **A removal finds what names its rows.** Removing a project or a plan deletes everything found
  from its name, and the history of a node or page that was added and taken out before C119 is
  found by nothing, so it stays. A project registered, or a plan listed, later under the same
  name shows it for a node of the same id.
- **Plans can't be renamed.** List a new one and move its nodes there with `reef node move`,
  then remove the old one ([Removing a plan](projects/plans.md#removing-a-plan)).
- **A plan follows one branch.** A plan can't link docs on two branches at once: list a plan
  for each line of work instead.
- **No reverse proxy.** reef reads no forwarded headers
  ([What not to do](deploy/dont.md)).
- **The loopback port trusts its host for the first user.** Every caller signs in, on loopback
  too, but while reef has no user, anything on the host can add the first, who is an admin. A
  web page that DNS rebinding points at 127.0.0.1 is only redirected to `https://` at its own
  name, which reef's certificate doesn't cover (C80).
- **Docs in LFS or submodules.** A doc kept in LFS reads as its pointer, and a submodule's
  files aren't read.
- **The sign-in throttle forgets** on a restart.
