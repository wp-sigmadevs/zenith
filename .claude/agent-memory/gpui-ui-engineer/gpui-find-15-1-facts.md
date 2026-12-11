---
name: gpui-find-15-1-facts
description: Verified facts from UI-15 15.1 (Find in Files header/Find/Include rows) at HEAD ade5c87417 - Role has no ToggleButton, min_body_height pinned, Tab-order test conflict
metadata:
  type: project
---

- `gpui::Role` has no `ToggleButton`: use `Role::Button` + `.aria_toggled(Toggled::True/False)` (what `ButtonLike` does, `button_like.rs:774`). `PopoverMenu::anchor` takes `gpui::Anchor` (not `Corner`). `ButtonCommon::tab_index` wants `isize` (write `0isize`).
- Non-editor controls need a keymap context block for Tab (`FindInFilesControl` in `assets/keymaps/zenith.json`, like `FindInFilesSplitter`); tests must load it via `zenith_keymap(cx)`, not hand-bind.
- `PopupKind::Find.min_body_height()` (445, pinned by `popup::tests`) fixes the top section of the body at 82 px (6+32+6+32+6): taller breaks 4 existing splitter/replace tests.
- Plan D6 Tab order (query, chips, scope, mask, history, splitter, preview) breaks existing `test_tab_leaves_the_splitter_and_moves_no_height` ("tab tab" from query = splitter): needs an owner-approved edit.
- Unused `pub(crate)` consts and `Scope::id()` become dead-code errors under clippy -D warnings: delete them.
- Sabotage: a `trap restore EXIT` runs when the Bash call ends, so mutate AND run the tests in the same call.
