# UI-25 — Refactoring dialogs

| | |
|---|---|
| Boards | v3 `g3-php/26-refactoring.html` + `.png` |
| Feature plan | project-docs/plan/09-refactoring.md (M1 engine and M2 preview modal built; wired in `crates/zenith/src/zenith.rs:68` behind feature `refactor`) |
| Depends on | UI-00, UI-01 (`DialogFrame`, `ZButton`, `ZCheckbox`, `TextField`, `Badge`, `ZBanner`, `InlineMessage`, `Spinner`, `EmptyState`, `KeyCap`), UI-41 chunk 41.1 (`DialogFrame::max_width`, `footer_start`), UI-23 chunk 23.2 (`zenith_templates::psr4::Source`) |
| Tier | **T2** for 25.1 and 25.5 (write, revert and remove project files on disk; new name is user input written into source) → Opus plan review, Opus R1/R2, `security-engineer`. Other chunks T1. |
| Size | XL, 9 chunks, about 38 builder-hours |
| Upstream lines | 0 |
| Crates | `zenith_ui` (one chunk), `zenith_refactor`; `assets/keymaps/zenith.json` (one binding) |

Verified against `~/GithubRepos/zed`, branch `develop` @ `e18075c028`.

## 1. Target (what the board shows)

- **1 Rename preview** (`.rv` grid: columns 400 | 1fr, rows 44 | auto | 1fr | auto; modal radius 12):
  - Header: pencil icon, "Rename class Order", inline name field "PurchaseOrder", close X.
  - Summary row (`.sm`, padding 8 16, 12 `--text-2`): chips "✓ 14 usages in 6 files" (ok), "→ 1 file rename" (info), "⚠ 3 need review" (warn); right: checkboxes "Search in comments and strings", "Rename file".
  - Left usage list (`.ul` bg `--bg-ring`): file rows (`.fr` 24 high, checkbox, file icon, path, right "N usages" 11 `--text-3`; selected `--sel`); usage rows (`.ur` padding-left 42, mono 12, `line:col` 40 wide `--text-3`, code). Review rows in `--warn` with ⚠, unchecked. "+2 more" row.
  - Right diff (`.df` bg editor, padding 8 12, gap 10): one card per file (`.dc` radius 6, 1 px `--indent-guide`): header (`.dh` 28, bg window, 12): file icon + path, right pill ("→ rename file → PurchaseOrder.php", "3 usages", "⚠ needs review · excluded"). Lines (`.dl` 22, mono 13): gutter 44 (`--linenum`), sign column 20 ("-"/"+", bold), removed `--diff-del-bg`, added `--diff-add-bg`, changed word `--diff-add-word`/`--diff-del-word`.
  - Footer (`.ft`, padding 10 16): help "Whole refactor is one undo step · Local History label: Before refactor"; Select all, None, Cancel [Esc], Refactor [↩] primary, 32 px.
- **2A Refactor This** (`.menu3` 340 wide, padding 4, rows 28): header "Refactor This · on calculateTotal()"; Rename… ⇧F6, Extract Method… ⌥⌘M, Extract Variable… ⌥⌘V, Extract Constant… ⌥⌘C, Change Signature… ⌘F6, Move Class… F6, Safe Delete… ⌘⌫, Introduce Parameter (later) dim.
- **2B Extract Method** dialog: name, visibility segmented + static, parameters table, return type, "Replace 1 duplicate", signature preview. (Board assumption; no engine.)
- **2C Change Signature** (`.mcard`, body padding 14 16 gap 12): current signature (`.sigp` mono, bg editor); table (`.tbl`: header 26 bg `--bg-field`; rows 30 mono; columns drag, Name, Type, Default, Required; selected `--sel`; new row `--ok-bg`; removed row struck through `--text-3` with ×); toolbar + − ↑ ↓; chips "+ new parameter", "− 1 removed"; "New signature" preview; warn callout "12 call sites. 9 are updated automatically, 3 need manual review: …. They are unchecked in the preview."; footer Preview (left), Cancel [Esc], Refactor [↩].
- **3D Safe Delete**: title "Safe Delete: Order::legacyNumber()"; error callout "… is still used in 3 places. Deleting it breaks these callers."; usages box header "Usages (3)" + right "language server: 3 · Phpactor: 3"; rows path:line + code; checkbox "Search in comments and strings"; warn line "Dynamic calls such as $order->{$method}() cannot be found. Check Local History if something breaks."; footer View usages (left), Cancel [Esc], "Delete anyway" (danger).
- **3E Move Class**: "Move class App\Models\Order to"; Target directory (folder button, error border on conflict); Target namespace + right "✓ PSR-4: App\ → app/"; checkboxes "Update namespace and use imports (14 usages, 6 files)", "Move the file with the class"; error callout "Conflict: … already exists in …. Pick another folder or rename first. Move is disabled."; warn callout "Not updated: the string 'App\Models\Order' in config/audit.php:14 is a string reference. It will be listed in the preview, unchecked."; footer Preview (dim), Cancel, Move (disabled).
- **3F Finding usages**: dialog with spinner "Finding usages across 214 files…" and "Esc cancels. Nothing is changed before you press Refactor."
- **3G Applied**: toast "Renamed Order to PurchaseOrder · 14 usages in 6 files · one undo step", Undo ⌘Z, Local History link.
- **3H No references**: error callout "Language server returned no references. PHPantom is still indexing. Retry in a moment, or run Rename without a preview limited to this file." + Retry (primary) + "Rename in this file only".
- Board assumptions (NOTES): Extract Method dialog and duplicate replacement assumed; Refactor This shortcuts other than ⌃T and ⇧F6 are PhpStorm defaults; Introduce Parameter greyed "later".

## 2. Today (verified in code)

