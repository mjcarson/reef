# Logs and health

On a server reefadm deployed, `reefadm status` says all of this at once and exits 1 when reef
isn't serving, and `reefadm logs` shows the journal ([With reefadm](../deploy/reefadm.md#administering)).
Here it looks over europa from an admin's machine, through ssh:

![reefadm status on europa: its release, its unit, both ports asking callers to sign in, its data and its certificate](../../media/casts/reefadm-status.cast)

```sh
reefadm --host europa2 status      # what is deployed, and whether it answers
reefadm --host europa2 logs -f     # the unit's journal, followed
reefadm --host europa2 logs -n 50  # its last 50 lines
```

Each line of `status` is one check: the release and the commit it was built from, the unit and
how long it has run, each port and whether it asks callers to sign in, the size of the data and
of the remote projects' clones with the disk left, when reef's own certificate is made again,
and the unit's locked-memory limit, which shoal's shards need.

By hand:

```sh
journalctl -u reef -b              # where it listens, sign-in, and any warning about its config
curl https://reef.example.com:12443/api/v1/me      # {"required":true}: up, and asking callers to sign in
curl --cacert /etc/reef/reef-ca.pem https://127.0.0.1:12180/api/v1/me   # its loopback port, on the host
```

`/api/v1/me` answers without signing in, so it can serve as a health check.

As it starts, the server checks its config and refuses or warns, naming the fix, for:
- a memory budget of 0;
- a data path that is relative or on tmpfs;
- a certificate it can't read;
- a locked-memory limit too low for its shards.
