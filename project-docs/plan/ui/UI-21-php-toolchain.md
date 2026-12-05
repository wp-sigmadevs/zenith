# UI-21 — PHP toolchain (install banner, status item, tools popover)

| | |
|---|---|
| Boards | v3 `g3-php/22-php-toolchain.html` + `.png`, shared CSS `g3-php/chrome.css` |
| Feature plan | project-docs/plan/35-php-toolchain.md (M1a, M1b, M2a, M2b built; M3 to M5 open) |
| Depends on | UI-00 (0.1 crate `zenith_ui` + tokens, 0.2 Zenith Dark), UI-01 (1.1 focus, 1.2 `ZButton`, 1.3 `Badge`/`Progress`/`Spinner`, 1.6 surfaces). UI-05 (status bar) for the shared status-item focus ring, see Q4. |
| Tier | T1. Chunk 21.2 is T2 (it parses project-controlled `vendor/composer/installed.json`) and chunk 21.3 is T2 (process spawning + parsing Composer output). |
| Size | L, 6 chunks, about 16 builder-hours |
| Upstream lines | 0 |
| Crates | `zenith_ui` (existing after UI-00/01: two additions), `zenith_php_tools` (existing) |

Verified against `~/GithubRepos/zed`, branch `develop` @ `e18075c028`. All `path:line` below are in that checkout.

## 1. Target (what the board shows)

Shared measurements (from `chrome.css` and the board `<style>`):

- **Offer banner** (`.ban`): 440 px wide (the workspace notification column is `w_112` = 448 px, `crates/workspace/src/workspace.rs:7227`, so the card fills it), bg `--bg-window`, radius `--r-popover` 10, ring border + `--shadow-pop`, padding 14 14 12, gap 12. Icon tile 32×32, radius `--r-ctl` 6, bg `--tab-active`, icon `--accent-text`. Title `--fs-base` 13 semibold, margin-bottom 4. Body `--fs-small` 12, `--text-2`, line-height 1.5. Actions row margin-top 12, gap 8. Close button 24×24, `--text-3`, top right.
  - Strings: title "Set up WordPress PHP tools?", body "Zenith can install PHPCS with the WordPress standards and PHPStan into its own folder (≈ 15 MB). Your global Composer, PATH and shell profile stay untouched.", buttons **Install** (primary, focus ring shown), **Not now** (secondary), **Never** (ghost, accent text). Tab order: Install, Not now, Never, close.
- **Status item** (`.si` in `.sb`): height 22, padding 0 6, radius 6, gap 6, `--fs-small` 12, `--text-2`. Six states, icon + text, never colour alone:
  1. ok: check-circle + "PHP 8.3 · 5 of 5 tools"
  2. missing: warning + "PHP 8.3 · 2 tools missing"
  3. installing: spinner + "Installing PHP tools… 3/5"
  4. failed: x-circle + "PHP tools: install failed"
  5. no PHP: ban + "No PHP found"
  6. untrusted: lock + "PHP 8.3 · tools off (untrusted)"
  - Focus: 2 px `--accent` ring around the item. Shortcut hint "⌥⌘P" is a board placeholder (Q3).
- **Popover** (`.pop.tp`): 478 px wide, opens above the status item. Header (`.tph`) padding 10 12 8 14, gap 8: wrench icon, "PHP tools" (`--fs-base` bold), profile pill (`.pill.acc`: "WordPress" / "Laravel" / "Plain PHP"), close X at the right.
  - Row (`.tprow`): padding 8 14, gap 10, min-height 46, top-aligned. Tile 28×28, radius 6, bg `--bg-field`, text = 700 `--fs-pill` 11 mono `--text-2` ("PHP", "CMP", "CS", "CBF", "STN", "PNT", "FIX", "SWP"). Line 1 height 20, gap 8: name (600, 13), version (mono 12, `--text-2`), source pill. Line 2: path, mono 12, `--text-3`, one line with ellipsis. Optional right slot (row "Install" primary button, or "Done" ok pill).
  - Dim row (`.tprow.dim`): name in `--text-2`, line 2 "Laravel profile only" style text.
  - Divider (`.hr`): 1 px `--bg-ring`, margin 4 0, between the PHP/Composer block and the tools.
  - Footer (`.tpf`): padding 8 12, gap 6, top border 1 px `--bg-ring`, wraps. Buttons 24 px (`--h-btn`).
  - Source pills (`.pill`, h 20, radius 999, 11 px, 500): "Project" (acc, folder icon), "Zenith managed" (ok, box icon), "System PATH" (neutral, terminal icon), "Not in profile" (neutral, minus icon), "Not found" (warn, warning icon), "Installing" (acc, spinner), "Queued" (neutral, clock), "Done" (ok, check). PHP source pill: "Herd" / "Homebrew" (neutral, no icon).
- **Popover variants**:
  - A WordPress all resolved: PHP 8.3.12 Herd; Composer 2.8.4 "· Zenith managed (SHA-256 verified)"; PHPCS 3.13.2 "· WPCS 3.1.0" Project; PHPCBF 3.13.2 Project; PHPStan 2.1.8 "· wordpress ext" Zenith managed; Pint Not in profile "Laravel profile only"; PHP CS Fixer 3.64.0 System PATH. Footer: Copy report, Update, Reinstall, Show log (ghost, terminal icon), ⋮.
  - B Laravel, one missing: PHPStan 2.1.8 "· larastan 3.0" Not found, "Not in vendor/bin, Zenith folder or PATH", row button **Install**. Footer: Copy report, Update (disabled), **Install missing (1)** (primary, download icon).
  - C Installing: progress block "Installing 3 of 5 packages" + "60%" + 4 px bar (`.prog`, margin 0 14 6, fill `--accent`); package rows with Done / Installing / Queued pills; note "Safe to keep working. Nothing outside the Zenith folder changes."; footer Show log, Cancel.
  - D Install failed: error box (`.err-box`: margin 4 14 8, padding 10 12, radius 8, bg `--err-bg`, 1 px inset `--err`), title x-circle + "Install failed: Composer exited with code 2" (600, `--fs-head` 14, `--err`), log block (`.log`: mono 12 / 1.55, `--text-2`, bg `--bg-ring`, radius 6, padding 8 10) with Composer's text. Rows "Not found" + "Not installed". Footer Copy report, Show log, **Retry** (primary, refresh icon).
  - E No PHP: PHP "Not found", "Looked in Herd, Valet, Homebrew, PATH, .php-version and composer.json require.php (^8.2)."; tools "Not found" + "Needs PHP first". Footer Copy report, Choose binary…, **Get Herd** (primary, globe icon).
  - F Copy report: header copy icon + "Report copied" + ok pill "Copied to clipboard"; body = the report text in a `.log` block.
- **Banner variants** (same `.ban` card):
  - G untrusted: lock tile; "Tools are off in this untrusted project" / "Zenith offers nothing to download or run until you trust the folder. The offer appears after you choose Trust." / **Trust folder…** (primary, shield icon), Stay restricted.
  - H no PHP: ban tile (warn); "No PHP found on this Mac" / "PHP tools need a PHP binary. Zenith never installs PHP silently. Pick one of these, then reopen the project." / **Get Herd** (primary), Homebrew guide (secondary), Choose php binary… (ghost).
  - I after Never: ban tile (neutral); "WordPress tools: Never ask" / "Saved as profiles.wordpress: "never". You can still install from the status bar item." / Undo, Open settings.
- Decoration only: the window frame, project tree and code in section 1; the "Tab order …" caption; captions under the status items.

## 2. Today (verified in code)

