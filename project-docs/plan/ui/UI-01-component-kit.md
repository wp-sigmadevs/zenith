# UI-01 — Zenith component kit, motion and a11y primitives

| | |
|---|---|
| Boards | 52 controls and states, 53 feedback and overlays, 54 focus and keyboard, 55 narrow (dialog width); orig `claude-design/Components.dc.html`; `claude-design-v3/MOTION.md` |
| Feature plan | project-docs/plan/34-claude-design.md (look), project-docs/plan/15-zenith-core.md (`ui` row moves here, UI-00 D2) |
| Depends on | UI-00 chunk 0.1 (crate `zenith_ui` + `tokens`), UI-00 chunk 0.2 (theme keys `border.focused` = `--accent`, `error` = `--err-text`) |
| Tier | T1 (new UI library; keyboard and focus code ⇒ accessibility review on every chunk) |
| Size | L, 6 chunks, about 14 builder-hours |
| Upstream lines | 0 (all files are fork files: `crates/zenith_ui/**`, `crates/zenith/**`, `assets/keymaps/zenith.json`, one test stub in `crates/zenith_search`) |
| Crates | `zenith_ui` (modules `focus`, `motion`, `keycaps`, `button`, `badge`, `progress`, `choice`, `field`, `surface`); `zenith` umbrella (one `init` call); `zenith_search` (test stub only) |

Verified against the fork `~/GithubRepos/zed`, branch `develop` @ `e18075c028`. All `path:line` below are in that checkout. Every colour is named as UI-00 §4 names it: a theme key read from `cx.theme()`, or a `zenith_ui::tokens` constant.

## 1. Target (what the boards show)

- **52 controls and states.** 14 controls × 6 states (default, hover, focus, active, disabled, error): buttons primary / secondary / ghost / danger, text input, search input, checkbox, radio, toggle, dropdown, segmented (FTPS | FTP | SFTP), tab, pill, slider. Static rows: open dropdown menu, tooltip, keycaps, badges and counts, scrollbar, progress bar and spinner.
- **53 feedback and overlays.** Modal "Add deployment server" over a dimmed window: header 44 px, body, footer on `--bg-ring` with 32 px buttons. Toast stack (success, error with Retry, info with progress). Four banners (info, warn, error, ok). Inline validation (error, warn, ok). Three empty states. Skeleton rows. Unsaved-changes dialog. Destructive confirm (typed phrase; Cancel has default focus).
- **54 focus and keyboard.** Focus ring: `--accent #538af9`, 2 px, 1 px outside the control, radius = control radius + 1; inside scrollers and tab rows it is drawn inset (-2 px). Shown on keyboard focus only. Modals trap focus and give it back on close; Esc closes. 12-step window tab order (markers are design notes, owned by UI-02..UI-05). 32-row shortcut legend with macOS glyphs.
- **55 narrow.** At a 500 px window the dialog is window − 32 px wide, fields stack, "Test connection" becomes icon-only. At 900 px it is 560 px wide.
- **MOTION.md.** No motion on keyboard surfaces. Popover: opacity (+ scale .97) 120 ms ease-out, exit instant. Dialog: opacity (+ scale .98) 150 ms in, 100 ms out. Tooltip after 500 ms. Toast: slide in from bottom-right 200 ms. Spinner 0.75 s linear. Running dot: opacity .6 → 1 over 1.6 s. Buttons: colour change only. Reduce Motion: no movement or scale; keep the spinner.

Exact CSS per control (from `g9-components/g9.css`) is in §4.

## 2. Today (verified in code)

