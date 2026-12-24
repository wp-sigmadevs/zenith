---
name: gpui-passphrase-cancel-facts
description: Verified facts from settings-sync 56.6e-1 - bounded cancel flag, on_focus_out use, FakeKeychain write hold, sabotage script traps (zenith_settings_sync)
metadata:
  type: reference
---

Fork sha f666de967f (+ uncommitted 56.6e-1).

- `Context::on_focus_out(&handle, window, |this, FocusOutEvent, window, cx|)` at `gpui/src/app/context.rs:614`; fires when focus leaves the handle or a descendant. Keep the `Subscription` in the owning struct (PassFields `_edits`).
- `cancel_setup` keeps a `create`/`join` task when `setup_writing` (Arc<AtomicBool> in `SettingsSync`) is set; flag set right before `create_gist` (create) and before `replace_sync_key` (join). `finish_setup` resets it to None.
- `World::slow_next_get` also delays `POST /gists`; the request is logged on send, the body is stored only after the delay.
- `FakeKeychain::hold_next_write` / `release_writes` (test_support): one-shot hold of the next `write_new`; `entries` is an `Arc<Mutex<..>>` for that.
- nextest `-E` needs `test(a) | test(b)`; a sabotage script with sed -i on macOS needs a suffix arg (use python).
- Old Pending lock tests were rewritten (not deleted): escape/hide/cancel/click-outside/second-dialog now assert closing.
