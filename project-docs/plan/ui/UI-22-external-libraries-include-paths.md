# UI-22 — External libraries and include paths

| | |
|---|---|
| Boards | v3 `g3-php/23-external-libraries-and-include-paths.html` + `.png`, shared CSS `g3-php/chrome.css` |
| Feature plan | project-docs/plan/39-external-libraries.md (M1 done, M2/M3/M5 partial, M4 not verified; the PHP modal section is built) |
| Depends on | UI-00, UI-01 (1.2 `ZButton`, 1.4 `ZTab`, 1.6 `DialogFrame`, `EmptyState`, `KeyCap`), UI-41 chunk 41.1 (`DialogFrame::max_width`, `footer_start`), UI-21 chunks 21.1 (`Badge::icon`) and 21.2 (`php_origin`, `parse_installed`) |
| Tier | T1. Chunk 22.2 is T2 (it parses project-controlled `composer.json` and `installed.json`). |
| Size | M, 6 chunks, about 12 builder-hours |
| Upstream lines | 0 (`crates/project_panel/src/zenith_libraries.rs` is a fork file inside an upstream crate; no new hook line in `project_panel.rs`) |
| Crates | `zenith_ui` (one builder), `zenith_external_libraries`, `zenith_php_tools`, `project_panel` (fork module `zenith_libraries.rs` only) |

Verified against `~/GithubRepos/zed`, branch `develop` @ `e18075c028`.

## 1. Target (what the board shows)

- **Section 1, tree + library file.** Project panel: roots, then "External Libraries" (book icon) below them; expanded children "vendor" + muted "Composer" + lock icon at the right, and "node_modules" + "npm" + lock; folders inside open normally. Editor tab "Client.php" with a lock; breadcrumb starts "External Libraries › vendor › …".
  - Library file strip (inline style in the board): height 34, padding 0 14, gap 10, bg `--warn-bg`, `--fs-small` 12. Text: bold "Library file, read-only." then `--text-2` "guzzlehttp/guzzle 7.9.2 from vendor/. Edits are not saved to the package.", spacer, buttons "Edit anyway" (secondary) and "Reveal in Finder" (ghost, accent text).
- **Section 2, Configure PHP Include Paths modal** (`.modal` 760×560, header `.mh` 44 "PHP" + close X):
  - Rows (`.mrow`: padding 10 16 0, gap 12; grid label column 150 px, gap 10). "PHP language level:" select (`.sel2`: h 28, radius 6, bg `--bg-field`, 1 px `--border`, padding 0 8 0 10, 13 px) "Auto (composer.json: ^8.1)" + help "?" icon; hint under it (`.hint`: 12 px `--text-3`, info icon) "Level 8.1: enums, readonly properties, first-class callable syntax, never return type." "CLI Interpreter:" select "PHP 8.3.12  Herd · ~/Library/Application Support/Herd/bin/php" + "…" button.
  - Tab row (`.mtabs`: padding 0 16, bottom 1 px `--indent-guide`): one tab "Include Path" (`.mtab`: h 32, padding 0 12; selected = `--text` + 2 px inset bottom `--accent`).
  - Toolbar (`.tbar`: padding 6 16 4, gap 2): "+", "−", folder icon buttons 24×24 (disabled at .45 opacity); right hint 12 px `--text-3` "Global for all projects · vendor rows come from composer.lock".
  - List (`.list`: margin 0 16, radius 6, bg `--bg-editor`, ring border): rows (`.lr`: h 24 `--h-row`, padding 0 10, gap 8, mono 13): folder icon + path. User rows: `--text`, right tag "added by you" (11 px 500 `--text-3`). Vendor rows (`.lr.v`): `--ok` green, right "🔒 read-only · Composer" (11 px 500 `--text-3`). Selected row (`.lr.sel`): `--sel` bg, `--text`.
  - Footer: help "?" + "2 unsaved changes · one language-server restart on Apply" (12 px `--text-3`); Cancel [Esc keycap], Apply, OK [↩ keycap] (primary). Footer buttons 32 (`--h-btn-lg`).
- **Section 3 states:**
  - A collapsed node with keyboard focus ring. B WordPress root: one "WordPress core  wp-includes, wp-admin" node with both folders inside. C loading: spinner + "Scanning vendor/ …".
  - D right-click on a library row (`.menu` 300 wide, items 28): Reveal in Finder ⌥⌘R, Copy Path ⌥⌘C, Copy Relative Path ⌥⇧⌘C, separator, Configure PHP Include Paths… ⌘↓, separator, New File (dim), Delete… (dim), footnote "New, delete and drag are hidden for libraries".
  - E original two-tab layout (PHP tab + Include Path tab): comparison only.
  - F empty extra list: vendor rows, then folder icon + "No extra include paths" + "Add a folder with + for stubs or a WordPress core checkout."
  - G invalid path: row red (`.lr.bad` `--err`) "~/Sites/stubs/woocommerce-stubs" + right "⚠ Folder not found"; error hint under the list "~/Sites/stubs/woocommerce-stubs does not exist. Remove it or restore the folder before Apply."; footer "Apply disabled: 1 invalid path"; Apply dim.
  - H applied: footer-area line with spinner "Applied. Restarting the PHP language server, indexing 3 added paths…"; OK dim while it runs.
- Decoration only: window chrome, code, rails, status bar.

## 2. Today (verified in code)

