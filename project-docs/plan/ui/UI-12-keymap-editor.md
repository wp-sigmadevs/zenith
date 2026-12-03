# UI-12 — Keymap editor

| | |
|---|---|
| Boards | v3 `g11-system-agents/60-keymap-editor.html` + `.png` |
| Feature plan | project-docs/plan/29-settings-ui.md; project-docs/plan/31-phpstorm-migration.md (keymap preset, XML import) |
| Depends on | UI-00, UI-01 (`Badge`, `Tone`, `ZButton`, tokens) |
| Tier | T1 (UI). Chunk 12.2 rewrites the user's `keymap.json`: data-loss path, so it gets a backup, a confirm prompt and a test that the backup exists. |
| Size | M, 4 chunks (12.2 split into 12.2a/12.2b), about 9 builder-hours |
| Upstream lines | 5 sites in `crates/keymap_editor` (1 `mod` line, 1 header child, 1 source-cell statement, 1 modal child, 1 Cargo.toml line) |
| Crates | `keymap_editor` (new fork file `src/zenith_keymap.rs`; precedent `crates/project_panel/src/zenith_libraries.rs`) |

Verified against the repo, branch `ui/00-design-tokens` @ `73e36ee49f` (first pass `e18075c028`; see §0). `c.` = `cx.theme().colors()`, `s.` = `cx.theme().status()`, `T::` = `zenith_ui::tokens::`.

## 0. Verification (2026-12-03) @ 73e36ee49f

Planner re-check against code at `73e36ee49f` (branch `ui/00-design-tokens`). Corrections applied below; where a body line still shows an older number, this section wins.

| # | Correction | Evidence |
|---|---|---|
| 1 | `crates/keymap_editor/src/keymap_editor.rs` is 4539 lines (not 4675). | `wc -l` |
| 2 | `customize.rs:95-98` is stale. The writer is `set_base_keymap` at `crates/zenith_welcome/src/customize.rs:266-270` (`pub(crate)`, so copy its body into the fork file): `settings::update_settings_file(<dyn Fs>::global(cx), cx, move \|s, _\| s.base_keymap = Some(keymap.into()))`. `update_settings_file` is at `crates/settings/src/settings_file.rs:269`. | grep |
| 3 | A test harness exists: `setup_keymap_editor` (`keymap_editor.rs` ~`:4086`, builds `KeymapEditor::new` at `:4113`) returns `(fs, editor, cx)`. Test 12.2-4 uses it; drop the free-function fallback. | read |
| 4 | Line moves: `save` `:2801` (conflict check `:2820-2830`, warning re-save `:2862`); modal error banner `.when_some(self.error` `:3197`. | grep |
| 5 | Added test: at 1000x420 the Reset button lies inside the window. | design |
| 6 | Steps: Brief A = 12.1, 12.2a (preset bar + change count), 12.2b (reset with backup + confirm, data path). Brief B = 12.3. | home queue |
| 7 | Risk: Reset and Reassign write the user's `keymap.json` (data path): backup first, FakeFs only in tests. | R1, R4 |

Test matrix, every chunk: sizes 1000x700, 1400x900, 1000x420, each in One Light and Zenith Dark, themes loaded with `theme::LoadThemes::All(Box::new(assets::Assets))`. There is no Zenith Light theme yet. Fail-first.

## 1. Target (what the board shows)

Settings tab, page "Keymap": title `FS_TITLE` semibold "Keymap", line "Bindings come from the selected preset plus your changes. Saved to ~/.config/zenith/keymap.json." (path mono).
- **Header row** (gap 8): preset dropdown 28 px ("PhpStorm (macOS)" with keyboard icon); search field "Search by action name"; button "Search by shortcut" (keyboard icon); at the right "3 changes from preset" (muted) + button "↶ Reset to preset".
- **Table** columns ACTION (title `FS_BASE` semibold + action id mono `FS_PILL` muted below) | SHORTCUT (keycaps, "or" between alternatives) | ACTIVE IN (Workspace / Editor) | SOURCE (tag): "Preset" (neutral), "Custom" (warn, pencil icon), "Zenith" (info/accent), "Unbound" (neutral) + "+ Add shortcut" link in the shortcut cell. Row hover shows "+" and "↶" icon buttons at the right. Selected row: accent bg; focused row: accent ring.
- **Capture panel** (inline under the row, accent border, radius 8): "NEW SHORTCUT FOR REFORMAT CODE" caps header; hint "Press the keys now. Esc cancels, ⌫ clears."; capture field with keycaps and "Recording"; "Save ↵" (primary), "Cancel". Conflict card (warn soft bg, left accent): "⌥⇧R is already used by Toggle Agent Review", "Active in Workspace. Choose how to resolve it."; buttons "Reassign here, unbind Toggle Agent Review", "Keep both, this one wins in the editor", link "Use a different shortcut".

