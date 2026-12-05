# UI-17 — Bookmarks

| | |
|---|---|
| Boards | v3 `g2-find/19-bookmarks.html` (+ `.png`); NOTES `g2-find/NOTES.md` §19 |
| Feature plan | project-docs/plan/28-bookmarks.md (F10) |
| Depends on | UI-00 (0.1, 0.2), UI-01 (`DialogFrame`, `TextField`, `Select`, `InlineMessage`, `ZButton`, `EmptyState`, `Count`, `Pill`, `KeyCaps`, `FocusRingExt`), UI-03 chunk 3.2 (`zenith_ui::ToolWindowHeader`) |
| Tier | T1 (one upstream hook line in `editor`) |
| Size | L, 4 chunks, about 14 builder-hours |
| Upstream lines | 1 hook line in `crates/editor/src/element.rs` + 1 appended block (about 14 lines) at the end of `crates/editor/src/editor.rs` |
| Crates | NEW `zenith_bookmarks` (GPL-3.0-or-later); `zenith` umbrella; `assets/keymaps/zenith.json` |

Verified against the fork `~/GithubRepos/zed`, branch `develop` @ `e18075c028`. `c.` = `cx.theme().colors()`, `T::` = `zenith_ui::tokens::`.

## 1. Target (what the board shows)

- **Tool window** "Bookmarks", left dock, rail icon bookmark, key ⌘2. Header = `ToolWindowHeader` (title, ⋯, ×). Toolbar (`.bt`, 30 px, padding 0 8, gap 2, bottom line `--border`): `+` add, `↑` `↓` previous/next, divider (1 × 14), `✎` edit, `🗑` delete, spacer, pill "5 bookmarks".
- **Groups by file** (`.bg`, 24 px, padding 0 10 0 8, gap 6): chevron, file icon, name (weight 500), folder (12 px `--text-3`, ellipsis), count (`.cnt`: min 20 × 16, pill, bg `--bg-hint`, 11 px semibold `--text-2`).
- **Bookmark rows** (`.bi`, min 40 px, padding 4 10 4 30, margin 0 4, radius 6, gap 10): glyph column 20 px (anonymous = bookmark icon `--accent-text`; mnemonic = badge `.mn` 18 × 18, radius 4, bg `--accent`, `--on-primary` 11 px bold); text column (description 13 px or "No description" italic `--text-3`; line preview mono 12 px `--text-3`, `--text-2` when selected); right `:14` (12 px `--text-3`, tabular). States: hover = `--hover`, rename ✎ and delete 🗑 replace `:line`; selected = `--sel`; keyboard focus = 2 px `--accent` inset ring; renaming inline (field, Enter saves, Esc cancels); unresolved (warning icon + "line changed since last open, nearest …", `:44` in `--warn`).
- **Mnemonic picker** (`.pop`, 344 px wide, padding 12 14, radius `--r-popover` 10, `shadow-pop`): title "Bookmark with mnemonic" + keycap `⌥F3`; grid 10 columns of 28 × 28 cells, gap 4 (`.cell`: radius 6, bg `--bg-field`, 1 px ring, 13 px 500); 0-9 then A-Z; used key = `--text-dis`, transparent, strike-through and a 4 px dot under it; hovered = `--sel` bg + 1 px accent ring; current = 2 px accent outline offset 1. Legend line "struck through with a dot: already used, picking it moves that bookmark here"; footer "Type a key or use arrows · ↵ set · ⎋ cancel".
- **Add / edit dialog** "Edit Bookmark": file + line (`includes/Core/Assets.php:23`, mono), "Description" field (focused), "Mnemonic" select ("0 to 9 or A to Z, or none"), warning banner "A is already used by Assets.php:26. Saving moves A to this line.", footer: danger ghost "Remove" left, "Cancel", primary "Save ↵".
- **Empty**: bookmark icon, "No bookmarks yet", "Mark a line to jump back to it later. Bookmarks are saved per project.", key list: `F3` toggle at line, `⌥F3` toggle with mnemonic, `⌃1` to `⌃9` jump to mnemonic.
- **Gutter glyphs** (16 px in the 44 px gutter, hit area 24 × 24): anonymous = bookmark glyph; mnemonic = digit or letter badge; hover tooltip "Bookmark 1 · Enqueue entry bundle" / "Assets.php:16 · ⌃1 jump here". Gutter glyph focus ring (tabbable from the editor).

