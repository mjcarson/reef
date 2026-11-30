# Using it

This chapter is for everyone who works from a server someone else runs. It covers setting up the
CLI, signing in, the everyday commands, the app, and Claude Code. To start a plan of your own,
see [Projects and plans](../projects/index.md). [Joining a central reef](../../start/join.md)
goes through this chapter's setup in one go, each step recorded against europa.

## Install the CLI

From the server, which hands its users the `reef` its release was built with, a static binary
for any x86-64 Linux, with no sign-in needed:

```sh
curl --cacert ~/.config/reef/reef-ca.pem -o ~/.local/bin/reef \
  https://reef.example.com:12443/api/v1/client/reef
chmod +x ~/.local/bin/reef
```

The one binary is the CLI, Claude Code's MCP server (`reef mcp`) and its hooks (`reef hook …`).
It keeps itself at the server's version: once the server is upgraded, the next `reef` you run
replaces itself in the background ([Keeping reef up to date](updates.md)).

A server older than that hands out no client. Build one from reef's checkout, on stable Rust,
with `cargo install --locked --path crates/reef`, and keep it at the server's version by hand: a
`reef` newer than its server says the server has no route for what it asked. `reef update`
swaps such a build for the server's once it hands one out.

## Point it at the server

`~/.config/reef/config.toml`:

```toml
[api]
url = "https://reef.example.com:12443"          # the server's root
ca = "/home/you/.config/reef/reef-ca.pem"       # only if the system doesn't trust its certificate
```

- **`url` wins over `address`.** `address` is only for the server's own host, which the CLI
  calls over HTTPS, trusting the CA the server made in `[api] certs` when it can read it.
- **`ca`** is a PEM certificate to trust beside the system's roots: reef's own CA, `ca.pem`,
  if the server makes its own certificate, else the server's self-signed certificate, or the
  CA that signed it. Your admin hands it out
  ([Certificates](../deploy/certificates.md)).
- **Through a tunnel** to the server's loopback port, such as
  `ssh -L 11180:127.0.0.1:12180 reef.example.com`, set `url = "https://localhost:11180"` and
  `ca` to a copy of the server's `ca.pem`. The CLI calls it past any proxy, as it does this
  host.
- **`--conf PATH` or `$REEF_CONFIG`** names another file, such as one for a second server.
- **A certificate the CLI refuses** is reported with every cause, rather than as a server that
  isn't running.
