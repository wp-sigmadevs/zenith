---
name: gpui-sync-d1-facts
description: Settings Sync D1 polish facts - focus_ring overrides earlier margin/padding (call margin after it), had_account pill signal, store_state fixture, screenshot blocker (zenith_settings_sync D1, 2026-12-23)
metadata:
  type: reference
---

- `FocusRingExt::focus_ring` (zenith_ui/src/focus.rs:56) sets `.p(1).m(-3).border_2`: a `.ml()`/`.px()` called BEFORE it is overridden. Text inside a ring'd button is inset margin + 2 (ring border) + padding; to align text to a paragraph edge call `.ml(-(pad + tokens::focus_ring_width(cx)))` AFTER `focus_ring`. Owner's "3 pt off" was exactly -3 margin + 2 + 4.
- Pill signal for the signed-out view: `SettingsSync::had_account()` (runtime/answers.rs) = sign-out finished this run (`signed_out` flag, cleared when a session connects) OR state.json names a gist/sync id; plus dialog-held notice, SignInAgain status, unclear rekey. Cached `no_pill` in the modal for `landing()` (no cx there).
- Test fixture for "synced before, signed out": `world.store_state(STATE)` with no token. First-time = `|_| {}`. Token rejected = `store_token()` + `http.queue(Answer::status(401))` in `prepare`.
- `DialogFrame` close button has no tab_index, so it is the first Tab stop (before 1); code-step Tab: close, Cancel, Copy, primary.
- Style-inspection of a built element: `let mut d = code_box(cx); d.style().background == Some(color.into())` works for `Div` helpers.
- Screenshot via `HeadlessAppContext` is blocked for this crate: `test_support::World::new` needs a `TestAppContext`; the real modal cannot be built in a headless app without a new fixture.
- Sabotage script: scratchpad `sab.sh <file> <old> <new> <nextest filter>` (backup copy + `touch` on restore); the `old` string must be unique in the file.
