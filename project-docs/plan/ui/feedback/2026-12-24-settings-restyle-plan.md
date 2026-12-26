<!-- Written by the lead-engineer agent (Opus), 2026-12-24, read-only. -->

> **Owner approved 2026-12-24:** both section 7 questions. (1) 24 upstream lines plus one appended block, instead of about 8. (2) The 1 px `#538af9` border on the "on" toggle in dark themes. Build after the Zed upstream merge and S1/S3/S4; re-grep every line number first. Record the lines in plan 02's hook table as each chunk lands.

# Settings window restyle: build plan

Read at `f5b62479a3`, branch `ui/00-design-tokens`. S1, S3 and S4 are treated as landed; none of them is in the tree yet. Upstream line numbers are at that commit, so re-grep after S3 lands.

## 0. Decision and line count

The restyle is five chunks. All new code goes in fork files. The full look needs **24 upstream lines plus one appended block, against about 8 approved**. The first two chunks use exactly 8 and can start now. The other three need 16 more (Q1).

| Order | Chunk | Upstream lines | Running total |
|---|---|---|---|
| 1 | ST2a Toggle colours | 3 in `crates/ui/src/components/toggle.rs` + 1 appended block | 3 |
| 2 | ST2b Row, key on hover, page title, section header | 3 in `settings_ui.rs`, 2 in `components/section_items.rs` | 8 |
| 3 | ST1a Nav, search, footer | 6 in `settings_ui.rs` | 14 |
| 4 | ST1b File switch and page frame | 4 in `settings_ui.rs` | 18 |
| 5 | ST2c Dropdown and pickers | 2 in `components.rs`, 4 in `settings_ui.rs` | 24 |

- One "line" is one edited place. Two places also delete upstream lines: the section label is +1/-4, and the picker trigger body is about +1/-9.
- **Fork code or not:** everything here is window drawing, so no language server or extension can do it.
- **Upstream overlap:** none. Upstream has no equivalent look.
- **Fork files:** new `crates/settings_ui/src/zenith_pages/{nav,header,row,select}.rs`, declared from `zenith_pages.rs`, so no upstream `mod` line. Small additions in `crates/zenith_ui/src/{tokens,field}.rs`.

**Not built:**
- 42 px title bar, sub-page breadcrumbs and sub-page bodies (ST3).
- Interface, Tools and Frameworks pages (UI-11 11.1).
- A line under the last row of a section.
- Number field look (2 more lines) and text input look (2 more).
- 13 px titles on link rows (2 more).

These stay as visible differences from the boards.

## 1. Settled decisions

**Nav**
- Width 250, right border `border_variant`.
- Dark fill is the board's `#1e1f22`, read through a new `tokens::bg_ring_for(theme)`. It returns `colors.border` only when the theme is dark and that colour is darker than `background`; otherwise `panel_background`. This matters because One Dark's border is `#464b57`, lighter than its page. Light themes keep today's fill.
- Root rows: 28 px, 13 px text, chevron, selected fill `element_selected`, radius 6.
- Child rows: 12 px muted, indent 32, no guide line. `uniform_list` needs equal heights, so a child is a 24 px highlight inside a 28 px slot. The board has 24 px slots.
- A selected child uses normal text colour.
- Contrast on `#1e1f22`: text 12.6, muted 8.2. Text on the selected fill: 7.5.

**Search:** 26 px, `bg_field`, radius 6, 10 px below, accent border on focus.

**Footer:** the boards have none. Hide the "Focus Navbar" hint while the mouse is in use and show it once a key is pressed, so keyboard users keep it.

**File switch**
- Keep all upstream logic, focus handles and actions. Only the look changes.
- A dark trough holds `[User] [selected project] [+N]`.
- One project folder: two segments. Several: User, the selected (or first) folder, and "+N" with the existing menu. User only: one segment.
- Names truncate at 180 px with the full name in a tooltip. Nested folders keep `dir/sub/path`.
- `zenith_ui::Segmented` cannot be used: it owns its focus handles, and `FocusFile` / `FocusNextFile` need the window's own.

