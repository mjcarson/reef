# In a container

`deploy/docker/Dockerfile` builds central reef all in one: reef-app's server with shoal in its
own process, serving the app and the JSON API on one port. It builds what `reefadm deploy`
builds, from the shoal and glommio commits `central/sources.toml` pins, and lays them out as a
reefadm release is laid out. GitHub builds it on each push to reef's `CentralizedPlanner` and
`main` branches and publishes it as `ghcr.io/mjcarson/reef`, so pull it, unless you need
another CPU class or a commit of your own. To run it on Kubernetes, see [On
Kubernetes](kubernetes.md).

## Pull the image

```sh
docker pull ghcr.io/mjcarson/reef:CentralizedPlanner
```

`.github/workflows/image.yml` builds it as [Build it yourself](#build-it-yourself) does, and
tags each image it pushes:

| Tag | What it names |
|---|---|
| a commit's first 12 hex digits | That commit's image, which never moves. `git rev-parse --short=12 <commit>` prints it, and `reef version` prints it as the stamp of the CLI inside. |
| `CentralizedPlanner`, `main` | The branch's newest image, which moves with each push. |
| `latest` | `main`'s newest. |

- **Pin a commit's tag where the release must stay put,** as a Deployment's must. A branch's
  tag pulls whatever was pushed last.
- **Not every commit has an image.** A push that changes only the docs, the plan or the spikes,
  which the image leaves out, builds nothing, and a push that follows another before its build
  ends replaces that build. The package's page,
  <https://github.com/mjcarson/reef/pkgs/container/reef>, lists the commits that have one.
- **It is built for `x86-64-v2`,** for `linux/amd64` alone: it runs on any x86-64 CPU with
  AES-NI, which shoal's hashing needs. For hosts that all have AVX2, build your own for
  `x86-64-v3`.

The examples below run `ghcr.io/mjcarson/reef:CentralizedPlanner`: name the tag you pinned
instead, or `reef` for an image you built.

## Build it yourself

From reef's root:

```sh
docker build -f deploy/docker/Dockerfile -t reef \
  --build-arg REEF_COMMIT=$(git rev-parse HEAD) \
  --build-arg REEF_COMMITTED=$(git show -s --format=%ct HEAD) .
```

- **`REEF_COMMIT` is required.** It stamps the CLI the server hands its users, which `reef
  version` prints and its updater orders builds by. The server hands out no CLI that isn't
  stamped. `REEF_COMMITTED`, the commit's time, is optional but orders updates.
- **`REEF_CPU` names the CPU class** the servers are built for, as `-C target-cpu`, with AES-NI
  on top, which shoal's hashing needs. The default, `x86-64-v2`, runs on any x86-64 CPU with
  AES-NI. Build with `--build-arg REEF_CPU=x86-64-v3` when every host or node has AVX2. The
  build log ends with `reef-serve version`, which lists the features the server was compiled
  for. Never `native`: the image would crash on an older CPU than the builder's.
- **The first build takes a while,** about as long as a deploy's: two toolchains, dx, and
  release builds of shoal and reef. The toolchains and the pinned checkouts are layers of their
  own, and cargo's registry and target directories are build caches, so a build after a change
  to reef rebuilds only reef. GitHub's build keeps the layers in its cache, but not cargo's, so
  each push there builds reef and shoal afresh.
- **The build fails if dx moves `central/Cargo.lock`,** as reefadm's does. It means the pins in
  `central/sources.toml` are out of step with the lockfile.

What the image holds:

| Path | What it is |
|---|---|
| `/opt/reef/app/server`, `/opt/reef/app/public/` | reef-app's server and the browser client it serves |
| `/opt/reef/bin/reef` | the stamped, static CLI, handed to users and run in the container |
| `/opt/reef/bin/reef-serve` | for `reef-serve recover` ([A lost admin](../admin/lost-admin.md)) |
| `/etc/reef/config.toml` | the image's config, which `$REEF_CONFIG` names |
| `/var/lib/reef` | the `reef` account's home (uid and gid 10001), and the one volume |
| `/usr/local/bin/reef-run` | the entrypoint: raises locked memory, then runs a command as `reef` |

## Run it

```sh
docker run -d --name reef \
  --ulimit memlock=-1 \
  --security-opt seccomp=unconfined \
  --hostname reef.example.com \
  -p 12443:12443 \
  -v reef-data:/var/lib/reef \
  ghcr.io/mjcarson/reef:CentralizedPlanner
docker logs reef                          # where it listens, and that it has no user yet
```

- **`--ulimit memlock=-1`:** shoal's runtime, glommio, registers 30 MiB of io buffers for each
  shard and 30 more, against the locked-memory limit, which a container keeps at 8 MiB or less.
  Without it the server starts without them, slower, and says so. The entrypoint raises the
  limit itself when the container has `CAP_SYS_RESOURCE` (`--cap-add SYS_RESOURCE`), as it does on
  Kubernetes.
- **`--security-opt seccomp=unconfined`:** glommio runs on io_uring, which Docker's default
  seccomp profile blocks. A profile of your own that allows `io_uring_setup`, `io_uring_enter` and
  `io_uring_register` beside the default's calls works as well. The host's
  `kernel.io_uring_disabled` must be 0. Without either, shoal's shards panic as they start with
  `Failed to register a probe … kernel should be at least 5.8`, whatever the kernel, and the
  server exits saying shoal failed to start.
- **`--hostname`** is a name reef's own certificate covers, beside `localhost`. Name the others
  in `[api] names` ([Certificates](certificates.md)).
- **The volume holds everything reef keeps:** the store, the clones, the certificates, the token
  key, and the `reef` account's `~/.ssh` and `~/.gitconfig`. It must be on a disk: shoal refuses
  tmpfs. A named volume or a directory on the host both do. One container at a time: a second
  over the same volume refuses to start.
- **The server runs as `reef`,** with no capabilities. The entrypoint starts as root only to
  raise the limit and to give a fresh volume to `reef`.
- **Only 12443 is published.** The loopback port, 12180, is the container's own, for its CLI.

## Add the first admin

Every caller signs in, and until a user exists, anyone on the container's loopback can add the
first, who is an admin ([The first admin](first-admin.md)). Add one as soon as it starts:

```sh
docker exec -it reef reef-run reef user add ada       # asks for a password twice
```

`reef-run` runs the CLI as `reef`, so anything it writes in the volume stays `reef`'s. Then copy
reef's own CA out for the users' CLIs and browsers, unless you serve a certificate of your own:

```sh
docker exec reef cat /var/lib/reef/certs/ca.pem > reef-ca.pem
curl --cacert reef-ca.pem https://reef.example.com:12443/api/v1/me      # {"required":true}
```

Each user names that file as `[api] ca`, and `https://reef.example.com:12443` as `[api] url`
([Point it at the server](../using/index.md#point-it-at-the-server)).

## A config of your own

Mount it over the image's. The keys are in [Configuring](config.md). Keep every path under
`/var/lib/reef`, and `[api] address` on loopback:

```sh
docker run … -v /srv/reef/config.toml:/etc/reef/config.toml:ro ghcr.io/mjcarson/reef:CentralizedPlanner
```

A certificate of your own goes in the same way: mount its chain and key, say at
`/etc/reef-tls`, and name them as `[api.tls] cert` and `key`. reef reads them only as it starts,
so restart the container after a renewal.

## Upgrades, backups and a lost admin

- **An upgrade is a new image over the same volume:** back up, pull it, by a newer commit's
  tag or by the branch's again, or build it, then `docker rm -f reef` and `docker run` the new
  one as before ([Upgrades](../admin/upgrades.md)). Shoal can't
  migrate a table yet, so a release whose schema changes a table needs a fresh volume and a
  plan's export and import ([When the store's schema
  changes](../admin/schema-changes.md)).
- **A backup is the volume, copied while the container is stopped** ([Backups](../admin/backups.md)):
  the store, the clones, the certificates, the token key and the account's ssh keys together.

  ```sh
  docker stop reef
  docker run --rm -v reef-data:/var/lib/reef -v /srv/backup:/backup --entrypoint tar \
    ghcr.io/mjcarson/reef:CentralizedPlanner -C /var/lib/reef -czf /backup/reef-$(date +%F).tar.gz .
  docker start reef
  ```

  To restore one, unpack it into an empty volume with `tar -xzf` the same way, and start the
  container on that volume.

- **A lost admin is recovered from the store** with the server stopped, since it holds the
  store ([A lost admin](../admin/lost-admin.md)):

  ```sh
  docker stop reef
  docker run --rm -it --ulimit memlock=-1 --security-opt seccomp=unconfined \
    -v reef-data:/var/lib/reef ghcr.io/mjcarson/reef:CentralizedPlanner reef-serve recover ada
  docker start reef
  ```