States: (1) preset dropdown open: "PRESETS" header, "Zenith (default)", "✓ PhpStorm (macOS) 251 bindings", "VS Code assumed", divider, "↗ Import PhpStorm keymap XML…". (2) search by shortcut: captured keys, "Showing actions bound to this exact shortcut", one row, "1 match. Press another shortcut to search again." (3) empty: 'No action matches "reformt"', "Check the spelling, or search by shortcut to find what a key does.", "Clear search". (4) loading "Loading actions 412 of 560" with bar; error card "keymap.json line 14 is not valid / Showing the preset only. Your changes are kept in the file." + "Open keymap.json" / "Dismiss".

Board notes (keyboard): Tab order Preset, Search, Search by shortcut, Reset to preset, list; arrows move rows, ⏎ edits, ⌫ removes. Source is text + icon, never colour alone. Conflicts name the other action.

Decoration: the settings nav (Appearance, Editor, Keymap, …), sample actions and counts, the title bar.

## 2. Today (verified in code)

Upstream's keymap editor (`crates/keymap_editor/src/keymap_editor.rs`, 4539 lines) is a center tab with nearly everything on the board.

| Element | Status | Where | Gap |
|---|---|---|---|
| Keymap editor tab (opened by `zed_actions::OpenKeymap`) | BUILT | `init` `keymap_editor.rs:87`, `KeymapEditor` `:432` | Not inside the settings tab (Q1) |
| Search by action name | BUILT | filter editor placeholder "Filter action names…" `:585` | Placeholder wording (keep) |
| Search by shortcut, exact match | BUILT | `ToggleKeystrokeSearch` `:80`, `ToggleExactKeystrokeMatching` `:82`, button `:2069-2094`, keystroke editor `:2128-2139` | none |
| Table: action, arguments, keystrokes, context, source | BUILT | `Table::new(COLS)` `:2141-2152` header `["", "Action", "Arguments", "Keystrokes", "Context", "Source"]` | Two-line action cell, "Active in" wording (Q2) |
| Source column | PARTIAL | `binding.keybind_source().map(KeybindSource::name)` `:2263-2267`; names "User", "Default", "Base", "Vim" (`crates/settings/src/keymap_file.rs:1404-1430`) | Tags "Custom", "Preset", "Zenith", "Unbound"; Zenith bindings (`assets/keymaps/zenith.json`) load as `KeybindSource::Default` (`crates/zed/src/zed.rs:2393-2398`) so they cannot be told apart by source |
| Source filter, conflict filter | BUILT | `SourceFilters` `:233-250`, `ToggleConflictFilter` `:76`, filter menu `:1706` | none |
| Edit / create / delete / copy | BUILT | actions `:60-86`; `KeybindingEditorModal` `:2483`; `remove_keybinding` `:3714-3760`; `save_keybinding_update` `:3636` | Modal instead of inline panel (Q2) |
| Conflict warning naming the other action, second Save keeps both | BUILT | `save` `:2801` (conflict check `:2820-2830`, re-save `:2862`) ('Your keybind would conflict with the "X" action'); same warning twice ⇒ saves | Button label |
| "Reassign here, unbind X" | MISSING | `remove_keybinding` can unbind a non-user binding (writes the removal through `KeybindUpdateOperation::Remove` with `target_keybind_source`, `keymap_file.rs:1304-1307`) | add a button in the modal |
| Edit in JSON | BUILT | `:2100-2112` | none |
| Preset (base keymap) picker | PARTIAL | not in the editor; in settings window page "Keymap" (`crates/settings_ui/src/page_data.rs:1691`) and welcome Customize (`crates/zenith_welcome/src/customize.rs:266-270`); options `BaseKeymap::OPTIONS` (`crates/settings/src/base_keymap_setting.rs:76-85`, "JetBrains (Default)" is the fork default) | dropdown in the editor header |
| "N changes from preset" | MISSING | count of `KeybindSource::User` rows | add |
| Reset to preset | MISSING | user file `paths::keymap_file()` (`crates/paths/src/paths.rs:282`) | add, with backup + confirm |
| Empty search state | BUILT | `render_no_matches_hint` (`empty_table_callback` `:2145-2148`) | wording |
| Keymap file error | BUILT elsewhere | load errors become a workspace notification (upstream) | in-editor card (Q3) |
| Import PhpStorm keymap XML | MISSING | plan 31, no code (`grep -rl keymap.xml crates/zenith*` empty) | OUT here: feature work for plan 31; this plan only reserves the menu slot (Q4) |

