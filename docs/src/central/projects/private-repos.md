# Private repos

A private repo over https is best reached by a personal access token of its own, which the user
who registers the project gives it ([A personal access token](#a-personal-access-token)). Without
one, git runs as the service's account, `reef` in [Deploying](../deploy/index.md), and never
prompts, so that account needs read access of its own ([The service's account](#the-services-account)).

## A personal access token

Give the project a token when you register it, read from standard input or a file so it never
sits in your shell's history, or asked for on the terminal with `--token`:

```sh
reef project add shop --url https://github.com/acme/shop.git --token-file - < shop.token
reef project add shop --url https://github.com/acme/shop.git --token          # asked for, unechoed
reef project ls      # shop  https://github.com/acme/shop.git (`main` at 6376987), registered by ada, token set by ada, 2026-11-30
```

- **GitHub:** make a fine-grained personal access token for the repo alone, with **Contents:
  read** and nothing else. A classic token with `repo` works too, but reaches every repo you
  can.
- **GitLab:** a personal or project access token with `read_repository`. A deploy token works
  too, with its username: `--token-user gitlab+deploy-token-123`.
- **The token reaches the repo before it is kept.** The service lists the repo's branches with
  it first, and a token that doesn't reach the repo is refused with what git said. Nothing is
  registered.
- **It is sent over https alone,** or plain http to the service's own host. An ssh, git or
  file remote takes none.
- **It is kept sealed and never shown.** The service encrypts it under a key file of its own,
  which a store backup doesn't hold, and hands it to git through its environment, so it isn't in
  the remote's URL, in any command's arguments, in a listing or in the log. Listings say who set
  it and when, so an expired token can be told.
- **Who may set it:** the user who registered the project, or an admin.

Rotate it before it expires, or once the forge says it was revoked. A fetch that the forge
refuses fails until the new one is set:

```sh
reef project token --project shop --token-file - < new.token   # replaces the one before
reef project token --project shop --user gitlab+deploy-token-7 # asked for on the terminal
reef project token --project shop --remove                    # back to the service's own account
```

In the app, the project's card on the front page has a **Token** control for its registrant and
admins: paste the token, and a username if it needs one, then **Set**. The card says what git
said if the token doesn't reach the repo, and "Token set" once it does. **Remove** takes it
away.

## The service's account

Give the `reef` account read access:

```sh
sudo -u reef install -d -m 0700 /var/lib/reef/.ssh
sudo -u reef ssh-keygen -t ed25519 -N '' -f /var/lib/reef/.ssh/id_ed25519
sudo cat /var/lib/reef/.ssh/id_ed25519.pub     # add it to the repo as a read-only deploy key
sudo -u reef ssh -T git@github.com             # accept the host's key once
```

A deploy key reaches one repo. For many repos, give the key to a machine user that can read
them all. Over https, use a credential helper in the `reef` account's git config instead.