| Element | Status | Where | Gap |
|---|---|---|---|
| Detection, resolve, managed folder, consent, install, remove, Composer download with SHA-256 | BUILT | `crates/zenith_php_tools/src/zenith_php_tools.rs:42-660` | none (logic) |
| Actions Status, Update, Reinstall, Remove, ShowInstallLog | BUILT | `zenith_php_tools.rs:676-690`, registered `:704-731` | none |
| Status item | PARTIAL | `PhpStatus` `zenith_php_tools.rs:822`, render `:944-984` (`ui::Button` "PHP 8.5" / "Installing PHP tools…" / "PHP: not found") | No icon, no tool count, no failed / untrusted states, no "3/5". |
| Popover host (anchor, open/close, focus restore, Tab wrap) | BUILT | `zenith_php_tools.rs:960-980` (`PopoverMenu` `BottomRight`), `status_view.rs:308-335` | none |
| Popover content | PARTIAL | `PhpStatusView` `crates/zenith_php_tools/src/status_view.rs:21`, rows `:160-223`, footer `:377-427` | Label column + path + bordered chip. No tiles, no versions, no Composer row, no profile pill, no "Not in profile", no row Install, no installing / failed / no-PHP / copied states. Footer is "PHP Settings…" + copy icon + ⋯ menu (Update, Reinstall, Remove, Show Install Log `:257-278`). |
| Tool versions (3.13.2, WPCS 3.1.0) | MISSING | `StatusReport` `zenith_php_tools.rs:357` has path + source only | Read `vendor/composer/installed.json` next to each tool (no tool is run). |
| Composer row | MISSING | `find_composer` `zenith_php_tools.rs:1004` exists, not in the report | Add path + source; version from `composer --version`. |
| PHP origin (Herd / Homebrew) | MISSING | `php_candidates` `:248` | Derive from the path. |
| Offer banner | PARTIAL | `maybe_offer` `zenith_php_tools.rs:1099-1170` (`MessageNotification`, buttons Install / Never, close = not now) | Board: title, icon tile, three buttons. `MessageNotification` has only primary + secondary (`crates/workspace/src/notifications.rs:754-839`). |
| Install progress | PARTIAL | `start_install` `:1178-1268`: notification "Installing PHP tools…", global `Installing(bool)` `:994` | No per-package progress; Composer runs with `.output()` (`run_command` `:1450`), so nothing streams. |
| Install failure | PARTIAL | `:1234-1261` notification with Composer text + Retry | No exit code in the title; failure is not kept for the popover/status item. |
| Untrusted banner (G) | MISSING | `maybe_offer` returns silently when untrusted (`should_offer` `:523`) | new, plus a refresh on `TrustedWorktreesEvent::Trusted`. |
| No PHP banner (H) | MISSING | `maybe_offer` returns when `php_path` is `None` (`:1124`) | new |
| After-Never banner (I) | MISSING | Never saves to `consent.json` (`save_consent` `:506`) and closes | new; "Saved as profiles.wordpress" is not true (it is `consent.json`), see Q5. |
| Valet / `.php-version` / `require.php` in "No PHP" text | OUT | not detected (`php_candidates` `:248`) | Feature work for plan 35, not UI. The text lists what is really searched. |
| Copy report format of board F | PARTIAL | `impl Display for StatusReport` `:411-432`; pinned by tests `zenith_php_tools.rs:2241-2250` and `:2317-2326` | Board's longer format would change a test: Q2. |
| Install shortcut ⌥⌘P | OUT | board placeholder | Q3 |

## 3. Decisions

- **D1. Our own notification view, not `MessageNotification`.** `workspace::notifications::Notification` is a public trait (`crates/workspace/src/notifications.rs:66-69`: `EventEmitter<DismissEvent> + EventEmitter<SuppressEvent> + Focusable + Render`) and `Workspace::show_notification` takes any `V: Notification` (`:97`). A fork view gives three buttons, an icon tile and a title with zero upstream lines. Rejected: patching `MessageNotification` for a third button (upstream file, more than one line).
- **D2. New kit pieces in `zenith_ui` (chunk 21.1).** UI-01 lacks (a) an icon on `Badge` and (b) a notification card with an icon tile. Added as `Badge::icon(IconName)`, `Badge::spinning()` and `NoticeCard` in `zenith_ui::surface`. `ToastCard` (UI-01) is 360 wide with a tone bar and no tile, so it does not match `.ban`. UI-22 to UI-25 reuse `Badge::icon`. If UI-18 lands an equivalent card first, use it and drop `NoticeCard` (Q6).
- **D3. Versions come from `vendor/composer/installed.json`, never by running a tool.** Running `phpcs --version` from a project's `vendor/bin` runs project code. Reading Composer's own JSON is safe if capped: `read_regular(path, 2 MiB)` (`zenith_php_tools.rs:78`, already used for `composer.json`). System tools with no `installed.json` show no version.
- **D4. Composer version = `php <composer> --version --no-plugins --no-interaction` with cwd = the managed root**, under `php_config::within_probe_timeout` (`php_config.rs:110`), so a project `composer.json` and its plugins are never loaded.
- **D5. Per-package progress by streaming Composer's stderr.** Composer 2 prints `  - Installing vendor/name (1.2.3): Extracting archive` per package. Count only a fixed list of tracked top-level packages per profile (5 WordPress, 3 Laravel, 2 plain PHP). Everything else Composer installs is not shown. Rejected: parsing `--format=json` (no such output for `install`).
- **D6. One install state global** `InstallState` replaces `Installing(bool)` (`zenith_php_tools.rs:994`): `Idle`, `Running { done, current }`, `Failed { title, output }`. The status item and the popover both read it. `installing(cx)` keeps its name and meaning so `manage` (`:1288-1414`) is untouched.
- **D7. "N of M tools"** = tools of the profile that resolve, over `Profile::expected_tools()` (`:193`): WordPress 3, Laravel 2, plain PHP 2. The board's "5 of 5" counts something not defined in plan 35 (Q7). "Missing" = expected tools that do not resolve.
- **D8. The popover keeps its debug selectors and the report text** that existing tests pin: `zenith-php-row {binary} = {short path | Not found}` (`status_view.rs:102`), `zenith-php-status-copy`, `zenith-php-status-view`. A tool that is "Not in profile" still has `= Not found` in its selector; only the visible text differs.
- **D9. Footer order follows the board** (Copy report, Update, Reinstall, Show log, ⋮). "PHP Settings…" moves into the ⋮ menu as its first entry, above "Remove PHP Tools". This changes the Tab stops from 3 to 5, so two tests need new expected values: owner sign-off needed (Q1). Chunk 21.5 does not start without it.
- **D10. Status item keeps `ui::Button`** as the `PopoverMenu` trigger (it is `Clickable + Toggleable`, required by `crates/ui/src/components/popover_menu.rs:12-14`), with `start_icon` (`crates/ui/src/components/button/button.rs:196`). Its focus look follows UI-05's status-item rule (Q4).
- **D11. Icons: no new SVGs.** wrench → `IconName::ToolHammer`, ban → `IconName::XCircle` is taken by "failed", so "no PHP" and "never" use `IconName::Warning` and `IconName::Close` respectively; check → `IconName::Check`; lock → `IconName::Lock`; spinner → `IconName::LoadCircle` rotated; folder `Folder`, box `Box`, terminal `Terminal`, minus `Dash`, clock `Clock`, download `Download`, refresh `RotateCw`, globe `ZenithGlobe`, copy `Copy`, ⋮ `ZenithMoreVertical` (all in `crates/icons/src/icons.rs:33-322`). Adding an icon would cost an upstream line.

## 4. Design → code mapping

| Board element | GPUI building block | Theme key / token | Size |
|---|---|---|---|
| Banner card | `zenith_ui::NoticeCard` (21.1) inside `PhpNotice: Notification` | bg `c.background`, ring `c.border_variant`, `T::shadow_popup()`, radius `T::R_POPOVER` | w full (448 column), padding `px(14.)` `px(14.)` `px(12.)`, gap `px(12.)` |
| Banner icon tile | `div().size(px(32.))` + `Icon` | `Tone::colors(theme)`: Info = (`c.tab_active_background`, `c.text_accent`) | 32, radius `T::R_CTL` |
| Banner buttons | `ZButton::primary/secondary/ghost` | UI-01 §4 | `T::H_BTN` 24 |
| Status item | `ui::Button` + `.start_icon(Icon)` in `PopoverMenu` | label `Color::Muted`; icon colours: ok `Color::Success`, missing `Color::Warning`, failed `Color::Error`, untrusted/no PHP `Color::Muted` | `ButtonSize::Compact`, `LabelSize::Small` |
| Spinner in item | `Icon::new(IconName::LoadCircle).animate_rotation(T::DUR_SPIN)` (`crates/ui/src/traits/transformable.rs:12`, impl for Icon `crates/ui/src/components/icon.rs:235`) | `Color::Accent` | `IconSize::Small` |
| Popover frame | existing `PhpStatusView` root `v_flex` | `elevation_3` stays (`status_view.rs:332`) | `w(px(478.))` |
| Header | `h_flex` | title `Label` `LabelSize::Custom(T::FS_BASE)` bold; pill `Badge::new(kind, Tone::Info)` | padding t10 r12 b8 l14, gap 8 |
| Tool tile | `div().size(px(28.)).rounded(T::R_CTL).bg(T::rgb(T::BG_FIELD))` + `Label` mono | text `c.text_muted`, `FontWeight::BOLD`, `LabelSize::Custom(T::FS_PILL)`, `.buffer_font(cx)` | 28 |
| Name / version / path | `Label` | name `c.text` SEMIBOLD `T::FS_BASE`; version `c.text_muted` `T::FS_SMALL` buffer font; path `c.text_placeholder` `T::FS_SMALL` buffer font `.truncate()` | line 1 h 20 |
| Source pill | `Badge::new(label, tone).icon(icon)` (21.1) | Project = Info, Zenith managed = Ok, System PATH = Neutral, Not in profile = Neutral, Not found = Warn, Installing = Info + spinning, Queued = Neutral, Done = Ok | `T::H_PILL` 20 |
| Divider | `div().h(px(1.)).my(px(4.)).bg(c.border)` | `c.border` (= `--bg-ring`) | 1 |
| Progress | `zenith_ui::Progress::new(id, done/total, "Installing PHP tools")` | fill `T::PRIMARY` (UI-01) | 4 high, `mx(px(14.)) mb(px(6.))` |
| Error box | `v_flex` | bg `s.error_background`, border 1 `s.error_border`, title `s.error`; log bg `c.border`, text `c.text_muted` | radius `T::R_CARD`, padding 10/12 |
| Footer | `h_flex().flex_wrap()` of `ZButton` | top border `c.border` | padding 8 12, gap 6 |