| Board element | Status | Upstream / fork code | Gap |
|---|---|---|---|
| Buttons | PARTIAL | `ui::Button` `crates/ui/src/components/button/button.rs:79`, styles `ButtonStyle` `button_like.rs:125` (Filled, Tinted, Outlined, Subtle, Transparent), sizes `ButtonSize` `button_like.rs:454-471` (Large 32, Medium 28, Default 22, Compact 18) | No solid-blue primary, no danger style, no 24 px size, radius 4 not 6 (`rounded_sm`, `gpui_macros/src/styles.rs:1228`), keyboard focus shows a hover fill, not a ring (`button_like.rs:839-846`). `ButtonLike` has no `Styled` impl, so it cannot be restyled from outside. |
| Text input | PARTIAL | `ui_input::InputField` `crates/ui_input/src/input_field.rs:21`, render `:140-226` | Fixed 32 px min height (`min_h_8`), `editor_background` fill, no halo, not restylable. |
| Checkbox | PARTIAL | `ui::Checkbox` `crates/ui/src/components/toggle.rs:43` | No `tab_index`, no role, no focus ring; 4 px box radius OK. |
| Radio | MISSING | none in `ui` (`choice_card.rs` uses `Role::RadioButton` for cards only) | new |
| Toggle | BUILT | `ui::Switch` `toggle.rs:338`: `Role::Switch`, `aria_toggled`, `tab_index`, focus border on a 1 px-padded 2 px wrapper (`toggle.rs:480-503`) | 32×20 vs board 30×18. With Zenith Dark `border.focused` = `--accent`, its ring already matches board 54. Use as is. |
| Dropdown + menu | PARTIAL | `ui::PopoverMenu` `popover_menu.rs:128` (trigger must be `IntoElement + Clickable + Toggleable`, `:12-14`), `ui::ContextMenu` `context_menu.rs:280` (`build` `:358`, `entry` `:609`, `toggleable_entry` `:699`, `separator` `:590`), `ui::DropdownMenu` `dropdown_menu.rs:22` | Trigger style differs (button look). Menu itself is fine: reuse. |
| Segmented | PARTIAL | `ui::ToggleButtonGroup` `button/toggle_button.rs:193` | Selected = tinted accent fill, not board's raised `--bg-window` chip. New. |
| Tab (dialog tab row) | PARTIAL | `ui::Tab` `tab.rs:33` (editor tab, 32 px, `Base32` `:83`); fork `zenith_deploy/src/dialog.rs` has its own tab row with `Role::Tab` | New `ZTab` for dialogs; editor tabs are UI-04. |
| Pill, badge, count, dot | PARTIAL | `ui::Chip` `chip.rs:14`, `ui::CountBadge` `count_badge.rs:9` (absolute, 9 px text), `ui::Indicator` `indicator.rs:13` | Sizes and tones differ. New, small. |
| Keycaps | PARTIAL | `ui::KeyBinding` `keybinding.rs:46` renders modifier icons and plain text, no keycap box (`:317`, `:535`) | New `KeyCap` / `KeyCaps`. |
| Tooltip | BUILT | `ui::Tooltip::text` `tooltip.rs:46`, delay `DEFAULT_TOOLTIP_SHOW_DELAY` 500 ms `crates/gpui/src/elements/div.rs:53` | Upstream look: `elevated_surface_background`, radius 8 (`tooltip.rs:208`, `styled_ext.rs:6-17`). Board: `--bg-ring`, radius 6. Accept (Risk R6). |
| Progress, spinner | PARTIAL | `ui::ProgressBar` `progress/progress_bar.rs:11` (8 px, no role); spinner via `Icon::with_rotate_animation(secs: u64)` `ui/src/traits/animation_ext.rs:10` (whole seconds only) | New 4 px bar with `Role::ProgressIndicator`; spinner at 750 ms needs `svg()` + `TimedTransformation` (`crates/gpui/src/elements/svg.rs:83,406`). |
| Skeleton | MISSING | none | new |
| Banner | PARTIAL | `ui::Banner` `banner.rs:22` (info at 50 % alpha, radius 4) | New `ZBanner`, board tones. |
| Toast | PARTIAL | `workspace::ToastLayer` `crates/workspace/src/toast_layer.rs:98` (bottom-centre, 10 s, hover pauses, `animate_in`) | Kit ships the visual card only; placement and timer belong to UI-18 (needs `workspace`, which the kit must not depend on). |
| Modal | PARTIAL | `workspace::ModalView` `crates/workspace/src/modal_layer.rs:49` (`fade_out_background` `:58`); layer restores the previous focus on close (`:161`, `:234`); `ui::Modal` `modal.rs:8` | New `DialogFrame` (44/body/footer layout, width rule, focus cycling). Hosts stay `ModalView`s. |
| Empty state | PARTIAL | `ui::ProjectEmptyState` `project_empty_state.rs:7` (project only) | New generic `EmptyState`. |
| Focus cycling in fork dialogs | BUILT, per crate | `zenith_php_tools/src/php_modal.rs:23-29` (actions), `:531-541` (`move_focus`), `:924-933` (`key_context`, `tab_group`, `on_action`); `assets/keymaps/zenith.json:74-107` (`ZenithPhpModal`, `DeploymentDialog`, `DeploymentDialog > Editor`) | Each dialog re-declares the same two actions. Kit owns one shared pair. | **(Superseded 2026-12-06: the PHP dialog is now `zenith_ui::AlertDialog::extra_wide()`; its own `ZenithPhpModal` key context, Tab handlers and keymap block were removed, Tab comes from the kit's `ZenithDialog` context.)**
| Enter on a focused control | BUILT (gpui) with a trap | `div.rs:3125-3175`: Enter / Space key-up on a focused element with `on_click` fires a click. But the base keymap binds `enter` → `menu::Confirm` with no context (`assets/keymaps/default-macos.json:21`), which also reaches the dialog. Fork fix: `zenith_deploy/src/dialog.rs:1535-1550` (`pressed`) | Kit controls handle `menu::Confirm` themselves. |
| Reduced motion | BUILT (setting) | `App::reduce_motion` `crates/gpui/src/app.rs:1436`; `with_animation` renders the end state (one-shot) or start state (repeating) when set (`animation.rs:88-95`); SVG timed rotation freezes too (`svg.rs:160-162`) | Free: kit animations go through `with_animation`. Spinner freezes (Risk R4). No macOS system flag read (UI-00 Q5). |

## 3. Decisions

- **D1. Home: `zenith_ui` (created in UI-00 0.1).** UI-01 adds `menu` and `ui_input` dependencies only. No `workspace`, `editor`, `project` or `settings` dependency (keeps it usable from any fork crate and from upstream crates that already depend on zenith crates). Rejected: `zenith_look` (optional feature, heavy deps), `zenith_core` (not built; plan 15 says extract on second use and this is the 4th+ copy of the focus pattern).
- **D2. Wrap, do not fork, upstream `ui`.** Reuse as is: `ui::Switch`, `ui::Tooltip`, `ui::PopoverMenu`, `ui::ContextMenu`, `ui::Icon`, `ui::Label`, `ui::Divider`, `ui::Scrollbar`. Build new only where upstream cannot be restyled from outside (`ButtonLike`, `InputField`, `Checkbox`) or does not exist (radio, segmented, keycap, skeleton). New names get a `Z` prefix only where they would clash with `ui::prelude` (`ZButton`, `ZCheckbox`, `ZRadio`, `ZTab`, `ZBanner`; prelude list `crates/ui/src/prelude.rs:26-35`).
- **D3. Focus ring = the upstream `Switch` pattern** (`toggle.rs:487-501`): the focusable outer element has `p(1px)` + a transparent 2 px border, and `focus_visible` turns the border `border_focused` (= `--accent` in Zenith Dark). This gives exactly board 54's ring: 2 px, 1 px outside, radius + 1. The kit adds a negative margin of 3 px so the ring takes no layout space (pattern `mb(px(-1.))` `crates/workspace/src/status_bar.rs:168`). Inside tab rows, segmented controls and lists: an **inset** 2 px ring (`BoxShadow::inset`, `crates/gpui/src/style.rs:389`), painted after the background. Rejected: a spread drop shadow, because GPUI paints drop shadows under the whole shape (`crates/gpui/src/window.rs:5006-5040`), which tints transparent controls.
- **D4. High contrast:** ring width 3 px when `tokens::is_high_contrast(cx)` (UI-00 D6).
- **D5. Keyboard contract for every kit control:** focusable via `tab_index` only when enabled; Space and Enter activate (gpui key-up click + an explicit `menu::Confirm` handler so the dialog's Enter does not also fire); a `Role` and an accessible label on every control; disabled = no `tab_index`, no handlers, opacity .4.
- **D6. Focus cycling: one shared pair of actions** `zenith_ui::FocusNextControl` / `FocusPreviousControl`, bound in `zenith.json` for context `ZenithDialog` and `ZenithDialog > Editor` (keymap ranks by context depth, so these beat the base `tab → menu::SelectNext`; fork-findings.md:139,241). `DialogFrame` sets the context, `tab_group`, and handles both actions with `focus::move_focus`. Existing dialogs keep their own actions until their UI plan moves them.
- **D7. `zenith_ui::init` is called from `zenith::init`.** Reason: zed loads `zenith.json` with `.unwrap()` (`crates/zed/src/zed.rs:2393-2401`); an unregistered action there panics at startup. `init` registers two global no-op fallbacks for the actions, which keeps the crate (and its action registrations) linked.
- **D8. Motion = opacity only, through `with_animation`.** GPUI has no scale transform for `div` (only `svg`/`img` `Transformation`), so board scale .97 / .98 is dropped; the fade keeps the timing. Reduce Motion is free (`animation.rs:88-95`). Dialog exit is instant: `ModalLayer` removes the view at once (`modal_layer.rs:234`); `DUR_DIALOG_OUT` stays unused (Risk R5).
- **D9. Toast: visual card only in the kit** (`ToastCard`). **Note 2026-12-03 (UI-55):** the board (`g9.css:159-160`) draws the tone strip absolutely positioned, not in flow; UI-55 55.4 owns the toast look and corrects this. Position (board: bottom-right), stacking, 6 s undo timer and hover pause belong to UI-18 on top of `workspace::ToastLayer`.
- **D10. Colour rules.** Text on status tints uses the theme's text-safe key: error text = `status().error` (= `--err-text`, UI-00 D5); marks (danger border, failed bar, count fill) = `status().error_border` (= `--err`). Primary blue is `tokens::PRIMARY`; hover is `tokens::PRIMARY_HOVER` (tokens.css wins over board 52's `brightness(1.15)`); active `tokens::PRIMARY_ACTIVE`.

## 4. Design → code mapping

Sizes: heights/widths/font sizes are `tokens::*` `Rems`; radii and borders `Pixels`. `T.` = `tokens::`, `c.` = `cx.theme().colors()`, `s.` = `cx.theme().status()`.

| Board control (g9.css) | Kit type | Height / radius / padding | Colours by state |
|---|---|---|---|
| `.btn.pri` | `ZButton::primary` | `T::H_BTN` 24 (`.large()` → `T::H_BTN_LG` 32), `T::R_CTL` 6, px 10, gap 6, icon 14 (`IconSize::Small`, `icon.rs:78`), label `T::FS_SMALL` 12 medium | bg+border `T::PRIMARY`, text `T::ON_PRIMARY`; hover `T::PRIMARY_HOVER`; active `T::PRIMARY_ACTIVE` |
| `.btn.sec` | `ZButton::secondary` | same | bg `c.background`, border `c.border_variant`, text `c.text`; hover border `c.text_placeholder` + bg `c.element_hover`; active bg `c.border` |
| `.btn.gho` | `ZButton::ghost` | same | transparent; hover `c.ghost_element_hover`; active `T::ACTIVE_GHOST` |
| `.btn.dan` | `ZButton::danger` | same | transparent, border `s.error_border`, icon `s.error_border`, text `c.text`; hover bg `s.error_background`; active `T::ACTIVE_DANGER` |
| `.btn` disabled / error / focus | `.disabled(true)` / `.error(true)` / keyboard | n/a | opacity .4 / border `s.error_border` / D3 ring |
| `.inp`, `.inp.search` | `TextField::new`, `TextField::search` | `T::H_INPUT` 26, `T::R_CTL`, px 8, text `T::FS_BASE` | bg `T::BG_FIELD`, border `c.border_variant`; hover border `c.text_placeholder`; focus border `c.border_focused` + halo 2 px `T::FOCUS_HALO`; error border `s.error_border`; placeholder `c.text_placeholder` |
| `.msg` | `InlineMessage` | text `T::FS_SMALL`, icon 12 | error `s.error`, warn `s.warning`, ok `s.success` |
| field label | `field(label, control)` | gap 4, label `T::FS_SMALL` | `c.text_muted` |
| `.box` | `ZCheckbox` | box 16, radius `T::R_KEY` 4 | off: border `c.text_placeholder`, bg `T::BG_FIELD`; on/mixed: bg+border `T::PRIMARY`, `IconName::Check`/`Dash` 12 `T::ON_PRIMARY` |
| radio | `ZRadio` | 16, round | off as checkbox; on: border `T::PRIMARY`, 8 px dot `T::PRIMARY` |
| `.tg` | `ui::Switch` + `SwitchColor::Custom(T::rgb(T::PRIMARY))` + `.tab_index(..)` | upstream 32×20 | upstream |
| `.dd` | `Select` (trigger) in `ui::PopoverMenu`, menu `ui::ContextMenu` | `T::H_INPUT`, min width 150, `T::R_CTL`, `IconName::ChevronDown` | as `.inp` |
| `.seg` | `Segmented` | container pad 2, gap 2, radius 8 (`T::R_CARD`), bg `c.border`, 1 px `c.border_variant`; items 22 high, px 10, radius `T::R_CTL`, `T::FS_SMALL` medium | item `c.text_muted`; on: bg `c.background`, text `c.text`, 1 px `c.border_variant`; focus inset ring |
| `.tab` (dialog) | `ZTab` | `T::H_TAB` 36, px 14, `T::FS_BASE`, 2 px bottom border | `c.text_muted`; hover bg `c.element_hover`; on: text `c.text`, bg `c.tab_active_background`, underline `c.icon_accent`; error text `s.error`; focus inset ring |
| `.pill` | `Pill` | `T::H_PILL` 20, px 8, `T::R_PILL`, `T::FS_PILL` 11 medium | bg `s.hint_background`; on: bg `c.element_selected`, 1 px `c.icon_accent`; error: bg `s.error_background`, 1 px `s.error_border` |
| `.bdg` | `Badge` + `Tone` | 18, px 6, `T::R_BADGE` 5, `T::FS_CAPS` 11 semibold | Ok `s.success_background`/`s.success`; Error `s.error_background`/`s.error`; Warn `s.warning_background`/`s.warning`; Info `s.info_background`/`c.text_accent`; Agent `T::AGENT_BG`/`T::AGENT`; Neutral `s.hint_background`/`c.text_muted` |
| `.cnt` | `Count` | min 16, radius 8, `T::FS_CAPS` bold, px 4 | bg `s.error_border`, text `c.border`; `.accent()`: `T::PRIMARY` / `T::ON_PRIMARY` |
| status dot | `StatusDot` | 8 round | tone colour; `.running()` pulse .6↔1 |
| `.kc` | `KeyCap`, `KeyCaps` | 18 (`.large()` 22 with 2 px bottom border), min w 18, px 6, `T::R_KEY` 4, `T::FS_CAPS` medium | bg `c.background`, border `c.border_variant`, text `c.text_muted` |
| `.tip` | `ui::Tooltip::text` | upstream | upstream (R6) |
| `.pb` | `Progress` | 4 high, radius 2 | track `s.hint_background`; fill `T::PRIMARY`; `Tone::Ok` `s.success`; `Tone::Error` `s.error_border`; indeterminate 35 % sliding |
| spinner | `Spinner` | 14 default | `IconName::LoadCircle`, `c.icon_accent`, 750 ms |
| skeleton | `Skeleton` | caller sizes, radius `T::R_HAIR` 2 | `s.hint_background`, pulse 1.4 s |
| `.bn` | `ZBanner` | min 36, pad 8 12, `T::R_CARD` 8, 1 px | Info `s.info_background`/`s.info_border`/icon `c.icon_accent`; Warn `s.warning_background`/`s.warning_border`/`s.warning`; Error `s.error_background`/`s.error_border`/`s.error`; Ok `s.success_background`/`s.success`/`s.success` |
| toast | `ToastCard` | width 360, pad 10 10 10 12, `T::R_CARD`, 3 px left bar radius 2 | bg `c.background`, 1 px `c.border_variant`, `T::shadow_popup()`, bar = tone colour |
| empty state | `EmptyState` | tile 40, radius `T::R_ISLAND` 10, icon 22; title `T::FS_BASE` semibold; text `T::FS_SMALL`, max w 240 | tile `T::BG_FIELD`; text `c.text_muted` |
| `.modal` | `DialogFrame` | width min(`T::W_DIALOG` 560, viewport − 32); radius `T::R_MODAL` 12; header 44 (pad 0 12 0 18, `T::FS_HEAD` semibold); body pad 6 18 16, gap 12; footer pad 12 18, gap 8, buttons `.large()` | bg `c.background`, 1 px `c.border_variant`, `T::shadow_popup()`; footer bg `c.border`, top border `c.border_variant` |
| focus ring | `FocusRingExt::focus_ring(radius, cx)` / `focus_ring_inset(cx)` | 2 px (3 px HC), 1 px gap | `c.border_focused` |
| motion | `motion::pop_in`, `dialog_in`, `toast_in`, `pulse` | n/a | n/a |

## 5. Build chunks

Gate preamble for every chunk (exact):
```
export CARGO_INCREMENTAL=0 DEVELOPER_DIR=/Applications/Xcode-27.2.0.app/Contents/Developer CARGO_TARGET_DIR=/Users/radiustheme/GithubRepos/zed/target
df -h ~        # stop if less than 30 GiB free
cargo check -p zenith
cargo nextest run -p zenith_ui          # plus extra crates named in the chunk
cargo clippy -p zenith_ui --tests -- -D warnings
```
Fork rule: README.md must start with the `> [!IMPORTANT]` review line (fork `CLAUDE.md` hard rule); add it if missing, never remove it. Each chunk adds its modules to `crates/zenith_ui/src/zenith_ui.rs` as `pub mod x;` plus a `pub use` line listed in the chunk.

Rules for every chunk: any inner element that uses `group_active` or `active` must be stateful (`.id((self.id.clone(), "visual"))`, as in chunk 1.2). `Role` and `Toggled` come from `gpui` (`gpui.rs:115`); `aria_toggled` takes `Toggled`, `aria_numeric_value` takes `f64`. Key-up matters: Space clicks need a `KeyUpEvent` after `simulate_keystrokes` in tests.

Shared test init (put in `crates/zenith_ui/src/test_support.rs`, `#[cfg(test)]`; pattern from `crates/zenith_welcome/src/zenith_welcome.rs:136-144`):
```rust
use gpui::{KeyBinding, TestAppContext};
use settings::SettingsStore;

pub(crate) fn init(cx: &mut TestAppContext) {
    cx.update(|cx| {
        let store = SettingsStore::test(cx); // separate line: avoids a double borrow of cx
        cx.set_global(store);
        theme_settings::init(theme::LoadThemes::All(Box::new(assets::Assets)), cx);
        editor::init(cx); // installs ui_input::ERASED_EDITOR_FACTORY (editor.rs:364,421)
        crate::init(cx);
        cx.bind_keys([
            KeyBinding::new("enter", menu::Confirm, None),
            KeyBinding::new("tab", crate::FocusNextControl, Some("ZenithDialog")),
            KeyBinding::new("shift-tab", crate::FocusPreviousControl, Some("ZenithDialog")),
        ]);
    });
}
```
APIs: `App::bind_keys` `crates/gpui/src/app.rs:2889`; `KeyBinding::new(keys, action, context)` `crates/gpui/src/keymap/binding.rs:35`; `VisualTestContext::simulate_keystrokes` `crates/gpui/src/app/test_context.rs:938`; `TestAppContext::add_window_view` `:366`.

### Chunk 1.1: focus, motion, keycaps, init

- Goal: the shared primitives every control uses, the keymap block, and the startup link.
- Files: EDIT `crates/zenith_ui/Cargo.toml`, `crates/zenith_ui/src/zenith_ui.rs`; NEW `crates/zenith_ui/src/focus.rs`, `motion.rs`, `keycaps.rs`, `test_support.rs`; EDIT `assets/keymaps/zenith.json` (append 2 blocks), `crates/zenith/Cargo.toml` (+1 dep line), `crates/zenith/src/zenith.rs` (+1 line), `crates/zenith_search/src/zenith_search.rs` (test stub, +3 lines).
- Steps:
  1. `crates/zenith_ui/Cargo.toml` `[dependencies]` add `menu.workspace = true` and `ui_input.workspace = true`; `[dev-dependencies]` add `editor = { workspace = true, features = ["test-support"] }`.
  2. `zenith_ui.rs`:
     ```rust
     pub mod focus;
     pub mod keycaps;
     pub mod motion;
     pub mod tokens;
     #[cfg(test)]
     mod test_support;
     #[cfg(test)]
     mod theme_tests;

     pub use focus::{DIALOG_CONTEXT, FocusNextControl, FocusPreviousControl, FocusRingExt, move_focus};
     pub use keycaps::{KeyCap, KeyCaps};

     /// Called from `zenith::init`. zed.rs:2393-2401 unwraps `zenith.json`, which binds this
     /// crate's actions; these global fallbacks keep the crate linked so the actions exist.
     pub fn init(cx: &mut gpui::App) {
         cx.on_action(|_: &FocusNextControl, _| {});
         cx.on_action(|_: &FocusPreviousControl, _| {});
     }
     ```
     (`App::on_action` `crates/gpui/src/app.rs:2908`.)
  3. `focus.rs`:
     ```rust
     use gpui::{App, FocusHandle, InteractiveElement, Pixels, Styled, Window, px};
     use theme::ActiveTheme as _;
     use crate::tokens;

     gpui::actions!(
         zenith_ui,
         [
             /// Moves focus to the next control of a Zenith dialog (Tab).
             FocusNextControl,
             /// Moves focus to the previous control of a Zenith dialog (Shift-Tab).
             FocusPreviousControl
         ]
     );

     /// Key context of `DialogFrame`; `assets/keymaps/zenith.json` binds Tab and Shift-Tab in it.
     pub const DIALOG_CONTEXT: &str = "ZenithDialog";

     /// Tab / Shift-Tab inside `container`; a step that leaves it wraps to the first control
     /// (forward) or the last one (backward). Copied from zenith_deploy/src/dialog.rs:1511-1532
     /// (php_modal.rs:531-541 wraps Shift-Tab to the first control: do not copy that one).
     pub fn move_focus(container: &FocusHandle, forward: bool, window: &mut Window, cx: &mut App) {
         if forward { window.focus_next(cx) } else { window.focus_prev(cx) }
         if container.contains_focused(window, cx) {
             return;
         }
         container.focus(window, cx);
         window.focus_next(cx);
         if !forward {
             // shortcut: walks forward to the last control; a dialog has far fewer than 256.
             for _ in 0..256 {
                 window.focus_next(cx);
                 if !container.contains_focused(window, cx) {
                     window.focus_prev(cx);
                     break;
                 }
             }
         }
     }

     pub trait FocusRingExt: InteractiveElement + Styled + Sized {
         /// Board 54 ring: 2 px (3 px high contrast), 1 px outside, radius + 1. Takes no layout
         /// space. Call on the focusable outer element; draw the control in a child.
         fn focus_ring(self, radius: Pixels, cx: &App) -> Self {
             let w = if tokens::is_high_contrast(cx) { 3. } else { 2. };
             let colors = cx.theme().colors();
             let accent = colors.border_focused;
             let this = self
                 .p(px(1.))
                 .m(px(-(1. + w)))
                 .rounded(radius + px(1. + w))
                 .border_color(colors.border_transparent);
             let this = if w > 2. { this.border_3() } else { this.border_2() };
             this.focus_visible(move |s| s.border_color(accent))
         }
         /// Inset ring for tabs, segmented items and rows (board 54: "inset -2 px").
         fn focus_ring_inset(self, cx: &App) -> Self {
             let w = tokens::focus_ring_width(cx);
             let accent = cx.theme().colors().border_focused;
             self.focus_visible(move |s| {
                 s.shadow(vec![gpui::BoxShadow::new(px(0.), px(0.), accent).spread_radius(w).inset()])
             })
         }
     }
     impl<E: InteractiveElement + Styled> FocusRingExt for E {}
     ```
     APIs: `focus_visible` `div.rs:1342`; `Window::focus_next/focus_prev` `window.rs:2807,2818`; `FocusHandle::contains_focused` `window.rs:517`, `focus` `:614`; `.shadow(Vec<BoxShadow>)` `gpui_macros/src/styles.rs:390`; `BoxShadow::spread_radius` / `inset` `style.rs:383,389`; `border_transparent` `crates/theme/src/styles/colors.rs:25` (used at `toggle.rs:492`); `border_2`/`border_3` `gpui_macros/src/styles.rs:1342,1347`.
  4. `motion.rs`:
     ```rust
     use gpui::{Animation, AnimationElement, AnimationExt as _, ElementId, IntoElement, Styled, px, pulsating_between};
     use std::time::Duration;
     use crate::tokens;

     /// g9.css skeleton period; not in tokens.css.
     pub const SKELETON_PERIOD: Duration = Duration::from_millis(1400);

     /// Mouse-opened popover / hover card fade (MOTION.md; scale dropped, UI-01 D8).
     /// Never use on keyboard-opened surfaces.
     pub fn pop_in<E: IntoElement + Styled + 'static>(el: E, id: impl Into<ElementId>) -> AnimationElement<E> {
         el.with_animation(id, Animation::new(tokens::DUR_POP).with_easing(tokens::ease_out()), |el, t| el.opacity(t))
     }
     /// Dialog fade-in, 150 ms. Exit is instant (ModalLayer drops the view).
     pub fn dialog_in<E: IntoElement + Styled + 'static>(el: E, id: impl Into<ElementId>) -> AnimationElement<E> {
         el.with_animation(id, Animation::new(tokens::DUR_DIALOG_IN).with_easing(tokens::ease_out()), |el, t| el.opacity(t))
     }
     /// Toast: fade + rise 8 px into place, 200 ms. The element must be `relative()`.
     pub fn toast_in<E: IntoElement + Styled + 'static>(el: E, id: impl Into<ElementId>) -> AnimationElement<E> {
         el.with_animation(id, Animation::new(tokens::DUR_TOAST).with_easing(tokens::ease_out()), |el, t| {
             el.opacity(t).top(px(8. * (1. - t)))
         })
     }
     /// Running dot / skeleton: opacity breathing between `min` and 1.
     pub fn pulse<E: IntoElement + Styled + 'static>(el: E, id: impl Into<ElementId>, period: Duration, min: f32) -> AnimationElement<E> {
         el.with_animation(id, Animation::new(period).repeat().with_easing(pulsating_between(min, 1.)), |el, t| el.opacity(t))
     }
     ```
     APIs: `Animation::new` `animation.rs:36`, `.repeat()` `:48`, `.with_easing` `:64`, `AnimationExt::with_animation` `:98` (impl for all `IntoElement` `:172`), `pulsating_between` `:590` (re-exported `:10`).
  5. `keycaps.rs`: a pure function plus two elements.
     ```rust
     use gpui::{Action, FontWeight, KeybindingKeystroke, SharedString, Window};
     use ui::prelude::*;
     use crate::tokens;

     /// macOS glyphs in Apple order ⌃ ⌥ ⇧ ⌘, then the key (board 54 legend).
     pub fn keystroke_glyphs(k: &KeybindingKeystroke) -> Vec<SharedString> {
         let m = k.modifiers();
         let mut out: Vec<SharedString> = Vec::new();
         if m.function { out.push("fn".into()) }
         if m.control { out.push("⌃".into()) }
         if m.alt { out.push("⌥".into()) }
         if m.shift { out.push("⇧".into()) }
         if m.platform { out.push("⌘".into()) }
         out.push(key_glyph(k.key()));
         out
     }
     pub fn key_glyph(key: &str) -> SharedString {
         match key {
             "enter" => "↩".into(), "escape" => "esc".into(), "tab" => "⇥".into(),
             "backspace" => "⌫".into(), "delete" => "⌦".into(), "space" => "Space".into(),
             "up" => "↑".into(), "down" => "↓".into(), "left" => "←".into(), "right" => "→".into(),
             "pageup" => "⇞".into(), "pagedown" => "⇟".into(), "home" => "↖".into(), "end" => "↘".into(),
             k if k.chars().count() == 1 => k.to_uppercase().into(),
             k if k.starts_with('f') && k[1..].parse::<u8>().is_ok() => k.to_uppercase().into(),
             k => k.to_string().into(),
         }
     }

     #[derive(IntoElement)]
     pub struct KeyCap { key: SharedString, large: bool }
     impl KeyCap {
         pub fn new(key: impl Into<SharedString>) -> Self { Self { key: key.into(), large: false } }
         pub fn large(mut self) -> Self { self.large = true; self }
     }
     impl RenderOnce for KeyCap {
         fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
             let c = cx.theme().colors();
             h_flex().justify_center()
                 .h(if self.large { rems(22. / 16.) } else { rems(18. / 16.) })
                 .min_w(rems(18. / 16.)).px(px(6.)).rounded(tokens::R_KEY)
                 .border_1().border_color(c.border_variant)
                 .when(self.large, |d| d.border_b_2())
                 .bg(c.background)
                 .child(Label::new(self.key).size(LabelSize::Custom(tokens::FS_CAPS)).weight(FontWeight::MEDIUM).color(Color::Muted))
         }
     }

     /// One keycap per glyph of a binding.
     #[derive(IntoElement)]
     pub struct KeyCaps { keys: Vec<SharedString>, large: bool }
     impl KeyCaps {
         pub fn new(keys: Vec<SharedString>) -> Self { Self { keys, large: false } }
         pub fn large(mut self) -> Self { self.large = true; self }
         /// The action's highest-precedence binding in the focused context (first chord only).
         pub fn for_action(action: &dyn Action, window: &Window) -> Option<Self> {
             let binding = window.highest_precedence_binding_for_action(action)?;
             let first = binding.keystrokes().first()?;
             Some(Self::new(keystroke_glyphs(first)))
         }
     }
     impl RenderOnce for KeyCaps {
         fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
             h_flex().gap(px(2.)).children(self.keys.into_iter().map(|k| {
                 let cap = KeyCap::new(k);
                 if self.large { cap.large() } else { cap }
             }))
         }
     }
     ```
     APIs: `Window::highest_precedence_binding_for_action` `window.rs:7415`; `KeyBinding::keystrokes` `keymap/binding.rs:127`; `KeybindingKeystroke::modifiers` `platform/keystroke.rs:359`, `::key` `:375`; `Modifiers` fields `:492-512`. Note `ui::KeyBinding` shows ⌘ before ⇧ (`keybinding.rs:461-487`); the kit follows Apple order. Check `KeybindingKeystroke` is exported at the gpui root (`crates/gpui/src/gpui.rs` re-exports `platform::*`); if `use gpui::KeybindingKeystroke` does not compile, stop and report.
  6. `assets/keymaps/zenith.json`: append after the last block (before the closing `]`):
     ```json
     {
       // Every zenith_ui DialogFrame. Tab / Shift-Tab move between its controls; the base keymap's
       // context-less "tab" (menu::SelectNext) would step a list instead (fork-findings.md:241).
       "context": "ZenithDialog",
       "bindings": {
         "tab": "zenith_ui::FocusNextControl",
         "shift-tab": "zenith_ui::FocusPreviousControl"
       }
     },
     {
       // The same keys inside a dialog's text fields, so a multi-line editor leaves with Tab.
       "context": "ZenithDialog > Editor",
       "bindings": {
         "tab": "zenith_ui::FocusNextControl",
         "shift-tab": "zenith_ui::FocusPreviousControl"
       }
     }
     ```
  7. `crates/zenith/Cargo.toml` `[dependencies]`: after `zenith_title_bar.workspace = true` (line 78) add `zenith_ui.workspace = true` (not optional, not behind a feature). `crates/zenith/src/zenith.rs` `init` (line 28): after `zenith_title_bar::init(cx);` (line 30) add `zenith_ui::init(cx);`.
  8. `crates/zenith_search/src/zenith_search.rs` test module, next to the other stubs (after `mod zenith_local_history { ... }`, about line 4442): add
     ```rust
     mod zenith_ui {
         gpui::actions!(zenith_ui, [FocusNextControl, FocusPreviousControl]);
     }
     ```
     (fork-findings.md:76. Delete this stub the day `zenith_search` depends on `zenith_ui`.)
- Tests (`focus.rs`, `motion.rs`, `keycaps.rs` `#[cfg(test)] mod tests`):
  ```rust
  // keycaps.rs
  #[test]
  fn test_glyphs_follow_apple_order() {
      let k = gpui::KeybindingKeystroke::from_keystroke(gpui::Keystroke::parse("cmd-shift-f").unwrap());
      assert_eq!(keystroke_glyphs(&k), vec![SharedString::from("⇧"), "⌘".into(), "F".into()]);
      let k = gpui::KeybindingKeystroke::from_keystroke(gpui::Keystroke::parse("ctrl-alt-enter").unwrap());
      assert_eq!(keystroke_glyphs(&k), vec![SharedString::from("⌃"), "⌥".into(), "↩".into()]);
  }
  #[test]
  fn test_key_glyph_names() {
      assert_eq!(key_glyph("escape"), SharedString::from("esc"));
      assert_eq!(key_glyph("f12"), SharedString::from("F12"));
      assert_eq!(key_glyph("pagedown"), SharedString::from("⇟"));
      assert_eq!(key_glyph("k"), SharedString::from("K"));
  }
  ```
  (`KeybindingKeystroke::from_keystroke` `crates/gpui/src/platform/keystroke.rs:331`, used at `crates/keymap_editor/src/keymap_editor.rs:4155`; `Keystroke::parse` same file; both exported at the gpui root via `gpui.rs:139` → `platform.rs:84`.)
  ```rust
  // focus.rs: Tab cycles inside a ZenithDialog and wraps.
  #[gpui::test]
  fn test_tab_wraps_inside_dialog_context(cx: &mut gpui::TestAppContext) {
      crate::test_support::init(cx);
      // Probe view: a container (key_context DIALOG_CONTEXT, tab_group, track_focus, on_action
      // FocusNext/Prev → move_focus) with three children `div().track_focus(&h[i]).tab_index(i)`,
      // plus a focusable sibling OUTSIDE the container: `div().track_focus(&outside).tab_index(0)`
      // (without it the window order already wraps and the test cannot fail).
      // Focus child 2, simulate "tab" → h[0].is_focused; simulate "shift-tab" → h[2].is_focused;
      // outside.is_focused is false after each step.
  }
  ```
  Write the probe view in the test (about 35 lines); every later probe (chunks 1.5, 1.6) also gets the outside sibling; assert with `FocusHandle::is_focused` (`window.rs:511`); child pattern from the gpui test at `div.rs:5690`.
  `motion.rs` gets no test of its own: its functions are one `with_animation` call each, and reduce motion is covered by gpui's tests in `animation.rs`.
- Extra gate: `cargo nextest run -p zenith_ui -p zenith_search -p zenith_deploy -p zenith_wordpress -p zenith_laravel -p zenith_welcome -p zenith_local_history -p zenith_php_tools` (all tests that load `zenith.json`: `zenith_local_history/src/history_view_tests.rs:78`, `zenith_php_tools/src/php_modal.rs:1548`, `zenith_search.rs:1920`, `zenith_deploy/src/dialog.rs:4132`, `panel.rs:5479`, `wp_hooks_panel.rs:886`, `laravel_panel.rs:980`, `zenith_welcome/src/open_choice/tests.rs:294`). Then the owner runs the app once (`cargo run`): it must start (D7).
- Commit: `feat(zenith_ui): focus ring, dialog focus cycling, motion helpers and keycaps`
- Done when: tests pass; app starts; Tab in any existing fork dialog behaves as before.
- Reviewers: `code-reviewer`, `accessibility-engineer`.

### Chunk 1.2: `ZButton`

- Goal: the board 52 button in four variants, two sizes, icon-only, with ring and Enter handling.
- Files: NEW `crates/zenith_ui/src/button.rs`; EDIT `zenith_ui.rs` (`pub mod button; pub use button::{ZButton, ZButtonVariant};`).
- Steps: write exactly this API (bodies follow §4 colours):
  ```rust
  use gpui::{ClickEvent, ElementId, FontWeight, Role, SharedString};
  use std::rc::Rc;
  use ui::{Tooltip, prelude::*};
  use crate::{FocusRingExt as _, tokens};

  #[derive(Clone, Copy, Debug, PartialEq, Eq)]
  pub enum ZButtonVariant { Primary, Secondary, Ghost, Danger }

  type OnClick = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

  #[derive(IntoElement)]
  pub struct ZButton {
      id: ElementId,
      label: SharedString,
      variant: ZButtonVariant,
      large: bool,
      icon: Option<IconName>,
      icon_only: bool,
      key_hint: Option<SharedString>,
      disabled: bool,
      error: bool,
      tab_index: isize,
      on_click: Option<OnClick>,
  }

  impl ZButton {
      pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>, variant: ZButtonVariant) -> Self;
      pub fn primary(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self;
      pub fn secondary(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self;
      pub fn ghost(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self;
      pub fn danger(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self;
      /// Icon only; `label` becomes the accessible name and the tooltip (board 55 "Test connection").
      pub fn icon_only(id: impl Into<ElementId>, icon: IconName, label: impl Into<SharedString>, variant: ZButtonVariant) -> Self;
      pub fn large(self) -> Self;                       // T::H_BTN_LG 32 (dialog footers)
      pub fn icon(self, icon: IconName) -> Self;        // leading icon
      pub fn key_hint(self, keys: impl Into<SharedString>) -> Self; // e.g. "⌘↩", trailing
      pub fn disabled(self, disabled: bool) -> Self;
      pub fn error(self, error: bool) -> Self;
      pub fn tab_index(self, index: isize) -> Self;     // default 0
      pub fn on_click(self, f: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self;
  }
  ```
  Render structure:
  ```rust
  impl RenderOnce for ZButton {
      fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
          let group: SharedString = format!("zbtn-{:?}", self.id).into();
          let ButtonColours { bg, border, hover_bg, hover_border, active_bg, fg, icon: icon_fg } =
              colours(self.variant, cx.theme()); // §4 table
          let height = if self.large { tokens::H_BTN_LG } else { tokens::H_BTN };
          // group_active needs a stateful element (StatefulInteractiveElement, div.rs:1353,1617).
          let visual = h_flex()
              .id((self.id.clone(), "visual"))
              .h(height).px(px(10.)).gap(px(6.)).rounded(tokens::R_CTL).border_1()
              .bg(bg).border_color(if self.error { cx.theme().status().error_border } else { border })
              .when(!self.disabled, |d| d
                  .group_hover(group.clone(), move |s| s.bg(hover_bg).border_color(hover_border))
                  .group_active(group.clone(), move |s| s.bg(active_bg)))
              .when(self.icon_only, |d| d.w(height).px_0().justify_center())
              .when_some(self.icon, |d, i| d.child(Icon::new(i).size(IconSize::Small).color(Color::Custom(icon_fg))))
              .when(!self.icon_only, |d| d.child(Label::new(self.label.clone())
                  .size(LabelSize::Custom(tokens::FS_SMALL)).weight(FontWeight::MEDIUM).color(Color::Custom(fg))))
              .when_some(self.key_hint.clone(), |d, k| d.child(/* KBD_ON_PRIMARY_BG chip on primary, else Label muted */ Label::new(k).size(LabelSize::Custom(tokens::FS_CAPS)).color(Color::Custom(fg))));
          let on_click = self.on_click.clone();
          div()
              .id(self.id)
              .group(group)
              .role(Role::Button)
              .aria_label(self.label.clone())
              .when(self.disabled, |d| d.opacity(0.4))
              .when(!self.disabled, |d| d
                  .tab_index(self.tab_index)
                  .focus_ring(tokens::R_CTL, cx)
                  .cursor_pointer()
                  .when_some(on_click.clone(), |d, f| d.on_click(move |e, w, cx| f(e, w, cx)))
                  // Enter also dispatches the base keymap's menu::Confirm (default-macos.json:21);
                  // handle it here so the dialog behind does not confirm too (zenith_deploy dialog.rs:1535).
                  .when_some(on_click, |d, f| d.on_action(move |_: &menu::Confirm, w, cx| f(&ClickEvent::default(), w, cx))))
              .when(self.icon_only, |d| d.tooltip(Tooltip::text(self.label.clone())))
              .child(visual)
      }
  }
  ```
  APIs: `group` `div.rs:797`, `group_hover` `:876`, `group_active` `:1617` (stateful only: hence the inner `.id((id, "visual"))`, `ElementId` from a tuple `window.rs:8392`), `on_click` `:1637`, `role` `:1357`, `aria_label` `:1379`, `tooltip` `:1729`, `ClickEvent: Default` `crates/gpui/src/interactive.rs:299`, `Color::Custom` `crates/ui/src/styles/color.rs:37`, `LabelSize::Custom` `label/label_like.rs:18`.
- Tests (`button.rs`), each in a window built with `cx.add_window_view` and a `Rc<Cell<usize>>` click counter:
  1. `test_enter_on_focused_button_clicks_once`: focus the button (`window.focus_next`), `simulate_keystrokes("enter")` → counter == 1. A handled `menu::Confirm` stops the key event (`window.rs:6790-6800`, `:6876`), so no key-up click follows; this test guards that.
  2. `test_space_clicks`: `cx.simulate_keystrokes("space"); cx.simulate_event(gpui::KeyUpEvent { keystroke: gpui::Keystroke::parse("space").unwrap() });` → counter == 1. (`simulate_keystrokes` sends key-down only, `window.rs:6178-6200`; the click fires on key-up, `div.rs:3150-3175`; pattern `zenith_deploy/src/dialog.rs:4357-4359`.)
  3. `test_disabled_button_is_not_focusable`: one disabled + one enabled button; `focus_next` lands on the enabled one; `simulate_keystrokes("enter")` → counter of the disabled one == 0.
  4. `test_variant_colours`: `colours` takes `&theme::Theme` (not `cx`). In the test, `let zd = ThemeRegistry::global(cx).get("Zenith Dark").unwrap();` (`registry.rs:215`); `colours(ZButtonVariant::Danger, &zd).border == tokens::rgb(0xf44747)`; `colours(ZButtonVariant::Primary, &zd).bg == tokens::rgb(tokens::PRIMARY)`; `colours(ZButtonVariant::Secondary, &zd).bg == tokens::rgb(0x2b2d30)`. Return a small `struct ButtonColours { bg, border, hover_bg, hover_border, active_bg, fg, icon }` instead of a tuple.
- Gate: preamble.
- Commit: `feat(zenith_ui): ZButton with board 52 variants, focus ring and Enter handling`
- Done when: 4 tests pass. Reviewers: `code-reviewer`, `accessibility-engineer`.

### Chunk 1.3: pills, badges, count, status dot, progress, spinner, skeleton

- Files: NEW `crates/zenith_ui/src/badge.rs` (`Tone`, `Pill`, `Badge`, `Count`, `StatusDot`), `crates/zenith_ui/src/progress.rs` (`Progress`, `Spinner`, `Skeleton`); EDIT `zenith_ui.rs` (`pub use badge::{Badge, Count, Pill, StatusDot, Tone}; pub use progress::{Progress, Skeleton, Spinner};`).
- API:
  ```rust
  #[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
  pub enum Tone { #[default] Neutral, Info, Ok, Warn, Error, Agent }
  impl Tone {
      /// (background, foreground) per UI-01 §4 Badge row.
      pub fn colors(self, theme: &theme::Theme) -> (Hsla, Hsla);
      /// Solid mark colour (dot, toast bar, progress fill): Info icon_accent, Ok success,
      /// Warn warning, Error error_border, Agent tokens::AGENT, Neutral text_muted.
      pub fn mark(self, theme: &theme::Theme) -> Hsla;
  }

  #[derive(IntoElement)] pub struct Pill { id: ElementId, label: SharedString, selected: bool, error: bool, icon: Option<IconName>, on_click: Option<Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>> }
  impl Pill { pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self; pub fn selected(self, bool) -> Self; pub fn error(self, bool) -> Self; pub fn icon(self, IconName) -> Self; pub fn on_click(self, f: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self; }
  // Clickable pill: Role::Button + .aria_toggled(if selected { Toggled::True } else { Toggled::False }) + tab_index(0) + focus_ring(T::R_PILL) + menu::Confirm as ZButton.

  #[derive(IntoElement)] pub struct Badge { label: SharedString, tone: Tone }
  impl Badge { pub fn new(label: impl Into<SharedString>, tone: Tone) -> Self; }

  #[derive(IntoElement)] pub struct Count { count: usize, accent: bool }
  impl Count { pub fn new(count: usize) -> Self; pub fn accent(self) -> Self; }
  pub fn count_text(count: usize) -> SharedString; // "99+" above 99

  #[derive(IntoElement)] pub struct StatusDot { id: ElementId, tone: Tone, running: bool }
  impl StatusDot { pub fn new(id: impl Into<ElementId>, tone: Tone) -> Self; pub fn running(self) -> Self; } // motion::pulse(.., T::DUR_PULSE, 0.6)

  #[derive(IntoElement)] pub struct Progress { id: ElementId, value: Option<f32>, tone: Tone, label: SharedString }
  impl Progress {
      /// `value` 0.0..=1.0 (clamped); `label` is the accessible name ("Uploading theme.zip").
      pub fn new(id: impl Into<ElementId>, value: f32, label: impl Into<SharedString>) -> Self;
      pub fn indeterminate(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self;
      pub fn tone(self, tone: Tone) -> Self; // Ok / Error fills
  }
  // Role::ProgressIndicator, aria_label, aria_numeric_value(f64::from(v) * 100.), aria_min_numeric_value(0.), aria_max_numeric_value(100.)
  // (div.rs:1459,1486,1492). Indeterminate: 35 % bar, `with_animation(Animation::new(Duration::from_millis(1400)).repeat())`,
  // left = relative(t * 0.65).

  #[derive(IntoElement)] pub struct Spinner { size: Pixels, label: SharedString }
  impl Spinner { pub fn new(label: impl Into<SharedString>) -> Self; pub fn size(self, size: Pixels) -> Self; } // default px(14.)
  // svg().path(IconName::LoadCircle.path()).size(size).text_color(colors.icon_accent)
  //   .with_timed_transformation(TimedTransformation::rotation(T::DUR_SPIN, Transformation::default()))
  // wrapped in div().role(Role::ProgressIndicator).aria_label(label).
  // APIs: svg() svg.rs:30, .path :43, with_timed_transformation :83, TimedTransformation::rotation :406,
  // IconName::path icons/src/icons.rs:327; same as Icon render icon.rs:252-270.

  #[derive(IntoElement)] pub struct Skeleton { id: ElementId, width: DefiniteLength, height: Pixels }
  impl Skeleton { pub fn new(id: impl Into<ElementId>, width: impl Into<DefiniteLength>, height: Pixels) -> Self; }
  // bg s.hint_background, rounded(T::R_HAIR), motion::pulse(.., motion::SKELETON_PERIOD, 0.5)
  ```
- Tests (pure, `#[test]` or `#[gpui::test]` reading `ThemeRegistry::global(cx).get("Zenith Dark")`):
  - `count_text(0) == "0"`, `count_text(99) == "99"`, `count_text(100) == "99+"`.
  - `Tone::Error.colors(&zd) == (rgba(0xf4474724), rgb(0xff7b72))`; `Tone::Agent.colors(&zd) == (rgba(0xff7a3d24), rgb(0xff7a3d))`; `Tone::Warn.mark(&zd) == rgb(0xe2b13c)`.
  - `Progress::new("p", 1.7, "x")` clamps: expose `fn clamped(&self) -> Option<f32>`; assert `Some(1.0)`; `Progress::new("p", -1., "x")` → `Some(0.0)`; `indeterminate` → `None`.
- Commit: `feat(zenith_ui): pills, badges, counts, status dot, progress, spinner and skeleton`
- Reviewers: `code-reviewer`, `accessibility-engineer` (roles and labels).

### Chunk 1.4: checkbox, radio, segmented, tab (switch = upstream)

- Files: NEW `crates/zenith_ui/src/choice.rs`; EDIT `zenith_ui.rs` (`pub use choice::{Segmented, ZCheckbox, ZRadio, ZTab};`).
- API:
  ```rust
  type OnToggle = Rc<dyn Fn(&ToggleState, &mut Window, &mut App)>;

  #[derive(IntoElement)] pub struct ZCheckbox { id: ElementId, state: ToggleState, label: Option<SharedString>, disabled: bool, tab_index: isize, on_click: Option<OnToggle> }
  impl ZCheckbox {
      pub fn new(id: impl Into<ElementId>, state: ToggleState) -> Self;
      pub fn label(self, label: impl Into<SharedString>) -> Self;   // also the aria label; clicking the label toggles
      pub fn disabled(self, disabled: bool) -> Self;
      pub fn tab_index(self, index: isize) -> Self;
      /// Receives the NEW state (`state.inverse()`), like ui::Switch (toggle.rs:498).
      pub fn on_click(self, f: impl Fn(&ToggleState, &mut Window, &mut App) + 'static) -> Self;
  }
  // Role::CheckBox, aria_toggled(gpui::Toggled::True / False / Mixed) (div.rs:1453), focus_ring(T::R_KEY) on the 16 px box host,
  // menu::Confirm → toggle (as ZButton).

  #[derive(IntoElement)] pub struct ZRadio { id: ElementId, selected: bool, label: SharedString, disabled: bool, tab_index: isize, on_select: Option<Rc<dyn Fn(&mut Window, &mut App)>> }
  impl ZRadio {
      pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>, selected: bool) -> Self;
      pub fn disabled(self, disabled: bool) -> Self;
      pub fn tab_index(self, index: isize) -> Self;
      pub fn on_select(self, f: impl Fn(&mut Window, &mut App) + 'static) -> Self;
  }
  // Role::RadioButton, .aria_toggled(if selected { Toggled::True } else { Toggled::False }), focus_ring(px(8.)). Callers wrap a set in
  // div().role(Role::RadioGroup).aria_label("…").

  #[derive(IntoElement)] pub struct Segmented { id: ElementId, options: Vec<SharedString>, selected: usize, label: SharedString, on_select: Option<Rc<dyn Fn(usize, &mut Window, &mut App)>> }
  impl Segmented {
      pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>, options: impl IntoIterator<Item = impl Into<SharedString>>, selected: usize) -> Self;
      pub fn on_select(self, f: impl Fn(usize, &mut Window, &mut App) + 'static) -> Self;
  }
  // Container Role::RadioGroup + aria_label; items Role::RadioButton, aria_toggled(Toggled::True/False), tab_index(0),
  // focus_ring_inset, menu::Confirm → select. Arrow keys: not in this chunk (Open question 4).

  #[derive(IntoElement)] pub struct ZTab { id: ElementId, label: SharedString, selected: bool, error: bool, tab_index: isize, on_click: Option<Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>> }
  impl ZTab {
      pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>, selected: bool) -> Self;
      pub fn error(self, error: bool) -> Self;
      pub fn tab_index(self, index: isize) -> Self;
      pub fn on_click(self, f: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self;
  }
  // Role::Tab, aria_selected(selected) (div.rs:1441), focus_ring_inset, menu::Confirm → click.
  // Row: h_flex().role(Role::TabList) (caller).
  ```
  Switch: no kit type. Use
  `ui::Switch::new(id, state).color(ui::SwitchColor::Custom(tokens::rgb(tokens::PRIMARY))).tab_index(0).on_click(..)`;
  `on_click` only works when `tab_index` is set (`toggle.rs:493-503`). `Switch::tab_index` `toggle.rs:432`, `color` `:377`, `SwitchColor::Custom` `:291`.
  `ToggleState` is `ui::ToggleState` (`crates/ui/src/traits/toggleable.rs:12`).
- Tests (window + counters, as chunk 1.2):
  - `test_checkbox_space_toggles_to_selected`: Unselected checkbox focused, `simulate_keystrokes("space")` then `simulate_event(KeyUpEvent { keystroke: Keystroke::parse("space").unwrap() })` (as chunk 1.2 test 2) → handler got `ToggleState::Selected`.
  - `test_checkbox_enter_does_not_reach_parent`: parent div with `on_action(menu::Confirm)` counter; Enter on the focused checkbox → checkbox handler 1, parent 0.
  - `test_segmented_enter_selects_focused_item`: 3 options, selected 0; focus item 2 (`focus_next` ×3 from the container), "enter" → `on_select(2)`.
  - `test_tab_enter_selects_and_does_not_reach_parent`: two `ZTab`s in an `h_flex().role(Role::TabList)` under a parent counting `menu::Confirm`; focus tab 2, "enter" → tab 2 `on_click` 1, parent 0.
- Commit: `feat(zenith_ui): checkbox, radio, segmented control and dialog tab`
- Reviewers: `code-reviewer`, `accessibility-engineer`.

### Chunk 1.5: `TextField`, search field, `Select`, `field`, `InlineMessage`

- Files: NEW `crates/zenith_ui/src/field.rs`; EDIT `zenith_ui.rs` (`pub use field::{InlineMessage, Select, TextField, field};`).
- API:
  ```rust
  use ui_input::{ERASED_EDITOR_FACTORY, ErasedEditor};

  /// Board 52 `.inp`: 26 px, bg-field, focus border + halo. An Entity (owns its editor).
  pub struct TextField {
      editor: Arc<dyn ErasedEditor>,
      label: Option<SharedString>,
      icon: Option<IconName>,
      error: Option<SharedString>,
      tab_index: Option<isize>,
  }
  impl TextField {
      pub fn new(window: &mut Window, cx: &mut App, placeholder: &str) -> Self;
      pub fn search(window: &mut Window, cx: &mut App, placeholder: &str) -> Self; // IconName::MagnifyingGlass
      pub fn label(self, label: impl Into<SharedString>) -> Self;
      pub fn tab_index(self, index: isize) -> Self;
      pub fn text(&self, cx: &App) -> String;
      pub fn set_text(&self, text: &str, window: &mut Window, cx: &mut App);
      pub fn set_error(&mut self, error: Option<SharedString>, cx: &mut Context<Self>);
      pub fn editor(&self) -> &Arc<dyn ErasedEditor>;
  }
  impl Focusable for TextField { fn focus_handle(&self, cx: &App) -> FocusHandle { self.editor.focus_handle(cx) } }
  impl Render for TextField { /* copy input_field.rs:140-226 structure; change: h(T::H_INPUT) instead of min_h_8,
     px(8.), rounded(T::R_CTL), bg(T::rgb(T::BG_FIELD)), border c.border_variant,
     hover border c.text_placeholder, focused (contains_focused) border c.border_focused +
     .shadow(vec![BoxShadow::new(px(0.), px(0.), T::rgba(T::FOCUS_HALO)).spread_radius(px(2.))]),
     error border s.error_border, label above via `field`, error below via InlineMessage. */ }
  ```
  `new` copies `InputField::new` (`input_field.rs:56-70`): `ERASED_EDITOR_FACTORY.get().expect(..)` (`ui_input.rs:44`), `set_placeholder_text`. The halo is a drop shadow: fine here because the field is opaque.
  ```rust
  /// Dropdown trigger for ui::PopoverMenu (needs Clickable + Toggleable, popover_menu.rs:12).
  #[derive(IntoElement)]
  pub struct Select { id: ElementId, value: SharedString, label: SharedString, open: bool, disabled: bool, on_click: Option<Box<dyn Fn(&ClickEvent, &mut Window, &mut App)>> }
  impl Select { pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>, value: impl Into<SharedString>) -> Self; pub fn disabled(self, bool) -> Self; }
  impl Clickable for Select { fn on_click(..) -> Self; fn cursor_style(self, _: CursorStyle) -> Self { self } }
  impl Toggleable for Select { fn toggle_state(mut self, open: bool) -> Self { self.open = open; self } }
  // Role::ComboBox, aria_label(label), aria_expanded(open) (div.rs:1447), aria_value(value),
  // tab_index(0), focus_ring(T::R_CTL), menu::Confirm → on_click.
  // Usage:
  // PopoverMenu::new("proto").trigger(Select::new("proto-t", "Protocol", "SFTP"))
  //   .menu(|window, cx| Some(ContextMenu::build(window, cx, |m, _, _| m
  //       .toggleable_entry("SFTP", true, IconPosition::Start, None, |_, _| {})
  //       .toggleable_entry("FTP", false, IconPosition::Start, None, |_, _| {}))))
  // (PopoverMenu::new popover_menu.rs:150, .trigger :182, .menu :169; ContextMenu::build context_menu.rs:358,
  //  toggleable_entry :699.)

  pub fn field(label: impl Into<SharedString>, control: impl IntoElement) -> Div; // v_flex gap 4, label FS_SMALL muted

  #[derive(IntoElement)] pub struct InlineMessage { tone: Tone, text: SharedString }
  impl InlineMessage { pub fn new(tone: Tone, text: impl Into<SharedString>) -> Self; }
  // Error → IconName::XCircle + s.error; Warn → Warning + s.warning; Ok → Check + s.success; Info → Info + c.text_accent.
  // Error and Warn get Role::Alert so screen readers announce them.
  ```
- Tests (`test_support::init` installs the editor factory):
  - `test_text_field_round_trip`: `let f = cx.new(|cx| TextField::new(window, cx, "Host"))` in a window; `set_text("example.com")`; `text() == "example.com"`.
  - `test_set_error_shows_message`: `set_error(Some("Required".into()))`; render; `cx.debug_bounds("zenith-field-error")` is `Some` (give the message div `.debug_selector(|| "zenith-field-error".into())`; pattern used by `cx.debug_bounds("zenith-deploy-dialog")` `zenith_deploy/src/dialog.rs:4291`).
  - `test_tab_leaves_field_inside_dialog`: DialogFrame-like probe with two TextFields under context `ZenithDialog`; bind `KeyBinding::new("tab", FocusNextControl, Some("ZenithDialog > Editor"))` too; focus field 1, "tab" → field 2 focused, field 1 text unchanged (no tab character).
- Commit: `feat(zenith_ui): text field, search field, select trigger and inline messages`
- Reviewers: `code-reviewer`, `accessibility-engineer`.

### Chunk 1.6: `DialogFrame`, `ZBanner`, `ToastCard`, `EmptyState`

- Files: NEW `crates/zenith_ui/src/surface.rs`; EDIT `zenith_ui.rs` (`pub use surface::{DialogFrame, EmptyState, ToastCard, ZBanner};`).
- API:
  ```rust
  /// Board 53 modal. Render inside your ModalView's render(); the host owns the FocusHandle,
  /// handles menu::Cancel (emit DismissEvent) and sets ModalView::fade_out_background → true.
  /// The frame calls track_focus(&focus): the host must NOT track_focus the same handle on its own root.
  #[derive(IntoElement)]
  pub struct DialogFrame {
      id: ElementId,
      title: SharedString,
      focus: FocusHandle,
      body: Vec<AnyElement>,
      footer: Vec<AnyElement>,
      on_close: Option<Rc<dyn Fn(&mut Window, &mut App)>>,
  }
  impl DialogFrame {
      pub fn new(id: impl Into<ElementId>, title: impl Into<SharedString>, focus: &FocusHandle) -> Self;
      pub fn footer(self, child: impl IntoElement) -> Self;          // add a footer item (right-aligned)
      pub fn on_close(self, f: impl Fn(&mut Window, &mut App) + 'static) -> Self; // header close button
  }
  impl ParentElement for DialogFrame { fn extend(&mut self, e: impl IntoIterator<Item = AnyElement>) { self.body.extend(e) } }
  /// min(W_DIALOG, viewport − 32) in px (board 55).
  pub fn dialog_width(viewport_width: Pixels, rem_size: Pixels) -> Pixels;
  ```
  Render: `v_flex().id(id).key_context(DIALOG_CONTEXT).track_focus(&focus).tab_group().role(Role::Dialog).aria_label(title).w(dialog_width(window.viewport_size().width, window.rem_size())).bg(c.background).rounded(T::R_MODAL).border_1().border_color(c.border_variant).shadow(T::shadow_popup()).on_action(FocusNextControl → move_focus(&focus, true, ..)).on_action(FocusPreviousControl → move_focus(&focus, false, ..))`, children header (h 44, `pl(px(18.)) pr(px(12.))`, title `Label` `FS_HEAD` semibold, `ZButton::icon_only("close", IconName::Close, "Close", Ghost)` when `on_close`), body (`pt 6, px 18, pb 16, gap 12`), footer (`py 12, px 18, gap 8, justify_end, bg c.border, border_t_1 c.border_variant`, bottom corners rounded). Wrap the whole frame in `motion::dialog_in(.., "zenith-dialog-in")`.
  APIs: `key_context` `div.rs:854`, `tab_group` `:844`, `track_focus` `:812`, `Window::viewport_size` `window.rs:3332`, `Window::rem_size`.
  ```rust
  #[derive(IntoElement)] pub struct ZBanner { tone: Tone, message: SharedString, title: Option<SharedString>, actions: Vec<AnyElement> }
  impl ZBanner { pub fn new(tone: Tone, message: impl Into<SharedString>) -> Self; pub fn title(self, t: impl Into<SharedString>) -> Self; pub fn action(self, a: impl IntoElement) -> Self; }
  // Role::Alert for Warn/Error, Role::Status otherwise.

  #[derive(IntoElement)] pub struct ToastCard { id: ElementId, tone: Tone, title: SharedString, message: Option<SharedString>, progress: Option<f32>, actions: Vec<AnyElement>, on_close: Option<Rc<dyn Fn(&mut Window, &mut App)>> }
  impl ToastCard { pub fn new(id: impl Into<ElementId>, tone: Tone, title: impl Into<SharedString>) -> Self; pub fn message(self, m: impl Into<SharedString>) -> Self; pub fn progress(self, v: f32) -> Self; pub fn action(self, a: impl IntoElement) -> Self; pub fn on_close(self, f: impl Fn(&mut Window, &mut App) + 'static) -> Self; }
  // Width 360; bar = tone.mark(); Role::Status (Alert when Error). Host (UI-18) adds motion::toast_in.

  #[derive(IntoElement)] pub struct EmptyState { icon: IconName, title: SharedString, description: Option<SharedString>, actions: Vec<AnyElement> }
  impl EmptyState { pub fn new(icon: IconName, title: impl Into<SharedString>) -> Self; pub fn description(self, d: impl Into<SharedString>) -> Self; pub fn action(self, a: impl IntoElement) -> Self; }
  ```
- Tests:
  - `dialog_width(px(1200.), px(16.)) == px(560.)`; `dialog_width(px(500.), px(16.)) == px(468.)`; `dialog_width(px(900.), px(16.)) == px(560.)`.
  - `test_dialog_tab_wraps`: a probe ModalView-like view rendering `DialogFrame` with three `ZButton`s; focus the last, "tab" → first focused; "shift-tab" → last focused.
  - `test_dialog_enter_on_button_does_not_confirm_dialog`: probe handles `menu::Confirm` with a counter on its root; focus a `ZButton` in the footer; "enter" → button 1, root 0.
- Commit: `feat(zenith_ui): dialog frame, banner, toast card and empty state`
- Reviewers: `code-reviewer`, `accessibility-engineer`.

Component gallery: no separate chunk. Each later UI plan's visual acceptance checks the kit in place. (Upstream's `component` preview registry is optional; skipping it.)

