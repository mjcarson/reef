---
name: search-input-escape
type: gotcha
description: Escape in an `<input type="search">` clears its value natively without a Dioxus input event, so a field bound to a signal shows empty while the signal keeps the old text; prevent Escape's default to keep it
links:
- node:C182
- central/reef-app/src/search.rs
---
The plan bar's field (`SearchField`) is `type: "search"` with `value: "{text}"`. On C182 (2026-12-03), Escape there closed the pop-over, but Chrome also cleared the box itself. Dioxus heard no input event, so `text` still held `rows` and the graph's matches stayed. A later `page.fill(field, "")` changed nothing in the DOM and so fired no input either. The field then offered nothing, since `text` wasn't empty, and the check read `empty offers: []`.

**Why:** a search box's Escape is a default action, the same as Enter's submit, and a controlled value only follows the signal when the signal changes.
**How to apply:** in a `type="search"` field's `onkeydown`, call `event.prevent_default()` on Escape to keep what was typed, or set the signal to empty there if Escape should clear it. When a Playwright check of such a field goes wrong after an Escape, compare the input's DOM `value` with what the app derives from its signal.