## 5. Build chunks

Gate preamble for every chunk:
```
export CARGO_INCREMENTAL=0 DEVELOPER_DIR=/Applications/Xcode-27.2.0.app/Contents/Developer CARGO_TARGET_DIR=/Users/radiustheme/GithubRepos/zed/target
df -h ~          # stop if less than 30 GiB free
```

### Chunk 21.1 — `zenith_ui`: `Badge::icon`, `Badge::spinning`, `NoticeCard`

- Goal: the two kit pieces UI-21 to UI-25 need. Files: EDIT `crates/zenith_ui/src/badge.rs` (UI-01 1.3), EDIT `crates/zenith_ui/src/surface.rs` (UI-01 1.6), EDIT `crates/zenith_ui/src/zenith_ui.rs` (add `NoticeCard` to the `pub use surface::{…}` line).
- Steps:
  1. In `badge.rs`, add two fields to `Badge`: `icon: Option<IconName>`, `spinning: bool` (default `None`, `false` in `Badge::new`). Add:
     ```rust
     impl Badge {
         /// Leading 12 px icon in the badge's foreground colour.
         pub fn icon(mut self, icon: IconName) -> Self { self.icon = Some(icon); self }
         /// Leading spinner (IconName::LoadCircle rotated every T::DUR_SPIN); replaces `icon`.
         pub fn spinning(mut self) -> Self { self.spinning = true; self }
     }
     ```
     In `RenderOnce`, before the label: when `spinning`, `Icon::new(IconName::LoadCircle).size(IconSize::XSmall).color(Color::Custom(fg)).animate_rotation(tokens::DUR_SPIN)` (import `ui::Transformable`; `animate_rotation` `crates/ui/src/traits/transformable.rs:12`); else when `icon` is `Some`, `Icon::new(icon).size(IconSize::XSmall).color(Color::Custom(fg))`. Gap between icon and label `px(4.)` (`.pill` gap 4).
  2. In `surface.rs`, add:
     ```rust
     /// Board 22 `.ban`: a notification card with a 32 px icon tile. The host view owns focus.
     #[derive(IntoElement)]
     pub struct NoticeCard {
         id: ElementId,
         icon: IconName,
         tone: Tone,
         title: SharedString,
         message: SharedString,
         actions: Vec<AnyElement>,
         on_close: Option<Rc<dyn Fn(&mut Window, &mut App)>>,
     }
     impl NoticeCard {
         pub fn new(id: impl Into<ElementId>, icon: IconName, tone: Tone, title: impl Into<SharedString>, message: impl Into<SharedString>) -> Self;
         pub fn action(mut self, action: impl IntoElement) -> Self;   // pushes into `actions`
         pub fn on_close(mut self, f: impl Fn(&mut Window, &mut App) + 'static) -> Self;
     }
     ```
     Render: `h_flex().id(id).role(Role::Alert when tone is Warn or Error, else Role::Status).aria_label(title.clone()).items_start().gap(px(12.)).pt(px(14.)).px(px(14.)).pb(px(12.)).bg(c.background).rounded(tokens::R_POPOVER).border_1().border_color(c.border_variant).shadow(tokens::shadow_popup())`, children: tile `div().flex_none().size(px(32.)).rounded(tokens::R_CTL).flex().items_center().justify_center().bg(bg).child(Icon::new(icon).color(Color::Custom(fg)))` where `(bg, fg) = tone.colors(cx.theme())`; column `v_flex().flex_1().min_w_0()` with title `Label::new(title).size(LabelSize::Custom(tokens::FS_BASE)).weight(FontWeight::SEMIBOLD)`, `div().mt(px(4.)).child(Label::new(message).size(LabelSize::Custom(tokens::FS_SMALL)).color(Color::Muted))`, then when actions are not empty `h_flex().mt(px(12.)).gap(px(8.)).children(actions)`; last, when `on_close` is set, `ZButton::icon_only("close", IconName::Close, "Close", ZButtonVariant::Ghost).on_click(move |_, w, cx| f(w, cx))`.
- Imports: `FontWeight` is in no prelude: `use gpui::FontWeight;` (ERRATA 5). `Role` from `gpui`.
- Test setup (ERRATA 1): `cx.update(|cx| { let store = settings::SettingsStore::test(cx); cx.set_global(store); theme_settings::init(theme::LoadThemes::JustBase, cx); });` (never `cx.set_global(SettingsStore::test(cx))`).
- Tests (`surface.rs` / `badge.rs` test modules, `#[gpui::test]` with a window from `cx.add_window_view`):
  - `test_notice_card_renders_title_and_actions`: render a `NoticeCard` with two `ZButton`s whose ids are `"a"` and `"b"`, each wrapped in `div().debug_selector(|| "notice-a".into())` / `"notice-b"`; assert both `cx.debug_bounds("notice-a")` and `"notice-b"` are `Some`, and `notice-a`'s `origin.x` < `notice-b`'s.
  - `test_notice_card_close_runs_callback`: an `Rc<Cell<usize>>` counter in `on_close`; focus the close button with `window.focus_next(cx)` three times is fragile, so click it: wrap the card in a `div().debug_selector(|| "card".into())`, then `cx.simulate_click(bounds.top_right() + point(px(-18.), px(18.)), Modifiers::none())`; counter == 1.
  - `test_badge_icon_and_spinner_are_exclusive`: expose `fn leading(&self) -> Option<IconName>` (returns `Some(LoadCircle)` when spinning, else `icon`); `Badge::new("x", Tone::Ok).icon(IconName::Check).spinning().leading() == Some(IconName::LoadCircle)`; `Badge::new("x", Tone::Ok).icon(IconName::Check).leading() == Some(IconName::Check)`.
- Gate: `cargo check -p zenith` ; `cargo nextest run -p zenith_ui` ; `cargo clippy -p zenith_ui --tests -- -D warnings`
- Commit: `feat(zenith_ui): badge icons and spinner, notice card`
- Done when: tests pass; UI-01 tests still pass.
- Reviewers: `code-reviewer`, `accessibility-engineer`.

### Chunk 21.2 — Report model: versions, Composer, PHP origin, row states (T2: reads project JSON)