## 2. Today (verified in code)

Upstream already ships bookmarks. Zenith has no bookmark code (`rg -n bookmark crates/zenith_*` finds only `zenith_deploy/src/dialog.rs:402`, which hides them).

| Element | Status | Where | Gap |
|---|---|---|---|
| Toggle at line, labels, next/previous, edit label | BUILT (upstream) | `crates/editor/src/bookmarks.rs`: `toggle_bookmark` :56, `toggle_bookmark_with_label` :65, `toggle_bookmark_at_row` :133 (pub), `edit_bookmark_at_anchor` :171, `go_to_next_bookmark` :276; actions `crates/editor/src/actions.rs:613,619,883,885,887` | No keys bound anywhere (`rg ToggleBookmark assets/keymaps` empty). |
| Store + anchors that follow edits | BUILT (upstream) | `crates/project/src/bookmark_store.rs`: `Bookmark{anchor,label}` :25, `ProjectBookmark{path,label,buffer,anchor}` :30, `toggle_bookmark` :293, `find_bookmark` :339, `edit_bookmark` :365, `all_bookmarks` (async) :493, `all_serialized_bookmarks` :546, event `BookmarksChanged`/`LabelChanged` :19 | none |
| Persistence per workspace | BUILT (upstream) | `crates/workspace/src/persistence.rs:1057-1071` (table `bookmarks`, row + label) | No mnemonic, no content hash. |
| List view | PARTIAL | upstream `ViewBookmarks` opens a multibuffer tab (`bookmarks.rs:346`); `crates/project_bookmarks` is a picker with preview (`project_bookmarks.rs:25-43`) | Board: dock tool window grouped by file. |
| Gutter glyph | PARTIAL | `Editor::render_bookmark` `crates/editor/src/editor.rs:4378` (IconButton `IconName::Bookmark`, `Color::Info`), called from `element.rs:2625` | No mnemonic badge, colour `Info` not accent. |
| Mnemonics 0-9 / A-Z, picker, ⌃digit jump | MISSING | none | New model, popover, actions. |
| Edit dialog with mnemonic + conflict | MISSING | upstream edit is an inline block (`add_edit_bookmark_block` :213) | New dialog. |
| Unresolved row (content hash) | MISSING | store keeps rows only | §10 Q2 (OUT of this plan). |
| Gutter glyph keyboard focus | MISSING | gutter buttons are not tab stops in any editor | §10 Q3 (OUT). |

## 3. Decisions

