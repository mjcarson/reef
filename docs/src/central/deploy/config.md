# Configuring

`/etc/reef/config.toml`, readable by everyone, since it holds no secret and the CLI on this host
reads its `[api]`:

```toml
[shoal]
data = "/var/lib/reef/shoal"        # absolute, and never on tmpfs
cores = 2                           # shards; each wants 30 MiB of locked memory
memory = "256MiB"                   # each shard's memory budget

[api]
address = "127.0.0.1:12180"         # HTTPS, loopback only: this host's CLI and first admin
certs = "/var/lib/reef/certs"       # where reef keeps the CA and certificate it makes
ca = "/etc/reef/reef-ca.pem"        # a readable copy of that CA, for the CLI on this host

[api.tls]
address = "0.0.0.0:12443"           # other hosts, over HTTPS
cert = "/etc/reef/fullchain.pem"    # the chain, as PEM, the server's own certificate first
key = "/etc/reef/privkey.pem"       # its private key, as PEM; leave both out for reef's own

[remotes]
clones = "/var/lib/reef/clones"     # absolute; never move it once projects are registered
fetch_every = "5m"                  # how often every remote project is fetched; "0s" never
hosts = ["github.com"]              # the only hosts a remote may be cloned from; default any
token_key = "/var/lib/reef/token.key" # absolute; seals private remotes' tokens, made if missing

[search]
semantic = true                     # a search ranks by meaning too; false is BM25 alone
# model = "/srv/models/bge-small"   # absolute; import the model from here, not Hugging Face
```

- **A misspelt key stops the server,** naming it, rather than being ignored.
- **`[remotes] token_key` is a key, not a secret in this file.** The server makes it there on its
  first start, readable by `reef` alone, and seals each project's personal access token under it
  ([A personal access token](../projects/private-repos.md#a-personal-access-token)). Unset, it is
  `token.key` in reef's data directory, beside `shoal`, never in it, so the store's data never
  holds the key its tokens are sealed under. A file there that doesn't hold a key, or a relative
  path, stops the server, naming the key. Back it up with the data ([Backups](../admin/backups.md)).
- **A store on a shoal cluster** names its members with `[shoal] address`, and the user and
  password it signs in with ([A shoal cluster](shoal-cluster.md)). The password stays in a file
  of its own, readable by `reef` alone, so this file still holds no secret.
- **Every caller signs in, on loopback too.** Nothing in the config turns it off. An older
  config's `[auth] required = false` stops the server, naming the key, and `reefadm upgrade`,
  or `deploy --adopt`, takes it out ([Upgrades](../admin/upgrades.md)).
  `required = true` is read and changes nothing.
- **The server checks the config before shoal starts.** It refuses a memory budget of 0, a
  relative or tmpfs data path, and a certificate or key it can't read, and says what to change.
- **Every port speaks HTTPS.** A plain-HTTP request is answered with a redirect to `https://` at
  the same host, port and path. The loopback port serves reef's own certificate, made in
  `certs` on the first start ([Certificates](certificates.md)). `[api.tls]` serves the one it
  names, else reef's own too.
- **The loopback port stays loopback.** The server refuses to listen on any other address for
  `[api] address`. Other hosts reach it only through `[api.tls]`.
- **The CLI on this host trusts reef's own CA** from `certs`, if it can read it. The `reef`
  account's data directory is closed to other accounts, so copy `ca.pem` out once the server
  has made it, and name the copy as `ca`:
  `sudo install -m 0644 /var/lib/reef/certs/ca.pem /etc/reef/reef-ca.pem`.
- **The server hands its users the `reef` its release holds.** A reefadm release's `bin/reef` is
  static and stamped with its commit, and the server finds it beside its own binary, so a team
  server's config says nothing of it. An install made by hand names its client instead, which
  must be a stamped build ([Building and installing](build.md)); anything else is said as the
  server starts, and no client is served:

  ```toml
  [client]
  reef = "/usr/local/bin/reef"        # the stamped reef handed to users; default the release's own
  update = true                       # the CLI's alone: whether a stamped reef reading this updates itself
  ```
- **Search by meaning needs a model, kept in shoal** ([Searching](../using/search.md#search-by-meaning)).
  On its first start, a server that finds no copy of bge-small-en-v1.5 in shoal fetches its three
  files (about 130 MiB) from `huggingface.co` at a pinned revision, checks each one's SHA-256 and
  keeps them there, and every later start, and every other server over the cluster, reads that
  copy, in a bucket of its own. An external shoal node must bind that `Models` bucket to a pool
  ([An external shoal node](external-shoal.md)); the in-process pool binds it itself. Searches
  rank by BM25 alone until it has loaded. A host with no network names a directory
  holding `config.json`, `tokenizer.json` and `model.safetensors` as `[search] model`, such as a
  copy of the Hugging Face cache's snapshot; the files are checked against the same pins. A server
  that can't load it says why and tries again every ten minutes. Embedding runs on candle's
  threads, one a physical core unless `CANDLE_NUM_THREADS` says otherwise, and holds about 130 MiB
  for the model beside each project's vectors.
- **`[shoal] exclude_cores` keeps the shards off cores,** listed as physical cores, both threads of
  each, such as `[0, 1, 2, 3]`; unset, they may take any cpu but cpu 0. A machine that also
  runs shoal's benchmarks wants it, and a port off theirs: see [Beside a benchmark](benchmarks.md).