- Goal: all data the board's rows show, as pure, tested functions. File: EDIT `crates/zenith_php_tools/src/zenith_php_tools.rs`. No UI change.
- Steps:
  1. Under `impl Tool` (`zenith_php_tools.rs:130`), add:
     ```rust
     /// Board name, tile text and the Composer package that ships the tool.
     pub fn display_name(self) -> &'static str { match self { Tool::Phpcs => "PHPCS", Tool::Phpcbf => "PHPCBF", Tool::Phpstan => "PHPStan", Tool::Pint => "Pint", Tool::PhpCsFixer => "PHP CS Fixer" } }
     pub fn tile(self) -> &'static str { match self { Tool::Phpcs => "CS", Tool::Phpcbf => "CBF", Tool::Phpstan => "STN", Tool::Pint => "PNT", Tool::PhpCsFixer => "FIX" } }
     pub fn package(self) -> &'static str { match self { Tool::Phpcs | Tool::Phpcbf => "squizlabs/php_codesniffer", Tool::Phpstan => "phpstan/phpstan", Tool::Pint => "laravel/pint", Tool::PhpCsFixer => "friendsofphp/php-cs-fixer" } }
     /// The profile whose set includes the tool (for "Laravel profile only").
     pub fn home_profile(self) -> Profile { match self { Tool::Phpcs | Tool::Phpcbf => Profile::WordPress, Tool::Pint => Profile::Laravel, Tool::Phpstan | Tool::PhpCsFixer => Profile::Php } }
     ```
     And in the `impl Profile` block that has `name()` (`:468`): make `name` `pub(crate)` and add `pub fn label(self) -> &'static str` returning "WordPress", "Laravel", "Plain PHP" (header pill).
  2. Add the extras each tool line shows (board A/B "· WPCS 3.1.0", "· wordpress ext", "· larastan 3.0"):
     ```rust
     /// (package, label) shown after a tool's version when installed next to it.
     pub fn extras(tool: Tool) -> &'static [(&'static str, &'static str)] {
         match tool {
             Tool::Phpcs => &[("wp-coding-standards/wpcs", "WPCS")],
             Tool::Phpstan => &[("szepeviktor/phpstan-wordpress", "wordpress ext"), ("larastan/larastan", "larastan")],
             _ => &[],
         }
     }
     ```
  3. Add the `installed.json` reader. `vendor/bin/<tool>` lives in `<dir>/vendor/bin`; the JSON is `<dir>/vendor/composer/installed.json` (Composer 2: `{"packages":[{"name":…,"version":…}]}`; Composer 1: a top-level array).
     ```rust
     const INSTALLED_JSON_MAX: u64 = 2 * 1024 * 1024;
     /// package → version (leading "v" removed) from the `installed.json` beside a `vendor/bin` tool.
     /// `None` for a tool outside a `vendor/bin` (system PATH), a missing, oversized or bad file.
     pub fn installed_versions(tool_path: &Path) -> Option<BTreeMap<String, String>> {
         let bin = tool_path.parent()?;
         if bin.file_name()? != "bin" || bin.parent()?.file_name()? != "vendor" { return None; }
         let bytes = read_regular(&bin.parent()?.join("composer/installed.json"), INSTALLED_JSON_MAX)?;
         parse_installed(&bytes)
     }
     pub fn parse_installed(bytes: &[u8]) -> Option<BTreeMap<String, String>> {
         let value: serde_json::Value = serde_json::from_slice(bytes).ok()?;
         let list = value.get("packages").unwrap_or(&value).as_array()?;
         Some(list.iter().filter_map(|p| Some((p.get("name")?.as_str()?.to_string(), p.get("version")?.as_str()?.trim_start_matches('v').to_string()))).take(5_000).collect())
     }
     ```
     `read_regular` (`zenith_php_tools.rs:78`) already refuses non-regular files and caps the size. Add `use std::collections::BTreeMap;` at the top.
  4. Add PHP origin:
     ```rust
     /// "Herd", "Homebrew", "Chosen" (the user's php_binary setting) or "PATH".
     pub fn php_origin(path: &Path, chosen: Option<&Path>) -> &'static str {
         if chosen == Some(path) { return "Chosen"; }
         let text = path.to_string_lossy();
         if text.contains("/Herd/") || text.contains("/herd-lite/") { "Herd" }
         else if text.starts_with("/opt/homebrew/") || text.starts_with("/usr/local/") { "Homebrew" }
         else { "PATH" }
     }
     ```
  5. Extend `StatusReport` (`:357`) with two fields and fill them in `collect` (`:395`), which gains a `composer: Option<(PathBuf, Option<String>)>` parameter (path, version) and a `home: &Path` parameter:
     ```rust
     pub composer: Option<ComposerInfo>,
     /// package → version per tool path, read from installed.json.
     pub versions: Vec<(Tool, Option<BTreeMap<String, String>>)>,
     ```
     with `#[derive(Clone, Debug, PartialEq, Eq)] pub struct ComposerInfo { pub path: PathBuf, pub version: Option<String>, pub managed: bool }` (`managed` = `path == composer_phar(home)`, `composer_phar` `:601`). `versions` = `tools.iter().map(|(t, r)| (*t, r.as_ref().and_then(|r| installed_versions(&r.path))))`. Do NOT change `impl Display for StatusReport` (`:411`): tests at `:2241` and `:2317` pin its text (D8).
  6. Add the Composer version probe (D4) next to `find_composer` (`:1004`):
     ```rust
     /// `2.8.4` from `Composer version 2.8.4 2024-…`. Runs outside the project, plugins off.
     pub(crate) async fn composer_version(php: &Path, composer: &Path, cwd: &Path) -> Option<String> {
         let output = util::command::new_command(php)
             .args([composer.as_os_str(), "--version".as_ref(), "--no-plugins".as_ref(), "--no-interaction".as_ref()])
             .current_dir(cwd).kill_on_drop(true).output().await.ok()?;
         parse_composer_version(&String::from_utf8_lossy(&output.stdout))
     }
     pub fn parse_composer_version(text: &str) -> Option<String> {
         let rest = text.lines().find_map(|l| l.trim().strip_prefix("Composer version "))?;
         let v = rest.split_whitespace().next()?;
         v.chars().next()?.is_ascii_digit().then(|| v.to_string())
     }
     ```
     Call it in `PhpStatusView::new`'s background block (`status_view.rs:56-70`) through `php_config::within_probe_timeout(&executor, php_config::PROBE_TIMEOUT, …)` (`php_config.rs:110`), cwd = `managed_root(&home)` created with `std::fs::create_dir_all` first (ignore its error, then skip the probe if the dir is missing). Only when `info.php_path` is `Some`. Use `kill_on_drop` (`crates/util/src/command/darwin.rs:166`).
  7. Add the row-state function the popover renders from:
     ```rust
     #[derive(Clone, Debug, PartialEq, Eq)]
     pub enum RowState { Found(Source), NotInProfile(Profile), Missing, NeedsPhp }
     pub fn row_state(tool: Tool, resolved: Option<&Resolved>, profile: Profile, has_php: bool) -> RowState {
         match resolved {
             Some(r) => RowState::Found(r.source),
             None if !has_php => RowState::NeedsPhp,
             None if !profile.expected_tools().contains(&tool) => RowState::NotInProfile(tool.home_profile()),
             None => RowState::Missing,
         }
     }
     /// (found, expected) for the status item: expected tools of the profile only.
     pub fn tool_counts(report: &StatusReport) -> (usize, usize) { … }
     ```
- Tests (`mod tests` at `zenith_php_tools.rs:1471`, plain `#[test]`):
  - `test_parse_installed_reads_composer_2_and_1`: `parse_installed(br#"{"packages":[{"name":"squizlabs/php_codesniffer","version":"3.13.2"},{"name":"wp-coding-standards/wpcs","version":"v3.1.0"}]}"#)` → map with `"3.13.2"` and `"3.1.0"`; `parse_installed(br#"[{"name":"a/b","version":"1.0.0"}]"#)` → `{"a/b": "1.0.0"}`; `parse_installed(b"not json")` → `None`; `parse_installed(br#"{"packages":{}}"#)` → `None`.
  - `test_installed_versions_only_beside_vendor_bin`: tempdir with `vendor/bin/phpcs` and `vendor/composer/installed.json`; `installed_versions(&dir.join("vendor/bin/phpcs"))` is `Some`; `installed_versions(Path::new("/usr/local/bin/phpcs"))` is `None`.
  - `test_installed_versions_refuses_a_huge_file`: write a 2 MiB + 1 byte `installed.json` → `None`.
  - `test_php_origin`: `/Users/u/Library/Application Support/Herd/bin/php` → "Herd"; `/opt/homebrew/bin/php` → "Homebrew"; `/usr/bin/php` → "PATH"; same path as `chosen` → "Chosen".
  - `test_parse_composer_version`: `"Composer version 2.8.4 2024-12-11 11:57:47\n"` → `Some("2.8.4")`; `"PHP Warning: …\nComposer version 2.7.1 2024-02-09"` → `Some("2.7.1")`; `"garbage"` → `None`.
  - `test_row_state`: Pint, unresolved, profile WordPress, has PHP → `NotInProfile(Profile::Laravel)`; PHPStan unresolved, Laravel → `Missing`; any tool unresolved without PHP → `NeedsPhp`.
  - `test_tool_counts`: WordPress report with phpcs + phpstan found, phpcbf missing → `(2, 3)`.
- Gate: `cargo check -p zenith` ; `cargo nextest run -p zenith_php_tools` ; `cargo clippy -p zenith_php_tools --tests -- -D warnings`
- Commit: `feat(zenith_php_tools): tool versions, Composer and PHP origin in the status report`
- Done when: all old and new tests pass.
- Reviewers: `code-reviewer`, `security-engineer` (project JSON parsing, the Composer probe).

### Chunk 21.3 — Install state, streamed progress, exit code (T2: process + output parsing)

