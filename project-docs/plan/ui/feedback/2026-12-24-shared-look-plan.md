<!-- Written by the lead-engineer agent (Opus), 2026-12-24; saved by the main session without the short summary that came before S1. -->
# Shared look: chunks S1, S3 and S4

> Status 2026-12-26: S1 (`dd75e2151b`), S3 (`e1233c3e52`) and S4 are built; see "As built" in each part. Planned 2026-12-24. Owner, 2026-12-24: question 1 yes, show class and method in the breadcrumb row; question 2 not now, the board's toggle colours come with the Settings restyle (ST2).
> Order: land the update switches first, then S1, S3, S4 one after another (S4 needs S1); one release build at the end.

# S1. Theme values (T1)

## Files
**1. `assets/settings/default.json:23-39`**: replace the `"Driftwood"` block and leave `"One Light"` alone.

```jsonc
"Driftwood": {
  "warning": "#e2b13c",
  "warning.background": "#3d3420",
  "warning.border": "#6b5a28",
  // PhpStorm: thin, low-contrast indent guides; the caret's scope a little brighter.
  "editor.indent_guide": "#373b43",
  "editor.indent_guide_active": "#4b505a",
  // Focus ring: the stock #2e4d89 is about 1.6:1 on the page; this is 3:1 or better.
  "border.focused": "#538af9",
  // Design boards (mockups tokens.css): interface and status colours. Syntax stays Driftwood's.
  "elevated_surface.background": "#2b2d30",
  "element.hover": "#ffffff14",
  "ghost_element.hover": "#ffffff14",
  "panel.overlay_hover": "#3c3d40",
  "text.placeholder": "#9a9da4",
  "text.disabled": "#6b6e75",
  "icon.disabled": "#6b6e75",
  "text.accent": "#8fb6ff",
  "link_text.hover": "#a9c4ff",
  "editor.active_line.background": "#ffffff0f",
  "editor.highlighted_line.background": "#ffffff0f",
  // The board's 30% leaves code text at 4.25:1; 26% is 4.5:1.
  "search.match_background": "#538af942",
  // Keep: without it the active match takes the colour above.
  "search.active_match_background": "#457dff66",
  "terminal.background": "#1e1f22",
  "error": "#ff7b72",
  "error.background": "#f4474724",
  "error.border": "#f44747",
  "info": "#8fb6ff",
  "info.background": "#538af924",
  "info.border": "#538af9",
  "success": "#7cbf92",
  "success.background": "#6db08324",
  "editor.diff_hunk.added.background": "#6db0832b",
  "editor.diff_hunk.deleted.background": "#f4474726",
},
```

**2. `crates/terminal_view/src/terminal_view.rs`**, the argument of `with_stable_track_along(` in `render`: `colors.editor_background` → `colors.terminal_background`. Without it the scrollbar track is a lighter strip beside the new terminal colour.

**3. `crates/zenith_ui/src/theme_tests.rs`**: the tests below.

## New keys

