---
name: token-cache-forgets
type: gotcha
description: A cache filled by a lookup that awaits the store must refuse a remember begun before a forget, or a revoke between the lookup's read and its remember is undone (C202's old cookie)
links:
- node:C202
- node:C48
- central/reef-service/src/service/users.rs
- code:central/reef-service/src/service/users.rs::Tokens
- code:central/reef-service/src/service/users.rs::Service::signed_in
- code:central/reef-service/src/service/users.rs::Tokens::forget
promote: true
written:
  commit: 315c5ab7778b2bc5caa0295a31466eaafc03d640
  paths:
    central/reef-service/src/service/users.rs: 8d2094f418a4574a9a8cc0d7765d79b78dccd0b8
  code:
    code:central/reef-service/src/service/users.rs::Service::signed_in:
      name: Service::signed_in
      kind: fn
      sig: 6d7e8882ae7ef8c8
      body: b83d72183833b1ed
    code:central/reef-service/src/service/users.rs::Tokens:
      name: Tokens
      kind: struct
      sig: b32f79ddfc9ed6ef
      body: 38857cb0c2bca97a
    code:central/reef-service/src/service/users.rs::Tokens::forget:
      name: Tokens::forget
      kind: fn
      sig: b786d1860aace7db
      body: 4b5feaca817f0ff7
---
`Service::signed_in` misses the token cache, reads the token from the store, then the user (two
awaits), then remembers what it read for `TOKEN_TRUST` (60 s). A revoke that forgets the cache
entry and drops the row can land between that read and that remember. Before C202, the
lookup's remember then put the revoked token back. A signed-out cookie went on signing in for up
to a minute.

That is how C48's browser check failed now and then. The plan page opens a websocket as Sign out
posts, and its lookup landed between Sign out's forget and its drop in 3 of 10 runs. A debug
build logging each step caught the remember there.

Forgetting again after the drop, as revoking by id and `revoke_all` did, isn't enough on its own.
A lookup's remember can land after that second forget too.

**Why:** since C202 `Tokens` counts its forgets. `signed_in` notes the count before it reads the
store, and `remember` writes nothing if the count moved since. Every revocation also forgets
both before and after its drop.

**How to apply:** any new cache in front of a store that a revoke or a delete must clear needs
the same guard. Note a generation before the read, and refuse the fill if it moved. A new path
that revokes a token must call `Tokens::forget` or `forget_user` after its drop. A C48 failure
since C202 is a new problem, not this one.