- Goal: the data behind status states 3 and 4 and popover states C and D. File: EDIT `crates/zenith_php_tools/src/zenith_php_tools.rs`.
- Steps:
  1. Add tracked packages to `impl Profile`:
     ```rust
     /// Packages shown as rows while installing (board C), in install-progress order.
     pub fn tracked_packages(self) -> &'static [(&'static str, &'static str)] {
         match self {
             Profile::WordPress => &[("squizlabs/php_codesniffer", "PHPCS + PHPCBF"), ("wp-coding-standards/wpcs", "WPCS"), ("phpcompatibility/phpcompatibility-wp", "PHPCompatibilityWP"), ("phpstan/phpstan", "PHPStan"), ("szepeviktor/phpstan-wordpress", "phpstan-wordpress")],
             Profile::Laravel => &[("laravel/pint", "Pint"), ("phpstan/phpstan", "PHPStan"), ("larastan/larastan", "Larastan")],
             Profile::Php => &[("phpstan/phpstan", "PHPStan"), ("friendsofphp/php-cs-fixer", "PHP CS Fixer")],
         }
     }
     ```
     Every package named here is in the matching `profiles/<name>/composer.lock` (checked with python on 2026-11-30).
  2. Add the line parser:
     ```rust
     /// `vendor/name` from Composer's `  - Installing vendor/name (1.2.3): Extracting archive`.
     pub fn parse_installing_line(line: &str) -> Option<&str> {
         let rest = line.trim_start().strip_prefix("- Installing ")?;
         let name = rest.split_whitespace().next()?;
         (name.contains('/') && name.len() <= 214).then_some(name)
     }
     ```
  3. Replace `struct Installing(bool);` + `impl gpui::Global for Installing {}` + `fn installing` (`zenith_php_tools.rs:993-1000`) with:
     ```rust
     #[derive(Clone, Debug, Default, PartialEq, Eq)]
     pub enum InstallState {
         #[default]
         Idle,
         Running { profile: Profile, done: usize, current: Option<usize> },
         Failed { profile: Profile, title: String, output: String },
     }
     struct InstallGlobal(InstallState);
     impl gpui::Global for InstallGlobal {}
     pub(crate) fn install_state(cx: &App) -> InstallState { cx.try_global::<InstallGlobal>().map(|g| g.0.clone()).unwrap_or_default() }
     fn installing(cx: &App) -> bool { matches!(install_state(cx), InstallState::Running { .. }) }
     /// One "- Installing" line seen: earlier tracked packages are done.
     pub fn advance(state: &mut InstallState, package: &str) {
         if let InstallState::Running { profile, done, current } = state
             && let Some(ix) = profile.tracked_packages().iter().position(|(p, _)| *p == package)
         {
             *done = (*done).max(current.map_or(0, |c| c + 1)).max(ix);
             *current = Some(ix);
         }
     }
     ```
     Every `cx.set_global(Installing(true))` (`:1192`) becomes `cx.set_global(InstallGlobal(InstallState::Running { profile, done: 0, current: None }))`; `Installing(false)` (`:1265`) becomes `Idle` on success and `Failed { … }` on error (step 5). `PhpStatus::new` observes `InstallGlobal` instead of `Installing` (`:849`).
  4. Add a streaming runner next to `run_command` (`:1450`), keeping `run_command` for tests and other callers:
     ```rust
     /// Like `run_command`, and sends each stderr line to `lines` as it arrives.
     async fn run_command_streaming(invocation: Invocation, lines: futures::channel::mpsc::UnboundedSender<String>) -> Result<String, String> {
         use futures::{AsyncBufReadExt as _, AsyncReadExt as _, StreamExt as _};
         let mut child = util::command::new_command(&invocation.program)
             .args(&invocation.args).current_dir(&invocation.cwd)
             .envs(invocation.env.iter().map(|(k, v)| (k, v)))
             .stdout(util::command::Stdio::piped()).stderr(util::command::Stdio::piped())
             .kill_on_drop(true).spawn()
             .map_err(|e| format!("Could not run {}: {e}", invocation.program.display()))?;
         let stdout = child.stdout.take().ok_or("Composer has no stdout")?;
         let stderr = child.stderr.take().ok_or("Composer has no stderr")?;
         let read_err = async { let mut all = String::new(); let mut it = futures::io::BufReader::new(stderr).lines();
             while let Some(Ok(line)) = it.next().await { lines.unbounded_send(line.clone()).ok(); all.push_str(&line); all.push('\n'); if all.len() > 1_000_000 { break; } } all };
         let read_out = async { let mut buf = Vec::new(); futures::io::BufReader::new(stdout).take(1_000_000).read_to_end(&mut buf).await.ok(); String::from_utf8_lossy(&buf).into_owned() };
         let (err, out) = futures::future::join(read_err, read_out).await;
         let status = child.status().await.map_err(|e| e.to_string())?;
         if status.success() { Ok(out.trim().to_string()) }
         else { Err(format!("Composer exited with code {}\n{}\n{}", status.code().map_or("?".into(), |c| c.to_string()), err.trim(), out.trim()).trim().to_string()) }
     }
     ```
     Pattern source: `crates/zenith_deploy/src/sftp.rs:60-80` (piped spawn, `take()`, joined reads). `Stdio`, `spawn`, `kill_on_drop` exist on macOS `crates/util/src/command/darwin.rs:29,166,171`, and `Child.stdout/stderr` `:234-235`. Both reads are capped at 1 MB so a flood cannot grow memory.
  5. In `start_install` (`:1178`): before `cx.spawn_in`, create `let (tx, mut rx) = futures::channel::mpsc::unbounded::<String>();`. Inside the spawned closure, before `background_spawn`, start
     ```rust
     let _progress = cx.spawn(async move |cx| {
         while let Some(line) = rx.next().await {
             if let Some(package) = parse_installing_line(&line) {
                 let package = package.to_string();
                 cx.update(|_, cx| cx.update_global::<InstallGlobal, _>(|g, _| advance(&mut g.0, &package))).ok();
             }
         }
     });
     ```
     (`AsyncWindowContext::spawn` `crates/gpui/src/app/async_context.rs:365`). Pass `move |inv| run_command_streaming(inv, tx.clone())` to `install` instead of `run_command` (`install` takes any `Fn(Invocation) -> Fut`, `:544-553`). On `Err(error)`: split `error` at the first `\n` into `title` (prefix "Install failed: ") and `output`, and set `InstallGlobal(InstallState::Failed { profile, title, output })`. Keep the existing failure notification and Retry; its text stays as is. On `Ok`: set `Idle`.
  6. `manage` (`:1288`) and the Retry path call `start_install`, which resets to `Running`, so a retry clears `Failed`.
  7. Add a `Cancel` action to `actions!(zenith_php_tools, [...])` (`:676`): "/// Stops the PHP tools install that is running." Store the install `Task` in a new global `struct InstallTask(Option<Task<()>>)`; `start_install` stores the `cx.spawn_in(...)` task there instead of `.detach()`; `Cancel` takes and drops it (which drops the child: `kill_on_drop(true)`), then sets `Idle` and dismisses the `InstallProgress` notification. Register it in `init` next to `ShowInstallLog` (`:729`).
- Tests (`#[test]` unless marked):
  - `test_parse_installing_line`: `"  - Installing squizlabs/php_codesniffer (3.13.2): Extracting archive"` → `Some("squizlabs/php_codesniffer")`; `"  - Downloading phpstan/phpstan (2.1.8)"` → `None`; `"- Installing nonsense"` → `None`.
  - `test_advance_counts_done_packages`: start `Running { WordPress, 0, None }`; advance with phpcs, wpcs, phpcompatibility-wp, phpstan; assert `done == 3`, `current == Some(3)`. An unknown package changes nothing. Advancing `Idle` stays `Idle`.
  - `test_tracked_packages_are_in_the_locks`: for each profile, every `tracked_packages()` name appears in `profile.composer_lock()` (string contains `"name": "<pkg>"`).
  - `#[cfg(unix)] #[gpui::test] test_streaming_runner_reports_lines_and_exit_code`: write a shell script in a tempdir that prints `  - Installing a/b (1.0.0): Extracting archive` to stderr and exits 2; run `run_command_streaming` with it as `program`; the receiver yields that line; the result is `Err` starting with `"Composer exited with code 2"`.
  - `#[cfg(unix)] #[gpui::test] test_cancel_kills_the_install`: script `sleep 30`; start through a test hook that calls `start_install` with the script as Composer (reuse `fake_php` pattern `zenith_php_tools.rs:2103`); dispatch `Cancel`; `install_state(cx) == Idle` and the child is gone within 2 s (`kill -0 <pid>` fails; record the pid by having the script write `$$` to a file).
- Gate: `cargo check -p zenith` ; `cargo nextest run -p zenith_php_tools` ; `cargo clippy -p zenith_php_tools --tests -- -D warnings`
- Commit: `feat(zenith_php_tools): stream Composer progress, keep the failure, cancel an install`
- Done when: tests pass; a real WordPress install on the Mac shows "Installing PHP tools…" then the new state (status item text comes in 21.4).
- Reviewers: `code-reviewer`, `security-engineer` (child process lifetime, output caps).

### Chunk 21.4 — Status item: six states

