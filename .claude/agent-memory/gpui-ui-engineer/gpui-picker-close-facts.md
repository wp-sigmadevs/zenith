---
name: gpui-picker-close-facts
description: Pickers must emit DismissEvent in confirm, triggers must open on key release, picker tests need editor::init (settings_ui)
metadata:
  type: project
---

- `PickerDelegate::confirm` must emit `DismissEvent` after its callback. Without it the menu stays open and a held Enter runs the callback on every repeat (`1125c3d4fc`).
- The emit is queued, so `PopoverMenu` closes and returns focus after the picker's update ends: no double lease. Do not call `dismissed` as well.
- A trigger must open on key release and ignore `is_held`: use `zenith_ui::Select`. `ui::Button` has no guard (`tool_permissions_setup.rs:1093`, `:1147` still use it).
- Tests with a real `Picker`: `cx.update(editor::init)` first, else `picker/src/head.rs:23` unwraps `None`. Example: `test_pickers_close_after_a_choice` in `settings_ui/src/zenith_pages/select.rs`.

**Why:** the restyled dropdowns wrote a setting again and again while Enter was held (2026-12-26).
**How to apply:** for every new picker or popover, test one held Enter: one choice, menu closed.
