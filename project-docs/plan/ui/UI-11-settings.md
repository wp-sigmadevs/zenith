# UI-11 — Settings

| | |
|---|---|
| Boards | v3 `g1-shell/16-settings.html` + `.png` |
| Feature plan | project-docs/plan/29-settings-ui.md (F11); project-docs/plan/44-phpstorm-parity-round1.md (pinned-tabs row, ligatures row) |
| Depends on | UI-00, UI-01 (`Badge`, `Tone`, tokens). UI-09 (Restricted Mode wording only). Chunk 11.5: UI-56 56.5 (B37). |
| Tier | T1 (UI; writes the user's settings file through upstream's existing writer) |
| Size | M, 4 chunks (11.1-11.3, 11.5; +1 needing the owner), about 10 builder-hours |
| Upstream lines | 5 sites, about 10 lines in `crates/settings_ui` (2 `mod` lines, 1 init line, 1 delegating statement, 3 page lines in `page_data.rs`, 1 Cargo.toml line); new fork files inside that crate, precedent `crates/project_panel/src/zenith_libraries.rs`, `crates/editor/src/hover_popover/zenith_card.rs` |
| Crates | `settings_ui` (fork files `zenith_pages.rs`, `zenith_style.rs`), `settings_content` (fork file `zenith.rs`) |

Verified against the repo, branch `ui/00-design-tokens` @ `73e36ee49f` (first pass `e18075c028`; see §0). `c.` = `cx.theme().colors()`, `s.` = `cx.theme().status()`, `T::` = `zenith_ui::tokens::`.

## 0. Verification (2026-12-03) @ 73e36ee49f

Planner re-check against code at `73e36ee49f` (branch `ui/00-design-tokens`). Corrections applied below; where a body line still shows an older number, this section wins.

