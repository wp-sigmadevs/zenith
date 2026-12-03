# UI-00 — Design tokens → Zenith theme and UI defaults

| | |
|---|---|
| Boards | v3 `tokens.css`, `g9-components/52-controls-states.html` (+ orig `Components.dc.html`, `Main.dc.html` for syntax) |
| Feature plan | project-docs/plan/14-ui-toolbar.md (look decided 2026-11-17), project-docs/plan/34-claude-design.md (step 1 Look ✅: Driftwood + Archipelago Icons) |
| Depends on | nothing. UI-01 builds on chunk 0.1 (`zenith_ui` crate). Every other UI plan uses §4 of this file. |
| Tier | T1 (theme asset, default setting, one new library crate; no untrusted input) |
| Size | M, 3 chunks, about 6 builder-hours |
| Upstream lines | 4 (root `Cargo.toml` 2, `assets/settings/default.json` 1, `assets/settings/initial_user_settings.json` 1) |
| Crates | `zenith_ui` (NEW, GPL-3.0-or-later): module `tokens`. Assets: `assets/themes/zenith/` (NEW). Tests touched: `zenith_welcome` |

Verified against the fork `~/GithubRepos/zed`, branch `develop` @ `e18075c028`. All `path:line` below are in that checkout.

## 1. Target (what the board shows)

`tokens.css` is the single source of every colour, radius, size, type size, motion value and shadow on the v3 boards. Its `@media (prefers-contrast:more)` block raises `--border #5a5d63`, `--text-2 #d2d5db`, `--text-3 #c4c7cd`, `--text-dis #9498a0`, `--linenum #9aa2b2` and the focus ring to 3 px. Its `@media (prefers-reduced-motion:reduce)` block turns animation off.

Decoration only (never built): `--bg-canvas #131416` (page behind the window), `--shadow-window` (window drop shadow, macOS draws it), `--tl-*` traffic lights (macOS draws them), `.mk` tab-order markers on board 54.

## 2. Today (verified in code)

| Element | Status | Where | Gap |
|---|---|---|---|
| Default dark theme Driftwood | BUILT | `assets/settings/default.json:12` `"dark": "Driftwood"`; theme in `assets/themes/archipelago/archipelago.json:751`; bundled themes auto-load from `assets/themes/**.json` in `crates/theme_settings/src/theme_settings.rs:218-241` (`load_bundled_themes`) | Driftwood is the owner's Archipelago theme (separate repo). v3 tokens differ from it in 21 keys (§4.1). |
| Zenith overrides on Driftwood | BUILT | `assets/settings/default.json:15-24` (`theme_overrides.Driftwood`: amber warning, thin indent guides) | Overrides live in user-mergeable settings, not in a theme. |
| Icon theme Archipelago Icons | BUILT | `assets/settings/default.json:14`; shipped by `crates/zenith_look/src/zenith_look.rs:62-78` | none |
| UI font Inter | BUILT | `assets/settings/default.json:76` `"ui_font_family": "Inter"`, `assets/fonts/inter/` | none |
| UI font size 13 | PARTIAL | `default.json:88` `"ui_font_size": 16`. `ui_font_size` is also the window rem size (`crates/theme_settings/src/settings.rs:612` `window.set_rem_size(ui_font_size)`); `Label` default = 14 px (`crates/ui/src/styles/typography.rs:139`) | Board text is 13 px. Setting 13 shrank the whole UI to 81 % (fork-findings.md:218). Kit uses explicit 13 px labels (§3 D4). |
| Editor font JetBrains Mono | BUILT | `default.json:44` family, `:57` size 17, `:70-72` line height 1.8 | Board 13.5 / 24. Open question Q3. |
| Theme keys for tokens | PARTIAL | `ThemeColors` `crates/theme/src/styles/colors.rs:15-346`, `StatusColors` `crates/theme/src/styles/status.rs:9-80`, JSON key names `crates/settings_content/src/theme.rs:576-1354` | 37 tokens have no theme key (radii, sizes, motion, primary, agent, scrim...). No home for them yet. |
| `zenith_core` (plan 15 says shared `ui` lives there) | MISSING | no `crates/zenith_core` (plan 15 line 3 confirms) | §3 D2 picks a home. |
| Increase Contrast (macOS) | MISSING | no hook: no `accessibilityDisplayShouldIncreaseContrast` anywhere in `crates/gpui*` (grep) | §3 D6. |
| Reduce Motion | PARTIAL | setting `reduce_motion` On/Off `crates/settings_content/src/settings_content.rs:166-172,292`, applied in `crates/zed/src/zed.rs:2102-2109` via `cx.set_reduce_motion` (`crates/gpui/src/app.rs:1442`). No macOS system read. | Covered in UI-01. |
| Islands geometry | BUILT | `crates/workspace/src/workspace.rs:9312` (`p(px(2.5))` → 5 px gap = `--gap-island`), `:9327` (`rounded(px(10.))` = `--r-island`), `:9315` ring = `colors().border` (= `--bg-ring`); `crates/workspace/src/dock.rs:1366-1367`; gated by `workspace::IslandsActive` (`workspace.rs:182`) | Values already equal the tokens. UI-03 owns the rest. |
| Chrome heights | PARTIAL | title bar `crates/ui/src/utils/constants.rs:17-19` (`(1.75 * rem).max(40)` = 40 px), tab `crates/ui/src/components/tab.rs:83-85` (`Base32` = 32 px), status bar `crates/workspace/src/status_bar.rs:152` (`p(Base04)` + 22 px buttons ≈ 30 px), project row `crates/project_panel/src/project_panel.rs:6864` (`h_6` = 24 px) | Title 42, tab 36, status 26 are owned by UI-02, UI-04, UI-05. Row 24 matches. |

## 3. Decisions