| Key | Now | New | Token | Visible in |
|---|---|---|---|---|
| `elevated_surface.background` | #393b40 | #2b2d30 | `--bg-window` | menus, popovers, pickers, tooltips, dialogs, modal dim |
| `element.hover`, `ghost_element.hover` | #ffffff17 | #ffffff14 | `--hover` | buttons, rows |
| `panel.overlay_hover` | about #3e4043, derived | #3c3d40 | `--hover` on the panel | sticky rows in the Project panel |
| `text.placeholder` | #8c8f96 | #9a9da4 | `--text-3` | hints in fields, secondary text |
| `text.disabled`, `icon.disabled` | #4c4f56 | #6b6e75 | `--text-dis` | disabled menu items and buttons |
| `text.accent` | #71a1fe | #8fb6ff | `--accent-text` | links, accent labels |
| `link_text.hover` | #71a1fe | #a9c4ff | `--accent-hover` | hovered links |
| `editor.active_line.background`, `editor.highlighted_line.background` | #2c313c | #ffffff0f | `--hl-line` | caret line, jumped-to line |
| `search.match_background` | #42557b | **#538af942** (board: #538af94d) | `--match-bg`, lowered | Find, Find in Files, usages, terminal search |
| `search.active_match_background` | #457dff66 | unchanged, pinned | none | current match |
| `terminal.background` | #282c34 | #1e1f22 | `--term-bg` | terminals |
| `error` | #f44747 | #ff7b72 | `--err-text` | error text, icons, squiggles |
| `error.background` | #56272b | #f4474724 | `--err-bg` | error badges, banners |
| `error.border` | #80383e | #f44747 | `--err` | danger borders, progress bars |
| `info` | #e5c07b, yellow | #8fb6ff | `--accent-text` | info diagnostics, progress, bookmarks, the "on" toggle |
| `info.background` | #233558 | #538af924 | `--info-bg` | info badges, tinted buttons |
| `info.border` | #2e4d89 | #538af9 | `--accent` (as Zenith Dark) | info borders |
| `success` | #6db083 | #7cbf92 | `--ok` | success text, icons |
| `success.background` | #203b2a | #6db08324 | `--ok-bg` | success badges |
| `editor.diff_hunk.added.background` | #98c379 at 12% | #6db0832b | `--diff-add-bg` | added lines |
| `editor.diff_hunk.deleted.background` | #e06c75 at 12% | #f4474726 | `--diff-del-bg` | deleted lines |

## Contrast

| Pair | Now | New | Need |
|---|---|---|---|
| text on popup / window / editor | 8.56 / 10.55 / 10.69 | 10.55 / 10.55 / 10.69 | 4.5 |
| muted text on popup | 5.58 | 6.88 | 4.5 |
| placeholder on popup / window | 3.46 / 4.26 | 5.08 / 5.08 | 4.5 |
| accent text on window | 5.41 | 6.77 | 4.5 |
| error on window / on its badge fill | 3.84 / 3.39 | 5.48 / 4.75 | 4.5 |
| info on window / on its badge fill | 7.99 / not calculated | 6.77 / 5.60 | 4.5 |
| success on window / on its badge fill | 5.38 / not calculated | 6.39 / 5.03 | 4.5 |
| warning on popup / on its fill | 5.65 / 6.19 | 6.96 / 6.19 | 4.5 |
| terminal text | 6.57 | 7.73 | 4.5 |
| code text on the caret line | 6.11 | 5.50 | 4.5 |
| code text on a search match | 3.50 | 4.53 | 4.5 |
| code text on added / deleted lines | 5.16 / not calculated | 4.91 / 5.66 | 4.5 |
| focus ring on window / editor / popup | 4.19 / 4.25 / 3.40 | 4.19 / 4.25 / 4.19 | 3 |
| error border on window | not calculated | 3.84 | 3 |

**Board values that fail, not copied:**
- `--match-bg` at 30%: 4.25:1. Lowered to 26%.
- `--diff-add-word` #6db08361: 2.75:1 (today 3.52). Key left out, so Driftwood's stays.
- `--diff-del-word` #f447475c: 3.74:1 (today 4.31). Key left out.

**Copied although low:** `--text-dis` is 2.70:1 (today 1.68). WCAG exempts disabled controls.

**Still failing and not fixed by S1:**
- Placeholder text on a selected row: 3.61.
- Error text on a selected row: 3.89.
- Focus ring on a selected row: 2.98.
- Code text on the active match: 3.90.
- Driftwood comments: 2.90 on the editor, and 2.43 on the caret line (2.70 today). This follows from keeping its syntax colours.