| # | Correction | Evidence |
|---|---|---|
| 1 | Line drift in `crates/settings_content/src/zenith.rs`: `ZenithOpenProjectWindow` derive `:98`, enum `:100`; `ZenithTodoScope` derive `:362`, enum `:364`; `ZenithLocalHistorySettingsContent` `:375`. | grep |
| 2 | The file has 29 public types, not 26 (`grep -c "^pub \(struct\|enum\)"` = 29). | grep |
| 3 | Missing rows added to 11.1: `templates.enabled` (`:191`), `rails.labels` (`:206`; BUILT 2026-12-07: "Show names under tool window icons", Window & Layout page, user file only, `crates/settings_ui/src/zenith_pages.rs`, default off), `empty_editor.hints` (`:84`), `splash.enabled` (`:74`). | `zenith.rs` |
| 4 | Test 11.1-2: `zenith.local_history.enabled` defaults to `true` (`assets/settings/default.json:3026`), so assert `item.field.file_set_in(SettingsUiFile::User, cx).0 == SettingsFile::Default`. | default.json |
| 5 | Test 11.3: no `Tone` fallback needed; `Tone` derives `Clone, Copy, Debug, PartialEq, Eq, Default` (`badge.rs:9`). | grep |
| 6 | New chunk 11.5 (blocked by B37 / UI-56 56.5): a `SettingsPageItem::ActionLink` in the Tools page titled "Settings Sync"; on click it builds `cx.build_action("zenith_settings_sync::Open", None)` and dispatches it to `settings_window.original_window`, copying the `ActionLink` at `page_data.rs:1695-1711`. No crate dependency, no upstream line. | `page_data.rs:1695` |
| 7 | The colour fn `settings_row` lives in `zenith_ui` (`settings_ui` has no `assets` dev-dependency, `Cargo.toml:77-85`), so light/dark tests of it run there. | Cargo.toml |
| 8 | Steps: Brief A = 11.1-11.3; Brief B = 11.5 (+ 11.4 only on the owner's "go"). | home queue B40 |

Test matrix, every chunk: sizes 1000x700, 1400x900, 1000x420, each in One Light and Zenith Dark, themes loaded with `theme::LoadThemes::All(Box::new(assets::Assets))`. There is no Zenith Light theme yet. Fail-first.

## 1. Target (what the board shows)

Main frame: settings screen with three columns.
- **Nav** (250 px, right border `c.border_variant`, padding 10 8): group headers in caps (`FS_PILL` 11 semibold, `c.text_muted`, padding 10 10 4): APPEARANCE, EDITOR, LANGUAGES, TOOLS, FRAMEWORKS, AGENTS, PRIVACY AND TRUST; items 24 px (`H_ROW`), radius 6, `FS_BASE`; selected item `c.element_selected` + semibold.
- **Top bar** (padding 12 24, bottom border): search field "Search settings ⌘F" (focused ring), segmented "User | Project" (24 px buttons, radius 5, active bg `c.element_selected` + ring), "Writes to ~/.config/zenith/settings.json", link "Open settings.json" at the right.
- **Group header** (padding 20 24 6): title `FS_HEAD` semibold + breadcrumb `FS_SMALL` muted ("Editor › Tabs").
- **Setting row** (min-height 56, padding 10 24 10 22, 2 px left border; accent when modified): title `FS_BASE` semibold, optional "Modified" badge (info tone); description `FS_SMALL` muted; JSON key in mono `FS_PILL` `c.text_placeholder` (e.g. `tab_bar.show_pinned_tabs_in_separate_row`). Control at the right: switch (accent), dropdown 28×170 (`BG_FIELD`, border, radius 6), number 96×28 with stepper + unit ("days"), chips 24 px (radius 5, `s.hint_background`, mono `FS_SMALL`, ✕) + "+ Add" ghost button; reset icon button 24×24 (↺) after modified controls; "Default: on" muted hint after a switch at its default.
- Rows on the board: Tabs (pinned tabs separate row, tab close button "On hover" modified, preview tabs); Fonts and ligatures (editor font family, size 14, Enable font ligatures `buffer_font_features.calt`); Local History (keep history for 30 days `zenith.local_history.retention_days`, Ignored folders chips `zenith.local_history.exclude`).

States:
- **Search** "ligat": "1 result" inside the field, only matching groups shown, the match highlighted (orange `mark`), note "Sections with no match are hidden. Esc clears the search."
- **Project scope**: "Writes to larkspur-shop/.zenith/settings.json"; rows set in the project file show "Modified" + "Project" (warn tone) badges and "User value: On hover"; rows not set in the project show "Using user value" (neutral); footer "🔒 Restricted Mode: project values are ignored until the project is trusted."
- **Validation**: font size 120 → field error border, "⚠ Must be between 6 and 72. Not saved."
- **No results**: magnifier, 'No settings match "ligtures"', "Try a shorter word, or search by key such as buffer_font."

Decoration: the title bar, the editor tab strip, sample values.

## 2. Today (verified in code)

The upstream settings editor already does most of what the board asks; it opens as its own window titled "Zenith — Settings" (`crates/settings_ui/src/settings_ui.rs:899`).

| Element | Status | Where | Gap |
|---|---|---|---|
| Settings screen with nav, pages, section headers as nav children | BUILT | `SettingsWindow` `settings_ui.rs:956`; pages `page_data.rs:65-83` (`settings_data`), `SettingsPage` `settings_ui.rs:1084`, `SettingsPageItem::SectionHeader` `:1090`, `NavBarEntry` `:1075`, `render_nav` `:3067` | Nav look and grouping differ (Q2) |
| Search across settings | BUILT | `render_search` `:3026`, placeholder "Search settings…" `:1803`, `SearchIndex` `:1026`, "No Results" / 'No settings match "q"' `render_no_results` `:3575-3590` | No match highlight, no result count (Q3) |
| User / Project scope | BUILT | `SettingsUiFile::{User, Project, Server}` `:1730`; file buttons `render_files_header` `:2842`; per-item `FileMask` `USER`/`PROJECT` `:1635-1637`; project writes `update_project_setting_file` `:4976` | Segmented look, "Writes to <path>" (Q2) |
| Open settings.json | BUILT | "Edit in settings.json" buttons `:533`, `:2966`, `:3863` | Label differs (keep upstream) |
| Reset to default per setting | BUILT | `reset_to_default_fn` `:182-240`, ↺ `IconButton` in `render_settings_item_layout` `:1443-1454` | Position after the control |
| "Modified in <file>" | BUILT (text) | `render_settings_item` `:1501-1503`, layout `:1455-1461` ("— Modified in User") | Badges "Modified" / "Project" / "Using user value", accent left border |
| JSON key shown per row | PARTIAL | copy-link icon `render_settings_item_link` `:1547` | Mono key under the description |
| Restricted Mode notice | BUILT | banner `:3984-4012` ("This project is in restricted mode. Some project settings may not apply.") | none |
| Controls: switch, dropdown, number with stepper, text, font picker | BUILT | renderers `init_renderers` `:525-686` (`bool` → `render_toggle_button` `:5102`, enums → `render_dropdown` `:5185`, numbers → `render_editable_number_field` `:5143`, `String` → `render_text_field` `:5037`, `FontFamilyName` → `render_font_picker` `:5266`) | none |
| String list control (chips + Add) | MISSING | no renderer for `Vec<String>` | add in `zenith_pages.rs` |
| Pinned tabs in a separate row | BUILT | `page_data.rs:4906-4925` "Pinned Tabs Layout" `tab_bar.show_pinned_tabs_in_separate_row` | none |
| Enable font ligatures toggle | MISSING | "Font Features" is `.unimplemented()` `page_data.rs:1062-1078`; default sets `"calt": true, "liga": true` (`assets/settings/default.json:49-55`) | derived bool field |
| Zenith settings pages | MISSING | 29 `zenith.*` types (structs and enums) in `crates/settings_content/src/zenith.rs` (root `SettingsContent.zenith` `settings_content.rs:326`, so user scope only) and none in `settings_data` | 3 new pages |
| `zenith.local_history.exclude` (board's chips row) | MISSING (no such setting) | `ZenithLocalHistorySettingsContent` `zenith.rs:375` has `enabled`, `retention_days`, `max_db_size_mb`, `max_file_size_kb`, `snapshot_external_changes` | OUT here (UI-34 owns local history); chips shown on `zenith.todo.patterns` and `zenith.external_libraries.paths` |
| Number range validation message | MISSING | number field clamps through `NumberFieldType::min_value/max_value` (`components/number_field.rs:28-39`) | OUT (Q4) |
| Settings as a center tab, opened with ⌘⌥, | MISSING (different by design) | `cmd-,` → `zed::OpenSettings` (window) `default-macos.json:1615`; `cmd-alt-,` → `zed::OpenSettingsFile` `:35` | Q1 |

## 3. Decisions

- **D1. Extend the upstream settings editor; do not build `zenith_settings_ui`.** Plan 29 asked to plug into upstream if it can take new sections; it can, through `settings_data`. The page types are private to `settings_ui`, so Zenith pages live in a fork file inside that crate, `crates/settings_ui/src/zenith_pages.rs`, wired by one `mod` line and three lines in `settings_data`. Same pattern as `project_panel/src/zenith_libraries.rs`.
- **D2. Three Zenith pages, after "Languages & Tools":** "Interface" (title bar, editor look, islands, tool window rails, navigation bar, editor and tab menus, inspection widget, hover card, Search Everywhere, welcome, open project, fonts and ligatures), "Tools" (Local History, Scratches, Inspections, TODO, Deployment, PHP, External Libraries, Agent Review), "Frameworks" (WordPress, Laravel, Next.js). Each feature is a `SectionHeader`, so it appears in the nav and in search. All items use `files: USER` (Zenith settings are not read from project files).
- **D3. Row look through one delegating statement.** `render_settings_item_layout` (`settings_ui.rs:1413`) gets one first statement that calls `zenith_style::item_layout` with the same arguments; the new function draws the board row (title + badges, description, mono key, control, reset after the control, accent left border when modified). Badges: "Modified" (`Tone::Info`) when `reset_fn.is_some()` (set in the current file and not the default); "Project" (`Tone::Warn`) when also `settings_window.current_file` is `SettingsUiFile::Project(_)`; "Using user value" (`Tone::Neutral`) when `modified_in == Some("User")`; any other `modified_in` keeps upstream's muted "Modified in X" text.
- **D4. String lists get a chips renderer** registered for `Vec<String>` from `zenith_pages::init_renderers(cx)` (one line after `init_renderers(cx);` at `settings_ui.rs:451`). Upstream does not render any `Vec<String>` field today (they are `.unimplemented()`), so registering the type changes no upstream row.
- **D5. Ligatures toggle is a derived `bool` field** on `buffer_font_features`: `pick` returns `Some(&false)` when `calt` is 0, `Some(&true)` when it is non-zero, `None` when absent (static references, no new storage); `write(Some(v))` sets both `calt` and `liga` to `v as u32`, `write(None)` removes both. Maps merge per key (`crates/settings_content/src/merge_from.rs:120-126`), so other user features survive.
- **D6. Kept from upstream, not restyled now:** nav, files header, search field, switch colour, dropdown, number field. They are upstream code; restyling each costs more upstream sites than the budget allows (Q2).
- **D7. Out of scope:** project-scope Zenith settings, number validation text (Q4), search highlight (Q3), center-tab settings (Q1), Agents pages (upstream AI page already has them, `page_data.rs:9104`), Trusted folders list (UI-09 owns trust).

## 4. Design → code mapping

| Board element | GPUI building block | Theme key / token | Size |
|---|---|---|---|
| Row container | `h_flex().id(title).min_h(px(56.)).py(px(10.)).pl(px(22.)).pr(px(24.)).gap(px(16.)).border_l_2()` | border `c.text_accent` when modified, else `gpui::transparent_black()` | min-h 56 |
| Title + badges | `h_flex().gap(px(8.))` + `Label(title).weight(gpui::FontWeight::SEMIBOLD).size(LabelSize::Custom(T::FS_BASE))` + `zenith_ui::Badge::new(..)` | kit | |
| Description | `Label(description).size(LabelSize::Custom(T::FS_SMALL)).color(Color::Muted).render_code_spans()` | `c.text_muted` | 12 |
| JSON key | `Label(json_path).buffer_font(cx).size(LabelSize::Custom(T::FS_PILL)).color(Color::Placeholder)` | `c.text_placeholder` | 11 |
| Reset | upstream `IconButton::new("reset-to-default-btn", IconName::Undo)` moved after the control | | 24 |
| "Default: on" | `Label("Default: on").size(LabelSize::Custom(T::FS_SMALL)).color(Color::Muted)` only for `bool` rows with `reset_fn.is_none()` and no `modified_in`: skip (needs the value; Q5) | | |
| Chip | `h_flex().h(px(24.)).pl(px(8.)).pr(px(4.)).gap(px(6.)).rounded(T::R_BADGE).bg(s.hint_background)` + mono label + `IconButton::new(.., IconName::Close).icon_size(IconSize::XSmall)` | `s.hint_background` | h 24 |
| Add field | upstream `SettingsInputField::new(..).with_placeholder("Add…").display_confirm_button()` (`components/input_field.rs`) | upstream | |

## 5. Build chunks

Gate preamble (exact):
```
# home machine: no DEVELOPER_DIR
export CARGO_INCREMENTAL=0 CARGO_TARGET_DIR=/Users/srafiz/GithubProjects/zenith/target
# work machine: keep the old values (DEVELOPER_DIR=/Applications/Xcode-27.2.0.app/Contents/Developer, the work clone's own target dir)
df -h ~        # stop if less than 30 GiB free
cargo check -p zenith
cargo nextest run -p <crates named in the chunk>
cargo clippy -p <same crates> --tests -- -D warnings
```
Branch every chunk from `ui/00-design-tokens`. Plan path: `project-docs/plan/ui/UI-11-settings.md`. Tests run the matrix of §0. Fork rules: README.md must start with the `> [!IMPORTANT]` review line; never remove it. Upstream lines only where this plan says. Test settings init: `let store = SettingsStore::test(cx); cx.set_global(store);` (ERRATA 1). `FontWeight` comes from `gpui` (ERRATA 5).

### Chunk 11.1 — Zenith pages (Interface, Tools, Frameworks)

- Crates: `settings_content`, `settings_ui`.
- Files: EDIT `crates/settings_content/src/zenith.rs` (fork file); NEW `crates/settings_ui/src/zenith_pages.rs`; EDIT `crates/settings_ui/src/settings_ui.rs` (1 line), `crates/settings_ui/src/page_data.rs` (3 lines).
- Steps:
  1. `zenith.rs`: add `strum::VariantArray, strum::VariantNames` to the derives of `ZenithOpenProjectWindow` (`:98`) and `ZenithTodoScope` (`:362`), exactly as `ShowCloseButton` does (`crates/settings_content/src/workspace.rs:268-281`). `strum` is already a dependency (`crates/settings_content/Cargo.toml:31`).
  2. `settings_ui.rs`: after the existing `mod` lines at the top add `mod zenith_pages;` (one line; D1).
  3. `page_data.rs` `settings_data` (`:65-83`): after `languages_and_tools_page(cx),` (`:71`) add `crate::zenith_pages::interface_page(),`, `crate::zenith_pages::tools_page(),`, `crate::zenith_pages::frameworks_page(),`.
  4. `zenith_pages.rs` (GPL-3.0-or-later header comment as other fork files): `use crate::{SettingsPage, SettingsPageItem, SettingItem, SettingField, USER};` and three functions returning `SettingsPage { title, items: Box::new([...]) }`. Write one helper macro to avoid 40 copies of the same 20 lines:
     ```rust
     /// One `zenith.<group>.<field>` row; `$ty` must have a renderer in `init_renderers`.
     macro_rules! zenith_item {
         ($title:literal, $desc:literal, $group:ident . $field:ident, $path:literal) => {
             SettingsPageItem::SettingItem(SettingItem {
                 title: $title,
                 description: $desc,
                 field: Box::new(SettingField {
                     organization_override: None,
                     json_path: Some($path),
                     pick: |c| c.zenith.as_ref()?.$group.as_ref()?.$field.as_ref(),
                     write: |c, v, _| {
                         c.zenith.get_or_insert_default().$group.get_or_insert_default().$field = v;
                     },
                 }),
                 metadata: None,
                 files: USER,
             })
         };
     }
     ```
     Rows (title — description from the field's doc comment in `zenith.rs`, shortened to one sentence; key):
     - Interface: header "Title Bar": "Zenith title bar" `title_bar.enabled`. "Editor Look": `look.enabled`. "Islands": "Rounded panels" `ui.islands`. "Tool Window Rails": `rails.enabled`; the labels row is built (2026-12-07) as "Show names under tool window icons" `rails.labels` in Window & Layout via `crates/settings_ui/src/zenith_pages.rs`, labels only, default off. "Templates": `templates.enabled`. "Empty Editor": "Show hints" `empty_editor.hints`. "Splash": `splash.enabled`. "Navigation Bar": `navbar.enabled`. "Menus": "Zenith editor menu" `editor_menu.enabled`, "Zenith tab menu" `tab_menu.enabled`. "Inspection Widget": `inspection_widget.enabled`. "Hover Card": `hover_card.enabled`. "Search Everywhere": `search.enabled`. "Welcome": `welcome.enabled`. "Open Project": "Open folders in" `open_project.window` (dropdown). Fonts and ligatures row comes in 11.2.
     - Tools: "Local History": `enabled`, `retention_days` ("Keep history for", days), `max_db_size_mb`, `max_file_size_kb`, `snapshot_external_changes`. "Scratches": `enabled`, `directory` (text), `use_project_cwd`, `project_panel_node`; `runners` is a map: row with `.unimplemented()` (opens JSON, as upstream does). "Inspections": `enabled`, `phpcs`, `phpstan`, `run_on_save`, `max_parallel`. "TODO": `enabled`, `highlight`, `scope` (dropdown), `dock` (dropdown, `DockPosition` already registered), `patterns` (chips, 11.2; until then `.unimplemented()`). "Deployment": `deploy.enabled`, `deploy.dock`. "PHP": "PHP binary" `php_tools.php_binary` (text). "External Libraries": `enabled`, `paths` (chips, 11.2; `.unimplemented()` until then). "Agent Review": `agent_review.enabled`.
     - Frameworks: "WordPress" `wordpress.enabled`, "Laravel" `laravel.enabled`, "Next.js" `nextjs.enabled`.
     Every `$path` is `"zenith.<group>.<field>"`.
  5. In `zenith_pages.rs` add `pub(crate) fn init_renderers(cx: &mut App)` that registers the two Zenith enums: `cx.default_global::<crate::SettingFieldRenderer>().add_basic_renderer::<settings::ZenithOpenProjectWindow>(crate::render_dropdown).add_basic_renderer::<settings::ZenithTodoScope>(crate::render_dropdown);` and call it from `settings_ui.rs` `init` right after `init_renderers(cx);` (`:451`, one line). (Child modules see the crate root's private items.)
- Tests (in `zenith_pages.rs`, `#[cfg(test)] mod tests`):
  1. `test_zenith_paths_are_unique_and_prefixed`: collect `json_path()` of every `SettingItem` in the three pages; assert each starts with `"zenith."` and the count of unique paths equals the item count. Also assert the three page titles `["Interface", "Tools", "Frameworks"]`.
  2. `test_zenith_item_reads_user_value` (`#[gpui::test] fn (cx: &mut gpui::App)`): `let store = SettingsStore::test(cx); cx.set_global(store);` then `cx.update_global(|s: &mut SettingsStore, cx| { s.set_user_settings(r#"{"zenith":{"local_history":{"retention_days":30}}}"#, cx); });` Find the item whose path is `"zenith.local_history.retention_days"` and assert `item.field.file_set_in(SettingsUiFile::User, cx) == (settings::SettingsFile::User, true)`; the item for `"zenith.local_history.enabled"` defaults to `true` (`assets/settings/default.json:3026`): assert `.0 == SettingsFile::Default`.
  3. `test_every_zenith_type_has_a_renderer`: for every item, `cx.default_global::<SettingFieldRenderer>()` after `crate::init_renderers(cx); init_renderers(cx);` contains `item.field.type_id()` (`AnySettingField::type_id`, `settings_ui.rs:203`). This catches a field rendered as nothing.
- Commit: `feat(settings_ui): Zenith settings pages (Interface, Tools, Frameworks)`

### Chunk 11.2 — Chips for string lists, ligatures toggle

- Files: `crates/settings_ui/src/zenith_pages.rs`.
- Steps:
  1. `fn render_string_list(field: SettingField<Vec<String>>, file: SettingsUiFile, _: Option<&SettingsFieldMetadata>, title: &'static str, _: &'static str, _: &mut Window, cx: &mut App) -> AnyElement`: read the value like `render_text_field` does (`settings_ui.rs:5046-5047`). Render `h_flex().flex_wrap().gap(px(6.)).max_w(px(330.)).justify_end()` of chips (§4); each chip's ✕ `IconButton` (`id = (json_path, index)`, `.aria_label(format!("Remove {item}"))`) calls `crate::update_settings_file(file.clone(), field.json_path, window, cx, move |s, app| (field.write)(s, Some(list_without_item), app)).log_err()`. After the chips: `SettingsInputField::new(format!("{}-add", field.json_path.unwrap_or("list")))` with `.with_placeholder("Add…")`, `.display_confirm_button()`, `.aria_label(format!("Add to {title}"))`, `.on_confirm(..)` that appends a trimmed, non-empty, not-yet-present value and writes. Register: `.add_basic_renderer::<Vec<String>>(render_string_list)` in `zenith_pages::init_renderers`. Switch the `todo.patterns` and `external_libraries.paths` rows from `.unimplemented()` to the macro.
  2. Ligatures row in the Interface page, header "Fonts and ligatures":
     ```rust
     SettingsPageItem::SettingItem(SettingItem {
         title: "Enable font ligatures",
         description: "Draw sequences like `=>`, `!==` and `->` as one glyph. Needs a font with ligatures.",
         field: Box::new(SettingField {
             organization_override: None,
             json_path: Some("buffer_font_features.calt"),
             pick: |c| c.theme.buffer_font_features.as_ref()?.0.get("calt").map(|v| if *v == 0 { &false } else { &true }),
             write: |c, v, _| {
                 let features = &mut c.theme.buffer_font_features.get_or_insert_default().0;
                 match v {
                     Some(on) => { features.insert("calt".into(), on as u32); features.insert("liga".into(), on as u32); }
                     None => { features.shift_remove("calt"); features.shift_remove("liga"); }
                 }
             },
         }),
         metadata: None,
         files: USER,
     })
     ```
     (`FontFeaturesContent(pub IndexMap<String, u32>)`, `crates/settings_content/src/theme.rs:15`.)
- Tests:
  1. `test_ligatures_pick_and_write` (pure, no gpui): `let mut c = SettingsContent::default();` → `pick(&c) == None`; `write(&mut c, Some(false), cx)` needs `&App`: make it `#[gpui::test]` and pass `cx`; then `c.theme.buffer_font_features.unwrap().0` equals `IndexMap::from([("calt".into(), 0), ("liga".into(), 0)])` and `pick == Some(&false)`; `write(None)` leaves an empty map.
  2. `test_string_list_add_and_remove` (`#[gpui::test]`, `fs::FakeFs`, `SettingsStore::test`, a settings window like `test_creates_settings_file_if_missing` `settings_ui.rs:7865` uses): helper functions `fn list_with(list: &[String], item: &str) -> Option<Vec<String>>` and `fn list_without(list: &[String], index: usize) -> Vec<String>` are what the closures call; test them directly: `list_with(&["TODO".into()], " FIXME ") == Some(vec!["TODO", "FIXME"])`, `list_with(&["TODO".into()], "TODO") == None`, `list_with(&[], "  ") == None`, `list_without(&["a".into(), "b".into()], 0) == vec!["b"]`.
- Commit: `feat(settings_ui): string list chips and a ligatures switch`

### Chunk 11.3 — Board row look (badges, key, accent border)

- Files: NEW `crates/settings_ui/src/zenith_style.rs`; EDIT `crates/settings_ui/src/settings_ui.rs` (1 `mod` line + 1 statement), `crates/settings_ui/Cargo.toml` (`zenith_ui.workspace = true`).
- Steps:
  1. `zenith_style.rs`: `pub(crate) fn row_badges(modified: bool, in_project: bool, modified_in: Option<&str>) -> Vec<(&'static str, zenith_ui::Tone)>` returning in order: `("Modified", Info)` if `modified`; `("Project", Warn)` if `modified && in_project`; `("Using user value", Neutral)` if `modified_in == Some("User")`. Then `pub(crate) fn item_layout(settings_window: &SettingsWindow, title, description, control, reset_fn, modified_in: Option<String>, json_path, sub_field, cx) -> Stateful<Div>` with the same signature as `render_settings_item_layout` (`settings_ui.rs:1413-1423`). Layout per §4: left `v_flex` (title row with badges; when `modified_in` is `Some(x)` and `x != "User"` add upstream's muted `format!("Modified in {x}")`), description, mono `json_path` (when `Some` and `!sub_field`); right `h_flex().gap(px(8.)).flex_none()` with the control, then the reset `IconButton` (copy `settings_ui.rs:1443-1454` exactly, including `aria_label("Reset to Default")`). Keep upstream's trailing `render_settings_item_link` call when `settings_window.sub_page_stack.is_empty()` (`:1465-1473`). `in_project = matches!(settings_window.current_file, SettingsUiFile::Project(_))`. Use `h_flex().id(title)` first (ERRATA 2) as upstream does.
  2. `settings_ui.rs`: `mod zenith_style;` next to `mod zenith_pages;`; first statement of `render_settings_item_layout`: `return zenith_style::item_layout(settings_window, title, description, control, reset_fn, modified_in, json_path, sub_field, cx);`. Upstream's body below stays (dead code is not allowed by clippy: if clippy flags `unreachable_code`, instead rename upstream's function body to nothing and make the whole function a one-line call: report which).
  3. Theme: the accent border reads `cx.theme().colors().text_accent`.
- Tests (in `zenith_style.rs`): `row_badges(true, false, None) == vec![("Modified", Tone::Info)]`; `row_badges(true, true, None) == vec![("Modified", Tone::Info), ("Project", Tone::Warn)]`; `row_badges(false, false, Some("User")) == vec![("Using user value", Tone::Neutral)]`; `row_badges(false, false, Some("larkspur-shop")) == vec![]`. `Tone` derives `PartialEq, Debug` (`badge.rs:9`); compare the tones directly, no fallback. The colour fn `settings_row` lives in `zenith_ui` (`settings_ui` has no `assets` dev-dependency); test it there: light and dark values differ.
- Existing settings_ui tests must all pass unchanged (`cargo nextest run -p settings_ui`).
- Commit: `feat(settings_ui): board 16 setting rows with Modified and Project badges`
- Reviewers: `code-reviewer`, `accessibility-engineer` (badges are text labels inside the row; the row stays unlabeled by design, see the comment at `settings_ui.rs:1424-1427`).

### Chunk 11.5 — "Settings Sync" link (blocked by B37 / UI-56 56.5)

- Files: `crates/settings_ui/src/zenith_pages.rs` only. No crate dependency, no upstream line.
- Steps: in `tools_page()` add a `SectionHeader("Settings Sync")` and a `SettingsPageItem::ActionLink(ActionLink { title: "Settings Sync".into(), description: Some(..), button_text: "Open Settings Sync".into(), on_click, files: USER })`. `on_click` copies the closure at `page_data.rs:1695-1711`, but dispatches `cx.build_action("zenith_settings_sync::Open", None)` (an action name string, so `settings_ui` does not depend on the sync crate) to `settings_window.original_window`, then activates it and `window.remove_window()`. If the action is not registered (`build_action` errs) do nothing and `log::warn!`.
- Tests: the Tools page contains an `ActionLink` titled "Settings Sync"; clicking it with no `original_window` does not panic; matrix of §0.
- Commit: `feat(settings_ui): Settings Sync link in the Tools page`

### Chunk 11.4 — Settings shortcut (only on the owner's "go", Q1)

- `assets/keymaps/zenith.json` global block: `"secondary-alt-,": "zed::OpenSettings"` would take ⌘⌥, from `zed::OpenSettingsFile` (`default-macos.json:35`). Only if the owner says so; no code.

## 6. Upstream hooks

| # | File | Change | Lines |
|---|---|---|---|
| 1 | `crates/settings_ui/src/settings_ui.rs` top | `mod zenith_pages;` `mod zenith_style;` | 2 |
| 2 | `crates/settings_ui/src/settings_ui.rs:451` (`init`) | `zenith_pages::init_renderers(cx);` | 1 |
| 3 | `crates/settings_ui/src/settings_ui.rs:1413` (`render_settings_item_layout`) | first statement delegates to `zenith_style::item_layout` | 1 statement |
| 4 | `crates/settings_ui/src/page_data.rs:71` (`settings_data`) | 3 page calls | 3 |
| 5 | `crates/settings_ui/Cargo.toml` | `zenith_ui.workspace = true` | 1 |

5 sites, at the budget. Sync note for plan 13: `render_settings_item_layout`'s argument list is mirrored by `zenith_style::item_layout`; an upstream signature change breaks the build there (loud, safe).

## 7. Visual acceptance

Owner, app on Zenith Dark, next to `16-settings.png`:
1. ⌘, opens settings; the nav lists "Interface", "Tools" and "Frameworks" after "Languages & Tools"; expanding "Tools" shows Local History, Scratches, Inspections, TODO, Deployment, PHP, External Libraries, Agent Review.
2. Tools › Local History: "Keep history for" number field; change it to 30: the row gets a blue "Modified" badge, a blue left border, the ↺ after the field; ↺ resets and the badge goes.
3. Every row shows its JSON key in small mono text under the description.
4. TODO › patterns: chips with ✕ and an "Add…" field; adding "HACK" writes `"patterns": [..., "HACK"]` to settings.json; ✕ removes it.
5. Interface › Fonts and ligatures: switching "Enable font ligatures" off makes `->` two glyphs in the editor at once; settings.json shows `"calt": 0, "liga": 0`.
6. Switch to a project file (header button): a row set in the project shows "Modified" + orange "Project"; a row set only in the user file shows "Using user value".
7. Search "ligat": only the ligatures row; Esc clears. Search "ligtures": 'No settings match "ligtures"'.
8. Keyboard: Tab reaches every control including chip ✕ buttons and the Add field; screen reader reads "Remove TODO" on a chip ✕.

## 8. Risks and pitfalls

- R1. `render_settings_item_layout` is called from several places (`render_settings_item` `:1534`, sub-page rows); the delegate must keep the same behaviour for `sub_field` rows (no key line, no reset).
- R2. Upstream sync: page_data.rs changes often; keep the three lines together right after `languages_and_tools_page(cx),` so a conflict is obvious.
- R3. A Zenith field type with no renderer draws nothing silently; test 11.1-3 guards it.
- R4. Ligatures write sets `liga` too; a user who wants `calt` without `liga` edits JSON. Say so in the description? No: keep the board text; note in the report.
- R5. Zenith settings are user-only: never mark them `PROJECT`, or project rows will write keys the project loader ignores.

## 9. Builder prompt (paste-ready)

```
You are a Rust/GPUI implementer (gpui-ui-engineer) on Zenith, a Zed fork. Repo: the clone you are in (home: /Users/srafiz/GithubProjects/zenith).
Create branch ui/11-settings from ui/00-design-tokens (after UI-00 and UI-01 are merged).
Follow ONLY project-docs/plan/ui/UI-11-settings.md (read its §0 first).
Do chunk 11.1 now; repeat this prompt for 11.2 and 11.3 (Brief A), one chunk per session. 11.5 is Brief B (after B37). Do not do 11.4 unless the owner says go.
Fork rules:
- New code only in crates/settings_ui/src/zenith_pages.rs, crates/settings_ui/src/zenith_style.rs and crates/settings_content/src/zenith.rs.
- Upstream lines ONLY the 5 sites in §6 of the plan; nothing else in settings_ui.rs, page_data.rs or Cargo.toml.
- Nothing user-visible says "Zed".
- README.md must start with the "> [!IMPORTANT]" review line; add it if missing, never remove it.
- Never delete, skip or weaken a test. Never push.
- If an API in the plan does not compile, stop and report the exact error; do not guess.
Gates (run unpiped, report each exit code):
export CARGO_INCREMENTAL=0 CARGO_TARGET_DIR=/Users/srafiz/GithubProjects/zenith/target   (home; no DEVELOPER_DIR. Work machine: keep its DEVELOPER_DIR and target dir)
df -h ~   (stop if < 30 GiB free)
Tests: 1000x700, 1400x900, 1000x420 x {One Light, Zenith Dark}, LoadThemes::All(Box::new(assets::Assets)); no Zenith Light yet.
cargo check -p zenith ; cargo nextest run -p settings_ui -p settings_content ; cargo clippy -p settings_ui -p settings_content --tests -- -D warnings
Commit with the chunk's exact message (git commit --only <paths>).
Report: first line DONE|PARTIAL|BLOCKED; files changed; upstream lines added (file:line); each gate with exit code; tests added and which fail without the change; screenshots the owner must take (§7 items for this chunk).
```

## 10. Open questions for the owner

1. **Window or tab.** The board shows settings as a center tab opened with ⌘⌥,. Upstream opens a separate window with ⌘, (and ⌘⌥, opens settings.json). Turning it into a tab means rewriting upstream's window code. Recommendation: keep the window; optionally rebind ⌘⌥, (chunk 11.4).
2. **Restyle the nav, scope switch and search field** to the board (caps group headers, User | Project segmented control, "Writes to <path>")? Each is another upstream site (budget is full). Recommendation: not now; the function is all there.
3. **Search highlight and result count** need edits in upstream's search code. Recommendation: skip.
4. **Validation message** ("Must be between 6 and 72. Not saved."): upstream clamps silently. Recommendation: skip.
5. **"Default: on" hint** after switches: needs the effective value in the layout. Recommendation: skip; the Modified badge carries the same information.
6. **`zenith.local_history.exclude`** on the board does not exist. Recommendation: leave to UI-34 (Local History); the chips control here works for any string list.
7. **Settings Sync entry.** Show it as an `ActionLink` row in the Tools page that opens UI-56's own view, not as an embedded view (chunk 11.5). Recommendation: ActionLink.
8. **Rows for newer settings.** Add rows for `templates.enabled`, `rails.labels` (already built, see §0 row 3), `empty_editor.hints` and `splash.enabled` (chunk 11.1). Recommendation: Yes.

Open owner decision (2026-12-08, 11.3 built): the "Project" badge uses `Tone::Warn` (amber; UI-00 D7 reserves orange for "an agent did it"), but board 16 draws it orange. The code keeps `Tone::Warn` until the owner decides: keep amber, or add an orange tone for this badge.

Recommended answers to Q1-Q6 (still open): Q1 keep the settings window; Q2 no nav restyle now; Q3 skip search highlight; Q4 skip validation text; Q5 skip "Default: on"; Q6 leave `local_history.exclude` to UI-34.
