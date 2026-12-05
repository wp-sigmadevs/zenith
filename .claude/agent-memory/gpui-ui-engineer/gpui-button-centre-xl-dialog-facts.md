---
name: gpui-button-centre-xl-dialog-facts
description: ZButton hint ghost layering (label centred when hint hidden), AlertDialog::extra_wide, ellipsis_box, full-width dropdown centring, sabotage mtime trap (zenith_ui/php_tools/welcome, 2026-12-06)
metadata:
  type: reference
---

- A `Visibility::Hidden` (`.invisible()`) element does NOT paint its children, so `debug_bounds` of descendants are not recorded: use `.opacity(0.)` for an unseen but measured ghost.
- `ZButton` with a `key_hint` (not link/icon-only) = relative box holding an in-flow opacity-0 ghost row (label+hint; sets the width, owns the `{id}-hint` selector) plus an absolute `inset_0` overlay row, `justify_center`, with the visible content: label+hint as a group, or label alone when hidden. Label has selector `{id}-label` (overlay only). HintOpacity global still records per id.
- `AlertDialog::extra_wide()` = `tokens::W_DIALOG_XL` (768, 48 rem), `surface::extra_wide_width(viewport, rem)`; all three widths clamp to viewport - 32. Test window rem is 14: assert with `rems(48.).to_pixels(rem)`, not 768.
- `ui::ListItem` content row is `flex_shrink_0` + `overflow_hidden` so a long child is clipped without ellipsis. Fix: child `div().flex_1().min_w_0().truncate()` (text style cascades into the Label; `Label::single_line()`). php_modal `ellipsis_box()`.
- `ButtonLike` with a width (`DropdownMenu::full_width`) adds `justify_center`, so a content-sized label floats mid-box. Pass `dropdown_label(..)` (`ellipsis_box`, flex_1) via `DropdownMenu::new_with_element` to get left text + right chevron. Element triggers do not speak their text: set `.aria_value(..)`.
- `ListItem::aria_label` only lands when `aria_role` is set; rows use `Role::ListBoxOption`.
- Sabotage script trap: `shutil.copy` backup then `shutil.move` restore leaves the restored file OLDER than the sabotaged build, so cargo reuses the sabotaged artifact. `touch` restored files (or use `shutil.copy2`) before the next test run. Also `cargo fmt -p zenith_ui` reformatted untouched `progress.rs`: revert unrelated fmt diffs.
- `git checkout -- <path>` is blocked by the Supercharger hook; undo by editing the text back.
