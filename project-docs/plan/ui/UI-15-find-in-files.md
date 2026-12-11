# UI-15 — Find in Files

| | |
|---|---|
| Boards | v3 `g2-find/17-find-in-files.html` (+ `.png`); NOTES `g2-find/NOTES.md` §17 |
| Feature plan | project-docs/plan/44-phpstorm-parity-round1.md item 18 (splitter, built), plan 34 step 4f (editable preview, built), plan 39 (External Libraries scope) |
| Depends on | UI-00 (0.1, 0.2), UI-01 (1.1 `KeyCap`/`KeyCaps`, `FocusRingExt`; 1.3 `Pill`, `Count`; 1.6 `EmptyState`, `InlineMessage`), UI-14 chunk 14.1 (frame card on tokens, `zenith_ui` dependency, `POPUP_BAND`/`POPUP_FOOTER` removed) |
| Tier | T1 |
| Size | M, 4 chunks, about 11 builder-hours |
| Upstream lines | 0 |
| Crates | `zenith_search` (existing) |

Verified against `/Users/radiustheme/GithubRepos/zenith` @ `1aa79cedb4` (re-checked 2026-12-09). `c.` = `cx.theme().colors()`, `s.` = `cx.theme().status()`, `T::` = `zenith_ui::tokens::`.

## 1. Target (what the board shows)

Popup 1000 × 790 over the dimmed window (board sample size; the built frame keeps its own resizable size).