| Element | Status | Where | Gap |
|---|---|---|---|
| Move Class / Safe Delete / Change Signature engines | BUILT | `crates/zenith_refactor/src/zenith_refactor.rs:324` `plan_move_class`, `:519` `plan_safe_delete`, `:662` `plan_change_signature`; tests `:893-1660` | Edits are not individually selectable. |
| Atomic apply with "changed since preview" and path checks | BUILT | `RefactorPlan::apply_to_disk` `zenith_refactor.rs:116`; tests `:1128-1360` | No undo of an applied refactor. |
| Preview modal: file list with checkboxes, All/None, diff card | PARTIAL | `crates/zenith_refactor/src/preview_modal.rs:26-330` (800×560, file-level only) | Usage rows, line:col, sign column, summary chips, review rows, kit frame. |
| Input for each refactor | PARTIAL | `PromptModal` text prompts `editor_actions.rs:536-620`; Change Signature spec "1, 0, +int $limit=10" (`:305-350`) | Board dialogs. |
| Refactor This | PARTIAL | `RefactorThisPicker` with 3 entries `editor_actions.rs:393-535`; keymap `ctrl-alt-shift-t` `assets/keymaps/zenith.json:200` | Menu at cursor, 8 rows with shortcuts. |
| Rename with preview | MISSING | upstream inline rename only (`editor::Rename`, `crates/editor/src/actions.rs:773`) | New: references from the language server (`Project::references` `crates/project/src/project.rs:4567`). |
| Extract Method / Variable / Constant | MISSING (actions only) | `ExtractMethod`, `ExtractVariable` declared, not handled (`zenith_refactor.rs:12-22`, `editor_actions.rs:1-4`) | No engine: dialog OUT (Q1); menu rows open the language server's code actions. |
| Finding-usages state | MISSING | `plan_and_preview` runs in the background with no UI (`editor_actions.rs:119-171`) | Dialog opens at once in a loading state. |
| Applied toast with Undo | MISSING | — | Needs a revert path. |
| Local History label "Before refactor" | MISSING | `zenith_local_history::checkpoint(buffer, text, label, cx)` `crates/zenith_local_history/src/capture.rs:738` needs an open `Buffer` | Q4. |

## 3. Decisions