## Who is affected
- **Another dark theme, including Zenith Dark:** no change. Overrides apply by theme name.
- **Light theme:** no change. The boards have no light design.
- **Own `theme_overrides.Driftwood`:** the user's keys still win, key by key.
- **Own `experimental.theme_overrides`:** on Driftwood these now lose for the new keys, because per-theme overrides apply last (`crates/theme_settings/src/settings.rs:525`). Put this in the release notes.
- **`zenith_ui` constants** (`BG_FIELD`, `PRIMARY`, `AGENT` and others): already the board values, no change.
- **`zenith_ui` functions** (`Tone::colors`, banners, inline messages): read the theme, so they follow automatically.
- **The owner's settings file** pins Driftwood and sets no theme overrides, so the change will show.

## Existing tests
- None asserts an old Driftwood value.
- These touch Driftwood and should stay green: `zenith_welcome` (`test_driftwood_warning_is_not_agent_orange`, `test_driftwood_default_and_zenith_dark_bundled`) and `zenith_ui` `focus.rs:95`.
- `zenith_title_bar/src/restricted_tests.rs:512` loads the stock theme **without** overrides, so it does not prove the shipped look.

## Tests to write
Load through settings, as `zenith_welcome.rs:298` does: set the user theme to Driftwood, then read `cx.theme()` in a later update.
1. `test_driftwood_shipped_overrides`: a literal table of every key above. Also assert `function` #4fb3be and `comment` #6b7280 are untouched. Sabotage: remove `search.active_match_background`.
2. `test_driftwood_shipped_text_is_readable`: every "New" pair at its minimum. Fails today on placeholder, error and search match.

The scrollbar line has no test, only a screenshot.

## Gates
`cargo test -p settings -p theme_settings -p zenith_ui -p zenith_welcome -p zenith_title_bar -p terminal_view`; `cargo check -p zenith`; `./script/clippy` on the touched crates.

## Screenshots
Right-click menu over the Project panel; Find with several matches; a scrolled terminal; Problems with an error, a warning and an info; a diff with changed words; Settings toggles; One Light, to show nothing changed.

## Risks
- Popups become the same grey as panels, separated only by a 1 px border (1.23:1) and the tight shadow. Judge this on the first screenshot.
- Three small "no key for edit prediction" badges swap their solid fill for the now see-through error fill (`crates/editor/src/edit_prediction.rs:1296, 2044, 2262`).

**Hooks:** 1 inline line, plus the settings block.

## As built (2026-12-26)
Values as planned. Found in review, not fixed:
- Debug Console: text after a "default background" code (`\x1b[49m`) gets a darker box, because it is painted with `terminal.background` on the editor colour (`crates/debugger_ui/src/session/running/console.rs:798`). Zenith Dark had this already. A fix is one more line in an upstream file: owner decision.
- A fourth see-through "no key" badge: `crates/editor/src/edit_prediction.rs:2325`.
- A search match on the caret line is about 3.9:1 (it was 3.50).
- Popups are now the colour of `background`: inline-code chips in LSP hover docs and the filled buttons of the "disconnected" dialog lose their visible fill.
- Zenith Dark's terminal scrollbar track changes too (`#1e1f22`), which removes the same lighter strip.
- Release note: a user's own `search.match_background` for Driftwood no longer changes the active match.

---

# S3. Popup corners and toggle (T1)

## Files

| File | Change |
|---|---|
| `crates/ui/src/traits/styled_ext.rs:8` and `:16` | `.rounded_lg()` → `.rounded(ZENITH_POPUP_RADIUS)` |
| same file, at the end | `/// Zenith: the design boards' popup corner (--r-popover).` then `const ZENITH_POPUP_RADIUS: gpui::Pixels = gpui::px(10.);` |
| `crates/ui/src/components/tooltip.rs:218` | `.elevation_2(app)` → `.elevation_2(app).rounded(px(6.))` |
| `crates/ui/src/components/toggle.rs:519` | `.h(DynamicSpacing::Base20.rems(cx))` → `.h(rems_from_px(18_f32))` |
| `crates/zenith_look/src/hover_card.rs:85` (fork file) | `.rounded_lg()` → `.rounded(zenith_ui::tokens::R_POPOVER)` |
| `crates/zenith_ui/src/shared_look_tests.rs` (new) + its `mod` line | tests |

