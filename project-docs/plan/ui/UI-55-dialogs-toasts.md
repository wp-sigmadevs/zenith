# UI-55: One dialog look, one toast look

| | |
|---|---|
| Boards | v3 `g1-shell/14-*` (trust dialog, built: `crates/zenith_trust/src/modal.rs`), v3 `g9-components/53-feedback-and-overlays.html` (`.toast`, `.modal`), `project-docs/mockups/claude-design-v3/g9-components/g9.css:147-162` (`.toast` :159-162) |
| Feature plan | owner request 2026-12-03 ("all the modals need to be of similar modal"); relates to plan 36 / UI-18 |
| Depends on | UI-00, UI-01 (kit: `ZButton`, `ZCheckbox`, `Tone`, `DialogFrame`, tokens) |
| Tier | T1. Chunk 55.2 is T2 (it maps answers of destructive prompts: Discard, Delete, Don't Save, and replaces the native macOS alert) |
| Size | M, 7 chunks, about 14 builder-hours |
| Upstream lines | 4 (3 in `crates/workspace/src/notifications.rs`, 1 in `assets/settings/default.json`) + 1 appended block (about 50 lines) |
| Crates | `zenith_ui`, `zenith_look` (2 new files), `workspace` (hooks), call sites in `zenith_php_tools`, `zenith_inspections`, `zenith_menus`, `zenith_welcome`, `zenith_deploy`, `zenith_refactor`, `zenith_scratches`, `zenith_templates` |

Written by lead-engineer (Opus) 2026-12-03; re-verified against code @ `0cc933bd5f` (§0). Owner answers are in §12 and are folded into the chunks. `c.` = `cx.theme().colors()`, `T::` = `zenith_ui::tokens::`.

Status (git log 2026-12-05): 55.1 `3025b4e8fd`, 55.2 `8f277d0322`, 55.3 `5fb4038b7f`, 55.4 `f2ffddabea` built; 55.6 `8871b80950` and 55.7 `4b3b59f5f7` committed; 55.5 `43b541a6ca` built and reviewed (audit 2026-12-14: 7/7). Open: no record that 55.2 (T2) had the Opus and security review. Built, not yet checked in the app. Sizes of `AlertDialog` and the prompt changed by owner feedback 2026-12-05 (see §12).

## 0. Verification (2026-12-03)

Checked every path, line and API against `0cc933bd5f` (working tree has a builder's uncommitted light-theme edits in `zenith_ui`, `zenith_trust`, `workspace.rs`; line numbers below are HEAD's and moved by at most 1-4 lines there).

Correct as written: `App::set_prompt_builder` `app.rs:3267` (+ `reset_prompt_builder` :3276), `App::prompt_for_paths` :2189; `Window::prompt` `window.rs:7317`, `unreachable!` :7330, custom path `build_custom_prompt` :7355; `"use_system_prompts": true` `default.json:317`; `ui_prompt.rs` init/observer :13-27, renderer :31-54, Cancel-by-label :70-74, render :112-180, `EventEmitter`/`Focusable` :208-214; `main.rs:743` `ui_prompt::init` before `:788` `zenith::init` (which calls `zenith_look::init`, `zenith.rs:48`); `PromptButton` `platform.rs:3058` (Ok/Cancel/Other); `PromptHandle::with_view` `window/prompts.rs:34` exists and **restores the previous focus** after an answer (:41-52); `show_toast` `notifications.rs:163`; LanguageServerPrompt render :328, frame `.elevation_3` :353 on a `Stateful<Div>`; MessageNotification `new_from_builder` :719, `content_icon` :915, render :1027, primary `button_style` :1108, secondary :1128, frame `.elevation_3` :1240 (`v_flex().id(..)` = `Stateful<Div>`, inside `mod simple_message_notification` so `super::` is right); `ButtonStyle` default is `Subtle` (`button_like.rs:146`); `render_notifications` `workspace.rs:7219` (`w_112`, `right_3`); `ToastLayer` `toast_layer.rs:98`; kit `DialogFrame` `surface.rs:23-137`, root :116-130, `ZBanner` :145, `ToastCard` :261-372 (strip in flow, no lead icon), `test_dialog_tab_wraps` :500; `Tone::colors` `badge.rs:22` (doc said :21), `Tone::mark` :36; tokens `R_MODAL` 12, `R_ISLAND` 10, `R_CARD` 8, `R_HAIR` 2, `FS_TITLE` 16, `FS_BASE` 13, `shadow_popup`; `ZButton::primary/secondary/large/key_hint/tab_index/on_click`; `motion::dialog_in`; `DIALOG_CONTEXT` = "ZenithDialog"; `aria_label`/`aria_description` (`div.rs:1379,1388`); `Role::AlertDialog` (accesskit 0.24.1); `IconName::Download/Folder/XCircle/Check/Info/Warning` exist; trust modal frame :92-100, footer spacer :443, buttons :445-459, test `open()` :476, key bindings :493-503; all 7 fork `.elevation_3(cx)` lines in 55.7; all fork `window.prompt` lines in §2; `zenith_look` lib file is `zenith_look.rs`, deps include `workspace`, `ui`, `theme`, `settings`, `markdown`; it had no `zenith_ui` and no `menu` dependency: 55.2 added both (and the dev-dep `ui_prompt`); `assets` dev-dep present. UI-18 D2.4 = `render_notifications` hook `workspace.rs:7236` (UI-18 :72) confirmed.

Wrong or missing, fixed below:
1. **Owner answers not applied:** header still said "§10 not answered"; D2/D6 pointed at §10. Now §12; 55.3 and 55.4 marked as owner-approved.
2. **No real-size or theme tests.** Every chunk now has a literal fail-first table at 1000×700, 1400×900, 1000×420 and in a light (`One Light`) and dark (`Zenith Dark`) theme. There is no `Zenith Light` in `assets/themes/zenith/zenith.json` at HEAD (builder is adding one): tests use `One Light` until it lands, then switch the name only. Colours come from `cx.theme()` only; each colour test asserts the light and dark values differ (catches a hard-coded colour).
3. **55.6 Open Project:** the root has only a `menu::Cancel` handler (`dialog.rs:140`), not Confirm; Enter works because `default_focus` is tracked on the This Window button (:187) and focused at open (:35, tested `open_choice/tests.rs:311-321`). `ZButton` has no `track_focus`, so swapping to `ZButton` would break that test. 55.1 now adds `ZButton::track_focus`.
4. **55.5 grep list incomplete:** superseded by the 55.5 site list below (HEAD 175e60f908).
5. **Toast padding:** board `.toast` is `padding:10px 10px 10px 12px` (`g9.css:159`), not 12.
6. **55.2 missed T2 cases:** Enter on a focused non-default button, a second prompt in the same window, cmd-. (native Cancel), long detail at 1000×420, prompt in a background window. Added (§5 55.2, §8).
7. `MessageNotification::with_title` (`notifications.rs:906`) exists; not used because upstream draws the title as a plain `Label` and the board wants it bold. Recorded, no change.

Still *verify* at build time: observer order (pinned by a test), `SettingsStore::update_user_settings` (`settings_store.rs:538`) + `theme_settings::set_theme` (`theme_settings/src/settings.rs:262`) for the theme switch in tests (signatures not read).

## 1. Target

- **Dialog (board 53 `.modal` proportions, owner feedback 2026-12-05; the board 14 look is only the frame):** width `alert_width()` (`T::W_ALERT` 440 px, clamped to the viewport minus 32; form dialogs and the trust dialog keep `dialog_width()` 560), max height viewport minus 32 with the message scrolling, bg `c.background`, radius `T::R_MODAL` 12, 1 px `c.border_variant`, `T::shadow_popup()`. Header: padding 18 20 4, gap 12, items centred, a 32 px tile (radius `T::R_CARD`, bg = `Tone::colors(theme).0`) with the tone icon in `.1`, and the title in `T::FS_HEAD` (14) SEMIBOLD (was FS_TITLE 16, 40 px tile). Message: padding 8 20 4, `T::FS_BASE` (13), `c.text_muted`. Extra rows go under the message at px 20. Footer: margin-top 4, padding 12 20 16, gap 8, buttons right-aligned and `.medium()` (`T::H_BTN_MD` 28 px; was `.large()` 32), the default button `ZButton::primary` with key hint "↵", the others `ZButton::secondary`. A prompt that has only a message uses it as the title; it wraps inside the 440 px width.
- **Toast (board 53 `.toast`):** bg `c.background`, 1 px `c.border_variant`, radius `T::R_CARD` 8, `T::shadow_popup()`, padding 10 10 10 12. A 3 px strip at the left edge, flush against the left inner edge of the border, 8 px from its inner edge at top and bottom (9 px from the card's outer edge, board g9.css:160), radius `T::R_HAIR`, coloured `Tone::mark`. Lead icon in the tone colour. Bold title, muted small message. The first action is a real button (Outlined); the second keeps upstream's default (Subtle, reads as ghost). Width = upstream column 448 px (owner Q3).
- **Colours:** only `cx.theme()` (colors/status) and `Tone::colors/mark`; `Tone::Agent` (fixed `tokens::AGENT`) is never used here. Both a light and a dark theme must render with readable contrast.

## 2. Today (inventory)

| Surface | Where | Native / GPUI | Look today |
|---|---|---|---|
| Every `window.prompt` from upstream (save/close unsaved, quit, delete file) | `Window::prompt` `crates/gpui/src/window.rs:7317` | **Native NSAlert on macOS**: `"use_system_prompts": true` `assets/settings/default.json:317`; otherwise `ui_prompt` | Native, or ui_prompt's card with full-width stacked buttons (`crates/ui_prompt/src/ui_prompt.rs:112-180`) |
| Fork prompts | `zenith_agent_review/src/panel.rs:438,460,517`; `zenith_deploy/src/dialog.rs:858`, `panel.rs:877,1169,1370`; `zenith_php_tools/src/zenith_php_tools.rs:1364`, `php_modal.rs:350,367`; `zenith_todo/src/zenith_todo.rs:1473` | Same as above | Same as above |
| Open Project dialog (owner screenshot) | `zenith_welcome/src/open_choice/dialog.rs:116-222` | GPUI `ModalView` | `elevation_3` (:149), `Headline` Small, `rems(32)` width, `ui::Button` Outlined/Tinted, `ui::Checkbox`. Plain. |
| Trust dialog | `zenith_trust/src/modal.rs:28-126` | GPUI | Board 14. Reference look. Not touched. |
| Notification cards, incl. `show_toast` (`notifications.rs:163`) and the WordPress "Install/Never" banner (`zenith_php_tools.rs:1180-1207`) | `MessageNotification` render `crates/workspace/src/notifications.rs:1027-1257` | GPUI | Frame `.elevation_3(cx)` (:1240). Buttons use `button_style`, `None` by default (:1108, :1128) = Subtle, so they look like text. Plain title; no strip; icon only if `content_icon` was set. |
| Language server prompts | `LanguageServerPrompt` render `notifications.rs:328`, frame :353 | GPUI | Level icon + server name, upstream card |
| Notification stack | `render_notifications` `crates/workspace/src/workspace.rs:7219-7240` | GPUI | Column `w_112` (448 px), `right_3 bottom_3`, gap 8 |
| Undo/status toast | `ToastLayer` `toast_layer.rs:98` | GPUI | OUT here (UI-18 Q4) |
| Fork form modals | `zenith_deploy/src/dialog.rs:2701`, `zenith_php_tools/src/php_modal.rs:941`, `status_view.rs:332`, `zenith_refactor/src/editor_actions.rs:596`, `preview_modal.rs:194`, `zenith_scratches/src/zenith_scratches.rs:1236`, `zenith_templates/src/php_class.rs:577` | GPUI | `.elevation_3(cx)` upstream frame |
| File open/save panels | `App::prompt_for_paths` `crates/gpui/src/app.rs:2189` | Native | OUT: stay native |
| Kit | `DialogFrame` `crates/zenith_ui/src/surface.rs:23-137` (board 53, no user), `ToastCard` :261-372 (no user; strip in flow, no lead icon) | | |

## 3. Decisions

- **D1. Prompts: replace the renderer, not the callers.** `App::set_prompt_builder` (`app.rs:3267`) is public. `ui_prompt::init` (`main.rs:743`) calls it and re-applies it on every settings change (`ui_prompt.rs:13-27`). `zenith_look` registers the same kind of observer later (`zenith::init` at `main.rs:788` → `zenith_look::init`), so Zenith's renderer is applied last and wins. When `use_system_prompts` is true on a non-Linux system, Zenith leaves the native prompt alone. 0 hook lines. Rejected: a hook in `ui_prompt`; editing every caller.
- **D2. Default `use_system_prompts` to false** (1 line in `default.json`; owner §12 Q1), so Save/Don't Save, quit and delete prompts become Zenith dialogs. The setting stays as the escape hatch; upstream already supports false (the Linux path).
- **D3. Prompt content is plain text**, like the native alert: `message` → title, `detail` → message. Rejected: ui_prompt's Markdown.
- **D4. Answer order and keys.** Buttons right-aligned in reverse order, so `answers[0]` (the default, as on NSAlert) is rightmost and primary. Each click emits the button's *original* index. Tab order follows the visual order left to right and wraps. Enter on the dialog root answers 0; Enter or Space on a focused button answers that button. Esc and cmd-. answer the first `PromptButton::Cancel(_)`, otherwise the first answer labelled "Cancel" (as `ui_prompt.rs:70-74`), otherwise nothing. Esc must never pick a destructive answer. Focus returns to the previous element after any answer (upstream `PromptHandle::with_view`, `prompts.rs:41-52`).
- **D5. Toasts: restyle the frame, keep upstream's behaviour** (owner §12 Q2 (a)). `.elevation_3(cx)` becomes a call through a `ZenithToastChrome` global in two places (MessageNotification :1240, LanguageServerPrompt :353). The primary button gets a default style through one more line (:1108). Auto-hide, suppress, copy, more-info and the secondary menu stay upstream's. Without the global, the look is exactly upstream's. UI-18 D2.4 (`workspace.rs:7236` card hook) is dropped. Rejected: re-rendering MessageNotification in the fork (~230 duplicated lines).
- **D6. Toast width stays the upstream 448 px column** (owner §12 Q3).
- **D7. `MessageNotification::zenith(title, message, icon, color, cx)`** in the appended block builds bold title + muted message with `new_from_builder` and sets `content_icon`. All Zenith notices use it; UI-18's `zenith_notify` fallback should reuse it.
- **D8. Two kit pieces, one frame language.** `AlertDialog` (board 14) for confirms and prompts; `DialogFrame` (board 53, exists) for form dialogs; `dialog_surface()` gives remaining fork modals the shared frame in one line each (owner §12 Q4). Their full board layouts stay with their own plans.
- **D9. Home crate: `zenith_look`** (already depends on `workspace`, `ui`, `theme`, `settings`, `markdown`; 55.2 added `zenith_ui` and `menu`, only `crates/zenith_look/Cargo.toml` and the lockfile). No new crate, no root `Cargo.toml` lines.

## 4. Design → code mapping

| Element | Building block | Token / key |
|---|---|---|
| Dialog frame | `AlertDialog` (new, `surface.rs`), copying the trust frame `modal.rs:92-100` | `c.background`, `c.border_variant`, `T::R_MODAL`, `T::shadow_popup()` |
| Tone tile + icon | `Tone::colors(theme)` `badge.rs:22`; icon from `alert_icon(tone)` | Info `IconName::Info`, Warn `Warning`, Error `XCircle`, Ok `Check`, Neutral/Agent `Info` |
| Buttons | `ZButton::primary/secondary(..).medium().key_hint("↵").tab_index(n).on_click(..)` (`modal.rs:445-459`) | kit |
| Checkbox row | `ZCheckbox`, as the trust `scope_row` (`modal.rs:338`) | kit |
| Scrim (prompts) | copy `ui_prompt.rs:158-179` (black 0.2, client-decoration insets) | |
| Toast frame | `ZenithToastChrome.frame` in `zenith_look/src/toasts.rs` | `T::R_CARD`, `T::shadow_popup()`, strip `Tone::mark` `badge.rs:36`, `T::R_HAIR` |

## 5. Build chunks

Gate preamble (every chunk):
```
export CARGO_INCREMENTAL=0 DEVELOPER_DIR=<look up Xcode path per machine> CARGO_TARGET_DIR=$PWD/target
df -h ~        # stop if less than 30 GiB free
cargo check -p zenith
```

Test harness (all chunks):
- Settings + themes: `let store = SettingsStore::test(cx); cx.set_global(store); theme_settings::init(theme::LoadThemes::All(Box::new(assets::Assets)), cx);` (as `zenith_ui/src/theme_tests.rs:5-11`). Window/workspace setup from the trust tests' `open()` (`zenith_trust/src/modal.rs:476`).
- Themes: `LIGHT = "One Light"` (switch to `"Zenith Light"` once it is bundled), `DARK = "Zenith Dark"`. Switch with `SettingsStore::update_user_settings` + `theme_settings::set_theme` (*verify* signatures), then `run_until_parked`.
- Sizes: `const REAL_SIZES = [(1000., 700.), (1400., 900.), (1000., 420.)]` and `cx.simulate_resize(size(px(w), px(h)))` (pattern `zenith_welcome.rs:966-968`). Measure with `VisualTestContext::debug_bounds(selector)` (`gpui/src/app/test_context.rs:1045`).
- Colour checks go through small pure fns (`alert_colors`, `toast_colors`) that take `&Theme`; each colour test runs both themes and asserts the two results differ.
- Keys: send a `KeyUpEvent` after `simulate_keystrokes` (`modal.rs:758`). Every test below is written first and must fail on HEAD (the type or fn does not exist, or the hook is missing).

### 55.1 Kit `AlertDialog`, `alert_icon`, `dialog_surface`, `ZButton::track_focus`
- Files: `crates/zenith_ui/src/surface.rs` (before `mod tests`), `crates/zenith_ui/src/button.rs`, `crates/zenith_ui/src/zenith_ui.rs` (re-export next to `DialogFrame` :34).
- `pub fn alert_icon(tone: Tone) -> IconName` (§4).
- `pub struct AlertColors { tile_bg, icon, bg, border, message }` + `pub fn alert_colors(tone, theme: &Theme) -> AlertColors` (from `Tone::colors` and `theme.colors()` only).
- `AlertDialog { id, tone, icon: Option<IconName>, title, message: Option<SharedString>, focus: FocusHandle, body: Vec<AnyElement>, footer: Vec<AnyElement> }` with `new(id, tone, title, &FocusHandle)`, `icon`, `message`, `footer`, `impl ParentElement` (rows between message and footer).
- `RenderOnce`: root copies `DialogFrame`'s root (`surface.rs:116-130`: `.id`, `.key_context(DIALOG_CONTEXT)`, `.track_focus`, `.tab_group()`, FocusNext/Previous), plus `.role(Role::AlertDialog)`, `.aria_label(title)`, `.aria_description(message)`, `.debug_selector("zenith-alert-dialog")`, width `dialog_width`, max height window minus 32 with the message `overflow_y_scroll`, and the §1 frame (footer starts with `div().flex_1()`, as `modal.rs:443`). Wrap in `motion::dialog_in`.
- `ZButton::track_focus(mut self, handle: &FocusHandle) -> Self` (needed by 55.6 to keep its default-focus test green).
- `AlertDialog::scroll_handle(&ScrollHandle)` (added by 55.2): tracks the scrolling message region so a host can scroll a long message from the keyboard.
- `pub fn dialog_surface<E: Styled>(el: E, cx: &App) -> E` (bg, R_MODAL, border_variant, shadow_popup).

| Test | Input | Expected |
|---|---|---|
| `test_alert_icon_per_tone` | Info, Warn, Error, Ok, Neutral | `Info`, `Warning`, `XCircle`, `Check`, `Info` |
| `test_alert_colors_follow_theme` | `Tone::Warn` under LIGHT, then DARK | `bg == theme.colors().background`, `tile_bg == theme.status().warning_background`, `border == colors().border_variant` in each; LIGHT.bg != DARK.bg |
| `test_alert_dialog_size_at_real_windows` | probe dialog with a 3-line message, each of REAL_SIZES × {LIGHT, DARK} | `debug_bounds("zenith-alert-dialog")` width == 440.0, fully inside the window, height ≤ h − 32 |
| `test_alert_dialog_long_message_fits_1000x420` | 60-line message at 1000×420 | dialog height ≤ 388; footer button `debug_bounds` inside the window |
| `test_alert_dialog_tab_wraps` | copy `test_dialog_tab_wraps` (`surface.rs:500`) | focus wraps last → first |
| `test_zbutton_track_focus` | `ZButton::primary(..).track_focus(&h)`, focus `h`, Enter | the button's `on_click` ran once |

- Gate: `cargo nextest run -p zenith_ui`, `cargo clippy -p zenith_ui --tests -- -D warnings`. Reviewers: code-reviewer, accessibility-engineer.

### 55.2 Zenith prompt renderer (T2)
- Files: NEW `crates/zenith_look/src/dialogs.rs`; `zenith_look.rs` (`mod dialogs;` + `dialogs::init(cx)` in `init` :47), `Cargo.toml` (+`menu`; dev-dep `ui_prompt`).
- `init`: `apply(cx); cx.observe_global::<SettingsStore>(apply).detach();`. `apply`: if `!(use_system_prompts && !linux)`, `cx.set_prompt_builder(zenith_prompt)`; otherwise do nothing (ui_prompt already reset it).
- `zenith_prompt(level, message, detail, actions, handle, window, cx) -> RenderablePromptHandle`, shaped like `ui_prompt.rs:31-54` (ends `handle.with_view(view, window, cx)`, which focuses the view and restores focus after the answer).
- `ZenithPrompt { level, title, detail, labels, cancel: Option<usize>, focus }`; labels from `PromptButton::Ok|Cancel|Other` (`platform.rs:3058`); `EventEmitter<PromptResponse>` + `Focusable` returning `focus` (`ui_prompt.rs:208-214`). The view root does NOT `track_focus(focus)`; `AlertDialog` does (`surface.rs:21` rule).
- `pub(crate) fn cancel_index(actions) -> Option<usize>` per D4.
- Render: tone from level (Info→Info, Warning→Warn, Critical→Error); `AlertDialog` with `.message(detail)`; footer `for ix in (0..n).rev()`: primary for 0 (`↵`), else secondary; `.medium().tab_index((n-1-ix) as isize)`; click emits `PromptResponse(ix)`. Scrim from `ui_prompt.rs:158-179` with `.occlude()`. Action element: `.key_context("Prompt")`, `.debug_selector("zenith-prompt")`, `menu::Confirm` → 0, `menu::Cancel` → `cancel` if Some. Keymap `assets/keymaps/zenith.json`: `cmd-.` → `menu::Cancel` in `Prompt`.
- Built behaviour beyond the table (owner and reviewer additions, 2026-12-04):
  - Up/Down/Home/End (`menu::SelectPrevious/Next/First/Last`) scroll a long detail; Tab order is unchanged. Left/Right move focus between the buttons (`zenith.json` binds `zenith_ui::FocusPreviousControl/NextControl` in `Prompt`); h and l are unbound there (base keymap `Prompt` block, `unbind`).
  - Each button has its own `FocusHandle` (`ZButton::track_focus`). The "↵" hint is drawn on the default button only while no other button has focus, because Enter answers the focused button. Its space is always reserved (`ZButton::key_hint_hidden`: transparent, same width, never announced), so Tab never changes a button's width or moves the row (owner feedback 2026-12-05).
  - Focus returns to what had it before the FIRST prompt: a replacing prompt inherits the saved handle from `FocusToRestore` (per window), restored with `window.defer` after the answer.
  - On `use_system_prompts: true` (macOS) the builder is reset, not left alone (idempotent; matches `ui_prompt`).
- T2 risks this chunk must cover (§8): Enter vs focused button, Esc never destructive, focus return, a11y role/label, second prompt, long detail at 1000×420, background window.

| Test | Setup / keys | Expected (literal) |
|---|---|---|
| `test_cancel_index` | `[Ok("Save"), Other("Don't Save"), Cancel("Cancel")]`; `[Other("Overwrite"), Other("Keep")]`; `[Other("Cancel")]` | `Some(2)`; `None`; `Some(0)` |
| `test_prompt_uses_zenith_renderer` | `use_system_prompts:false`, `window.prompt(Warning, "Save changes?", Some("x.php"), [Save, Don't Save, Cancel])` | `debug_bounds("zenith-prompt")` is Some |
| `test_enter_answers_default` | Enter | receiver = 0 |
| `test_escape_answers_cancel` | Esc | 2 |
| `test_cmd_period_answers_cancel` | cmd-. | 2 |
| `test_escape_without_cancel_does_nothing` | `[Overwrite, Keep]`, Esc | receiver still pending, prompt still shown |
| `test_escape_on_destructive_button_answers_cancel` | Tab, Tab (focus "Don't Save"), Esc | 2 (never 1) |
| `test_tab_order_maps_original_index` | Tab,Space; Tab,Tab,Space; Tab,Tab,Tab,Space | 2; 1; 0 |
| `test_enter_on_focused_button_answers_that_button` | Tab,Tab (focus "Don't Save"), Enter | 1 |
| `test_focus_returns_after_answer` | focus an editor, prompt, Esc | editor handle `is_focused` == true |
| `test_prompt_a11y` (built as `test_prompt_alert_parts`, see below) | prompt shown | title "Save changes?" and detail "x.php" are the `AlertDialog` label and description (the role is set in `surface.rs`; the tree itself cannot be read in tests) |
| `test_second_prompt_replaces_first_without_panic` | prompt A, then prompt B in the same window | A's receiver = `Err(Canceled)`, B shown, no panic |
| `test_prompt_size_at_real_windows` | REAL_SIZES × {LIGHT, DARK}, 40-line detail | dialog width 440, height ≤ h − 32, all 3 buttons 28 px high and inside the window |
| `test_prompt_colors_follow_theme` | Warning prompt, LIGHT then DARK | `alert_colors(Warn, theme)` used; LIGHT.bg != DARK.bg |
| `test_renderer_survives_settings_change` | change any setting | next prompt is still `zenith-prompt` |
| `test_system_prompts_true_keeps_default_builder` (macOS cfg) | `use_system_prompts:true` | no `zenith-prompt` element; `has_active_prompt()` false |
| `test_prompt_alert_parts` | `alert_parts("Save changes?", Some("x.php"))`; `Some("")` detail | `("Save changes?", Some("x.php"))`; detail `None` (these reach `AlertDialog` as its label and description) |
| `test_long_detail_scrolls_from_the_keyboard` | 60-line detail at 1000×420: down, up, end, home | offset `-line height`, 0, `-max`, 0 |
| `test_default_button_is_rightmost` | `[Save, Don't Save, Cancel]` | button x: Cancel < Don't Save < Save |
| `test_buttons_do_not_move_when_focus_moves` | Tab ×4 and Shift-Tab; `button_bounds` before and after each | every button's origin and size unchanged (replaces `test_enter_hint_shows_only_while_enter_answers_default`, which asserted the shift) |
| `test_message_only_prompt_is_compact_and_wraps` | prompt with a short and with an 80-character message, no detail | width 440, short dialog ≤ 120 px high, 14 px title (< 24 px line), long title wraps and keeps the buttons inside the dialog |
| `test_arrows_move_focus_and_do_not_scroll` | 60-line detail: right, right, l, left, end, h, home, right, space | scroll offset 0 after `l`, `-max` after `h`; answer 1 |
| `test_second_prompt_replaces_first_without_panic` (extended) | an editor focused before prompt A | after B is answered the editor has focus |

- Not testable: GPUI has no accessor for the accessibility tree in tests (`debug_tree_json` is `pub(crate)`). The `Role::AlertDialog`, label and description wiring lives in `AlertDialog` (55.1, `surface.rs`); 55.2 only checks (`test_prompt_alert_parts`) that the title and detail are what is passed in. The rest is a manual VoiceOver check. No fake test stands in for it.
- `test_prompt_colors_follow_theme` reads the tone the prompt's own render gave the dialog (`rendered_tone`, test only), then the theme colours for it.

- Manual (rendered app, both themes): close a dirty tab while the window is in the background (dock quit) – the window comes forward and the dialog shows; VoiceOver reads title + detail.
- Gate: `cargo nextest run -p zenith_look`, clippy. Reviewers: Opus (data-loss path, T2 R1 full diff, R2 fix diff, cap 3), accessibility-engineer.

### 55.3 Default to Zenith prompts (upstream line 1/4; owner §12 Q1)
- `assets/settings/default.json:317`: `"use_system_prompts": true,` → `false,`.

| Test | Expected |
|---|---|
| `test_default_settings_use_zenith_prompts` (`zenith_look`, default settings, no override) at 1000×700 in LIGHT and DARK | `window.prompt(..)` shows `zenith-prompt`; fails on HEAD (native/default builder) |

- Gate: `cargo nextest run -p workspace -p ui_prompt -p zenith_look -p settings` and `cargo nextest run -p zed` (red = STOP and report). Reviewer: code-reviewer.

### 55.4 Toast chrome (upstream lines 2-4/4 + block; owner §12 Q2 (a))
- Appended block at the end of `notifications.rs` (after `mod tests` at :1776 is fine; keep it outside `simple_message_notification`):
  ```rust
  // ---- Zenith (UI-55): toast chrome. Set by `zenith_look`; without it upstream's look stays. ----
  pub struct ZenithToastChrome {
      pub frame: fn(gpui::Stateful<gpui::Div>, Option<Color>, &App) -> gpui::Stateful<gpui::Div>,
      pub primary_button: ButtonStyle,
  }
  impl gpui::Global for ZenithToastChrome {}
  pub(crate) fn zenith_toast_frame(el: gpui::Stateful<gpui::Div>, tone: Option<Color>, cx: &App) -> gpui::Stateful<gpui::Div> {
      match cx.try_global::<ZenithToastChrome>() { Some(c) => (c.frame)(el, tone, cx), None => el.elevation_3(cx) }
  }
  pub(crate) fn zenith_primary_style(style: Option<ButtonStyle>, cx: &App) -> Option<ButtonStyle> {
      style.or_else(|| cx.try_global::<ZenithToastChrome>().map(|c| c.primary_button))
  }
  impl simple_message_notification::MessageNotification {
      /// Zenith toast body: tone icon, bold title, muted message.
      pub fn zenith(title: impl Into<SharedString>, message: Option<SharedString>, icon: IconName, color: Color, cx: &mut App) -> Self {
          let title = title.into();
          Self::new_from_builder(cx, move |_, _| v_flex().gap_1()
              .child(Label::new(title.clone()).weight(FontWeight::SEMIBOLD))
              .when_some(message.clone(), |d, m| d.child(Label::new(m).size(LabelSize::Small).color(Color::Muted)))
              .into_any_element())
          .content_icon(icon, color)
      }
  }
  ```
- Hook lines (each ends `// Zenith UI-55`): `:1240` MessageNotification `.elevation_3(cx)` → `.map(|this| super::zenith_toast_frame(this, self.content_icon_color, cx))`; `:353` LanguageServerPrompt → `.map(|this| zenith_lsp_frame(this, Some(color), cx))` (`zenith_lsp_frame` = the chrome frame, then `.p_0()`, because the prompt's inner column has its own `p_3`); `:1108` primary `.when_some(self.button_style, ..)` → `.map(|b| super::zenith_primary(b, self.button_style, cx))` (`zenith_primary` applies `zenith_primary_style`; one line so rustfmt does not wrap the hook).
- `zenith_look/src/toasts.rs`: `init` sets `ZenithToastChrome { frame, primary_button: ButtonStyle::Outlined }`; `frame` = `relative()`, bg, R_CARD, border_variant, shadow_popup, padding 10 10 10 12 + absolute 3 px strip (`debug_selector("zenith-toast-strip")`, left 0, top/bottom 8 from the border's inner edge, R_HAIR, `tone_of(color).mark`). `tone_of`: Error→Error, Warning→Warn, Success→Ok, else Info. `pub(crate) fn toast_colors(color: Option<Color>, theme) -> (bg, border, strip)`.

| Test | Setup | Expected |
|---|---|---|
| `test_primary_style_none_without_chrome` (workspace block) | no global | `zenith_primary_style(None, cx) == None` |
| `test_primary_style_outlined_with_chrome` | global set | `Some(ButtonStyle::Outlined)`; explicit `Some(Filled)` stays `Filled` |
| `test_tone_of` | Error, Warning, Success, Muted, None | Error, Warn, Ok, Info, Info |
| `test_toast_has_strip` (fails without hook :1240) | `show_notification(MessageNotification::zenith("Set up WordPress tools?", ..))` | `debug_bounds("zenith-toast-strip")` width 3.0, x = card x + 1, top = card top + 9, bottom = card bottom − 9 (8 px from the inner edge of the 1 px border) |
| `test_lsp_prompt_has_strip` (fails without hook :353) | a `LanguageServerPrompt` Warning | strip present |
| `test_lsp_prompt_keeps_upstream_padding` (fails without `.p_0()` in `zenith_lsp_frame`) | the same prompt under a bare `elevation_3` chrome, then under the real chrome | card height and width equal (a doubled padding adds 20 px) |
| `test_toast_size_at_real_windows` | REAL_SIZES × {LIGHT, DARK} | card width 448.0 (column `w_112`), right edge = window w − 12, bottom ≤ h − 12, inside the window |
| `test_toast_colors_follow_theme` | `toast_colors(Some(Color::Warning), theme)` LIGHT, DARK | bg == `colors().background`, border == `border_variant`, strip == `status().warning`; LIGHT.bg != DARK.bg |

- The primary-button hook (:1108) has no automated test: a button's style cannot be read from a rendered element. Only `zenith_primary_style` is tested; the hook is covered by the manual check in §7 (WordPress banner: "Install" outlined).
- Gate: `cargo nextest run -p workspace notifications -p zenith_look`, clippy, `git diff --numstat develop -- crates/workspace` (3 changed lines + the block). Two commits (hooks; toasts.rs). Reviewer: code-reviewer (hook budget).

### 55.5 Zenith notices use `MessageNotification::zenith`
- Sites (`grep -rn "MessageNotification::new" crates/zenith_*` at HEAD): `zenith_php_tools.rs` :1220 (install banner) and :1335 (`notice()` helper, 8 callers); `zenith_inspections.rs` :1025 (failures), :1051 (`notify_once`), :1132 (`notify`, 7 callers); `zenith_menus.rs:161` (restart notice); `zenith_about/src/check.rs` :714 and :767. Exclude `php_tools/src/toasts.rs` and `phpantom.rs` (already `new_from_builder`). WordPress banner: title `"Set up {name}?"`, message = current text without the label, `IconName::Download`, `Color::Accent`. Failures `XCircle`/`Error`; done `Check`/`Success`; progress/other `Info`/`Accent`. Keep every `NotificationId`.
- Appended block adds `fn zenith_announcement(title, message, color)`: gives `MessageNotification::zenith` a role (Error → Alert, else Status) and `aria_label` "{title} {first line of message}" (". " separator unless the title ends in `.`, `?` or `!`; empty message → title only). `zenith_inspections` gets `ui.workspace = true`.

| Test | Expected |
|---|---|
| `test_install_banner_text` | pure `banner_text(profile, needs_composer)`: titles `"Set up WordPress tools?"`, `"Set up Laravel tools?"`, `"Set up PHP tools?"`; message names the tools, mentions Composer only when `needs_composer` |
| `test_notice_icon_follows_tone` | `notice_icon`: Error → XCircle, Success → Check, Warning → Warning, else Info |
| `test_inspection_failure_parts` | `failure_parts(["a","b"])` == `("PHP inspections failed", "a\nb")` |
| `test_zenith_toast_announcement` (workspace) | Error → `Alert`, else `Status`; label "{title}. {first line of message}" (no extra full stop after `.?!`; empty message → title) |
| `test_install_banner_shows` at 1000×700 | `show_install_banner` → `has_notification(InstallBanner id)` (strip covered by 55.4 `test_toast_has_strip`) |
| touched crates' existing `has_notification` tests | green |

### 55.6 Open Project dialog on `AlertDialog` (owner §12 Q4 applies to the rest)
- `crates/zenith_welcome/src/open_choice/dialog.rs:116-222`: the `ZenithOpenProject` key context is removed (Tab is `AlertDialog`'s `ZenithDialog`); a wrapper div keeps the `menu::Cancel` handler (:218; there is no Confirm handler: Enter presses the focused control) and drops its own `track_focus`, `elevation_3`, `rems(32)`. `AlertDialog::new("zenith-open-project", Tone::Info, "Open Project", &self.focus_handle).icon(IconName::Folder).wide().message(self.body())` (:163; 560 px); a muted note under the checkbox, "Attach adds the folder to this window's project tree." (:165-175); "Don't ask again" as `ZCheckbox` (keep id `zenith-open-remember-box` + aria label); footer Cancel, Attach, New Window, This Window (`ZButton::primary`, `↵`, `.track_focus(&self.default_focus)`), all `.medium()` (owner 2026-12-05), keeping the existing `debug_selector`s; tab order: box 1, Cancel 2, Attach 3, New Window 4, This Window 5.

| Test | Expected |
|---|---|
| existing `open_choice/tests.rs` (incl. :311-321 default focus) | green |
| `test_open_dialog_uses_alert_dialog` | `debug_bounds("zenith-alert-dialog")` Some |
| `test_open_dialog_at_real_windows` REAL_SIZES × {LIGHT, DARK} | width 560.0; `zenith-open-this` right of `zenith-open-cancel`; all buttons inside the window |

- Reviewers: code-reviewer, accessibility-engineer.
- Known limit (found in 55.2): `ModalLayer` places a non-centred modal 80 px down, so `AlertDialog`'s cap of viewport height minus 32 can push a long dialog's footer off the bottom of the window. The Open Project dialog is short; before a long dialog uses `AlertDialog` as a modal, cap it at viewport minus 112 there, or centre the modal. Prompts are not affected: they sit in a centred scrim.

### 55.7 Fork modal frames
- Replace `.elevation_3(cx)` with `.map(|d| zenith_ui::dialog_surface(d, cx))` at `zenith_deploy/src/dialog.rs:2701`, `zenith_php_tools/src/php_modal.rs:941`, `status_view.rs:332`, `zenith_refactor/src/editor_actions.rs:596`, `preview_modal.rs:194`, `zenith_scratches/src/zenith_scratches.rs:1236`, `zenith_templates/src/php_class.rs:577` (not `zenith_search/src/popup.rs:361`, a picker).

| Test | Expected |
|---|---|
| `test_dialog_surface_colors` (zenith_ui, LIGHT and DARK) | a probe `div().map(dialog_surface)` has bg == `colors().background`; LIGHT != DARK |
| `test_rename_scratch_frame_at_real_windows` (zenith_scratches) REAL_SIZES | modal bounds inside the window |
| touched crates' suites | green |

## 6. Upstream hooks

| File | Anchor | Change | Why not in a fork crate |
|---|---|---|---|
| `assets/settings/default.json:317` | `"use_system_prompts": true,` | `false` | The default lives there |
| `crates/workspace/src/notifications.rs:1240` | MessageNotification `.elevation_3(cx)` | `.map(zenith_toast_frame)` | Frame drawn inside upstream's render |
| same `:353` | LanguageServerPrompt `.elevation_3(cx)` | `.map(zenith_lsp_frame)` (chrome frame, then `.p_0()`: the prompt's inner column already has `p_3`) | Same |
| same `:1108` | primary `.when_some(self.button_style, ..)` | `.map(|b| super::zenith_primary(b, self.button_style, cx))` (one line) | Default button style is private to the render |
| same, end of file | appended block (~50 lines) | global, 2 fns, `MessageNotification::zenith`, tests | Needs crate-visible types |

Total at HEAD: `notifications.rs` has 5 hook lines (:353, :1108, :1240 for UI-55; :382, :1070 close-button `aria_label`, commit `0917177ee0`) and 2 appended blocks (:2138, :2234). UI-18 plans 3 more lines (= 8): record as a plan-13 sync cost. Original UI-55 budget: 4 lines + 1 block. UI-18 D2.4 (`workspace.rs:7236`) is dropped (owner §12 Q2).

## 7. Visual acceptance (rendered app, in LIGHT and DARK, at 1000×700 and 1000×420)
- [ ] Close a dirty tab: Zenith dialog, warning tile, title, detail, buttons right-aligned, "Save" primary with ↵ on the right. Esc and cmd-. = Cancel. Tab left to right and wraps. Focus ring on every button. Focus back in the editor after.
- [ ] `"use_system_prompts": true`: native alert.
- [ ] Open Project: 560 px, folder tile, checkbox row, Cancel / Attach / New Window / This Window (primary, focused).
- [ ] Rename Scratch, New PHP Class, Deployment: radius 12, border, dialog shadow.
- [ ] WordPress banner: icon, bold "Set up WordPress tools?", muted text, "Install" outlined, "Never" subtle, accent strip, pop shadow.
- [ ] A language server message: same frame and strip.
- [ ] VoiceOver on the dirty-tab dialog: reads "alert dialog", title, detail.

## 8. Risks
- Observer order not read in gpui; `test_renderer_survives_settings_change` pins it.
- **T2 (55.2): native → in-window.** Prompts move from native sheets to in-window overlays (upstream's Linux behaviour). Lost native behaviour: cmd-D "Don't Save" (not restored: label-matching keys is fragile; see §10 Q-a), the sheet in a background window. A prompt in a background window does not activate it: manual check in 55.2; if it stays hidden, `zenith_prompt` calls `window.activate_window()`.
- **T2: reverse button order.** A wrong index runs Discard/Delete. 55.2 tests cover Enter on root, Enter/Space on a focused button, Esc from a destructive button, Tab mapping.
- **T2: second prompt.** `build_custom_prompt` (`window.rs:7355`) replaces `window.prompt`; the first sender drops and its receiver errors. Callers that treat `Err` as anything but Cancel are upstream's Linux behaviour; pinned by `test_second_prompt_replaces_first_without_panic`.
- **T2: no window.** Every prompt goes through `Window::prompt`, so a prompt always has a window; file pickers stay native (`prompt_for_paths`). Nothing to build; recorded.
- **T2: focus.** `with_view` focuses the prompt and restores focus after an answer; a prompt dropped without an answer (window closed) does not restore, as upstream.
- LSP prompt strip scrolls with long content (cosmetic).
- **Known (55.5): toast buttons are not Tab-reachable.** Upstream `MessageNotification` has no focus handle, so Install, Never and the close X are mouse-only (the screen-reader role and name on the toast body are set, but nothing moves focus there).
- **Follow-up (55.5): live region.** The toast's `Alert`/`Status` role and name are read only when a screen reader reaches the toast; gpui has no `aria_live` (live-region) support, so nothing is spoken on arrival. Needs a lead-engineer plan-02 hook decision before anyone touches gpui.
- `notifications.rs` is a hot upstream file: re-check all hook lines (5 now, 8 with UI-18) on every sync (plan 13).
- A host that also `track_focus`es the handle AlertDialog tracks breaks focus (`surface.rs:21`).
- Light theme: no bundled `Zenith Light` at `0cc933bd5f`; tests use `One Light` until it lands.

## 9. Builder prompt
```
You are a Rust/GPUI implementer on Zenith (a Zed fork). Repo root (this clone); branch ui/00-design-tokens (main clone).
Follow project-docs/plan/ui/UI-55-dialogs-toasts.md, one chunk only, then stop and report.
Rules: upstream edits only those in §6, each line ending "// Zenith UI-55". New code in zenith_ui / zenith_look. Nothing user-visible says "Zed". Colours from cx.theme() or zenith_ui::tokens only; every visual test runs in a light and a dark theme at 1000x700, 1400x900, 1000x420. Write the chunk's test table first and show it failing. Never push, never delete or weaken a test. If an API in the plan does not compile, STOP and report.
Gates per §5, unpiped, report exit codes.
```

## 10. Open questions
- **Q-a. cmd-D for "Don't Save"** (native NSAlert has it)? Recommendation: no in v1; add later via a `PromptButton` role, not label matching.
- **Q-b. 55.2 dialog width:** keep 560 px for short prompts (board 14) or a narrower 440 px "alert" width? Recommendation: 560, one dialog width.
- **Answered 2026-12-03 (owner "go with your rec"):** Q-a no cmd-D in v1 (later via a `PromptButton` role); Q-b 560 px.
- **Owner feedback 2026-12-05 (running app, supersedes Q-b and the sizes above for `AlertDialog` and the prompt):** the prompt was too large. Title 14 px semibold (was 16), message 13 px muted, buttons `.medium()` 28 px (not `.large()`), width 440 px (board 53 `.modal`), tile 32 px. And on Tab the default button's "↵" hint vanished and shifted the whole button row: the hint's space is now always reserved. Open Project (55.6) and form dialogs keep 560.

## 11. Not verified / doc fixes
- Not verified: gpui observer call order (test pins it), `update_user_settings`/`theme_settings::set_theme` signatures, whether a prompt in a background window brings it forward.
- Doc fixes (other files, not in this commit): `ID-MAP.md` UI-55 row (boards 14, 53); UI-18 drop D2.4 and its `workspace.rs` line, `zenith_notify` uses `MessageNotification::zenith`; UI-01 `ToastCard` (strip in flow) differs from `g9.css:159-160` (absolute strip): fix or retire. `plan/ui/README.md` already lists UI-55.

## 12. Owner answers (2026-12-03)
Q1 yes (Zenith dialogs replace native alerts by default) → D2, 55.3 · Q2 yes, (a) 3 hook lines, drop UI-18 D2.4 → D5, 55.4, §6 · Q3 keep 448 px → D6, 55.4 width test · Q4 yes (frame now, layouts in their own plans) → D8, 55.7.