- **D1. New crate `zenith_bookmarks`, built on the upstream store.** No second bookmark store. The crate adds: mnemonics, the tool window, the picker, the dialog, the gutter badge renderer. Plan 28's "own store keyed by content hash" is replaced by upstream's store (it exists now). Rejected: forking `BookmarkStore`.
- **D2. Mnemonics model.** `Mnemonics` entity per project, `BTreeMap<char, MnemonicEntry>` with `MnemonicEntry { abs_path: Arc<Path>, anchor: Option<text::Anchor>, row: u32 }`. A mnemonic always sits on a store bookmark: setting one calls `BookmarkStore::toggle_bookmark` first when none exists at that line. Row now = anchor resolved through the open buffer (`BufferSnapshot::summary_for_anchor::<Point>`, `crates/text/src/text.rs:2537`) else `row`. On `BookmarkStoreEvent::BookmarksChanged` drop entries whose bookmark is gone (`find_bookmark` is None). Picking a used key moves it (board text).
- **D3. Persistence** with `db::kvp::KeyValueStore::global(cx)` `write_kvp`/`read_kvp` (pattern: `crates/zenith_search/src/mask_history.rs:63-91`), key `zenith_bookmarks.mnemonics.<project key>` where project key = the sorted visible worktree abs paths joined by `\n`; value JSON `[{"key":"A","path":"/abs/..","row":25}]`. Written on change (rows refreshed from anchors first) and on `BookmarksChanged`. Rejected: a new table in `workspace/persistence.rs` (upstream edit).
- **D4. Gutter badge via one hook line.** In `element.rs:2625` the render closure calls `zenith_bookmark_glyph(editor, *row, cx)` first. The appended block in `editor.rs` defines `pub struct ZenithBookmarkGlyph(pub fn(&mut Editor, DisplayRow, &mut Context<Editor>) -> Option<AnyElement>)` (a `gpui::Global`) and `fn zenith_bookmark_glyph(..)` that calls it when set. `zenith_bookmarks` sets the global and draws: mnemonic badge, or the bookmark icon in `Color::Accent`; click = `editor.toggle_bookmark_at_row(row, cx)` (pub, `bookmarks.rs:133`). Returns `None` when Zenith is off, so upstream's `render_bookmark` stays the fallback.
- **D5. Keys** (`assets/keymaps/zenith.json`, `"context": "Editor"` block): `f3` `editor::ToggleBookmark`; `alt-f3` `zenith_bookmarks::ToggleWithMnemonic`; `ctrl-0` … `ctrl-9` `["zenith_bookmarks::JumpToMnemonic", {"key":"0"}]` …; next/previous bookmark keys left unbound (§10 Q4). Workspace block: `cmd-2` `zenith_bookmarks::ToggleFocus` (`jetbrains.json:154` frees it: `"cmd-2": null`). `ctrl-digit` is `pane::ActivateItem` in the `Pane` context (`default-macos.json:680-689`); the `Editor` context is deeper, so it wins only inside an editor. Letters A-Z are jumped through the picker (⌥F3 then the key) or the tool window, not keys.
- **D6. Picker = `ModalView`** (workspace modal layer), not anchored at the line. Anchoring needs the cursor's pixel position from inside the editor element; §10 Q1.
- **D7. Edit dialog = `ModalView` with `DialogFrame`** (`EditBookmark` from the toolbar ✎ or the row ✎ or `zenith_bookmarks::EditBookmark` in the editor). Upstream's inline `EditBookmark` block stays for users of the upstream action.
- **D8. Tool window rows are a flat list** of `Row::File{path,count,collapsed}` / `Row::Bookmark{..}`. Rows have two heights (24 and 40), so `gpui::list` with a `ListState`, not `uniform_list`. Rebuilt on `BookmarksChanged`/`LabelChanged` and on `Mnemonics` notify.
- **Component gap:** none. Mnemonic badge is a 10-line private fn in `zenith_bookmarks` (`mnemonic_badge(key, cx)`) used by the gutter, rows and picker; it is not a general kit part.

## 4. Design → code mapping