- Goal: board section 2. File: EDIT `crates/zenith_php_tools/src/zenith_php_tools.rs` (`impl Render for PhpStatus`, `:944-984`; `PhpStatus` struct `:822`).
- Steps:
  1. Add `trusted: bool` and `report_counts: Option<(usize, usize)>` to `PhpStatus`. In `refresh_info` (`:875`), after `info` is computed, compute counts on the background thread with `collect(…)` + `tool_counts` (21.2), and trust on the main thread with `worktree_trust(&self.project, id, cx) == Trust::Trusted` for the first visible worktree (`:1048`).
  2. In `PhpStatus::new` (`:835`), subscribe to trust changes (pattern `crates/zenith_laravel/src/setup.rs:137-146`):
     ```rust
     if let Some(store) = project::trusted_worktrees::TrustedWorktrees::try_get_global(cx) {
         cx.subscribe(&store, |this, _, event: &project::trusted_worktrees::TrustedWorktreesEvent, cx| {
             if matches!(event, project::trusted_worktrees::TrustedWorktreesEvent::Trusted(..)) { this.refresh(cx); }
         }).detach();
     }
     ```
     (`TrustedWorktreesEvent` `crates/project/src/trusted_worktrees.rs:232`, `try_get_global` `:152`.) `refresh` offers again, which is how "the offer appears after you choose Trust" (board G).
  3. Add a pure label function and use it in `render`:
     ```rust
     pub(crate) fn status_label(info: &PhpInfo, trusted: bool, counts: Option<(usize, usize)>, state: &InstallState, total_tracked: usize) -> (IconName, Color, String) {
         let v = info.version.as_deref().map(short_version);
         match (state, v) {
             (InstallState::Running { done, .. }, _) => (IconName::LoadCircle, Color::Accent, format!("Installing PHP tools… {done}/{total_tracked}")),
             (InstallState::Failed { .. }, _) => (IconName::XCircle, Color::Error, "PHP tools: install failed".into()),
             (_, None) => (IconName::Warning, Color::Muted, "No PHP found".into()),
             (_, Some(v)) if !trusted => (IconName::Lock, Color::Muted, format!("PHP {v} · tools off (untrusted)")),
             (_, Some(v)) => match counts {
                 Some((found, expected)) if found < expected => { let n = expected - found; (IconName::Warning, Color::Warning, format!("PHP {v} · {n} tool{} missing", if n == 1 { "" } else { "s" })) }
                 Some((found, expected)) => (IconName::Check, Color::Success, format!("PHP {v} · {found} of {expected} tools")),
                 None => (IconName::Check, Color::Muted, format!("PHP {v}")),
             },
         }
     }
     ```
     In `render`, replace the `label` match (`:950-954`) with this call; set `.start_icon(icon)` on the `Button` (`:973`), where `icon = Icon::new(name).size(IconSize::Small).color(color)`, and for `LoadCircle` add `.animate_rotation(zenith_ui::tokens::DUR_SPIN)` (import `ui::Transformable`). Keep `.debug_selector(|| "zenith-php-status".into())`, the `aria_label(format!("{label_text}, tools status"))` and the tooltip "PHP tools: status".
  4. Add `zenith_ui.workspace = true` to `crates/zenith_php_tools/Cargo.toml` `[dependencies]` (after UI-00 adds `zenith_ui` to the workspace).
- Tests:
  - `test_status_label_states` (`#[test]`, `PhpInfo { kind: Php, version: Some("8.3.12".into()), php_path: Some("/x/php".into()) }`): `(Running{done:3}, trusted, Some((2,2)), total 5)` → `"Installing PHP tools… 3/5"`; `Failed` → `"PHP tools: install failed"`; version `None` → `"No PHP found"`; untrusted → `"PHP 8.3 · tools off (untrusted)"`; counts `(1,3)` → `"PHP 8.3 · 2 tools missing"`; `(2,3)` → `"PHP 8.3 · 1 tool missing"`; `(3,3)` → `"PHP 8.3 · 3 of 3 tools"`.
  - Existing `test_status_item_shows_in_php_projects_only` (`:2028`) must still pass unchanged.
- Gate: as 21.2.
- Commit: `feat(zenith_php_tools): status item shows tools, install, failure and trust states`
- Done when: the status item reads "PHP 8.x · N of M tools" in a PHP project in `cargo run`.
- Reviewers: `code-reviewer`, `accessibility-engineer`.

### Chunk 21.5 — Popover: header, rows, footer, states A to F (blocked on Q1)

