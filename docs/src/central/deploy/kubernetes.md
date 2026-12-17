# On Kubernetes

`deploy/k8s` runs the image GitHub publishes, `ghcr.io/mjcarson/reef` ([In a
container](container.md)), as one pod, on one volume, behind one Service. Its files are numbered
in the order they apply, and each value to fill in is marked `# FILL IN:`. This page shows each
file, and what to put in each of those values.

| File | What it is |
|---|---|
| `storage/storageclass.yaml` | a template StorageClass for your own provisioner |
| `storage/ceph-rbd.yaml` | the same StorageClass on Ceph RBD, with its Ceph user's Secret |
| `00-namespace.yaml` | the `reef` namespace, which allows its privileged pod |
| `10-config.yaml` | reef's config, as a ConfigMap |
| `20-pvc.yaml` | the volume reef keeps everything on |
| `30-deployment.yaml` | the one pod |
| `40-service.yaml` | how other hosts reach it, on 12443 |
| `maintenance/recover-pod.yaml` | a pod to recover a lost admin in, with the server stopped |

## What the cluster needs

- **x86-64 nodes with AES-NI,** of the CPU class the image was built for: `x86-64-v2` for the
  published image, else the `REEF_CPU` you built it with.
- **A way to pull from `ghcr.io`,** or a registry of your own that mirrors the image.
- **io_uring.** shoal's runtime, glommio, runs on it, and the runtime's default seccomp profile
  may block it, so the pod runs Unconfined. The nodes' `kernel.io_uring_disabled` must be 0;
  some managed node images turn io_uring off. Where it is blocked, the pod's log shows shoal's
  shards panicking with `Failed to register a probe … kernel should be at least 5.8`, whatever
  the kernel, and the pod restarts.
- **A namespace that allows a privileged pod.** The pod adds `CAP_SYS_RESOURCE`, so its
  entrypoint can raise the locked-memory limit, which Kubernetes can't set for a pod, and runs
  Unconfined. Both are beyond Pod Security's `baseline`. The server itself runs as the
  unprivileged `reef` account, with no capabilities.
- **No exclusive cpus for it.** shoal pins a shard to each of `cores` cpus, chosen from the
  node's own list rather than the pod's cpuset. Under the kubelet's static CPU manager, a pod
  with whole cpus in Guaranteed QoS gets a cpuset of its own, which the shards may fall outside
  of. The Deployment's requests and limits differ, so it stays Burstable.
- **Block storage,** ReadWriteOnce, formatted ext4 or xfs: a StorageClass of your own, or one the
  cluster has. Not NFS, and never memory-backed: shoal writes with O_DIRECT and refuses tmpfs.
- **A way in that doesn't end TLS:** a LoadBalancer, a NodePort, or an Ingress or Gateway that
  passes TLS through by SNI. reef serves HTTPS itself and reads no `X-Forwarded-*` header
  ([What not to do](dont.md)).

## The image

The Deployment pulls `ghcr.io/mjcarson/reef` by its branch's tag as it stands. Fill in a
commit's tag instead ([Pull the image](container.md#pull-the-image)), so every restart and every
node runs the same release:

```sh
git rev-parse --short=12 origin/CentralizedPlanner      # the tag of that commit's image
```

