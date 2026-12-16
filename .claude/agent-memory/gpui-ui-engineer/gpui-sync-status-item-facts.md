---
name: gpui-sync-status-item-facts
description: Verified GPUI test facts from the settings-sync status icon (zenith_settings_sync 56.5e-1) - key-up Enter trap, render-access tracking, theme dev-deps, block-width selector
metadata:
  type: reference
---

Fork sha 236aa0e2ec (+ uncommitted 56.5e-1).

- `VisualTestContext::simulate_keystrokes("enter")` dispatches KEY DOWN only (`gpui/src/window.rs:6569`). A focused element's keyboard click fires on key UP (`div.rs:3150-3190`), so also `cx.simulate_event(KeyUpEvent { keystroke: Keystroke::parse("enter")? })`.
- A view that reads an entity in `render` is repainted when that entity notifies (`entity_map.rs:288` read_inner records, `app.rs:3452-3482` notify invalidates). `cx.observe(.., notify)` is redundant; a "no observe" sabotage stays green. Settings updates also `refresh_windows` (`settings_store.rs:402`), so test visibility changes with a non-settings path (failed `sign_out` while off).
- Rendering `ButtonLike`/`Icon` in a test needs `theme_settings::init(theme::LoadThemes::JustBase, cx)` after a SettingsStore is set: dev-deps `theme` + `theme_settings`.
- `debug_selector` on a block `div` is full window width in a test root: wrap in `h_flex()` so the selector box is content-sized before `simulate_click(bounds.center())`.
- `&mut VisualTestContext` derefs to `&mut TestAppContext` (derive DerefMut), so TestAppContext helpers accept it.
- A global `cx.on_action` handler is not registered by `init_with`; test windows need `status_item::init` (done in `test_support::item_window`).
- `Window::available_actions` includes global listeners (`window.rs:7782`); check `action.as_any().is::<T>()`.
- Sabotage script pattern: cp backup + trap restore + python single-match replace (scratchpad sab.sh); zsh has `pipestatus`, not `PIPESTATUS`.