**Page frame:** dark `background` (`#2b2d30`), light unchanged, 16 px top, 40 px sides.

**Title and header**
- Page title: 16 px semibold, heading level 1.
- Section header: 14 px semibold UI font in normal text colour, `border_variant` rule, still heading level 2.

**Setting row**
- Padding 11 above and below, no 56 px minimum, 24 px gap.
- Title 13 px regular; description 12 px muted, at most 780 px wide.
- "Modified", "Project" (amber) and "Using user value" badges stay as built.
- The 2 px accent bar moves into the left gutter, so titles line up with headers.
- Reset keeps its 24 px slot after the control. Controls therefore end about 32 px left of the rule; the boards draw no reset.

**JSON key**
- On the title line after the badges: mono 11 px, muted, truncating. It is always laid out, so nothing jumps.
- Opacity is 0 until one of these is true: the mouse is over the row; focus is inside the row and the last input was the keyboard; or `cx.accessible_mode()` is on.
- Screen readers always get it: a `Role::Label` node reading "Setting key: tab_size". Accessibility nodes are pushed in prepaint with no opacity check (`crates/gpui/src/element.rs:441-478`).
- Use opacity, not `invisible()`.
- Rejected: an extra tab stop per row; the key inside every control's description.
- Sub-field rows show no key, as today.

**Dropdown:** 170 px minimum, 26 px high, `bg_field`, radius 6, one chevron. Font, theme, icon theme and Ollama pickers get the same trigger.

**Narrow windows**
- Minimum width becomes 650 (250 + 400), up from 626.
- The control drops under the text when the text column would go below 200 px.
- 40 px side padding stays at every width.

**Toggle**
- This **changes every switch in the app**: Settings, Extensions, onboarding, debugger, dev container, OpenCode provider and skill pages. Welcome already uses the blue fill and will match.
- State is also shown by knob position and by solid versus outlined, so colour is never the only sign.

| Pair | Dark (Driftwood) | Light (One Light) |
|---|---|---|
| Knob on the "on" track (white on `#2f6be0`) | 4.88 | 4.88 |
| "On" track against the page | **2.83, fails 3:1** | 4.68 on `#fafafa`, 3.56 on `#dcdcdd` |
| "On" border `#538af9` against the page | 4.19 | none needed |
| "Off" border against the page | 5.08 (`#9a9da4`) | 6.80 (`#58585a`) |
| "Off" border against its own track | 4.09 | 5.94 |
| "Off" knob on its track | 8.50 (`#dfe1e5`) | 5.94 (`#58585a`) |

The fix for the failing pair is a 1 px `#538af9` border on the "on" track in dark themes; the fill stays the board's blue (Q2). Use the constant, not `border_focused`: One Dark's is `#47679e`, too dim.

## 2. Chunks

All chunks are **T1**: one review round, two at most. Reviewers for each are code-reviewer, accessibility-engineer, and ux-reviewer on the screenshots. Owner agent is the UI implementer. Every new test must be shown to fail with its change taken out.

### ST2a. Toggle colours

| File | Change |
|---|---|
| `crates/ui/src/components/toggle.rs` | `let thumb_color = base_color;` → `zenith_thumb(&self.color, is_on, cx)` |
| same | the `self.color.get_colors(is_on, cx)` line → `zenith_track(&self.color, is_on, self.disabled, cx)` |
| same | thumb opacity `(false, false) => 0.5` → `1.0` |
| same, appended block | constants `ZENITH_SWITCH_ON 0x2f6be0`, `ZENITH_SWITCH_ON_BORDER_DARK 0x538af9` and the two functions |
| `crates/zenith_welcome/src/customize.rs:223` (fork) | drop `.color(SwitchColor::Custom(...))` |

- `zenith_track` returns (fill, border). On: blue fill, with the lighter border in dark. Off, dark: `status().hint_background` with a `text_placeholder` border. Off, light: `element_disabled` with a `text_muted` border. Disabled: both at 50%.
- `SwitchColor::Custom` keeps upstream's colours.
- `zenith_thumb`: white when on; when off, `text` in dark and `text_muted` in light.

