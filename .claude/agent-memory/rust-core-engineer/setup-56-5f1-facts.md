---
name: setup-56-5f1-facts
description: 56.5f-1 sign-in design in zenith_settings_sync: where things live, test recipe, traps
metadata:
  type: project
---

Verified at 56.5e-2 + 56.5f-1 uncommitted (2026-12-16):
- `setup.rs` holds `Setup`/`SetupError`/`SignInFailure`/`SignInEnd` and `sign_in_steps`; the methods (`sign_in`, `cancel_setup`, `setup()`, `show_setup`, `sign_in_finished`, `load_finished`) live in `runtime.rs` because `SettingsSync` fields are private to it. `Session` and its fields are `pub(crate)`; `read_state`, `link_and_key`, `keychain_status` are `pub(crate)` in runtime.rs.
- `keychain::replace_github_token(&Arc<dyn Keychain>, &GithubClient, cx)` = delete_entry (read, delete if present) then write; `save_github_token` kept (plain, 7 existing test callers). Log of a sign-in: `[U, T, write github, S]` (T is delete_entry's read).
- `Op::Setup` is `#[expect(dead_code)]` until 56.5f-2 constructs it; remove the attribute then (unfulfilled expectation errors).
- Test recipe: `Answer::user(body)` queues any 200 body (device-flow replies too); `advance_clock(10s)` fires both 5 s poll timers in one call; `init_with` ignores a 2nd World in the same test (use cx_a/cx_b pair); `Write` of a new .rs file is not auto-formatted, run `cargo fmt -p zenith_settings_sync`.
- Device-code sabotage must edit `device_flow.rs::user_code()` (field is private to that module).
- Sabotage script recipe: scratchpad `sab.py` (cp backup + finally restore + cmp), classify COMPILE ERROR vs FAIL.

**Why:** f-2/f-3 extend the same seams. **How to apply:** re-check line refs after edits.