| Element | Status | Where | Gap |
|---|---|---|---|
| External Libraries node below roots, collapsed by default, keyboard toggle | BUILT | `crates/project_panel/src/zenith_libraries.rs:48-120`, root entry `crates/zenith_external_libraries/src/zenith_external_libraries.rs:261` | none |
| Library row label "vendor · Composer · lock" | PARTIAL | `decorate_row` `zenith_external_libraries.rs:241-255` gives "Composer Packages (read-only)" (or "(project)"); pinned by tests `zenith_libraries.rs:531,609,673,828` and `zenith_external_libraries.rs:534,538` | The panel row has one text (`EntryDetails.filename`, `crates/project_panel/src/project_panel.rs:302`); a muted second text + lock needs a render hook in `project_panel.rs` (UPSTREAM-HEAVY). Q1. |
| WordPress core as one node | PARTIAL | two rows "WordPress Core (wp-includes)" / "(wp-admin)" `zenith_external_libraries.rs:118-124` | Grouping needs a synthetic folder (UPSTREAM-HEAVY). Q2. |
| Loading "Scanning vendor/ …" | MISSING, UPSTREAM-HEAVY | row render in `project_panel.rs` | OUT for this plan (Q3). |
| No drag-and-drop, no New/Rename/Delete on library rows | BUILT | `zenith_dnd` `zenith_libraries.rs:307`, `zenith_menu` `:334-416`, new-entry refusal `:56` | none |
| Library row menu | PARTIAL | `zenith_menu` `zenith_libraries.rs:334-416`: Search Inside, Local History…, Reveal, Copy Path, Copy Relative Path | No "Configure PHP Include Paths…", no dim New File / Delete…, no footnote. |
| Node menu | BUILT | `zenith_section_menu` `zenith_libraries.rs:184-236`: Add Library Path…, Configure PHP Include Paths… (PHP only) | none |
| ⌘↓ shortcut | MISSING | not in `assets/keymaps/zenith.json`; plan 39 says it is bound (doc is wrong) | Q4. |
| Library file strip | PARTIAL | `LibraryFileBanner` `crates/zenith_external_libraries/src/banner.rs:53-92` (`ui::Banner` Info, text "This file is from an external library and should not be edited directly.") | Warn colour, package + version text, Reveal in Finder button. "Edit anyway" implies a read-only buffer: Q5. |
| Tab lock icon, status-bar path with lock | OUT | upstream tab and status bar render | UI-04 / UI-05 territory. |
| PHP modal: level, interpreter, include list, add/remove/reveal, Apply/OK/Cancel, Esc during Apply, diff write | BUILT | `crates/zenith_php_tools/src/php_modal.rs:70-960` | behaviour done |
| Modal frame (44 px header, close X, footer bar) | PARTIAL | `Headline::new("PHP")` + `elevation_3` + `w(rems(48.))` `php_modal.rs:941-945` | Use `DialogFrame`; it has no width option (560 fixed): add one (22.1). |
| Level select text "Auto (composer.json: ^8.1)" + hint line | PARTIAL | `render_level_row` `php_modal.rs:573-642`: "Auto (composer.json)", features inline in brackets | Read `require.php`; features to a hint line. |
| Interpreter text "PHP 8.3.12 Herd · ~/…" | PARTIAL | `interpreter_entry` `php_modal.rs:891-897` "PHP 8.3.12 (/full/path)" | origin + compact path. |
| "Include Path" tab | PARTIAL | bold `Label` `php_modal.rs:722-726` (selector `zenith-php-tab-include`) | `ZTab` look. |
| Toolbar + hint | PARTIAL | `php_modal.rs:742-790` | right-side hint missing. |
| List rows | PARTIAL | `render_row` `php_modal.rs:814-845`: `ListItem`, vendor rows show the absolute path in green with `IconName::Screen` | relative `vendor/x/y`, folder icon, mono, right tags. |
| Empty state | PARTIAL | `php_modal.rs:791-795` "No include paths and no vendor packages." | Board F: vendor rows still listed + empty block for user paths. |
| Unsaved summary in footer | MISSING | footer `php_modal.rs:847-888` has only the help icon | new |
| Invalid path state | MISSING | `can_apply` `php_modal.rs:206` | new check off the main thread |
| Applied / restarting line | MISSING | `apply` `php_modal.rs:383-527` clears `applying` silently | new |
| Original two-tab layout (E) | OUT | board comparison; test `test_action_opens_modal_with_the_whole_dialog` asserts `zenith-php-tab-php` is absent (`php_modal.rs:1125-1133`) | none |

## 3. Decisions

