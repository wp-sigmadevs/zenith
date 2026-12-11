---
name: gpui-find-15-4-facts
description: Verified facts from UI-15 15.4 (Find footer, list states, mask history edit) at 891b5bddc1 - regex errors are fancy_regex text, persistent ContextMenu rebuild, flex_wrap hint clip, EmptyState too tall
metadata:
  type: project
---

- `SearchQuery::regex` error text is fancy_regex's one line ("Parsing error at position 19: Opening parenthesis without closing parenthesis"), not regex_syntax's "unclosed group" the plan assumed; plain `regex::Error` is multi-line (`error: ...` last line): `find_view::short_pattern_error` handles both.
- `zenith_ui::EmptyState` pads 24 px all round (~180 px with a description): too tall for the 7-row list (182 px). Used a compact `state_card` in `find_view.rs`; test `assert_card_fits_the_list` guards it.
- Removable menu rows: `ContextMenu::build_persistent` (keep_open_on_confirm defaults TRUE there; set false) + `custom_entry` row holding an `IconButton` (button on_click stops propagation, so the row pick does not fire) + `menu_entity.update(.., |m, cx| m.rebuild(window, cx))`; builder re-reads state each rebuild. Built-in `entry_with_end_slot` needs `end_slot_action` and cannot hold a clock icon or mono text. Menu rows are not keyboard-removable (RISK).
- Menu in tests: toggle via `ToggleFileMaskHistory`, then `simulate_resize` to redraw, `debug_bounds("MENU_ITEM-<label>")` and click works (no keyboard needed). Kvp store is process-shared: `mask_history::clear` first.
- Footer hints that must drop whole: `h_flex().h(20).flex_wrap().gap_x(14).gap_y(8).overflow_hidden()` (row gap > height hides the wrapped line).
- A state change alone does not repaint a test window: `cx.simulate_resize(size(900+n, 700))` before `debug_bounds`.
- `cx.background_executor().now()` (Instant) works for timing; capture `.clone()` of the executor before `cx.spawn_in`.