- **Header** (`.fhead`, 44 px, padding 0 10 0 16, gap 8): title "Find in Files" `T::FS_HEAD` 14 semibold, flex 1; pill "📄 1,284 files" (`.pill`: 20 px, px 8, `T::R_PILL`, bg `--bg-field`, `T::FS_PILL` 11, `--text-2`, tooltip "Files searched"); scope button "⏷ Project ⌄" (`.scopeb`: 24 px, radius 6, bg `--bg-field`, 1 px ring `--border`, px 8, gap 6, 12 px; open = bg `--sel` + 1 px `--accent`); close × 24 px ghost "Close (Esc)".
- **Find row** (`.frow`, padding 0 16, gap 8): label "Find" (`.flab` 74 px wide, 12 px, `--text-3`); field (`.fld` 32 px, radius 6, bg `--bg-field`, 1 px ring `--border`, pl 10 pr 6, gap 8; focus = 1 px `--accent` + 2 px halo `--focus-halo`; error = 1 px `--err`): magnifier, query in mono, count "9 in 5 files" (11 px `--text-3`), toggles `Aa`, `ab` (underlined), `.*` (`.tg` 24 × 24, radius 6, 12 px semibold `--text-2`; on = bg `--sel`, text `--text`, 1 px `--accent` ring, 2 px `--accent-text` bar 3 px from the bottom).
- **Include row**: label "Include"; field with a mask icon (≡), mask text in mono "*.php, *.blade.php, !vendor/**", right a clock + chevron button "Mask history". Empty placeholder "File mask, e.g. *.php, !vendor/**".
- **Results** (`.res`, 1 px top line `--border`, padding 2 0): grouped by file. Group row (`.rg`, 24 px, padding 0 16 0 14, gap 6): chevron, file icon, name 13 px weight 500, folder 12 px `--text-3`, right count pill (`.cnt` 16 px, min w 20, `T::R_PILL`, bg `--bg-hint`, 11 px semibold `--text-2`). Match row (`.rr`, 24 px, margin 0 6, radius 6, padding 0 16 0 40, gap 10, mono 13 px `--text-2`): line number (30 px, right-aligned, 12 px `--text-3`), code; match = `mark` (bg `--match-bg`, radius 4, 1 px `--accent` ring). Selected = bg `--sel`, text `--text`. Scrollbar 6 px.
- **Splitter** (`.split`, 12 px, 1 px top line `--border`, 36 × 4 grip `--text-dis` radius 2; hover/focus: bg `--hover`, 2 px `--accent` top line, grip `--accent-text`; dragging: readout tag "↕ 232 px"; at the clamp a warn tag "⚠ min 120 px"). `role=separator`, label "Resize preview, 214 pixels".
- **Preview header** (`.pvh`, 28 px, padding 0 16, gap 8, 12 px `--text-2`): file icon, name (weight 500, `--text`), "includes/Core · line 23" `--text-3`, right pill "✎ Editable". Preview body `--bg-editor`, current line `--row-tint`, match marked as in the list.
- **Footer** (`.ffoot`, 34 px, padding 0 16, gap 14, 1 px top line, 12 px `--text-2`): bold "9 matches in 5 files" · hints `↑ ↓ navigate` `↵ open` `⎋ close` (keycaps `.kbd` 18 px); right "Search is live · 38 ms".
- **Tab order** 1 query, 2 toggles, 3 scope, 4 mask, 5 mask history, 6 results, 7 splitter, 8 preview.
- **Cards.** Empty (no query): magnifier, "Search 1,284 files", "Type at least 2 characters. Results update as you type.", legend `Aa Match case ^⌘C`, `ab Whole words ^⌘W`, `.* Regular expression ^⌘R`; footer "Ready". No results: magnifier, "No matches for "wp_enque_script"", "Searched 1,284 files with mask *.php, *.blade.php, !vendor/**.", buttons "Include External Libraries", "Clear mask"; footer "0 matches in 0 files"; count `0` in the field. Invalid regex: field red, `.*` on, "⊗ Invalid regular expression" (`--err-soft-2`), the pattern in mono, "unclosed group at position 17", "Showing no results until the pattern is valid."; footer "Pattern error". Scope menu: caps "SEARCH IN"; ✓ Project Files 1,284; Project and External Libraries 9,602; Open Files 3; Changed Files (Git) 7; 📁 Directory…; separator; includes/** (custom scope) 212. Mask history: caps "RECENT MASKS", rows with clock icon + mono mask + × remove, separator, "Clear history".

Decoration only: the numbered focus-order dots, the fake caret, the sample sizes.

## 2. Today (verified in code)

| Element | Status | Where | Gap |
|---|---|---|---|
| Popup, live search, 300-hit cap, preview editable and saved | BUILT | `crates/zenith_search/src/find_in_files.rs:174-227`, `refresh` `:431-511`, `MAX_HITS` `:76`, `save_preview` `:610` | none |
| Frame (drag/resize) | BUILT | `popup.rs:283` | look via UI-14 14.1 |
| Header | PARTIAL | `render_header` `:1200-1275`: title + summary + "File mask:" checkbox + mask field + history + context funnel + pin | No file-count pill, no scope button, no close ×. Mask lives here, board puts it in its own row. |
| Find row | PARTIAL | `render_search_box` `:1367-1447`: 36 px field (`SEARCH_BOX_HEIGHT` `style.rs:30`), chips "Aa" "W" ".*" as `Button` `ButtonStyle::Tinted` | No "Find" label column, 36 not 32 px, no in-field count, toggles not the `.tg` look, "W" not "ab". |
| Include row | PARTIAL | mask in the header (`:1235-1253`), `mask_enabled` checkbox, history chevron `:1278-1313` | Own row with label; mask on/off becomes the mask icon (keeps `ToggleFindMask`). |
| Scope | PARTIAL | `Scope` `:80-114` tabs In Project / Module / Directory / Scope(Open Files), `render_scope` `:1449-1483` | Board: one dropdown with Project Files, Project and External Libraries, Open Files, Changed Files (Git), Directory…, custom scope. |
| Context funnel (Anywhere / In comments …) | BUILT, not on board | `SearchContext` `:126-172`, `render_context_menu` `:1332-1365` | Keep; moves into the Find field after `.*` (§3 D4). |
| Pin | BUILT, not on board | `:1255-1272` | Keep, header, left of ×. |
| Results | PARTIAL | `render_results` `:1485-1541`, `render_hit` `:1544-1595`: flat rows, code + "file line" right, match `search_match_background` | No file groups, no line-number column, no count pill, match has no ring. |
| Splitter | BUILT (behaviour), PARTIAL (look) | `render_splitter` `:1599-1673` (role Splitter, arrows, double-click reset), height `SPLITTER_HEIGHT` 5 (`style.rs:27`), min 80 (`style.rs:24`) | No grip, no drag readout, no clamp tag. Board clamp 120 / 70 % is a board assumption (NOTES): keep 80 (§10 Q3). |
| Preview header | PARTIAL | `render_preview` `:1675-1699` (`h_8` name + dir) | No icon, no "· line N", no Editable pill. |
| Footer | PARTIAL | `render_footer` `:1701-1742`: "Open results in new tab" checkbox + "⌘↵ Open in Find Window" | Board: summary + key hints + timing. Keep both built controls at the right (§3 D5). |
| Empty / no results / invalid regex | PARTIAL / MISSING | `:1512-1523` one muted line; a bad regex is swallowed by `.ok()` at `:469` | Three empty states; regex error text from `SearchQuery::regex` `crates/project/src/search.rs:163` (returns `Result`). |
| Mask history remove / clear | MISSING | `mask_history.rs` has `load` `:74`, `entries` `:79`, `remember` `:85` | Add `forget(mask)` and `clear()`. |
| Tab order | PARTIAL | `fields` `:788-798`: query, (replace), (directory), mask, splitter | Toggles and scope button not in the order; keep the built Tab handler and add them (§3 D6). |
| Toggle keys | BUILT | `assets/keymaps/zenith.json:228-236` `alt-c`, `alt-w`, `alt-x`, `alt-m` (PhpStorm macOS defaults) | Board shows `^⌘C/W/R` (assumption, NOTES). Keep alt (§10 Q2). |

## 3. Decisions

- **D1. Restyle the built popup; keep every built behaviour** (pin, context funnel, Replace mode, Open in Find Window, Open results in new tab, Module scope). Rejected: rebuilding from the board, which would drop PhpStorm features the owner asked for in plan 44.
- **D2. Scope tabs become one dropdown.** `Scope` gains `ProjectAndLibraries` and `Changed`; `OpenFiles` label becomes "Open Files"; `Project` label "Project Files". Module stays in the menu only when the project has 2+ worktrees. "Custom scope" is OUT: Zenith has no named-scope system (§10 Q1). `CycleFindScope` walks `Scope::CYCLE` (Project, Libraries, Module, Directory, Changed, Open Files), not the menu order (`Scope::ALL`, the board's): Open Files stays last so the cycle still wraps from it to Project, as the built test `test_find_in_files_scope_tabs_set_the_include_globs` expects. Open Files and Changed do not hand off to a search tab ("Open in Find Window" is disabled and does nothing there; Enter with "Open results in new tab" opens the hit instead): a tab has no buffer set, and naming the files as include globs risks escaping bugs and same-named worktree roots widening what Replace All edits (Opus R2, 2026-12-11). The hand-off always sends `included_files` (empty clears a reused tab) and `include_ignored` only for Libraries.
- **D3. Project and External Libraries = `include_ignored: true`.** `vendor/` and `node_modules/` are gitignored, which is where PHP/JS libraries live; plan 39 library folders are already worktrees of the project. Rejected: a dependency on `zenith_external_libraries` (feature crates do not depend on each other).
- **D4. Changed Files (Git) = open the changed files as buffers and pass them as the search's buffer set** (popup only; no hand-off to a search tab, see D2), the same mechanism as Open Files (`scope_buffers` `:426`). Exact, no glob escaping. Paths from `GitStore::repositories` (`crates/project/src/git_store.rs:3317`) → `Repository::cached_status` (`:7121`) → `Repository::repo_path_to_project_path` (`:7133`). Cap 200 files; above it the menu row shows "200+" and the search uses the first 200 (logged with `log::info!`). Rejected: include globs built from paths (a `[` or `{` in a file name would match other files).
- **D5. Footer.** Left: bold summary, `·`, key hints (`KeyCaps` from the keymap for `menu::SelectPrevious`/`SelectNext`, `menu::Confirm`, `menu::Cancel`). Right: "38 ms" timing (from `cx.background_executor().now()`, fake time in tests), then the built "Open results in new tab" checkbox and the "Open in Find Window" button. The board's "Search is live" prefix is dropped (always live).
- **D6. Tab order** extends `fields()` with the toggle chips, the scope button and the history button. They need `FocusHandle`s: give each a `tab_index` and keep handles in the modal (`case_focus`, `word_focus`, `regex_focus`, `scope_focus`, `history_focus`). Results are reached with ↑/↓ from the query (as today), so the list itself is not a Tab stop; the preview is NOT a Tab stop (Tab indents the real file there and closing saves it): Tab from the splitter goes back to the query, as before 15.1, and the preview is reached by click. The mask on/off icon is a stop of its own (before the mask), and the Directory row's field comes after the history button, as drawn (built in 15.1 R1).
- **D7. Groups without collapse.** File group rows are headers (not selectable, skipped by ↑/↓). The board's chevron is drawn expanded and inert; collapse is §10 Q4. Rejected: collapsible groups now (needs a keyboard model for a list that is not focusable).
- **D8. "Type at least 2 characters."** Built searches from 1 character. Keep 1 (PhpStorm searches from 1); empty state text says "Results update as you type." (§10 Q5.)

## 4. Design → code mapping

| Board element | GPUI building block | Theme key / token | Size |
|---|---|---|---|
| Header | `h_flex().h(px(44.)).pl(px(16.)).pr(px(10.)).gap(px(8.))` | bg `c.background` | 44 |
| Title | `Label` `.size(LabelSize::Custom(T::FS_HEAD)).weight(FontWeight::SEMIBOLD)` | `c.text` | 14 |
| Files pill | `div().id("zenith-find-files-tip").tooltip(Tooltip::text("Files searched")).child(zenith_ui::Pill::new("zenith-find-files", "1,284 files").icon(IconName::File))` (tooltips need a stateful element) | kit (bg `s.hint_background`) | `T::H_PILL` 20 |
| Scope button | `ui::PopoverMenu::new("zenith-find-scope")` trigger = `zenith_ui::Select`-style button (UI-01 `Select::new(id, label, value)`), menu `ui::ContextMenu::build` | open: bg `c.element_selected`, ring `c.border_focused` | `T::H_BTN` 24 |
| Close | `zenith_ui::ZButton::icon_only("zenith-find-close", IconName::Close, "Close (Esc)", ZButtonVariant::Ghost)` | kit | 24 |
| Row label | `div().w(px(74.)).child(Label::new("Find").size(Custom(T::FS_SMALL)).color(Color::Placeholder))` | `c.text_placeholder` | 74 wide |
| Field | existing `field()` `:1183` restyled: `.h(px(32.)).rounded(T::R_CTL).bg(T::rgb(T::BG_FIELD)).border_1().border_color(c.border_variant)`; focused: `border_color(c.border_focused)` + `.shadow(halo)` where `halo = vec![BoxShadow { color: T::rgba(T::FOCUS_HALO), offset: point(px(0.), px(0.)), blur_radius: px(0.), spread_radius: px(2.) }]`; error: `border_color(s.error_border)` | `T::BG_FIELD`, `c.border_variant`, `c.border_focused`, `T::FOCUS_HALO`, `s.error_border` | 32 |
| In-field count | `Label::new("9 in 5 files").size(Custom(T::FS_PILL)).color(Color::Placeholder)` | `c.text_placeholder` | 11 |
| Toggle `.tg` | new `toggle_chip()` helper in `find_view.rs`: `div().id(..).size(T::H_BTN).rounded(T::R_CTL).focus_ring_inset(cx)`; on: `bg(c.element_selected)` + `border_1().border_color(c.border_focused)` + 2 px bar `bg(c.text_accent)` absolute bottom 3 px, left/right 6 px | `c.element_selected`, `c.border_focused`, `c.text_accent`; off text `c.text_muted` | 24 × 24 |
| Mask icon toggle | same helper with `IconName::Menu` (≡; verified `crates/icons/src/icons.rs:195`) | on `c.text_accent`; off `c.text_placeholder` | 24 |
| Group row | `h_flex().h(px(24.)).pl(px(14.)).pr(px(16.)).gap(px(6.))`: `Icon::new(IconName::ChevronDown)` XSmall muted, file icon (`FileIcons::get_icon`), name `Label` weight MEDIUM, folder `Color::Placeholder` small, `zenith_ui::Count::new(n)` styled neutral | `c.text`, `c.text_placeholder` | 24 |
| Match row | `h_flex().h(px(24.)).mx(px(6.)).pl(px(40.)).pr(px(16.)).gap(px(10.)).rounded(T::R_CTL)`; line no. `div().w(px(30.)).text_right()` `T::FS_SMALL` placeholder; code `StyledText` with buffer font | selected `c.element_selected`; text `c.text_muted` (selected `c.text`) | 24 |
| Match mark | `HighlightStyle { background_color: Some(c.search_match_background), ..}` (built) | `c.search_match_background` | ring: not possible in a text run (§8) |
| Splitter grip | inside the built splitter: `div().absolute().left_1_2().ml(px(-18.)).top(px(0.5)).w(px(36.)).h(px(4.)).rounded(T::R_HAIR).bg(c.text_disabled)`; hover/focus grip `c.text_accent` | `c.text_disabled`, `c.text_accent` | 36 × 4 |
| Drag readout | absolute tag right 14 px: `Label::new(format!("↕ {} px", h))` on `c.element_selected` bg | `c.text_accent` | `T::FS_PILL` |
| Clamp tag | same, `zenith_ui::Badge::new("min 80 px", Tone::Warn)` | kit | 18 |
| Preview header | `h_flex().h(px(28.)).px(px(16.)).gap(px(8.))` icon + name + `"{dir} · line {n}"` + `Pill::new(.., "Editable").icon(IconName::Pencil)` right | `c.text`, `c.text_placeholder` | 28 |
| Footer | `h_flex().h(px(34.)).px(px(16.)).gap(px(14.)).border_t_1().border_color(c.border_variant)` | text `c.text_muted` | 34 |
| Empty states | `zenith_ui::EmptyState` + `ZButton::secondary` | kit | kit |
| Regex error | `zenith_ui::InlineMessage::new(Tone::Error, "Invalid regular expression")` + mono labels | `s.error` | kit |
| Menus | `ui::ContextMenu` `header("Search in")`, `toggleable_entry`, `separator` (`crates/ui/src/components/context_menu.rs:590,609,699`); counts via entry end label | upstream | upstream |

## 5. Build chunks

Gate preamble for every chunk (exact):
```
export CARGO_INCREMENTAL=0 DEVELOPER_DIR=/Applications/Xcode-27.2.0.app/Contents/Developer CARGO_TARGET_DIR=/Users/radiustheme/GithubRepos/zenith/target
df -h ~        # stop if less than 30 GiB free
cargo check -p zenith
cargo nextest run -p zenith_search
cargo clippy -p zenith_search --tests -- -D warnings
```
Fork rule: README.md must start with the `> [!IMPORTANT]` review line; add it if missing, never remove it. Every existing `test_find_in_files_*` and `test_splitter_*` test must pass unchanged; if one fails because of a layout height, STOP and report the failing assertion (do not edit it).

### Chunk 15.1 — Header, Find row, Include row

- Goal: the top half matches the board.
- Files: NEW `crates/zenith_search/src/find_view.rs` (render helpers); EDIT `find_in_files.rs`, `style.rs`, `zenith_search.rs` (`mod find_view;`).
- Steps:
  1. `style.rs`: add `pub(crate) const FIND_FIELD_HEIGHT: Pixels = px(32.);` and `pub(crate) const FIND_LABEL_WIDTH: Pixels = px(74.);`. Leave `FIELD_HEIGHT`/`SEARCH_BOX_HEIGHT` for the Directory and Replace boxes.
  2. `find_view.rs`: `toggle_chip(id: &'static str, label: &'static str, tip: &'static str, action: &dyn Action, on: bool, focus: &FocusHandle, query_focus: &FocusHandle, cx: &App) -> Stateful<Div>` (layout in §4, `.role(Role::ToggleButton)`, `.aria_toggled(if on { Toggled::True } else { Toggled::False })` (ERRATA 5: takes `gpui::Toggled`), `.track_focus(focus)`, `.tooltip(Tooltip::for_action_title_in(tip, action, query_focus))`, `.aria_label(tip)`); `row_label(text) -> Div`; `files_pill(count: usize) -> Pill` with `format_count(1284) == "1,284"` (own small fn, tested).
  3. `field()` `:1183`: restyle per §4 (height `FIND_FIELD_HEIGHT`, `BG_FIELD`, halo on focus). Add a `field_error: bool` param path: `field_with(editor, error, window, cx)`; `field()` calls it with `false`.
  4. `render_header` `:1200`: new children in order: title (Replace mode keeps "Replace in Files"); `files_pill(self.files_in_scope(cx))`; `self.render_scope_button(cx)` (chunk 15.2 fills the menu; in this chunk the button opens the existing four scopes); pin `IconButton` (unchanged); close `ZButton::icon_only(.., "Close (Esc)", Ghost).on_click(|this| this.cancel(&menu::Cancel, ..))`. Remove the mask checkbox, mask field and funnel from the header. Delete the `summary` label (the count moves into the field).
  5. `files_in_scope(&self, cx) -> usize`: Project/ProjectAndLibraries/Module/Directory → sum of `worktree.read(cx).snapshot().visible_file_count()` (`crates/worktree/src/worktree.rs:2829`) over `self.project.read(cx).visible_worktrees(cx)`; OpenFiles → `self.open_buffers.len()`; Changed → length of the changed list (15.2).
  6. `render_search_box` `:1367` becomes two rows: `h_flex().px(px(16.)).gap(px(8.))` + `row_label("Find")` + field (magnifier, query editor flex 1, clear × as today, count `Label` "{matches} in {files} files" when the query is non-empty (reuse `summary(..)` `:2026` numbers), `toggle_chip("zenith-find-case","Aa",..)`, `toggle_chip("zenith-find-word","ab",..)` (label "ab" underlined: `Label::new("ab").underline()`), `toggle_chip("zenith-find-regex",".*",..)`, then the built funnel `render_context_menu` (moved here)). Replace field stays under it as today, with `row_label("Replace")`.
  7. Include row: `row_label("Include")` + field: leading mask toggle `toggle_chip("zenith-find-mask-on", .., IconName::Menu ..)` (the helper takes an optional icon instead of a text label) bound to `ToggleFindMask` (keeps `mask_enabled` and its tests), the mask editor (dimmed `Color::Disabled` when `!mask_enabled`), right the history trigger with `IconName::HistoryRerun` + `IconName::ChevronDown` (both exist in `crates/icons/src/icons.rs`). Mask editor placeholder: `"File mask, e.g. *.php, !vendor/**"` (set where the mask editor is built in `new` `:303`; anchor `set_placeholder_text`).
  8. `render_scope` row is deleted except the Directory field: when `scope == Directory`, a third row `row_label("Directory")` + the directory field.
  9. Focus order: add `case_focus`, `word_focus`, `regex_focus`, `mask_toggle_focus`, `history_focus`, `scope_focus` (`cx.focus_handle()` in `new`). `fields()` `:788` returns: query, case, word, regex, (replace), scope, mask toggle, mask, history, (directory), splitter; Tab from the splitter wraps to the query. Enter/Space on a chip: handle `menu::Confirm` on the chip element (`.on_action`) and call the same toggle (UI-01 D5).
- Tests (`zenith_search.rs` tests):
  - `test_format_count_adds_thousands_separators` (unit): `format_count(9602) == "9,602"`, `format_count(12) == "12"`.
  - `test_find_header_shows_files_pill_and_close`: FakeFs with 3 files; open Find in Files; `cx.debug_bounds("zenith-find-files")` is `Some`; click `zenith-find-close` → `active_modal::<FindInFilesModal>` is `None`.
  - `test_tab_walks_query_toggles_scope_mask`: open; press "tab" five times (`cx.simulate_keystrokes("tab")` each) and assert the focused handle is in turn case, word, regex, scope, mask (use the modal's handles; ERRATA 3 is not needed for focus moves).
  - `test_space_on_case_chip_toggles_case`: focus `case_focus`; `cx.simulate_keystrokes("space")` then `cx.simulate_event(gpui::KeyUpEvent { keystroke: gpui::Keystroke::parse("space").unwrap() })` (ERRATA 3); `case_sensitive()` flips to true (add `pub(crate) fn case_sensitive(&self) -> bool` if missing).
- Commit: `feat(zenith_search): Find in Files header, Find and Include rows as the board`
- Reviewers: `code-reviewer`, `accessibility-engineer`.

### Chunk 15.2 — Scope dropdown with Project and Libraries and Changed Files

- Goal: board's "SEARCH IN" menu works.
- Files: EDIT `find_in_files.rs`.
- Steps:
  1. `Scope` `:80`: variants `Project`, `ProjectAndLibraries`, `Module`, `OpenFiles`, `Changed`, `Directory`; `ALL` in that order; labels "Project Files", "Project and External Libraries", "Module", "Open Files", "Changed Files (Git)", "Directory…". Keep `id()` strings for the old four; new ids `zenith-find-in-libraries`, `zenith-find-in-changed`.
  2. `refresh` `:431`: pass `include_ignored = self.scope == Scope::ProjectAndLibraries` as the 4th argument of `SearchQuery::text` (`crates/project/src/search.rs:111-120`) and of `SearchQuery::regex` (`:163-173`) instead of `false`.
  3. `scope_buffers` `:426`: `match self.scope { OpenFiles => Some(self.open_buffers.clone()), Changed => Some(self.changed_buffers.clone()), _ => None }`.
  4. Changed files: field `changed_buffers: Vec<Entity<language::Buffer>>`, `changed_count: usize`, `_changed_load: Task<()>`. `fn load_changed(&mut self, window, cx)`: collect project paths (D4 APIs), `changed_count = paths.len()`, take 200, `project.update(cx, |p, cx| p.open_buffer(path, cx))` for each (`Project::open_buffer`, grep its signature in `crates/project/src/project.rs` and cite it in the commit body), join, store buffers, then `self.refresh(window, cx)`. Called from `set_scope` when the new scope is `Changed`.
  5. `render_scope_button`: trigger label = current scope label (Project → "Project"), `IconName::Filter` leading, `ChevronDown` trailing; menu: `menu.header("Search in")`, one `toggleable_entry(label, scope == current, IconPosition::Start, None, handler)` per scope, end label counts via `ContextMenu::entry` with an end slot if available, else the count appended to the label as `"Open Files  3"` (check `context_menu.rs:609` `entry` signature and `ContextMenuEntry::end_slot`/`documentation_aside`; pick the one that exists and cite it). Module only when `self.project.read(cx).visible_worktrees(cx).count() > 1`. Directory… picks `Scope::Directory` and focuses the directory field.
  6. `cycle_scope` `:753`: cycle over the shown scopes (skip Module when hidden).
- Tests:
  - `test_scope_libraries_searches_ignored_files`: FakeFs `/root/.gitignore` = `vendor/`, `/root/a.php` "needle", `/root/vendor/b.php` "needle"; Project → 1 hit; `pick_scope(Scope::ProjectAndLibraries)` → 2 hits.
  - `test_scope_changed_searches_only_changed_files`: FakeFs with git repo (`fs.set_head_and_index_for_repo` / `set_status_for_repo` as used in `crates/git_ui` tests; grep one and copy it) where `a.php` is modified and `b.php` clean, both containing "needle"; `pick_scope(Scope::Changed)` → hits only in `a.php`.
  - existing `test_find_in_files_scope_tabs_set_the_include_globs` passes unchanged.
- Commit: `feat(zenith_search): Find in Files scope menu with libraries and changed files`
- Reviewers: `code-reviewer`, `performance-engineer` (opening up to 200 buffers).

### Chunk 15.3 — Grouped results, preview header, splitter grip

- Goal: results and preview as the board.
- Files: EDIT `find_in_files.rs`, `find_view.rs`.
- Steps:
  1. Rows model: `enum Row { File { first_hit: usize, count: usize }, Hit(usize) }`; `fn rows(&self) -> Vec<Row>` built in `set_hits` (`:513`) into a field `rows: Vec<Row>` (hits are already sorted by path, `:501-505`). `select_next`/`select_previous` (`:672-715`) keep moving over hit indices (unchanged); only rendering and scroll use rows: `scroll_to_item(row_of_hit(self.selected))`.
  2. `render_results` `:1485`: `uniform_list("zenith-find-hits", self.rows.len(), ..)` rendering `Row::File` with the group row of §4 and `Row::Hit(ix)` with `render_hit(ix, ..)`. Keep `debug_selector("zenith-find-hit-{ix}")` keyed by HIT index (test `:3170` reads `zenith-find-hit-0`).
  3. `render_hit` `:1544`: new layout of §4: line number column, code with `hit.line` highlights (built `row_highlights` `:1553`); drop the right "file line" label (the group row carries the file). Selected: `bg(c.element_selected)`, text `c.text`.
  4. Splitter `:1599`: keep height and behaviour; add the grip child, and for hover/focus an absolute 2 px top bar `bg(c.border_focused)` on hover/focus (layout must not move); while `self.split_drag.is_some()` render the readout tag `format!("↕ {} px", height.0.round())`; when the height equals `MIN_PREVIEW_HEIGHT` during a drag, render `Badge::new(format!("min {} px", MIN_PREVIEW_HEIGHT), Tone::Warn)` instead. Update `aria_label` to `format!("Resize preview, {} pixels", height.0.round())`.
  5. `render_preview` `:1675`: header per §4: file icon, `hit.file_name`, `format!("{} · line {}", hit.directory, hit.point.row + 1)`, and on the right `Pill::new("zenith-find-editable", "Editable").icon(IconName::Pencil)` with tooltip "Edits are saved to the file".
- Tests:
  - `test_results_are_grouped_by_file`: FakeFs `a.php` with 2 "needle" lines, `b.php` with 1; `rows` == `[File{0,2}, Hit(0), Hit(1), File{2,1}, Hit(2)]`; `select_next` from hit 1 goes to hit 2.
  - `test_preview_header_names_the_line`: select hit 1 (row 5 of `a.php`); preview header text contains "line 6" (read via a `pub(crate) fn preview_title(&self) -> String` helper you add).
  - existing splitter tests pass unchanged.
- Commit: `feat(zenith_search): Find in Files results grouped by file, preview header and splitter grip`
- Reviewers: `code-reviewer`, `accessibility-engineer` (splitter label), `performance-engineer` (rows rebuild only in `set_hits`).

### Chunk 15.4 — Footer, empty and error states, mask history edit

- Goal: footer and the three state cards; mask history rows removable.
- Files: EDIT `find_in_files.rs`, `mask_history.rs`, `find_view.rs`.
- Steps:
  1. Timing: field `searched_in: Option<Duration>`; in `refresh` record `let started = cx.background_executor().now();` (`crates/gpui/src/executor.rs:192`) and in the spawned task's final `update_in` set `searched_in = Some(now - started)`.
  2. Regex error: in `refresh`, keep the `Err` of `SearchQuery::regex`: field `pattern_error: Option<String>` = `err.to_string()` when `self.regex` and the build failed; cleared on success or when regex is off. The field draws `field_with(.., error = pattern_error.is_some())`.
  3. `render_footer` `:1701`: left `Label::new(summary).weight(MEDIUM)` (or "Pattern error" / "Ready" / "0 matches in 0 files"), `·`, hints (`KeyCaps::new(vec!["↑".into(), "↓".into()])` (takes `Vec<SharedString>`) "navigate", `KeyCaps::for_action_in(&menu::Confirm, &focus, window)` "open", `KeyCaps::for_action_in(&menu::Cancel, &focus, window)` "close" (plain `for_action` sees only context-free bindings)); right: `format!("{} ms", d.as_millis())` when `searched_in` is set, the built checkbox and the built "Open in Find Window" button.
  4. Empty states in `render_results` `:1512`:
     - no query: `EmptyState::new(IconName::MagnifyingGlass, format!("Search {} files", format_count(self.files_in_scope(cx)))).description("Results update as you type.")` + a legend of three rows (`toggle label`, name, `KeyCaps::for_action(&ToggleFindCase|Word|Regex, window)`).
     - `pattern_error`: `InlineMessage::new(Tone::Error, "Invalid regular expression")`, the query in mono, the error text muted, "Showing no results until the pattern is valid."
     - query, no hits: `EmptyState::new(.., format!("No matches for \u{201c}{query}\u{201d}")).description(format!("Searched {} files with mask {}.", count, mask))` (omit "with mask …" when the mask is off) + `ZButton::secondary("zenith-find-include-libs", "Include External Libraries")` → `set_scope(Scope::ProjectAndLibraries)` (hidden when already that scope) + `ZButton::secondary("zenith-find-clear-mask", "Clear mask")` → `untick_mask()` (`:1080`) + refresh (hidden when the mask is off).
  5. `mask_history.rs`: add `pub(crate) fn forget(mask: &str, cx: &mut App)` and `pub(crate) fn clear(cx: &mut App)` that edit the list and write it like `remember` (`:85-97`). Unit tests beside the existing ones: `test_forget_removes_one_mask`, `test_clear_leaves_the_defaults` (empty history offers `DEFAULT_MASKS`, `:139`).
  6. `render_mask_history` `:1278`: menu `header("Recent masks")`, each entry `IconName::HistoryRerun` + mono mask + an end × button that calls `forget` (use `ContextMenu::custom_entry` with a row element if `toggleable_entry` cannot hold a button; check `context_menu.rs` for `custom_entry`, cite it), separator, "Clear history" entry (disabled when the list equals the defaults).
- Tests:
  - `test_invalid_regex_shows_pattern_error`: regex on, query `add_(action|filter(`; `pattern_error()` is `Some` and contains "without closing parenthesis" (the text is fancy_regex's one-line "Parsing error at position N: ...", not "unclosed"); footer summary is "Pattern error".
  - `test_no_results_offers_libraries_and_clear_mask`: query "zzzz" with mask `*.php` on; `debug_bounds("zenith-find-include-libs")` and `("zenith-find-clear-mask")` are `Some`; click clear mask → `mask_enabled()` false and the typed mask text is kept (Clear mask only unticks).
  - `test_footer_reports_search_time`: after a search, `searched_in` is `Some`.
- Commit: `feat(zenith_search): Find in Files footer, empty, no-result and pattern-error states`
- Reviewers: `code-reviewer`, `accessibility-engineer`.

## 6. Upstream hooks

None. Total 0/5.

## 7. Visual acceptance

Against `17-find-in-files.png`, on a screenshot of the running app (⌘⇧F with `wp_enqueue_script` in a WordPress plugin):
- [ ] Header 44 px: "Find in Files", "N files" pill, "Project ⌄" scope button, pin, ×.
- [ ] Find row: "Find" label column 74 px, 32 px field with blue ring + soft halo when focused, "9 in 5 files" count, `Aa` `ab` `.*` 24 px chips (on = blue fill, blue ring, blue bar), funnel.
- [ ] Include row with mask icon, mono mask, clock-chevron history.
- [ ] Results grouped by file: 24 px file rows with count pill; match rows with line numbers; match chip tinted; selected `#2a4371`.
- [ ] Splitter: grip visible; hover turns the top line and grip blue; dragging shows "↕ N px"; at the floor "min 80 px" warn tag.
- [ ] Preview header: icon, name, "folder · line N", "Editable" pill; edits save.
- [ ] Footer: "N matches in M files · ↑↓ navigate ↵ open ⎋ close", time in ms on the right, checkbox and "Open in Find Window" kept.
- [ ] States: empty query, nonsense query, bad regex with `.*` on (red field, message).
- [ ] Scope menu: Project Files / Project and External Libraries / (Module) / Open Files / Changed Files (Git) / Directory… with counts.
- [ ] Mask history: rows removable with ×; Clear history.
- [ ] Keyboard walk: ⌘⇧F → type → Tab: Aa → ab → .* → scope → mask icon → mask → history → (directory) → splitter → query; ↑/↓ from the query walks hits and skips file rows; ⌥C/⌥W/⌥X toggle; Esc closes.

## 8. Risks and pitfalls

- The board's match `mark` has a 1 px accent ring; GPUI text runs (`HighlightStyle`) have no border. Keep the tinted background only.
- Grouping must not change hit indices: tests and `select_*` use hit indices; only the list rows differ.
- Opening 200 buffers for Changed Files allocates them in the project; do it only when that scope is picked, and drop the list when the scope changes.
- `include_ignored = true` can search huge `node_modules`; the 300-hit cap (`MAX_HITS`) bounds the result, not the scan. Note it in the menu tooltip: "Includes ignored folders such as vendor/ and node_modules/".
- Adding focus handles to chips: the built Tab handler is `picker::ConfirmCompletion` (`:800`), bound to Tab inside "Picker"; do not add a second Tab binding.
- Moving the mask out of the header changes the header's children; drag tests grab the header by `zenith-popup-drag` (popup.rs), unaffected.

## 9. Builder prompt (paste-ready)

```
You are a Rust/GPUI implementer on Zenith, a fork of the Zed editor.
Repo: /Users/radiustheme/GithubRepos/zenith. Start from branch `develop` (with UI-14 chunk 14.1 merged); create `ui/15-find-in-files`.
Follow UI-15-find-in-files.md, chunk 15.1 only, then stop and report. Repeat later for 15.2, 15.3, 15.4, one chunk per session.
Fork rules:
- All code in crates/zenith_search; no upstream file is touched.
- README.md must start with the `> [!IMPORTANT]` review line; add it if missing, never remove it.
- Nothing user-visible says "Zed".
- Keys only in assets/keymaps/zenith.json (this plan adds none).
- Colours from cx.theme() or zenith_ui::tokens; no hex literals.
- Never push, never delete or weaken a test (every existing test_find_in_files_* and test_splitter_* must pass unchanged), never run cargo clean.
Gates (unpiped, report exit codes):
  export CARGO_INCREMENTAL=0 DEVELOPER_DIR=/Applications/Xcode-27.2.0.app/Contents/Developer CARGO_TARGET_DIR=/Users/radiustheme/GithubRepos/zenith/target
  df -h ~   (stop if under 30 GiB free)
  cargo check -p zenith
  cargo nextest run -p zenith_search
  cargo clippy -p zenith_search --tests -- -D warnings
If an API in the plan does not compile or an icon name does not exist, STOP and report; do not guess.
Report: files changed, gate commands with exit codes, tests added, screenshots the owner must take (§7).
```

## 10. Open questions for the owner

1. **Scope as a dropdown (board) or PhpStorm's tabs (built: In Project | Module | Directory | Scope)?** Recommendation: dropdown as the board, Module kept in it; custom named scopes OUT until a scopes feature exists.
2. **Toggle keys.** Board shows `^⌘C/W/R` (assumption); built and PhpStorm use `⌥C/⌥W/⌥X`. Recommendation: keep `⌥`.
3. **Splitter clamp.** Board: min 120 px, max 70 % (assumption). Built: min 80, max = list keeps 3 rows. Recommendation: keep built (three tests assert 80).
4. **Collapsible file groups?** Board draws chevrons. Recommendation: later; needs a focusable results list.
5. **"Type at least 2 characters."** Recommendation: keep searching from 1 character.
6. **Footer extras.** Keep "Open results in new tab" and "Open in Find Window" at the footer's right (not on the board)? Recommendation: keep; they are PhpStorm features.

## 11. Known gaps (UI-00 round 2, 2026-12-01)

- **Directory scope treats glob characters literally.** By design (PhpStorm parity). Patterns go in the file mask.
- CONSIDER list, not fixed: nested roots pick the first matching prefix; `.` is not normalised; a backslash in the directory field is not handled; the visible-worktrees count and the all-worktrees count can differ.