- The constant sits in `ui` because `zenith_ui` depends on `ui`, not the reverse.
- The shadow does not change (Q5). **Hooks:** 4 inline lines and one appended constant.

## What else changes
- **8 → 10 px:** context menus and submenus, popovers, hover and signature popups, Go to Line, git popups, drag previews, every picker and command palette, upstream dialogs, and upstream notifications and toasts.
- **Not affected:** kit dialogs (12), Search Everywhere (12), Zenith toasts and cards (8), Zenith tooltips (6).
- **Fixed size:** the corner no longer grows with the UI font size, like the other kit radii.
- **Stays at 8:** the upstream diagnostic popup's inner box (`hover_popover.rs:1771`) and the "Add toolchain" page (`toolchain_selector.rs:429`). They are not worth hooks.
- **Toggle, everywhere `Switch` is used:** Settings, sandbox, skills and MCP pages, Welcome, onboarding, Extensions, debugger, dev containers. The 12 px knob already matches the board. The whole control goes from 38x26 to 38x24, still the 24 px minimum target.
- **Toggle colour:** the "on" track is `status.info` at 40%, so S1, not S3, turns it from yellow to blue.

## Tests to write
1. `test_popup_corners_are_the_popover_token`: all four corners of `elevation_2`, `elevation_2_borderless` and `elevation_3` equal `R_POPOVER` (pattern: `surface.rs:942`).
2. `test_tooltip_corner_is_the_control_token`: read the style inside the `tooltip_container` closure; expect 6 px.
3. `test_switch_is_32_by_18`: a `Switch` in a probe div measures 38x24. Today it is 38x26.

The hover card corner has no test, only a screenshot.

## Gates
`cargo test -p ui -p zenith_ui -p zenith_look -p picker -p go_to_line -p settings_ui -p zenith_search`; `cargo check -p zenith`; clippy.

## Screenshots
Context menu with a submenu; command palette; a file picker with preview; a hover card; a tooltip; a notification; a Settings page with toggles on, off and keyboard-focused.

## Risk
Square content painted right into a popup corner shows slightly more than before. Check pickers with a preview.

## As built (2026-12-26)
As planned, plus: the hover card's severity bar is inset 8 px, because gpui clips to rectangles and a square bar sticks out of a round corner. Found in review, not fixed:
- Square or 4 px footers show 1-3 px more outside the 10 px corner, faintly: picker with preview, Git password prompt, Open URL, Git clone, Add SSH server.
- The toggle is under 24 px high when `ui_font_size` is below 16 (22.9 px at 15), and no longer follows UI density. A minimum height is one more upstream line: owner decision.

---

# S4. Breadcrumb row (T1, needs S1)

## Today
- `toolbar.breadcrumbs` is `false` (`default.json:629-630`, commit `f889aa6207`). Upstream's default is `true`.
- It applies live to editors and images. It is already in Settings under Toolbar → Breadcrumbs, and an editor action toggles it per tab.
- With it on, upstream draws a row of about 45 px: 32 px boxes plus 12 px padding and a border. The path is one monospace block.
- For normal files the toolbar is otherwise empty, because the rails draw its buttons in the tab bar.

## Files
**1. `assets/settings/default.json:629-630`**: restore upstream's two lines, `// Whether to show breadcrumbs.` and `"breadcrumbs": true,`. This removes a fork difference. Leave `zenith.navbar.enabled` on.