- Goal: board sections 3 and 4. File: EDIT `crates/zenith_php_tools/src/status_view.rs`.
- Steps:
  1. Width: `.w(rems(30.))` (`status_view.rs:333`) → `.w(px(478.))`; remove `.p_3().gap_2()` (`:334-335`); spacing now lives in header, rows and footer.
  2. Header (replace `:336-348`): `h_flex().pt(px(10.)).pr(px(12.)).pb(px(8.)).pl(px(14.)).gap(px(8.))` with `Icon::new(IconName::ToolHammer).size(IconSize::Small).color(Color::Muted)`, `Label::new("PHP tools").size(LabelSize::Custom(T::FS_BASE)).weight(FontWeight::BOLD)`, `Badge::new(profile.label(), Tone::Info)` when the report is loaded, `div().flex_1()`, then `ZButton::icon_only("zenith-php-status-close", IconName::Close, "Close", ZButtonVariant::Ghost).tab_index(5).on_click(cx.listener(|_, _, _, cx| cx.emit(DismissEvent)))`. In copied state (F) the header is `Icon Copy` + "Report copied" + `Badge::new("Copied to clipboard", Tone::Ok).icon(IconName::Check)`.
  3. Replace `row` and `found` (`:95-158`) with one `tool_row` that keeps the same debug selector string (D8):
     ```rust
     fn tool_row(&self, key: &str /* tool.binary() or "PHP" */, selector_text: String, tile: &'static str, name: String, version: Option<String>, pill: Option<Badge>, line2: Option<(String, Option<SharedString> /* full path tooltip */)>, dim: bool, right: Option<AnyElement>, cx: &App) -> AnyElement
     ```
     Layout per §4: `h_flex().id(...).debug_selector(move || format!("zenith-php-row {key} = {selector_text}")).role(Role::ListItem).aria_label(…).items_start().gap(px(10.)).px(px(14.)).py(px(8.)).min_h(px(46.))`; tile; `v_flex().flex_1().min_w_0()` with line 1 `h_flex().h(px(20.)).gap(px(8.))` (name, version, pill) and line 2 path (`.truncate()`, tooltip = full path as today `:137-141`); `right` at the end with `.ml_auto()`. Aria label: `"{name} {version}, {pill text}, {path}"`.
  4. `render_rows` (`:160`) builds: PHP row (tile "PHP"; version; pill `Badge::new(php_origin(path, override), Tone::Neutral)`; line 2 short path) or, without PHP, name "PHP" + `Badge::new("Not found", Tone::Warn).icon(IconName::Warning)` + line 2 "Looked in Herd, Homebrew and PATH." (OUT note in §2); Composer row (tile "CMP"; version + " · Zenith managed (SHA-256 verified)" when `managed`, else " · your install, {short path}"); the 1 px divider; then one row per `Tool::ALL` with `row_state` (21.2):
     - `Found(Project)`: pill "Project" Info + `Folder`; `Found(Managed)`: "Zenith managed" Ok + `Box`; `Found(System)`: "System PATH" Neutral + `Terminal`. Version = `versions[tool.package()]`, plus " · {label} {version}" for each present `extras(tool)` entry ("wordpress ext" without a version).
     - `NotInProfile(p)`: dim, pill "Not in profile" Neutral + `Dash`, line 2 "{p.label()} profile only".
     - `Missing`: pill "Not found" Warn + `Warning`, line 2 "Not in vendor/bin, Zenith folder or PATH", right = `ZButton::primary("zenith-php-row-install-{bin}", "Install")` dispatching `Update` (only when trusted and local; else no button).
     - `NeedsPhp`: pill "Not found" Warn, line 2 "Needs PHP first".
     Selector text stays `self.short(&resolved.path)` or `"Not found"`.
  5. Installing state (C), when `install_state(cx)` is `Running { profile, done, current }`: above the rows, `h_flex().px(px(14.)).justify_between()` with "Installing {done} of {n} packages" and "{pct}%" (`Label` `T::FS_SMALL`), then `Progress::new("zenith-php-install-progress", done as f32 / n as f32, "Installing PHP tools")` in `div().mx(px(14.)).mb(px(6.))`. Rows (after PHP + Composer) are the `tracked_packages` with pill Done (Ok + `Check`, ix < done), Installing (Info, `.spinning()`, ix == current), Queued (Neutral + `Clock`). Note line "Safe to keep working. Nothing outside the Zenith folder changes." (`T::FS_SMALL`, `Color::Muted`, `px(14.)`). Footer: `ZButton::ghost("…-log", "Show log").icon(IconName::Terminal)` → `ShowInstallLog`; `ZButton::secondary("…-cancel", "Cancel")` → `Cancel` (21.3). Observe `InstallGlobal` in `PhpStatusView::new` (`cx.observe_global::<InstallGlobal>(|_, cx| cx.notify()).detach()`; make `InstallGlobal` `pub(crate)`).
  6. Failed state (D), when `Failed { title, output }`: error box per §4 above the rows: `Icon XCircle` + `Label::new(title).color(Color::Error)` (600, `T::FS_HEAD`), then the log block with `output` (max 12 lines, `overflow_y_scroll`, id `zenith-php-install-error`). Footer: Copy report, Show log, `ZButton::primary("…-retry", "Retry").icon(IconName::RotateCw)` → `Update`.
  7. Copied state (F): body = `div` with the exact `report.to_string()` in the log block style. `copied` is already a field (`:27`).
  8. Footer (replace `:377-427`), `h_flex().flex_wrap().gap(px(6.)).px(px(12.)).py(px(8.)).border_t_1().border_color(c.border)`, normal state, tab order = left to right:
     `ZButton::secondary("zenith-php-status-copy", "Copy report").icon(IconName::Copy)` (keep the `debug_selector("zenith-php-status-copy")` wrapper `:392-393`; `track_focus(&self.settings_focus)` moves here so focus still starts on the first button), `ZButton::secondary("…-update", "Update").icon(IconName::RotateCw).disabled(!managed_exists)` → `Update`, `ZButton::secondary("…-reinstall", "Reinstall").icon(IconName::Download)` → `Reinstall`, `div().flex_1()`, `ZButton::ghost("…-log", "Show log").icon(IconName::Terminal)` → `ShowInstallLog`, then the existing ⋮ `PopoverMenu` with `IconName::ZenithMoreVertical`. When N > 0 expected tools are missing, Reinstall is replaced by `ZButton::primary("…-install-missing", format!("Install missing ({n})")).icon(IconName::Download)` → `Update`. No PHP (E): Copy report, `ZButton::secondary("…-choose", "Choose binary…")` → `zenith_external_libraries::ConfigurePhpIncludePaths` (the PHP modal with the interpreter row, `php_modal.rs:644`), `ZButton::primary("…-herd", "Get Herd").icon(IconName::ZenithGlobe)` → `cx.open_url("https://herd.laravel.com")` (`crates/gpui/src/app.rs:2099`). Each footer action first emits `DismissEvent`, then dispatches (same as `more_menu` `:268-269`).
     `ZButton::on_click` gives `&mut App`, not `Context<Self>`: capture `cx.weak_entity()` and call `this.update(cx, |_, cx| cx.emit(DismissEvent))` then `window.dispatch_action(Update.boxed_clone(), cx)`.
  9. `more_menu` (`:257-278`): entries become "PHP Settings…" (runs `open_settings`'s dispatch `:225-231`) and "Remove PHP Tools". Update, Reinstall and Show log leave the menu (they are footer buttons).
  10. Tests that change (owner sign-off, Q1): `test_tab_cycles_focus_inside_the_status_popover` (`zenith_php_tools.rs:2210`) — five footer stops + close: press "tab" six times from the first and assert focus is back on the first; the three-distinct assertion becomes six distinct handles. `test_space_on_copy_copies_and_escape_returns_focus` (`:2235`) — focus now starts on Copy report: remove the `cx.simulate_keystrokes("tab")` at `:2238`; the expected clipboard text is unchanged. Key presses keep using the `press` helper (`:2182-2190`), which sends KeyDown and KeyUp (ERRATA 3). No other test changes.
  11. Imports in `status_view.rs`: `use gpui::FontWeight;` (ERRATA 5), `use zenith_ui::{Badge, Progress, Tone, ZButton, ZButtonVariant, tokens as T};`. Focus wrap: replace the body of `PhpStatusView::move_focus` (`status_view.rs:242-252`) with the pattern of `crates/zenith_deploy/src/dialog.rs:1511-1532` (ERRATA 4), with one change: where that code does `self.focus_handle.focus(window, cx); window.focus_next(cx);`, write `self.settings_focus.focus(window, cx);` (this view's root redirects focus to the first button in `on_focus`, `status_view.rs:42-45`, so focusing the root and then `focus_next` would skip the first button). Today Shift-Tab on the first button lands on the first button again instead of the last. Add `test_shift_tab_from_first_goes_to_last` (from Copy report, `press(cx, "shift-tab")` → focused handle == the close button's).
- New tests (`#[cfg(unix)] #[gpui::test]`, reuse `open_status_popover` `:2092`):
  - `test_popover_shows_not_in_profile_for_pint`: in the plain PHP fixture, the element `zenith-php-row pint = Not found` exists and its text contains "Plain PHP profile only" is not checkable by text; instead assert `row_state(Tool::Pint, None, Profile::Php, true) == RowState::NotInProfile(Profile::Laravel)` and that a debug selector `zenith-php-row-pill pint = Not in profile` exists (add that selector on the pill wrapper).
  - `test_install_missing_button_shows_count`: fixture without `vendor/bin/phpstan` → `cx.debug_bounds("zenith-php-status-install-missing")` is `Some`.
  - `test_failed_state_shows_composer_title`: set `InstallGlobal(InstallState::Failed { profile: Php, title: "Install failed: Composer exited with code 2".into(), output: "x".into() })` before opening; `cx.debug_bounds("zenith-php-install-error")` is `Some`.
- Gate: as 21.2.
- Commit: `feat(zenith_php_tools): tools popover with versions, sources and install states`
- Done when: §7 popover items tick.
- Reviewers: `code-reviewer`, `accessibility-engineer`.

### Chunk 21.6 — Banners: offer with three buttons, untrusted, no PHP, after Never

- Goal: board sections 1 and G/H/I. Files: NEW `crates/zenith_php_tools/src/notice.rs`; EDIT `zenith_php_tools.rs` (`mod notice;` after `mod status_view;` `:8`, `maybe_offer` `:1099-1170`).
- Steps:
  1. `notice.rs`:
     ```rust
     use gpui::{App, Context, DismissEvent, EventEmitter, FocusHandle, Focusable, IntoElement, Render, Window};
     use workspace::notifications::{Notification, SuppressEvent};
     use zenith_ui::NoticeCard;
     /// A workspace notification that draws a `NoticeCard` (board 22 `.ban`).
     pub(crate) struct PhpNotice { focus_handle: FocusHandle, build: Box<dyn Fn(&mut Window, &mut Context<Self>) -> NoticeCard> }
     impl PhpNotice { pub(crate) fn new(cx: &mut App, build: impl Fn(&mut Window, &mut Context<Self>) -> NoticeCard + 'static) -> Self { Self { focus_handle: cx.focus_handle(), build: Box::new(build) } } }
     impl EventEmitter<DismissEvent> for PhpNotice {}
     impl EventEmitter<SuppressEvent> for PhpNotice {}
     impl Focusable for PhpNotice { fn focus_handle(&self, _: &App) -> FocusHandle { self.focus_handle.clone() } }
     impl Notification for PhpNotice {}
     impl Render for PhpNotice {
         fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
             let this = cx.weak_entity();
             div().track_focus(&self.focus_handle).occlude().child((self.build)(window, cx).on_close(move |_, cx| { this.update(cx, |_, cx| cx.emit(DismissEvent)).ok(); }))
         }
     }
     ```
     (`occlude` as `MessageNotification` does, `notifications.rs:1227`.) Buttons inside call a closure and then emit `DismissEvent` the same way.
  2. Offer (rewrite the `show_notification` call at `:1142-1169`): `PhpNotice` with `NoticeCard::new("zenith-php-offer", IconName::ToolHammer, Tone::Info, format!("Set up {} PHP tools?", profile.label()), body)` where body = per profile:
     - WordPress: "Zenith can install PHPCS with the WordPress standards and PHPStan into its own folder (≈ 15 MB). Your global Composer, PATH and shell profile stay untouched."
     - Laravel: "Zenith can install Pint and PHPStan with Larastan into its own folder. Your global Composer, PATH and shell profile stay untouched."
     - Plain PHP: "Zenith can install PHPStan and PHP-CS-Fixer into its own folder. Your global Composer, PATH and shell profile stay untouched."
     plus the existing `download_note` (`:1132-1136`) appended when Composer is missing. Actions: `ZButton::primary("install", "Install")` (same body as today's `primary_on_click` `:1149-1159`), `ZButton::secondary("not-now", "Not now")` (dismiss only; consent stays `Ask` = session only, as `save_consent` doc `:505`), `ZButton::ghost("never", "Never")` (today's `secondary_on_click` `:1161-1167`, then show banner I). Focus the Install button when the notice appears: give `PhpNotice` an `initial_focus: FocusHandle` passed to the Install button's `track_focus`.
  3. Untrusted (G): in `maybe_offer`, when `!trusted && local && consent != Never && !has_all_tools` and a once-per-session flag (`static UNTRUSTED_SHOWN: AtomicBool`) is false, show `NoticeCard::new("zenith-php-untrusted", IconName::Lock, Tone::Neutral, "Tools are off in this untrusted project", "Zenith offers nothing to download or run until you trust the folder. The offer appears after you choose Trust.")` with `ZButton::primary("trust", "Trust folder…")` → `window.dispatch_action(workspace::ToggleWorktreeSecurity.boxed_clone(), cx)` (`crates/workspace/src/workspace.rs:496,8663`) and `ZButton::secondary("stay", "Stay restricted")` → dismiss. Nothing is downloaded or run on this path (today's guarantee).
  4. No PHP (H): replace the early `return` at `:1124-1126` with: when `info.php_path` is `None` and the project is local, show once per session `NoticeCard::new("zenith-php-no-php", IconName::Warning, Tone::Warn, "No PHP found on this Mac", "PHP tools need a PHP binary. Zenith never installs PHP silently. Pick one of these, then reopen the project.")` with `ZButton::primary("herd", "Get Herd").icon(IconName::ZenithGlobe)` → `cx.open_url("https://herd.laravel.com")`, `ZButton::secondary("brew", "Homebrew guide")` → `cx.open_url("https://formulae.brew.sh/formula/php")`, `ZButton::ghost("choose", "Choose php binary…")` → dispatch `zenith_external_libraries::ConfigurePhpIncludePaths`. Then `return`.
  5. After Never (I): `NoticeCard::new("zenith-php-never", IconName::Close, Tone::Neutral, format!("{} tools: Never ask", profile.label()), "Saved. You can still install from the status bar item.")` with `ZButton::secondary("undo", "Undo")` → `save_consent(&home_dir(), profile, Consent::Ask)` then dismiss. No "Open settings" button until Q5 is answered.
  6. Use one `NotificationId::unique::<InstallBanner>()` (`:990`) for offer / G / H / I so they replace each other.
- Tests (`#[cfg(unix)] #[gpui::test]`, reuse `php_window_multi` and `fake_php`):
  - `test_offer_has_install_not_now_and_never`: plain PHP project with no tools, trusted (test default) → `notification_ids()` contains `InstallBanner`; `cx.debug_bounds("zenith-php-offer")` is `Some`.
  - `test_not_now_does_not_save_consent`: click the `not-now` button → `load_consent(home, Profile::Php) == Consent::Ask` and the notice is gone. (Point `HOME` at a tempdir the way existing consent tests do, `zenith_php_tools.rs:2419`.)
  - `test_never_saves_and_shows_undo`: click `never` → `Consent::Never` and `cx.debug_bounds("zenith-php-never")` is `Some`; click `undo` → `Consent::Ask`.
  - `test_no_php_shows_the_guide_and_runs_nothing`: candidates = `[]` → `zenith-php-no-php` shown; `installing(cx) == false`.
  - Existing tests `test_clicking_the_status_does_not_offer_the_install_again` (`:1888`) and `test_a_click_during_an_offering_lookup_does_not_lose_the_offer` (`:1906`) still pass unchanged.
- Gate: as 21.2.
- Commit: `feat(zenith_php_tools): install banner with Not now and Never, untrusted and no-PHP guides`
- Done when: §7 banner items tick.
- Reviewers: `code-reviewer`, `accessibility-engineer`, `security-engineer` (the trust gate on the offer path).

## 6. Upstream hooks

None. All edits are in `crates/zenith_ui/**` and `crates/zenith_php_tools/**`. Total 0/5.

## 7. Visual acceptance

On `cargo run` with a WordPress plugin folder (trusted), then a Laravel app, then with PHP hidden (temporary `zenith.php_tools.php_binary` pointing at a missing file):

- [ ] Banner bottom-right: 32 px blue tile with hammer icon, title "Set up WordPress PHP tools?", three buttons Install (solid blue) / Not now (bordered) / Never (blue text), close X. Install has the 2 px accent ring when the notice is focused.
- [ ] Status item ok: check icon + "PHP 8.x · 3 of 3 tools" in muted 12 px text; missing: amber warning + "N tools missing"; installing: spinning circle + "Installing PHP tools… n/5"; failed: red x + "PHP tools: install failed"; untrusted: lock + "tools off (untrusted)"; no PHP: warning + "No PHP found".
- [ ] Popover 478 px wide above the item; header hammer + "PHP tools" + blue "WordPress" pill + X.
- [ ] Rows: 28 px grey tiles with mono tile text; PHP row with "Herd"/"Homebrew" pill; Composer row with version; tool rows with version, "Project" (blue, folder), "Zenith managed" (green, box) or "System PATH" (grey, terminal) pills; paths in grey mono with ellipsis and a full-path tooltip.
- [ ] Pint in a WordPress project: dimmed name, "Not in profile" pill, "Laravel profile only".
- [ ] Laravel with PHPStan missing: amber "Not found", "Not in vendor/bin, Zenith folder or PATH", blue row Install, footer "Install missing (1)".
- [ ] During install: "Installing 3 of 5 packages" + percent + 4 px blue bar; Done (green check), Installing (blue spinner), Queued (grey clock) pills; Show log + Cancel.
- [ ] Failed: red-tinted box, red title "Install failed: Composer exited with code N", Composer text in a dark mono block; Retry button.
- [ ] Copy report: header becomes "Report copied" + green "Copied to clipboard"; body shows the report text.
- [ ] Keyboard: Tab from the editor does not enter the status bar (upstream); run "zenith php tools: status" from the palette → popover opens with focus on Copy report; Tab: Copy report → Update → Reinstall → Show log → ⋮ → close → wraps; Esc closes and focus returns to the editor; ⋮ opens "PHP Settings…" / "Remove PHP Tools".
- [ ] Reduce Motion on: spinner frozen, no fades.

## 8. Risks and pitfalls

- **Breaking pinned tests.** The popover's debug selectors and `Display` text are test contracts (D8). Do not rename `zenith-php-row …`, `zenith-php-status`, `zenith-php-status-copy`. Do not touch `impl Display for StatusReport`.
- **Running project code.** Never run a tool from `vendor/bin` to get its version (D3). Never run Composer with the project as cwd (D4).
- **Pipe deadlock.** Read stdout and stderr together (`futures::future::join`), never one after the other: Composer fills one pipe and blocks.
- **Dropped task = killed install.** The install `Task` must live in `InstallTask` (21.3 step 7); `.detach()` would make Cancel impossible, and dropping it by accident kills Composer.
- **Entity re-entrancy.** `ZButton::on_click` runs with `&mut App`; inside `PhpStatusView` use `cx.weak_entity()` captured before, never `cx.listener` from a `RenderOnce`. Do not call `status_item.update` inside the workspace action handler while it is already updating (existing comment `zenith_php_tools.rs:705-707`).
- **Main thread.** `installed_versions` reads files: call it only inside the background block (`status_view.rs:56`), never in `render`.
- **Notification focus.** Workspace does not focus notifications. The offer is still reachable from the palette (`zenith php tools: update` installs) and the status item, so keyboard users are not blocked.
- **`InstallGlobal` absent.** `install_state` must use `try_global` and default to `Idle`; `cx.global` panics in tests that never install.

## 9. Builder prompt (paste-ready)

```
You are a Rust/GPUI implementer on Zenith, a fork of the Zed editor.
Repo: /Users/radiustheme/GithubRepos/zed. Start from branch develop; create branch ui/21-php-toolchain.
Follow the plan file UI-21-php-toolchain.md exactly, chunk 21.1 now (then repeat for 21.2 … 21.6, one commit each).
UI-00 and UI-01 (crate zenith_ui with tokens, ZButton, Badge, Progress, surfaces) must already be merged; if `crates/zenith_ui` is missing, stop and report.
Fork rules:
- New code only in crates/zenith_* (this plan: zenith_ui, zenith_php_tools). No upstream file edits at all for this plan.
- Nothing user-visible says "Zed".
- Key bindings only in assets/keymaps/zenith.json (this plan adds none).
- Use the theme keys and zenith_ui::tokens named in the plan; never hard-code a hex colour.
- Never run a project's vendor/bin tool or Composer inside the project folder.
- Tests are the contract: never delete, skip or weaken a test. Chunk 21.5 changes two named tests only after the owner says yes (plan Q1).
Before every gate:
  export CARGO_INCREMENTAL=0 DEVELOPER_DIR=/Applications/Xcode-27.2.0.app/Contents/Developer CARGO_TARGET_DIR=/Users/radiustheme/GithubRepos/zed/target
  df -h ~   (stop if under 30 GiB free)
Gate: cargo check -p zenith ; cargo nextest run -p <crates of the chunk> ; cargo clippy -p <crates> --tests -- -D warnings
If an API in the plan does not compile, stop and report the error with the plan line; do not guess another API.
Never push. Never edit upstream files. Commit with the message the chunk gives (git commit --only <paths>).
Report: files changed, each gate command with its exit code, the new test names, and which §7 items need a screenshot from the owner.
```

## 10. Open questions for the owner

1. **Footer order changes two tests** (D9): `test_tab_cycles_focus_inside_the_status_popover` and `test_space_on_copy_copies_and_escape_returns_focus` pin three Tab stops with Copy second. The board has five footer buttons with Copy report first. Recommend: approve the two test updates in 21.5 step 10 (same assertions, new stop count).
2. **Copy report text.** Board F shows a longer report ("Zenith PHP tools report", `project:`, `composer:`, `last install:`). Two tests pin today's text. Recommend: keep today's text now; switch later in one commit that updates both tests.
3. **Shortcut ⌥⌘P** for "PHP tools: status" is a placeholder. Recommend: no binding (palette and click are enough); PhpStorm has none.
4. **Status item focus ring.** Upstream `Button` shows a fill, not the board's 2 px ring, on keyboard focus. Recommend: take whatever UI-05 decides for all status items; no per-item fix here.
5. **"Saved as profiles.wordpress: never" / Open settings.** Consent is stored in `consent.json`, not settings. Recommend: keep `consent.json`, show "Saved." with Undo only (21.6 step 5).
6. **`NoticeCard` vs UI-18.** If UI-18 (notifications) defines a card with an icon tile and several actions, use that and drop 21.1's `NoticeCard`. Recommend: whichever lands first becomes the one; the other plan reuses it.
7. **"5 of 5 tools".** Recommend counting the profile's expected tools only (WordPress 3, Laravel 2, plain 2), so a WordPress project reads "3 of 3".
8. **Untrusted banner (G).** It adds a notice to every untrusted PHP project once per session. Recommend: show it (it explains why tools are silent), but never when consent is Never.
