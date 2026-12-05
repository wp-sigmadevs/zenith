---
name: gpui-php-status-redesign-facts
description: PHP status popover redesign (2026-12-05) - zenith_ui reuse, test harness without assets/real process, debug_bounds 'static trap, sabotage-script double-run trap (zenith_php_tools)
metadata:
  type: project
---

- Board 14 popover = 340 px, padding 12/14, bg c.background, 1 px c.border, R_POPOVER, shadow_popup, title 13 px semibold (FS_BASE), chips = `zenith_ui::Badge` (Neutral for source, Info for profile). Status colours: `Tone::mark` + `readable_on_min(.., bg, MIN_ICON_CONTRAST)`; warning via `tokens::warn_soft(cx)`.
- `ZButton` is not `Clickable`/`Toggleable`, so it cannot be a `PopoverMenu` trigger: keep `IconButton` for the "..." menu (and for copy, to match).
- `VisualTestContext::debug_bounds` takes `&'static str`: `Box::leak` the format!-built selectors in tests.
- Test a view without the real PHP process: `TEST_CANDIDATES = Some(vec![])`, `add_window_view`, `run_until_parked()` (lookup finishes, no process), then set `view.report = Some(..)` + draw. No `assets` dev-dep needed: the fallback theme is dark only, so a light theme is `(**cx.theme()).clone()` with `appearance = Light` + brighter background/text, installed with `GlobalTheme::update_theme`.
- Source-level guard test: `include_str!("x.rs").split("#[cfg(test)]").next()` must not contain `rgb(`/`hsla(`/`0x`.
- Sabotage script trap: a background tool call that also `nohup`/`( ... &)`-launches the script can run it twice; both rewrite the same file and the results are garbage (a fix was lost). Launch once, print sha before/after each restore, rerun if sha differs.
- `Cargo.lock` shows other builders' edges (zenith_about -> assets); count only your own.
