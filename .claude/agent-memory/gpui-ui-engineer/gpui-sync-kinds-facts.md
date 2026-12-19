---
name: gpui-sync-kinds-facts
description: Settings Sync kind checkboxes + gist link — login() None during a run, update_settings_file applies to the store at once, a11y-tree test recipe, nulls in written JSON (zenith_settings_sync 56.6e-5c)
metadata:
  type: reference
---

- `SettingsSync::login()` is `None` while ANY run holds the GitHub client (`runtime.rs` `client.take()` ~280/975/1070): the signed-in view (account line, Sign out) vanishes during a sync. For things that must stay (kind checkboxes) use `SettingsSync::linked()` (added in `runtime/answers.rs`, state.login + enabled).
- `update_settings_file` writes the file AND applies it to the store (`settings_store.rs:598` `set_user_settings`) with no `refresh_windows`; a file edit from outside does refresh windows. So the dialog needs `cx.observe_global::<SettingsStore>(|_, cx| cx.notify())` to follow its own click. Test the observer by counting `cx.observe(&dialog, ..)` notifications; `window.draw` renders unconditionally so a redraw proves nothing.
- A test settings file must hold `zenith.sync.enabled: true` (a write replaces the store from that text; without it sync turns off under the test and the signed-in view goes). Reset the file AND store (`configure_with`) between iterations: the store keeps the last write.
- The writer spells a new `zenith.sync` object with every key, unset ones as `null`. Filter nulls when asserting.
- Checkbox state in tests: `cx.simulate_accessibility_activation()`, `window.draw(cx).clear(cx)`, `window.debug_a11y_tree_json()`; node `aria.role == "CheckBox"`, `aria.label`, `aria.toggled == "True"`. Link: role `"Link"`.
- `ZCheckbox` has no FocusHandle: tab tests press Enter on the stop and read what was written. `debug_selector` on a stretched `h_flex` wrapper has its centre outside the link: put the selector on the inner div.
- Space on a focused div with `on_click` clicks on key-up (`div.rs` ~3150); the test needs a `KeyUpEvent`. Enter is dispatched as `menu::Confirm`.
- Disabled kind = `Carry::NotSynced` (`run.rs:323`), remote files stay in the payload (`run/tests.rs` ~213: keymap off keeps `keymap.json` remote): unchecking never deletes remotely.
- Two fixtures in one gpui test fail (one workspace per test): split the test. Sabotage script: restore with ABSOLUTE paths in the trap (a relative `cp` after `cd` silently left the sabotage in).
- Round 2: `SettingsSync::linked()`/`signed_in_login()` need `session.key` (set only after the account check, cleared by sign-out) so a state file alone is not "signed in". `linked_login()` already exists as a `#[cfg(test)]` raw-state accessor: do not reuse the name. OtherAccount has a client (login Some) but no key: kinds show, the link does not.
- The dialog is vertically centred: any line that comes and goes with a run moves everything; show account + "Not synced" line from `signed_in_login` during a run. Test with `debug_bounds` before/after.
- Focus stranding: a `track_focus` group handle (`kinds_focus`, not a Tab stop) + `contains_focused` in `follow` before the `last == ...` early return; guard with step Plain and no queue/exec/rollback because `open_github_focus` is shared with other steps.
- Count writes with `cx.observe_global::<SettingsStore>` (one per `update_settings_file`). 2x text: signed-in footer at 1400x900 ends at y 714 (buttons 49 px high).