## 6. Upstream hooks

None. All edits are in fork files: `crates/zenith_ui/**`, `crates/zenith/Cargo.toml`, `crates/zenith/src/zenith.rs`, `assets/keymaps/zenith.json`, `crates/zenith_search/src/zenith_search.rs` (test module). Total 0/5.

Upstream-PR candidate (plan 16 A2, not built here): an accent focus ring on `ui::ButtonLike` (`crates/ui/src/components/button/button_like.rs:839-846` uses a hover fill for keyboard focus). See Open question 1.

## 7. Visual acceptance

Owner, in the app on Zenith Dark, side by side with `52-controls-states.png`, `53-feedback-and-overlays.png`, `54-focus-and-keyboard.png`. Until a feature dialog uses the kit, the first adopter (UI-xx plan that builds the Add-server dialog) is where this is checked:
1. Buttons: 24 px tall, radius 6; primary solid `#2f6be0` with white text; danger has a red outline; disabled at 40 %.
2. Tab onto a button: a 2 px `#538af9` ring with a 1 px gap, rounded one step larger than the button; nothing else in the row moves.
3. Click a button with the mouse: no ring.
4. Text field 26 px, fill `#31343a`; focused: blue border plus a soft blue halo.
5. Checkbox on = blue box with white tick; radio on = blue ring + dot; Space toggles both.
6. Segmented FTPS | FTP | SFTP: selected chip is the window colour, raised; Tab shows an inset ring.
7. Dialog: 560 px wide in a big window; resize the window to 500 px: dialog is window − 32; Tab cycles inside it and wraps; Esc closes and focus returns to the opener.
8. Theme "Zenith Dark High Contrast": the ring is 3 px.
9. System Settings → Accessibility → Display → Reduce motion is NOT read; set Zenith `"reduce_motion": "on"`: dialogs appear without fade, the running dot stops pulsing, the spinner stops (Risk R4).
10. Spinner turns once per 0.75 s.

