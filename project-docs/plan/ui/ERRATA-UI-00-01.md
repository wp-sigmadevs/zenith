# Errata for UI-00 / UI-01 (lead-engineer review; fixes are being applied to the plans)
Patterns every plan must use (do not copy the old forms):
1. Test settings init: `let store = SettingsStore::test(cx); cx.set_global(store);` (NOT `cx.set_global(SettingsStore::test(cx))`: double mutable borrow, settings_store.rs:525).
2. `group_active` / other StatefulInteractiveElement methods need an id: `h_flex().id(...)` first (div.rs:1353).
3. Key-press tests: `simulate_keystrokes` sends KeyDown only; clicks fire on key-up. Add `cx.simulate_event(gpui::KeyUpEvent { keystroke: gpui::Keystroke::parse("space").unwrap() });` (zenith_deploy/src/dialog.rs:4357-4359).
4. Focus cycling in dialogs: copy `move_focus` from zenith_deploy/src/dialog.rs:1511-1532 (php_modal.rs:531-541 wraps Shift-Tab wrong); focus tests need a focusable sibling outside the container.
5. `aria_toggled` takes `gpui::Toggled`; `aria_numeric_value` takes f64. `FontWeight` is not in any prelude: import from gpui.
