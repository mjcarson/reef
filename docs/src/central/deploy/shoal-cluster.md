# A shoal cluster

Three `reef-shoal` nodes, each on a host of its own, keep three copies of every row reef
writes, so a lost disk or a lost host loses nothing, and reef serves on with any one node down.
reefadm doesn't deploy a cluster yet, so this page is the steps by hand.

## What it needs

- **Three hosts**, each with a disk for its node's data, never tmpfs. Each node reaches the
  others on two ports, data (`12001`) and control (`12002`). reef's host reaches every node on
  its client port (`12000`).
- **One build of `reef-shoal`** on every host, from the same commit as the reef-serve or
  reef-app that uses the cluster ([An external shoal node](external-shoal.md) builds and
  installs it). A node with another schema is refused at the hello, by the client and by its
  peers.
- **Certificates.** Each node serves its clients over TLS, with a certificate that names the
  address reef connects to, signed by an authority reef trusts. Each node also needs a peer
  certificate bound to its node id, signed by the cluster's authority, for the lanes between
  nodes. shoal's deploying guide, in its Certificates section, says how to issue them. A node's
  id comes from `reef-shoal claim --conf /etc/reef/shoal.yml`, which claims the directory as
  the first start would and prints the id, without starting anything.

## Each node's config

Start from `central/reef-shoal/shoal.cluster.example.yml`, which is node 0's config. Nodes 1
and 2 use the same file with three changes:

- `cluster.bootstrap: true` comes out, and `cluster.seeds: ["10.0.0.1:12002"]` goes in its
  place: node 0's control port, never its data port.
- `cluster.advertise` is the node's own address.
- `networking.tls` and `cluster.tls` name the node's own certificates.

The keys reef depends on:

- **`auth.required: true`, with a `reef` user under `auth.users`** on every node, with the same
  password on each. Every client signs in, reef included.
- **`cluster.admins: ["reef"]`** on node 0. `reef-serve initialize` signs in as reef's user to
  initialize the cluster, which only an admin may do.
- **`cluster.replication_factor: 3`**, the default: three copies of every tablet.
- **The `Attachments` bucket bound to a pool**, as on a single node. Its objects are kept inline
  in the bucket's rows, and those rows are copied like any other, so one copy in the pool is
  three in the cluster.

The cluster's policy is node 0's file's: `replication_factor`, `control_voters`, `admins` and
the pools. Node 0 commits it at its first start, and the joiners ignore their own copies. Set it
before that first start. Changing it afterwards is an admin operation.

Before shoal starts, `reef-shoal` checks the file:

- It refuses a cluster member that signs no client in.
- It refuses node 0 with no `cluster.admins`.
- It warns of an admin that node can't sign in.
- It warns of a client port or a peer address off loopback without TLS.

## Start it, then initialize it

1. Run each node as `reef-shoal.service`, as [An external shoal node](external-shoal.md) does
   on one host, with `LimitMEMLOCK=infinity`.
2. Start node 0, then the others. Node 0 mints the cluster, and each joiner joins it through
   node 0's control port.
3. On reef's host, write `[shoal]` (below), then initialize the cluster once:

   ```sh
   sudo -u reef reef-serve initialize --conf /etc/reef/config.toml
   ```

   It waits until as many members are up as `shoal.address` lists (`--nodes N` for another
   count). It places the tablets over them, in the order the list names them. It then activates
   the wire version this build speaks, and waits until the cluster admits writes:

   ```
   reef-serve: 2 of 3 members up: 10.0.0.1:12000, 10.0.0.2:12000
   reef-serve: initializing over 3 nodes: 10.0.0.1:12000, 10.0.0.2:12000, 10.0.0.3:12000
   reef-serve: activating wire version 22
   reef-serve: shoal's cluster admits writes
   reef-serve: placed the tablets over 3 nodes: 10.0.0.1:12000, 10.0.0.2:12000, 10.0.0.3:12000
   ```

   Run again, it says the cluster is initialized already and changes nothing.
4. Start reef. A reef started over a cluster that isn't initialized refuses to start, naming
   `reef-serve initialize`.

Before step 3, rolling back is stopping every node and deleting its directory. After it, the
cluster exists, and a node is added or replaced by shoal's own operations, never by a second
initialize.

## reef's config

```toml
[shoal]
address = ["10.0.0.1:12000", "10.0.0.2:12000", "10.0.0.3:12000"]
user = "reef"
password_file = "/etc/reef/shoal-password"   # the password on its first line, readable by reef alone
ca = "/etc/reef/shoal-ca.pem"                # the authority over the nodes' client certificates
server_name = "shoal.internal"               # only if the certificates name something else
```

- **`address` lists every member.** reef connects to the first that answers and then routes
  each write to its tablet's leader itself, so one address works while that node is up. The
  list lets reef start with any one of them down.
- **Every read is at `Quorum`.** A read through any member sees every write acknowledged before
  it began.
- **`data`, `cores` and `memory` are ignored**, as with one external node. `reef-serve recover`
  runs while the service does.

## When a node is lost

- **Two of three serve on,** once the lost node's tablets have elected new leaders. That takes
  one and a half to two times `cluster.primary_failover_after`, which is 5 s unless node 0's
  file says otherwise: about ten seconds. Meanwhile a request that reaches one of those tablets
  fails, and a client sees the error and can send it again. A shorter `primary_failover_after`
  on node 0, before its first start, shortens the window, and makes a slow node likelier to be
  taken for a lost one.
- **A node restarted over its directory rejoins** and catches up on what it missed.
- **A node whose disk is lost is replaced**, by shoal's runbooks: add a new node, then remove the
  lost one. Its copies are made again from the other two.
- **With two of three down, nothing is written** until one of them is back.

## Backups

`reefadm backup` backs up a store in reef's own process alone, and refuses a cluster. A
cluster's rows are on its nodes, and shoal backs them up with its own backup operations, which
shoal's runbooks describe. Back up `/var/lib/reef/clones` and `/var/lib/reef/certs` on reef's
host as well: the clones can be fetched again, but reef's own certificate can't be made again
as it was.
