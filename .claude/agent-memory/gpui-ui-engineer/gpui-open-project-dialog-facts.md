---
name: gpui-open-project-dialog-facts
description: Open Project dialog on AlertDialog (UI-55 55.6) - tab order, Enter rules, wide(), removed keymap block, test-window rem trap (zenith_welcome/open_choice, 2026-12-05)
metadata:
  type: reference
---

- `OpenProjectDialog` (`crates/zenith_welcome/src/open_choice/dialog.rs`) renders `zenith_ui::AlertDialog` inside a plain `div().on_action(menu::Cancel)`. Tab/Shift-Tab come from `AlertDialog`'s `ZenithDialog` context (`zenith_ui::move_focus`); the old `ZenithOpenProject` keymap block and `zenith_open_project::FocusNext/PreviousControl` actions were deleted (UI-10 chunk that adds cmd-enter must re-add its own context).
- No `menu::Confirm` handler on the root: `ZButton`/`ZCheckbox` handle Confirm themselves, so Enter acts on the focused control only. "↵" hint on This Window uses `key_hint_hidden(!default_focus.is_focused(window))` (space always reserved).
- Footer left to right = Tab order: Cancel 2, Attach 3, New Window 4, This Window 5 (checkbox 1). Focus handles: `ZButton::track_focus` stamps tab index/stop on the handle.
- Added `AlertDialog::wide()` (`surface.rs`): `W_DIALOG` 560 instead of `W_ALERT` 440.
- Test window in `zenith_welcome` (JustBase themes) has rem size 14, not 16: assert widths with `zenith_ui::surface::dialog_width(viewport, rem)`, not literal 560. `dialog_width`/`alert_width` are under `zenith_ui::surface::`, not re-exported at the root.
- Disk: shared `target/` was 92 GiB and free space fell 36 -> 13 GiB during parallel builders; check `df -h ~` before every build.