- **D1. No new upstream hooks.** The board's two-text library row, the WordPress group and the loading row all need `project_panel.rs` render changes beyond the existing nine hook lines (plan 39 progress already lists them over budget). They go to the owner (Q1 to Q3). Everything else in the tree is in the fork module `zenith_libraries.rs`.
- **D2. Modal keeps its logic and every debug selector** pinned by its tests (`php_modal.rs:1106-1121`: `zenith-php-level-row`, `-interpreter-row`, `-choose-interpreter`, `-tab-include`, `-toolbar`, `-add-include`, `-remove-include`, `-reveal-include`, `-row-0`, `-cancel`, `-apply`, `-ok`; plus `zenith-php-error`, `zenith-php-include-warning`). Only render functions change.
- **D3. `DialogFrame` width and left footer slot come from UI-41 chunk 41.1** (`max_width`, `footer_start`); 22.1 builds it only if UI-41 has not. The board's PHP modal is 760 wide; `DialogFrame` is 560 by default. Rejected: a second frame component or a second width API.
- **D4. `DialogFrame` owns focus cycling** (UI-01 D6, ERRATA 4 pattern). The modal root keeps `key_context("ZenithPhpModal")`, `menu::Cancel`, `menu::Confirm`, `menu::SelectNext/Previous`, but no longer `track_focus` (the frame tracks `self.focus_handle`; one handle must be tracked by one element) and no longer its own `FocusNextControl` handlers or `move_focus` (`php_modal.rs:529-541`, which wraps Shift-Tab wrong). The deeper `ZenithDialog` context wins for Tab (UI-01 D6). **(Superseded 2026-12-06: the PHP dialog is now `zenith_ui::AlertDialog::extra_wide()`; its own `ZenithPhpModal` key context, Tab handlers and keymap block were removed, Tab comes from the kit's `ZenithDialog` context.)**
- **D5. Composer JSON helpers live in `zenith_external_libraries`** (new module `composer`), because `zenith_php_tools` depends on it (`crates/zenith_php_tools/Cargo.toml` `zenith_external_libraries.workspace = true`) and the banner needs them too. UI-21's `parse_installed` moves there; `zenith_php_tools` re-exports it (`pub use zenith_external_libraries::composer::parse_installed;`). No duplicate parser.
- **D6. Toolbar hint text is "Global for all projects · vendor rows come from vendor/".** The list is read from the `vendor/` folders (`php_config::vendor_packages` `crates/zenith_php_tools/src/php_config.rs:463`), not from `composer.lock`; the board text would be false.
- **D7. Invalid path = not absolute, or `Fs::is_dir` false** (`crates/fs/src/fs.rs:162`), checked in a background task each time the staged list changes. Any invalid staged path disables Apply and OK-with-changes, as the board says.
- **D8. "Applied" line has no spinner.** Zenith cannot tell when PHPantom finished indexing. Text: "Applied. The PHP language server restarts and indexes {n} added path(s)." with `IconName::Check`, `Color::Success`. Shown after an Apply that did not close, cleared by the next edit. Rejected: a spinner that never stops.
- **D9. Vendor green = `s.success`.** `tokens.css` says `--g3-lib-green` is identical to `--ok` (UI-00 dropped the name).

## 4. Design → code mapping

| Board element | GPUI building block | Theme key / token | Size |
|---|---|---|---|
| Modal frame | `zenith_ui::DialogFrame::new("zenith-php-dialog", "PHP", &self.focus_handle).max_width(px(760.))` | UI-01 1.6 | header 44, footer `T::H_BTN_LG` buttons |
| Field grid | `h_flex()` with `div().w(px(150.))` label + `div().flex_1()` control | label `c.text_muted` `T::FS_SMALL` medium | gap 10, rows gap 12, `pt(px(10.)) px(px(16.))` |
| Selects | existing `ui::DropdownMenu` (`php_modal.rs:618,689`) | upstream look (UI-01 accepts menu) | full width |
| Level hint | `h_flex` `Icon Info` + `Label` | `c.text_placeholder`, `T::FS_SMALL` | gap 6, mt 4 |
| Tab row | `h_flex().role(Role::TabList).px(px(16.)).border_b_1().border_color(c.editor_indent_guide)` + `ZTab::new("zenith-php-tab-include-tab", "Include Path", true)` | UI-01 `ZTab` | h 32 |
| Toolbar | existing `IconButton`s (`php_modal.rs:750,764,779`) | | `px(px(16.)) pt(px(6.)) pb(px(4.))` |
| List box | `div().mx(px(16.)).rounded(T::R_CTL).bg(c.editor_background).border_1().border_color(c.border_variant)` around the `uniform_list` | | h 240 (today `php_modal.rs:809`) |
| List row | `h_flex().h(T::H_ROW).px(px(10.)).gap(px(8.))` inside `ListItem` | user `c.text`; vendor `s.success`; bad `s.error`; selected bg `c.element_selected`; tags `c.text_placeholder` `T::FS_PILL` medium | 24 |
| Error pill | `Badge::new("Folder not found", Tone::Error).icon(IconName::Warning)` | Tone::Error | `T::H_PILL` |
| Footer left | `h_flex` help `IconButton` + `Label` summary | `c.text_placeholder` `T::FS_SMALL` | |
| Footer buttons | `ZButton::secondary("zenith-php-cancel", "Cancel").large().key_hint("Esc")`, `ZButton::secondary(.., "Apply").large()`, `ZButton::primary(.., "OK").large().key_hint("↩")` | | 32 |
| Library strip | `h_flex().h(px(34.)).px(px(14.)).gap(px(10.))` | bg `s.warning_background`; bold `c.text`; rest `c.text_muted` | 34 |

## 5. Build chunks

Gate preamble for every chunk:
```
export CARGO_INCREMENTAL=0 DEVELOPER_DIR=/Applications/Xcode-27.2.0.app/Contents/Developer CARGO_TARGET_DIR=/Users/radiustheme/GithubRepos/zed/target
df -h ~          # stop if less than 30 GiB free
```

### Chunk 22.1 — `DialogFrame` width override and left footer slot (shared with UI-41)

- Goal: a 760 px dialog with left footer text. UI-41 chunk 41.1 (`UI-41-deployment-dialog.md`) defines exactly this kit change: `DialogFrame::max_width(Pixels)`, `DialogFrame::footer_start(impl IntoElement)` and `dialog_width_max(viewport, max)`. Do not invent a second API.
- Steps: if `git log --oneline -- crates/zenith_ui/src/surface.rs` already shows UI-41's commit `feat(zenith_ui): dialog frame width override and footer start slot`, skip this chunk. Otherwise build UI-41 chunk 41.1 word for word (its steps, tests and commit message), then continue with 22.2.
- Gate: `cargo check -p zenith` ; `cargo nextest run -p zenith_ui` ; `cargo clippy -p zenith_ui --tests -- -D warnings`
- Reviewers: `code-reviewer`.

### Chunk 22.2 — Composer helpers: `installed.json`, `require.php`, package of a path (T2)

- Goal: one place for the small Composer readers. Files: NEW `crates/zenith_external_libraries/src/composer.rs`; EDIT `crates/zenith_external_libraries/src/zenith_external_libraries.rs` (add `pub mod composer;` next to the other `mod` lines, e.g. above `pub use add_path::{` at `:339`); EDIT `crates/zenith_php_tools/src/zenith_php_tools.rs` (delete `parse_installed` and `INSTALLED_JSON_MAX` added by UI-21 21.2, add `pub use zenith_external_libraries::composer::{INSTALLED_JSON_MAX, parse_installed};`).
- Steps:
  1. `composer.rs` (add `serde_json.workspace = true` to `crates/zenith_external_libraries/Cargo.toml` if it is not there):
     ```rust
     //! Small, capped readers of Composer's own files. Never runs Composer or project code.
     use std::{collections::BTreeMap, path::Path};

     pub const INSTALLED_JSON_MAX: u64 = 2 * 1024 * 1024;
     pub const COMPOSER_JSON_MAX: u64 = 1024 * 1024;

     /// package → version ("v" dropped) from Composer 2 `{"packages":[…]}` or Composer 1 `[…]`.
     pub fn parse_installed(bytes: &[u8]) -> Option<BTreeMap<String, String>> { /* body from UI-21 21.2 step 3 */ }

     /// `require.php` of a composer.json text, e.g. "^8.1". At most 64 chars.
     pub fn php_constraint(bytes: &[u8]) -> Option<String> {
         let value: serde_json::Value = serde_json::from_slice(bytes).ok()?;
         let text = value.get("require")?.get("php")?.as_str()?.trim();
         (!text.is_empty() && text.len() <= 64).then(|| text.to_string())
     }

     /// `("guzzlehttp/guzzle", "<root>/vendor")` for `<root>/vendor/guzzlehttp/guzzle/src/Client.php`.
     pub fn package_of(path: &Path) -> Option<(String, std::path::PathBuf)> {
         let parts: Vec<_> = path.components().collect();
         let ix = parts.iter().rposition(|c| c.as_os_str() == "vendor")?;
         let vendor = parts.get(ix + 1)?.as_os_str().to_str()?;
         let name = parts.get(ix + 2)?.as_os_str().to_str()?;
         let dir: std::path::PathBuf = parts[..=ix].iter().collect();
         Some((format!("{vendor}/{name}"), dir))
     }

     /// Reads a regular file of at most `max` bytes (no symlink to a device, no huge file).
     pub fn read_capped(path: &Path, max: u64) -> Option<Vec<u8>> {
         let meta = std::fs::metadata(path).ok()?;
         (meta.is_file() && meta.len() <= max).then(|| std::fs::read(path).ok()).flatten()
     }
     ```
     `package_of` uses the LAST `vendor` component, so `vendor/a/b/vendor/c/d/x.php` gives `c/d`.
  2. `zenith_php_tools::installed_versions` (UI-21 21.2) keeps calling `read_regular` and the re-exported `parse_installed`.
- Tests (`composer.rs` `#[cfg(test)] mod tests`, plain `#[test]`):
  - Move UI-21's `test_parse_installed_reads_composer_2_and_1` here unchanged (do not weaken it).
  - `test_php_constraint`: `br#"{"require":{"php":">=8.1"}}"#` → `Some(">=8.1")`; `br#"{"require":{}}"#` → `None`; `br#"{"require":{"php":""}}"#` → `None`; 65-char string → `None`; `b"{"` → `None`.
  - `test_package_of`: `/s/p/vendor/guzzlehttp/guzzle/src/Client.php` → `("guzzlehttp/guzzle", "/s/p/vendor")`; `/s/p/vendor/x.php` → `None`; `/s/p/src/a.php` → `None`; nested vendor → inner package.
  - `test_read_capped_refuses_large_and_dirs`: tempdir; a dir → `None`; a file of `max + 1` bytes → `None`; a small file → `Some`.
- Gate: `cargo check -p zenith` ; `cargo nextest run -p zenith_external_libraries -p zenith_php_tools` ; `cargo clippy -p zenith_external_libraries -p zenith_php_tools --tests -- -D warnings`
- Commit: `refactor(zenith_external_libraries): shared capped Composer readers`
- Reviewers: `code-reviewer`, `security-engineer`.

### Chunk 22.3 — PHP modal: frame, fields, tab, list, footer

- Goal: board section 2 and state F. File: EDIT `crates/zenith_php_tools/src/php_modal.rs`.
- Steps:
  1. Imports: `use gpui::FontWeight;` (ERRATA 5), `use zenith_ui::{Badge, DialogFrame, Tone, ZButton, ZTab, tokens as T};`, `use util::paths::PathExt as _;` (`compact` `crates/util/src/paths.rs:53`).
  2. Add field `php_constraint: Option<String>` to `PhpModal` (`:70`). In the `load` task (`:131-140`), also read `root.join("composer.json")` with `zenith_external_libraries::composer::read_capped(.., COMPOSER_JSON_MAX)` and `php_constraint`, inside the same `background_spawn`; store it in the `this.update` block (`:142`).
  3. `render_level_row` (`:573`): the dropdown label is `match level { None => format!("Auto (composer.json: {c})") when php_constraint is Some(c), else AUTO_LEVEL, Some(l) => l }`; drop the bracketed features from the label (`:605-607`). Under the row add the hint when `features` is `Some`: `h_flex().gap(px(6.)).mt(px(4.)).ml(px(160.)).child(Icon::new(IconName::Info).size(IconSize::XSmall).color(Color::Placeholder)).child(Label::new(format!("Level {l}: {features}.")).size(LabelSize::Custom(T::FS_SMALL)).color(Color::Placeholder))`. For Auto, `l` = the constraint with `^`, `>=`, `~` stripped and cut to `major.minor`, and `features = php_config::level_features(l)` (`crates/zenith_php_tools/src/php_config.rs:42`). Label column: `div().w(px(150.))` instead of `rems(9.)` (`:615`, `:686`), `Label::new(..).size(LabelSize::Custom(T::FS_SMALL)).weight(FontWeight::MEDIUM).color(Color::Muted)`.
  4. `interpreter_entry` (`:891`): `format!("PHP {}  {} · {}", i.version, crate::php_origin(&i.path, PhpToolsSettings::get_global(cx).php_binary.as_deref()), i.path.compact().display())`. It needs `cx`; pass `chosen: Option<&Path>` as a second argument from both call sites (`:655`, `:664`).
  5. Tab row (replace `:722-726`): `h_flex().role(Role::TabList).px(px(16.)).border_b_1().border_color(cx.theme().colors().editor_indent_guide).child(div().debug_selector(|| "zenith-php-tab-include".into()).child(ZTab::new("zenith-php-tab-include-tab", "Include Path", true)))`. No `on_click`: the tab is not a tab stop.
  6. Toolbar (`:742`): wrap in `h_flex().px(px(16.)).pt(px(6.)).pb(px(4.)).gap(px(2.))`, keep the three buttons and their selectors, add `div().flex_1()` and `Label::new("Global for all projects · vendor rows come from vendor/").size(LabelSize::Custom(T::FS_SMALL)).color(Color::Placeholder)` (D6).
  7. List box: wrap the `uniform_list` (`:796-810`) in `div().mx(px(16.)).rounded(T::R_CTL).bg(c.editor_background).border_1().border_color(c.border_variant).overflow_hidden()`.
  8. `render_row` (`:814`): text for vendor rows becomes `format!("vendor/{package}")` (relative); user rows `Path::new(path).compact().display()`. Content: `h_flex().w_full().h(T::H_ROW).gap(px(8.)).child(Icon::new(IconName::Folder).size(IconSize::Small).color(colour)).child(Label::new(text).buffer_font(cx).size(LabelSize::Custom(T::FS_BASE)).color(colour)).child(div().flex_1()).child(tag)` where vendor: colour `Color::Success`, tag = `h_flex().gap(px(4.))` `Icon Lock XSmall Placeholder` + `Label "read-only · Composer"`; user: colour `Color::Default`, tag `Label "added by you"`; tags `LabelSize::Custom(T::FS_PILL)` `Color::Placeholder`. Keep `ListItem::new(("zenith-php-row", index)).toggle_state(selected)` and the `zenith-php-row-{index}` selector.
  9. Empty user list (F): when `self.staged.include.is_empty()`, show the vendor rows (if any) in the list and, below the list box, `EmptyState::new(IconName::Folder, "No extra include paths").description("Add a folder with + for stubs or a WordPress core checkout.")` inside `div().mx(px(16.)).py(px(12.)).debug_selector(|| "zenith-php-include-empty".into())`. The old "No include paths and no vendor packages." label stays only when both are empty (`:791-795`).
  10. Footer (`:847-888`): split `render_footer` into `render_footer_start` (left) and the three buttons. Left = help `IconButton` (keep) + `Label::new(self.summary()).size(LabelSize::Custom(T::FS_SMALL)).color(Color::Placeholder)` with
      ```rust
      /// "2 unsaved changes · one language-server restart on Apply", or "" when clean.
      fn summary(&self) -> String {
          let b = &self.base; let s = &self.staged;
          let n = usize::from(b.level != s.level) + usize::from(b.interpreter != s.interpreter)
              + s.include.iter().filter(|p| !b.include.contains(p)).count()
              + b.include.iter().filter(|p| !s.include.contains(p)).count();
          if n == 0 { return String::new(); }
          let restart = b.level != s.level || b.include != s.include;
          format!("{n} unsaved change{}{}", if n == 1 { "" } else { "s" }, if restart { " · one language-server restart on Apply" } else { "" })
      }
      ```
      Right: keep the three `div().debug_selector(..)` wrappers; inside, `ZButton::secondary("zenith-php-cancel", "Cancel").large().key_hint("Esc").tab_index(7)`, `ZButton::secondary("zenith-php-apply", "Apply").large().disabled(!self.can_apply()).tab_index(8)`, `ZButton::primary("zenith-php-ok", "OK").large().key_hint("↩").disabled(!self.loaded).tab_index(9)`. `on_click` closures: capture `let this = cx.weak_entity();` and call `this.update(cx, |this, cx| this.apply(true, cx)).ok();` (ZButton gives `&mut App`).
  11. `render` (`:920-959`): root `v_flex().id("zenith-php-modal").key_context("ZenithPhpModal")` keeps `on_action` for `menu::Cancel`, `menu::Confirm`, `menu::SelectNext`, `menu::SelectPrevious`; remove `.tab_group()`, `.track_focus(..)`, the two `FocusNextControl`/`FocusPreviousControl` listeners, `.elevation_3(cx)`, `.w(rems(48.))`, `.p_3()`, `.gap_3()`, the `Headline`. Child: `DialogFrame::new("zenith-php-dialog", "PHP", &self.focus_handle).max_width(px(760.)).on_close({ let this = cx.weak_entity(); move |_, cx| { this.update(cx, |_, cx| cx.emit(DismissEvent)).ok(); } })` with body children level row, interpreter row (both in `v_flex().gap(px(12.))`), tab row, toolbar, list, error line (keep `zenith-php-error`), then `.footer_start(self.render_footer_start(cx))` (help icon + summary, step 10 left part) and one `.footer(..)` per button (step 10 right part). Delete `move_focus` (`:529-541`) (D4). Add `fn fade_out_background(&self) -> bool { true }` to `impl ModalView for PhpModal` (`:910`; trait method `crates/workspace/src/modal_layer.rs:58`). **(Superseded 2026-12-06: the PHP dialog is now `zenith_ui::AlertDialog::extra_wide()`; its own `ZenithPhpModal` key context, Tab handlers and keymap block were removed, Tab comes from the kit's `ZenithDialog` context.)**
- Tests (`#[gpui::test]` in the existing `mod tests`, using `setup`/`open`/`click` helpers):
  - All existing modal tests pass unchanged, including `test_tab_moves_focus_not_the_list_selection` (`:1537`) and `test_enter_is_ok` (`:1473`).
  - `test_summary_counts_changes`: stage level `Some("8.1")` and one include path → `modal.summary() == "2 unsaved changes · one language-server restart on Apply"`; only the interpreter → `"1 unsaved change"`; clean → `""`.
  - `test_auto_level_shows_the_composer_constraint`: fixture `composer.json` = `{"require":{"php":"^8.1"}}` → `modal.php_constraint == Some("^8.1")`.
  - `test_empty_user_list_shows_the_empty_state`: no user paths, one vendor package → `cx.debug_bounds("zenith-php-include-empty").is_some()` and `"zenith-php-row-0"` is the vendor row.
  - `test_shift_tab_from_first_control_goes_to_last`: focus the level dropdown, press shift-tab (`cx.simulate_keystrokes("shift-tab")` then `cx.simulate_event(gpui::KeyUpEvent { keystroke: gpui::Keystroke::parse("shift-tab").unwrap() })`, ERRATA 3) → the focused element is inside the OK button's bounds (`zenith-php-ok`). Needs a focusable sibling outside the dialog (ERRATA 4): the workspace pane is one.
- Gate: `cargo check -p zenith` ; `cargo nextest run -p zenith_php_tools` ; `cargo clippy -p zenith_php_tools --tests -- -D warnings`
- Commit: `feat(zenith_php_tools): PHP dialog in the Zenith frame with summary and include list rows`
- Done when: §7 modal items tick.
- Reviewers: `code-reviewer`, `accessibility-engineer`.

### Chunk 22.4 — PHP modal: invalid path and applied states

- Goal: board G and H. File: EDIT `crates/zenith_php_tools/src/php_modal.rs`.
- Steps:
  1. Fields: `missing: Vec<String>` (staged user paths that fail D7), `_check: Task<()>`, `applied: Option<usize>` (added paths of the last Apply that did not close).
  2. `fn check_paths(&mut self, cx: &mut Context<Self>)`: clone `self.staged.include` and the project `fs` (`self.project.read(cx).fs().clone()`); `self._check = cx.spawn(async move |this, cx| { let mut missing = Vec::new(); for p in paths { if !Path::new(&p).is_absolute() || !fs.is_dir(Path::new(&p)).await { missing.push(p); } } this.update(cx, |this, cx| { this.missing = missing; cx.notify(); }).ok(); });`. Call it at the end of `new`, after `stage_include_paths`, after `remove_selected`, and after the load finishes.
  3. `can_apply` (`:206`) becomes `self.loaded && !self.applying && self.is_dirty() && self.missing.is_empty()`. In `apply` (`:383`), right after the `if !self.loaded` guard, add `if !self.missing.is_empty() { return; }`.
  4. Rows: in `render_row`, a user row whose path is in `missing` uses `Color::Error` for icon and text, tag = `Badge::new("Folder not found", Tone::Error).icon(IconName::Warning)`; add a debug selector `zenith-php-row-bad-{index}` on it.
  5. Under the list box when `missing` is not empty: `h_flex().mx(px(16.)).mt(px(6.)).gap(px(6.)).debug_selector(|| "zenith-php-invalid-hint".into()).child(Icon::new(IconName::Warning).size(IconSize::XSmall).color(Color::Error)).child(Label::new(format!("{} does not exist. Remove it or restore the folder before Apply.", Path::new(&missing[0]).compact().display())).size(LabelSize::Custom(T::FS_SMALL)).color(Color::Error))`. Footer summary, when `missing` is not empty, reads `format!("Apply disabled: {n} invalid path{}", if n == 1 { "" } else { "s" })`.
  6. Applied (D8): in the success branch of `apply` (`:514-523`), before `this.base = staged;`, set `this.applied = (!close_after).then_some(added_count)` where `added_count` = the length of `added` computed at `:433`, moved into the closure as a `usize`. Clear `applied` in every staging method (`set_language_level` `:211`, `set_interpreter` `:221`, `stage_include_paths`, `remove_selected`). Render, in the footer left slot when `applied` is `Some(n)` and the summary is empty: `Icon Check Success` + `Label::new(format!("Applied. The PHP language server restarts and indexes {n} added path{}.", if n == 1 { "" } else { "s" }))` with selector `zenith-php-applied`.
- Tests:
  - `test_missing_path_disables_apply`: stage `/does/not/exist` (FakeFs has no such dir) → after `run_until_parked`, `modal.can_apply() == false`, `cx.debug_bounds("zenith-php-invalid-hint").is_some()`, `modal.summary_or_invalid()` contains `"Apply disabled: 1 invalid path"`; click `zenith-php-apply` → the settings file is unchanged (assert as `test_nothing_is_written_before_apply` `:1148` does).
  - `test_relative_path_is_invalid`: stage `stubs` → `missing == ["stubs"]`.
  - `test_apply_shows_applied_line`: stage a FakeFs dir `/stubs` → Apply → `cx.debug_bounds("zenith-php-applied").is_some()`; stage another change → the line is gone.
- Gate: as 22.3.
- Commit: `feat(zenith_php_tools): PHP dialog blocks invalid include paths and confirms Apply`
- Reviewers: `code-reviewer`, `accessibility-engineer`.

### Chunk 22.5 — Library file strip

- Goal: board section 1 strip, without "Edit anyway" (Q5). File: EDIT `crates/zenith_external_libraries/src/banner.rs`.
- Steps:
  1. `LibraryFileBanner` gains `abs_path: Option<PathBuf>`, `package: Option<(String, Option<String>)>`, `_load: Task<()>`. In `set_active_pane_item` (`banner.rs:60-76`), when `is_library`, also get the absolute path (`project.read(cx).absolute_path(&path, cx)`), store it, and start `self._load = cx.spawn(async move |this, cx| { let info = cx.background_spawn(async move { let (name, vendor) = composer::package_of(&abs)?; let version = composer::read_capped(&vendor.join("composer/installed.json"), composer::INSTALLED_JSON_MAX).and_then(|b| composer::parse_installed(&b)).and_then(|m| m.get(&name).cloned()); Some((name, version)) }).await; this.update(cx, |this, cx| { this.package = info; cx.notify(); }).ok(); });`. Reset `package` to `None` when the item changes.
  2. Render (replace `banner.rs:79-92`): keep `id("zenith-library-file-banner")`, `role(Role::Status)`; `aria_label` = the visible text. Body: `h_flex().w_full().h(px(34.)).px(px(14.)).gap(px(10.)).bg(cx.theme().status().warning_background).child(Icon::new(IconName::Lock).size(IconSize::Small).color(Color::Warning)).child(Label::new("Library file, read-only.").size(LabelSize::Custom(T::FS_SMALL)).weight(FontWeight::SEMIBOLD)).child(Label::new(detail).size(LabelSize::Custom(T::FS_SMALL)).color(Color::Muted).truncate()).child(div().flex_1()).child(ZButton::ghost("zenith-library-reveal", "Reveal in Finder").on_click(move |_, _, cx| cx.reveal_path(&abs)))` where `detail` = `"{name} {version} from vendor/. Edits are not saved to the package."` (version omitted when `None`), and for a non-Composer library (npm, WordPress core, user library root) `"From {folder}. Edits are not saved to the package."` with `folder` = the first path component. `cx.reveal_path` `crates/gpui/src/app.rs:2211`. Reveal is shown only for a local project.
  3. Wording rule: "Library file, read-only." is accurate only after Q5. Until the owner answers, use "Library file." (bold) and keep the detail text.
- Tests (`banner.rs` tests):
  - Existing `banner_is_secondary_for_library_files_only` passes unchanged.
  - `test_banner_names_the_package`: real tempdir (the reader uses `std::fs`) with `composer.json`, `vendor/acme/x/src/a.php`, `vendor/composer/installed.json` = `{"packages":[{"name":"acme/x","version":"v1.2.3"}]}`; open `vendor/acme/x/src/a.php`; after `run_until_parked`, `banner.read_with(cx, |b, _| b.package.clone()) == Some(("acme/x".into(), Some("1.2.3".into())))`.
- Gate: `cargo check -p zenith` ; `cargo nextest run -p zenith_external_libraries` ; `cargo clippy -p zenith_external_libraries --tests -- -D warnings`
- Commit: `feat(zenith_external_libraries): library file strip names the package and reveals it`
- Reviewers: `code-reviewer`, `accessibility-engineer`.

### Chunk 22.6 — Library row menu: Configure, dim New File / Delete, footnote

- Goal: board D. File: EDIT `crates/project_panel/src/zenith_libraries.rs` (fork file).
- Steps:
  1. In `zenith_menu`, compute `let is_php = self.zenith_is_php_project(cx);` (`:143`) before `ContextMenu::build` (`:366`).
  2. After the "Copy Relative Path" action (`:399-402`), insert:
     ```rust
     .when(is_php, |menu| {
         menu.separator().action(
             "Configure PHP Include Paths…",
             Box::new(zenith_external_libraries::ConfigurePhpIncludePaths),
         )
     })
     .separator()
     .action_disabled_when(true, "New File", Box::new(NewFile))
     .action_disabled_when(true, "Delete…", Box::new(Delete { skip_prompt: false }))
     .label("New, delete and drag are hidden for libraries")
     ```
     `action_disabled_when` `crates/ui/src/components/context_menu.rs:837`, `label` `:781`. `NewFile` and `Delete` are the project panel's own actions (in scope in this module via `use super::*`; check the `use` list at the top of `zenith_libraries.rs` and add `NewFile, Delete` from `crate` if missing).
  3. Keep "Remove External Library" for user library roots (`:403-414`) after the footnote's separator.
- Tests (`zenith_libraries.rs` tests, existing helpers `open_panel`, `composer_tree`):
  - `test_library_menu_has_configure_and_dim_entries`: open the menu on `vendor/acme` (deploy it the way `test_library_menu_only_for_library_entries` `:748` does); read the `ContextMenu` items and assert labels contain `"Configure PHP Include Paths…"`, `"New File"`, `"Delete…"` and `"New, delete and drag are hidden for libraries"`; and that `New File` is disabled (match `ContextMenuItem::Entry(e)` with `e.disabled`; if the field is private, assert by dispatching `menu::Confirm` on it and checking no new entry appears).
  - Existing `test_library_menu_only_for_library_entries` passes.
- Gate: `cargo check -p zenith` ; `cargo nextest run -p project_panel -E 'test(zenith)'` then `cargo nextest run -p project_panel` ; `cargo clippy -p project_panel --tests -- -D warnings`
- Commit: `feat(project_panel): library row menu offers PHP include paths and names what is hidden`
- Reviewers: `code-reviewer`.

## 6. Upstream hooks

None new. `crates/project_panel/src/zenith_libraries.rs` is a fork module already wired by existing hooks (`project_panel.rs:1368` calls `zenith_menu`). Total 0/5.

## 7. Visual acceptance

`cargo run` on a WordPress plugin with `composer.json` and `vendor/`:

- [ ] Right-click `vendor/<pkg>` under External Libraries: Reveal, Copy Path, Copy Relative Path, separator, Configure PHP Include Paths…, separator, New File and Delete… dimmed, footnote in muted text.
- [ ] Open a file under `vendor/guzzlehttp/guzzle/src`: amber strip 34 px high under the tab bar, lock icon, bold label, "guzzlehttp/guzzle 7.x from vendor/. Edits are not saved to the package.", "Reveal in Finder" opens Finder at the file.
- [ ] Run "zenith external libraries: configure php include paths": dimmed window behind; dialog 760 wide (narrower window: window − 32); 44 px header "PHP" + X.
- [ ] Labels in a 150 px column; level select "Auto (composer.json: ^8.1)" and grey info hint "Level 8.1: …" under it; interpreter "PHP 8.x.y  Herd · ~/Library/…".
- [ ] "Include Path" tab with a 2 px blue underline; toolbar + − folder; grey hint at the right.
- [ ] List in a darker box with a 1 px border; user rows white mono with "added by you"; vendor rows green mono `vendor/x/y` with lock + "read-only · Composer"; selected row blue.
- [ ] Footer: "2 unsaved changes · one language-server restart on Apply" after two edits; Cancel with Esc keycap, Apply, blue OK with ↩ keycap, all 32 px.
- [ ] Add a folder, then delete it in Finder and reopen: red row, red "Folder not found" pill, red hint under the list, "Apply disabled: 1 invalid path", Apply dimmed.
- [ ] Apply a valid change: green check + "Applied. The PHP language server restarts and indexes 1 added path."
- [ ] Keyboard: Tab walks level → help → interpreter → … → toolbar → Cancel → Apply → OK and wraps; Shift-Tab from the first control lands on OK; ↑/↓ move the list selection; Enter = OK; Esc closes and focus returns to the editor.

## 8. Risks and pitfalls

- **Double focus tracking.** If both the modal root and `DialogFrame` call `track_focus(&self.focus_handle)`, focus breaks. Only the frame tracks it (D4).
- **Pinned debug selectors and labels.** Keep every `zenith-php-*` selector and the "Composer Packages (…)" row labels; several tests read them.
- **Blocking reads.** `read_capped`, `fs.is_dir` and `installed.json` reads must stay in `background_spawn` / async tasks, never in `render` or `set_active_pane_item` directly.
- **`ZButton` callbacks get `&mut App`.** Capture `cx.weak_entity()` first; never call `cx.listener` inside a `RenderOnce` closure.
- **Disabled OK.** `OK` stays enabled when the dialog is clean (it just closes); only Apply is blocked by invalid paths. `apply(true)` with missing paths returns early, so OK does nothing then: the footer text says why.
- **project_panel test time.** The crate's full test run is long; run the filtered set first, the full crate once before commit.

## 9. Builder prompt (paste-ready)

```
You are a Rust/GPUI implementer on Zenith, a fork of the Zed editor.
Repo: /Users/radiustheme/GithubRepos/zed. Start from branch develop; create branch ui/22-external-libraries.
Follow UI-22-external-libraries-include-paths.md exactly, chunk 22.1 now (then repeat for 22.2 … 22.6, one commit each).
UI-00, UI-01 and UI-21 chunks 21.1-21.2 must be merged first; if crates/zenith_ui or zenith_php_tools::php_origin is missing, stop and report.
Fork rules:
- New code only in crates/zenith_* and in the fork module crates/project_panel/src/zenith_libraries.rs. Do not edit crates/project_panel/src/project_panel.rs or any other upstream file.
- Nothing user-visible says "Zed".
- No new key bindings (plan Q4 is open).
- Theme keys and zenith_ui::tokens only; never hard-code a hex colour.
- Never run Composer or project code; Composer files are read with the capped readers of chunk 22.2.
- Tests are the contract: never delete, skip or weaken a test; keep every zenith-php-* debug selector.
Before every gate:
  export CARGO_INCREMENTAL=0 DEVELOPER_DIR=/Applications/Xcode-27.2.0.app/Contents/Developer CARGO_TARGET_DIR=/Users/radiustheme/GithubRepos/zed/target
  df -h ~   (stop if under 30 GiB free)
Gate: cargo check -p zenith ; cargo nextest run -p <crates of the chunk> ; cargo clippy -p <crates> --tests -- -D warnings
If an API in the plan does not compile, stop and report the error and the plan line; do not invent another API.
Never push. Commit with the chunk's message using git commit --only <paths>.
Report: files changed, each gate command with its exit code, new test names, and the §7 items that need the owner's screenshot.
```

## 10. Open questions for the owner

1. **Library row text** "vendor · Composer · lock" needs a muted second label in the project panel row, which means a new render hook in `project_panel.rs` (over the plan-39 budget, already 9 lines). Recommend: keep "Composer Packages (read-only)" for now; revisit with UI-03 (project panel look) as one shared row-suffix hook.
2. **WordPress core as one node** with two folders inside. Recommend: keep two rows; grouping needs a synthetic folder entry in the panel model.
3. **"Scanning vendor/ …" loading row.** Recommend: skip; Zed loads ignored folders on expand and usually fast enough.
4. **⌘↓ on the External Libraries node.** Not bound today (plan 39 says it is: doc fix). Binding ⌘↓ in the project panel would collide with "open" muscle memory on other rows. Recommend: no binding; menu entry only.
5. **"Edit anyway" and real read-only.** Plan 39 says soft lock = banner only, file editable. The board implies the editor starts read-only and "Edit anyway" unlocks it. Recommend: make library files read-only on open with an "Edit anyway" button (PhpStorm does the same); this is a behaviour change, so it needs your yes. Until then 22.5 says "Library file." without "read-only".
6. **Toolbar hint wording.** Board says vendor rows come from composer.lock; code reads `vendor/`. Recommend the true text (D6).

## Plan doc fixes (for docs-editor)

- plan 39 "PHP modal" section: "⌘↓ is bound … to `zenith_external_libraries::JumpToSource`" is false; no such action or binding exists (checked `assets/keymaps/zenith.json`, `crates/zenith_external_libraries/src`, `crates/project_panel/src`).
