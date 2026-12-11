//! The app's pages: the plan explorer, a plan's own page, whose panes show its graph and its
//! docs, its docs as a book on a page of their own, and the account page

use crate::account::Account;
use crate::preferences::PreferencesPage;
use crate::calls::{self, ProjectPlans};
use crate::canvas::{Canvas, FIELDS, Keyed, dom};
use crate::docs::DocsPage;
use crate::embedding::EmbeddingPage;
use crate::explorer::Explorer;
use crate::live::{use_changes, use_project_changes};
use crate::panes::{PaneSwitch, use_panes};
use crate::plan_switch::PlanSwitch;
use crate::queue::{QueuePanel, QueueQuestion, use_queue};
use crate::review::{ReviewButton, ReviewPanel, use_review};
use crate::search::{SearchField, SearchPanel, use_node_ask, use_search};
use crate::session::{SessionPanel, SessionsButton, use_runners};
use crate::sign_in::{CallFailed, SignedInAs};
use crate::test_runs::use_test_runs;
use dioxus::prelude::*;
use reef_api::{PlanInfo, Project};

/// The theme reef.css reads with no fallback, which mdbook's themes define and a page outside
/// mdbook lacks, and the shell's own layout
const THEME: &str = r#"
:root { --fg: #333; --bg: #fff; --links: #2b79a2; --muted: #6b6b6b; --line: #ddd; --panel: #f6f6f6;
  --add-bg: #e6ffec; --add-fg: #1a7f37; --del-bg: #ffebe9; --del-fg: #cf222e; --hunk-bg: #ddf4ff;
  --hl-comment: #575757; --hl-keyword: #9d00ec; --hl-string: #008200; --hl-number: #b21e00; --hl-title: #0030f2; --hl-variable: #d70025;
  --reef-cal-empty: #ebedf0; --reef-cal-1: #9dc9f7; --reef-cal-2: #56b4e1; --reef-cal-3: #00a3b2; --reef-cal-4: #009866; --reef-cal-5: #008819;
  --reef-comments: #6e49cb; --reef-questions: #d9480f; }
@media (prefers-color-scheme: dark) {
  :root { --fg: #ddd; --bg: #1f1f23; --links: #6fb3d9; --muted: #9a9a9a; --line: #3a3a40; --panel: #26262b;
    --add-bg: #12301d; --add-fg: #56d364; --del-bg: #3a1618; --del-fg: #f85149; --hunk-bg: #172a3d;
    --hl-comment: #969896; --hl-keyword: #b294bb; --hl-string: #b5bd68; --hl-number: #de935f; --hl-title: #81a2be; --hl-variable: #e58585;
    --reef-cal-empty: #2d2d33; --reef-cal-1: #2e5297; --reef-cal-2: #007eb0; --reef-cal-3: #00a7af; --reef-cal-4: #0fd18b; --reef-cal-5: #62f870;
    --reef-comments: #b197fc; --reef-questions: #ff8a4c; }
}
html, body { margin: 0; height: 100%; font-family: system-ui, sans-serif; color: var(--fg); background: var(--bg); }
a { color: var(--links); }
code { font-size: 0.92em; }
.reef-app-picker { max-width: 52rem; margin: 0 auto; padding: 2rem 1rem; }
.reef-app-picker h1 { margin: 0; }
.reef-app-picker-head { display: flex; gap: 1rem; align-items: baseline; margin: 0 0 1.5rem; }
.reef-app-picker-head .reef-app-user { margin-left: auto; }
.reef-app-user { display: flex; gap: 0.6rem; align-items: baseline; font-size: 0.85rem; color: var(--muted); }
.reef-app-user strong { color: var(--fg); }
.reef-app-user a { color: inherit; }
.reef-app-user-toggle[aria-expanded="true"] { border-color: var(--reef-ready); }
.reef-app-user-caret { color: var(--muted); }
.reef-app-user-menu { position: fixed; width: max-content; min-width: 12rem; transform: translateX(-100%); }
.reef-app-user-menu form { margin: 0; }
.reef-app-user-menu .reef-app-menu-item { text-decoration: none; }
.reef-app-account-part { margin: 0 0 2rem; }
.reef-app-account-part h2 { font-size: 1.1rem; margin: 0 0 0.5rem; }
.reef-app-fields { display: grid; grid-template-columns: max-content minmax(0, 18rem); gap: 0.4rem 0.8rem; align-items: center; }
.reef-app-fields input, .reef-app-account-acts input { font: inherit; padding: 0.3rem 0.4rem; color: var(--fg); background: var(--bg); border: 1px solid var(--line); border-radius: 6px; }
.reef-app-account-table { border-collapse: collapse; width: 100%; font-size: 0.85rem; }
.reef-app-account-table th, .reef-app-account-table td { text-align: left; padding: 0.35rem 0.5rem; border-bottom: 1px solid var(--line); vertical-align: middle; white-space: nowrap; }
.reef-app-account-table td.reef-app-account-label { white-space: normal; overflow-wrap: anywhere; }
.reef-app-account-acts { display: flex; flex-wrap: wrap; gap: 0.4rem; align-items: center; }
.reef-app-account-said { margin: 0.4rem 0 0; font-size: 0.85rem; }
.reef-app-account-part h3 { font-size: 0.95rem; margin: 1rem 0 0.4rem; }
.reef-app-account-part select { font: inherit; padding: 0.25rem 0.35rem; color: var(--fg); background: var(--bg); border: 1px solid var(--line); border-radius: 6px; }
.reef-app-account-table td.reef-app-pref-about { white-space: normal; }
.reef-app-add-override, .reef-app-add-everyone { margin: 0.6rem 0 0; }
@media (max-width: 40rem) { .reef-app-fields { grid-template-columns: minmax(0, 1fr); } }
.reef-app-projects { list-style: none; padding: 0; margin: 0; display: grid; gap: 1rem; }
.reef-app-project { border: 1px solid var(--line); border-radius: 8px; padding: 0.9rem 1.1rem; background: var(--panel); }
.reef-app-project h2 { margin: 0; font-size: 1.15rem; }
.reef-app-repo { margin: 0.2rem 0 0.6rem; color: var(--muted); font-family: monospace; font-size: 0.85rem; overflow-wrap: anywhere; }
.reef-app-project-head { display: flex; flex-wrap: wrap; gap: 0.6rem; align-items: baseline; }
.reef-app-plan-count { color: var(--muted); font-size: 0.85rem; }
.reef-app-project-acts { margin-left: auto; font-size: 0.85rem; }
.reef-app-project-said { margin: 0.2rem 0 0; font-size: 0.85rem; }
.reef-app-token { margin: -0.4rem 0 0.6rem; font-size: 0.85rem; }
.reef-app-token-edit { margin: 0 0 0.6rem; font-size: 0.85rem; }
.reef-app-token-edit input { min-width: 12rem; }
.reef-app-plans { list-style: none; margin: 0; padding: 0; display: grid; gap: 0.4rem; }
.reef-app-plan-row { display: grid; gap: 0.15rem; padding: 0.4rem 0.6rem; border: 1px solid var(--line); border-left: 3px solid var(--line); border-radius: 6px; background: var(--bg); }
.reef-app-plan-row.active { border-left-color: var(--reef-progress); }
.reef-app-plan-head { display: flex; flex-wrap: wrap; gap: 0.5rem; align-items: baseline; }
.reef-app-plan-head .reef-app-branch { margin-left: 0; }
.reef-app-plan-state { font-size: 0.72rem; color: var(--muted); border: 1px solid var(--line); border-radius: 4px; padding: 0 0.3rem; }
.reef-app-plan-state.s-testing { color: var(--reef-progress); border-color: var(--reef-progress); }
.reef-app-plan-state.s-sessions { color: var(--links); border-color: var(--links); }
.reef-app-listed { margin-left: auto; font-size: 0.8rem; color: var(--muted); }
.reef-app-plan-acts { margin-left: auto; font-size: 0.8rem; }
.reef-app-listed + .reef-app-plan-acts { margin-left: 0.4rem; }
.reef-app-plan-said { margin: 0; font-size: 0.8rem; }
.reef-app-plan-facts, .reef-app-plan-work { display: flex; flex-wrap: wrap; gap: 0.2rem 0.8rem; align-items: baseline; font-size: 0.8rem; color: var(--muted); }
.reef-app-plan-work { color: var(--fg); }
.reef-app-done-today.some { color: var(--reef-done); }
.reef-app-work-kind { font-size: 0.68rem; color: var(--muted); text-transform: uppercase; letter-spacing: 0.04em; }
.reef-app-branch { margin-left: 0.5rem; color: var(--muted); font-family: monospace; font-size: 0.8rem; }
.reef-app-plan-switch { display: flex; flex-wrap: nowrap; gap: 5px; align-items: baseline; position: relative; overflow: clip; overflow-clip-margin: 4px; }
.reef-app-bar > .reef-app-plan-switch { flex: 1 1 0; }
.reef-app-plan-tab { flex: none; font-size: 0.85rem; padding: 0.1rem 0.5rem; border: 1px solid var(--line); border-radius: 999px; text-decoration: none; color: var(--fg); background: var(--panel); }
.reef-app-plan-switch .folded { position: absolute; left: 0; top: 0; width: max-content; visibility: hidden; pointer-events: none; }
.reef-app-plan-more { flex: none; font: inherit; font-size: 0.85rem; padding: 0.1rem 0.5rem; border: 1px solid var(--line); border-radius: 999px; color: var(--fg); background: var(--panel); cursor: pointer; }
.reef-app-plan-more:hover, .reef-app-plan-more[aria-expanded="true"] { border-color: var(--links); }
.reef-app-plan-menu { position: fixed; width: max-content; min-width: 248px; max-width: calc(100vw - 8px); max-height: 60vh; overflow-y: auto; }
.reef-app-plan-menu .reef-app-menu-item { text-decoration: none; white-space: nowrap; }
.reef-app-plan-tab.on { border-color: var(--links); }
.reef-app-plan-tab .reef-app-branch { margin-left: 6px; }
.reef-app-plan-tab.on.bare { position: relative; }
.reef-app-plan-tab.bare .reef-app-branch { position: absolute; left: 0; top: 0; width: max-content; visibility: hidden; pointer-events: none; }
.reef-app-muted { color: var(--muted); }
.reef-app-error { color: #c0392b; }
.reef-app-plan { display: flex; flex-direction: column; height: 100vh; }
.reef-app-bar { display: flex; flex-wrap: nowrap; gap: 1rem; align-items: baseline; padding: 0.5rem 1rem; border-bottom: 1px solid var(--line); white-space: nowrap; overflow-x: auto; scrollbar-width: thin; }
.reef-app-bar > * { flex: none; }
.reef-app-bar > .reef-app-error { flex: 0 1 auto; min-width: 12rem; white-space: normal; }
@media (max-width: 1500px) {
  .reef-app-bar { gap: 0.5rem; padding: 0.5rem 0.75rem; }
}
.reef-app-stage { flex: 1; min-height: 0; display: flex; position: relative; }
.reef-app-stage > .reef.reef-page { margin: 0; border: 0; border-radius: 0; min-width: 0; }
.reef-app-over { position: absolute; top: 3rem; left: 0; right: 0; text-align: center; }
.reef-app-stage > .reef.reef-page { flex: 1; }
.reef-app-tabs { display: flex; flex-wrap: wrap; gap: 0.2rem; margin: 0.6rem 0 0.2rem; border-bottom: 1px solid var(--line); }
.reef-app-tab { font: inherit; font-size: 0.85rem; color: var(--muted); background: none; border: 0; border-bottom: 2px solid transparent; padding: 0.25rem 0.6rem; margin-bottom: -1px; cursor: pointer; white-space: nowrap; }
.reef-app-tab:hover { color: var(--fg); }
.reef-app-tab.on { color: var(--fg); border-bottom-color: var(--links); }
.reef-app-editor { margin-top: 0.6rem; }
.reef-app-html { display: contents; }
.reef-app-yaml { width: 100%; box-sizing: border-box; min-height: 24rem; resize: vertical; font-family: monospace; font-size: 0.85rem; color: var(--fg); background: var(--bg); border: 1px solid var(--line); border-radius: 6px; padding: 0.5rem; }
.reef-app-actions { display: flex; gap: 0.5rem; margin: 0.5rem 0; }
.reef-app-problems { margin: 0.3rem 0 0.6rem; padding-left: 1.2rem; color: #c0392b; font-size: 0.9rem; }
.reef-app-newer { white-space: pre-wrap; font-size: 0.8rem; background: var(--bg); border: 1px solid var(--line); border-radius: 6px; padding: 0.5rem; }
.reef-app-queue { flex: none; width: 15rem; overflow-y: auto; box-sizing: border-box; padding: 0.6rem 0.7rem; border-right: 1px solid var(--line); background: var(--panel); font-size: 0.85rem; }
.reef-app-queue-bar { display: flex; gap: 0.5rem; align-items: center; margin: 0 0 0.5rem; }
.reef-app-queue-head { margin: 0; font-size: 0.95rem; }
.reef-app-queue-hide { margin-left: auto; display: inline-flex; gap: 0.35rem; align-items: center; font: inherit; font-size: 0.75rem; color: var(--muted); background: none; border: 0; padding: 0; cursor: pointer; }
.reef-app-queue-hide:hover, .reef-app-queue-hide[aria-checked="true"] { color: var(--fg); }
.reef-app-queue-hide:focus-visible { outline: 2px solid var(--links); outline-offset: 2px; border-radius: 4px; }
.reef-app-switch { position: relative; flex: none; width: 1.7rem; height: 0.95rem; border-radius: 999px; background: var(--line); transition: background 120ms; }
.reef-app-switch::after { content: ""; position: absolute; top: 0.125rem; left: 0.125rem; width: 0.7rem; height: 0.7rem; border-radius: 50%; background: var(--bg); box-shadow: 0 0 0 1px var(--reef-border); transition: transform 120ms; }
.reef-app-queue-hide[aria-checked="true"] .reef-app-switch { background: var(--links); }
.reef-app-queue-hide[aria-checked="true"] .reef-app-switch::after { transform: translateX(0.75rem); }
.reef-app-queue-hidden, .reef-app-queue-all-done { margin: -0.25rem 0 0.5rem; color: var(--muted); font-size: 0.75rem; }
.reef-app-queue-list { list-style: none; margin: 0; padding: 0; display: grid; gap: 0.3rem; }
.reef-app-queue-list.dragging { user-select: none; cursor: grabbing; }
.reef-app-queue-entry { display: flex; gap: 0.35rem; align-items: flex-start; padding: 0.35rem 0.3rem; border: 1px solid var(--line); border-radius: 6px; background: var(--bg); cursor: pointer; }
.reef-app-queue-list.dragging .reef-app-queue-entry { cursor: grabbing; }
.reef-app-queue-entry:focus { outline: 2px solid var(--links); outline-offset: 1px; }
.reef-app-queue-entry.dragged { opacity: 0.45; }
.reef-app-queue-entry.drop-before { box-shadow: 0 -3px 0 var(--links); }
.reef-app-queue-entry.drop-after { box-shadow: 0 3px 0 var(--links); }
.reef-app-queue-grip { cursor: grab; touch-action: none; color: var(--muted); padding: 0 0.1rem; }
.reef-app-queue-place { color: var(--muted); min-width: 1.4rem; text-align: right; }
.reef-app-queue-body { flex: 1; min-width: 0; }
.reef-app-queue-top { display: flex; gap: 0.4rem; align-items: baseline; flex-wrap: wrap; }
.reef-app-queue-id { overflow-wrap: anywhere; }
.reef-app-queue-state { --state: var(--reef-border); --state-fg: var(--fg); flex: none; font-size: 0.7rem; font-weight: 600; line-height: 1.35; padding: 0 0.45rem; border-radius: 999px; color: var(--state-fg); background: var(--state); white-space: nowrap; }
.reef-app-queue-state.s-ready { --state: var(--reef-ready); --state-fg: #fff; }
.reef-app-queue-state.s-in-progress { --state: var(--reef-progress); --state-fg: #333; }
.reef-app-queue-state.s-blocked, .reef-app-queue-state.s-missing { --state: var(--reef-blocked); --state-fg: #fff; }
.reef-app-queue-state.s-done { --state: var(--reef-done); --state-fg: #fff; }
@media (prefers-color-scheme: dark) {
  .reef-app-queue-state.s-ready, .reef-app-queue-state.s-in-progress { --state-fg: var(--bg); }
  .reef-app-queue-state.s-waiting { --state-fg: #fff; }
}
.reef-app-queue-title { margin-top: 0.1rem; overflow-wrap: anywhere; }
.reef-app-queue-needs { margin-top: 0.1rem; color: var(--muted); font-size: 0.78rem; }
.reef-app-queue-placed { margin-top: 0.1rem; color: var(--muted); font-size: 0.72rem; font-style: italic; }
.reef-app-queue-off { flex: none; font: inherit; line-height: 1; color: var(--muted); background: none; border: 0; cursor: pointer; padding: 0 0.15rem; }
.reef-app-queue-off:hover { color: var(--fg); }
.reef-app-queue-problem { margin: 0 0 0.5rem; }
.reef-app-changes { margin-top: 0.6rem; font-size: 0.85rem; }
.reef-app-revision-bar { display: flex; gap: 0.5rem; align-items: center; }
.reef-app-revision-pick { flex: 1; min-width: 0; display: flex; gap: 0.4rem; align-items: center; }
.reef-app-mode { flex: none; display: inline-flex; border: 1px solid var(--line); border-radius: 6px; overflow: hidden; }
.reef-app-mode-pick { font: inherit; font-size: 0.75rem; color: var(--muted); background: var(--bg); border: 0; padding: 0.2rem 0.55rem; cursor: pointer; }
.reef-app-mode-pick + .reef-app-mode-pick { border-left: 1px solid var(--line); }
.reef-app-mode-pick[aria-pressed="true"] { color: var(--fg); background: var(--panel); font-weight: 600; }
.reef-app-revision { flex: 1; min-width: 0; font: inherit; color: var(--fg); background: var(--bg); border: 1px solid var(--line); border-radius: 6px; padding: 0.2rem 0.3rem; }
.reef-app-revision-sum { margin: 0.4rem 0; }
.reef-app-plus { color: var(--add-fg); }
.reef-app-minus { color: var(--del-fg); }
.reef-app-conflicts { margin: 0.4rem 0; color: var(--reef-blocked); }
.reef-app-files { list-style: none; margin: 0; padding: 0; display: grid; gap: 0.3rem; }
.reef-app-file { border: 1px solid var(--line); border-radius: 6px; background: var(--bg); min-width: 0; }
.reef-app-file-head { display: flex; gap: 0.45rem; align-items: baseline; width: 100%; box-sizing: border-box; font: inherit; color: inherit; text-align: left; background: var(--panel); border: 0; border-radius: 6px; padding: 0.3rem 0.45rem; cursor: pointer; }
.reef-app-file.open > .reef-app-file-head { border-bottom: 1px solid var(--line); border-radius: 6px 6px 0 0; }
.reef-app-file-head:hover .reef-app-file-path { text-decoration: underline; }
.reef-app-status { flex: none; font-family: monospace; font-weight: 600; width: 1ch; }
.reef-app-status.s-added { color: var(--add-fg); }
.reef-app-status.s-deleted { color: var(--del-fg); }
.reef-app-status.s-modified { color: var(--reef-progress); }
.reef-app-status.s-renamed { color: var(--links); }
.reef-app-file-path { flex: 1; min-width: 0; font-family: monospace; overflow-wrap: anywhere; }
.reef-app-file-counts { flex: none; font-family: monospace; font-size: 0.8rem; }
.reef-app-tag { flex: none; font-size: 0.72rem; color: var(--muted); border: 1px solid var(--line); border-radius: 4px; padding: 0 0.3rem; }
.reef-app-tag.conflicted { color: var(--reef-blocked); border-color: var(--reef-blocked); }
.reef-app-tag.draft { color: var(--reef-progress); border-color: var(--reef-progress); }
.reef-app-tag.new { color: var(--add-fg); border-color: var(--add-fg); }
.reef-app-tag.changed { color: var(--reef-progress); border-color: var(--reef-progress); }
.reef-app-tag.removed { color: var(--del-fg); border-color: var(--del-fg); }
.reef-app-ofile-head { display: flex; gap: 0.45rem; align-items: baseline; background: var(--panel); border-bottom: 1px solid var(--line); border-radius: 6px 6px 0 0; padding: 0.3rem 0.45rem; }
.reef-app-groups { list-style: none; margin: 0; padding: 0; }
.reef-app-group + .reef-app-group { border-top: 1px solid var(--line); }
.reef-app-group-head { display: flex; gap: 0.45rem; align-items: baseline; width: 100%; box-sizing: border-box; font: inherit; color: inherit; text-align: left; background: none; border: 0; padding: 0.25rem 0.45rem 0.25rem 1.1rem; cursor: pointer; }
.reef-app-group-head:hover .reef-app-group-name { text-decoration: underline; }
.reef-app-group.open > .reef-app-group-head { background: var(--panel); }
.reef-app-kind { flex: none; font-family: monospace; font-size: 0.78rem; color: var(--muted); }
.reef-app-group-name { flex: 1; min-width: 0; font-family: monospace; font-weight: 600; overflow-wrap: anywhere; }
.reef-app-group-body { border-top: 1px solid var(--line); }
.reef-app-member + .reef-app-member { border-top: 1px dashed var(--line); }
.reef-app-member-head { display: flex; gap: 0.45rem; align-items: baseline; padding: 0.2rem 0.45rem 0.2rem 1.6rem; font-size: 0.8rem; }
.reef-app-member-name { flex: 1; min-width: 0; font-family: monospace; overflow-wrap: anywhere; }
.reef-app-via { flex: none; font-family: monospace; font-size: 0.75rem; }
.reef-app-diff { overflow-x: auto; }
.reef-app-diff-note { margin: 0.4rem 0.5rem; }
.reef-app-diff-wait { margin: 0.4rem 0.5rem; }
.reef-app-hunks { border-collapse: collapse; width: 100%; font-family: monospace; font-size: 0.78rem; line-height: 1.45; }
.reef-app-hunk-head td { background: var(--hunk-bg); color: var(--muted); padding: 0.1rem 0.5rem; white-space: pre; }
.reef-app-ln { width: 1%; min-width: 2.5ch; padding: 0 0.4rem; text-align: right; color: var(--muted); user-select: none; vertical-align: top; }
.reef-app-code { padding: 0 0.5rem 0 0.2rem; white-space: pre; }
.reef-app-sign { display: inline-block; width: 1.4ch; user-select: none; }
.reef-app-line.added { background: var(--add-bg); }
.reef-app-line.removed { background: var(--del-bg); }
.reef-app-line.added .reef-app-sign { color: var(--add-fg); }
.reef-app-line.removed .reef-app-sign { color: var(--del-fg); }
.reef-app-eof td { color: var(--muted); font-style: italic; padding: 0 0.5rem; }
.reef-app-diff.commenting .reef-app-ln { cursor: pointer; position: relative; }
.reef-app-diff.commenting .reef-app-line:hover .reef-app-ln:first-child::before { content: "+"; position: absolute; left: 0.1rem; color: #fff; background: var(--links); border-radius: 3px; width: 1.1em; text-align: center; font-weight: 600; }
.reef-app-line.focus td { box-shadow: inset 0 1px 0 var(--links), inset 0 -1px 0 var(--links); }
.reef-app-thread-row > td, .reef-app-compose-row > td { padding: 0.35rem 0.5rem; background: var(--panel); border-top: 1px solid var(--line); border-bottom: 1px solid var(--line); font-family: system-ui, sans-serif; font-size: 0.85rem; white-space: normal; }
.reef-app-count { display: inline-block; min-width: 1.1em; margin-left: 0.3rem; padding: 0 0.3rem; font-size: 0.72rem; text-align: center; border-radius: 9px; color: var(--muted); border: 1px solid var(--line); }
.reef-app-count.some, .some > .reef-app-count { color: #fff; background: var(--links); border-color: var(--links); }
.reef-app-comments { margin-top: 0.6rem; font-size: 0.85rem; display: grid; gap: 0.5rem; }
.reef-app-comments-sum { margin: 0; }
.reef-app-comments-head { margin: 0.4rem 0 0; font-size: 0.9rem; }
.reef-app-thread { border: 1px solid var(--line); border-left: 3px solid var(--links); border-radius: 6px; padding: 0.4rem 0.55rem; background: var(--bg); }
.reef-app-thread.resolved { border-left-color: var(--reef-done); opacity: 0.8; }
.reef-app-thread.focus { box-shadow: 0 0 0 2px var(--links); }
.reef-app-thread.outdated { border-left-style: dashed; }
.reef-app-thread.pending { border-left-style: dotted; }
.reef-app-tag.reef-app-pending { color: var(--reef-progress); border-color: var(--reef-progress); }
.reef-app-review-bar { display: flex; flex-wrap: wrap; align-items: center; gap: 0.5rem; margin: 0 0 0.6rem; padding: 0.4rem 0.5rem; border: 1px solid var(--reef-progress); border-radius: 6px; }
.reef-app-review-sum { flex: 1; font-size: 0.85rem; }
.reef-app-comment + .reef-app-comment { margin-top: 0.4rem; padding-top: 0.4rem; border-top: 1px dashed var(--line); }
.reef-app-comment-head { color: var(--muted); font-size: 0.75rem; }
.reef-app-comment-number { font-family: monospace; }
.reef-app-author { color: var(--fg); font-weight: 600; }
.reef-app-comment-body { overflow-wrap: anywhere; }
.reef-app-comment-body > :first-child { margin-top: 0.15rem; }
.reef-app-comment-body > :last-child { margin-bottom: 0.15rem; }
.reef-app-comment-body pre { overflow-x: auto; background: var(--panel); padding: 0.3rem 0.4rem; border-radius: 4px; }
.reef-app-thread-foot { display: flex; gap: 0.4rem; align-items: center; margin-top: 0.35rem; }
.reef-app-thread-state { font-size: 0.75rem; margin-right: auto; }
.reef-app-thread-state.open { color: var(--links); }
.reef-app-thread-state.resolved { color: var(--reef-done); }
.reef-app-thread-resolution { margin: 0.25rem 0 0; font-size: 0.75rem; color: var(--muted); overflow-wrap: anywhere; }
.reef-app-thread-marked { margin: 0.15rem 0 0; font-size: 0.75rem; color: var(--muted); }
.reef-app-history { list-style: none; margin: 0; padding: 0; }
.reef-app-history-entry { padding: 0.35rem 0; border-bottom: 1px dashed var(--line); }
.reef-app-history-entry:last-child { border-bottom: none; }
.reef-app-history-head { font-size: 0.75rem; color: var(--muted); }
.reef-app-history-version { font-family: monospace; }
.reef-app-history-what { overflow-wrap: anywhere; }
.reef-app-history-more { margin: 0.5rem 0 0; }
.reef-app-timeline { list-style: none; margin: 0; padding: 0; }
.reef-app-timeline-entry { padding: 0.35rem 0 0.35rem 0.55rem; border-bottom: 1px dashed var(--line); border-left: 3px solid var(--line); }
.reef-app-timeline-entry:last-child { border-bottom: none; }
.reef-app-timeline-entry.start { border-left-color: var(--reef-progress); }
.reef-app-timeline-entry.capture { border-left-color: var(--links); }
.reef-app-timeline-entry.comment, .reef-app-timeline-entry.mark, .reef-app-timeline-entry.resolution { border-left-color: var(--reef-done); }
.reef-app-timeline-entry.test.s-passed { border-left-color: var(--reef-done); }
.reef-acc-test { display: block; margin: 0.15rem 0 0; padding: 0; border: none; background: none; font: inherit; font-size: 0.75rem; text-align: left; font-variant-numeric: tabular-nums; }
button.reef-acc-test { cursor: pointer; }
button.reef-acc-test:hover { text-decoration: underline; }
.reef-acc-test.t-passed { color: var(--reef-done); }
.reef-acc-test.t-failed { color: var(--reef-blocked); }
.reef-acc-test.t-ignored { color: var(--muted); }
.reef-app-timeline-entry.test.s-failed, .reef-app-timeline-entry.test.s-stopped { border-left-color: var(--reef-blocked); }
.reef-app-timeline-head { font-size: 0.75rem; color: var(--muted); }
.reef-app-timeline-kind { font-size: 0.65rem; }
.reef-app-timeline-what { overflow-wrap: anywhere; }
button.reef-app-timeline-open { display: block; width: 100%; padding: 0; border: none; background: none; color: var(--links); font: inherit; text-align: left; cursor: pointer; }
button.reef-app-timeline-open:hover { text-decoration: underline; }
.reef-app-composer { margin-top: 0.35rem; }
.reef-app-compose { width: 100%; box-sizing: border-box; resize: vertical; font: inherit; font-size: 0.85rem; color: var(--fg); background: var(--bg); border: 1px solid var(--line); border-radius: 6px; padding: 0.35rem 0.45rem; }
.reef-app-composer .reef-app-actions { margin: 0.3rem 0 0; }
.reef-app-line-thread { display: grid; gap: 0.25rem; }
.reef-app-line-thread-head { display: flex; gap: 0.5rem; align-items: center; justify-content: space-between; }
.reef-app-line-thread-head code { overflow-wrap: anywhere; }
.reef-app-open-box { position: relative; }
.reef-app-open-comments .reef-app-count { margin-left: 0; }
.reef-results.reef-app-open-list { left: auto; right: 0; width: min(380px, 80vw); }
.reef-app-open-where { font-size: 0.8rem; color: var(--muted); }
.reef-app-open-text { overflow-wrap: anywhere; }
.reef-app-open-none { padding: 4px 10px; }
.reef-app-menu-backdrop { position: fixed; inset: 0; z-index: 19; }
.reef-app-menu { position: absolute; z-index: 20; width: 248px; max-width: calc(100% - 8px); box-sizing: border-box; padding: 4px 0; font-size: 0.85rem; color: var(--fg); background: var(--theme-popup-bg, var(--bg)); border: 1px solid var(--theme-popup-border, var(--reef-border)); border-radius: 6px; box-shadow: 0 6px 20px rgba(0, 0, 0, 0.25); }
.reef-app-menu-head { padding: 4px 10px 6px; color: var(--muted); font-size: 0.8rem; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; border-bottom: 1px solid var(--line); }
.reef-app-menu-items { display: flex; flex-direction: column; padding: 2px 0; }
.reef-app-menu-item { display: block; width: 100%; padding: 4px 10px; border: none; background: none; color: var(--fg); font: inherit; text-align: left; cursor: pointer; }
.reef-app-menu-item:hover, .reef-app-menu-item:focus-visible { background: var(--theme-hover, var(--reef-frame)); outline: none; }
.reef-app-menu-label { padding: 4px 10px 2px; font-size: 0.7rem; color: var(--muted); text-transform: uppercase; letter-spacing: 0.04em; border-top: 1px solid var(--line); }
.reef-app-menu-items + .reef-app-menu-label, .reef-app-menu-head + .reef-app-menu-label { border-top: none; }
.reef-app-menu-chips { display: flex; flex-wrap: wrap; gap: 4px; padding: 2px 10px 6px; }
.reef-app-menu-chips .reef-button.on { border-color: var(--reef-ready); font-weight: 600; }
.reef-app-menu-chips .reef-button:disabled { cursor: default; }
.reef-app-menu-chips + .reef-app-menu-items { border-top: 1px solid var(--line); }
.reef-app-menu-problem { margin: 4px 10px; font-size: 0.8rem; overflow-wrap: anywhere; }
.reef-app-question-backdrop { position: fixed; inset: 0; z-index: 29; background: rgba(0, 0, 0, 0.25); }
.reef-app-question { position: fixed; z-index: 30; top: 18vh; left: 50%; transform: translateX(-50%); width: 380px; max-width: calc(100vw - 32px); box-sizing: border-box; padding: 0.8rem 1rem; font-size: 0.85rem; color: var(--fg); background: var(--theme-popup-bg, var(--bg)); border: 1px solid var(--theme-popup-border, var(--reef-border)); border-radius: 8px; box-shadow: 0 10px 32px rgba(0, 0, 0, 0.3); }
.reef-app-question-head { margin: 0 0 0.4rem; font-size: 1rem; }
.reef-app-question-text { margin: 0 0 0.4rem; color: var(--muted); }
.reef-app-question-needs { margin: 0 0 0.7rem; padding-left: 1.4rem; max-height: 40vh; overflow-y: auto; }
.reef-app-question-needs li { margin: 0.15rem 0; }
.reef-app-question-id { margin-right: 0.4rem; overflow-wrap: anywhere; }
.reef-app-question-answers { justify-content: flex-end; flex-wrap: wrap; }
.reef-app-sessions, .reef-app-sessions-toggle, .reef-app-review, .reef-app-review-toggle, .reef-app-user, .reef-app-account, .reef-app-picker, .reef-app-question, .reef-app-queue, .reef-app-plan-switch, .reef-app-plan-menu, .reef-app-user-menu, .reef-app-search-pop { --reef-frame: color-mix(in srgb, var(--fg) 5%, var(--bg)); --reef-done: #2e7d32; --reef-progress: #e0a100; --reef-blocked: #d32f2f; --reef-ready: var(--links); --reef-border: color-mix(in srgb, var(--fg) 40%, var(--bg)); }
.reef-app-sessions-toggle { margin-left: auto; }
.reef-app-waiting { margin-left: 0.35rem; font-size: 0.75rem; color: var(--links); }
.reef-app-sessions-toggle.some .reef-app-waiting { font-weight: 600; }
.reef-app-sessions { flex: none; width: 30rem; max-width: 45vw; overflow-y: auto; box-sizing: border-box; padding: 0.6rem 0.8rem; border-left: 1px solid var(--line); background: var(--panel); font-size: 0.85rem; display: flex; flex-direction: column; gap: 0.5rem; }
.reef-app-sessions-head { display: flex; align-items: baseline; justify-content: space-between; }
.reef-app-sessions-head h2, .reef-app-sessions-sub { margin: 0; font-size: 0.95rem; }
.reef-app-sessions-sub { font-size: 0.85rem; color: var(--muted); }
.reef-app-review { flex: none; width: 28rem; max-width: 45vw; overflow-y: auto; box-sizing: border-box; padding: 0.6rem 0.8rem; border-left: 1px solid var(--line); background: var(--panel); font-size: 0.85rem; display: flex; flex-direction: column; gap: 0.5rem; }
.reef-app-review-hint { margin: 0; font-size: 0.8rem; }
.reef-app-review-items { list-style: none; margin: 0; padding: 0; display: grid; gap: 0.35rem; }
.reef-app-review-item { border: 1px solid var(--line); border-radius: 6px; background: var(--bg); padding: 0.4rem 0.55rem; display: grid; gap: 0.2rem; }
.reef-app-review-top { display: flex; gap: 0.5rem; align-items: baseline; flex-wrap: wrap; }
.reef-app-review-link { border: none; background: none; padding: 0; color: var(--links); font-family: monospace; font-size: 0.8rem; cursor: pointer; overflow-wrap: anywhere; text-align: left; }
.reef-app-review-link:hover { text-decoration: underline; }
.reef-app-review-kind { font-size: 0.75rem; color: var(--muted); }
.reef-app-review-title { margin: 0; overflow-wrap: anywhere; }
.reef-app-review-held { margin: 0; font-size: 0.78rem; color: #b26a00; overflow-wrap: anywhere; }
.reef-app-review-acts { margin: 0.15rem 0 0; display: flex; gap: 0.4rem; }
.reef-app-runners { list-style: none; margin: 0; padding: 0; display: grid; gap: 0.3rem; }
.reef-app-runner { border: 1px solid var(--line); border-radius: 6px; background: var(--bg); padding: 0.35rem 0.5rem; cursor: pointer; }
.reef-app-runner.terminal { cursor: default; }
.reef-app-runner.picked { border-color: var(--links); box-shadow: 0 0 0 1px var(--links); }
.reef-app-runner-top { display: flex; gap: 0.45rem; align-items: baseline; flex-wrap: wrap; }
.reef-app-runner-where { color: var(--muted); font-family: monospace; font-size: 0.78rem; overflow-wrap: anywhere; }
.reef-app-runner-loop { margin-top: 0.15rem; }
.reef-app-runner-aside { margin-top: 0.15rem; font-size: 0.78rem; color: var(--reef-blocked); overflow-wrap: anywhere; }
.reef-app-runner .reef-app-actions { margin: 0.3rem 0 0; }
.reef-app-session-state { font-size: 0.75rem; color: var(--muted); }
.reef-app-session-state.s-working { color: var(--reef-progress); }
.reef-app-session-state.s-waiting { color: var(--links); }
.reef-app-session-state.s-gone, .reef-app-session-state.s-detached { color: var(--reef-blocked); }
.reef-app-session { display: grid; gap: 0.45rem; }
.reef-app-session-sum { margin: 0; color: var(--muted); }
.reef-app-transcript { list-style: none; margin: 0; padding: 0.4rem; max-height: 55vh; overflow-y: auto; border: 1px solid var(--line); border-radius: 6px; background: var(--bg); display: grid; gap: 0.3rem; font-size: 0.8rem; }
.reef-app-entry { overflow-wrap: anywhere; white-space: pre-wrap; }
.reef-app-entry.user { color: var(--links); }
.reef-app-entry.tool, .reef-app-entry.turn, .reef-app-entry.session { color: var(--muted); font-size: 0.75rem; white-space: normal; }
.reef-app-entry.output summary { color: var(--muted); cursor: pointer; font-size: 0.75rem; }
.reef-app-entry.output pre { margin: 0.2rem 0; max-height: 12rem; overflow: auto; background: var(--panel); padding: 0.3rem; border-radius: 4px; white-space: pre-wrap; }
.reef-app-entry.error summary { color: var(--reef-blocked); }
.reef-app-entry.note { color: var(--muted); font-style: italic; }
.reef-app-entry.asked, .reef-app-entry.answered { border-left: 3px solid var(--links); padding-left: 0.4rem; }
.reef-app-prompt { border: 1px solid var(--links); border-radius: 6px; padding: 0.5rem 0.6rem; background: var(--bg); display: grid; gap: 0.35rem; }
.reef-app-prompt-head { margin: 0; font-weight: 600; }
.reef-app-prompt-input { margin: 0; max-height: 14rem; overflow: auto; font-size: 0.75rem; background: var(--panel); padding: 0.3rem; border-radius: 4px; }
.reef-app-prompt .reef-app-actions { margin: 0; }
.reef-app-ask { margin: 0; padding: 0.35rem 0.5rem; border: 1px solid var(--line); border-radius: 6px; display: grid; gap: 0.25rem; }
.reef-app-ask legend { padding: 0 0.2rem; font-weight: 600; }
.reef-app-choice { display: flex; gap: 0.4rem; align-items: baseline; cursor: pointer; }
.reef-app-choice-text { overflow-wrap: anywhere; }
.reef-app-own { font: inherit; font-size: 0.85rem; color: var(--fg); background: var(--bg); border: 1px solid var(--line); border-radius: 4px; padding: 0.2rem 0.35rem; }
.reef-app-entry-question { margin-left: 0.6rem; }
.reef-app-plan-body { max-height: 26rem; overflow-y: auto; padding: 0.2rem 0.5rem; background: var(--panel); border-radius: 4px; white-space: normal; }
.reef-app-plan-body h1 { font-size: 1.05rem; }
.reef-app-plan-body h2 { font-size: 0.95rem; }
.reef-app-entry.asked summary { cursor: pointer; }
.reef-app-ended > summary { cursor: pointer; color: var(--muted); }
.reef-app-unchanged { margin: 0; color: var(--reef-progress); font-size: 0.8rem; }
.reef-app-decisions { margin-top: 0.6rem; font-size: 0.85rem; display: grid; gap: 0.5rem; }
.reef-app-decision { border: 1px solid var(--line); border-left: 3px solid var(--line); border-radius: 6px; padding: 0.4rem 0.55rem; background: var(--bg); display: grid; gap: 0.3rem; }
.reef-app-decision.approved, .reef-app-decision.answered { border-left-color: var(--reef-done); }
.reef-app-decision.rejected { border-left-color: var(--reef-blocked); }
.reef-app-decision.waiting { border-left-color: var(--reef-progress); }
.reef-app-decision-head { display: flex; gap: 0.45rem; align-items: baseline; flex-wrap: wrap; }
.reef-app-decision-number { font-family: monospace; color: var(--muted); }
.reef-app-decision-when { font-size: 0.75rem; margin-left: auto; }
.reef-app-verdict.approved, .reef-app-verdict.answered { color: var(--reef-done); border-color: var(--reef-done); }
.reef-app-verdict.rejected { color: var(--reef-blocked); border-color: var(--reef-blocked); }
.reef-app-verdict.waiting { color: var(--reef-progress); border-color: var(--reef-progress); }
.reef-app-feedback { margin: 0; padding: 0.2rem 0.5rem; border-left: 3px solid var(--reef-blocked); background: var(--panel); white-space: pre-wrap; }
.reef-app-decision-plan > summary { cursor: pointer; color: var(--muted); }
.reef-app-decision-asked { margin: 0; }
.reef-app-decision-choices { margin: 0.15rem 0 0; padding-left: 1.1rem; }
.reef-app-decision-choices li.picked { color: var(--reef-done); }
.reef-app-own-answer { margin: 0.15rem 0 0; font-style: italic; }
.reef-app-ended > .reef-app-runners { margin-top: 0.3rem; opacity: 0.75; }
.reef-app-test-runs { list-style: none; margin: 0.3rem 0 0; padding: 0; display: grid; gap: 0.3rem; }
.reef-app-ended > .reef-app-test-runs { opacity: 0.75; }
.reef-app-test-run { border: 1px solid var(--line); border-radius: 6px; background: var(--bg); padding: 0.35rem 0.5rem; }
.reef-app-run-state { font-size: 0.75rem; color: var(--muted); }
.reef-app-run-state.s-building, .reef-app-run-state.s-running { color: var(--reef-progress); }
.reef-app-run-state.s-passed { color: var(--reef-done); }
.reef-app-run-state.s-failed, .reef-app-run-state.s-stopped, .reef-app-run-state.s-gone { color: var(--reef-blocked); }
.reef-app-run-command { display: block; margin-top: 0.15rem; font-size: 0.78rem; overflow-wrap: anywhere; }
.reef-app-run-bar { display: flex; height: 5px; margin: 0.35rem 0 0.25rem; border-radius: 2.5px; overflow: hidden; background: color-mix(in srgb, var(--fg) 15%, transparent); }
.reef-app-run-bar > span { display: block; height: 100%; }
.reef-app-run-bar > .ended { background: var(--reef-progress); }
.reef-app-run-bar.s-passed > .ended { background: var(--reef-done); }
.reef-app-run-bar > .failed { background: var(--reef-blocked); }
.reef-app-run-bar.s-building { animation: reef-app-run-pulse 1.2s ease-in-out infinite alternate; }
@keyframes reef-app-run-pulse { from { opacity: 0.35; } to { opacity: 1; } }
.reef-app-run-counts, .reef-app-run-timing { font-size: 0.8rem; font-variant-numeric: tabular-nums; }
.reef-app-test-run .reef-app-runner-who { font-size: 0.75rem; color: var(--muted); }
.reef-app-run { font-size: 0.85rem; display: grid; gap: 0.2rem; margin-top: 0.4rem; }
.reef-app-run-head { display: flex; gap: 0.45rem; align-items: baseline; flex-wrap: wrap; }
.reef-app-run-where { color: var(--muted); font-size: 0.78rem; overflow-wrap: anywhere; }
.reef-app-run-sub { margin: 0.6rem 0 0.2rem; font-size: 0.85rem; color: var(--muted); }
.reef-app-run-binaries { width: 100%; border-collapse: collapse; font-size: 0.78rem; }
.reef-app-run-binaries th, .reef-app-run-binaries td { text-align: left; padding: 0.15rem 0.3rem; border-bottom: 1px solid var(--line); vertical-align: top; }
.reef-app-run-binaries th { color: var(--muted); font-weight: normal; }
.reef-app-run-binaries td.n { font-variant-numeric: tabular-nums; white-space: nowrap; }
.reef-app-run-binaries tr.s-running td { color: var(--reef-progress); }
.reef-app-run-binaries tr.s-not-run td, .reef-app-run-binaries tr.s-waiting td { color: var(--muted); }
.reef-app-run-binaries tr.failing td:first-child { box-shadow: inset 3px 0 var(--reef-blocked); }
.reef-app-run-package { overflow-wrap: anywhere; }
.reef-app-run-target { color: var(--muted); overflow-wrap: anywhere; }
.reef-app-run-failure { border: 1px solid var(--line); border-left: 3px solid var(--reef-blocked); border-radius: 6px; padding: 0.3rem 0.5rem; margin-bottom: 0.3rem; background: var(--bg); }
.reef-app-run-failure > summary { cursor: pointer; overflow-wrap: anywhere; }
.reef-app-run-output { max-height: 24rem; overflow: auto; margin: 0.3rem 0 0; padding: 0.4rem; font-size: 0.75rem; white-space: pre-wrap; overflow-wrap: anywhere; background: var(--panel); border-radius: 4px; }
.reef-app-run-others { list-style: none; margin: 0; padding: 0; display: grid; gap: 0.2rem; }
button.reef-app-run-pick { display: block; width: 100%; padding: 0.2rem 0.35rem; border: 1px solid var(--line); border-radius: 4px; background: var(--bg); color: var(--fg); font: inherit; font-size: 0.8rem; text-align: left; cursor: pointer; }
button.reef-app-run-pick:hover { border-color: var(--links); }
.reef-run-bg { fill: color-mix(in srgb, var(--fg) 15%, transparent); }
.reef-run-bar { fill: var(--reef-progress); }
.reef-run.failing .reef-run-bar { fill: var(--reef-blocked); }
.reef-run.s-building .reef-run-bg { animation: reef-app-run-pulse 1.2s ease-in-out infinite alternate; }
.reef-scoped { --scope: var(--reef-muted); --scope-fg: #fff; }
.reef-scoped.k-queue.s-active { --scope: var(--reef-progress); --scope-fg: #333; }
.reef-scoped.k-queue.s-next { --scope: var(--reef-ready); }
.reef-scoped.k-queue.s-waiting { --scope: var(--reef-border); --scope-fg: var(--fg); }
.reef-scoped.k-queue.s-blocked { --scope: var(--reef-blocked); --scope-fg: #fff; }
.reef-scoped.k-comments { --scope: var(--reef-comments); }
.reef-scoped.k-questions { --scope: var(--reef-questions); }
@media (prefers-color-scheme: dark) { .reef-scoped, .reef-scoped.k-queue.s-active { --scope-fg: var(--bg); } }
.reef-scoped-key { fill: var(--scope); stroke: var(--reef-box); stroke-width: 1.5px; }
.reef-scoped-half { fill: var(--reef-box); }
.reef-scoped text { font-size: 10px; font-weight: 600; font-variant-numeric: tabular-nums; pointer-events: none; }
.reef-scoped-scope { fill: var(--scope-fg); }
.reef-scoped-value { fill: var(--fg); }
.reef-scoped.compact .reef-scoped-value { fill: var(--scope-fg); }
.reef-app-pane-link { font-size: 0.9rem; }
.reef-app-panes .reef-app-mode-pick { font-size: 0.85rem; padding: 0.15rem 0.65rem; }
.reef-app-mode-pick:disabled { cursor: default; opacity: 0.55; }
.reef-app-side-panes { display: inline-flex; margin: 0 0 0.5rem; }
.reef-app-side-panes .reef-app-mode-pick { font-size: 0.8rem; }
.reef-app-panes .reef-app-mode-pick[data-held=true] { text-decoration: underline dotted; text-underline-offset: 3px; }
@media (max-width: 1000px) {
  .reef-app-bar { gap: 0.4rem; }
  .reef-app-back-word { display: none; }
  .reef-app-panes .reef-app-mode-pick { padding: 0.15rem 0.5rem; }
}
.reef-app-to-side { position: absolute; top: 8px; right: 8px; z-index: 1; display: inline-flex; align-items: center; padding: 5px 6px; border: 1px solid var(--reef-border); border-radius: 6px; background: color-mix(in srgb, var(--bg) 88%, transparent); color: var(--fg); cursor: pointer; opacity: 0.8; }
.reef-app-to-side:hover, .reef-app-to-side:focus-visible { opacity: 1; color: var(--links); }
.reef-has-side .reef-app-to-side { right: calc(var(--reef-side-w) + 8px); }
.reef-app-docs-main { position: absolute; inset: 0; display: flex; background: var(--bg); color: var(--fg); }
.reef-has-side .reef-app-docs-main { right: var(--reef-side-w); }
.reef-app-activity-main { position: absolute; inset: 0; overflow-y: auto; background: var(--bg); color: var(--fg); }
.reef-has-side .reef-app-activity-main { right: var(--reef-side-w); }
.reef-app-activity-main { container: reef-main / inline-size; }
@container reef-main (max-width: 840px) { .reef-app-activity-main .reef-app-activity-head:first-child { padding-right: 2.5rem; } }
.reef-app-activity { max-width: 750px; margin: 0 auto; padding: 1rem 1.25rem 2rem; box-sizing: border-box; line-height: 1.45; }
.reef-app-activity-title { margin: 0 0 0.5rem; font-size: 1.25rem; }
.reef-app-activity-head { display: flex; flex-wrap: wrap; gap: 0.5rem 1rem; align-items: baseline; }
.reef-app-activity-head .reef-app-mode { margin-left: auto; }
.reef-app-changes-title { margin-top: 1.25rem; }
.reef-app-calendar { --reef-cal-w: 10px; --reef-cal-h: 10px; margin: 0 0 0.5rem; }
.reef-app-calendar[data-by=hour] { --reef-cal-w: 18px; --reef-cal-h: 9px; }
.reef-app-calendar-total { margin: 0 0 0.4rem; font-size: 0.85rem; }
.reef-app-calendar-scroll { overflow-x: auto; padding: 2px 0 4px; }
.reef-app-calendar-grid { display: grid; gap: 2px; width: max-content; font-size: 0.7rem; color: var(--muted); }
.reef-app-calendar-col { white-space: nowrap; line-height: 1; padding-bottom: 3px; overflow: visible; }
.reef-app-calendar-row { line-height: var(--reef-cal-h); padding-right: 4px; white-space: nowrap; font-size: 0.65rem; }
.reef-app-calendar[data-by=hour] .reef-app-calendar-row { line-height: 1; align-self: start; }
.reef-app-cell, .reef-app-cell-key { box-sizing: border-box; width: var(--reef-cal-w); height: var(--reef-cal-h); padding: 0; border: 0; border-radius: 2px; background: var(--reef-cal-empty); }
.reef-app-cell { cursor: pointer; }
.reef-app-cell:hover { outline: 1px solid var(--muted); outline-offset: 0; }
.reef-app-cell[aria-pressed=true] { outline: 2px solid var(--fg); outline-offset: 1px; }
.reef-app-cell:focus-visible { outline: 2px solid var(--links); outline-offset: 1px; }
.reef-app-cell[data-step="1"], .reef-app-cell-key[data-step="1"] { background: var(--reef-cal-1); }
.reef-app-cell[data-step="2"], .reef-app-cell-key[data-step="2"] { background: var(--reef-cal-2); }
.reef-app-cell[data-step="3"], .reef-app-cell-key[data-step="3"] { background: var(--reef-cal-3); }
.reef-app-cell[data-step="4"], .reef-app-cell-key[data-step="4"] { background: var(--reef-cal-4); }
.reef-app-cell[data-step="5"], .reef-app-cell-key[data-step="5"] { background: var(--reef-cal-5); }
.reef-app-calendar-legend { display: flex; gap: 2px; align-items: center; justify-content: flex-end; font-size: 0.72rem; }
.reef-app-calendar-legend .reef-app-muted:first-child { margin-right: 4px; }
.reef-app-calendar-legend .reef-app-muted:last-child { margin-left: 4px; }
.reef-app-calendar[data-by=hour] .reef-app-cell-key { width: 10px; height: 10px; }
.reef-app-writes { list-style: none; margin: 0; padding: 0; }
.reef-app-write { padding: 0.5rem 0; border-bottom: 1px dashed var(--line); }
.reef-app-write:last-child { border-bottom: none; }
.reef-app-write-head { font-size: 0.78rem; color: var(--muted); }
.reef-app-write-subjects { list-style: none; margin: 0.2rem 0 0; padding: 0; display: grid; gap: 0.15rem; }
.reef-app-write-node, .reef-app-write-page { font-size: 0.9rem; overflow-wrap: anywhere; }
button.reef-app-write-id, button.reef-app-write-path { padding: 0; border: none; background: none; color: var(--links); font: inherit; cursor: pointer; }
button.reef-app-write-id:hover, button.reef-app-write-path:hover { text-decoration: underline; }
.reef-app-write-id.gone, .reef-app-write-path.gone { color: var(--muted); }
.reef-app-write-path, .reef-app-write-version { font-family: monospace; }
.reef-app-write-version { font-size: 0.8rem; color: var(--muted); }
.reef-app-write-title { color: var(--fg); }
.reef-app-write-what { color: var(--muted); }
.reef-side.reef-app-side-docs { display: flex; flex-direction: column; overflow: visible; padding-bottom: 0; container: reef-side / inline-size; }
.reef-app-side-head { flex: none; display: flex; align-items: flex-start; gap: 0.5rem; }
.reef-app-side-head .reef-close { position: static; float: none; margin-left: auto; }
.reef-app-side-docs > .reef-app-book { flex: 1; min-height: 0; }
.reef-side.reef-app-side-graph { display: flex; flex-direction: column; overflow: hidden; padding: 0; }
.reef-app-side-graph > .reef-app-side-head { align-items: center; padding: 8px 12px 6px 16px; border-bottom: 1px solid var(--sidebar-spacer, var(--reef-border)); }
.reef-app-side-title { font-size: 0.85rem; }
.reef-app-side-zoom { display: inline-flex; gap: 4px; }
.reef-app-side-zoom .reef-button { padding: 1px 8px; font-size: 0.8rem; }
.reef-app-side-board { position: relative; flex: 1 1 auto; min-height: 0; }
.reef-app-side-board > .reef-svg { position: absolute; inset: 0; }
.reef-app-side-graph.split > .reef-app-side-board { flex: 0 0 45%; min-height: 160px; }
.reef-app-side-graph > .reef-side { position: relative; inset: auto; width: auto; flex: 1 1 0; min-height: 0; border-left: 0; border-top: 1px solid var(--sidebar-spacer, var(--reef-border)); box-shadow: none; }
.reef-side.reef-app-side-timeline { display: flex; flex-direction: column; overflow: hidden; padding-bottom: 0; }
.reef-app-side-timeline > .reef-app-activity { flex: 1; min-height: 0; overflow-y: auto; max-width: none; margin: 0; padding: 0 0 1.5rem; }
.reef-side-slot { display: contents; }
.reef-float { position: fixed; z-index: 10; display: flex; flex-direction: column; box-sizing: border-box; color: var(--sidebar-fg, var(--fg)); background: var(--sidebar-bg, var(--bg)); border: 1px solid var(--sidebar-spacer, var(--reef-border)); border-radius: 8px; box-shadow: 0 10px 32px rgba(0, 0, 0, 0.28); }
.reef-float > .reef-side { position: relative; inset: auto; width: auto; flex: 1; min-height: 0; border-left: 0; border-radius: 0 0 8px 8px; box-shadow: none; }
.reef-float-head { flex: none; height: 18px; display: flex; align-items: center; justify-content: center; cursor: grab; touch-action: none; background: var(--reef-frame); border-bottom: 1px solid var(--sidebar-spacer, var(--reef-border)); border-radius: 7px 7px 0 0; }
.reef-float-head::before { content: ""; width: 36px; height: 4px; border-radius: 2px; background: var(--reef-border); transition: background 120ms; }
.reef-float-head:hover::before, .reef-float-head:focus-visible::before { background: var(--links); }
.reef-float-head:focus, .reef-float-grip:focus { outline: none; }
.reef-float-grip { position: absolute; z-index: 3; touch-action: none; }
.reef-float-grip::after { content: ""; position: absolute; border-radius: 2px; background: transparent; transition: background 120ms; }
.reef-float-grip:hover::after, .reef-float-grip:focus-visible::after { background: var(--links); }
.reef-float-grip[data-grip=n] { top: -4px; left: 10px; right: 10px; height: 8px; cursor: ns-resize; }
.reef-float-grip[data-grip=s] { bottom: -4px; left: 10px; right: 10px; height: 8px; cursor: ns-resize; }
.reef-float-grip[data-grip=e] { right: -4px; top: 10px; bottom: 10px; width: 8px; cursor: ew-resize; }
.reef-float-grip[data-grip=w] { left: -4px; top: 10px; bottom: 10px; width: 8px; cursor: ew-resize; }
.reef-float-grip[data-grip=ne] { top: -5px; right: -5px; width: 14px; height: 14px; cursor: nesw-resize; }
.reef-float-grip[data-grip=nw] { top: -5px; left: -5px; width: 14px; height: 14px; cursor: nwse-resize; }
.reef-float-grip[data-grip=se] { bottom: -5px; right: -5px; width: 14px; height: 14px; cursor: nwse-resize; }
.reef-float-grip[data-grip=sw] { bottom: -5px; left: -5px; width: 14px; height: 14px; cursor: nesw-resize; }
.reef-float-grip[data-grip=n]::after, .reef-float-grip[data-grip=s]::after { left: 0; right: 0; top: 3px; height: 2px; }
.reef-float-grip[data-grip=e]::after, .reef-float-grip[data-grip=w]::after { top: 0; bottom: 0; left: 3px; width: 2px; }
.reef-float-grip[data-grip=ne]::after, .reef-float-grip[data-grip=nw]::after, .reef-float-grip[data-grip=se]::after, .reef-float-grip[data-grip=sw]::after { inset: 4px; border-radius: 50%; }
.reef-float-drag, .reef-float-drag * { cursor: var(--reef-drag-cursor) !important; user-select: none !important; }
.reef-dock { position: sticky; top: 0; float: right; z-index: 2; display: inline-flex; align-items: center; padding: 4px 6px; border: 0; background: none; color: inherit; cursor: pointer; opacity: 0.75; }
.reef-dock:hover, .reef-dock:focus-visible { opacity: 1; color: var(--links); }
.reef-dock-icon { width: 15px; height: 15px; fill: none; stroke: currentColor; stroke-width: 1.4; stroke-linecap: round; stroke-linejoin: round; }
.reef-dock-icon .reef-dock-fill { fill: currentColor; stroke: none; }
.reef-app-side-head .reef-dock { position: static; float: none; margin-left: auto; }
.reef-app-side-head .reef-dock ~ .reef-close { margin-left: 0; }
.reef-dock-zone { position: absolute; top: 0; right: 0; bottom: 0; z-index: 9; width: 10px; pointer-events: none; background: color-mix(in srgb, var(--links) 30%, transparent); transition: width 120ms, background 120ms; }
.reef-dock-zone.on { width: var(--reef-side-w); background: color-mix(in srgb, var(--links) 16%, transparent); box-shadow: inset 3px 0 0 var(--links); }
.reef-app-book.side .reef-app-book-page { padding: 0 2px 24px; }
.reef-side .reef-app-chapter { margin-top: 0.6em; }
.reef-side .reef-app-book-main { font-size: 14px; }
.reef-side .reef-app-book-main h1 { font-size: 1.6em; margin: 0.6em 0 0.4em; }
.reef-side .reef-app-book-main h2 { font-size: 1.3em; margin: 2em 0 0.4em; }
.reef-side .reef-app-book-main h3 { font-size: 1.1em; text-transform: none; letter-spacing: normal; color: inherit; margin: 1.8em 0 0.4em; }
.reef-side .reef-app-book-main ul { padding-left: 1.6em; list-style: disc; }
.reef-app-book { flex: 1; min-width: 0; display: flex; overflow: hidden; --reef-book-bar-w: min(300px, 40vw); --reef-done: #2e7d32; --reef-progress: #e0a100; --reef-blocked: #d32f2f; --reef-ready: var(--links); --reef-border: color-mix(in srgb, var(--fg) 40%, var(--bg)); }
.reef-app-book.side { --reef-book-bar-w: 300px; }
.reef-app-book-bar { flex: none; display: flex; width: var(--reef-book-bar-w); margin-left: calc(-1 * var(--reef-book-bar-w)); visibility: hidden; overflow: hidden; box-sizing: border-box; background: var(--panel); border-right: 1px solid var(--line); font-size: 0.875rem; }
.reef-app-book.open > .reef-app-book-bar { margin-left: 0; visibility: visible; }
.reef-app-book-bar-in { flex: 1; min-width: 0; overflow-y: auto; box-sizing: border-box; padding: 10px 15px; }
.reef-app-book.slides > .reef-app-book-bar { transition: margin-left 0.3s ease, visibility 0.3s; }
.reef-app-book.slides > .reef-app-book-bar > .reef-app-book-bar-in { transition: transform 0.3s ease; }
@container reef-side (max-width: 599.98px) {
  .reef-app-book.side > .reef-app-book-bar { position: absolute; z-index: 2; top: 0; bottom: 0; left: max(calc(-1 * var(--reef-book-bar-w)), calc(100% + 1px - var(--reef-stage-w, 100vw))); margin-left: 0; background: none; border-right: 0; }
  .reef-float .reef-app-book.side > .reef-app-book-bar { left: max(calc(-1 * var(--reef-book-bar-w)), calc(-1px - var(--reef-float-x, 0px))); }
  .reef-app-book.side > .reef-app-book-bar > .reef-app-book-bar-in { background: var(--panel); border-left: 1px solid var(--line); box-shadow: inset -6px 0 10px -8px rgba(0, 0, 0, 0.3); transform: translateX(100%); }
  .reef-app-book.side.open > .reef-app-book-bar > .reef-app-book-bar-in { transform: none; }
  .reef-app-book.side.slides > .reef-app-book-bar { transition: visibility 0.3s; }
}
@media (prefers-reduced-motion: reduce) { .reef-app-book-bar, .reef-app-book-bar-in { transition: none !important; } }
.reef-app-book-pane { flex: 1; min-width: 0; display: flex; flex-direction: column; }
.reef-app-book-menu { flex: none; display: flex; align-items: center; height: 36px; padding: 0 8px; }
.reef-app-book.side .reef-app-book-menu { height: 28px; padding: 0; }
.reef-app-book-toggle { position: relative; z-index: 3; display: inline-flex; align-items: center; justify-content: center; width: 32px; height: 28px; padding: 0; border: 0; border-radius: 4px; background: var(--bg); color: var(--muted); cursor: pointer; }
.reef-app-book-toggle:hover, .reef-app-book-toggle:focus-visible { color: var(--links); }
.reef-app-book-toggle-icon { width: 16px; height: 16px; fill: none; stroke: currentColor; stroke-width: 1.6; stroke-linecap: round; }
.reef-app-book-title { margin: 0.4em 0 0.6em; font-weight: 700; }
.reef-app-chapters { list-style: none; margin: 0; padding: 0; line-height: 2.2em; }
.reef-app-section { padding-left: 20px; line-height: 1.9em; }
.reef-app-chapter { line-height: 1.5em; margin-top: 0.6em; }
.reef-app-chapter-line { display: flex; align-items: baseline; gap: 0.3rem; }
.reef-app-chapter-line > a { flex: 1; min-width: 0; color: var(--fg); text-decoration: none; overflow-wrap: anywhere; }
.reef-app-chapter-line > a:hover, .reef-app-chapter-line > a.active { color: var(--links); }
.reef-app-chapter-line > a.active { font-weight: 600; }
.reef-app-chapter-draft { flex: 1; min-width: 0; color: var(--muted); overflow-wrap: anywhere; }
.reef-app-fold { flex: none; font: inherit; color: var(--fg); background: none; border: 0; padding: 0 10px; cursor: pointer; opacity: 0.68; transition: transform 0.3s; }
.reef-app-fold:hover { opacity: 1; }
.reef-app-chapter.expanded > .reef-app-chapter-line > .reef-app-fold { transform: rotate(90deg); }
.reef-app-part { margin: 5px 0; font-weight: 700; }
.reef-app-spacer { height: 3px; margin: 5px 0; background: var(--line); }
.reef-app-book-page { flex: 1; min-height: 0; overflow-y: auto; box-sizing: border-box; padding: 0 15px 50px; }
.reef-app-book-main { max-width: 750px; margin: 0 auto; font-size: 1rem; line-height: 1.45; }
.reef-app-book-main.fills { max-width: none; height: 100%; display: flex; flex-direction: column; box-sizing: border-box; padding-bottom: 8px; }
.reef-app-book-page:has(.reef-app-book-main.fills) { padding-bottom: 0; overflow: hidden; }
.reef-app-run { display: contents; }
.reef-app-book-main h1, .reef-app-book-main h2, .reef-app-book-main h3, .reef-app-book-main h4 { line-height: 1.25; }
.reef-app-book-main h2, .reef-app-book-main h3 { margin-block-start: 2.5em; }
.reef-app-book-main h4, .reef-app-book-main h5 { margin-block-start: 2em; }
.reef-app-book-main a { text-decoration: none; }
.reef-app-book-main a:hover { text-decoration: underline; }
.reef-app-book-main img { max-width: 100%; }
.reef-app-book-main table { margin: 0 auto; border-collapse: collapse; }
.reef-app-book-main table td, .reef-app-book-main table th { padding: 3px 20px; border: 1px solid var(--line); }
.reef-app-book-main table thead { background: var(--panel); }
.reef-app-book-main table thead th { font-weight: 700; }
.reef-app-book-main table tbody tr:nth-child(2n) { background: color-mix(in srgb, var(--panel) 55%, var(--bg)); }
.reef-app-book-main blockquote { margin: 20px 0; padding: 0 20px; background: var(--panel); border-block: 0.1em solid var(--line); }
.reef-app-book-main :not(pre) > code { padding: 0.1em 0.3em; border-radius: 3px; background: var(--panel); }
.reef-app-book-main pre { padding: 1rem; overflow-x: auto; border-radius: 4px; background: var(--panel); line-height: 1.4; }
.reef-app-book-main pre > code { font-size: 0.875em; }
.reef-hl .hl-comment { color: var(--hl-comment); }
.reef-hl .hl-string, .reef-hl .hl-markup.hl-raw { color: var(--hl-string); }
.reef-hl .hl-keyword, .reef-hl .hl-storage { color: var(--hl-keyword); }
.reef-hl .hl-constant, .reef-hl .hl-support.hl-type, .reef-hl .hl-variable.hl-language, .reef-hl .hl-meta.hl-annotation { color: var(--hl-number); }
.reef-hl .hl-entity.hl-name, .reef-hl .hl-entity.hl-section, .reef-hl .hl-markup.hl-heading, .reef-hl .hl-support.hl-function, .reef-hl .hl-support.hl-macro, .reef-hl .hl-variable.hl-function { color: var(--hl-title); }
.reef-hl .hl-entity.hl-name.hl-tag, .reef-hl .hl-keyword.hl-name, .reef-hl .hl-variable.hl-other.hl-readwrite, .reef-hl .hl-variable.hl-parameter.hl-option { color: var(--hl-variable); }
.reef-hl .hl-keyword.hl-operator { color: inherit; }
.reef-hl .hl-markup.hl-bold { font-weight: 700; }
.reef-code-mark { display: inline-flex; align-items: baseline; gap: 0.25em; margin-left: 0.5em; padding: 0.05em 0.5em; vertical-align: middle; font: 600 0.55em/1.4 system-ui, sans-serif; color: color-mix(in srgb, var(--fg) 70%, var(--bg)); background: none; border: 1px solid color-mix(in srgb, var(--fg) 35%, var(--bg)); border-radius: 999px; cursor: pointer; }
.reef-code-mark:hover, .reef-code-mark:focus-visible { color: var(--links); border-color: var(--links); }
.reef-code-mark .reef-code-glyph { font-family: monospace; }
.reef-code-mark.flagged { color: var(--reef-progress); border-color: var(--reef-progress); }
.reef-code-flag { margin-left: 0.2em; }
p.reef-code-lead { margin: 0.5em 0 0; text-align: right; }
p.reef-code-lead .reef-code-mark { font-size: 0.8rem; }
.reef-app-book-pane:has(> .reef-app-code-side) { position: relative; }
.reef-app-code-side { position: absolute; z-index: 3; top: 0; right: 0; bottom: 0; width: min(30rem, 92%); display: flex; flex-direction: column; box-sizing: border-box; color: var(--sidebar-fg, var(--fg)); background: var(--sidebar-bg, var(--bg)); border-left: 1px solid var(--sidebar-spacer, var(--reef-border)); box-shadow: -6px 0 18px rgba(0, 0, 0, 0.16); font-size: 0.9rem; }
.reef-app-code-head { flex: none; display: flex; align-items: center; gap: 0.5rem; padding: 0.45rem 0.4rem 0.45rem 0.8rem; border-bottom: 1px solid var(--sidebar-spacer, var(--reef-border)); }
.reef-app-code-head .reef-close { position: static; float: none; margin-left: auto; }
.reef-app-code-label { flex: none; font-size: 0.7rem; font-weight: 700; letter-spacing: 0.06em; text-transform: uppercase; color: var(--muted); }
.reef-app-code-title { min-width: 0; font-weight: 600; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.reef-app-code-count { flex: none; font-size: 0.75rem; font-weight: 600; color: var(--reef-progress); }
.reef-app-code-body { flex: 1; min-height: 0; overflow-y: auto; padding: 0.4rem 0.6rem 1.5rem; }
.reef-app-tied { list-style: none; margin: 0; padding: 0; }
.reef-app-book-main ul.reef-app-tied { padding-left: 0; list-style: none; }
.reef-app-tied-item { margin: 0; border-bottom: 1px solid var(--line); }
.reef-app-tied-item.flagged { box-shadow: inset 3px 0 0 var(--reef-progress); }
.reef-app-tied-head { width: 100%; display: flex; flex-wrap: wrap; align-items: baseline; gap: 0.15rem 0.55rem; padding: 0.4rem 0.5rem; font: inherit; text-align: left; color: inherit; background: none; border: 0; cursor: pointer; }
.reef-app-tied-head:hover, .reef-app-tied-head:focus-visible { background: var(--panel); }
.reef-app-tied-head[aria-expanded="true"] { background: color-mix(in srgb, var(--panel) 70%, var(--bg)); }
.reef-app-tied-flag { flex: none; font-size: 0.78rem; font-weight: 600; color: var(--reef-progress); }
.reef-app-tied-name { font-family: monospace; font-weight: 600; overflow-wrap: anywhere; }
.reef-app-book-main .reef-app-tied-name { padding: 0; background: none; }
.reef-app-tied-kind { font-size: 0.75rem; color: var(--muted); }
.reef-app-tied-file { margin-left: auto; font-family: monospace; font-size: 0.75rem; color: var(--muted); overflow-wrap: anywhere; }
.reef-app-tied-view { padding: 0.2rem 0.5rem 0.7rem; }
.reef-app-tied-at, .reef-app-tied-since { margin: 0.3rem 0; font-size: 0.8rem; color: var(--muted); overflow-wrap: anywhere; }
.reef-app-tied-change { margin: 0.4rem 0 0.6rem; }
.reef-app-tied-since { color: inherit; }
.reef-app-tied-change .reef-app-diff { border: 1px solid var(--line); border-radius: 4px; }
.reef-app-book-main .reef-app-tied .reef-app-hunks { margin: 0; }
.reef-app-book-main .reef-app-tied .reef-app-hunks td { padding: 0 0.4rem; border: 0; }
.reef-app-book-main .reef-app-tied .reef-app-hunks tbody tr:nth-child(2n) { background: none; }
.reef-app-book-main .reef-app-tied .reef-app-line.added { background: var(--add-bg); }
.reef-app-book-main .reef-app-tied .reef-app-line.removed { background: var(--del-bg); }
.reef-app-tied-confirm { display: flex; justify-content: flex-end; margin-top: 0.45rem; }
.reef-app-tied-said { margin: 0.35rem 0 0; font-size: 0.8rem; }
.reef-app-tied-source pre { margin: 0.3rem 0 0; padding: 0.6rem 0.75rem; overflow-x: auto; border-radius: 4px; background: var(--panel); line-height: 1.4; font-size: 0.8rem; }
.reef-app-tied-source pre > code { font-size: inherit; }
.reef-app-code-main { position: absolute; inset: 0; display: flex; flex-direction: column; background: var(--bg); color: var(--fg); outline: none; }
.reef-has-side .reef-app-code-main { right: var(--reef-side-w); }
.reef-app-code-bar { flex: none; display: flex; flex-wrap: wrap; align-items: center; gap: 0.35rem 0.75rem; padding: 0.45rem 3rem 0.45rem 0.8rem; border-bottom: 1px solid var(--line); font-size: 0.85rem; }
.reef-app-code-bar.side { padding: 6px 12px 6px 16px; }
.reef-app-code-trail { display: flex; flex-wrap: wrap; align-items: center; gap: 0.1rem 0.3rem; min-width: 0; }
.reef-app-code-crumb { font: inherit; padding: 1px 4px; color: var(--links); background: none; border: 0; border-radius: 3px; cursor: pointer; overflow-wrap: anywhere; }
button.reef-app-code-crumb:hover, button.reef-app-code-crumb:focus-visible { background: var(--panel); }
strong.reef-app-code-crumb { color: inherit; cursor: default; }
.reef-app-code-sep { color: var(--muted); }
.reef-app-code-at { font-size: 0.78rem; color: var(--muted); }
.reef-app-code-find { position: relative; margin-left: auto; }
.reef-app-code-search { width: 15rem; font: inherit; padding: 2px 6px; color: inherit; background: var(--bg); border: 1px solid var(--line); border-radius: 4px; }
.reef-app-code-hits { position: absolute; z-index: 30; top: calc(100% + 4px); right: 0; width: min(32rem, 85vw); max-height: min(28rem, 70vh); overflow: auto; list-style: none; margin: 0; padding: 0.2rem 0; color: var(--fg); background: var(--theme-popup-bg, var(--bg)); border: 1px solid var(--theme-popup-border, var(--line)); border-radius: 8px; box-shadow: 0 10px 32px rgba(0, 0, 0, 0.3); }
.reef-app-code-bar.side { position: relative; }
.reef-app-code-bar.side .reef-app-code-find { position: static; }
.reef-app-code-bar.side .reef-app-code-hits { top: 100%; left: 8px; right: 8px; width: auto; }
.reef-app-code-hit + .reef-app-code-hit { border-top: 1px solid var(--line); }
.reef-app-code-hit-open { display: flex; flex-direction: column; gap: 0.15rem; width: 100%; box-sizing: border-box; padding: 0.35rem 0.6rem; text-align: left; font: inherit; color: inherit; background: none; border: 0; cursor: pointer; }
.reef-app-code-hit-open:hover, .reef-app-code-hit-open:focus-visible { background: var(--panel); outline: none; }
.reef-app-code-hit.first > .reef-app-code-hit-open { box-shadow: inset 2px 0 0 var(--links); }
.reef-app-code-hit-head { display: flex; gap: 0.45rem; align-items: baseline; min-width: 0; }
.reef-app-code-hit-kind { flex: none; padding: 0 0.4rem; font-size: 0.72rem; color: var(--reef-kind, var(--muted)); border: 1px solid var(--reef-kind, var(--line)); border-radius: 999px; }
.reef-app-code-hit-path { font-size: 0.8rem; overflow-wrap: anywhere; }
.reef-app-code-hit-snippet { font-size: 0.8rem; color: var(--muted); overflow-wrap: anywhere; }
.reef-app-code-hits mark { color: inherit; background: color-mix(in srgb, var(--links) 28%, transparent); border-radius: 2px; }
.reef-app-code-bar .reef-app-code-signatures[aria-pressed="true"], .reef-app-code-bar .reef-app-code-inline[aria-pressed="true"] { background: var(--panel); border-color: var(--fg); font-weight: 600; box-shadow: inset 0 1px 2px rgba(0, 0, 0, 0.18); }
.reef-app-code-body-row { position: relative; flex: 1 1 auto; min-height: 0; display: flex; }
.reef-app-code { position: relative; flex: 1 1 auto; min-width: 0; min-height: 0; }
.reef-app-code > .reef-svg { position: absolute; inset: 0; }
.reef-app-side-board > .reef-app-code { position: absolute; inset: 0; }
.reef-app-code-none code { font-size: 0.92em; }
.reef-app-code-item { flex: 0 0 min(30rem, 45%); display: flex; flex-direction: column; min-height: 0; box-sizing: border-box; color: var(--sidebar-fg, var(--fg)); background: var(--sidebar-bg, var(--bg)); border-left: 1px solid var(--sidebar-spacer, var(--reef-border)); font-size: 0.9rem; }
.reef-side.reef-app-side-code { display: flex; flex-direction: column; overflow: hidden; padding: 0; outline: none; }
.reef-app-side-code > .reef-app-side-head { align-items: center; padding: 8px 12px 0 16px; }
.reef-app-side-code.split > .reef-app-side-board { flex: 0 0 45%; min-height: 160px; }
.reef-app-side-code > .reef-app-code-item { flex: 1 1 0; border-left: 0; border-top: 1px solid var(--sidebar-spacer, var(--reef-border)); }
.reef-app-code-where { margin: 0.2rem 0 0.5rem; font-size: 0.8rem; color: var(--muted); overflow-wrap: anywhere; }
.reef-app-code-part > h3 { display: flex; align-items: baseline; gap: 0.45rem; margin: 0.9rem 0 0.3rem; font-size: 0.75rem; font-weight: 700; letter-spacing: 0.06em; text-transform: uppercase; color: var(--muted); }
.reef-app-code-n { font-variant-numeric: tabular-nums; color: var(--fg); letter-spacing: 0; }
.reef-app-code-edges > h4 { margin: 0.5rem 0 0.15rem; font-size: 0.78rem; font-weight: 600; }
.reef-app-code-list { list-style: none; margin: 0; padding: 0; }
.reef-app-code-row { margin: 0; border-bottom: 1px solid var(--line); }
.reef-app-code-row.flagged { box-shadow: inset 3px 0 0 var(--reef-progress); }
.reef-app-code-open { width: 100%; display: flex; flex-wrap: wrap; align-items: baseline; gap: 0.15rem 0.55rem; padding: 0.3rem 0.5rem; font: inherit; text-align: left; color: inherit; background: none; border: 0; cursor: pointer; }
.reef-app-code-open:hover, .reef-app-code-open:focus-visible { background: var(--panel); }
.reef-app-code-name { font-weight: 600; overflow-wrap: anywhere; }
code.reef-app-code-name { font-family: monospace; }
.reef-app-code, .reef-app-code-hits { --reef-kind-crate: #5856c9; --reef-kind-mod: #5b6f86; --reef-kind-fn: #0969da; --reef-kind-type: #1b7c83; --reef-kind-trait: #8250df; --reef-kind-impl: #6e7781; --reef-kind-value: #bc4c00; --reef-kind-macro: #bf3989; --reef-kind-member: #6e7781; }
:is(.reef-app-code, .reef-app-code-hits) .kind-crate { --reef-kind: var(--reef-kind-crate); }
:is(.reef-app-code, .reef-app-code-hits) .kind-mod { --reef-kind: var(--reef-kind-mod); }
:is(.reef-app-code, .reef-app-code-hits) .kind-fn { --reef-kind: var(--reef-kind-fn); }
:is(.reef-app-code, .reef-app-code-hits) :is(.kind-struct, .kind-enum, .kind-union, .kind-type) { --reef-kind: var(--reef-kind-type); }
:is(.reef-app-code, .reef-app-code-hits) .kind-trait { --reef-kind: var(--reef-kind-trait); }
:is(.reef-app-code, .reef-app-code-hits) .kind-impl { --reef-kind: var(--reef-kind-impl); }
:is(.reef-app-code, .reef-app-code-hits) :is(.kind-const, .kind-static) { --reef-kind: var(--reef-kind-value); }
:is(.reef-app-code, .reef-app-code-hits) .kind-macro { --reef-kind: var(--reef-kind-macro); }
:is(.reef-app-code, .reef-app-code-hits) :is(.kind-variant, .kind-field, .kind-item) { --reef-kind: var(--reef-kind-member); }
.reef-code-pill rect { fill: var(--reef-box); stroke: var(--reef-muted); stroke-width: 1.2px; }
.reef-code-pill text { fill: var(--reef-muted); font-size: 10.5px; font-weight: 600; font-variant-numeric: tabular-nums; }
.reef-code-pill.k-tied rect { stroke: var(--reef-ready); }
.reef-code-pill.k-tied text { fill: var(--reef-ready); }
.reef-code-pill.k-flagged rect { fill: var(--reef-progress); stroke: var(--reef-progress); }
.reef-code-pill.k-flagged text { fill: #1f1f23; }
.reef-code-pill.k-test rect { stroke: #1a7f37; }
.reef-code-pill.k-test text { fill: #1a7f37; }
.reef-node.s-code.flagged .reef-box { stroke: var(--reef-progress); stroke-width: 2.4px; }
.reef-code-pill.k-async rect { stroke: #8250df; }
.reef-code-pill.k-async text { fill: #8250df; }
.reef-code-pill.k-const rect, .reef-code-pill.k-unsafe rect { stroke: #bc4c00; }
.reef-code-pill.k-const text, .reef-code-pill.k-unsafe text { fill: #bc4c00; }
.reef-code-pill.k-unsafe rect { stroke-dasharray: 3 2; }
.reef-rows-rule { stroke: var(--reef-border); stroke-width: 1px; }
.reef-row { font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, "Liberation Mono", monospace; font-size: 11px; white-space: pre; }
.reef-row-name { fill: var(--reef-muted); }
.reef-row-value { fill: var(--fg); }
.reef-row.k-returns .reef-row-name { fill: var(--reef-kind-fn, var(--reef-muted)); font-weight: 700; }
.reef-code-no, .reef-code-line { font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, "Liberation Mono", monospace; font-size: 11px; white-space: pre; }
.reef-code-no { fill: var(--reef-muted); text-anchor: end; }
.reef-code-line { fill: var(--fg); }
.reef-code-line .k-comment { fill: var(--hl-comment); }
.reef-code-line .k-string { fill: var(--hl-string); }
.reef-code-line .k-keyword { fill: var(--hl-keyword); }
.reef-code-line .k-number { fill: var(--hl-number); }
.reef-code-line .k-title { fill: var(--hl-title); }
.reef-code-line .k-variable { fill: var(--hl-variable); }
.reef-app-code-mark { flex: none; padding: 0 0.4rem; border: 1px solid currentColor; border-radius: 999px; font-family: monospace; font-size: 0.72rem; font-weight: 600; line-height: 1.4; }
.reef-app-code-mark.k-async { color: #8250df; }
.reef-app-code-mark.k-const, .reef-app-code-mark.k-unsafe { color: #bc4c00; }
.reef-app-code-mark.k-unsafe { border-style: dashed; }
.reef-app-code-act { flex: none; padding: 1px 8px; font-size: 0.8rem; }
.reef-app-code-act[aria-pressed="true"] { background: var(--panel); border-color: var(--fg); }
.reef-app-code-calls { flex: none; display: flex; flex-wrap: wrap; align-items: center; gap: 0.35rem 0.75rem; padding: 0.35rem 0.8rem; border-bottom: 1px solid var(--line); background: var(--panel); font-size: 0.85rem; }
.reef-app-code-calls-label, .reef-app-code-calls-n { color: var(--muted); }
.reef-app-code-calls-n { font-variant-numeric: tabular-nums; }
.reef-app-code-calls-from { font-weight: 600; overflow-wrap: anywhere; }
.reef-app-code-calls select { font: inherit; padding: 0 2px; color: inherit; background: var(--bg); border: 1px solid var(--line); border-radius: 4px; }
.reef-app-code-calls .reef-app-code-calls-maybe[aria-pressed="true"] { background: var(--bg); border-color: var(--fg); font-weight: 600; box-shadow: inset 0 1px 2px rgba(0, 0, 0, 0.18); }
.reef-app-code-calls-close { margin-left: auto; }
.reef-app-code[data-calls] .reef-edge.helps { opacity: 0.45; }
.reef-node.s-code.start .reef-box { stroke: var(--links); stroke-width: 2.6px; }
.reef-node.s-code.folded .reef-box { stroke-dasharray: 4 3; }
.reef-node.s-code.folded .reef-label { fill: var(--reef-muted); font-style: italic; }
.reef-code-pill.k-calls { cursor: pointer; }
.reef-code-pill.k-calls rect { stroke: var(--links); }
.reef-code-pill.k-calls text { fill: var(--links); }
.reef-code-pill.k-calls:hover rect { fill: color-mix(in srgb, var(--links) 14%, var(--reef-box)); }
.reef-edge-label { font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, "Liberation Mono", monospace; font-size: 10.5px; font-weight: 600; fill: var(--links); paint-order: stroke; stroke: var(--bg); stroke-width: 3px; stroke-linejoin: round; pointer-events: none; }
.reef-code-lit { fill: color-mix(in srgb, var(--links) 16%, transparent); }
.reef-code-line.lit { font-weight: 600; }
.reef-app-code-calls-value { font-weight: 600; color: var(--links); }
.reef-code-pill.k-folded rect { stroke-dasharray: 3 2; }
@media (prefers-color-scheme: dark) {
  .reef-app-code, .reef-app-code-hits { --reef-kind-crate: #6e6cd8; --reef-kind-mod: #6e8299; --reef-kind-fn: #1f6feb; --reef-kind-type: #1d8a91; --reef-kind-trait: #8957e5; --reef-kind-impl: #6e7681; --reef-kind-value: #c4561a; --reef-kind-macro: #c03d8f; --reef-kind-member: #6e7681; }
  .reef-code-pill.k-test rect { stroke: #56d364; }
  .reef-code-pill.k-test text { fill: #56d364; }
  .reef-code-pill.k-async rect { stroke: #bc8cff; }
  .reef-code-pill.k-async text { fill: #bc8cff; }
  .reef-code-pill.k-const rect, .reef-code-pill.k-unsafe rect { stroke: #f0883e; }
  .reef-code-pill.k-const text, .reef-code-pill.k-unsafe text { fill: #f0883e; }
  .reef-app-code-mark.k-async { color: #bc8cff; }
  .reef-app-code-mark.k-const, .reef-app-code-mark.k-unsafe { color: #f0883e; }
}
.reef-app-note-code { margin-block-start: 2.5em; }
.reef-app-note-code > h2 { margin-block-start: 0; }
.reef-app-fence { position: relative; }
.reef-app-fence.fills { flex: 1 1 auto; min-height: 240px; display: flex; flex-direction: column; }
.reef-app-fence .reef { font-size: 13px; line-height: normal; }
.reef-app-fence-unread { margin: 1em 0; }
.reef-app-book-nav { display: flex; gap: 1rem; margin-block-start: 50px; }
.reef-app-book-prev, .reef-app-book-next { display: flex; align-items: center; gap: 0.6rem; max-width: 48%; padding: 0.3rem 0.9rem; border-radius: 5px; background: var(--panel); color: var(--fg); }
.reef-app-book-main a.reef-app-book-prev:hover, .reef-app-book-main a.reef-app-book-next:hover { text-decoration: none; color: var(--links); }
.reef-app-book-next { margin-left: auto; text-align: right; }
.reef-app-book-arrow { font-size: 2.2em; line-height: 1; }
.reef-app-book-near { font-size: 0.9rem; overflow-wrap: anywhere; }
.reef-app-bar > .reef-app-search-box { flex: 0 1000 8rem; min-width: 2.5rem; box-sizing: border-box; display: flex; align-items: center; gap: 0.25rem; font-size: 0.85rem; color: var(--fg); background: var(--bg); border: 1px solid var(--line); border-radius: 6px; padding: 0.05rem 0.3rem; overflow: hidden; cursor: text; }
.reef-app-bar > .reef-app-search-box:focus-within, .reef-app-bar > .reef-app-search-box:not([data-tokens="0"]), .reef-app-bar > .reef-app-search-box:has(.reef-app-search-field:not(:placeholder-shown)) { flex-basis: 20rem; min-width: 10rem; }
.reef-app-search-box:focus-within { border-color: var(--links); }
.reef-app-search-field { flex: 1 1 4rem; min-width: 2rem; box-sizing: border-box; font: inherit; color: inherit; background: none; border: 0; padding: 0.1rem 0.15rem; outline: none; }
.reef-app-search-token { flex: none; display: inline-flex; align-items: baseline; gap: 0.1rem; padding: 0 0.1rem 0 0.35rem; font-size: 0.8rem; line-height: 1.4; white-space: nowrap; border: 1px solid color-mix(in srgb, var(--links) 45%, var(--bg)); border-radius: 4px; background: color-mix(in srgb, var(--links) 14%, var(--bg)); }
.reef-app-search-token-key { color: var(--muted); }
.reef-app-search-token-value { font-weight: 600; }
.reef-app-search-untoken { font: inherit; line-height: 1; color: var(--muted); background: none; border: 0; padding: 0 0.2rem; cursor: pointer; }
.reef-app-search-untoken:hover, .reef-app-search-untoken:focus-visible { color: var(--fg); }
.reef-app-search-offers { position: fixed; z-index: 26; box-sizing: border-box; min-width: 14rem; max-height: 50vh; overflow-y: auto; margin: 0; padding: 0.25rem 0; list-style: none; font-size: 0.85rem; white-space: nowrap; color: var(--fg); background: var(--theme-popup-bg, var(--bg)); border: 1px solid var(--theme-popup-border, var(--line)); border-radius: 6px; box-shadow: 0 6px 20px rgba(0, 0, 0, 0.25); cursor: default; }
.reef-app-search-offer { display: flex; gap: 0.6rem; align-items: baseline; padding: 0.2rem 0.6rem; cursor: pointer; }
.reef-app-search-offer:hover, .reef-app-search-offer.chosen { background: var(--panel); }
.reef-app-search-offer.chosen { box-shadow: inset 2px 0 0 var(--links); }
.reef-svg.reef-sift:not(.reef-dim) .reef-node:not(.sifted):not(.sel) { opacity: 0.2; }
.reef-svg.reef-sift:not(.reef-dim) .reef-edge:not(.sifted) { opacity: 0.12; }
.reef-svg.reef-sift:not(.reef-dim) .reef-group:not(.sifted) .reef-frame { opacity: 0.4; }
.reef-svg.reef-picked:not(.reef-dim) .reef-node:not(.sifted):not(.sel) { opacity: 0.2; }
.reef-svg.reef-picked:not(.reef-dim) .reef-edge:not(.hl) { opacity: 0.12; }
.reef-svg.reef-picked:not(.reef-dim) .reef-group:not(.sifted) .reef-frame { opacity: 0.4; }
.reef-app-bar > .reef-app-plan-name { flex: 0 1000 auto; min-width: 3rem; overflow: hidden; text-overflow: ellipsis; }
.reef-app-search-backdrop { position: absolute; inset: 0; z-index: 24; }
.reef-app-search-pop { position: absolute; z-index: 25; top: 0.5rem; right: 1rem; width: min(44rem, calc(100% - 2rem)); max-height: calc(100% - 1rem); overflow: auto; box-sizing: border-box; padding: 0.6rem 0.8rem; font-size: 0.9rem; color: var(--fg); background: var(--theme-popup-bg, var(--bg)); border: 1px solid var(--theme-popup-border, var(--line)); border-radius: 8px; box-shadow: 0 10px 32px rgba(0, 0, 0, 0.3); }
.reef-app-search-head { display: flex; gap: 0.8rem; align-items: center; }
.reef-app-search-head .reef-close { position: static; float: none; margin-left: auto; }
.reef-app-search-flags { display: inline-flex; flex-wrap: wrap; gap: 0.4rem; align-items: center; font-size: 0.85rem; }
.reef-app-search-flags select { font: inherit; color: var(--fg); background: var(--bg); border: 1px solid var(--line); border-radius: 6px; padding: 0.1rem 0.3rem; }
.reef-app-search-part { margin: 0.5rem 0 0.4rem; }
.reef-app-search-part-head { margin: 0 0 0.2rem; font-size: 0.72rem; font-weight: 600; letter-spacing: 0.04em; text-transform: uppercase; color: var(--muted); }
.reef-app-search-nodes { list-style: none; margin: 0; padding: 0; }
.reef-app-search-node { display: block; padding: 0.25rem 0.3rem; border-radius: 4px; color: var(--fg) !important; text-decoration: none !important; }
.reef-app-search-node:hover, .reef-app-search-node:focus-visible { background: var(--panel); outline: none; }
.reef-app-search-node.first { box-shadow: inset 2px 0 0 var(--links); }
.reef-app-search-node code { font-size: 0.8em; opacity: 0.7; }
.reef-app-search-check { display: inline-flex; gap: 0.25rem; align-items: center; font-size: 0.85rem; white-space: nowrap; }
.reef-app-search-hits, .reef-app-search-docs { list-style: none; margin: 0; padding: 0; }
.reef-app-search-hit, .reef-app-search-doc { border-top: 1px solid var(--line); }
.reef-app-search-open { display: flex; flex-direction: column; gap: 0.2rem; width: 100%; box-sizing: border-box; padding: 0.4rem 0.3rem; text-align: left; font: inherit; color: var(--fg); background: none; border: 0; cursor: pointer; }
.reef-app-search-open:hover, .reef-app-search-open:focus-visible { background: var(--panel); outline: none; }
.reef-app-search-open:disabled { cursor: default; }
.reef-app-search-head-line { display: flex; flex-wrap: wrap; gap: 0.5rem; align-items: baseline; }
.reef-app-search-link { font-size: 0.8rem; color: var(--links); overflow-wrap: anywhere; }
.reef-app-search-snippet { font-size: 0.85rem; color: var(--muted); }
.reef-app-search-pop mark { color: inherit; background: color-mix(in srgb, var(--links) 28%, transparent); border-radius: 2px; }
.reef-app-search-cut, .reef-app-search-none, .reef-app-search-refused { margin: 0.3rem 0; }
.reef-app-grep-line { display: flex; gap: 0.6rem; padding: 0 0.3rem; font-family: monospace; font-size: 0.8rem; white-space: pre-wrap; overflow-wrap: anywhere; }
.reef-app-grep-line:not(.matched) { color: var(--muted); }
.reef-app-grep-num { flex: none; min-width: 2.5rem; text-align: right; color: var(--muted); }
.reef-app-grep-gap { padding: 0 0.3rem; font-family: monospace; font-size: 0.8rem; color: var(--muted); }
.reef-app-notes-list { list-style: none; margin: 0; padding: 0; }
.reef-app-note-entry { display: flex; flex-wrap: wrap; gap: 0.4rem; align-items: baseline; padding: 0.2rem 0; }
.reef-app-note-type, .reef-app-note-scope { padding: 0 0.4rem; font-size: 0.75rem; color: var(--muted); border: 1px solid var(--line); border-radius: 999px; }
.reef-app-note-type { color: var(--links); border-color: var(--links); }
.reef-app-note-stale { padding: 0 0.4rem; font-size: 0.75rem; color: var(--reef-progress); border: 1px solid var(--reef-progress); border-radius: 999px; cursor: help; }
.reef-app-note-description { font-size: 0.85rem; color: var(--muted); }
.reef-app-picker.reef-app-embedding { max-width: 84rem; --reef-muted: var(--muted); --reef-perf-grid: color-mix(in srgb, var(--fg) 11%, var(--bg)); --reef-perf-axis: color-mix(in srgb, var(--fg) 30%, var(--bg)); --reef-perf-after: #2a78d6;
  --reef-series-0: #2a78d6; --reef-series-1: #eb6834; --reef-series-2: #2f9e6e; --reef-series-3: #c2417e; --reef-series-4: #8a63d2; --reef-series-5: #b38600; --reef-series-6: #1f9bb5; --reef-series-7: #7a7a7a; }
@media (prefers-color-scheme: dark) {
  .reef-app-picker.reef-app-embedding { --reef-perf-after: #3987e5; --reef-series-0: #3987e5; --reef-series-1: #f07a45; --reef-series-2: #3fbf87; --reef-series-3: #e05a9a; --reef-series-4: #a080ea; --reef-series-5: #d9a514; --reef-series-6: #35b8d4; --reef-series-7: #a0a0a0; }
}
.reef-series-0 { --reef-series: var(--reef-series-0); } .reef-series-1 { --reef-series: var(--reef-series-1); } .reef-series-2 { --reef-series: var(--reef-series-2); } .reef-series-3 { --reef-series: var(--reef-series-3); }
.reef-series-4 { --reef-series: var(--reef-series-4); } .reef-series-5 { --reef-series: var(--reef-series-5); } .reef-series-6 { --reef-series: var(--reef-series-6); } .reef-series-7 { --reef-series: var(--reef-series-7); }
.reef-series-line { fill: none; stroke: var(--reef-series); stroke-width: 2; stroke-linejoin: round; stroke-linecap: round; }
.reef-series-dot, .reef-series-swatch { fill: var(--reef-series); }
.reef-series-ring { fill: var(--reef-series); stroke: var(--bg); stroke-width: 2; pointer-events: none; }
.reef-tip .reef-swatch { background: var(--reef-series, var(--muted)); }
.reef-app-head-link { font-size: 0.95rem; }
.reef-app-embedding-model { margin: 0 0 1rem; padding: 0.5rem 0.8rem; border: 1px solid var(--line); border-radius: 6px; background: var(--panel); }
.reef-app-embedding-bar { display: flex; flex-wrap: wrap; gap: 0.6rem; align-items: center; margin: 0 0 1rem; }
.reef-app-embedding-spans { display: inline-flex; gap: 0.25rem; }
.reef-app-embedding-span.on { background: var(--links); color: var(--bg); border-color: var(--links); }
.reef-app-embedding-zoomed { display: inline-flex; gap: 0.4rem; align-items: center; font-size: 0.85rem; }
.reef-app-embedding-sampled { margin-left: auto; font-size: 0.85rem; }
.reef-app-embedding-tiles { display: grid; grid-template-columns: repeat(auto-fit, minmax(11rem, 1fr)); gap: 0.8rem; margin: 0 0 1rem; }
.reef-app-embedding-tile { padding: 0.7rem 0.9rem; border: 1px solid var(--line); border-radius: 8px; background: var(--panel); }
.reef-app-embedding-tile-name, .reef-app-embedding-tile-note { font-size: 0.8rem; color: var(--muted); }
.reef-app-embedding-tile-value { font-size: 1.6rem; font-weight: 600; font-variant-numeric: tabular-nums; margin: 0.15rem 0; }
.reef-app-embedding-quiet { margin: 0 0 0.8rem; }
.reef-app-embedding-panels { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 0.8rem; }
@media (max-width: 900px) { .reef-app-embedding-panels { grid-template-columns: minmax(0, 1fr); } }
.reef-app-embedding-panel { min-width: 0; padding: 0.6rem 0.8rem 0.2rem; border: 1px solid var(--line); border-radius: 8px; }
.reef-app-embedding-panel h2 { margin: 0 0 0.3rem; font-size: 0.95rem; }
.reef-app-embedding-chart { position: relative; }
.reef-tip.reef-app-embedding-tip { position: fixed; }
"#;

/// The app's pages, by path
#[derive(Debug, Clone, PartialEq, Routable)]
#[rustfmt::skip]
pub enum Route {
    /// Every project and its plans, each summed up
    #[route("/")]
    Explorer {},
    /// One plan, full-window, showing the node its fragment names once the plan is drawn
    #[route("/plans/:project/:plan#:node")]
    PlanPage { project: String, plan: String, node: String },
    /// A plan's docs as a book, open at the chapter its path names, and at the heading its
    /// fragment names, or at the book's first chapter for no path
    #[route("/plans/:project/:plan/docs/:..path#:anchor")]
    DocsPage { project: String, plan: String, path: Vec<String>, anchor: String },
    /// Your password and tokens, and every user to an admin
    #[route("/account")]
    Account {},
    /// Your preferences, their overrides, and those set for everyone (C184)
    #[route("/preferences")]
    PreferencesPage {},
    /// How deep each project's embedding queue is, how fast it drains and how long its batches
    /// take (C207)
    #[route("/embedding")]
    EmbeddingPage {},
}

/// The app: its stylesheets, then whichever page the path names
#[component]
pub fn App() -> Element {
    rsx! {
        Head {}
        Router::<Route> {}
    }
}

/// The page's stylesheets: reef.css as mdbook-reef installs it, and the theme it expects
///
/// It takes no props, so it never renders again: `document::Style` warns when its props change,
/// and a plain `style` element gets a hydration marker in its text that breaks its first rule.
#[component]
fn Head() -> Element {
    rsx! {
        document::Stylesheet { href: "/reef.css" }
        document::Style { {THEME} }
        // asciinema's player, which plays a node's casts in the sidebar (C133)
        document::Stylesheet { href: "/asciinema-player.css" }
        document::Script { src: "/asciinema-player.min.js", defer: true }
    }
}

/// What a plan follows, as the front page and the switcher show it: its branch and the commit
/// last fetched of it, or its project's working tree
///
/// # Arguments
///
/// * `project` - The plan's project
/// * `info` - The plan
pub(crate) fn follows(project: &Project, info: &PlanInfo) -> String {
    let branch = info.branch.as_deref();
    match (&project.remote, branch) {
        // a remote project's branch, where it was last fetched
        (Some(remote), branch) => {
            let name = branch.unwrap_or(&remote.branch);
            match remote.commit_of(branch) {
                Some(commit) => format!("{name} @ {}", reef_api::project::short(commit)),
                None => format!("{name}, not fetched yet"),
            }
        }
        // a local project's branch, or its working tree
        (None, Some(branch)) => branch.to_string(),
        (None, None) => "working tree".to_string(),
    }
}

/// A plan's page: a bar naming the plan, or saying why it can't be read, over its project's
/// queue and the plan's canvas
///
/// Its props are signals, so a route to another plan reads that plan again, and the canvas is
/// keyed by the plan, so another plan starts it afresh. The queue is the project's, so it sits
/// outside that key, and the canvas's sidebar reaches it through context. The bar's switches
/// show the plan's docs in the diagram's place or the sidebar's, as its panes keep them.
///
/// # Arguments
///
/// * `project` - The project the plan belongs to
/// * `plan` - The plan's name within it
/// * `node` - A node to show once the plan is drawn, as a link from its docs asks, or empty
#[component]
pub fn PlanPage(
    project: ReadSignal<String>,
    plan: ReadSignal<String>,
    node: ReadSignal<String>,
) -> Element {
    // the plan, read again when the route names another plan, so a plan that isn't there says so
    let info = use_server_future(move || calls::plan_info(project(), plan()))?;
    // the plan's changes, which read its payload again
    let changes = use_changes(project, plan);
    // its payload, read in the client alone, since only the client draws it, named for its plan,
    // and read again after each change
    let payload = use_resource(move || async move {
        let _ = changes();
        let (project, plan) = (project(), plan());
        let name = format!("{project}/{plan}");
        calls::payload(project, plan)
            .await
            .map(|payload| -> Keyed { (name, payload) })
    });
    // the project's own changes: its runners', which the bar counts and the sessions panel
    // shows, its test runs', which the boxes, the Tests tab and the sessions panel show, and its
    // plans' listings, removals and moves to another branch, which the bar's switcher shows
    let followed = use_project_changes(project);
    // the project and its plans, each with the branch it follows, for the bar's switcher, read
    // again as a plan is listed, removed or moved to another branch (C180)
    let siblings = use_resource(move || {
        let _ = (followed.plans)();
        calls::project_plans(project())
    });
    // a page whose plan, or project, was removed while it was open goes back to the explorer
    use_effect(move || {
        // only once a removal was heard, so a plan's address mistyped still says so
        if (followed.plans)() == 0 {
            return;
        }
        let gone = match &*siblings.read() {
            Some(Ok(listing)) => !listing.plans.iter().any(|info| info.name.plan == plan()),
            Some(Err(error)) => error.to_string().contains("is not registered"),
            None => false,
        };
        if gone {
            navigator().push(Route::Explorer {});
        }
    });
    // the plan's queue, which the panel shows and the sidebar edits
    use_queue(project, plan);
    use_runners(project, followed.sessions);
    use_test_runs(project, plan, followed.runs);
    // what its panes show, as the browser kept them for the plan
    let panes = use_panes(project, plan, node);
    // the bar's one search, of the plan's graph and the project's knowledge, and the ask its
    // node hits leave the canvas (C173, C182)
    let search = use_search(payload, project, plan, changes);
    use_node_ask();
    // what the plan's merge left to promote or leave, which the bar's button opens (C174)
    use_review(project, plan);
    let (project_now, plan_now) = (project(), plan());
    // the node a link asked to show, if one did
    let select = Some(node()).filter(|id| !id.is_empty());
    rsx! {
        div {
            class: "reef-app-plan",
            // `/` anywhere on the page but in a field, or a view of the docs that has its own,
            // goes to the bar's search (C182)
            onkeydown: move |event| {
                let mods = event.modifiers();
                if event.key() != Key::Character("/".to_string()) || mods.ctrl() || mods.meta() || mods.alt() {
                    return;
                }
                let target = dom::target(&*event.data());
                if target.as_ref().is_some_and(|el| dom::closest(el, FIELDS).is_some()) {
                    return;
                }
                if let Some(el) = search.field.peek().as_ref() {
                    event.prevent_default();
                    dom::focus(el);
                }
            },
            header { class: "reef-app-bar",
                // the way back, its arrow alone in a narrow window (C199)
                Link { class: "reef-app-back", to: Route::Explorer {}, title: "Plans",
                    "←"
                    span { class: "reef-app-back-word", " Plans" }
                }
                // the name gives way to the search field in a crowded bar, the switch's tab
                // naming the plan still (C173)
                strong { class: "reef-app-plan-name", title: "{project}/{plan}", "{project}/{plan}" }
                PaneSwitch { panes }
                // the project's plans, each naming the branch it follows, which the bar shows but
                // never changes: a plan is moved with `reef plan branch` (C180)
                if let Some(Ok(listing)) = &*siblings.read() {
                    PlanSwitch { listing: listing.clone(), plan: plan_now.clone() }
                }
                if let Some(Err(error)) = &*info.read() {
                    CallFailed { error: error.clone(), doing: "Reading the plan" }
                }
                SearchField { search }
                SessionsButton {}
                ReviewButton {}
                SignedInAs {}
            }
            div { class: "reef-app-stage",
                QueuePanel { project, plan }
                // what queuing a node asks about its needs, over the whole page (C132)
                QueueQuestion {}
                // a key holds only on a block's first node, so the canvas is one of its own
                {
                    rsx! {
                        Canvas {
                            key: "{project_now}/{plan_now}",
                            project: project_now.clone(),
                            plan: plan_now.clone(),
                            payload,
                            changes,
                            select,
                            panes,
                        }
                    }
                }
                SessionPanel {}
                // what the plan's merge left to promote or leave, while it is open (C174)
                ReviewPanel { project, plan, panes }
                // the search's hits, over the stage under the bar while it is open (C173)
                SearchPanel {
                    search,
                    project,
                    plan,
                    panes,
                    index: followed.index,
                }
            }
        }
    }
}