**Tests** in `crates/zenith_ui/src/shared_look_tests.rs` (S3 creates it; create it if missing):
- The switch constant equals `tokens::PRIMARY`.
- For Zenith Dark, High Contrast, Driftwood, One Dark and One Light: knob on track ≥ 3; the more visible of "on" fill and border against `background` and `editor_background` ≥ 3; "off" border ≥ 3 against both pages and its own track.
- "On" and "off" differ in fill and in border.
- A source check that `Switch::render` calls both functions. gpui tests cannot read painted colours; the precedent is `crates/zenith_title_bar/src/restricted_tests.rs:627`.

**Screenshots:** Settings and Extensions with on, off, disabled and focused switches, dark and light; Welcome > Customize.

**As built (2026-12-26):**
- A colour under 3:1 on its surfaces falls back to a stronger one of the theme, last its text colour (`zenith_visible`). The planned colours missed 3:1 in One Dark, Archipelago Classic, Ayu Light, Ayu Mirage and Gruvbox.
- "Off" uses `hint.background` only when text reads on it at 4.5:1: a theme that does not name it gets an opaque bright blue there. Otherwise `element_disabled`.
- Fourth upstream line: the disabled knob is 0.6 instead of 0.2, so its side still shows on a light page.
- The tests are in `crates/zenith_ui/src/theme_tests.rs` and cover every bundled theme.
- Known limit: in a user theme with a fully transparent `background`, the "off" fill and its hover are invisible; border and knob still show the state.
- Not seen in the app yet.

### ST2b. Row, key, title, section header

| File | Change |
|---|---|
| `settings_ui.rs:3642` | title `Label` → `.child(zenith_pages::page_title(title))` |
| `settings_ui.rs:1188`, `:1192` | `pt_4()` → `pt(px(11.))`; `pb_4()` → `pb(px(11.))`. Leave `pb_10()` |
| `components/section_items.rs` | label chain → `crate::zenith_pages::section_label(self.label, cx)` (keep `cx`, or the parameter is unused) |
| same | `DividerColor::BorderFaded` → `BorderVariant` |
| `zenith_pages.rs` + `zenith_pages/row.rs` (fork) | rework `item_layout` |

Building `item_layout`:
1. Keep the signature and the outer `Stateful<Div>` with `.id(title)`. For non-sub rows use `ml(px(-14.)).pl(px(12.)).border_l_2()`. Remove `min_h(56)`, `pl(22)` and `max_w_2_3()`.
2. Its child is a new `RenderOnce` `SettingRow`, because `item_layout` has no `window`. It uses `flex_wrap`, a text column of `flex_1` with a 200 px minimum, then the control and reset slot.
3. For focus, keep an `Entity<NonFocusableHandle>` in `window.use_keyed_state`, made with `NonFocusableHandle::new(0, false, window, cx)` (`settings_ui.rs:415`), and `track_focus` it. **Do not use a plain focus handle:** a click on the row text would stop there instead of moving to the control, as it does today.
4. Visibility is a pure function `key_visible(focus_inside, keyboard, accessible_mode) -> bool`, plus `group_hover("setting-item")` for the mouse.
5. Wrap the copy-link child so it still sits left of the title: about `absolute().top(px(-12.)).left(px(12.))`. Tune on the screenshot.

**Tests** in `zenith_pages.rs`:
- The accessibility tree has "Setting key: ..." with no hover and no focus. Fails today.
- `key_visible` truth table.
- Tab to the control shows the key (debug selector `zenith-settings-key-shown`); a mouse click on it does not.
- Clicking the row text moves focus to the control.
- At 900 px the control is right of the text; at 400 px it is below.
- Page title is heading level 1; section header is still level 2.
- Title x equals section header x.

**Screenshots:** General and Appearance in dark and light; a modified row; a project row; key by mouse and by keyboard; the 650 px window.

