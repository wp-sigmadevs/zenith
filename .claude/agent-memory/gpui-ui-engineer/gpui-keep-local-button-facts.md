---
name: gpui-keep-local-button-facts
description: Rollback dialog "Keep this Mac's copy" (zenith_settings_sync e5d-2) - footer overflow fix in AlertDialog, model press core, sabotage layering, 4th existing test hit
metadata:
  type: reference
---

Fork branch ui/00-design-tokens on d90a1ea4f9, uncommitted at write time.

- 4 buttons overflowed the AlertDialog footer (test window frame 385 px, not 440): fix is `.flex_wrap().justify_end()` and dropping the `div().flex_1()` spacer at `zenith_ui/src/surface.rs` footer; all zenith_ui tests stayed green. Old Use it anyway click tests failed before the fix because the button sat outside the frame.
- Model core: `RollbackModel::press(button, accept)` shared by `use_it_anyway`, `keep_this_mac`; `pressed: Option<Button>` replaces `clicked`; `not_now()` records Not now. View: one `rollback_answer(Button, window, cx)`.
- Keep reuses `keep_local_focus` (also used by the conflict queue; steps never coexist).
- Tab-order edits needed beyond the 3 approved: `without_a_gist_id_there_is_no_link` (Not now -> Use it anyway) also gains a Keep stop.
- Stale-keep sabotage is layered: view out-of-date check alone passes (runtime `keep_local_copy` refuses); sabotage view + runtime copy/version compare + model Stale together.
- Run fixture for keep: local differs from remote (NEW vs OLD), no base; blocked fixture: local "{}", base FIVE-key settings.
- Sabotage helper: scratchpad `sab.py FILTER FILE OLD NEW [...]` (multi-file, cp backup, restore + utime in finally).