## 3. Decisions

- **D1. Extend upstream's editor in a fork file inside the crate** (`crates/keymap_editor/src/zenith_keymap.rs`, child module, so it can use private types like `KeymapEditor`, `ProcessedBinding`, `KeybindingEditorModal`). No new crate.
- **D2. Preset bar** = one new row above the search row: `Select`-style `PopoverMenu` with `ContextMenu` entries from `BaseKeymap::OPTIONS` (label, ✓ on the current one), writing `base_keymap` exactly as `set_base_keymap` (`customize.rs:266-270`) does; "N changes from preset" (N = rows whose `keybind_source() == Some(KeybindSource::User)` and not `is_unbound_by_unbind`); `ZButton::secondary("zenith-keymap-reset", "Reset to preset").icon(IconName::Undo)` disabled when N = 0.
- **D3. Reset to preset** asks first (`window.prompt(PromptLevel::Warning, "Reset the keymap to the preset?", Some("Your N changes are removed. A copy is saved as keymap_before_reset.json next to keymap.json."), &["Reset", "Cancel"], cx)`), copies `keymap.json` to `paths::config_dir().join("keymap_before_reset.json")` (overwrite) with `fs.copy_file`, and only if the copy succeeded writes `"[]\n"` with `fs.atomic_write`. A failed copy shows an error toast and writes nothing (fail closed).
- **D4. Source tags.** A cached set of Zenith bindings: parse `settings::ZENITH_KEYMAP_PATH` once with `KeymapFile::load_asset(path, Some(KeybindSource::Default), cx)` (`keymap_file.rs:180-184`) and keep `(keystrokes text, action name, context predicate text)` triples in a `Global`. Tag per row: `User` → "Custom" (`Tone::Warn`, `IconName::Pencil`); `Default` matching the Zenith set → "Zenith" (`Tone::Info`, `IconName::Sparkle`); other `Default`/`Base` → "Preset" (`Tone::Neutral`); `Vim` → "Vim" (`Tone::Neutral`); unbound rows (no keystrokes) → "Unbound" (`Tone::Neutral`). Text + tone, never colour alone (board note).
- **D5. Reassign button** in the edit modal: shown only while the conflict warning is up. It removes the first conflicting binding with upstream's `remove_keybinding` and then calls the modal's own save. Label: `format!("Reassign here, unbind {name}")`. The existing second-Save path stays as "keep both" (no new button; Q2).
- **D6. Kept from upstream:** table layout, modal (not inline), empty state, loading. Restyling them is many upstream sites.

## 4. Design → code mapping

| Board element | GPUI building block | Theme key / token | Size |
|---|---|---|---|
| Preset dropdown | `PopoverMenu::new("zenith-keymap-preset").trigger(Button::new("zenith-keymap-preset-trigger", label).start_icon(Icon::new(IconName::Keyboard)).end_icon(Icon::new(IconName::ChevronDown)).style(ButtonStyle::Outlined).tab_index(0))` + `ContextMenu::build` with `.header("Presets")` and `.toggleable_entry(label, selected, IconPosition::Start, None, handler)` (grep `pub fn toggleable_entry` in `crates/ui/src/components/context_menu.rs` for its argument order) | upstream | h 28 |
| Changes count | `Label(format!("{n} changes from preset")).size(LabelSize::Custom(T::FS_SMALL)).color(Color::Muted)`; n = 1 → "1 change from preset" | | |
| Reset | `ZButton::secondary(..).icon(IconName::Undo)` | kit | 24 |
| Source tag | `h_flex().gap_1().child(Icon::new(icon).size(IconSize::XSmall)).child(zenith_ui::Badge::new(label, tone))` | kit | |
| Reassign | `Button::new("zenith-keymap-reassign", label).style(ButtonStyle::Outlined)` (modal uses upstream buttons; keep them consistent) | upstream | |