**As built (2026-12-26):**
- `settings_ui.rs` has two page titles (list and plain pages), so this chunk took 4 lines there, not 3.
- A long title wraps; badges and the key go below it when there is no room beside it (the key needs 120 px). The key has a tooltip.
- The copy-link icon stands left of the accent bar. On rows that open a sub page it is about 5 px low, because upstream's `render_settings_item_link` assumes 16 px of padding.
- In a narrow window the not yet drawn key can leave an empty line under a longer title, so that nothing moves when it shows.
- Left for ST1a: a long "Modified in ..." label can still run under the control in a narrow window (`row.rs`; wrap it in `div().min_w_0()` like the title, and test it). At a UI font of 20 the copy-link icon is cut by about 3 px on the left.
- To check with VoiceOver: that "Setting key: ..." is spoken, and that a stop on the not yet drawn key does not confuse.

### ST1a. Nav, search, footer (needs Q1)

| `settings_ui.rs` | Change |
|---|---|
| `:76` | `SIDEBAR_WIDTH` 226 → 250 |
| `:52-56` | drop `TreeViewItem` from the `ui` import |
| `:3226` | nav `.bg(...)` → `.map(\|nav\| zenith_pages::nav_frame(nav, cx))` (fill and border) |
| `:3227` | `.child(zenith_pages::search_box(self.render_search(window, cx), ...))` |
| `:3247` | `TreeViewItem::new(` → `zenith_pages::NavRow::new(` |
| footer `h_flex()` after the nav list | `.when(!window.last_input_was_keyboard(), \|row\| row.hidden())` |

- `NavRow` needs the same builder methods: `track_focus`, `root_item`, `toggle_state`, `expanded`, `on_toggle`, `on_click`.
- It must keep the same accessibility output as `crates/ui/src/components/tree_view_item.rs`: `TreeItem`, selected, level 1/2, expanded on roots, focus ring.
- The macOS 40 px top padding stays.

**Tests:**
- Nav is 250 px wide.
- Root and child roles, levels, selected and expanded states.
- Chevron click toggles; row click selects.
- `bg_ring_for` is `#1e1f22` in Driftwood and `panel_background` in One Dark and One Light.
- Footer is absent after a mouse move and present after a key press.
- Search box is 26 px high.

**Screenshots:** nav in dark, light and One Dark; a selected child; keyboard focus on a row; search focused.

**As built (2026-12-26):**
- `nav_footer` keeps the footer's space and only fades it, so the hint never covers the last row. It also shows in accessible mode.
- The search border uses `focus::ring_accent`: the plain `border_focused` is about 1:1 on the sidebar in Gruvbox Dark.
- The long "Modified in ..." label left over from ST2b wraps now.
- Seen in the app in Driftwood; not in a light theme.

### ST1b. File switch and page frame (needs Q1)

| `settings_ui.rs` | Change |
|---|---|
| `:2856` (in `file_button`) | `Button::new(` → `zenith_pages::Segment::new(` |
| `:2863` | delete `.selected_style(...)` |
| `:2903` | `.gap_1()` → `.map(\|row\| zenith_pages::file_trough(row, cx))` |
| `:4140` | `.bg(editor_background)` → `.map(\|page\| zenith_pages::page_frame(page, cx))` |

- `Segment` offers `new`, `toggle_state`, `track_focus` and `on_click`, and stays `Role::Button` with `aria_toggled`.
- Look: 22 px, 12 px medium; when selected, page fill with a border.
- `page_frame` sets fill, `pt(16)` and `px(8)`; the inner `px_8` stays.

**Tests:**
- With 1, 2 and 4 files: segment count, "+2" with 4 files, which one is toggled.
- Choosing a folder from "+N" makes it the second segment.
- `FocusNextFile` and `FocusPreviousFile` still move focus.
- A long name stays within 180 px.
- Frame content starts 40 px in.

**Screenshots:** no project, one project, four folders with the menu open, a long name at 650 px.

**As built (2026-12-26):**
- Names over 10 characters get a tooltip and shrink in a narrow window.
- In high contrast the selected segment has a stronger border (`text_muted`). No test covers it.
- `pb_10()` is still upstream's. The accent bar of a section's last modified row therefore runs through the space below it. Changing it to padding plus margin breaks rows with sub-fields (`pb_4` no longer replaces it all), so a fix needs two places.
- Not measured: the place of "Edit in settings.json" at the 650 px minimum width.

