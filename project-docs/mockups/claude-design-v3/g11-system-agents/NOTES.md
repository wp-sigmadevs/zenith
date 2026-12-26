# g11-system-agents notes

## 60-keymap-editor (plan 29 settings UI, plan 31 keymap preset)
Settings > Keymap: preset dropdown, search by action name, search by shortcut, action list (action, id, keys, context, source), reset to preset. States: row hover, row focus ring, selected row with add-binding capture, conflict warning with 3 resolve choices, custom and unbound rows, preset menu open, shortcut-search result, empty search, loading, keymap.json parse error.
Assumed: presets Zenith (default), PhpStorm (macOS), VS Code; "Active in" column; Source tags Preset/Zenith/Custom/Unbound; shortcut for Toggle Agent Review (option-shift-R, from plan 23); 251 bindings and 560 actions are sample numbers. No tokens added.

## 61-about-and-updates (plan 13, plan 18 A8)
About dialog over dimmed window: logo mark, 0.1.0-alpha.1, build hash, credit line "Built on Zed by Zed Industries" (only place), licences link, Copy Version Info. States: manual check with focus ring, checking, up to date, update available with release notes link, failed offline, crash report and usage data switches off by default, switch on with focus.
Assumed: update feed is Zenith releases (plan 13 only says redirect/disable upstream auto-update); 0.1.0-alpha.2 and 48 MB sample; crash preview before send; GPL-3.0-or-later per CLAUDE.md. No tokens added.

## 61b-whats-new (UI-13; drawn 2026-12-26 from the owner-approved plan of 2026-12-24, picture not yet seen by the owner)
Notice on the first start after an update, the page as a tab, 420 px, no notes for this version, and the ways to open it (Help menu, About, command palette). Text from the beta.4 notes; the Improved and Fixed entries are samples. Extra CSS is page-scoped. No tokens added.

## 62-ide-server (plan 06)
Settings > Agents > IDE server: enable, fixed 127.0.0.1, port (0 = random), masked token with reveal/copy/regenerate, Claude Code lockfile, run_task off by default, connected agents (Claude Code, Codex, Gemini CLI), tools offered, status bar text. States: hover, focus, first-connection prompt (Allow once / Always for this project / Deny), 5 status bar indicators, port-in-use error, agent disconnected, server off, no agents (copy command), call log.
Assumed: per-project "Always allow", Waiting for approval state, Codex connects over generic MCP, command uses a header-free URL, call log as a card (plan only says a log view). No tokens added.

## 63-agent-review (plan 23, plan 22 chip)
Right-stripe Review panel (session > turn > file, +/- counts, per-file keep/reject, Revert turn, Keep All, Reject All, checks) and center hunk diff with Keep/Reject per hunk (one hunk Kept with Undo). States: focus ring on Keep, Mixed marker, running and needs-input sessions, inline agent edit (prompt, streaming, result diff), agent popover, Undo toast for Keep All, empty queue, restore error.
Assumed: hunk shortcuts option-cmd-Y / option-cmd-Z and Keep All option-cmd-Return (only shift-option-R is in the plan), "Mixed" marker (plan lists it as risk, M1 defers it), checks block (plan M4), inline edit keys. Reject is one undoable step, no confirm. No tokens added.
