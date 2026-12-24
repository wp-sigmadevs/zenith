---
name: gpui-settings-unset-bool-facts
description: settings_ui bool rows with no default - debug "NO DEFAULT" gate hides the switch unless metadata declares unset_shows; test through SettingsPageItem::render, not the control fn (2026-12-24)
metadata:
  type: reference
---

In `crates/settings_ui` (branch `ui/00-design-tokens`):

- **Debug gate:** `SettingsPageItem::render` (`settings_ui.rs`, about line 1208) draws a "NO DEFAULT" button instead of the control when `cfg!(debug_assertions) && !found`, so a setting with no value in default.json has no switch in debug builds.
- Zenith hook: `SettingsFieldMetadata::unset_shows: Option<bool>`. Declaring it skips the gate and gives the switch its state; used by `zenith.updates.beta`.
- **Test trap:** calling `render_toggle_button` directly bypasses the gate and passes while the page is broken. Render the row with `item.render(settings_window, 0, false, false, window, cx)` after `init_renderers(cx)`.
- `get_current_value` returns `None` when no file has the key. "Modified" and reset come from `file_set_in` + `reset_to_default_fn`: unset is never Modified, and reset writes `None` when default.json has no value.
- A first `cargo nextest run -p settings_ui -p zenith_about` took about 40 minutes and about 10 GiB of disk. Start it with well over 40 GiB free.