## 5. Build chunks

Gate preamble (exact):
```
# home machine: no DEVELOPER_DIR
export CARGO_INCREMENTAL=0 CARGO_TARGET_DIR=/Users/srafiz/GithubProjects/zenith/target
# work machine: keep the old values (DEVELOPER_DIR=/Applications/Xcode-27.2.0.app/Contents/Developer, the work clone's own target dir)
df -h ~        # stop if less than 30 GiB free
cargo check -p zenith
cargo nextest run -p keymap_editor
cargo clippy -p keymap_editor --tests -- -D warnings
```
Branch every chunk from `ui/00-design-tokens`. Plan path: `project-docs/plan/ui/UI-12-keymap-editor.md`. Tests run the matrix of §0. Fork rules: README.md must start with the `> [!IMPORTANT]` review line; never remove it. Upstream lines only at the five sites of §6. Test settings init: `let store = SettingsStore::test(cx); cx.set_global(store);` (ERRATA 1). Key-press tests that expect a click also send `cx.simulate_event(gpui::KeyUpEvent { keystroke: gpui::Keystroke::parse("enter").unwrap() })` (ERRATA 3).

### Chunk 12.1 — Source tags

- Files: NEW `crates/keymap_editor/src/zenith_keymap.rs`; EDIT `crates/keymap_editor/src/keymap_editor.rs` (`mod zenith_keymap;` after `mod ui_components;` `:11`; source cell `:2263-2267`), `crates/keymap_editor/Cargo.toml` (`zenith_ui.workspace = true`).
- Steps:
  1. `zenith_keymap.rs`:
     ```rust
     #[derive(Clone, Copy, Debug, PartialEq, Eq)]
     pub(crate) enum SourceTag { Custom, Zenith, Preset, Vim, Unbound }

     pub(crate) fn source_tag(source: Option<KeybindSource>, is_zenith: bool, has_keystrokes: bool) -> SourceTag {
         if !has_keystrokes { return SourceTag::Unbound; }
         match source {
             Some(KeybindSource::User) => SourceTag::Custom,
             Some(KeybindSource::Vim) => SourceTag::Vim,
             _ if is_zenith => SourceTag::Zenith,
             _ => SourceTag::Preset,
         }
     }
     impl SourceTag { pub(crate) fn label(self) -> &'static str { match self { Self::Custom => "Custom", Self::Zenith => "Zenith", Self::Preset => "Preset", Self::Vim => "Vim", Self::Unbound => "Unbound" } } }

     struct ZenithBindings(HashSet<(String, &'static str, Option<String>)>);
     impl gpui::Global for ZenithBindings {}

     fn zenith_bindings(cx: &mut App) -> &ZenithBindings  // lazily filled from KeymapFile::load_asset(settings::ZENITH_KEYMAP_PATH, Some(KeybindSource::Default), cx); on Err: empty set + log::error!
     ```
     Key of a binding: `(keystrokes joined by " " via `KeybindingKeystroke::unparse(os)` (`crates/gpui/src/platform/keystroke.rs:405`, `os = cx.platform_info().os`), action.name(), predicate().map(|p| p.to_string()))`. Use the same function for the asset bindings (`gpui::KeyBinding::keystrokes()`) and for the row's `binding.binding.keystrokes` (`Rc<[KeybindingKeystroke]>`, `keymap_editor.rs:1770`).
     `pub(crate) fn source_cell(binding: &ProcessedBinding, cx: &mut App) -> AnyElement` → the §4 tag element; `.aria_label(format!("Source: {}", tag.label()))` on the wrapper `div().id(..)`.
  2. `keymap_editor.rs:2263-2267`: replace the four-line `let source = binding.keybind_source()...into_any_element();` with `let source = zenith_keymap::source_cell(binding, cx);` (check that `cx` there is `&mut App`; if it is a `&mut Context<KeymapEditor>`, pass it as is: it derefs).
