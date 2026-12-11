---
name: flex-shrink-under-one
type: gotcha
description: A flex item meant to give way last with flex-shrink under 1 (0.001) never takes the whole overflow; give the others a large factor (1000) and keep it at 1
links:
- node:C199
- central/reef-app/src/plan_switch.rs
- central/reef-app/src/app.rs
- code:central/reef-app/src/plan_switch.rs::fold
- code:central/reef-app/src/plan_switch.rs::GIVE
promote: true
written:
  commit: 1c4c0510f1b9caca420cf46ba21376e72b2b2fa2
  paths:
    central/reef-app/src/app.rs: ab7a1cb7e4f888f9dae586920c2411be92245add
    central/reef-app/src/plan_switch.rs: 3f0a1ad8f4ea5c7e5349e914f5c817503f72e547
  code:
    code:central/reef-app/src/plan_switch.rs::GIVE:
      name: GIVE
      kind: const
      sig: 687f3ae7d8e8200b
      body: f3d912dcce040c4a
    code:central/reef-app/src/plan_switch.rs::fold:
      name: fold
      kind: fn
      sig: 904a6c62bc23b238
      body: 0cc989d9778d5e7c
---
C199 (2026-12-11) wanted the plan bar's name and search to shrink before the plan switch, and the switch to give way after them, from its `flex-basis` down to its `min-width`. Its first try, `flex: 1 0.001 0` on the switch, left the bar scrolling 19 px over at 700 px, the switch still at its basis though the name and search sat at their least.

**Why:** in CSS's flex algorithm, once the items that hit their min are frozen, if the unfrozen items' flex factors sum to less than 1, only that fraction of the remaining free space is handed out. So a lone unfrozen item with `flex-shrink: 0.001` absorbs 0.1% of the overflow and the container overflows.

**How to apply:** to order who gives way, keep the last item's `flex-shrink` at 1 and give the earlier ones a large factor (`.reef-app-plan-name` and `.reef-app-search-box` are `flex: 0 1000 …`). The last item still takes a hair of the first pass (about a thousandth of the overflow), so a measurement that judges whether it shrank, like `plan_switch::fold`'s `bare`, needs a pixel of tolerance (`GIVE`).
