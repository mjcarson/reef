# Deploying a central reef

This guide stands a team server up from nothing with reefadm: reef-app as a system service
under an account of its own, HTTPS for other hosts, and its first admin signed in. The recording
deploys onto `reef-demo`, a fresh Ubuntu 26.04 host that ssh reaches, from the machine that
builds it.

![reefadm installed, then a team server deployed on a fresh host, its status, and its first admin signed in](../media/casts/deploy-central.cast)

## What you need

- **A server:** Ubuntu 26.04 x86-64 with systemd, and an account that can `sudo`. It needs no
  toolchain: reefadm builds elsewhere and ships what it built.
- **A machine that builds:** Ubuntu 26.04 x86-64 with about 15 GiB free, Rust through rustup,
  and ssh to the server with a key or an agent. reefadm installs the rest after asking: git,
  build-essential, `musl-tools`, the pinned nightly and dx. Deploying on the server itself makes
  it the machine that builds.

## Install reefadm

```sh
env -u RUSTFLAGS cargo install --locked --git https://github.com/mjcarson/reef --branch CentralizedPlanner reefadm
```

**Install it with `RUSTFLAGS` unset.** reefadm copies itself to each host it deploys to, so it
must run on any x86-64. A `-C target-cpu=native` from your shell would build it for your own
CPU, and `--host` refuses to copy such a build.

## Deploy

```sh
reefadm --host reef-demo --yes deploy --first-admin ada
```

- **`--host`** runs each step on the server over ssh, with its prompts here. Leave it out to
  deploy on this machine.
- **`--yes`** answers yes to installing packages and rustup, and to opening the firewall's port.
- **`--first-admin`** names the first admin, by default you. Their password is asked for twice,
  before the build, so the build runs unattended.

reefadm then:
- fetches reef, shoal and glommio;
- asks the server's CPU what it has, and builds reef-serve and reef-app for it, and a static
  `reef` for any x86-64 Linux;
- ships the release and installs it under `/opt/reef`, with `/etc/reef/config.toml`, reef's own
  CA and certificate, and the system unit `reef` running as the account `reef`;
- opens HTTPS for other hosts on port 12443, adds the first admin, signs them in on the server,
  and waits for it to answer.

The first deploy builds everything, which takes a while. Later ones, and upgrades, build only
what changed. The recording plays its build fast.

## See how it is doing

```sh
reefadm --host reef-demo status    # its release, its unit, each port, its data and its certificate
reefadm --host reef-demo logs -f   # its journal, followed
```

`status` says the release and the commit it was built from, whether the unit runs, whether each
port answers and asks callers to sign in, the data's size, and when reef's certificate is made
again. It exits 1 when reef isn't serving, so it serves as a check from a script.
[With reefadm](../central/deploy/reefadm.md) covers upgrades, backups, restores and getting a
lost admin back.

## Hand it out

On the server, the first admin is signed in already:

```sh
ssh reef-demo 'REEF_CONFIG=/etc/reef/config.toml reef whoami'
```

Its last lines say what to hand out:

```text
reef is up at https://reef-demo.lxd:12443 for other hosts, and https://127.0.0.1:12180 on this one, from release 4503bd55cd99-20261130042042
  hand each user its CA, /etc/reef/reef-ca.pem, to name as `ca` in their config
  this host's CLI: `export REEF_CONFIG=/etc/reef/config.toml`
  next, from a project's repo: `reef project add NAME`
```

Everyone else needs that URL and the CA, which every account on the server can read. The URL
names the host as the server calls itself. `--name` adds the names other hosts call it by, which
its certificate then covers. An admin adds each user with `reef user
add NAME`, and each then follows [Joining a central reef](join.md). A project's repo is
registered with `reef project add NAME --url URL` ([Registering a project](../central/projects/register.md)).
