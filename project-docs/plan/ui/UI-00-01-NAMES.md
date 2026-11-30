# UI-00 / UI-01 names (cheat sheet for every UI plan)

Source of truth: `UI-00-design-tokens-theme.md` §4 and `UI-01-component-kit.md` §3-§5. Crate: `zenith_ui`. Theme: "Zenith Dark" (+ "Zenith Dark High Contrast"). Fork @ `e18075c028`.
`c.` = `cx.theme().colors()`, `s.` = `cx.theme().status()`, `T::` = `zenith_ui::tokens::`. Never hard-code a hex that is listed here.

## Tokens with a theme key (read from the theme)

| Token | Read as |
|---|---|
| `--bg-window` #2b2d30 | `c.background` (also panel, title bar, status bar, surface) |
| `--bg-ring` #1e1f22 | `c.border` |
| `--bg-editor` #282c34 | `c.editor_background` |
| `--bg-hint` #363c44 | `s.hint_background` |
| `--border` #393b40 | `c.border_variant` |
| `--sel` #2a4371 | `c.element_selected` / `c.ghost_element_selected` |
| `--tab-active` #233558 | `c.tab_active_background` |
| `--accent` #538af9 | `c.icon_accent`, `c.border_focused` (focus ring) |
| `--accent-text` #71a1fe | `c.text_accent`, `s.info` |
| `--accent-hover` #a9c4ff | `c.link_text_hover` |
| `--hover` #ffffff14 | `c.element_hover` / `c.ghost_element_hover` |
| `--hl-line` | `c.editor_active_line_background` |
| `--match-bg` | `c.search_match_background` |
| `--text` / `--text-2` / `--text-3` / `--text-dis` | `c.text` / `c.text_muted` / `c.text_placeholder` / `c.text_disabled` |
| `--linenum`, `--indent-guide` | `c.editor_line_number`, `c.editor_indent_guide` |
| `--ok`, `--ok-bg` | `s.success`, `s.success_background` |
| `--err-text` #ff7b72 (error TEXT) | `s.error` |
| `--err` #f44747 (error MARKS) | `s.error_border` |
| `--err-bg` | `s.error_background` |
| warning (amber #e2b13c) | `s.warning`, `s.warning_background`, `s.warning_border` |
| `--info-bg` | `s.info_background`, border `s.info_border` |
| `--term-bg` | `c.terminal_background` |
| `--diff-add-bg` / `--diff-del-bg` | `c.editor_diff_hunk_added_background` / `..._deleted_background` |
| `--diff-add-word` / `--diff-del-word` | `c.version_control_word_added` / `..._deleted` |
| `--syn-*` | `cx.theme().syntax().style_for_name("keyword" \| "string" \| "number" \| "function" \| "function.builtin" \| "type" \| "namespace" \| "enum" \| "comment" \| "variable" \| "variable.builtin")` |
| `--syn-brace` / `--syn-paren` | `cx.theme().accents().0[0]` / `[1]` |

## Tokens without a theme key: `zenith_ui::tokens`

- Colour fns: `T::rgb(u32) -> Hsla`, `T::rgba(u32) -> Hsla`.
- Colours (`u32`): `BG_FIELD`, `PRIMARY`, `PRIMARY_HOVER`, `PRIMARY_ACTIVE`, `ON_PRIMARY`, `AGENT`, `AGENT_BG`, `TRACK_OFF`, `BADGE_BG`, `ICON_DIM`, `LINE_ON_PRIMARY`, `LINE_ON_PRIMARY_DIM`, `KBD_ON_PRIMARY_BG`, `KBD_ON_PRIMARY_LINE`, `ROW_TINT`, `FOCUS_HALO`, `ACTIVE_GHOST`, `ACTIVE_DANGER`, `ERR_SOFT`, `ERR_SOFT_2`, `OK_SOFT`, `WARN_SOFT`, `WARN_SOFT_2`, `OK_BG_2`, `ERR_BG_2`, `ERR_BG_3`, `DIFF_MOD_BG`, `DIFF_MOD_WORD`, `CONFLICT_BG`, `CONFLICT_WORD`, `STOP_BG`, `STOP_LINE`, `CLIENT_BG`, `SYN_KW_2`, `ALT_KW`, `ALT_STR`, `ALT_FN`, `ALT_VAR`, `ALT_COM`, `AVATAR: [u32; 3]`, `BRAND_A`, `BRAND_B`, `LOGO_DEEP`, `LOGO_MID`, `LOGO_SPARK`, `LANG_PHP`, `LANG_JS`, `LANG_SH`, `LANG_HTTP`, `LANG_TS`, `FLAME_CORE`, `FLAME_PLUGIN`, `FLAME_VENDOR`, `FLAME_INTERNAL`, `SCRIM`.
- Radii (`Pixels`): `R_WINDOW` 12, `R_MODAL` 12, `R_ISLAND` 10, `R_POPOVER` 10, `R_CARD` 8, `R_RAIL` 7, `R_SEARCH` 7, `R_CTL` 6, `R_BADGE` 5, `R_KEY` 4, `R_PILL` 999, `R_HAIR` 2.
- Sizes (`Rems`, 16 px base): `H_TITLEBAR` 42, `W_RAIL` 40, `RAIL_BTN` 30, `GAP_ISLAND` 5, `H_TAB` 36, `H_CRUMB` 28, `H_STATUS` 26, `H_ROW` 24, `H_PANEL_HEAD` 36, `W_PANEL` 300, `H_BTN` 24, `H_BTN_LG` 32, `H_PILL` 20, `H_INPUT` 26, `W_MODAL` 640, `W_DIALOG` 560.
- Type (`Rems`): `FS_CAPS` 11, `FS_PILL` 11, `FS_SMALL` 12, `FS_BASE` 13, `FS_HEAD` 14, `FS_TITLE` 16, `FS_DISPLAY` 20, `FS_CODE` 13.5, `LH_CODE` 24; `TRACK_CAPS_EM: f32` (unused, no letter spacing in GPUI). Use as `LabelSize::Custom(T::FS_BASE)`.
- Motion (`Duration`): `DUR_SPIN` 750 ms, `DUR_POP` 120, `DUR_DIALOG_IN` 150, `DUR_DIALOG_OUT` 100 (unused), `DUR_TOAST` 200, `DELAY_TOOLTIP` 500, `DUR_PULSE` 1600; `T::ease_out()` (= `gpui::ease_out_quint()`); `zenith_ui::motion::SKELETON_PERIOD` 1400.
- Shadows (`Vec<BoxShadow>`): `T::shadow_pop()`, `shadow_float()`, `shadow_dialog()`, `shadow_dialog_lg()`, `shadow_menu()`.
- Contrast: `T::is_high_contrast(cx) -> bool`, `T::focus_ring_width(cx) -> Pixels` (2 or 3).

## Kit (`use zenith_ui::{...}`)

| Name | Module | Constructor | Notes |
|---|---|---|---|
| `init(cx)` | root | called once from `zenith::init` | links the crate for `zenith.json` |
| `FocusNextControl`, `FocusPreviousControl` | `focus` | actions `zenith_ui::*` | bound in `ZenithDialog` and `ZenithDialog > Editor` |
| `DIALOG_CONTEXT` | `focus` | `"ZenithDialog"` | |
| `move_focus` | `focus` | `move_focus(&container, forward, window, cx)` | wraps inside container |
| `FocusRingExt` | `focus` | `.focus_ring(radius, cx)`, `.focus_ring_inset(cx)` | on the focusable outer element |
| `motion::pop_in`, `dialog_in`, `toast_in`, `pulse` | `motion` | `pop_in(el, id)`, `pulse(el, id, period, min)` | opacity only; never on keyboard surfaces |
| `KeyCap`, `KeyCaps` | `keycaps` | `KeyCap::new("⌘")`, `KeyCaps::new(vec)`, `KeyCaps::for_action(&action, window)`, `.large()` | glyph order ⌃⌥⇧⌘; `keycaps::keystroke_glyphs`, `keycaps::key_glyph` |
| `ZButton`, `ZButtonVariant` | `button` | `ZButton::primary/secondary/ghost/danger(id, label)`, `ZButton::icon_only(id, icon, label, variant)` | `.large()` `.icon()` `.key_hint()` `.disabled()` `.error()` `.tab_index()` `.on_click()` |
| `Tone` | `badge` | `Neutral, Info, Ok, Warn, Error, Agent`; `.colors(&theme)`, `.mark(&theme)` | shared by badge, banner, toast, progress, message |
| `Pill` | `badge` | `Pill::new(id, label)` | `.selected()` `.error()` `.icon()` `.on_click()` |
| `Badge` | `badge` | `Badge::new(label, tone)` | |
| `Count` | `badge` | `Count::new(n)`, `.accent()` | `badge::count_text` ("99+") |
| `StatusDot` | `badge` | `StatusDot::new(id, tone)`, `.running()` | |
| `Progress` | `progress` | `Progress::new(id, 0.0..=1.0, label)`, `Progress::indeterminate(id, label)`, `.tone()` | `Role::ProgressIndicator` |
| `Spinner` | `progress` | `Spinner::new(label)`, `.size(px)` | 750 ms |
| `Skeleton` | `progress` | `Skeleton::new(id, width, height)` | |
| `ZCheckbox` | `choice` | `ZCheckbox::new(id, ToggleState)` | `.label()` `.disabled()` `.tab_index()` `.on_click(|new_state, w, cx|)` |
| `ZRadio` | `choice` | `ZRadio::new(id, label, selected)` | `.on_select()`; group = `div().role(Role::RadioGroup)` |
| `Segmented` | `choice` | `Segmented::new(id, label, options, selected)` | `.on_select(|ix, w, cx|)` |
| `ZTab` | `choice` | `ZTab::new(id, label, selected)` | `.error()` `.on_click()`; row = `h_flex().role(Role::TabList)` |
| switch | upstream | `ui::Switch::new(id, state).color(SwitchColor::Custom(T::rgb(T::PRIMARY))).tab_index(0)` | `on_click` needs `tab_index` |
| `TextField` | `field` | `cx.new(\|cx\| TextField::new(window, cx, "placeholder"))`, `TextField::search(..)` | Entity; `.label()` `.text()` `.set_text()` `.set_error()` |
| `Select` | `field` | `Select::new(id, label, value)` as `ui::PopoverMenu` trigger | menu = `ui::ContextMenu::build` |
| `field` | `field` | `field(label, control) -> Div` | |
| `InlineMessage` | `field` | `InlineMessage::new(tone, text)` | |
| `DialogFrame` | `surface` | `DialogFrame::new(id, title, &focus_handle)` + `.child(..)` body + `.footer(..)` + `.on_close(..)` | inside a `ModalView`; `surface::dialog_width` |
| `ZBanner` | `surface` | `ZBanner::new(tone, message)` | `.title()` `.action()` |
| `ToastCard` | `surface` | `ToastCard::new(id, tone, title)` | `.message()` `.progress()` `.action()` `.on_close()`; host = UI-18 |
| `EmptyState` | `surface` | `EmptyState::new(icon, title)` | `.description()` `.action()` |
| tooltip | upstream | `.tooltip(ui::Tooltip::text("…"))` | 500 ms built in |
| menu | upstream | `ui::ContextMenu`, `ui::PopoverMenu` | |

Tests: `let store = SettingsStore::test(cx); cx.set_global(store);` (two lines), then `theme_settings::init(..)`, `editor::init(cx)`, `zenith_ui::init(cx)`; Space needs `simulate_event(KeyUpEvent{..})` after `simulate_keystrokes`.

Rules every UI plan keeps: Enter on a kit control is handled by the control (`menu::Confirm`), not the dialog. Ring takes no layout space. No motion on keyboard-opened surfaces. Text on red uses `s.error`; red marks use `s.error_border`.
