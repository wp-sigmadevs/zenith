# UI-55: One dialog look, one toast look

| | |
|---|---|
| Boards | v3 `g1-shell/14-*` (trust dialog, built: `crates/zenith_trust/src/modal.rs`), v3 `g9-components/53-feedback-and-overlays.html` (`.toast`, `.modal`), `g9.css:147-162` |
| Feature plan | owner request 2026-12-03 ("all the modals need to be of similar modal"); relates to plan 36 / UI-18 |
| Depends on | UI-00, UI-01 (kit: `ZButton`, `ZCheckbox`, `Tone`, `DialogFrame`, tokens) |
| Tier | T1. Chunk 55.2 is T2 (it maps answers of destructive prompts: Discard, Delete, Don't Save) |
| Size | M, 7 chunks, about 12 builder-hours |
| Upstream lines | 4 (3 in `crates/workspace/src/notifications.rs`, 1 in `assets/settings/default.json`) + 1 appended block (about 50 lines) |
| Crates | `zenith_ui`, `zenith_look` (2 new files), `workspace` (hooks), call sites in `zenith_php_tools`, `zenith_welcome`, `zenith_deploy`, `zenith_refactor`, `zenith_scratches`, `zenith_templates` and others found by the 55.5 grep |

Written by lead-engineer (Opus) 2026-12-03, verified against code @ `cac8771f4e`. Open questions in §10 are not answered yet. `c.` = `cx.theme().colors()`, `T::` = `zenith_ui::tokens::`.

## 1. Target

- **Dialog (board 14 look):** width `dialog_width()` (560 px, clamped to the viewport minus 32), bg `c.background`, radius `T::R_MODAL` 12, 1 px `c.border_variant`, `T::shadow_dialog()`. Header: padding 22 24 6, gap 14, a 40 px tile (radius `T::R_ISLAND`, bg = tone background) with the tone icon, and the title in `T::FS_TITLE` (16) SEMIBOLD. Message: padding 10 24 4, `T::FS_BASE`, `c.text_muted`. Extra rows go under the message at px 24. Footer: margin-top 8, padding 18 24 20, gap 10, buttons right-aligned and `.large()`, the default button `ZButton::primary` with key hint "↵", the others `ZButton::secondary`.
- **Toast (board 53 `.toast`):** bg `c.background`, 1 px `c.border_variant`, radius `T::R_CARD` 8, `T::shadow_pop()`, padding 12. A 3 px strip at the left edge, 8 px from top and bottom, radius `T::R_HAIR`, coloured `Tone::mark`. Lead icon in the tone colour. Bold title, muted small message. The first action is a real button (secondary or outlined); the second is a ghost button (`g9 53` uses `btn sec` + `btn gho`).

## 2. Today (inventory)

| Surface | Where | Native / GPUI | Look today |
|---|---|---|---|
| Every `window.prompt` from upstream (save/close unsaved, quit, delete file) | `Window::prompt` `crates/gpui/src/window.rs:7317` | **Native NSAlert on macOS**: `"use_system_prompts": true` `assets/settings/default.json:312`; otherwise `ui_prompt` | Native, or ui_prompt's 320 px card with full-width stacked Outlined buttons (`crates/ui_prompt/src/ui_prompt.rs:111-180`) |
| Fork prompts | `zenith_agent_review/src/panel.rs:438,460,517`; `zenith_deploy/src/dialog.rs:858`, `panel.rs:877,1169,1370`; `zenith_php_tools/src/zenith_php_tools.rs:1364`, `php_modal.rs:350,367`; `zenith_todo/src/zenith_todo.rs:1473` | Same as above (native on macOS) | Same as above |
| Open Project dialog (owner screenshot) | `zenith_welcome/src/open_choice/dialog.rs:116-218` | GPUI `ModalView` | `elevation_3`, `Headline` Small, `rems(32)` width, `ui::Button` Outlined/Tinted, `ui::Checkbox`. Plain. |
| Trust dialog | `zenith_trust/src/modal.rs:28-126` | GPUI | Board 14. Reference look. Not touched. |
| Notification cards, incl. `show_toast` (`notifications.rs:167`) and the WordPress "Install/Never" banner (`zenith_php_tools.rs:1180-1206`) | `MessageNotification` render `crates/workspace/src/notifications.rs:1027-1257` | GPUI | Frame `.elevation_3(cx)` (:1238). Buttons use `button_style`, `None` by default (:1106, :1126), so they look like text. Plain title; no strip; icon only if `content_icon` was set. |
| Language server prompts | `LanguageServerPrompt` render `notifications.rs:329`, frame :353 | GPUI | Level icon + server name, upstream card |
| Notification stack | `render_notifications` `crates/workspace/src/workspace.rs:7219-7240` | GPUI | Column `w_112` (448 px), `right_3 bottom_3`, gap 8 |
| Undo/status toast | `ToastLayer` `toast_layer.rs:98` | GPUI | OUT here (UI-18 Q4) |
| Fork form modals | `zenith_deploy/src/dialog.rs:2701`, `zenith_php_tools/src/php_modal.rs:941`, `status_view.rs:332`, `zenith_refactor/src/editor_actions.rs:596`, `preview_modal.rs:194`, `zenith_scratches/src/zenith_scratches.rs:1236`, `zenith_templates/src/php_class.rs:577` | GPUI | `.elevation_3(cx)` upstream frame |
| File open/save panels | `App::prompt_for_paths` `crates/gpui/src/app.rs:2189` | Native | OUT: stay native |
| Kit | `DialogFrame` `crates/zenith_ui/src/surface.rs:23-137` (board 53, no user), `ToastCard` :261-372 (no user; strip in flow, no lead icon) | | |

## 3. Decisions

- **D1. Prompts: replace the renderer, not the callers.** `App::set_prompt_builder` (`app.rs:3259`) is public. `ui_prompt::init` (`main.rs:743`) calls it and re-applies it on every settings change (`ui_prompt.rs:13-27`). `zenith_look` registers the same kind of observer later (`zenith::init` at `main.rs:788`), so Zenith's renderer is applied last and wins. When `use_system_prompts` is true on a non-Linux system, Zenith leaves the native prompt alone. 0 hook lines. Rejected: a hook in `ui_prompt`; editing every caller.
- **D2. Default `use_system_prompts` to false** (1 line in `default.json`), so Save/Don't Save, quit and delete prompts become Zenith dialogs (§10 Q1). The setting stays as the escape hatch; upstream already supports false (the Linux path).
- **D3. Prompt content is plain text**, like the native alert: `message` → title, `detail` → message. Rejected: ui_prompt's Markdown.
- **D4. Answer order and keys.** Buttons right-aligned in reverse order, so `answers[0]` (the default, as on NSAlert) is rightmost and primary. Each click emits the button's *original* index. Tab order follows the visual order left to right. Enter answers 0. Esc answers the first `PromptButton::Cancel(_)`, otherwise the first answer labelled "Cancel" (as `ui_prompt.rs:70-74`), otherwise nothing. Esc must never pick a destructive answer.
- **D5. Toasts: restyle the frame, keep upstream's behaviour.** `.elevation_3(cx)` becomes a call through a `ZenithToastChrome` global in two places (MessageNotification :1238, LanguageServerPrompt :353). The primary button gets a default style through one more line (:1106). Auto-hide, suppress, copy, more-info and the secondary menu stay upstream's. Without the global, the look is exactly upstream's. Rejected: re-rendering MessageNotification in the fork (~230 duplicated lines).
- **D6. Toast width stays the upstream 448 px column** (board 53 also draws 440). 360 px would need a `workspace.rs` line (§10 Q3).
- **D7. `MessageNotification::zenith(title, message, icon, color, cx)`** in the appended block builds bold title + muted message with `new_from_builder` and sets `content_icon`. All Zenith notices use it; UI-18's `zenith_notify` fallback should reuse it.
- **D8. Two kit pieces, one frame language.** `AlertDialog` (board 14) for confirms and prompts; `DialogFrame` (board 53, exists) for form dialogs; `dialog_surface()` gives remaining fork modals the shared frame in one line each. Their full board layouts stay with their own plans.
- **D9. Home crate: `zenith_look`** (already depends on `workspace`, `zenith_ui`, `ui`, `theme`, `settings`, `markdown`; `crates/zenith_look/Cargo.toml:16-35`). No new crate, no root `Cargo.toml` lines.

## 4. Design → code mapping

| Element | Building block | Token / key |
|---|---|---|
| Dialog frame | `AlertDialog` (new, `surface.rs`), copying the trust frame `modal.rs:92-100` | `c.background`, `c.border_variant`, `T::R_MODAL`, `T::shadow_dialog()` |
| Tone tile + icon | `Tone::colors(theme)` `badge.rs:21`; icon from `alert_icon(tone)` | Info `IconName::Info`, Warn `Warning`, Error `XCircle`, Ok `Check`, Neutral/Agent `Info` |
| Buttons | `ZButton::primary/secondary(..).large().key_hint("↵").tab_index(n).on_click(..)` (`modal.rs:445-459`) | kit |
| Checkbox row | `ZCheckbox`, as the trust `scope_row` | kit |
| Scrim (prompts) | copy `ui_prompt.rs:158-179` (black 0.2, client-decoration insets) | |
| Toast frame | `ZenithToastChrome.frame` in `zenith_look/src/toasts.rs` | `T::R_CARD`, `T::shadow_pop()`, strip `Tone::mark` `badge.rs:36`, `T::R_HAIR` |

## 5. Build chunks

Gate preamble (every chunk):
```
export CARGO_INCREMENTAL=0 DEVELOPER_DIR=/Applications/Xcode-27.2.0.app/Contents/Developer CARGO_TARGET_DIR=$PWD/target
df -h ~        # stop if less than 30 GiB free
cargo check -p zenith
```
Tests: `let store = SettingsStore::test(cx); cx.set_global(store);`; window/theme setup from the trust modal tests' `open()` helper (`crates/zenith_trust/src/modal.rs:476`); send a `KeyUpEvent` after `simulate_keystrokes`.

### 55.1 Kit `AlertDialog`, `alert_icon`, `dialog_surface`
- Files: `crates/zenith_ui/src/surface.rs` (before `mod tests`), `crates/zenith_ui/src/zenith_ui.rs` (re-export).
- `pub fn alert_icon(tone: Tone) -> IconName` (§4).
- `AlertDialog { id, tone, icon: Option<IconName>, title, message: Option<SharedString>, focus: FocusHandle, body: Vec<AnyElement>, footer: Vec<AnyElement> }` with `new(id, tone, title, &FocusHandle)`, `icon`, `message`, `footer`, `impl ParentElement` (rows between message and footer).
- `RenderOnce`: root copies `DialogFrame`'s root (`surface.rs:116-130`: `.id`, `.key_context(DIALOG_CONTEXT)`, `.track_focus`, `.tab_group()`, FocusNext/Previous), plus `.role(Role::AlertDialog)`, `.aria_label(title)`, `.aria_description(message)`, `.debug_selector("zenith-alert-dialog")`, and the §1 frame (footer starts with `div().flex_1()`, as `modal.rs:443`). Wrap in `motion::dialog_in`.
- `pub fn dialog_surface<E: Styled>(el: E, cx: &App) -> E` (bg, R_MODAL, border_variant, shadow_dialog).
- Tests: `test_alert_icon_per_tone`; `test_alert_dialog_tab_wraps` (copy `test_dialog_tab_wraps` `surface.rs:500`).
- Gate: `cargo nextest run -p zenith_ui`, `cargo clippy -p zenith_ui --tests -- -D warnings`. Reviewers: code-reviewer, accessibility-engineer.

### 55.2 Zenith prompt renderer (T2)
- Files: NEW `crates/zenith_look/src/dialogs.rs`; `zenith_look` lib (`mod dialogs; dialogs::init(cx)`), `Cargo.toml` (+`menu`; dev-dep `ui_prompt`).
- `init`: `apply(cx); cx.observe_global::<SettingsStore>(apply).detach();`. `apply`: if `!(use_system_prompts && !linux)`, `cx.set_prompt_builder(zenith_prompt)`.
- `zenith_prompt(level, message, detail, actions, handle, window, cx) -> RenderablePromptHandle`, shaped like `ui_prompt.rs:31-54`.
- `ZenithPrompt { level, title, detail, labels, cancel: Option<usize>, focus }`; labels from `PromptButton::Ok|Cancel|Other` (`platform.rs:3058`); `EventEmitter<PromptResponse>` + `Focusable` (`ui_prompt.rs:208-214`).
- `pub(crate) fn cancel_index(actions) -> Option<usize>` per D4.
- Render: tone from level (Info→Info, Warning→Warn, Critical→Error); `AlertDialog` with `.message(detail)`; footer `for ix in (0..n).rev()`: primary for 0 (`↵`), else secondary; `.large().tab_index((n-1-ix) as isize)`; click emits `PromptResponse(ix)`. Scrim from `ui_prompt.rs:158-179`. Action element: `.key_context("Prompt")`, `.debug_selector("zenith-prompt")`, `menu::Confirm` → 0, `menu::Cancel` → `cancel` if Some.
- Tests (bind enter/escape in `Prompt`, kit Tab bindings as `modal.rs:496-500`): `test_cancel_index` (`[Ok("Save"), Other("Don't Save"), Cancel("Cancel")]`→`Some(2)`; `[Other("Overwrite"), Other("Keep")]`→`None`; `[Other("Cancel")]`→`Some(0)`); `test_prompt_uses_zenith_renderer`; `test_enter_answers_default` (→0); `test_escape_answers_cancel` (→2); `test_escape_without_cancel_does_nothing`; `test_tab_order_maps_original_index` (Tab,Space→2; Tab,Tab,Space→1); `test_renderer_survives_settings_change`; macOS `test_system_prompts_true_stays_native`.
- Gate: `cargo nextest run -p zenith_look`, clippy. Reviewers: Opus (data-loss path), accessibility-engineer.

### 55.3 Default to Zenith prompts (upstream line 1/4)
- `assets/settings/default.json`: `"use_system_prompts": true,` → `false,`.
- Gate: `cargo nextest run -p workspace -p ui_prompt -p zenith_look -p settings` and `cargo nextest run -p zed` (red = STOP and report). Reviewer: code-reviewer.

### 55.4 Toast chrome (upstream lines 2-4/4 + block)
- Appended block at the end of `notifications.rs`:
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
  pub(crate) fn zenith_primary_button_style(style: Option<ButtonStyle>, cx: &App) -> Option<ButtonStyle> {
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
- Hook lines (each ends `// Zenith UI-55`): `:1238` MessageNotification `.elevation_3(cx)` → `.map(|this| super::zenith_toast_frame(this, self.content_icon_color, cx))`; `:353` LanguageServerPrompt → `.map(|this| zenith_toast_frame(this, Some(color), cx))`; `:1106` primary `.when_some(self.button_style, ..)` → `.when_some(super::zenith_primary_button_style(self.button_style, cx), |button, style| button.style(style))`.
- `zenith_look/src/toasts.rs`: `init` sets `ZenithToastChrome { frame, primary_button: ButtonStyle::Outlined }`; `frame` = bg, R_CARD, border_variant, shadow_pop + absolute 3 px strip (`debug_selector("zenith-toast-strip")`, left 0, top/bottom 8, R_HAIR, `tone_of(color).mark`). `tone_of`: Error→Error, Warning→Warn, Success→Ok, else Info.
- Tests: block `test_primary_style_none_without_chrome`, `test_primary_style_outlined_with_chrome`; `zenith_look` `test_toast_has_strip` (fails without hook 1), `test_tone_of`.
- Gate: `cargo nextest run -p workspace notifications -p zenith_look`, clippy, `git diff --numstat develop -- crates/workspace`. Two commits (hooks; toasts.rs). Reviewer: code-reviewer (hook budget).

### 55.5 Zenith notices use `MessageNotification::zenith`
- Every `grep -rn "MessageNotification::new" crates/zenith_*` hit (known: `zenith_php_tools.rs:1180`). WordPress banner: title `"Set up {name}?"`, message = current text without the label, `IconName::Download`, `Color::Accent`. Failures `XCircle`/`Error`; done `Check`/`Success`.
- Test: `test_install_banner_has_title` (pure `banner_title(Profile)` == `"Set up WordPress tools?"` + notification id present).

### 55.6 Open Project dialog on `AlertDialog`
- `crates/zenith_welcome/src/open_choice/dialog.rs:116-218`: root keeps `.key_context("ZenithOpenProject")` + Confirm/Cancel handlers and drops its own `track_focus`. `AlertDialog::new("zenith-open-project", Tone::Info, "Open Project", &focus).icon(IconName::Folder).message(body)`; "Don't ask again" as `ZCheckbox` (keep id `zenith-open-remember-box` + aria label); footer Cancel, Attach, New Window, This Window (primary, `↵`), all `.large()`.
- Tests: existing open_choice tests green; `test_open_dialog_uses_alert_dialog`. Reviewers: code-reviewer, accessibility-engineer.

### 55.7 Fork modal frames
- Replace `.elevation_3(cx)` with `.map(|d| zenith_ui::dialog_surface(d, cx))` at `zenith_deploy/src/dialog.rs:2701`, `zenith_php_tools/src/php_modal.rs:941`, `status_view.rs:332`, `zenith_refactor/src/editor_actions.rs:596`, `preview_modal.rs:194`, `zenith_scratches/src/zenith_scratches.rs:1236`, `zenith_templates/src/php_class.rs:577` (not `zenith_search/src/popup.rs`, a picker).
- Tests: touched crates' suites green.

## 6. Upstream hooks

| File | Anchor | Change | Why not in a fork crate |
|---|---|---|---|
| `assets/settings/default.json:312` | `"use_system_prompts": true,` | `false` | The default lives there |
| `crates/workspace/src/notifications.rs:1238` | MessageNotification `.elevation_3(cx)` | `.map(zenith_toast_frame)` | Frame drawn inside upstream's render |
| same `:353` | LanguageServerPrompt `.elevation_3(cx)` | `.map(zenith_toast_frame)` | Same |
| same `:1106` | primary `.when_some(self.button_style, ..)` | `zenith_primary_button_style` | Default button style is private to the render |
| same, end of file | appended block (~50 lines) | global, 2 fns, `MessageNotification::zenith`, tests | Needs crate-visible types |

Total 4/5 lines + 1 block. If UI-18 is built as written, drop its D2.4 (`workspace.rs` card hook): this chrome covers the stack.

## 7. Visual acceptance
- [ ] Close a dirty tab: Zenith dialog, warning tile, title, detail, buttons right-aligned, "Save" primary with ↵ on the right. Esc = Cancel. Tab left to right and wraps. Focus ring on every button.
- [ ] `"use_system_prompts": true`: native alert.
- [ ] Open Project: 560 px, folder tile, checkbox row, Cancel / Attach / New Window / This Window (primary).
- [ ] Rename Scratch, New PHP Class, Deployment: radius 12, border, dialog shadow.
- [ ] WordPress banner: icon, bold "Set up WordPress tools?", muted text, "Install" outlined, "Never" ghost, accent strip, pop shadow.
- [ ] A language server message: same frame and strip.

## 8. Risks
- Observer order not verified; `test_renderer_survives_settings_change` pins it.
- Prompts move from native sheets to in-window overlays (upstream's Linux behaviour). A second prompt in the same window is upstream's `unreachable!` (`window.rs:7329`), as today.
- Reverse button order: a wrong index runs Discard/Delete. 55.2 tests cover Enter, Esc, Tab+Space.
- LSP prompt strip scrolls with long content (cosmetic).
- `notifications.rs` is a hot upstream file: re-check the 3 lines on every sync (plan 13).
- A host that also `track_focus`es the handle AlertDialog tracks breaks focus (`surface.rs:19-21`).

## 9. Builder prompt
```
You are a Rust/GPUI implementer on Zenith (a Zed fork). Repo /Users/radiustheme/GithubRepos/zenith; branch ui/00-design-tokens (main clone).
Follow project-docs/plan/ui/UI-55-dialogs-toasts.md, one chunk only, then stop and report.
Rules: upstream edits only those in §6, each line ending "// Zenith UI-55". New code in zenith_ui / zenith_look. Nothing user-visible says "Zed". Colours from cx.theme() or zenith_ui::tokens. Never push, never delete or weaken a test. If an API in the plan does not compile, STOP and report.
Gates per §5, unpiped, report exit codes.
```

## 10. Open questions
1. **Replace native macOS alerts** (unsaved changes, quit, delete) with Zenith dialogs by defaulting `use_system_prompts` to false? Recommendation: yes; users can set it back.
2. **Hook scope in `workspace`:** (a) 3 lines: every toast incl. LSP/upstream gets the chrome and a real primary button; (b) 1 line, frame only; (c) 0 lines, only Zenith notices change. Recommendation: (a), and drop UI-18 D2.4.
3. **Toast width:** keep 448 px or 360 px (+1 `workspace.rs` line)? Recommendation: keep 448.
4. **Modals owned by other plans** (Deploy, PHP, Refactor, New PHP Class, Rename): frame now (55.7), board layouts later in their own plans? Recommendation: yes.

## 11. Not verified / doc fixes
- Not verified: observer call order, `PromptHandle::with_view`, `Button` default style Subtle, `VisualTestContext::debug_bounds`, `IconName::Download`/`Folder`, the `zenith_look` lib file name.
- Doc fixes: `plan/ui/README.md` add UI-55; `ID-MAP.md` UI-55 row (boards 14, 53); UI-18 drop D2.4, `zenith_notify` uses `MessageNotification::zenith`; UI-01 `ToastCard` differs from `g9.css:159-162` (fix or retire).

## 12. Owner answers (2026-12-03)
Q1 yes (Zenith dialogs replace native alerts by default) · Q2 yes, (a) 3 hook lines, drop UI-18 D2.4 · Q3 keep 448 px · Q4 yes (frame now, layouts in their own plans).
