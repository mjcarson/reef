---
name: docker-image-checks
type: recipe
description: 'How to build and live-check C163''s reef image, and how GitHub publishes it (C220): test flags, caches, and what a failing seccomp looks like'
links:
- node:C163
- node:C220
- deploy/docker/Dockerfile
- .github/workflows/image.yml
- .dockerignore
written:
  commit: dc38b6ac54951a2af84189d0ce6c42d5b4f74e0a
  paths:
    .dockerignore: 8f48dd80382e9189f79f97479da6cf7a724434b5
    .github/workflows/image.yml: 82fa600765d222f3f1889960c73e0a502e039702
    deploy/docker/Dockerfile: 604b4b52148059e7c35c451b80d1bd6ba1a9dcf1
---
- **Docker access:** a shell started before its user joined the `docker` group still lacks it,
  so run `sg docker -c "docker …"` until they log in again.
- **Build:** `deploy/docker/Dockerfile`, with the context at the repo's root.
  - A cold build took 7.5 min (C163), 10.5 min of steps at C220, and leaves about 10 GB of BuildKit cache.
  - A new `ubuntu:26.04` digest makes every build cold again.
  - Warm rebuilds take seconds.
  - `docker builder prune` frees the cache when the disk is tight (`disk-space`).
- **GitHub builds it too** (C220): `.github/workflows/image.yml` publishes
  `ghcr.io/mjcarson/reef` on each push to main and CentralizedPlanner, tagged by the commit's
  first 12 hex digits (as `reef version` prints its stamp) and by the branch.
  - Its `paths-ignore` lists what `.dockerignore` leaves out, the workflows aside: change both
    together.
  - The runner keeps the layers in GitHub's cache but not cargo's cache mounts, so every push
    builds shoal and reef afresh. Build a change to the image here once before pushing it.
  - The runner has 4 cpus and 16 GiB. reef_service's release build alone peaks at 9 GiB RSS
    (8.9 with 4 jobs, 9.4 with 32), and with reef_app's beside it at 12, so fewer jobs barely
    help. The first run, with dx building the app's server and wasm client at once, printed
    nothing for 2 h after the client finished and hit its timeout; the Dockerfile now passes
    dx `--force-sequential`, and the workflow adds 16 GiB of swap and logs `vmstat` each minute.
  - GitHub serves a job's log only to a signed-in caller, so ask the user for the tail of a run
    that fails; the workflow's last step prints the memory log for them to read.
- **Measure a crate's memory:** sample `/proc/*/status` VmHWM for each rustc from the host
  while `docker build` runs, keyed by `--crate-name`; docker's processes show in the host's
  /proc. A comment appended to a crate's lib.rs (restored after) makes it recompile.
- **Live check without a cluster:** run the image with the pod's securityContext:
  `--user 0 --cap-drop ALL --cap-add CHOWN,SETGID,SETPCAP,SETUID,SYS_RESOURCE --security-opt no-new-privileges --security-opt seccomp=unconfined`
  and no `--ulimit`. Publish on 127.0.0.1:22443, away from reef-serve's default 12180.
- **Host CLI against a test container:** use a scratch `REEF_CONFIG` with `[client] update = false`,
  plus a scratch `REEF_CREDENTIALS`, so the real credentials and binary stay untouched.
- **Under Docker's default seccomp,** glommio panics with "Failed to register a probe … kernel
  should be at least 5.8". That message means io_uring is blocked; the kernel is fine.