### ST2c. Dropdown and pickers (needs Q1)

| File | Change |
|---|---|
| `components.rs` | `pub use dropdown::*;` → `pub use crate::zenith_pages::select::EnumVariantDropdown;` |
| `components.rs` | `#[expect(dead_code)]` on `mod dropdown;` |
| `settings_ui.rs:5202` | return type `Button` → `zenith_ui::Select`; body delegates to `zenith_pages::picker_trigger(id, label)` |
| `settings_ui.rs`, `wire_picker_trigger_a11y` | parameter and return type `Button` → `Select` |

- The fork `EnumVariantDropdown` has the same name and builder API, so `render_dropdown` does not change.
- Extend `zenith_ui::Select` with `aria_label`, `aria_description`, `tab_index`, `min_width` and `on_a11y_action`, and truncate long values. Keep its 150 px default for existing users.
- Keep the menu logic, bottom-right attachment, 2 px offset, Expand/Collapse actions and "select the current value on open".
- If clippy says the `expect` is unfulfilled, remove it: one line fewer.

**Tests:**
- An enum row's trigger is at least 170 px wide and 26 px high.
- It is a `ComboBox` with label, description and value.
- Expand opens the menu, Collapse closes it.
- Choosing an entry writes the setting.
- Disabled does not open.
- A picker trigger has the same size and actions.

**Screenshots:** Appearance with Theme Mode, Theme Name and Font Family together; an open menu; a disabled row; a long font name.

**As built (2026-12-26):**
- `Select` got the setters above, a 320 px cap with an ellipsis and `aria_disabled`. Welcome's use of it keeps 150 px.
- `dropdown.rs` stays under `#[expect(dead_code)]`: clippy accepts it.
- Expand and Collapse are only checked as offered: no test outside gpui can send them. Try them with VoiceOver.
- Seen in the app in Driftwood (Appearance, Theme). Not seen: an open menu, a disabled row, a long value at 650 px, light themes.
- Left: holding Enter on a picker opens, confirms and reopens its menu, because `Select` acts on `menu::Confirm` at key down. The font and theme pickers may then write the current value into settings.
- Left: the open border uses the raw `border_focused` (invisible in Gruvbox Dark), and a cut value has no tooltip.
- Left: still upstream's look in `audio_input_output_setup.rs`, `edit_prediction_provider_setup.rs`, `llm_providers_page.rs`, the "+N" files menu and the sub-page scope picker.

## 3. Gates for every chunk

```
df -g ~
CARGO_INCREMENTAL=0 cargo test -p settings_ui -p ui -p zenith_ui -p zenith_welcome ; echo rc=$?
CARGO_INCREMENTAL=0 cargo check -p zenith ; echo rc=$?
./script/clippy -p settings_ui -p ui -p zenith_ui -p zenith_welcome ; echo rc=$?
```

At least 30 GiB must be free first. Take one release build and all screenshots after the last approved chunk.

## 4. Existing tests

No test should need an edit. **If one fails, stop and report it; do not change it.** Most at risk, all in `settings_ui.rs`:

| Test | Why |
|---|---|
| `tab_in_last_setting_keeps_focused_control_visible` | depends on row height and on the number of tab handles |
| `scroll_selection_requires_a_visible_header` | needs a header at least 25 px high; the new one should be about 28 |
| `scroll_selection_tracks_reflow_without_spacer_changes` | reflow at 600 and 900 px |
| `last_setting_preserves_focused_input_across_reflow` | the control must keep its identity when the row wraps |

I found no existing test that asserts nav width, nav row look, key text or switch colours.

## 5. Boards 81-96 against the code

The code is right in every case below. Do not copy the board.