| Board element | GPUI building block | Theme key / token | Size |
|---|---|---|---|
| Header | `zenith_ui::ToolWindowHeader::new("zenith-bookmarks-header", "Bookmarks")` | kit | 36 |
| Toolbar | `h_flex().h(px(30.)).px(px(8.)).gap(px(2.)).border_b_1().border_color(c.border_variant)`; `ZButton::icon_only(id, IconName::Plus / ArrowUp / ArrowDown / Pencil / Trash, label, ZButtonVariant::Ghost)`; divider `div().w(px(1.)).h(px(14.)).mx(px(4.)).bg(c.border_variant)`; `Pill::new("zenith-bookmarks-count", format!("{n} bookmarks"))` | kit | 30 |
| File group | `h_flex().id(("zenith-bm-file", ix)).h(T::H_ROW).pl(px(8.)).pr(px(10.)).gap(px(6.))`, `Disclosure`, `FileIcons::get_icon(path, cx)`, name `FontWeight::MEDIUM` (import `gpui::FontWeight`), folder `Label` `T::FS_SMALL` `Color::Placeholder`, `Count::new(n)` | `c.text`, `c.text_placeholder`, `s.hint_background` | 24 |
| Bookmark row | `h_flex().id(("zenith-bm-row", ix)).group("bm-row").min_h(px(40.)).py(px(4.)).pl(px(30.)).pr(px(10.)).mx(px(4.)).gap(px(10.)).rounded(T::R_CTL)`, `.hover(|s| s.bg(c.element_hover))`, selected `.bg(c.element_selected)`, `.focus_ring_inset(..)` | `c.element_hover`, `c.element_selected`, `c.border_focused` | 40 |
| Glyph | `div().w(px(20.)).ml(px(-4.))` with `Icon::new(IconName::Bookmark).color(Color::Accent)` or `mnemonic_badge` | `c.text_accent` / `c.border_focused` bg + `T::ON_PRIMARY` | 18 |
| Description | `Label::new(label).size(Custom(T::FS_BASE)).truncate()`; empty → `Label::new("No description").italic().color(Color::Placeholder)` | `c.text` / `c.text_placeholder` | 13 |
| Preview line | `Label::new(line_text).buffer_font(cx).size(Custom(T::FS_SMALL)).color(if selected { Color::Muted } else { Color::Placeholder }).truncate()` | | 12 |
| `:line` / hover actions | `Label::new(format!(":{}", row+1))` `.visible_on_hover`-swap: `div().group_hover("bm-row", |s| s.invisible())` and the actions `div().invisible().group_hover("bm-row", |s| s.visible())` with two `ZButton::icon_only` | | 12 |
| Inline rename | a `TextField` entity in the row; Enter → `BookmarkStore::edit_bookmark`, Esc → cancel | kit | 24 |
| Picker | `v_flex().w(px(344.)).px(px(14.)).py(px(12.)).bg(c.background).rounded(T::R_POPOVER).shadow(T::shadow_popup())`; grid = 4 `h_flex().gap(px(4.))` rows of up to 10 cells; cell `div().id(("zenith-bm-cell", ix)).size(px(28.)).rounded(T::R_CTL).bg(T::rgb(T::BG_FIELD)).border_1().border_color(c.border_variant)`; used: `.text_color(c.text_disabled).bg(transparent).line_through()` + 4 px dot `div().absolute().bottom(px(3.)).size(px(4.)).rounded_full().bg(c.text_disabled)`; hovered/arrow-selected: `.bg(c.element_selected).border_color(c.border_focused)` | as listed | 28 cells |
| Edit dialog | `DialogFrame::new("zenith-bm-edit", "Edit Bookmark", &focus)`; path `Label` buffer font; `TextField` "Description"; `Select::new("zenith-bm-mnemonic", "Mnemonic", value)` + hint label "0 to 9 or A to Z, or none"; `InlineMessage::new(Tone::Warning, ..)`; footer `ZButton::danger("zenith-bm-remove", "Remove").icon(IconName::Trash)`, `ZButton::secondary("zenith-bm-cancel", "Cancel")`, `ZButton::primary("zenith-bm-save", "Save").key_hint(..)` | kit | `DialogFrame` width (`dialog_width`, 560 max; the board card is a cropped sample) |
| Empty | `EmptyState::new(IconName::Bookmark, "No bookmarks yet").description("Mark a line to jump back to it later. Bookmarks are saved per project.")` + 3 rows `KeyCaps::for_action(..)` + text | kit | |
| Gutter badge | `mnemonic_badge(key)` at 17 px; anonymous icon `Color::Accent`; tooltip `Tooltip::with_meta(format!("Bookmark {key} · {label}"), None, format!("{file}:{line}"), cx)` | | 16–17 |

## 5. Build chunks

Gate preamble for every chunk (exact):
```
export CARGO_INCREMENTAL=0 DEVELOPER_DIR=/Applications/Xcode-27.2.0.app/Contents/Developer CARGO_TARGET_DIR=/Users/radiustheme/GithubRepos/zed/target
df -h ~        # stop if less than 30 GiB free
cargo check -p zenith
cargo nextest run -p zenith_bookmarks
cargo clippy -p zenith_bookmarks --tests -- -D warnings
```
Fork rule: README.md must start with the `> [!IMPORTANT]` review line; add it if missing, never remove it. Test settings init (ERRATA 1): `let store = SettingsStore::test(cx); cx.set_global(store);`.

### Chunk 17.1 — Crate, mnemonics model, persistence, actions and keys

