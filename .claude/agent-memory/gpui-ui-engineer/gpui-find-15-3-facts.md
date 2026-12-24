---
name: gpui-find-15-3-facts
description: Verified facts from UI-15 15.3 (Find grouped results, preview header, splitter grip) at 203329afc3 - uniform_list needs equal rows, split_drag never cleared, full-width hit selector, buffer font API
metadata:
  type: project
---

- `uniform_list` rows must share one height: group rows and hit rows both use `ROW_HEIGHT` (26), not the board's 24. Existing test `zenith-find-hit-0` width == card width, so the debug selector sits on the full-width outer div and the 6 px margin + highlight on an inner div.
- `FindInFilesModal.split_drag` was never cleared before 15.3: added `on_mouse_up` + `on_mouse_up_out` -> `end_splitter_drag` (test mouse_up at a far point works).
- Scroll with rows: `scroll_to_item(row_of_hit(ix))`; going up into a file's first hit (or hit 0) scrolls to the header row instead.
- Mono font on a div: `.font(theme::theme_settings(cx).buffer_font(cx).clone())` (no `ThemeSettings` in `theme` root). `FileFinderSettings::get_global` needs `settings::Settings as _`.
- Splitter child hover: `.group(name)` on the splitter + `.group_hover(name, ..)` on children; focus via `splitter_focus.is_focused(window)` at render. Absolute child with negative top draws over the 1 px border fine.
- Preview header 32 -> 28 px broke no splitter test. Tooltips need a stateful wrapper around `Pill`; selector goes on the wrapper, so sabotage the selector string, not the Pill id.
- `rustfmt` on whole `zenith_search.rs` is clean now (old diff at ~1894 is gone).
