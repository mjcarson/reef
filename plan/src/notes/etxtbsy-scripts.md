---
name: etxtbsy-scripts
type: gotcha
description: a test that writes a script then execs it fails now and then with `Text file busy (os error 26)` under cargo's parallel test threads; retry the run on ErrorKind::ExecutableFileBusy
---
C117's `served::tests::only_a_stamped_client_is_served` passed alone and in one full run, then
failed in the next full `cargo test -p reef-service --lib` with `running the client at
/tmp/reef-served-…/unstamped: Text file busy (os error 26)` (2026-11-27). Another test thread's
fork briefly held the just-written script's fd between fork and exec.

**Why:** reef's own code runs binaries it just wrote: `Served::read` runs the release's client,
and the updater (`update::ask`) runs the binary it streamed before renaming it over the old one.

**How to apply:** both now retry up to 10 times, 50 ms apart, when the spawn fails with
`std::io::ErrorKind::ExecutableFileBusy`. Do the same in any new code or test that writes a file
and then execs it, and run such a suite several times over before calling it stable.

