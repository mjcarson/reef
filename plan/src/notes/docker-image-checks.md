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
  commit: 47fffae3b82ce5d75c2c5b2a0cd736cc2fc1bfb3
  paths:
    .dockerignore: 8f48dd80382e9189f79f97479da6cf7a724434b5
    .github/workflows/image.yml: 8c4c05410d9388f2ebaa46b67f06332c05c845d3
    deploy/docker/Dockerfile: f570a48b4191d03f163fcb9fe583e57419d846c8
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
- **Live check without a cluster:** run the image with the pod's securityContext:
  `--user 0 --cap-drop ALL --cap-add CHOWN,SETGID,SETPCAP,SETUID,SYS_RESOURCE --security-opt no-new-privileges --security-opt seccomp=unconfined`
  and no `--ulimit`. Publish on 127.0.0.1:22443, away from reef-serve's default 12180.
- **Host CLI against a test container:** use a scratch `REEF_CONFIG` with `[client] update = false`,
  plus a scratch `REEF_CREDENTIALS`, so the real credentials and binary stay untouched.
- **Under Docker's default seccomp,** glommio panics with "Failed to register a probe … kernel
  should be at least 5.8". That message means io_uring is blocked; the kernel is fine.