The package's page, <https://github.com/mjcarson/reef/pkgs/container/reef>, lists the commits
that have one. To run an image you built ([Build it yourself](container.md#build-it-yourself)),
or a copy in a registry of your own, push it where the cluster pulls from, and name that as the
Deployment's `image`:

```sh
docker tag reef registry.example.com/reef:$(git rev-parse --short=12 HEAD)
docker push registry.example.com/reef:$(git rev-parse --short=12 HEAD)
```

## The storage class

Skip this if the cluster has a block-storage class already: name it as `storageClassName` in
`20-pvc.yaml`, such as Rook's `rook-ceph-block`. Otherwise fill in
`deploy/k8s/storage/storageclass.yaml`:

```yaml
{{#include ../../../../deploy/k8s/storage/storageclass.yaml}}
```

| Field | What to put there |
|---|---|
| `metadata.name` | Any name; `20-pvc.yaml`'s `storageClassName` must match it. `reef-data` as it stands. |
| `provisioner` | Your CSI driver's name: `kubectl get csidrivers` lists them, such as `ebs.csi.aws.com`, `pd.csi.storage.gke.io`, `disk.csi.azure.com` or `driver.longhorn.io`. |
| `parameters` | What your driver documents for a disk: its type or tier, and `csi.storage.k8s.io/fstype` set to `ext4` or `xfs`. |
| `reclaimPolicy` | Leave it `Retain`, so deleting the claim never deletes the plans. |
| `volumeBindingMode` | `WaitForFirstConsumer` provisions in the pod's zone. A driver with no zones can take `Immediate`. |

### On Ceph RBD

`deploy/k8s/storage/ceph-rbd.yaml` is the same class through ceph-csi's RBD driver, with the
Secret it signs in to Ceph with:

```yaml
{{#include ../../../../deploy/k8s/storage/ceph-rbd.yaml}}
```

It needs ceph-csi's RBD plugin in the cluster, its `ceph-csi-config` naming the Ceph cluster's
monitors under the cluster's fsid; the `ceph-csi-rbd` Helm chart installs both. Then, on a host
with Ceph's admin key:

```sh
ceph fsid                                      # clusterID
ceph osd pool create reef                      # pool
rbd pool init reef
ceph auth get-or-create client.reef \
  mon 'profile rbd' osd 'profile rbd pool=reef' mgr 'profile rbd pool=reef'
ceph auth get-key client.reef                  # userKey
```

| Field | What to put there |
|---|---|
| Secret `metadata.namespace` | The namespace ceph-csi's RBD plugin runs in: `ceph-csi-rbd` with its Helm chart's defaults. Every `*-secret-namespace` parameter names the same one. |
| Secret `userID` | The Ceph user, without `client.`: `reef` as made above. |
| Secret `userKey` | `ceph auth get-key client.reef`. |
| `clusterID` | `ceph fsid`: the same id `ceph-csi-config` lists the monitors under. |
| `pool` | The RBD pool reef's images go in, made and initialized above. |
| `imageFeatures` | `layering` maps on any kernel. Add `exclusive-lock,object-map,fast-diff` where the nodes' kernels support them. |
| `csi.storage.k8s.io/fstype` | `ext4`, or `xfs`. |

**On Rook,** the operator runs ceph-csi itself, so leave the Secret out and change the class:

| Field | On Rook |
|---|---|
| `provisioner` | `rook-ceph.rbd.csi.ceph.com`, the operator's namespace first |
| `clusterID` | The namespace the CephCluster is in: `rook-ceph` |
| `pool` | A CephBlockPool's name, such as `replicapool` |
| `provisioner-secret-name`, `controller-expand-secret-name` | `rook-csi-rbd-provisioner` |
| `node-stage-secret-name` | `rook-csi-rbd-node` |
| each `*-secret-namespace` | `rook-ceph` |

## The namespace

```yaml
{{#include ../../../../deploy/k8s/00-namespace.yaml}}
```

Nothing to fill in. To use another namespace, change `metadata.namespace` in every file after
it, and the Service's names in `10-config.yaml`.

## The config

```yaml
{{#include ../../../../deploy/k8s/10-config.yaml}}
```

| Field | What to put there |
|---|---|
| `[shoal] cores` | The shards, each pinned to a cpu of its own. The data fixes it once written, so choose before the first start: 2 suits a team. |
| `[shoal] memory` | Each shard's memory budget. Raise the Deployment's memory with it. |
| `[api] names` | Every name users reach reef by: the LoadBalancer's DNS name, in place of `reef.example.com`. reef's own certificate covers these, the pod's hostname `reef`, and `localhost`. The two Service names are there for callers inside the cluster. |
| `[api.tls] cert`, `key` | Left commented, reef serves its own certificate. Uncomment them for one of your own ([A certificate of your own](#a-certificate-of-your-own)). |
| `[remotes] hosts` | The only hosts projects may be cloned from, such as `["github.com"]`. Unset, any. |

Keep every path under `/var/lib/reef`, the volume, and `[api] address` on loopback: the server
refuses any other. The rest of the keys are in [Configuring](config.md).

## The volume

```yaml
{{#include ../../../../deploy/k8s/20-pvc.yaml}}
```

| Field | What to put there |
|---|---|
| `storageClassName` | The class from [The storage class](#the-storage-class), or one the cluster has: `kubectl get storageclass`. |
| `storage` | Room for the store and a clone of each remote project's repo, with its history. 20Gi is plenty for a team's plans; a class with `allowVolumeExpansion` can grow it later. |
| `accessModes` | `ReadWriteOncePod` where the driver supports it, so not even a second pod on the same node mounts it. |

## The Deployment

```yaml
{{#include ../../../../deploy/k8s/30-deployment.yaml}}
```

| Field | What to put there |
|---|---|
| `image` | `ghcr.io/mjcarson/reef` by a commit's tag, in place of `CentralizedPlanner`, so a restart never changes the release ([The image](#the-image)); or where you pushed your own, by its commit's tag. |
| `resources.requests.memory`, `limits.memory` | At least `cores` × `memory`, plus 30 MiB of locked io buffers for each shard and one more, plus git's clones. 1Gi and 2Gi suit two shards of 256MiB. |
| `resources.requests.cpu` | A cpu, say. Leave the CPU limit off: a quota throttles the shards' pinned threads. |
| `volumeMounts` and `volumes` `tls` | Uncomment both for a certificate of your own. |

The rest is what reef needs, so leave it be:

- **One replica, `Recreate`:** two processes never share a data directory, so the old pod stops
  before the new one mounts the volume. A second refuses to start.
- **`hostname: reef`** keeps the name reef's own certificate covers the same across restarts.
- **`enableServiceLinks: false`:** reef-app takes a `PORT` variable to mean dx runs it, and
  would serve plain HTTP there.
- **`runAsUser: 0` with five capabilities:** the entrypoint, `reef-run`, raises the
  locked-memory limit (`SYS_RESOURCE`), gives a fresh volume's top to `reef` (`CHOWN`), then
  drops to `reef` (`SETUID`, `SETGID`) with every capability gone (`SETPCAP`).
- **`seccompProfile: Unconfined`** for io_uring. A Localhost profile, the runtime's default
  plus `io_uring_setup`, `io_uring_enter` and `io_uring_register`, installed on every node, works
  as well.
- **No mesh sidecar:** a sidecar reaches the server over loopback, where every caller counts as
  the host's own.
- **The probes** ask `/api/v1/me` over HTTPS, which answers `{"required":true}` without signing in.
  The startup probe allows 150 s for the first start, which makes a CA and opens shoal.

## The Service

```yaml
{{#include ../../../../deploy/k8s/40-service.yaml}}
```

| Field | What to put there |
|---|---|
| `type` | `LoadBalancer` where the cluster hands out addresses, a cloud's or MetalLB's. Else `NodePort`, with `nodePort` uncommented to choose its port, and users call a node's address on it. |
| `externalTrafficPolicy` | Leave it `Local`: the sign-in throttle counts by the caller's address, which `Cluster` replaces with a node's. |
| `port` | The port users call. `targetPort` stays `https`, the pod's 12443. |

## Apply it

```sh
kubectl apply -f deploy/k8s/storage/ceph-rbd.yaml    # or your storageclass.yaml, or neither
kubectl apply -f deploy/k8s/                          # not the storage/ or maintenance/ files
kubectl -n reef rollout status deploy/reef
kubectl -n reef logs deploy/reef                      # where it listens, and that it has no user
kubectl -n reef get service reef                      # its external address
```

Point `reef.example.com`, or the name you put in `[api] names`, at the Service's external address.

## Add the first admin

Every caller signs in, and until a user exists, anything that reaches the pod's loopback can add
the first, who is an admin: `kubectl exec`, and `kubectl port-forward` too. Add one as soon as it
starts ([The first admin](first-admin.md)):

```sh
kubectl -n reef exec -it deploy/reef -- reef-run reef user add ada   # asks for a password twice
```

`reef-run` runs the CLI as `reef`, so what it writes in the volume stays `reef`'s. Then hand the
users reef's own CA, unless you serve a certificate of your own:

```sh
kubectl -n reef exec deploy/reef -- cat /var/lib/reef/certs/ca.pem > reef-ca.pem
curl --cacert reef-ca.pem https://reef.example.com:12443/api/v1/me       # {"required":true}
```

Each user names that file as `[api] ca`, and `https://reef.example.com:12443` as `[api] url`
([Point it at the server](../using/index.md#point-it-at-the-server)). The CA lives in the
volume, so it stays the same across restarts and upgrades.

## A certificate of your own

Put its chain and key in a `kubernetes.io/tls` Secret named `reef-tls`, by hand or from
cert-manager's Certificate. Then uncomment `cert` and `key` in `10-config.yaml` and the `tls`
mount and volume in `30-deployment.yaml`, and apply them again:

```sh
kubectl -n reef create secret tls reef-tls --cert=fullchain.pem --key=privkey.pem
kubectl apply -f deploy/k8s/
```

reef reads it only as it starts, so restart it after each renewal:
`kubectl -n reef rollout restart deploy/reef`. The loopback port goes on serving reef's own.

## Upgrades

Back up first, then set a newer commit's tag, and the same in `30-deployment.yaml` and the
recovery pod's `image`:

```sh
kubectl -n reef set image deploy/reef reef=ghcr.io/mjcarson/reef:<newer commit>
kubectl -n reef rollout status deploy/reef
```

`Recreate` stops the old pod before the new one starts, over the same volume. Shoal can't
migrate a table yet, so a release whose schema changes a table needs a fresh volume and each
plan exported and imported ([When the store's schema changes](../admin/schema-changes.md)).

## Backups

A backup is the volume, copied while the server is stopped ([Backups](../admin/backups.md)):
the store, the clones, the certificates, the token key and the account's ssh keys together.
Where the CSI driver takes snapshots, a VolumeSnapshot of `reef-data` with the Deployment
scaled to 0 is one. Otherwise, copy it out through the recovery pod below:

```sh
kubectl -n reef scale deploy/reef --replicas=0
kubectl apply -f deploy/k8s/maintenance/recover-pod.yaml
kubectl -n reef wait --for=condition=Ready pod/reef-recover
kubectl -n reef exec reef-recover -- reef-run tar -C /var/lib/reef -czf - . > reef-$(date +%F).tar.gz
kubectl -n reef delete pod reef-recover
kubectl -n reef scale deploy/reef --replicas=1
```

To restore one, unpack it the same way into an empty volume, `kubectl exec -i reef-recover --
reef-run tar -C /var/lib/reef -xzf - < reef-2026-11-24.tar.gz`, with the Deployment still at 0.

## A lost admin

`reef-serve recover` restores an admin from the store, which the running server holds, so it
runs in a pod of its own over the volume while the Deployment is scaled to 0
([A lost admin](../admin/lost-admin.md)):

```yaml
{{#include ../../../../deploy/k8s/maintenance/recover-pod.yaml}}
```

Its `image` is the Deployment's. Then:

```sh
kubectl -n reef scale deploy/reef --replicas=0
kubectl apply -f deploy/k8s/maintenance/recover-pod.yaml
kubectl -n reef wait --for=condition=Ready pod/reef-recover
kubectl -n reef exec -it reef-recover -- reef-run reef-serve recover ada   # a new password, twice
kubectl -n reef delete pod reef-recover
kubectl -n reef scale deploy/reef --replicas=1
```
