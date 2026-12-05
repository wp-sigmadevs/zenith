---
name: gpui-dialog-sizes-about-facts
description: Verified facts from the 2026-12-05 prompt/About size fixes: no Styled::invisible in the fork, test-font widths, shared scratchpad clobber, Bounds::contains edge trap
metadata:
  type: reference
---

- This gpui has no `Styled::invisible()`; reserve a hint's space with `.opacity(0.)` (layout kept). `ZButton::key_hint_hidden` does it (`zenith_ui/src/button.rs`).
- `Bounds::contains(&bottom_right())` is exclusive: a child that exactly fits its parent fails. Compare `left/top/right/bottom` with `<=`.
- `LoadThemes::JustBase` has only the dark fallback; a light theme needs `LoadThemes::All(Box::new(assets::Assets))` (dev-dep `assets`). Theme names: "One Light", "Zenith Dark"; switch with `theme::GlobalTheme::update_theme`.
- Test font is ~0.6em/char (about 15-20% wider than the real UI font): a footer that fits one row in the app wraps to two in tests. Don't calibrate window heights from test bounds alone.
- `open_with` (About) reuses an open About window: one About state per `#[gpui::test]`.
- Label line height: 14 px title = 22.5 px tall, 16 px = 26 px (used to test title size).
- The scratchpad dir is shared between agents: another builder overwrote my `sab.sh` and my invocations ran THEIR script. Use a private subdir (`scratchpad/gpui-ui-eng/`) for sabotage scripts.
- ZButton heights: `.medium()` 28 (H_BTN_MD), default 24, `.large()` 32.