- Tests (`zenith_keymap.rs`):
  1. `source_tag` table: `(Some(User), false, true) → Custom`, `(Some(Default), true, true) → Zenith`, `(Some(Default), false, true) → Preset`, `(Some(Base), false, true) → Preset`, `(Some(Vim), false, true) → Vim`, `(None, false, false) → Unbound`.
  2. `#[gpui::test] fn test_zenith_set_contains_switch_project(cx: &mut gpui::App)`: `let store = SettingsStore::test(cx); cx.set_global(store);` (plus the actions crate init needed by `load_asset`: copy what `keymap_editor`'s existing tests call before loading keymaps, or `zed_actions`/`workspace` init; if `load_asset` reports unknown actions in the test build, assert `set.is_empty() == false` only for the actions registered and report). Assert the set contains the key of `"secondary-alt-shift-k": "zenith_title_bar::ToggleProjectSwitcher"` (`assets/keymaps/zenith.json:38`), `secondary` resolved to `cmd` on macOS.
- Commit: `feat(keymap_editor): Custom, Preset, Zenith and Unbound source tags`

### Chunk 12.2 — Preset bar, changes count, Reset to preset

- Split: 12.2a = steps 1, 2, 4 and tests 1, 4 (preset bar, change count); 12.2b = step 3 and tests 2, 3 (reset with backup + confirm; data path, Opus review).
- Files: `zenith_keymap.rs`; `keymap_editor.rs` (one child in the header `v_flex` at `:2040-2042`, before the search row).
- Steps:
  1. `impl KeymapEditor { pub(crate) fn zenith_changes(&self) -> usize }` counting `self.keybindings` with `keybind_source() == Some(KeybindSource::User) && !is_unbound_by_unbind()`; and `pub(crate) fn render_zenith_preset_bar(&self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement` (§4): dropdown left; `div().ml_auto()` with the count label and the Reset button right. Hook: `.child(self.render_zenith_preset_bar(window, cx))` as the first child of the `v_flex().gap_2()` at `:2040`.
  2. `pub(crate) fn preset_entries(current: BaseKeymap) -> Vec<(&'static str, BaseKeymap, bool)>` from `BaseKeymap::OPTIONS` (pure; tested). Entry click: `settings::update_settings_file(<dyn Fs>::global(cx), cx, move |s, _| s.base_keymap = Some(keymap.into()))` (`customize.rs:266-270`, `pub(crate)`: copy the body).
  3. Reset: `fn reset_to_preset(fs: Arc<dyn Fs>, n: usize, window: &mut Window, cx: &mut App)` per D3. Write logic as `async fn reset_keymap_file(fs: &dyn Fs, keymap: &Path, backup: &Path) -> anyhow::Result<()>`: if `fs.is_file(keymap).await` then `fs.copy_file(keymap, backup, fs::CopyOptions { overwrite: true, ..Default::default() }).await?`; then `fs.atomic_write(keymap.to_path_buf(), "[]\n".into()).await`. Errors: `workspace::Toast`/`log::error!` with "Could not reset the keymap: {err}" (use the notification style the editor already uses for save errors; grep `show_toast` or `NotificationId` in `keymap_editor.rs`).
  4. Tab order (board note): preset trigger `tab_index(0)`, search, keystroke toggle, Reset `tab_index` after them. Upstream's controls have no tab indexes; set only ours and report the resulting order.
- Tests:
  1. `preset_entries(BaseKeymap::JetBrains)` has exactly one `true`, at label `"JetBrains (Default)"`; length 8 on macOS (`#[cfg(target_os = "macos")]`).
  2. `#[gpui::test] async fn test_reset_keeps_a_backup(cx)`: `FakeFs` with `/config/keymap.json` = `[{"bindings":{"cmd-k":"editor::Format"}}]`; `reset_keymap_file(fs.as_ref(), "/config/keymap.json", "/config/keymap_before_reset.json")`; assert keymap is `"[]\n"` and backup equals the old text (literal).
  3. `test_reset_writes_nothing_when_backup_fails`: make the backup path's parent a file (`/config/keymap_before_reset.json/x` as backup path where `/config/keymap_before_reset.json` is a file) so copy fails; assert `Err` and keymap unchanged (literal old text).
  4. `test_changes_count`: build a `KeymapEditor` with `setup_keymap_editor(cx, keymap_json)` (`keymap_editor.rs` ~`:4086`, returns `(fs, editor, cx)`); keymap with one user binding → `zenith_changes() == 1`. Also: at 1000x420 the Reset button's bounds lie inside the window, in the 3x2 matrix of §0.
- Commit: `feat(keymap_editor): preset picker, change count and reset to preset with backup`
- Reviewers: `code-reviewer` (data path), `accessibility-engineer`.

### Chunk 12.3 — Reassign on conflict

- Files: `zenith_keymap.rs`; `keymap_editor.rs` modal render (`.when_some(self.error.as_ref(), ..)` banner at `:3197`): add `.children(self.render_zenith_reassign(cx))` after it.
- Steps:
  1. `impl KeybindingEditorModal { pub(crate) fn render_zenith_reassign(&self, cx: &mut Context<Self>) -> Option<AnyElement> }`: `Some` only when `self.error` is a warning AND the current keystrokes have a conflict (`self.keymap_editor.read(cx).keybinding_conflict_state.conflicting_indices_for_mapping(..)` exactly as `save` computes it at `:2820-2830`; factor that call into `fn zenith_first_conflict(&self, cx) -> Option<(usize, SharedString)>` in the fork file, returning the index and humanized action name; do not edit `save`).
  2. Click: `let other = keymap_editor.keybindings[index].clone();` then `cx.spawn(async move |this, cx| { remove_keybinding(other, &fs, keyboard_mapper.as_ref(), &aliases, os).await?; this.update(cx, |this, cx| this.save_or_display_error(cx)) })`. Errors go to `self.set_error(InputError::error(err), cx)`. After removal the conflict is gone, so `save` passes without the warning.
- Tests:
  1. `#[gpui::test] async fn test_reassign_removes_the_other_binding(cx)`: if upstream has a test harness for `KeybindingEditorModal` (grep `KeybindingEditorModal::new` in tests), use it with `FakeFs` keymap `[{"bindings":{"alt-shift-r":"zenith_agent_review::ToggleFocus"}}]`, edit "editor::Format" to `alt-shift-r`, press Save (warning), click Reassign; assert the keymap file contains `"alt-shift-r": "editor::Format"` and no longer `"zenith_agent_review::ToggleFocus"` under `alt-shift-r` (literal substrings). If no harness exists, test the file-level effect: call `remove_keybinding` + `save_keybinding_update` in sequence through a pure wrapper `async fn reassign(fs, other, new) -> Result<()>` and assert the same literals. Report which.
- Commit: `feat(keymap_editor): reassign a conflicting shortcut in one click`

## 6. Upstream hooks

| # | File | Change | Lines |
|---|---|---|---|
| 1 | `crates/keymap_editor/src/keymap_editor.rs:11` | `mod zenith_keymap;` | 1 |
| 2 | `keymap_editor.rs:2263-2267` (source cell) | 4 lines → `let source = zenith_keymap::source_cell(binding, cx);` | 1 (−4) |
| 3 | `keymap_editor.rs:2040` (header) | `.child(self.render_zenith_preset_bar(window, cx))` | 1 |
| 4 | `keymap_editor.rs` modal, after the error banner (`:3197`) | `.children(self.render_zenith_reassign(cx))` | 1 |
| 5 | `crates/keymap_editor/Cargo.toml` | `zenith_ui.workspace = true` | 1 |

5 sites, at the budget.

## 7. Visual acceptance

Owner, app on Zenith Dark, next to `60-keymap-editor.png`:
1. Open the keymap editor (⌘K ⌘S or command palette "Open Keymap"): above the search a preset dropdown showing "JetBrains (Default)", "N changes from preset" and "Reset to preset" at the right.
2. Source column: rows from your keymap.json say "Custom" (orange, pencil); Zenith's own shortcuts (e.g. Switch Project ⌘⌥⇧K) say "Zenith"; base keymap rows say "Preset"; actions with no key say "Unbound".
3. Pick "VS Code" in the dropdown: bindings change at once; pick "JetBrains (Default)" back.
4. Add a custom binding: the count goes up by one. Reset to preset: a confirm prompt; after Reset the count is 0, `keymap.json` is `[]`, and `keymap_before_reset.json` holds the old content.
5. Edit Reformat Code to ⌥⇧R: Save shows the conflict warning naming "Toggle Agent Review" and a "Reassign here, unbind Toggle Agent Review" button; clicking it saves and Toggle Agent Review loses ⌥⇧R.
6. Keyboard: Tab reaches the preset dropdown and Reset; VoiceOver reads "Source: Custom".

## 8. Risks and pitfalls

- R1. Reset rewrites the user's file: backup first, abort on backup failure (tests 12.2-2/3). Never delete the backup.
- R2. Zenith-tag matching depends on keystroke normalisation; a mismatch only mislabels "Zenith" as "Preset" (cosmetic). Test 12.1-2 pins one known binding.
- R3. Upstream sync: `keymap_editor.rs` is busy upstream; the four call sites are single lines and easy to re-apply.
- R4. Reassign does two writes (remove, then save); if the save fails after the removal, the other action has lost its key. Show the error and leave the modal open so the user can save again; note it in the report.

## 9. Builder prompt (paste-ready)

```
You are a Rust/GPUI implementer (gpui-ui-engineer) on Zenith, a Zed fork. Repo: the clone you are in (home: /Users/srafiz/GithubProjects/zenith).
Create branch ui/12-keymap-editor from ui/00-design-tokens (after UI-00 and UI-01 are merged).
Follow ONLY project-docs/plan/ui/UI-12-keymap-editor.md (read its §0 first).
Do chunk 12.1 now; repeat this prompt for 12.2a and 12.2b (Brief A), then 12.3 (Brief B), one chunk per session.
Fork rules:
- New code only in crates/keymap_editor/src/zenith_keymap.rs.
- Upstream lines ONLY the 5 sites in §6 of the plan.
- Nothing user-visible says "Zed".
- README.md must start with the "> [!IMPORTANT]" review line; add it if missing, never remove it.
- Never delete, skip or weaken a test. Never push. Never touch the real ~/.config files in tests (FakeFs only).
- If an API in the plan does not compile or a grep in the plan finds nothing, stop and report the exact error; do not guess.
Gates (run unpiped, report each exit code):
export CARGO_INCREMENTAL=0 CARGO_TARGET_DIR=/Users/srafiz/GithubProjects/zenith/target   (home; no DEVELOPER_DIR. Work machine: keep its DEVELOPER_DIR and target dir)
df -h ~   (stop if < 30 GiB free)
Tests: 1000x700, 1400x900, 1000x420 x {One Light, Zenith Dark}, LoadThemes::All(Box::new(assets::Assets)); no Zenith Light yet.
cargo check -p zenith ; cargo nextest run -p keymap_editor ; cargo clippy -p keymap_editor --tests -- -D warnings
Commit with the chunk's exact message (git commit --only <paths>).
Report: first line DONE|PARTIAL|BLOCKED; files changed; upstream lines (file:line); each gate with exit code; tests added and which fail without the change; screenshots the owner must take (§7 items for this chunk).
```

## 10. Open questions for the owner

1. **Keymap inside the settings tab** (board) vs upstream's own Keymap tab. Recommendation: keep upstream's tab; settings window already links to it. (Still open.)
2. **Inline capture panel and "Keep both" button** instead of upstream's modal (today: second Save keeps both). Recommendation: keep the modal; add only Reassign (12.3).
3. **In-editor keymap error card** ("keymap.json line 14 is not valid"): upstream shows a workspace notification. Recommendation: keep the notification.
4. **Import PhpStorm keymap XML** (plan 31): a separate feature (parse JetBrains XML, map action ids). Recommendation: plan it under plan 31 later; no menu entry until it exists.
5. **Preset names**: board "Zenith (default)", "PhpStorm (macOS)", "VS Code"; code "Zenith", "JetBrains (Default)", "VS Code" (`base_keymap_setting.rs:76-85`, upstream file). Recommendation: keep code labels (renaming touches upstream and the welcome page).

Recommended answers, all still open: Q1 keep upstream's tab; Q2 keep the modal and add only Reassign; Q3 keep the workspace notification; Q4 XML import later under plan 31; Q5 keep the code's preset labels.
