---
name: skill-from-checkout-build
type: gotcha
description: '`reef skill` writes the skill its own binary embeds, so after editing crates/reef/assets/skill run this checkout''s build (`target/debug/reef skill .`), not the installed reef'
links:
- node:C176
- crates/reef/assets/skill
- .claude/skills/reef
---
The skill's files are compiled into the `reef` binary, so `reef skill` and `reef claude install`
write whatever skill the running binary was built with. The installed `reef` in `~/.cargo/bin` is
europa's stamped release, which is older than any change in progress, so running it after
editing `crates/reef/assets/skill` writes the old skill back over `.claude/skills/reef` (C176,
2026-12-02).

**How to apply:** after changing the assets, `cargo build -p reef`, then `target/debug/reef
skill .` from the repo's root, and check `git diff .claude/skills/reef` holds only your change.
After the release is deployed, the installed `reef` writes the same skill.
