# Backups

On a server reefadm deployed, `reefadm backup` does this and `reefadm restore FILE` puts one back
([With reefadm](../deploy/reefadm.md#administering)). The backup holds the certificates, the
key projects' tokens are sealed under (`[remotes] token_key`) and the account's ssh keys too, is
readable by root alone, and says which release wrote it.

By hand, a backup is the data directory, the clones and the token key, copied while the service
is stopped:

```sh
sudo systemctl stop reef
sudo tar -C /var/lib/reef -czf /srv/backup/reef-$(date +%F).tar.gz shoal clones token.key
sudo systemctl start reef
```

Keep the token key with the data it goes with. A store restored without it still lists each
private project's token, but none opens: every fetch says to set it again with
`reef project token`.

To restore one, stop the service, move the current directories aside, unpack the backup in
their place, and start it again:

```sh
sudo systemctl stop reef
sudo mv /var/lib/reef/shoal /var/lib/reef/shoal.bad && sudo mv /var/lib/reef/clones /var/lib/reef/clones.bad
sudo mv /var/lib/reef/token.key /var/lib/reef/token.key.bad
sudo tar -C /var/lib/reef -xzf /srv/backup/reef-2026-11-24.tar.gz
sudo systemctl start reef
```

Everything comes back as it was at the backup: plans, pages, users, tokens, the queue, work
records, comments. Anything written after it is gone. The clones' paths are kept in the data,
so restore both to the paths they were backed up from.

Exported plans, committed in their repos as [Keep an export in
git](../projects/export.md) describes, are a second copy of the nodes and
pages that needs no downtime.
