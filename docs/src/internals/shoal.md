# Reaching shoal

reef-service starts a shoal pool in its own process, unless reef's config names an external node
or a cluster's members. The config is TOML at `$REEF_CONFIG`, else `$XDG_CONFIG_HOME/reef/config.toml`, else
`~/.config/reef/config.toml`. With no file there, every key takes its default.

```toml
[shoal]
address = "127.0.0.1:12100"   # an external node, or a list of a cluster's members; unset starts shoal in this process
user = "reef"                 # the user reef signs in to shoal as, with the file its password is in
password_file = "/etc/reef/shoal-password"
ca = "/etc/reef/shoal-ca.pem" # the authority over the nodes' client certificates, which turns TLS on
server_name = "shoal.internal"   # the name to ask a node's certificate for, if not the address's host
data = "/home/me/.local/share/reef/shoal"   # the in-process pool's data; default $XDG_DATA_HOME/reef/shoal
cores = 2                     # the in-process pool's shards
memory = "256MiB"             # each shard's memory budget

[api]
address = "127.0.0.1:12180"   # where the JSON API listens over HTTPS, and `reef` calls it: loopback only
certs = "/home/me/.local/share/reef/certs"   # reef's own CA and certificate; default $XDG_DATA_HOME/reef/certs
names = ["reef.example"]      # more names reef's own certificate covers

[api.tls]                     # other hosts, beside it
address = "0.0.0.0:12443"     # any address
cert = "/etc/reef/fullchain.pem"   # the certificate chain, as PEM, the server's own first; else reef's own
key = "/etc/reef/privkey.pem"      # its private key, as PEM

[remotes]
clones = "/home/me/.local/share/reef/clones"   # remote projects' clones; default $XDG_DATA_HOME/reef/clones
fetch_every = "5m"            # how often every remote project is fetched, in s, m or h; "0s" never
hosts = ["github.com"]        # the hosts a remote may be cloned from; default any
```

Only one process can open a data directory. `Service::shared` opens the process's service once,
however often it is asked, since `dioxus::serve` reruns its setup after every hot-patch. Stopping an
in-process pool cleanly takes up to 3 s.

An external node is `reef-shoal`, over a shoal config of its own (`reef-shoal/shoal.example.yml`).
Its data paths must be absolute, and never on tmpfs.

`Conf::load` refuses a `[shoal]` key it can't use as written: an address with no port, a user
without a password file or the other way round, a user, a password file, an authority or a server
name with no address to connect to, and a server name with no authority.

## A cluster

A cluster is several `reef-shoal` nodes, each with a `cluster` section
(`reef-shoal/shoal.cluster.example.yml`, and [A shoal cluster](../central/deploy/shoal-cluster.md)
for deploying one):

- **The client takes every member's address**, tried in order, and routes each write to its
  tablet's leader by the cluster's topology. It signs in by SCRAM as `shoal.user` with the
  password from `shoal.password_file`, and speaks TLS when `shoal.ca` names an authority.
- **Every read is at `Quorum`** (`client::builder`), in process too. On a cluster that is a
  barrier from the group's leader, so a read through any member sees every write acknowledged
  before it, as the store's read-then-conditional-write needs. A standalone node serves every
  level at `One`, so a pool pays nothing for it.
- **`reef-serve initialize` starts a cluster, once** (`cluster::initialize`). It waits for the
  members to be up, sends `Initialize` over them in the order `shoal.address` lists them, then
  `Activate` for the wire version this build speaks, since an object's commit is a conditional
  write that a cluster below wire 7 refuses. It waits for `Readiness` to admit writes. It sends
  each change under one operation id, again against the version read now on `StaleVersion`,
  and after a pause on `NotLeader` or `Unavailable`. It signs in as reef's user, which must be
  one of node 0's `cluster.admins`, since a change over the wire takes an admin.
- **A store over a cluster that isn't initialized is refused** as it opens
  (`cluster::refuse_uninitialized`), naming that command, rather than at its first write. A
  standalone node answers an admin read `Unavailable` ("not a cluster member"), and is ready as
  it is.
- **`reef-shoal` checks a member's config** too (`checks::check_file`). It refuses a member that
  signs no client in, and node 0 with no admins. It warns of an admin node 0 can't sign in, and
  of a client port or peer address off loopback without TLS.

Before shoal starts, either way, reef checks its config and names the fix for each problem. It
refuses a memory budget of 0, a relative or tmpfs data path, and a locked-memory limit under
512 KiB. It warns on a limit under 30 MiB for each shard and 30 more, below which glommio runs
without registered io buffers (`ulimit -l unlimited` lifts it).

```sh
cargo +nightly run --release -p reef-shoal -- serve --conf shoal.yml
```