**2. `crates/workspace/src/toolbar.rs`**: one call site in `render`, right after the `has_any_visible_items` early return:
```rust
if let Some(row) = self.zenith_crumb_row(cx) {
    return row;
}
```
Append an `impl Toolbar` block with `fn zenith_crumb_row(&self, cx: &App) -> Option<Div>`. It returns `None`, which keeps upstream's row, unless **all** of these hold:
- `IslandsActive` is set
- the active item's `breadcrumb_location(cx)` is `PrimaryLeft`
- there is exactly one left item
- there are no right items

Otherwise it returns a `v_flex` with `toolbar_background`, holding:
- an `h_flex` with `debug_selector("zenith-breadcrumb-row")`, height `zenith_ui::tokens::H_CRUMB`, `flex_none`, 12 px side padding, `overflow_x_hidden`, containing the left item, with no bottom border;
- if there are secondary items (search bar, trust and library banners), a second block below with upstream's padding, gap and bottom border.

**3. `crates/zenith_navbar/src/crumbs.rs`** (new):
- `init` replaces the global `breadcrumbs::RenderBreadcrumbText` with our function. This needs no upstream line. `editor::init` runs first (`main.rs:715`, then `:767`).
- The function calls `editor::render_breadcrumb_text` unchanged when islands are off or the tab bar is hidden.
- Otherwise it draws UI-font text at `FS_SMALL` (12 px) in `Color::Muted` (6.97:1 on the editor), with `›` between parts and a 6 px gap. Draw `prefix` first when there is one.
- Split the first segment on `/` (also `\` on Windows) **only** when the item has a project path. An untitled tab's title can contain a slash.
- Keep upstream's behaviour in one `ButtonLike`: click opens the symbol outline, right-click copies the path, same tooltip. Get the editor with `act_as::<Editor>`, so the Markdown split view works too. Add an `aria_label` starting "Breadcrumbs".

**4. `crates/zenith_navbar/src/zenith_navbar.rs`**: `mod crumbs;`, and call `crumbs::init(cx)` **before** the early return for a disabled nav bar.

**5. `crates/zenith_navbar/Cargo.toml`**: add `breadcrumbs`, `zed_actions` and `zenith_ui`. `Cargo.lock` changes.

**Hooks:** 1 call site (3 lines once formatted) and one appended block.

## Contents and order
`folder › … › file › Class › method`, for example `app › Services › CartService.php › class CartService › function addItem`.
- The project name is left out. The newest boards (71-80) show it only in the bottom bar. With several project folders open, upstream adds the folder name, which is useful there.
- The newest boards use one colour for the whole row, so the last part is not brighter.

## Narrow windows
- Reuse `segments::fit`. Budget = (editor `last_bounds()` width − 24) / 7 characters.
- Middle parts collapse to `…`; the first and last always stay. Anything longer scrolls sideways, as upstream does.
- The narrow board shows only `Core › Assets.php`. Ours also keeps the first folder.

## Other tabs

| Tab | Result |
|---|---|
| Image | path appears, but in upstream's taller row, because its zoom buttons are on the right |
| Markdown split view | 28 px row |
| File under agent review | taller row while the Keep/Reject buttons show |
| Diffs | unchanged |
| Terminal | unchanged; it has its own setting, off |
| Settings, Welcome, search results, empty pane | no row |

## Turning it off
`"toolbar": { "breadcrumbs": false }`, the Settings page, or the per-tab action. No new setting. Users who already set `false` keep it off.

## Tests to write (`zenith_navbar`)
1. `crumb_labels_split_only_project_paths`: `includes/Core/Assets.php` plus two symbols gives 5 labels; an untitled `a/b` gives 1.
2. `row_is_28_px_by_default_and_follows_the_setting`: real editor, `Breadcrumbs` in the pane's toolbar, islands on, no user setting. Height is 28; setting `false` removes the row.
3. `renderer_is_installed_with_the_nav_bar_off`: use `setup_with(cx, false)`.
4. `secondary_items_sit_under_the_row_and_right_items_keep_the_stock_row`, with fake toolbar items.
5. `long_path_is_cut_in_a_narrow_pane`: a 360 px window shows `…` and the last part.

## Gates
`cargo test -p workspace -p editor -p image_viewer -p search -p settings -p zenith_navbar -p zenith_rails -p zenith_markdown -p zenith_problems -p zenith_trust -p zenith_external_libraries -p zed`; `cargo check -p zenith`; clippy.

## Screenshots
A PHP file with the caret in a method; the same with Find open; a split pane about 400 px wide; an image; a Markdown split; an untitled file; One Light; the setting off.

## Risks
- The code area loses 28 px.
- The row grows by about 17 px when agent review starts on a file.
- Labels include outline keywords ("class Assets"), as the bottom bar does; the boards show bare names.

## As built (2026-12-26)
`zenith_navbar/src/crumbs.rs` and `zenith_crumb_row` in `toolbar.rs`. Seen in the app (dark): `a.php › class CartService › function addItem`. Changes to the plan:
- Diff tabs, and a file while its agent edits are under review, keep upstream's text: the check is `all_diff_hunks_expanded` on the buffer.
- A file outside the project starts with `/`.
- The width estimate follows the UI font size. The button's description says "Show symbol outline".

Known limits:
- The path is fitted to the editor's width of the frame before. In a narrow split the end can be cut until the next redraw.
- Other buttons on the right of the toolbar are not subtracted from that width.
- A terminal with `terminal.toolbar.breadcrumbs` on also gets the 28 px row.

From the accessibility review, not done: pairs on the caret line under 4.5:1 (inlay hints 3.23, active line number 3.79, `property` syntax 2.69, hand-calculated); the "off" toggle track is almost invisible in Driftwood (ST2 outlines it); upstream buttons without an outline show keyboard focus only as a hover fill (1.28:1).

---

# For every chunk
- **Before building:** `df -g ~` showed 44 GiB free; stop under 30. Prefix `CARGO_INCREMENTAL=0`, run unpiped, quote the exit code.
- **Reviewers:** `code-reviewer` and `accessibility-engineer` on the diff, then `ux-reviewer` on the screenshots.
- **Docs to update:**
  - plan 02 hook table: `toolbar.rs`, `styled_ext.rs`, `tooltip.rs`, `toggle.rs`, `terminal_view.rs`.
  - UI-04 4.4: mark it replaced by S4.
  - fork-findings: a theme override can change a key you did not list. `search.match_background` also sets the active match, and `element.hover` alone does not update the sticky-row hover.

# Owner questions
1. **Should the breadcrumb row show the class and method after the file?** The newest boards stop at the file; the main board and several older ones show both. Recommendation: show them. Leaving them out is a small change in `crumbs.rs`.
2. **Should S3 also take the boards' toggle colours** (solid blue #2f6be0 with a white knob when on, outlined when off)? Recommendation: not now; do it with the Settings restyle (ST2). It needs about 2 more upstream lines and a separate light-theme colour.

# Not verified
- Contrast numbers: hand-calculated, not run.
- No code here was compiled, including the `toolbar.rs` and `crumbs.rs` designs.
- Whether the listed test suites are green today.
- How popups look once they match the panel colour.
- Whether 7 px per character is a good width estimate.
- Corner overlap in each of the roughly 45 files that use the shared popup style.

## Issues
- **RISK** Eight tracked files are modified and uncommitted, including `Cargo.lock`. Fix: land them before S4.
- **RISK** Popups and panels become the same grey (S1). Fix: decide on the first screenshot.
- **RISK** Users with `experimental.theme_overrides` on Driftwood lose those values for the new keys. Fix: release note.
- **RISK** Three edit-prediction badges get a see-through fill. Fix: not done; they show only when no accept key is set.
- **NOT DONE** Zenith Dark keeps the failing search-match and diff-word values. Fix: not done, outside these chunks.
- **UNKNOWN** Everything listed under "Not verified".