- Files: NEW `crates/zenith_bookmarks/{Cargo.toml,LICENSE-GPL (symlink like other zenith crates),src/zenith_bookmarks.rs,src/mnemonics.rs}`; EDIT root `Cargo.toml` (members + `zenith_bookmarks = { path = "crates/zenith_bookmarks" }`), `crates/zenith/Cargo.toml` (feature `bookmarks` in the default list, optional dep), `crates/zenith/src/zenith.rs` (`#[cfg(feature = "bookmarks")] zenith_bookmarks::init(cx);`), `assets/keymaps/zenith.json`.
- Deps: `anyhow`, `collections`, `db`, `editor`, `gpui`, `language`, `project`, `serde`, `serde_json`, `settings`, `text`, `ui`, `workspace`, `zenith_ui`, `util`; dev: `gpui/test-support`, `project/test-support`, `editor/test-support`, `settings/test-support`, `workspace/test-support`, `fs/test-support`.
- Steps:
  1. `actions!(zenith_bookmarks, [ToggleFocus, ToggleWithMnemonic, EditBookmark, ...])` with doc comments; `#[derive(Clone, PartialEq, Deserialize, JsonSchema, Action)] #[action(namespace = zenith_bookmarks)] pub struct JumpToMnemonic { pub key: char }`.
  2. `mnemonics.rs`: `Mnemonics` (D2) with `set(key, buffer, row, cx)`, `remove(key)`, `key_at(abs_path, row, cx) -> Option<char>`, `location(key, cx) -> Option<(Arc<Path>, u32)>`, `used() -> Vec<char>`; subscribe to `project.read(cx).bookmark_store()` `BookmarksChanged` → prune + save. One `Mnemonics` per project, created by a `cx.observe_new(|workspace: &mut Workspace, window, cx| ..)` in `init` and kept in a `gpui::Global` `MnemonicsRegistry(HashMap<EntityId, Entity<Mnemonics>>)` keyed by `project.entity_id()`; the entry is removed in `cx.observe_release(&project, ..)`. Not owned by the panel: ⌃1 must work before the panel exists.
  3. Load on creation (D3, `read_kvp` in a background task, applied with `update`); save via `cx.background_spawn(kvp.write_kvp(key, json))`.
  4. `JumpToMnemonic` is a workspace action (`workspace.register_action` in the same `observe_new`): look up `location(key)`, open it with `workspace.open_abs_path(..)`, then in the returned editor `change_selections(SelectionEffects::scroll(Autoscroll::center()), window, cx, |s| s.select_ranges([p..p]))` with `p = Point::new(row, 0)` (as `go_to_next_bookmark`, `bookmarks.rs:276`). No location: nothing happens.
  5. Keys (D5).
- Tests (`#[gpui::test]`, `FakeFs`, project with `/root/a.php` 30 lines):
  - `test_set_mnemonic_adds_bookmark`: `set('1', buffer, 22)` → `bookmark_store.find_bookmark(..)` at row 22 is Some; `key_at(path, 22) == Some('1')`.
  - `test_mnemonic_moves_when_reused`: `set('A', b, 25)`, `set('A', b, 22)` → `location('A')` row 22; `key_at(path, 25)` None.
  - `test_mnemonic_follows_edit`: `set('2', b, 10)`; insert two lines at row 0 → `location('2')` row 12.
  - `test_mnemonic_dropped_when_bookmark_removed`: `set('3', b, 5)`; toggle the bookmark off → `location('3')` None.
  - `test_mnemonics_round_trip_json`: serialize then parse gives the same entries (pure fn `to_json`/`from_json`).
  - `test_jump_to_mnemonic_moves_cursor`: dispatch `JumpToMnemonic { key: '1' }` → active editor's newest selection head row 22.
- Commit: `feat(zenith_bookmarks): mnemonic bookmarks on the upstream store, keys and persistence`
- Reviewers: `code-reviewer`.

### Chunk 17.2 — Bookmarks tool window

- Files: NEW `crates/zenith_bookmarks/src/panel.rs`; EDIT `zenith_bookmarks.rs`.
- Steps:
  1. `BookmarksPanel` implementing `workspace::Panel` (pattern: `crates/zenith_wordpress/src/wp_hooks_panel.rs:437-482`): `persistent_name` "Bookmarks", position Left, `icon` `IconName::Bookmark`, `icon_tooltip` "Bookmarks" (Recent Files reads this name, UI-16), `toggle_action` `ToggleFocus`, `activation_priority` = next unused (grep `fn activation_priority` in `crates/zenith_*` and pick one not taken).
  2. Data: on `BookmarksChanged`/`LabelChanged` and on `Mnemonics` notify, spawn `BookmarkStore::all_bookmarks(&store, cx)` (`bookmark_store.rs:493`), group by `path`, sort by row; preview text = the bookmark row's line, trimmed, from the buffer snapshot (`text_for_range(Point::new(row,0)..Point::new(row, line_len))`, as `bookmark_store.rs:510-518`); rows in a `gpui::list` with `ListState`.
  3. Rendering per §4 (header, toolbar with count pill, file groups with `Disclosure` collapse, rows with states). `h_flex().id(..)` before any `.group`/`.on_click` (ERRATA 2).
  4. Keyboard: `menu::SelectNext/SelectPrevious/Confirm` on the panel focus handle; `Confirm` opens the location; `F2` (`zenith_bookmarks::Rename`, key in a `"BookmarksPanel"` context block) starts inline rename; `backspace` deletes (`BookmarkStore::toggle_bookmark` on that anchor). Toolbar ↑/↓ = previous/next row + open.
  5. Toolbar `+` = `editor::ToggleBookmark` dispatched to the active editor; ✎ = `EditBookmark` dialog (17.3; disabled until then); 🗑 = delete selected.
  6. Empty state (§4).