- **D1. Plan 09's provider split stays; this plan is UI plus two model additions.** No Phpactor CLI (plan 09 M3) here.
- **D2. Per-usage inclusion in the model** (25.1): `FileDiff` gains `edits: Vec<PlannedEdit>` (byte range, new text, line, column, `included`, `review`). `file_diff` (`zenith_refactor.rs:799`) fills it; `FileDiff::recompute()` rebuilds `modified_content` and `replacements` from the included edits. Diffs not built with `file_diff` (parts of Move Class) have `edits` empty and keep file-level inclusion only. Serde: `#[serde(default)]` on the new field.
- **D3. Undo = revert on disk** (25.1): `RefactorPlan::revert_on_disk(fs, roots)` writes each written file's `original_content` back only when its disk content still equals `modified_content`, and restores a removed Move Class source when the target still holds the moved text. Same root/symlink checks as `apply_to_disk`. Files changed since apply are skipped and named in the result. One toast button; not the editor's ⌘Z (files were written on disk, not through buffers).
- **D4. Rename with preview uses references, not `perform_rename`.** `Project::perform_rename` applies edits to buffers at once (`project.rs:4877-4885`); a preview must not change anything before "Refactor". `Project::references` returns ranges without editing; the plan replaces each range's identifier with the new name. Class rename also renames the file when the file stem equals the old name ("Rename file" checkbox). "Search in comments and strings" adds text matches (`\bOld\b`, same regex style as `plan_safe_delete` `:527`) that are not references, as `review: true, included: false` rows.
- **D5. Shared anchored menu.** Refactor This and UI-24's Surround With both open a `ContextMenu` at the cursor. Kit piece `zenith_ui::AnchoredMenu` (25.2): a `ModalView` that shows an `Entity<ContextMenu>` at a window point. The editor position helper `zenith_refactor::cursor_menu_position(editor, window, cx)` lives here (`zenith_postfix` already depends on `zenith_refactor`, `crates/zenith_postfix/Cargo.toml`). UI-24 chunk 24.4 uses both.
- **D6. Refactor This rows dispatch actions;** the shortcut column is `ui::KeyBinding::for_action` (`crates/ui/src/components/keybinding.rs:84`), so it shows what the keymap really binds and nothing when unbound. No PhpStorm keys are added (Q2). Rename… → `zenith_refactor::RenameWithPreview` (new, also bound to `shift-f6` in `zenith.json`, Q3); Extract Method/Variable/Constant… → `editor::ToggleCodeActions { deployed_from: None, quick_launch: false }` (the language server's extract actions live there); Introduce Parameter → disabled "(later)".
- **D7. Every dialog uses `DialogFrame`** and opens immediately in a loading state; the scan task is stored on the dialog, so closing it (Esc) drops and cancels the scan.
- **D8. Not built here:** Extract Method dialog (2B; Q1), renaming or retyping existing parameters in Change Signature (engine supports reorder, remove, add; Q5), Phpactor count in Safe Delete ("language server: 3" only).

## 4. Design → code mapping

| Board element | GPUI building block | Theme key / token | Size |
|---|---|---|---|
| Preview frame | `DialogFrame::new("zenith-refactor-preview", title, &focus).max_width(px(1100.)).flush_body()` (UI-23 23.1 `flush_body`) | UI-01 | body `h(px(520.))` |
| Name field in header | `TextField` inside the title row (`DialogFrame` title is text: put the field in the body's first row instead, Q6) | UI-01 | w 260 |
| Summary chips | `Badge::new("14 usages in 6 files", Tone::Ok).icon(IconName::Check)` (UI-21 21.1 `Badge::icon`), `Tone::Info`, `Tone::Warn` | UI-01 | `T::H_PILL` |
| Usage list | `v_flex().w(px(400.)).bg(c.border)`, `uniform_list` rows | selected `c.element_selected` | rows `T::H_ROW` 24 |
| Usage row | `h_flex().pl(px(42.))`: `ZCheckbox`, `Label` `line:col` (`w(px(40.))`, `Color::Placeholder`), code `Label` buffer font `T::FS_SMALL` | review: `Color::Warning` + `IconName::Warning` | |
| Diff card | `v_flex().rounded(T::R_CTL).border_1().border_color(c.editor_indent_guide)`; header `h(px(28.))` `bg(c.background)` | | |
| Diff line | `h_flex().h(px(22.))`: gutter `w(px(44.))` `c.editor_line_number`, sign `w(px(20.))` bold, text buffer font 13 | removed `c.version_control_deleted.opacity(0.15)`, added `c.version_control_added.opacity(0.15)` (UI-00 diff mapping) | |
| Callouts | `ZBanner::new(Tone::Error \| Tone::Warn, msg).title(..)` | UI-01 | |
| Table (Change Signature) | `v_flex().rounded(T::R_CTL).border_1()`; header `h(px(26.)).bg(T::rgb(T::BG_FIELD))`; rows `h(px(30.))` with `TextField`s | new row `s.success_background`; removed: `Color::Placeholder` + strikethrough (`.line_through()`) | |
| Signature preview | `div().bg(c.editor_background).rounded(T::R_CTL).px(px(10.)).py(px(8.))` + buffer-font `Label` | | |
| Footer | `.footer_start(..)` + `.footer(ZButton::secondary(..).large().key_hint("Esc"))` + `.footer(ZButton::primary(..).large().key_hint("↩"))`; Safe Delete uses `ZButton::danger("zenith-safe-delete-anyway", "Delete anyway").icon(IconName::Trash)` | UI-01 | 32 |
| Loading | `Spinner::new("Finding usages")` + `Label "Finding usages across {n} files…"` + muted "Esc cancels. Nothing is changed before you press Refactor." centred | UI-01 | |
| Applied toast | `workspace::Toast::new(NotificationId::unique::<RefactorApplied>(), msg).on_click("Undo", ..)` (`crates/workspace/src/workspace.rs:743-761`) | upstream toast | |
| Refactor This menu | `zenith_ui::AnchoredMenu` + `ContextMenu::build(..).header(..)`, rows `.action(label, action)` / `.disabled(true)` | upstream menu | width `px(340.)` |

## 5. Build chunks

Gate preamble for every chunk:
```
export CARGO_INCREMENTAL=0 DEVELOPER_DIR=/Applications/Xcode-27.2.0.app/Contents/Developer CARGO_TARGET_DIR=/Users/radiustheme/GithubRepos/zed/target
df -h ~          # stop if less than 30 GiB free
```
Default gate: `cargo check -p zenith` ; `cargo nextest run -p zenith_refactor` ; `cargo clippy -p zenith_refactor --tests -- -D warnings`

### Chunk 25.1 — Model: per-edit inclusion and revert (T2)

- Goal: D2, D3. File: EDIT `crates/zenith_refactor/src/zenith_refactor.rs`.
- Steps:
  1. Add
     ```rust
     #[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
     pub struct PlannedEdit { pub start: usize, pub end: usize, pub new_text: String, pub line: usize, pub column: usize, pub included: bool, pub review: bool }
     ```
     and `#[serde(default)] pub edits: Vec<PlannedEdit>` on `FileDiff` (`:60`). `file_diff` (`:799`) fills `edits` (column = byte offset from the line start + 1; `line` from `line_of` `:481`), `included: true`, `review: false`.
  2. `impl FileDiff { pub fn recompute(&mut self) }`: when `edits` is empty, do nothing; else rebuild `modified_content` and `replacements` from included edits (same order logic as `file_diff`: later edits first), and set `is_included = edits.iter().any(|e| e.included)`. `pub fn set_edit_included(&mut self, ix: usize, included: bool)` calls `recompute`.
  3. `impl RefactorPlan { pub fn counts(&self) -> PlanCounts }` with `pub struct PlanCounts { pub usages: usize, pub files: usize, pub review: usize, pub file_renames: usize }` (usages = included non-review edits, or 1 per included diff without edits; file_renames = 1 when kind is `MoveClass` with different paths or `Rename { rename_file: true, .. }` from 25.5).
  4. `pub async fn revert_on_disk(&self, fs: &dyn Fs, roots: &[PathBuf]) -> Result<RevertReport>` with `pub struct RevertReport { pub restored: Vec<PathBuf>, pub skipped: Vec<PathBuf> }`. Reuse the root canonicalisation and path checks of `apply_to_disk` (`:116-…`): move them into a private `fn checked_path(&self, ..)` used by both (no behaviour change for apply; its tests stay green). For each included diff: load disk text; equal to `modified_content` → write `original_content`, else push to `skipped`. Move Class with removed source: if the source path is missing and the target's disk text equals its `modified_content`, write the source's original text back (taken from the target diff's `original_content`, as apply did) and remove the target only when the plan created it (target diff `original_content` empty).
- Tests:
  - `test_unticking_one_edit_keeps_the_others`: content `"Order a; Order b; Order c;"`, edits at the three `Order`s → `"PurchaseOrder"`; `set_edit_included(1, false)` → `modified_content == "PurchaseOrder a; Order b; PurchaseOrder c;"`, `replacements.len() == 2`.
  - `test_unticking_all_edits_excludes_the_file`: all three off → `is_included == false`.
  - `test_counts`: plan with two diffs (3 edits, 1 of them `review: true, included: false`; and 2 edits) → `PlanCounts { usages: 4, files: 2, review: 1, file_renames: 0 }`.
  - `test_revert_restores_written_files` (`#[gpui::test]`, FakeFs `/root/a.php` = `"old"`): plan diff old→new, `apply_to_disk` → disk `"new"`; `revert_on_disk` → disk `"old"`, `restored == [/root/a.php]`.
  - `test_revert_skips_files_changed_after_apply`: after apply, write `"edited"` → revert leaves `"edited"`, `skipped == [/root/a.php]`.
  - `test_revert_undoes_a_move`: reuse `test_move_writes_then_removes_source_and_respects_unticked` (`:1128`) setup; apply, then revert → source back with its old text, target removed.
  - `test_revert_refuses_paths_outside_the_project`: diff path `/elsewhere/x.php` → `Err`, nothing written (mirror `:1294`).
  - All existing tests pass unchanged.
- Commit: `feat(zenith_refactor): per-edit inclusion, plan counts and revert on disk`
- Reviewers: `code-reviewer` (Opus), `security-engineer`.

### Chunk 25.2 — `zenith_ui::AnchoredMenu` and `cursor_menu_position`

- Goal: D5. Files: NEW `crates/zenith_ui/src/anchored_menu.rs`, EDIT `crates/zenith_ui/src/zenith_ui.rs` (`pub use anchored_menu::AnchoredMenu;`); EDIT `crates/zenith_refactor/src/editor_actions.rs`.
- Steps:
  1. Kit type:
     ```rust
     /// A context menu shown at a window point as a modal (focus, Esc, click-outside dismissal from the modal layer).
     pub struct AnchoredMenu { menu: Entity<ContextMenu>, position: Point<Pixels>, _sub: Subscription }
     impl AnchoredMenu { pub fn new(menu: Entity<ContextMenu>, position: Point<Pixels>, cx: &mut Context<Self>) -> Self; pub fn position(&self) -> Point<Pixels>; }
     impl ModalView for AnchoredMenu { fn fade_out_background(&self) -> bool { false } }
     ```
     `Focusable` returns the menu's handle; `_sub` forwards the menu's `DismissEvent`; render = `deferred(anchored().position(self.position).anchor(gpui::Anchor::TopLeft).snap_to_window().child(self.menu.clone())).with_priority(1)` (pattern `crates/zenith_scratches/src/zenith_scratches.rs:933-940`). Add `workspace.workspace = true` to `zenith_ui/Cargo.toml` `[dependencies]` (UI-01 does not add it; `workspace` does not depend on `zenith_ui`, so there is no cycle).
  2. In `zenith_refactor::editor_actions`: `pub fn cursor_menu_position(editor: &Entity<Editor>, window: &mut Window, cx: &mut App) -> Point<Pixels>` exactly as UI-24 chunk 24.4 step 2 describes (`last_bounds` `crates/editor/src/editor.rs:2945`, `display_to_pixel_point` `:11220`, `gutter_dimensions(..).full_width()` `:12549`/`:1325`, `style` `crates/editor/src/config.rs:4`; fallback `bounds.center()`).
- Tests:
  - `zenith_ui`: `test_anchored_menu_sits_at_the_point`: window, `AnchoredMenu::new(menu with one entry "A" and debug selector "menu-a", point(px(100.), px(80.)))` → `cx.debug_bounds("menu-a").unwrap().origin.x >= px(100.)` and `.y >= px(80.)`.
  - `zenith_ui`: `test_escape_dismisses`: Esc → `DismissEvent` counter 1.
  - `zenith_refactor`: `test_cursor_menu_position_is_below_the_cursor_line`: editor with 5 lines, cursor on row 2 → returned y > editor bounds top + 2 × line height.
- Gate: `cargo check -p zenith` ; `cargo nextest run -p zenith_ui -p zenith_refactor` ; `cargo clippy -p zenith_ui -p zenith_refactor --tests -- -D warnings`
- Commit: `feat(zenith_ui): anchored menu at a point`
- Reviewers: `code-reviewer`, `accessibility-engineer`.

### Chunk 25.3 — Refactor This menu

- Goal: board 2A. File: EDIT `crates/zenith_refactor/src/editor_actions.rs`, `zenith_refactor.rs` (actions).
- Steps:
  1. Add actions `RenameWithPreview`, `ExtractConstant` to `actions!` (`zenith_refactor.rs:12-22`).
  2. Replace `open_refactor_this` (`editor_actions.rs:399-407`) and remove `RefactorThisPicker`, `EntryDelegate`, `ENTRIES` (`:393-535`). Add the pure `pub(crate) fn refactor_this_rows() -> Vec<(&'static str, Option<Box<dyn gpui::Action>>)>` (`None` = disabled row) and `pub(crate) fn refactor_this_header(word: &str, rest_of_line: &str) -> String`; build `ContextMenu::build(window, cx, |menu, _, _| menu.header(refactor_this_header(..)) ...)` from them where `word` is `ActiveFile.word` (header "Refactor This" when empty; add `()` only when the next non-space character after the word in the line is `(`). Rows with `.action(label, Box::new(action))` in board order: "Rename…" `RenameWithPreview`, "Extract Method…" / "Extract Variable…" / "Extract Constant…" → `editor::ToggleCodeActions { deployed_from: None, quick_launch: false }` (all three), "Change Signature…" `ChangeSignature`, "Move Class…" `MoveClass`, "Safe Delete…" `SafeDelete`, then a disabled entry "Introduce Parameter (later)". `ContextMenu` shows bound keys for `.action` rows itself.
  3. Show it with `workspace.toggle_modal(window, cx, |_, cx| AnchoredMenu::new(menu, cursor_menu_position(&editor, window, cx), cx))`.
  4. `ExtractMethod`, `ExtractVariable`, `ExtractConstant` handlers: `window.dispatch_action(Box::new(editor::ToggleCodeActions { deployed_from: None, quick_launch: false }), cx)` so the keymap can bind them later.
- Tests (workspace + PHP editor, cursor on `calculateTotal` in `"<?php\nfunction calculateTotal() {}\n"`):
  - `test_refactor_this_lists_eight_rows`: dispatch `RefactorThis` → active modal is `AnchoredMenu`; `refactor_this_rows()` labels == `["Rename…","Extract Method…","Extract Variable…","Extract Constant…","Change Signature…","Move Class…","Safe Delete…","Introduce Parameter (later)"]`.
  - `test_refactor_this_header_names_the_symbol`: `refactor_this_header("calculateTotal", "() {}")` == `"Refactor This · on calculateTotal()"`; `refactor_this_header("Order", " extends Model")` == `"Refactor This · on Order"`; `refactor_this_header("", "")` == `"Refactor This"`; and the last row of `refactor_this_rows()` has `None`.
  - `test_change_signature_row_opens_its_dialog`: select row 5 with `down` ×4 + Enter (with KeyUp, ERRATA 3) → active modal is `ChangeSignatureDialog` (25.7) or, before 25.7 lands, the existing `PromptModal`.
- Commit: `feat(zenith_refactor): Refactor This menu at the cursor`
- Reviewers: `code-reviewer`, `accessibility-engineer`.

### Chunk 25.4 — Preview modal restyle with usage rows, loading and applied states

- Goal: board 1, 3F, 3G. File: EDIT `crates/zenith_refactor/src/preview_modal.rs`, `editor_actions.rs` (`plan_and_preview`).
- Steps:
  1. State: `enum PreviewState { Finding { files: usize, _task: Task<()> }, Ready, Empty { message: SharedString } }` on `RefactorPreviewModal`; `plan: Option<RefactorPlan>`; `selected_file_index` stays. `plan_and_preview` (`editor_actions.rs:119-171`) opens the modal at once in `Finding { files: paths.len(), _task }`, the task computes the plan and calls `modal.update(|m, cx| m.set_plan(plan, cx))`. Keep `MAX_PHP_FILES` refusal before opening.
  2. Render with `DialogFrame` per §4; header title from the kind (`Move Class: X` → "Move class X", `Safe Delete: X`, `Change Signature: X`, Rename: "Rename class X" / "Rename X"). Body when `Ready`:
     - Summary row: chips from `plan.counts()` ("{usages} usages in {files} files", "{file_renames} file rename" only when > 0, "{review} need review" only when > 0); Rename only: the two checkboxes (25.5).
     - Left list (`uniform_list("zenith-refactor-usages", rows.len(), ..)`): flatten to rows `File(ix)` / `Edit(ix, eix)`; file row checkbox → `toggle_file_inclusion` (existing `:54`) which now also sets every edit's `included` and calls `recompute`; edit row checkbox → `set_edit_included`. Review edits show `IconName::Warning` + `Color::Warning`. Clicking a row selects the file.
     - Right: diff cards for all files with included or review edits, scrolled to the selected file (`ScrollHandle::scroll_to_item`). Card lines: for each edit (or each `TextReplacement` when `edits` is empty) a "-" line (old line text) and "+" line (new line text) with line numbers; review/excluded files show the original lines only with the pill "needs review · excluded".
     - `Finding`: centred spinner state per §4. `Empty`: `ZBanner::new(Tone::Error, message)` + actions (25.5 passes Retry / "Rename in this file only").
     Footer: `.footer_start(h_flex() IconName::CircleHelp + Label "Whole refactor is one undo step")`, buttons "Select all" / "None" (`set_all_files_included` `:61`), Cancel [Esc], primary label "Refactor" (Move Class: "Move"; Safe Delete: "Delete") [↩], disabled when nothing is included or `is_applying`.
  3. `apply` (`:79`): on success, before dismissing, show the toast: `Toast::new(NotificationId::unique::<RefactorApplied>(), format!("{done} · {usages} usages in {files} files · one undo step")).on_click("Undo", move |window, cx| ...)` where the click runs `plan.revert_on_disk(fs, roots)` in the background and shows `Toast::new(.., "Undid the refactor")` or, when `skipped` is not empty, `format!("Undid the refactor except {n} files changed since: {list}")`. `done` per kind: "Renamed X to Y", "Moved X", "Deleted X", "Changed the signature of X".
  4. Keep these selectors used by tests: `refactor-preview-modal` (move to the root `id`), `file-row-{ix}`, `select-all-btn`, `select-none-btn`.
- Tests:
  - `test_preview_modal_inclusion_toggle` (`zenith_refactor.rs:1031`) and `test_modal_apply_respects_unticked_rows_and_unsaved_editors` (`:1539`) pass unchanged.
  - `test_preview_opens_in_finding_state`: call `plan_and_preview` with a planner that waits on a `oneshot` → modal state is `Finding`; Esc → modal gone, planner future dropped (a `Drop` flag set).
  - `test_edit_row_untick_changes_the_written_text`: rename-like plan (`file_diff` with two edits); click the checkbox of edit row 2 (`debug_selector("zenith-refactor-edit-0-1")`) → apply → disk holds only the first replacement.
  - `test_applied_toast_undo_restores`: apply a one-file plan → `has_notification(&NotificationId::unique::<RefactorApplied>())`; run the toast's click handler → disk back to the original.
- Commit: `feat(zenith_refactor): refactor preview with usage rows, loading state and undo toast`
- Reviewers: `code-reviewer`, `accessibility-engineer`, `performance-engineer` (list of thousands of usages must use `uniform_list`).

### Chunk 25.5 — Rename with preview (T2)

- Goal: board 1 and 3H. Files: NEW `crates/zenith_refactor/src/rename.rs`; EDIT `zenith_refactor.rs` (`RefactorKind::Rename { old_name, new_name, file_path, rename_file: bool }`, `mod rename;`), `editor_actions.rs`, `assets/keymaps/zenith.json`.
- Steps:
  1. Pure planner:
     ```rust
     pub struct Reference { pub path: PathBuf, pub start: usize, pub end: usize } // byte offsets in that file's text
     pub fn plan_rename(old: &str, new: &str, defining_file: &Path, references: &[Reference], files: &[(PathBuf, String)], search_text: bool, rename_file: bool) -> anyhow::Result<RefactorPlan>
     ```
     Refuse (`Err`) when `new` is not an identifier (`[A-Za-z_\x80-\u{10FFFF}][A-Za-z0-9_\x80-\u{10FFFF}]*`, max 255 chars) or is a PHP reserved word (reuse the list idea of `zenith_templates::php_class::RESERVED`; copy the needed words into a local `const`, no crate dependency), or when a reference's text is not exactly `old` (a stale index: refuse instead of corrupting). Group references per file into `file_diff` edits; when `search_text`, add `\bold\b` matches not covered by a reference with `review: true, included: false`. `rename_file`: when `defining_file`'s stem equals `old`, target = same folder `{new}.php`; refuse when that file exists (`files` list) and record it like Move Class (`source_path`/`target_path` handling in `apply_to_disk` and `revert_on_disk` must cover `Rename` the same way: extend the `match &self.kind` arms).
  2. Action `RenameWithPreview`: active PHP editor, identifier under the cursor (`word_at` `editor_actions.rs:91`); open the preview modal in `Finding` with a header `TextField` prefilled with the word (all selected), and spawn: `project.update(cx, |p, cx| p.references(&buffer, cursor, cx))`; on `Ok(Some(locations))` convert each `Location { buffer, range }` to `Reference` (path from `buffer.read(cx).file()` absolute path, offsets from `range.to_offset(&snapshot)`), load the files (same loader as `plan_and_preview`), keep the references and files on the modal. Re-run `plan_rename` (background) whenever the name field, "Search in comments and strings" or "Rename file" changes (debounce 150 ms via `cx.background_executor().timer`). On `Ok(None)` or empty → `Empty` with message "Language server returned no references. It may still be indexing. Retry in a moment, or rename in this file only." and buttons `ZButton::primary("zenith-rename-retry", "Retry")` (re-spawns) and `ZButton::secondary("zenith-rename-local", "Rename in this file only")` (closes and dispatches `editor::Rename`). Name errors show under the field (`TextField::set_error`), Refactor disabled.
  3. Only after Q3 = yes: `zenith.json`, add a new block after the `"Editor && mode == full"` block that holds `ctrl-alt-shift-t` (`:191-200`): `{ "context": "Editor && mode == full && extension == php", "bindings": { "shift-f6": "zenith_refactor::RenameWithPreview" } }` with a one-line comment "PhpStorm's Rename key; inline rename stays on F2."
- Tests (`rename.rs`):
  - `test_plan_rename_replaces_references`: files `a.php` `"<?php class Order {}"` and `b.php` `"<?php use App\\Order; new Order();"`, references at the three `Order`s → `a.php` `"<?php class PurchaseOrder {}"`, `b.php` `"<?php use App\\PurchaseOrder; new PurchaseOrder();"`.
  - `test_plan_rename_refuses_bad_names`: `""`, `"2x"`, `"Pur chase"`, `"class"`, a 256-char name → `Err`.
  - `test_plan_rename_refuses_stale_reference`: reference range covering `"Ordr"` → `Err`.
  - `test_text_matches_are_review_rows`: `c.php` `"<?php $m = ['App\\Order'];"` with no references there and `search_text = true` → one edit `review: true, included: false`; `false` → no diff for `c.php`.
  - `test_rename_file_target_exists_is_refused`: `rename_file = true` and `PurchaseOrder.php` in `files` → `Err`.
  - `test_rename_file_moves_and_reverts` (`#[gpui::test]`, FakeFs): apply → `/root/PurchaseOrder.php` exists, `/root/Order.php` gone; `revert_on_disk` → reversed.
  - `test_no_references_shows_retry` (`#[gpui::test]`, project without a language server): dispatch `RenameWithPreview` → modal state `Empty`; `debug_bounds("zenith-rename-retry").is_some()`.
- Commit: `feat(zenith_refactor): rename with preview from language server references`
- Reviewers: `code-reviewer` (Opus R1 full diff, R2 fix diff), `security-engineer`.

### Chunk 25.6 — Safe Delete dialog

- Goal: board 3D. File: EDIT `editor_actions.rs` (replace the `PromptModal` path of `safe_delete` `:264-303`), NEW `crates/zenith_refactor/src/safe_delete_dialog.rs`.
- Steps: open `SafeDeleteDialog` in `Finding` state for the word under the cursor (no prompt; empty word → existing toast "Put the cursor on a class, function or method first"). Run `plan_safe_delete` (`zenith_refactor.rs:519`) through the `plan_and_preview` loader. Usages come from the plan's warnings/diffs as today; add `pub fn usages(&self) -> Vec<(PathBuf, usize /*line*/, String /*line text*/)>` on `RefactorPlan` for `SafeDelete` (from the scan `plan_safe_delete` already does; return them in a new `usages` field filled there, `#[serde(default)]`). Zero usages → open the normal preview (25.4) directly. Otherwise render per §1 3D: `ZBanner::new(Tone::Error, format!("{symbol} is still used in {n} places. Deleting it breaks these callers."))`; usages box "Usages ({n})" with right "text search: {n}" (the engine is a text scan, not a language server: say what it is); rows `path:line` + code; `ZCheckbox` "Search in comments and strings" (re-plans with comment/string matches included: add a `include_text: bool` argument to `plan_safe_delete`, default call sites pass `false`); `InlineMessage::new(Tone::Warn, "Dynamic calls such as $order->{$method}() cannot be found. Check Local History if something breaks.")`; footer start `ZButton::ghost("zenith-safe-delete-usages", "View usages").icon(IconName::ListTree)` (opens the preview, 25.4, with the usages), Cancel [Esc], `ZButton::danger("zenith-safe-delete-anyway", "Delete anyway").icon(IconName::Trash)` → preview of the deletion.
- Tests:
  - `test_safe_delete_with_usages_opens_the_dialog`: `a.php` defines `function legacyNumber() {}`, `b.php` calls it twice → `SafeDeleteDialog` with 2 rows; "Delete anyway" → `RefactorPreviewModal`.
  - `test_safe_delete_without_usages_goes_to_preview`: only the definition → active modal `RefactorPreviewModal`.
  - Existing `test_safe_delete_with_usages_warning`, `test_safe_delete_zero_usages`, `test_safe_delete_removes_only_the_symbol` pass (new argument `false`).
- Commit: `feat(zenith_refactor): Safe Delete dialog with usages`
- Reviewers: `code-reviewer`, `accessibility-engineer`.

### Chunk 25.7 — Change Signature dialog

- Goal: board 2C. Files: NEW `crates/zenith_refactor/src/signature_dialog.rs`; EDIT `zenith_refactor.rs`, `editor_actions.rs` (`change_signature` `:305-350` opens the dialog; keep `parse_signature_spec` and its test).
- Steps:
  1. Model: `pub fn current_params(def_content: &str, function_name: &str) -> Option<Vec<SignatureParam>>` using the same `regex` + `scan_balanced` + `pieces_of` as `plan_change_signature` (`:676-690`), parsing each piece `[type] $name [= default]` (a piece it cannot parse → `None`, dialog shows the existing toast "Cannot read the parameters of {name}").
  2. Dialog rows: `enum RowOrigin { Kept(usize), Added }`, `struct Row { origin, name: Entity<TextField>, type_hint: Entity<TextField>, default: Entity<TextField>, removed: bool }`. Kept rows: name and type read-only (engine cannot rename or retype; Q5). Toolbar: `ZButton::icon_only` + (add row), − (mark selected removed; an `Added` row is deleted), ↑ ↓ (move selected). Chips: `Badge::new("{n} new parameter(s)", Tone::Ok)`, `Badge::new("{n} removed", Tone::Error)`.
  3. Mapping to the engine: `reordered_indices` = kept, not removed rows' indices in table order; `added_params` = Added rows, appended in table order (engine appends after kept ones; an added row placed between kept rows shows the warning `InlineMessage::new(Tone::Warn, "New parameters are added at the end.")` and is rendered at the end in "New signature").
  4. "New signature" preview = `{function_name}({params}){return}` built from rows. Callout after a background dry run of `plan_change_signature` (on each change, debounced 150 ms): `ZBanner::new(Tone::Warn, ..)` titled "{calls} call sites." with the plan's warnings when not empty, else `ZBanner::new(Tone::Info, "{calls} call sites are updated automatically.")`. `calls` = number of edits outside the definition.
  5. Footer: start `ZButton::ghost("zenith-signature-preview", "Preview").icon(IconName::Eye)` (opens 25.4 with the plan), Cancel, Refactor (applies through the preview modal's `apply` path without showing it: build `RefactorPreviewModal` state is not needed; call `plan.apply_to_disk` and the toast code from 25.4 step 3, moved into `pub(crate) fn apply_plan(plan, workspace, window, cx)` shared by both).
- Tests:
  - `test_current_params`: `"function calculateTotal(Order $order, float $taxRate = 0.2, bool $legacyFlag = false): float {}"` → 3 params, names `["$order","$taxRate","$legacyFlag"]`, defaults `[None, Some("0.2"), Some("false")]`.
  - `test_dialog_maps_rows_to_the_engine`: remove row 2, add `string $currency = 'EUR'` → engine input `reordered_indices == [0, 1]`, `added_params == [SignatureParam { name: "$currency", type_hint: Some("string"), default_value: Some("'EUR'") }]`; "New signature" text == `"calculateTotal(Order $order, float $taxRate = 0.2, string $currency = 'EUR'): float"`.
  - `test_refactor_rewrites_calls`: callers file `"calculateTotal($o, 0.1, true);"` → after Refactor `"calculateTotal($o, 0.1, 'EUR');"`.
- Commit: `feat(zenith_refactor): Change Signature dialog`
- Reviewers: `code-reviewer`, `accessibility-engineer` (table keyboard: Tab through cells, ↑↓ buttons have labels).

### Chunk 25.8 — Move Class dialog

- Goal: board 3E. Files: NEW `crates/zenith_refactor/src/move_dialog.rs`; EDIT `editor_actions.rs` (`move_class` `:181-255` opens the dialog), `Cargo.toml` (`zenith_templates.workspace = true` for `psr4`).
- Steps: fields Target directory (`TextField` + folder `IconButton`, same picker as UI-23 23.5 step 1; directory must be inside the worktree: reuse the rules of UI-23 `parse_directory`, copied as a local function since it is `pub(crate)` there), Target namespace (`TextField`, prefilled from `zenith_templates::psr4::resolve_with_source` for the target directory; right of the field `Label "✓ PSR-4: {prefix}\\ → {dir}/"` `Color::Success` when `Some`, `Color::Warning` "not PSR-4 mapped" when `None`); checkboxes "Update namespace and use imports ({usages} usages, {files} files)" (counts from a background dry run of `plan_move_class`) and "Move the file with the class" (unchecked → plan with `target_path == source_path`, namespace-only). Conflict: target file exists on disk (`fs.metadata`) → `ZBanner::new(Tone::Error, ..)` "Conflict: {ns}\\{class} already exists in {path}. Pick another folder or rename first. Move is disabled." and Move + Preview disabled, directory field `set_error`. String references: `\b{old_fqn}\b` text matches in `'…'`/`"…"` not rewritten by the plan → `ZBanner::new(Tone::Warn, ..)` "Not updated: the string '{fqn}' in {path}:{line} is a string reference. It will be listed in the preview, unchecked." and added to the plan as `review` edits. Footer: Preview (start), Cancel, Move.
- Tests:
  - `test_move_dialog_prefills_psr4_namespace`: composer.json `{"autoload":{"psr-4":{"App\\":"app/"}}}`, target `app/Domain/Orders` → namespace field `App\Domain\Orders`.
  - `test_move_conflict_disables_move`: target file exists → Move button disabled (`debug_selector("zenith-move-confirm")` + the dialog's `can_move()` false).
  - `test_string_reference_is_a_review_row`: `config/audit.php` with `'App\\Models\\Order'` → plan has one `review: true, included: false` edit in that file.
  - Existing move tests (`:901`, `:1128-1260`, `:1614`) pass.
- Commit: `feat(zenith_refactor): Move Class dialog with PSR-4 target and conflicts`
- Reviewers: `code-reviewer`, `security-engineer` (target directory boundary).

### Chunk 25.9 — Remove the text prompts

- Goal: no dead code. File: EDIT `editor_actions.rs`.
- Steps: delete `PromptModal` (`:536-620`) once 25.6-25.8 no longer use it; keep `parse_signature_spec` and `test_parse_signature_spec` (`editor_actions.rs:652`) as they are, marked `#[cfg_attr(not(test), allow(dead_code))]`, until the owner answers Q7; never delete the test in this chunk. Update the module doc comment (`:1-4`).
- Tests: crate suite green.
- Commit: `refactor(zenith_refactor): drop the text prompts replaced by dialogs`
- Reviewers: `code-reviewer`.

## 6. Upstream hooks

None. Keymap change in `assets/keymaps/zenith.json` (fork file). Total 0/5.

## 7. Visual acceptance

`cargo run` with PHP language server on a Laravel app.

- [ ] Cursor on a method, ⌃⌥⇧T: menu under the cursor, header "Refactor This · on name()", 8 rows, last one dim; bound shortcuts on the right.
- [ ] ⇧F6 on `Order` class: dialog opens at once with a spinner "Finding usages across N files…"; Esc closes and nothing changes.
- [ ] Results: chips (usages, file rename, need review), file rows with counts, usage rows with `line:col`, review rows amber and unchecked; diff cards with -/+ sign column and red/green lines.
- [ ] Typing a new name updates the diff; "class" shows a field error and Refactor dims.
- [ ] Untick one usage: its card lines vanish; Refactor writes the rest; toast "Renamed Order to PurchaseOrder · … · one undo step" with Undo; Undo restores the files and the file name.
- [ ] No language server: red banner with Retry and "Rename in this file only".
- [ ] Safe Delete on a used method: red banner, usages list, dynamic-calls note, "Delete anyway" in red.
- [ ] Change Signature: table with current params, add/remove/reorder, chips, new signature line, call-site banner.
- [ ] Move Class: PSR-4 hint green; existing target → red banner, Move disabled; string reference amber banner.
- [ ] Every dialog: Tab cycles inside, Esc closes, focus returns to the editor.

## 8. Risks and pitfalls

- **Disk writes and reverts (T2).** `revert_on_disk` must share every path check with `apply_to_disk`; never revert a file whose disk text differs from what was written.
- **Stale references.** Language-server offsets can be out of date if a buffer is unsaved: refuse when a reference's text is not the old name, and keep the existing "save unsaved editors first" refusal (`preview_modal.rs:110-118`).
- **Large projects.** Up to `MAX_PHP_FILES` (20 000) files are read for each plan; re-planning on each keystroke in Rename uses the stored files and references (no re-read) and is debounced.
- **Shared kit piece.** `AnchoredMenu` is used by UI-24 too; land 25.2 before UI-24 chunk 24.4.
- **Removing `PromptModal` and `RefactorThisPicker`.** Crate tests that drive them change only with the owner's yes (Q7).

## 9. Builder prompt (paste-ready)

```
You are a Rust/GPUI implementer on Zenith, a fork of the Zed editor.
Repo: /Users/radiustheme/GithubRepos/zed. Start from branch develop; create branch ui/25-refactoring.
Follow UI-25-refactoring-dialogs.md exactly, chunk 25.1 now (then 25.2 … 25.9, one commit each).
UI-00, UI-01, UI-41 chunk 41.1, UI-23 chunks 23.1 and 23.2 must be merged; if DialogFrame::max_width, flush_body or zenith_templates::psr4::resolve_with_source is missing, stop and report.
Fork rules:
- New code only in crates/zenith_refactor and crates/zenith_ui (25.2). No upstream file edits.
- Nothing user-visible says "Zed".
- Theme keys and zenith_ui::tokens only; no hex colours.
- 25.1 and 25.5 write and remove project files: every path goes through the same checks as apply_to_disk.
- Tests are the contract: never delete, skip or weaken a test.
Before every gate:
  export CARGO_INCREMENTAL=0 DEVELOPER_DIR=/Applications/Xcode-27.2.0.app/Contents/Developer CARGO_TARGET_DIR=/Users/radiustheme/GithubRepos/zed/target
  df -h ~   (stop if under 30 GiB free)
Gate: cargo check -p zenith ; cargo nextest run -p <crates of the chunk> ; cargo clippy -p <crates> --tests -- -D warnings
If an API in the plan does not compile, stop and report the error and the plan line; do not invent another API.
Never push. Commit with the chunk's message using git commit --only <paths>.
Report: files changed, each gate command with its exit code, new test names, and the §7 items that need the owner's screenshot.
```

## 10. Open questions for the owner

1. **Extract Method / Variable / Constant dialogs** (board 2B) need an engine (plan 09 says Phpactor code actions). Recommend: menu rows open the language server's code actions now; the dialog waits for plan 09 M3.
2. **PhpStorm shortcuts** in the menu (⌥⌘M, ⌥⌘V, ⌘F6, F6, ⌘⌫): add them to `zenith.json`? Several clash with existing bindings. Recommend: no; the menu shows whatever is bound.
3. **⇧F6 → Rename with preview** in PHP files instead of the inline rename. Recommend: yes for PHP only; inline rename stays on F2.
4. **Local History label "Before refactor".** `checkpoint` needs an open buffer per file; opening hundreds of buffers is heavy. Recommend: no label for now; Undo in the toast covers the common case.
5. **Change Signature: rename or retype existing parameters, insert new ones in the middle.** The engine cannot. Recommend: later (engine work).
6. **Name field in the header.** `DialogFrame`'s title is text; the field goes in the first body row. OK?
7. **Removing the text prompts** (25.9) deletes `test_parse_signature_spec` if nothing else uses the spec parser. OK?