- **D1. Ship a new theme family "Zenith" (`Zenith Dark` + `Zenith Dark High Contrast`) in `assets/themes/zenith/zenith.json`, and make `Zenith Dark` the default dark theme.** Reason: one source of truth for the tokens; a high-contrast variant is a second theme in the same file; no code (bundled themes load automatically, `theme_settings.rs:218`); Driftwood stays bundled and selectable, and its `theme_overrides` block in `default.json` stays as is so existing users of Driftwood see no change. Rejected: more `theme_overrides` on Driftwood. Overrides are user settings (a user's own `theme_overrides.Driftwood` merges with ours), cannot add a second variant, and tie the Zenith look to a copy of an external repo.
- **D2. Non-theme tokens live in a NEW crate `zenith_ui`, module `zenith_ui::tokens`.** The same crate holds the UI-01 component kit. Reasons: (a) `zenith_core` does not exist and, per plan 15, will carry `process`/`store`/`jobs` with heavy dependencies (db, sqlez); (b) `zenith_ui` depends only on `gpui`, `ui`, `ui_input`, `theme`, `menu`, `settings`, so every feature crate and the upstream crates that already depend on a zenith crate (`title_bar`, `project_panel`, `git_ui`) can use it without a cycle; (c) `zenith_look` is optional (umbrella feature `look`, `crates/zenith/Cargo.toml:15`), depends on `editor`/`workspace`/`project`, and its `init` returns early when `zenith.look.enabled` is false (`zenith_look.rs:46-49`), so tokens there would be unavailable or drag heavy deps. `zenith_ui` is a library, not a feature: no umbrella Cargo feature and no settings (like `zenith_title_bar`, `crates/zenith/Cargo.toml:74`). Its `init` is added by UI-01 D7 (keeps the crate linked for `zenith.json`). `settings` is a dev-dependency only. Plan doc fix: plan 15's `ui` row moves to `zenith_ui`.
- **D3. Colour that has a theme key is read from the theme (`cx.theme().colors().x` / `.status().x` / `.syntax()`), never from a constant.** Colour without a theme key is a constant in `zenith_ui::tokens` (§4.2). Constants are dark-only; Zenith ships one dark theme. Light themes are out of scope.
- **D4. Units.** Heights, widths and font sizes are `Rems` built from px over a 16 px base (`rems(px / 16.)`), so they scale with the user's UI font size like upstream (`crates/ui/src/styles/units.rs:4,13` `rems_from_px`). Radii, border widths, ring widths and shadows are `Pixels` (fixed, like the CSS). Kit text uses explicit sizes (`LabelSize::Custom(tokens::FS_BASE)`) instead of upstream `LabelSize::Default` (14 px). `ui_font_size` stays 16 (fork-findings.md:218).
- **D5. Status colour contrast fix.** GPUI has one `error` key used for both icons and text (`ui::Color::Error` → `status().error`, `crates/ui/src/styles/color.rs:107`). Upstream draws error *text* with it (e.g. `crates/ui_input/src/input_field.rs:228`). So `error` = `--err-text #ff7b72` (5.48:1 on `--bg-window`); `error.border` = `--err #f44747` (3.84:1, marks only); kit marks that must be `--err` (danger border, failed bar, count badge fill) read `status().error_border`. Rejected: `error` = `#f44747` (3.84:1 text fails WCAG AA in every upstream error label).
- **D6. Increase Contrast = a selectable theme `Zenith Dark High Contrast`.** No GPUI/macOS hook exists (§2). The 3 px focus ring follows the theme name (`tokens::is_high_contrast`). Auto-switching on the macOS setting is Q5.
- **D7. Warning hue stays amber** (`#e2b13c`, plan 34 "Decided": orange means an agent did it). tokens.css `--warn #ff8c00` conflicts with that rule; Q1 asks the owner.
- **D8. Syntax `variable` stays Driftwood `#ffb98b`** (Main board pixels, plan 34 line 105) until the owner answers Q2; comment colour takes the contrast fix `#939aa6` (2.9:1 → 4.94:1).
- **D9. Upstream density setting `unstable.ui_density` stays default.** It only scales `DynamicSpacing` (`crates/ui/src/styles/spacing.rs:30-45`), is marked unstable (`settings_content/src/theme.rs:225-229`), and cannot produce 24/36/42/26.

## 4. Design → code mapping

### 4.1 Tokens with a theme key (Zenith Dark JSON key → Rust field)

JSON key names: `crates/settings_content/src/theme.rs:<line>`; Rust fields: `crates/theme/src/styles/colors.rs:<line>` (`ThemeColors`) or `status.rs:<line>` (`StatusColors`). "Δ" = differs from Driftwood today.

| Token | Value | Theme JSON key (settings_content line) | Rust (`cx.theme()...`) |
|---|---|---|---|
| `--bg-window` | `#2b2d30` | `background` (608), `surface.background` (604), `panel.background` (771), `title_bar.background` (747), `status_bar.background` (744) | `colors().background` (colors.rs:33), `.surface_background` (:31), `.panel_background` (:132) |
| `--bg-ring` | `#1e1f22` | `border` (576) | `colors().border` (:17) |
| `--bg-editor` | `#282c34` | `editor.background` (852), `tab_bar.background` (756), `toolbar.background` (753) | `colors().editor_background` (:211) |
| `--bg-hint` | `#363c44` | `hint.background` (1271) | `status().hint_background` (status.rs:39) |
| `--border` | `#393b40` | `border.variant` (580), `elevated_surface.background` (600) | `colors().border_variant` (:19) |
| `--sel` | `#2a4371` | `element.selected` (636), `ghost_element.selected` (682) | `colors().element_selected` (:53), `.ghost_element_selected` (:83) |
| `--tab-active` | `#233558` | `tab.active_background` (762) | `colors().tab_active_background` (:129) |
| `--accent` | `#538af9` | `icon.accent` (736); Δ `border.focused` (584) was `#2e4d89` | `colors().icon_accent` (:115), `.border_focused` (:21) |
| `--accent-text` | `#8fb6ff` | `text.accent` (708); Δ `info` (1288) was `#e5c07b` | `colors().text_accent` (:97), `status().info` (status.rs:48) |
| `--accent-hover` | `#a9c4ff` | Δ `link_text.hover` (1063) was `#71a1fe` | `colors().link_text_hover` (:324) |
| `--hover` | `#ffffff14` | Δ `element.hover` (622), `ghost_element.hover` (668) were `#ffffff17` | `colors().element_hover` (:43), `.ghost_element_hover` (:73) |
| `--hl-line` | `#ffffff0f` | Δ `editor.active_line.background` (861), `editor.highlighted_line.background` (864) were `#2c313c` | `colors().editor_active_line_background` (:214) |
| `--match-bg` | `#538af94d` | Δ `search.match_background` (765) was `#42557b` | `colors().search_match_background` (:130) |
| `--text` | `#dfe1e5` | `text` (692) | `colors().text` (:89) |
| `--text-2` | `#b4b7be` | `text.muted` (696) | `colors().text_muted` (:91) |
| `--text-3` | `#9a9da4` | Δ `text.placeholder` (700) was `#8c8f96` | `colors().text_placeholder` (:93) |
| `--text-dis` | `#6b6e75` | Δ `text.disabled` (704), `icon.disabled` (724) were `#4c4f56` | `colors().text_disabled` (:95), `.icon_disabled` (:107) |
| `--linenum` | `#495162` | `editor.line_number` (872) | `colors().editor_line_number` (:219) |
| `--indent-guide` | `#373b43` (owner's PhpStorm value, `default.json:22`; tokens.css says `#3b4048`) | Δ `editor.indent_guide` (895) was `#3b4048`; `editor.indent_guide_active` (898) `#4b505a` | `colors().editor_indent_guide` (:230) |
| `--ok` | `#7cbf92` | `success` (1328) | `status().success` (status.rs:68) |
| `--ok-bg` | `#6db08324` | Δ `success.background` (1331) was `#203b2a` | `status().success_background` |
| `--err-text` | `#ff7b72` | Δ `error` (1248) was `#f44747` (D5) | `status().error` (status.rs:28) |
| `--err` | `#f44747` | Δ `error.border` (1254) was `#80383e` | `status().error_border` (status.rs:30) |
| `--err-bg` | `#f4474724` | Δ `error.background` (1251) was `#56272b` | `status().error_background` (status.rs:29) |
| `--warn` / `--warn-text` | `#e2b13c` (D7) | `warning` (1348) (Driftwood `#ff8c00`) | `status().warning` (status.rs:78) |
| `--warn-bg` | `#3d3420` (amber, D7; tokens `#44321d`) | `warning.background` (1351) | `status().warning_background` |
| n/a | `#6b5a28` | `warning.border` (1354) | `status().warning_border` |
| `--info-bg` | `#538af924` | Δ `info.background` (1291) was `#233558` | `status().info_background` |
| n/a | `#538af9` | Δ `info.border` (1294) was `#2e4d89` | `status().info_border` |
| `--term-bg` | `#1e1f22` | Δ `terminal.background` (948) was `#282c34` | `colors().terminal_background` (:265) |
| `--diff-add-bg` | `#6db0832b` | Δ `editor.diff_hunk.added.background` (924) (unset in Driftwood) | `colors().editor_diff_hunk_added_background` (:249) |
| `--diff-del-bg` | `#f4474726` | Δ `editor.diff_hunk.deleted.background` (936) (unset) | `colors().editor_diff_hunk_deleted_background` (:255) |
| `--diff-add-word` | `#6db08361` | Δ `version_control.word_added` (1091) was `#98c37933` | `colors().version_control_word_added` (:339) |
| `--diff-del-word` | `#f447475c` | Δ `version_control.word_deleted` (1095) was `#e06c7533` | `colors().version_control_word_deleted` (:341) |
| `--syn-brace` | `#d8b860` | `accents[0]` (533) | `cx.theme().accents().0[0]` (`crates/theme/src/styles/accents.rs:12`) |
| `--syn-paren` | `#6cb463` | `accents[1]` | `cx.theme().accents().0[1]` |

Syntax (`style.syntax.<name>.color`; read with `cx.theme().syntax().style_for_name("<name>")`, `crates/syntax_theme/src/syntax_theme.rs:73`):

| Token | Value | Syntax names |
|---|---|---|
| `--syn-text` | `#abb2bf` | `primary`, `punctuation`, `operator`; also `editor.foreground` (845) |
| `--syn-kw` | `#c88da2` italic | `keyword` |
| `--syn-str` | `#98c379` | `string`, `text.literal` |
| `--syn-num` | `#d19a66` | `number`, `constant`, `boolean` |
| `--syn-fn` | `#61afef` | `function.builtin` (global function calls in the Main board) |
| `--syn-meth` | `#4fb3be` | `function`, `function.method` |
| `--syn-cls` | `#649fc4` | `type`, `constructor` |
| `--syn-ns` | `#63b7c0` | `namespace` |
| `--syn-key` | `#e5c07b` | `enum` |
| `--syn-com` | `#939aa6` (Δ was `#6b7280`, D8) | `comment`, `comment.doc` |
| `--syn-var` | `#ffb98b` kept (D8, Q2; tokens.css `#e8767f`) | `variable`, `variable.parameter` |
| `--syn-const` | `#d4886a` | `variable.builtin` (`$this`) |

Players (cursor, selections) and the VCS gutter colours have no token: copied unchanged from Driftwood.

### 4.2 Tokens without a theme key → `zenith_ui::tokens` (NEW `crates/zenith_ui/src/tokens.rs`)

Colours are `u32` (`0xRRGGBB`, or `0xRRGGBBAA` when the token has alpha) and turned into `Hsla` with `tokens::rgb(..)` / `tokens::rgba(..)`.

| Token | Rust constant | Value |
|---|---|---|
| `--bg-field` | `BG_FIELD` | `0x31343a` |
| `--primary` / `--primary-hover` | `PRIMARY` / `PRIMARY_HOVER` | `0x2f6be0` / `0x2a62d4` |
| (board 52 `.btn.pri.act` brightness .85) | `PRIMARY_ACTIVE` | `0x285bbe` |
| `--on-primary` | `ON_PRIMARY` | `0xffffff` |
| `--agent` / `--agent-bg` | `AGENT` / `AGENT_BG` | `0xff8b55` / `0xff7a3d24` |
| `--track-off` | `TRACK_OFF` | `0x4a4d54` |
| `--badge-bg` | `BADGE_BG` | `0x4a5b8c` |
| `--icon-dim` | `ICON_DIM` | `0x7d8bb0` |
| `--line-on-primary` / `-dim` | `LINE_ON_PRIMARY` / `LINE_ON_PRIMARY_DIM` | `0xffffff66` / `0xffffff4d` |
| `--kbd-on-primary-bg` / `-line` | `KBD_ON_PRIMARY_BG` / `KBD_ON_PRIMARY_LINE` | `0x00000038` / `0xffffff40` |
| `--row-tint` | `ROW_TINT` | `0xffffff0a` |
| `--focus-halo` | `FOCUS_HALO` | `0x538af959` |
| `--active-ghost` (board 52 `.btn.gho.act`) | `ACTIVE_GHOST` | `0xffffff24` |
| `--active-danger` (board 52 `.btn.dan.act`) | `ACTIVE_DANGER` | `0xf4474742` |
| `--err-soft` / `--err-soft-2` | `ERR_SOFT` / `ERR_SOFT_2` | `0xff8a8a` / `0xff8f8f` |
| `--ok-soft`, `--warn-soft`, `--warn-soft-2` | `OK_SOFT`, `WARN_SOFT`, `WARN_SOFT_2` | `0x8fd0a4`, `0xffb25e`, `0xffb866` |
| `--ok-bg-2`, `--err-bg-2`, `--err-bg-3` | `OK_BG_2`, `ERR_BG_2`, `ERR_BG_3` | `0x6db08329`, `0xf4474729`, `0xf447471f` |
| `--diff-mod-bg` / `--diff-mod-word` | `DIFF_MOD_BG` / `DIFF_MOD_WORD` | `0x538af92b` / `0x538af961` |
| `--conflict-bg` / `--conflict-word` | `CONFLICT_BG` / `CONFLICT_WORD` | `0xff8c002b` / `0xff8c0057` |
| `--stop-bg` / `--stop-line` | `STOP_BG` / `STOP_LINE` | `0x538af94d` / `0x538af9bf` |
| `--client-bg` | `CLIENT_BG` | `0x538af92e` |
| `--syn-kw-2` | `SYN_KW_2` | `0xc678dd` |
| `--alt-kw/str/fn/var/com` | `ALT_KW`, `ALT_STR`, `ALT_FN`, `ALT_VAR`, `ALT_COM` | `0xcf8e6d`, `0x6aab73`, `0x56a8f5`, `0xc77dbb`, `0x7a7e85` |
| `--av-1..3` | `AVATAR` (array) | `[0x8a4a7c, 0x4a7c6a, 0x7c6a4a]` |
| `--brand-a/b` | `BRAND_A` / `BRAND_B` | `0xe8326a` / `0x2a7de1` |
| `--logo-deep/mid/spark` | `LOGO_DEEP`, `LOGO_MID`, `LOGO_SPARK` | `0x1b1446`, `0x2a1d6b`, `0xfff4d6` |
| `--lang-php/js/sh/http/ts` | `LANG_PHP`, `LANG_JS`, `LANG_SH`, `LANG_HTTP`, `LANG_TS` | `0x7e57c2`, `0xd8b860`, `0x7cbf92`, `0x4fb3be`, `0x50a8ff` |
| `--flame-core/plugin/vendor/internal` | `FLAME_CORE`, `FLAME_PLUGIN`, `FLAME_VENDOR`, `FLAME_INTERNAL` | `0x2e4f94`, `0x8a4a22`, `0x4a4d55`, `0x2f6a46` |
| `--scrim` | `SCRIM` | `0x1314169e` (not applied: upstream modal layer draws its own dim, Q6) |
| `--r-window` .. `--r-hair` | `R_WINDOW 12`, `R_MODAL 12`, `R_ISLAND 10`, `R_POPOVER 10`, `R_CARD 8`, `R_RAIL 7`, `R_SEARCH 7`, `R_CTL 6`, `R_BADGE 5`, `R_KEY 4`, `R_PILL 999`, `R_HAIR 2` | `Pixels` (`px(..)`) |
| `--h-titlebar` .. `--w-modal` | `H_TITLEBAR 42`, `W_RAIL 40`, `RAIL_BTN 30`, `GAP_ISLAND 5`, `H_TAB 36`, `H_CRUMB 28`, `H_STATUS 26`, `H_ROW 24`, `H_PANEL_HEAD 36`, `W_PANEL 300`, `H_BTN 24`, `H_BTN_LG 32`, `H_PILL 20`, `H_INPUT 26`, `W_MODAL 640` | `Rems` (`rems(px / 16.)`) |
| (board 55 dialog) | `W_DIALOG 560` | `Rems` |
| `--fs-caps` .. `--fs-display`, `--fs-code` | `FS_CAPS 11`, `FS_PILL 11`, `FS_SMALL 12`, `FS_BASE 13`, `FS_HEAD 14`, `FS_TITLE 16`, `FS_DISPLAY 20`, `FS_CODE 13.5` | `Rems` |
| `--lh-code` | `LH_CODE 24` | `Rems` |
| `--track-caps` | `TRACK_CAPS_EM 0.06` | `f32`, unused: GPUI has no letter spacing (Risk R4) |
| `--dur-*`, `--delay-tooltip` | `DUR_SPIN 750ms`, `DUR_POP 120ms`, `DUR_DIALOG_IN 150ms`, `DUR_DIALOG_OUT 100ms`, `DUR_TOAST 200ms`, `DELAY_TOOLTIP 500ms`, `DUR_PULSE 1600ms` (MOTION.md running dot) | `std::time::Duration` |
| `--ease-out` | `ease_out()` → `gpui::ease_out_quint()` (`crates/gpui/src/elements/animation.rs:565`); cubic-bezier(.23,1,.32,1) is an ease-out-quint curve | fn |
| `--shadow-pop`, `-float`, `-dialog`, `-dialog-lg`, `-menu` | `shadow_pop()`, `shadow_float()`, `shadow_dialog()`, `shadow_dialog_lg()`, `shadow_menu()` → `Vec<gpui::BoxShadow>` | fn |
| `--ring-island`, `--ring-border`, `--ring-gap` | not constants: draw a 1 px border with `colors().border` / `colors().border_variant`; ring-gap is UI-01 `FocusRing` | n/a |
| `@media (prefers-contrast:more)` ring 3 px | `focus_ring_width(cx)` → `px(3.)` when `is_high_contrast(cx)`, else `px(2.)` | fn |

### 4.3 UI defaults (settings) and fixed sizes

| Board value | Today | Controlled by | Owner |
|---|---|---|---|
| UI font Inter | Inter | `ui_font_family` `default.json:76` | BUILT |
| UI text 13 | 14 (`Label` default) at `ui_font_size` 16 | `ui_font_size` = rem size | D4: kit uses `FS_BASE`; Q4 |
| Editor Mono 13.5 / 24 | Mono 17 / 1.8 | `buffer_font_size` `default.json:57`, `buffer_line_height` `:70` | Q3 (no change) |
| Row 24 | 24 (`h_6`) | `project_panel.rs:6864`; `project_panel.entry_spacing` setting | BUILT |
| Tab 36 | 32 | fixed: `crates/ui/src/components/tab.rs:83-85` | UI-04 |
| Title bar 42 | 40 | fixed: `crates/ui/src/utils/constants.rs:17-19` | UI-02 |
| Status bar 26 | about 30 | fixed: `crates/workspace/src/status_bar.rs:152` | UI-05 |
| Panel head 36, rail 40 / 30 | built in `zenith_rails` | `zenith_rails` | UI-03 |
| Islands r10, gap 5, ring | equal | `workspace.rs:9312-9333`, `dock.rs:1366` | BUILT (UI-03) |
| Tooltip delay 500 ms | 500 ms | fixed: `crates/gpui/src/elements/div.rs:53` | BUILT |

## 5. Build chunks

Gate preamble for every chunk (exact):
```
export CARGO_INCREMENTAL=0 DEVELOPER_DIR=/Applications/Xcode-27.2.0.app/Contents/Developer CARGO_TARGET_DIR=/Users/radiustheme/GithubRepos/zed/target
df -h ~        # stop if less than 30 GiB free
```
Fork rule: any source edit ⇒ README.md must start with the `> [!IMPORTANT]` review line (fork `CLAUDE.md` hard rule). If it is already there, leave it.

### Chunk 0.1: `zenith_ui` crate with `tokens`

- Goal: the crate exists, holds every §4.2 constant, and is tested.
- Files: NEW `crates/zenith_ui/Cargo.toml`, NEW `crates/zenith_ui/src/zenith_ui.rs`, NEW `crates/zenith_ui/src/tokens.rs`, symlink `crates/zenith_ui/LICENSE-GPL`; EDIT root `Cargo.toml` (2 lines).
- Steps:
  1. From the fork root run `script/new-crate zenith_ui` (`script/new-crate:1-80`; GPL by default, makes the `LICENSE-GPL` symlink and `[lib] path`).
  2. Replace `crates/zenith_ui/Cargo.toml` with:
     ```toml
     [package]
     name = "zenith_ui"
     version = "0.1.0"
     edition.workspace = true
     publish.workspace = true
     license = "GPL-3.0-or-later"

     [lints]
     workspace = true

     [lib]
     path = "src/zenith_ui.rs"
     doctest = false

     [dependencies]
     gpui.workspace = true
     theme.workspace = true
     ui.workspace = true

     [dev-dependencies]
     assets.workspace = true
     gpui = { workspace = true, features = ["test-support"] }
     settings = { workspace = true, features = ["test-support"] }
     theme_settings.workspace = true
     ```
     (UI-01 adds `menu`, `ui_input`, `settings` to `[dependencies]` later; do not add them now.)
  3. Root `Cargo.toml`: after the anchor line `    "crates/zenith_title_bar",` insert `    "crates/zenith_ui",` (members). After the anchor line `zenith_title_bar = { path = "crates/zenith_title_bar" }` insert `zenith_ui = { path = "crates/zenith_ui" }`.
  4. `crates/zenith_ui/src/zenith_ui.rs`:
     ```rust
     //! Zenith's design tokens (UI-00) and shared UI kit (UI-01).
     //! Colours with a theme key come from `cx.theme()`; this crate holds the rest.
     pub mod tokens;
     ```
  5. `crates/zenith_ui/src/tokens.rs`: write every row of §4.2 in this shape (values exactly as the table):
     ```rust
     //! Tokens from project-docs/mockups/claude-design-v3/tokens.css that have no theme key.
     //! A token with a theme key is read from `cx.theme()` (UI-00 §4.1), never from here.
     use gpui::{App, BoxShadow, Hsla, Pixels, Rems, px, rems};
     use std::time::Duration;
     use theme::ActiveTheme as _;

     /// `0xRRGGBB` → colour.
     pub fn rgb(hex: u32) -> Hsla { gpui::rgb(hex).into() }
     /// `0xRRGGBBAA` → colour.
     pub fn rgba(hex: u32) -> Hsla { gpui::rgba(hex).into() }
     const fn r(px: f32) -> Rems { rems(px / 16.) }

     pub const BG_FIELD: u32 = 0x31343a;
     pub const PRIMARY: u32 = 0x2f6be0;
     // ... every colour row of §4.2 ...
     pub const AVATAR: [u32; 3] = [0x8a4a7c, 0x4a7c6a, 0x7c6a4a];

     pub const R_CTL: Pixels = px(6.);
     // ... every radius ...
     pub const H_ROW: Rems = r(24.);
     // ... every size, W_DIALOG = r(560.) ...
     pub const FS_BASE: Rems = r(13.);
     pub const FS_CODE: Rems = r(13.5);
     // ... every font size, LH_CODE = r(24.) ...
     pub const TRACK_CAPS_EM: f32 = 0.06;

     pub const DUR_SPIN: Duration = Duration::from_millis(750);
     pub const DUR_POP: Duration = Duration::from_millis(120);
     pub const DUR_DIALOG_IN: Duration = Duration::from_millis(150);
     pub const DUR_DIALOG_OUT: Duration = Duration::from_millis(100);
     pub const DUR_TOAST: Duration = Duration::from_millis(200);
     pub const DELAY_TOOLTIP: Duration = Duration::from_millis(500);
     pub const DUR_PULSE: Duration = Duration::from_millis(1600);

     /// `--ease-out` cubic-bezier(.23,1,.32,1): an ease-out-quint curve.
     pub fn ease_out() -> impl Fn(f32) -> f32 { gpui::ease_out_quint() }

     fn shadow(y: f32, blur: f32, alpha: u32) -> Vec<BoxShadow> {
         vec![BoxShadow::new(px(0.), px(y), rgba(alpha)).blur_radius(px(blur))]
     }
     /// `--shadow-pop` 0 12px 36px rgba(0,0,0,.5)
     pub fn shadow_pop() -> Vec<BoxShadow> { shadow(12., 36., 0x00000080) }
     /// `--shadow-float` 0 18px 48px rgba(0,0,0,.6)
     pub fn shadow_float() -> Vec<BoxShadow> { shadow(18., 48., 0x00000099) }
     /// `--shadow-dialog`: board 0 24px 64px rgba(0,0,0,.6), replaced 2026-12-04 by two tight layers
     /// 0 1px 2px rgba(0,0,0,.3), 0 4px 12px rgba(0,0,0,.25)
     pub fn shadow_dialog() -> Vec<BoxShadow> { /* two `shadow(..)` layers */ }
     /// `--shadow-dialog-lg` 0 24px 70px rgba(0,0,0,.6)
     pub fn shadow_dialog_lg() -> Vec<BoxShadow> { shadow(24., 70., 0x00000099) }
     /// `--shadow-menu` 0 12px 32px rgba(0,0,0,.5)
     pub fn shadow_menu() -> Vec<BoxShadow> { shadow(12., 32., 0x00000080) }

     /// "Zenith Dark High Contrast" stands in for macOS Increase Contrast (UI-00 D6).
     // shortcut: matches the theme name, as GPUI exposes no contrast flag; upgrade when it does.
     pub fn is_high_contrast(cx: &App) -> bool { cx.theme().name.ends_with("High Contrast") }
     /// 2 px, or 3 px under high contrast (tokens.css `prefers-contrast:more`).
     pub fn focus_ring_width(cx: &App) -> Pixels { if is_high_contrast(cx) { px(3.) } else { px(2.) } }
     ```
     APIs: `gpui::rgb`/`rgba` `crates/gpui/src/color.rs:14,20` (not `const`, hence `u32` constants); `rems`/`px` are `const fn` (`crates/gpui/src/geometry.rs:3834,3847`); `BoxShadow::new` + `.blur_radius` `crates/gpui/src/style.rs:349-383`; `ease_out_quint` re-exported at the gpui root (`animation.rs:10`); `Theme.name` `crates/theme/src/theme.rs:241`.
  6. Tests at the end of `tokens.rs`:
     ```rust
     #[cfg(test)]
     mod tests {
         use super::*;
         #[test]
         fn test_alpha_tokens_match_css() {
             // tokens.css: --agent-bg rgba(255,122,61,.14); --scrim rgba(19,20,22,.62)
             assert_eq!(rgba(AGENT_BG), rgba(0xff7a3d24));
             assert!((rgba(AGENT_BG).a - 0.14).abs() < 0.005);
             assert!((rgba(SCRIM).a - 0.62).abs() < 0.005);
         }
         #[test]
         fn test_sizes_are_16px_rems() {
             assert_eq!(H_ROW, rems(1.5));
             assert_eq!(H_TITLEBAR, rems(2.625));
             assert_eq!(FS_BASE, rems(0.8125));
         }
         #[test]
         fn test_shadow_pop_matches_css() {
             let s = shadow_pop();
             assert_eq!(s.len(), 1);
             assert_eq!(s[0].offset.y, px(12.));
             assert_eq!(s[0].blur_radius, px(36.));
         }
     }
     ```
- Gate: `cargo check -p zenith_ui` ; `cargo nextest run -p zenith_ui` ; `cargo clippy -p zenith_ui --tests -- -D warnings` ; `git -C ~/GithubRepos/zed diff --numstat develop...HEAD -- . ':!crates/zenith*' ':!assets/keymaps/zenith.json' ':!project-docs'` shows only `Cargo.toml 2 0`.
- Commit: `feat(zenith_ui): design tokens from the v3 mockups`
- Done when: the three tests pass; no other crate changed.

### Chunk 0.2: `Zenith Dark` and `Zenith Dark High Contrast` themes

- Goal: both themes are bundled and match §4.1.
- Files: NEW `assets/themes/zenith/zenith.json`, NEW `assets/themes/zenith/LICENSE` (copy of `assets/themes/archipelago/LICENSE`, MIT, because the file derives from Driftwood); NEW `crates/zenith_ui/src/theme_tests.rs`; EDIT `crates/zenith_ui/src/zenith_ui.rs` (one `mod` line); EDIT `assets/themes/LICENSES` (append an entry after the Driftwood one at line 285, same format: `## Zenith Dark (derived from Driftwood, Archipelago)` + the same MIT text; `script/generate-licenses:22` cats this file).
- Steps:
  1. Generate the JSON once with this script, run from the fork root (scratch file, do not commit the script):
     ```python
     import json, copy
     src = json.load(open("assets/themes/archipelago/archipelago.json"))
     drift = next(t for t in src["themes"] if t["name"] == "Driftwood")
     dark = copy.deepcopy(drift); dark["name"] = "Zenith Dark"
     s = dark["style"]
     s.update({
       "border.focused": "#538af9", "text.placeholder": "#9a9da4",
       "text.disabled": "#6b6e75", "icon.disabled": "#6b6e75",
       "element.hover": "#ffffff14", "ghost_element.hover": "#ffffff14",
       "link_text.hover": "#a9c4ff",
       "editor.active_line.background": "#ffffff0f", "editor.highlighted_line.background": "#ffffff0f",
       "editor.indent_guide": "#373b43", "editor.indent_guide_active": "#4b505a",
       "search.match_background": "#538af94d", "terminal.background": "#1e1f22",
       "error": "#ff7b72", "error.border": "#f44747", "error.background": "#f4474724",
       "warning": "#e2b13c", "warning.background": "#3d3420", "warning.border": "#6b5a28",
       "success.background": "#6db08324",
       "info": "#8fb6ff", "info.background": "#538af924", "info.border": "#538af9",
       "editor.diff_hunk.added.background": "#6db0832b", "editor.diff_hunk.deleted.background": "#f4474726",
       "version_control.word_added": "#6db08361", "version_control.word_deleted": "#f447475c",
     })
     s["syntax"]["comment"]["color"] = "#939aa6"
     s["syntax"]["comment.doc"]["color"] = "#939aa6"
     hc = copy.deepcopy(dark); hc["name"] = "Zenith Dark High Contrast"
     hc["style"].update({
       "border.variant": "#5a5d63", "text.muted": "#d2d5db", "text.placeholder": "#c4c7cd",
       "text.disabled": "#9498a0", "icon.disabled": "#9498a0", "editor.line_number": "#9aa2b2",
     })
     out = {"$schema": src["$schema"], "name": "Zenith", "author": "Zenith", "themes": [dark, hc]}
     json.dump(out, open("assets/themes/zenith/zenith.json", "w"), indent=2)
     open("assets/themes/zenith/zenith.json", "a").write("\n")
     ```
     (`$schema` is kept as in `archipelago.json:2`: an internal schema URI, not user-visible; fork-findings.md:23 keep-list.)
  2. `zenith_ui.rs`: add `#[cfg(test)] mod theme_tests;`.
  3. `crates/zenith_ui/src/theme_tests.rs` (init pattern copied from `crates/zenith_welcome/src/zenith_welcome.rs:135-143`):
     ```rust
     use gpui::{Hsla, TestAppContext, rgb, rgba};
     use settings::SettingsStore;
     use theme::ThemeRegistry;

     fn init(cx: &mut TestAppContext) {
         cx.update(|cx| {
             let store = SettingsStore::test(cx); // separate line: set_global(SettingsStore::test(cx)) borrows cx twice
             cx.set_global(store);
             theme_settings::init(theme::LoadThemes::All(Box::new(assets::Assets)), cx);
         });
     }
     fn c(hex: u32) -> Hsla { rgb(hex).into() }
     fn ca(hex: u32) -> Hsla { rgba(hex).into() }

     #[gpui::test]
     fn test_zenith_dark_matches_tokens(cx: &mut TestAppContext) {
         init(cx);
         cx.update(|cx| {
             let t = ThemeRegistry::global(cx).get("Zenith Dark").expect("Zenith Dark bundled");
             assert_eq!(t.appearance, theme::Appearance::Dark);
             let (k, s) = (t.colors(), t.status());
             assert_eq!(k.background, c(0x2b2d30));
             assert_eq!(k.border, c(0x1e1f22));
             assert_eq!(k.border_variant, c(0x393b40));
             assert_eq!(k.border_focused, c(0x538af9));
             assert_eq!(k.text_placeholder, c(0x9a9da4));
             assert_eq!(k.text_disabled, c(0x6b6e75));
             assert_eq!(k.editor_background, c(0x282c34));
             assert_eq!(k.search_match_background, ca(0x538af94d));
             assert_eq!(s.error, c(0xff7b72));
             assert_eq!(s.error_border, c(0xf44747));
             assert_eq!(s.warning, c(0xe2b13c));
             assert_eq!(s.info, c(0x8fb6ff));
             let comment = t.syntax().style_for_name("comment").and_then(|h| h.color);
             assert_eq!(comment, Some(c(0x939aa6)));
         });
     }

     #[gpui::test]
     fn test_high_contrast_raises_text_and_borders(cx: &mut TestAppContext) {
         init(cx);
         cx.update(|cx| {
             let t = ThemeRegistry::global(cx).get("Zenith Dark High Contrast").expect("bundled");
             assert_eq!(t.colors().border_variant, c(0x5a5d63));
             assert_eq!(t.colors().text_muted, c(0xd2d5db));
             assert_eq!(t.colors().text_placeholder, c(0xc4c7cd));
             assert_eq!(t.colors().editor_line_number, c(0x9aa2b2));
             assert_eq!(t.colors().background, c(0x2b2d30));
         });
     }
     ```
     APIs: `ThemeRegistry::get` `crates/theme/src/registry.rs:215`; `Theme::colors/status/syntax` `crates/theme/src/theme.rs:269,281,275`; `SyntaxTheme::style_for_name` `crates/syntax_theme/src/syntax_theme.rs:73`.
- Gate: `jq empty assets/themes/zenith/zenith.json` ; `cargo nextest run -p zenith_ui` ; `cargo clippy -p zenith_ui --tests -- -D warnings`.
- Commit: `feat(zenith_ui): bundle Zenith Dark and Zenith Dark High Contrast themes`
- Done when: both tests pass; deleting any one `s.update` key from the script makes `test_zenith_dark_matches_tokens` fail (check one by hand).

### Chunk 0.3: Zenith Dark becomes the default (needs the owner's "go", Q1)

- Goal: a fresh profile opens in Zenith Dark. Driftwood stays bundled with its overrides.
- Files: EDIT `assets/settings/default.json` (1 line), `assets/settings/initial_user_settings.json` (1 line), `crates/zenith_welcome/src/zenith_welcome.rs` (test, 2 lines).
- Steps:
  1. `default.json`: anchor `    "dark": "Driftwood",` inside the top `"theme"` block (line 12) → `    "dark": "Zenith Dark",`. Leave `theme_overrides.Driftwood` (lines 15-24) unchanged.
  2. `initial_user_settings.json`: anchor `    "dark": "Driftwood",` (line 39) → `    "dark": "Zenith Dark",`.
  3. `zenith_welcome.rs` test `test_driftwood_is_bundled_default_dark` (line 149): keep its Driftwood-bundled assert; change `assert!(defaults.contains(r#""dark": "Driftwood""#));` (line 158) to `assert!(defaults.contains(r#""dark": "Zenith Dark""#));` and rename the test to `test_driftwood_bundled_and_zenith_dark_default`. This changes a test contract, so it ships only with the owner's "go" on Q1 (workflow rule: tests are the contract). `test_driftwood_warning_is_not_agent_orange` (line 197) stays unchanged and must still pass.
- Gate: `cargo nextest run -p zenith_welcome -p zenith_ui -p theme_settings -p settings` (default.json changed ⇒ touched crates' tests, CLAUDE.md fork reflex) ; `cargo check -p zenith`.
- Commit: `feat(zenith_ui): Zenith Dark is the default dark theme`
- Done when: tests pass; on a machine whose user settings have no `theme` key, Settings → Theme shows "Zenith Dark" selected (owner checks; the owner's own settings may pin Driftwood, R5).

## 6. Upstream hooks

| File | Anchor | Inserted / changed | Why not in a zenith crate |
|---|---|---|---|
| `Cargo.toml` | `    "crates/zenith_title_bar",` | `    "crates/zenith_ui",` | workspace `members` is explicit |
| `Cargo.toml` | `zenith_title_bar = { path = "crates/zenith_title_bar" }` | `zenith_ui = { path = "crates/zenith_ui" }` | `[workspace.dependencies]` |
| `assets/settings/default.json` | `    "dark": "Driftwood",` | `"Zenith Dark"` | the default theme is a setting |
| `assets/settings/initial_user_settings.json` | `    "dark": "Driftwood",` | `"Zenith Dark"` | first-run user file |

Total: 4 upstream lines (≤ 5). New files under `assets/themes/zenith/` are not upstream edits.

## 7. Visual acceptance

Owner, on `cargo run` or the DMG, with Settings → Theme = "Zenith Dark", next to `52-controls-states.png` and the Main board:
1. Window, panels, title and status bar `#2b2d30`; editor `#282c34`; island ring `#1e1f22` (sample pixels).
2. A comment in a PHP file reads `#939aa6` (lighter than Driftwood's grey).
3. A failing diagnostic label in the Problems panel is `#ff7b72`; the squiggle is `#ff7b72` too (D5).
4. A warning diagnostic is amber `#e2b13c`, never orange.
5. Find in file: match background is translucent blue, not slate.
6. Terminal background `#1e1f22`.
7. Theme "Zenith Dark High Contrast": muted text, placeholders and line numbers visibly brighter; dividers lighter (`#5a5d63`).
8. Keyboard: Tab into the Switch in Settings → its focus border is `#538af9` (border.focused).

## 8. Risks and pitfalls

- R1. Changing `default.json` can break upstream tests that assume old defaults (fork-findings.md:34). Run the crates listed in Chunk 0.3 gate; if an upstream test fails on the theme name, pin the old value inside that test the way fork-findings.md:34 describes. Never delete the test.
- R2. `error` = `#ff7b72` makes squiggles slightly lighter than the board's `#f44747`. Deliberate (D5). Do not "fix" it back.
- R3. A weak model may hand-edit the 400-line JSON. Use the script; it is reproducible and keeps Driftwood's other keys identical.
- R4. GPUI has no letter-spacing; caps labels (`--track-caps .06em`) render without tracking. Accept.
- R5. Users who already have `"theme": "Driftwood"` in their own settings keep Driftwood. That is correct; the owner switches by hand.
- Reviewers: chunk 0.1 `code-reviewer` (Sonnet, T1); chunk 0.2 `code-reviewer` + `accessibility-engineer` (contrast values); chunk 0.3 `code-reviewer` (test change is visible in the diff).
- Plan doc fixes (docs-editor): plan 15 `ui` row → "moved to `zenith_ui` (UI-00 D2)"; plan 34 step 1 → "default theme Zenith Dark (UI-00)" once 0.3 lands; `.claude/agents/gpui-ui-engineer.md:7,83` "shared widgets in `zenith_core::ui`" → `zenith_ui`; tokens.css `--warn*`, `--syn-var` per Q1/Q2.

## 9. Builder prompt (paste-ready)

```
You are a Rust/GPUI implementer on Zenith, a Zed fork. Repo: /Users/radiustheme/GithubRepos/zed.
Create branch ui/00-design-tokens from develop. Follow ONLY
/private/tmp/claude-501/-Users-radiustheme-GithubRepos-zenith/a39798fb-dce7-41b3-a77c-6b4f64884a39/scratchpad/ui-plans/UI-00-design-tokens-theme.md,
chunk 0.1 now (repeat later for 0.2; 0.3 only after the owner says "go").
Fork rules:
- New code only in crates/zenith_* (GPL-3.0-or-later). Upstream files: only the lines in §6 of the plan.
- Nothing user-visible says "Zed".
- Any source edit: README.md must start with the "> [!IMPORTANT]" review line; add it if missing, never remove it.
- Changed assets/settings/default.json => run the tests the plan lists.
- Never delete, skip or weaken a test. Never push. Commit with the exact message in the plan.
- If an API in the plan does not compile, stop and report the error and the line; do not guess another API.
Gates (run unpiped, report each exit code):
export CARGO_INCREMENTAL=0 DEVELOPER_DIR=/Applications/Xcode-27.2.0.app/Contents/Developer CARGO_TARGET_DIR=/Users/radiustheme/GithubRepos/zed/target
df -h ~   (stop if < 30 GiB free)
cargo check -p zenith_ui ; cargo nextest run -p zenith_ui ; cargo clippy -p zenith_ui --tests -- -D warnings
Report: files changed, each gate command with exit code, upstream lines touched (git diff --numstat), anything you could not do.
```

## 10. Open questions for the owner

1. **Default theme and warning hue.** Ship "Zenith Dark" as default (Chunk 0.3 changes one test's expected theme name)? And keep amber warnings `#e2b13c` (plan 34 rule) instead of tokens.css `--warn #ff8c00`? Recommendation: yes and yes; then update tokens.css `--warn`, `--warn-text`, `--warn-bg` to the amber values so boards and app agree.
2. **Variable colour.** Driftwood and the Main board use `#ffb98b` for `$variables`; tokens.css `--syn-var` is `#e8767f` and 36 v3 boards use it (its "resolved conflicts" note even says `#e06c75`). Recommendation: keep `#ffb98b` (what you see today, 8.4:1) and fix tokens.css.
3. **Editor font.** Boards draw code at 13.5 / 24 px; your default is JetBrains Mono 17 / 1.8. Recommendation: keep 17 / 1.8 (your profile; same 1.8 ratio); treat boards as scaled illustrations.
4. **UI text 14 vs 13.** Upstream chrome (menus, panels) stays at 14 px because `ui_font_size` is the rem size; only kit components use 13. Recommendation: accept; `ui_font_size` 15 would shrink every upstream size by 6 %.
5. **Increase Contrast auto-switch.** macOS setting is not exposed by GPUI. Recommendation: later, a small `zenith_ui` startup check via `objc2_app_kit` `NSWorkspace.accessibilityDisplayShouldIncreaseContrast` that sets the HC theme when the user has not chosen one; not in this plan.
6. **Dialog scrim.** Upstream dims behind modals with `elevated_surface_background` at 80 % (`crates/workspace/src/modal_layer.rs:300-303`), not `--scrim rgba(19,20,22,.62)`. Recommendation: accept now; an upstream-PR candidate is a theme key for the modal scrim.
7. **Terminal background `#1e1f22`** (boards 28/30/36) instead of the editor colour. Recommendation: yes (in Chunk 0.2); say no if you prefer the terminal to match the editor.
8. **Menu and popover background.** Board 52 menus use `--bg-window #2b2d30` plus a shadow; upstream menus, popovers and tooltips use `elevated_surface.background`, which Driftwood (and so Zenith Dark) sets to `#393b40`. Recommendation: keep `#393b40` (menus stay distinct over panels of the same colour); say if you want the board look, then Chunk 0.2 adds `"elevated_surface.background": "#2b2d30"`.