- Tests:
  - `test_panel_groups_by_file`: bookmarks at a.php:14, a.php:23, b.php:5 → rows `[File a.php (2), Bm 14, Bm 23, File b.php (1), Bm 5]`.
  - `test_panel_rename_inline_saves_label`: start rename on row 1, set text "Hook registration", dispatch `menu::Confirm` → store label is "Hook registration".
  - `test_panel_delete_removes_bookmark`: select row, dispatch the delete action → `all_serialized_bookmarks` lacks it.
  - `test_panel_empty_state`: no bookmarks → `debug_selector` `zenith-bookmarks-empty` present (`cx.debug_bounds`).
  - Key-press test of the toolbar `+` button via Space: after `simulate_keystrokes("space")` add `cx.simulate_event(gpui::KeyUpEvent { keystroke: gpui::Keystroke::parse("space").unwrap() });` (ERRATA 3).
- Commit: `feat(zenith_bookmarks): Bookmarks tool window grouped by file`
- Reviewers: `code-reviewer`, `accessibility-engineer`.

### Chunk 17.3 — Mnemonic picker and edit dialog

- Files: NEW `crates/zenith_bookmarks/src/picker.rs`, `src/dialog.rs`; EDIT `zenith_bookmarks.rs`.
- Steps:
  1. `MnemonicPicker` (`ModalView`, `EventEmitter<DismissEvent>`, `Focusable`): built with target `(buffer, row)` from the active editor's newest selection (`editor.selections.newest::<Point>(&editor.display_snapshot(cx))` then `MultiBuffer::point_to_buffer_point` `crates/multi_buffer/src/multi_buffer.rs:1971`). Grid per §4; `used` from `Mnemonics::used()`; current = the key already on this line.
  2. Keys: `on_key_down` with a single printable char `[0-9A-Za-z]` → `set(upper, ..)`, dismiss; arrows move the highlighted cell (wrap per row of 10); `menu::Confirm` sets the highlighted cell; `menu::Cancel` dismisses. Click on a cell sets it. Each cell `aria_label` "Mnemonic A, used by Assets.php line 26" for used ones.
  3. `ToggleWithMnemonic` (⌥F3): if the line has a bookmark with a mnemonic → remove both (PhpStorm toggles); else open the picker.
  4. `EditBookmarkDialog` (`ModalView` with `DialogFrame`): path line, `TextField` with the label, `Select` with `none, 0-9, A-Z` (`ui::ContextMenu::build` entries), conflict `InlineMessage` when the chosen key is used elsewhere (text: "{key} is already used by {file}:{line}. Saving moves {key} to this line."), Remove / Cancel / Save. Save = `BookmarkStore::edit_bookmark(buffer, anchor, label)` + `Mnemonics::set/remove`. Focus cycling comes from `DialogFrame` (UI-01: `FocusNextControl`/`FocusPreviousControl` → `move_focus`, the `zenith_deploy/src/dialog.rs:1511-1532` pattern, ERRATA 4); do not add a second handler.
  5. Wire toolbar ✎ and row ✎ to open the dialog; editor action `zenith_bookmarks::EditBookmark`.
- Tests:
  - `test_picker_letter_sets_mnemonic`: open picker at row 22; `simulate_keystrokes("c")` → `key_at(path, 22) == Some('C')`, modal dismissed.
  - `test_picker_used_key_moves_bookmark`: 'A' at 25; picker at 22; type "a" → 'A' at 22.
  - `test_toggle_with_mnemonic_removes_existing`: line with '1'; dispatch `ToggleWithMnemonic` → no bookmark, no mnemonic, no modal.
  - `test_dialog_conflict_message_and_save`: 'A' at 25; open dialog at 22; choose 'A' → conflict message visible (`debug_selector` `zenith-bm-conflict`); click Save → 'A' at 22, label saved.
  - `test_dialog_tab_order_wraps`: focus walk Description → Mnemonic → Remove → Cancel → Save → Description and Shift-Tab back (with a focusable sibling outside, ERRATA 4).