| Board | Real differences |
|---|---|
| All | Nav lists Interface, Tools, Frameworks; not built yet. Many values are drawn "Not set" |
| 81 General | Board "Auto Update"; code "Software Update" with Automatic Updates and Beta Updates. Preview Channel and Settings Profiles are buttons in code |
| 82 Appearance | Board shows the rows of every theme mode at once; code shows only the chosen mode's |
| 83 Keymap | Edit Keybindings is an "Open Keymap" button in code |
| 84 Editor | Board stops after Vim. Code adds the shared language sections, Indentation to Miscellaneous. Breadcrumbs is drawn off; it is on after S4 |
| 85 Languages & Tools | Board misses the first four sections: LSP, LSP Completions, Debuggers, Prettier. It shows 8 sample languages; code lists all |
| 87 Window & Layout | Code has an extra last section, "Tool Window Rails" |
| 88 Panels | Same order. Board gives "Right" as Collaboration Panel Default Width |
| 92 Collaboration | Board misses Output Audio Device; Test Audio is a button |
| 93 AI | Board has no Edit Predictions section and no links to LLM Providers, External Agents, MCP Servers, Skills, Sandbox, Tool Permissions |
| 95 Developer | Feature Flags shows only when flag overrides are enabled, as a link |
| 96 PHP | Board misses Semantic Tokens and Configure Providers. It lists LSP Document Colors and the Image Viewer / Markdown preview / Drop Size Target rows, which code keeps off language pages |
| 86, 89, 90, 91, 94 | None |

## 6. Risks

- **Merge cost:** the nav, header and picker code in `settings_ui.rs` is upstream code we will re-merge. All edits are call swaps or values.
- **Upstream fixes to `dropdown.rs`** will no longer reach the app after ST2c. Add it to the port list in fork-findings, next to `item_layout`.
- **Key on keyboard focus** can appear one frame late on a row that has just scrolled in, because focus is read from the last drawn frame.
- **Main thread:** one extra small entity per visible row, no I/O. No new sockets, processes or secrets.

**Docs for docs-editor:**
- Plan 02 hook table: `settings_ui.rs`, `components.rs`, `section_items.rs`, `toggle.rs`.
- UI-11: 11.3 row changes, and D6 replaced for nav, search, switch and dropdown.
- fork-findings: the `dropdown.rs` port note.

## 7. Owner questions

1. **Approve 24 upstream lines instead of about 8?** Recommendation: yes. With 8, rows, titles and toggles match the boards, but the nav, file switch and dropdowns keep the old look beside them. ST2a and ST2b can start without this answer.
2. **Add a 1 px lighter blue border to the "on" toggle in dark themes?** Recommendation: yes. Without it the toggle is 2.83:1 against the page, below the 3:1 you asked for. The fill does not change.

## 8. Not verified

- Nothing was compiled, tested or run.
- Contrast numbers are worked out by hand. A Supercharger hook blocked my calculation script and I did not work around it. The ST2a tests compute the real values.
- That scrollbars ignore the new 8 px frame padding, and that a `hidden()` footer leaves the accessibility tree.
- That `#[expect(dead_code)]` on `mod dropdown;` is needed.
- `settings_ui.rs` lines 6500-8129 were only partly read for layout assertions.
- Not read: `AGENTS.md`, plan docs 15 and 16, `project-docs/plan/README.md`. In plan 02 I read only the hook table.
- Whether board 93 shows Display Mode.

## Issues

- **NOT DONE** 16 of the 24 upstream lines are not approved. Fix: Q1.
- **RISK** S1, S3 and S4 are not in the tree, and ST2a edits the same file as S3. Fix: land S3 first.
- **RISK** Existing text, not caused by this plan: `crates/settings_ui/src/page_data.rs:9834`, `:11741` and `:11749` show "Zed" to users. `test_settings_text_never_says_zed` misses them because it only matches lowercase `zed`. Fix: not done; the owner decides whether "Zed's Zeta model" and the server URL text count as service names.
- **RISK** Three `crates/zenith_about` files are modified and uncommitted, and are not mine. Fix: commit them before a builder starts.
- **UNKNOWN** Whether the four geometry tests in section 4 stay green. Fix: the ST2b gate shows it.
