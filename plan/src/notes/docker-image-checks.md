---
name: docker-image-checks
type: recipe
description: 'How to build and live-check C163''s reef image: test flags, caches, and what a failing seccomp looks like'
---
- **Docker access:** a shell started before its user joined the `docker` group still lacks it,
  so run `sg docker -c "docker …"` until they log in again.
- **Build:** `deploy/docker/Dockerfile`, with the context at the repo's root.
  - A cold build took 7.5 min and leaves about 10 GB of BuildKit cache.
  - Warm rebuilds take seconds.
  - `docker builder prune` frees the cache when the disk is tight (`disk-space`).
- **Live check without a cluster:** run the image with the pod's securityContext:
  `--user 0 --cap-drop ALL --cap-add CHOWN,SETGID,SETPCAP,SETUID,SYS_RESOURCE --security-opt no-new-privileges --security-opt seccomp=unconfined`
  and no `--ulimit`. Publish on 127.0.0.1:22443, away from reef-serve's default 12180.
- **Host CLI against a test container:** use a scratch `REEF_CONFIG` with `[client] update = false`,
  plus a scratch `REEF_CREDENTIALS`, so the real credentials and binary stay untouched.
- **Under Docker's default seccomp,** glommio panics with "Failed to register a probe … kernel
  should be at least 5.8". That message means io_uring is blocked; the kernel is fine.