## 8. Risks and pitfalls

- R1. **Startup panic** if `zenith.json` binds `zenith_ui::*` while the crate is not linked: `zed.rs:2393-2401` unwraps. Chunk 1.1 step 7 is mandatory and the owner must launch the app once after it.
- R2. **Double activation on Enter**: gpui fires a click on Enter key-up (`div.rs:3125-3175`) and the base keymap dispatches `menu::Confirm` on key-down. Chunk 1.2 test 1 decides; the kit handles `menu::Confirm` on every activatable control. Do not remove either path without that test.
- R3. **Focus ring negative margin** can overlap a neighbour by up to 3 px when rows have `gap` < 3 px. Board spacing is ≥ 4 px except segmented items (gap 2), which use the inset ring for that reason.
- R4. Reduce motion freezes the spinner (`svg.rs:160-162`); MOTION.md wants it kept. Accept: a static spinner still reads as "busy" with its label. Changing it is upstream gpui.
- R5. Board dialog exit fade (100 ms) is not built; `ModalLayer` removes the view at once. Accept.
- R6. Tooltip look differs (upstream elevated surface, radius 8, vs `--bg-ring`, radius 6). Accept; restyling needs an upstream edit in `tooltip.rs:208`.
- R7. `zenith_search` stub: two definitions of `zenith_ui::FocusNextControl` in one binary would collide if `zenith_search` ever depends on `zenith_ui`. Remove the stub then.
- R8. `TextField` relies on `editor::init` having run (factory `OnceLock`); in the app it has. In tests, `test_support::init` does it. A kit user's tests must call `editor::init` too.
- R9. Name clashes: never `use ui::*` and `use zenith_ui::*` together without the `Z` names; `Tone` is new (upstream has `Severity`).
- Plan doc fixes (docs-editor): `.claude/agents/gpui-ui-engineer.md:7,83` say "shared widgets in `zenith_core::ui`" → `zenith_ui`; fork-findings.md: add "kit controls handle `menu::Confirm` (R2)" and "`zenith.json` actions need the crate linked (R1)"; plan 15 `ui` row → `zenith_ui`.