- Commit: `feat(zenith_bookmarks): mnemonic picker and edit dialog`
- Reviewers: `code-reviewer`, `accessibility-engineer`.

### Chunk 17.4 — Gutter badge (the upstream hook)

- Files: EDIT `crates/editor/src/element.rs` (1 line), `crates/editor/src/editor.rs` (appended block), NEW `crates/zenith_bookmarks/src/gutter.rs`.
- Steps:
  1. `element.rs:2625`, replace the closure body
     `|cx, _| editor.render_bookmark(*row, cx).into_any_element(),`
     with
     `|cx, _| crate::zenith_bookmark_glyph(editor, *row, cx).unwrap_or_else(|| editor.render_bookmark(*row, cx).into_any_element()), // Zenith`
  2. Append at the end of `editor.rs` (after `zenith_fold_chip`, `:13491-13500`):
     ```rust
     /// Zenith: lets `zenith_bookmarks` draw the bookmark gutter glyph (mnemonic badge).
     pub struct ZenithBookmarkGlyph(
         pub fn(&mut Editor, DisplayRow, &mut Context<Editor>) -> Option<AnyElement>,
     );
     impl gpui::Global for ZenithBookmarkGlyph {}

     pub(crate) fn zenith_bookmark_glyph(
         editor: &mut Editor,
         row: DisplayRow,
         cx: &mut Context<Editor>,
     ) -> Option<AnyElement> {
         let hook = cx.try_global::<ZenithBookmarkGlyph>()?.0;
         hook(editor, row, cx)
     }
     ```
     `DisplayRow` is `editor::display_map::DisplayRow` (`pub mod display_map` at `editor.rs:21`, `pub struct DisplayRow(pub u32)` at `display_map.rs:2614`); the block names it `crate::display_map::DisplayRow`.
  3. `gutter.rs`: `fn glyph(editor, row, cx) -> Option<AnyElement>`: buffer row via `editor.display_snapshot(cx)` + `display_point_to_point(DisplayPoint::new(row, 0), Bias::Left)` + `MultiBuffer::point_to_buffer_point`; `abs_path` via `BookmarkStore::abs_path_from_buffer` (`bookmark_store.rs:284`); mnemonic from the registry; element = `div().id(("zenith-bm-gutter", row.0 as usize)).size(px(24.)).flex().items_center().justify_center().cursor_pointer().child(badge or Icon::new(IconName::Bookmark).size(IconSize::XSmall).color(Color::Accent)).on_click(...toggle_bookmark_at_row...).tooltip(..)`. Set the global in `init`: `cx.set_global(editor::ZenithBookmarkGlyph(gutter::glyph))`.
- Tests:
  - `test_gutter_hook_returns_badge_for_mnemonic`: editor on a.php, `set('1', b, 2)`; call `editor::zenith_bookmark_glyph` through the global for row 2 → Some; row 3 with no bookmark is never asked (upstream filters rows), so also assert `gutter::mnemonic_for_row(..) == Some('1')` (pure helper).
  - Run the upstream bookmark tests: add `-p editor` to nextest with filter `bookmark`: `cargo nextest run -p editor bookmark`.
- Gate: add `cargo nextest run -p editor bookmark` and `cargo clippy -p editor --tests -- -D warnings`.
- Commit: `feat(zenith_bookmarks): mnemonic badges in the gutter`
- Reviewers: `code-reviewer`, `performance-engineer` (glyph runs per visible bookmark per frame: no allocation beyond the element; registry lookup is a map get).

## 6. Upstream hooks

| File | Line | Change | Lines |
|---|---|---|---|
| `crates/editor/src/element.rs` | 2625 | closure tries `zenith_bookmark_glyph` first | 1 (changed) |
| `crates/editor/src/editor.rs` | end of file | appended Zenith block (struct + fn) | about 14, appended |

Total: 1 hook line of 5, plus one appended block (fork rule: "upstream edit that can't be one line ⇒ append a block at end of file").

## 7. Visual acceptance

