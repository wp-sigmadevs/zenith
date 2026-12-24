---
name: gpui-conflict-queue-facts
description: Verified facts from settings-sync 56.6e-3 conflict queue UI - tool output elision trap, focused ZButton consumes Enter, queue refresh rule, conflict test fixtures, sabotage script traps (zenith_settings_sync)
metadata:
  type: reference
---

Fork sha 52d325275f (+ uncommitted 56.6e-3).

- The Read tool and long Bash output here come back with function bodies replaced by `/* caveman: body elided */`; the files on disk are intact. Read with `sed -n` in chunks of about 40-100 lines to get real bodies.
- A focused `ZButton` handles `menu::Confirm` itself (`zenith_ui/src/button.rs:486`), `ZCheckbox` (`choice.rs:116`) and `ZRadio` (`choice.rs:250`) too: a root `menu::Confirm` only fires when focus is on the dialog root. Esc: root `on_action(menu::Cancel)` + `cx.stop_propagation()`.
- Conflict fixture: remote envelope `remote(&[(path, text)], 3)`, `write_config` for local, `store_state(&bases(..))`, `store_token`, `store_key`, then `sync.sync_now`; a file gone remotely with a changed local one is an unmergeable conflict (`snippets/a.json`); `settings.json` with a hidden `terminal.env` value and base from `prepare_for_push` is the unmergeable-with-secrets case. One conflicted run emits `[G]`; Keep local run `[G, G, P]`; pull-only runs `[G]`.
- `SettingsSync` status turns Syncing then NeedsYou(Conflict) on every run, so a stale queue cannot happen through status; the stale test swaps ids with a cfg(test) helper.
- Queue refresh rule: rebuild on every status change into Conflict, keep while Syncing, drop for any other status (`refresh_queue` in dialog/conflicts.rs, called from `new` and `follow`).
- Sabotage script: replace-all when a pattern occurs twice (button + root handler); rustfmt reindents patterns, check the formatted source first; the filter `test(dialog::tests)` runs 90 rows in 10 s.