## 9. Builder prompt (paste-ready)

```
You are a Rust/GPUI implementer (gpui-ui-engineer) on Zenith, a Zed fork. Repo: /Users/radiustheme/GithubRepos/zed.
Create branch ui/01-component-kit from develop (after UI-00 chunks 0.1 and 0.2 are merged).
Follow ONLY /private/tmp/claude-501/-Users-radiustheme-GithubRepos-zenith/a39798fb-dce7-41b3-a77c-6b4f64884a39/scratchpad/ui-plans/UI-01-component-kit.md.
Do chunk 1.1 now; repeat this prompt for 1.2 .. 1.6, one chunk per session.
Fork rules:
- All code in crates/zenith_ui (GPL-3.0-or-later); the only other files are the ones the chunk lists.
- Upstream files: none. Do not edit crates/ui, crates/gpui, crates/workspace or default keymaps.
- Nothing user-visible says "Zed".
- README.md must start with the "> [!IMPORTANT]" review line; add it if missing, never remove it.
- Never delete, skip or weaken a test; never write a test that asserts nothing. Never push.
- If an API in the plan does not compile, stop and report the exact error and line; do not guess another API.
Gates (run unpiped, report each exit code):
export CARGO_INCREMENTAL=0 DEVELOPER_DIR=/Applications/Xcode-27.2.0.app/Contents/Developer CARGO_TARGET_DIR=/Users/radiustheme/GithubRepos/zed/target
df -h ~   (stop if < 30 GiB free)
cargo check -p zenith ; cargo nextest run -p zenith_ui <extra crates the chunk names> ; cargo clippy -p zenith_ui --tests -- -D warnings
Commit with the chunk's exact message (git commit --only <paths>).
Report: first line DONE|PARTIAL|BLOCKED; files changed; each gate command with exit code; which tests you added;
what the owner must check in the app (chunk 1.1: the app starts).
```