Against `19-bookmarks.png`, screenshots of the running app:
- [ ] ⌘2 opens the Bookmarks tool window: header, 30 px toolbar, count pill, groups by file with counts.
- [ ] Rows: glyph column, description or italic "No description", mono preview, `:line`; hover swaps `:line` for ✎ 🗑; selected and focus ring states.
- [ ] Inline rename: Enter saves, Esc cancels.
- [ ] F3 toggles a bookmark; ⌥F3 opens the picker grid, used keys struck through with a dot; typing a key sets it; ⌃1 jumps.
- [ ] Gutter: digit/letter badges for mnemonic bookmarks, accent bookmark glyph for anonymous ones, tooltip with file:line.
- [ ] Edit dialog: description, mnemonic select, conflict warning, Remove / Cancel / Save; Tab order wraps.
- [ ] Empty tool window: icon, title, text, three key rows.
- [ ] Restart: bookmarks, labels and mnemonics come back.

## 8. Risks and pitfalls

- `all_bookmarks` opens every bookmarked buffer (`resolve_all`, `bookmark_store.rs:620`). Fine for tens; for hundreds keep it off the frame path (spawned task, as planned).
- Anchors live only while the buffer is loaded; the saved row in kvp can be stale if a file changes on disk while closed. Upstream has the same limit (row-only table). Unresolved detection is §10 Q2.
- `ctrl-digit` inside a terminal or panel still switches pane tabs (Pane context); expected.
- The hook closure runs inside `self.editor.update(..)`; `gutter::glyph` must not `update` the editor entity again (re-entrancy panic). It receives `&mut Editor` and `Context<Editor>`; use them directly.
- Mnemonic registry keyed by project entity: remote projects have no abs paths for `abs_path_from_buffer` → no mnemonics there (returns None; acceptable).

## 9. Builder prompt (paste-ready)

```
You are a Rust/GPUI implementer on Zenith, a fork of the Zed editor.
Repo: /Users/radiustheme/GithubRepos/zed. Start from branch `develop` with UI-00, UI-01 and UI-03 chunk 3.2 merged; create `ui/17-bookmarks`.
Follow UI-17-bookmarks.md, chunk 17.1 only, then stop and report. Then 17.2, 17.3, 17.4, one chunk per session.
Fork rules:
- New code in crates/zenith_bookmarks (GPL-3.0-or-later). Upstream edits only in chunk 17.4: exactly the one line in element.rs and the appended block at the end of editor.rs.
- Keys only in assets/keymaps/zenith.json.
- README.md must start with the `> [!IMPORTANT]` review line; add it if missing, never remove it.
- Nothing user-visible says "Zed". Colours from cx.theme() or zenith_ui::tokens; no hex literals.
- Tests: `let store = SettingsStore::test(cx); cx.set_global(store);`; `.id(..)` before group/hover/click; key-press tests send a KeyUpEvent after simulate_keystrokes.
- Never push, never delete or weaken a test, never run cargo clean. A test that contradicts the plan: stop and report.
Gates (unpiped, report exit codes):
  export CARGO_INCREMENTAL=0 DEVELOPER_DIR=/Applications/Xcode-27.2.0.app/Contents/Developer CARGO_TARGET_DIR=/Users/radiustheme/GithubRepos/zed/target
  df -h ~   (stop if under 30 GiB free)
  cargo check -p zenith
  cargo nextest run -p zenith_bookmarks   (17.4 adds: cargo nextest run -p editor bookmark)
  cargo clippy -p zenith_bookmarks --tests -- -D warnings
If an API in the plan does not compile, STOP and report; do not guess.
Report: files changed, gate commands with exit codes, tests added, screenshots for the owner (§7).
```

## 10. Open questions for the owner

1. **Picker position**: centred modal (planned) or anchored at the line as drawn? Anchoring needs editor-element pixel positions (a second upstream hook). Recommendation: centred for now.
2. **Unresolved bookmarks** ("line changed since last open, nearest …"): needs a line-content hash in storage and a re-match on open. Upstream's table has row + label only. Recommendation: OUT of this plan; follow-up in `zenith_bookmarks` storing hashes in kvp next to mnemonics.
3. **Gutter glyph as a tab stop** from the editor: no gutter element is focusable today. Recommendation: OUT; the tool window and ⌃digit cover keyboard users.
4. **Next/previous keys**: board shows only toolbar arrows; upstream `editor::GoToNextBookmark` / `GoToPreviousBookmark` have no key. Owner picks keys; none bound until then.
5. **Letter jumps**: A-Z have no direct key (PhpStorm opens a bookmarks popup). Planned: the tool window. OK?
