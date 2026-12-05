---
name: gpui-prompt-renderer-facts
description: Verified facts for the Zenith prompt renderer (zenith_look/dialogs.rs, UI-55 55.2): builder API, test platform prompt, sccache env trap, keymap loading in tests
metadata:
  type: reference
---

- `App::set_prompt_builder` / `reset_prompt_builder` at `crates/gpui/src/app.rs:3267/3284`; `Window::prompt` `window.rs:7323`; `has_active_prompt` :7381. With `PromptBuilder::Default` the test window routes to `TestPlatform::prompt` (`cx.has_pending_prompt()`), so "native" is observable in tests.
- `PromptHandle::with_view` (`window/prompts.rs:34`) restores the previous focus only on an answer. A second prompt captures the first prompt's focus handle as "previous": after B answers, focus goes to the dead A handle (upstream behaviour, not fixed).
- `ScrollHandle::set_offset` does not clamp; paint clamps to `[-max_offset.y, 0]` (`div.rs:2583-2588`). `max_offset()` is positive. Offset goes negative as you scroll down. Home/End = scroll by +-f32::MAX then clamp yourself (I swapped the signs once: End = down = subtract).
- No public a11y-tree accessor in tests (`debug_tree_json` is pub(crate)); test the label/description inputs with a pure fn instead.
- Real keymaps in tests: `KeymapFile::load(&read_to_string(CARGO_MANIFEST_DIR/../../assets/keymaps/{default-macos,zenith}.json), cx)`, take `key_bindings` from `Success | SomeFailedToLoad`. Tests then prove the shipped `cmd-.` binding, not the test's own.
- Base macOS keymap already binds up/down/home/end/pageup/pagedown to menu::Select*, and context `Prompt` binds left/right/h/l to SelectPrevious/Next (ui_prompt's button picker): our Prompt root scrolls on those too.
- `zenith_look` did not depend on `zenith_ui` or `menu` before 55.2 (plan said it did).
- Build trap: a long-lived sccache server keeps the DEVELOPER_DIR of whoever started it (a nonexistent Xcode-27.2.0 path) and fails every `cc` build script with "missing DEVELOPER_DIR". Work around with `SCCACHE_SERVER_PORT=4991` (private server); check `ps eww -p <sccache pid>`.
- Disk: one `cargo test -p zenith_look` after the first build cost ~6 GiB of `df`; 30 GiB floor was hit at 28 GiB.