## 10. Open questions for the owner

1. **App-wide focus ring.** Upstream buttons show keyboard focus as a hover fill (`button_like.rs:839-846`), so most of the app will not show board 54's ring even after this plan. Options: (a) accept, kit-only ring; (b) a 1-line-plus-block upstream hook in `button_like.rs`; (c) an upstream PR. Recommendation: (c), and (a) until it lands.
2. **Switch size.** Upstream `Switch` is 32×20; board toggle is 30×18. Recommendation: accept (2 px, and the upstream one is already accessible).
3. **Tooltip look** (R6). Recommendation: accept.
4. **Arrow keys in radio groups and segmented controls** (macOS standard: arrows move the choice, Tab leaves the group). The kit ships Tab between items for now. Recommendation: add arrows in a follow-up chunk when the first dialog with a segmented control is built.
5. **Primary hover.** tokens.css `--primary-hover #2a62d4` (darker) vs board 52 `brightness(1.15)` (lighter). Recommendation: tokens.css (darker), already chosen; say if you want lighter.
6. **Spinner under Reduce Motion** (R4) freezes. Recommendation: accept.

## 11. Known gaps (UI-00 round 2, 2026-12-01)

- **Disabled controls are not exposed to screen readers.** gpui has no setter for a disabled state, so it needs an upstream gpui change. Left open by the owner.
- CONSIDER: arrow keys in `Segmented` ignore modifiers.
