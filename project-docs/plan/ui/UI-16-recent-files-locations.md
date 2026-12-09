# UI-16 — Recent Files and Recent Locations

| | |
|---|---|
| Boards | v3 `g2-find/18-recent-files.html` (+ `.png`); NOTES `g2-find/NOTES.md` §18. Recent Locations has no board: it takes the same frame, rows and footer. |
| Feature plan | project-docs/plan/34-claude-design.md step 4e/4f (built), plan 44 round 2 R3 (Recent Files "not exactly like PhpStorm", raw action ids) |
| Depends on | UI-00 (0.1, 0.2), UI-01 (1.1 `KeyCaps`, 1.4 `Segmented`, 1.6 `EmptyState`), UI-14 chunks 14.1 (frame on tokens) and 14.2 (`se_view::row`, `se_view::footer`, `render_editor`) |
| Tier | T1 |
| Size | M, 3 chunks, about 8 builder-hours |
| Upstream lines | 0 |
| Crates | `zenith_search` (existing), `zenith_agent_review` (existing, +1 pub fn), `zenith` umbrella (wiring) |

Verified against `/Users/radiustheme/GithubRepos/zenith` @ `1aa79cedb4` (re-checked 2026-12-09). `c.` = `cx.theme().colors()`, `s.` = `cx.theme().status()`, `T::` = `zenith_ui::tokens::`.

## 1. Target (what the board shows)

Popup about 1120 × 660 over the window (board sample; the built frame keeps its resizable size).

- **Header** (`.rh`, 52 px, padding 0 12 0 16, gap 10): title "Recent Files" (`T::FS_HEAD` 14 semibold); filter field (`.fld` 32 px, flex 1, focus ring + halo) "Filter files and tool windows"; segmented "📄 Opened | ✎ Edited" (`.seg`: pad 2, radius 6, bg `--bg-ring`, 1 px ring; item 24 px, px 10, radius 5, 12 px `--text-2`; on = bg `--bg-field`, `--text`, semibold, 1 px ring); keycap `⌘E`.
- **Left list** (`.rl`, 372 px, padding 4 0, right line `--border`): caps "RECENT FILES"; rows (`.rf`, 32 px, margin 0 6, radius 6, px 10, gap 8): file icon, name 13 px weight 500, folder 12 px `--text-3` (ellipsis in the middle, name never cut), right tag: "✎ edited" (accent text) or "🤖 agent" (`--agent` orange, icon + text, never colour alone). Caps "TOOL WINDOWS"; rows: icon, name, right keycap (`⌘1`, `⌘0`, `⌘2`, `⌥F12`); a tool window without a key has no keycap. Never an action id.
- **Right preview** (`--bg-editor`): header (`.pvh`, 30 px, px 14, 12 px): file icon, name, folder, right pill "line 23 · last position". Code with line numbers; the last-position line tinted (`--row-tint`).
- **Footer** (`.ffoot`, 34 px): `↑ ↓ navigate`, `↵ open`, `⌥↵ open in split`, `⌘⌫ remove from list`, `⎋ close`.
- **Tab order** 1 filter, 2 Opened/Edited switch, 3 list, 4 preview.
- **Cards.** Filtered "ass": matched letters marked, tool windows section hidden when none match. Edited list (toggle or ⌘E again): caps "RECENTLY EDITED FILES", rows show time "2 min ago" instead of a folder tag, agent row shows "agent". No match "zzz": magnifier, "Nothing matches "zzz"", "No recent file or tool window has that name.", button "Clear filter". Row states: normal; hover with agent tag; selected + edited; keyboard focus ring (2 px `--accent` inset); long path "…/plugins/lumen-gallery"; tool window row "Terminal ⌥F12".

## 2. Today (verified in code)

| Element | Status | Where | Gap |
|---|---|---|---|
| Recent Files popup (⌘E), fuzzy filter, edited-only, Switcher (⌃Tab) | BUILT | `crates/zenith_search/src/zenith_search.rs:163-185` (actions), `search_recent` `:1068-1136`, `edited_only` `:888` | none |
| Header | PARTIAL | `render_popup_header` `:677-713`: title + `ui::Checkbox` "Show edited only" + "⌘E" label | Board: filter field in the header, Opened/Edited segmented, keycap. The picker's own search row sits under the header today. |
| ⌘E again | PARTIAL | `SearchEverywhere::open` `:337-345` closes the modal when the same tab is asked again | Board / PhpStorm: ⌘E again switches Opened ↔ Edited. |
| Tool windows | PARTIAL | left column `render_tool_windows` `:716-775`, `tool_windows()` `:296-323` (names from `icon_tooltip`, rows without a tooltip are dropped, `:313`) | Board: a section under the files in the same list, filtered by the query, keycaps. R3's raw-action-id bug is already fixed by the `?` at `:313`. |
| Rows | PARTIAL | `render_match` `:1771-1787` (file icon, name, folder or "project root") | No edited/agent tag; folder not middle-ellipsis; height from `ListItem`. UI-14 14.2 moves rows to `se_view::row` (30 px); Recent uses 32 px. |
| Edited tag | PARTIAL | edited predicate inside `search_recent` `:1079-1087` (`is_dirty() || peek_undo_stack().is_some()`) | Not shown per row. |
| Agent tag | MISSING | pending agent buffers live in `zenith_agent_review` (`ThreadReview.pending_files` count only, `crates/zenith_agent_review/src/queue.rs:84`; buffers from `ActionLog::changed_buffers` `crates/action_log/src/action_log.rs:1023`) | Needs a per-buffer set, wired through the umbrella. |
| Edited time ("2 min ago") | MISSING | no edit timestamp on `Buffer` | §10 Q3. |
| Preview | MISSING | none in Search Everywhere; Find in Files has the pattern (`find_in_files.rs:536-588`: `Editor::for_buffer` + scroll) | New, read-only. |
| Last position | BUILT (data) | `recent_locations()` `:813-858` (file + row, newest first) | Reuse to pick the preview line. |
| Remove from list | MISSING | `Pane::remove_navigation_history_paths(&HashSet<ProjectPath>, cx)` `crates/workspace/src/pane.rs:2594` (closed items only) | New action. |
| Footer | PARTIAL | `render_footer` `:1637-1682` (path + no split hint for Recent) | Hint strip. |
| No match | PARTIAL | picker "No matches" | Empty state + Clear filter. |
| Recent Locations | BUILT | `Tab::Locations`, `search_locations` `:1020-1064`, two-line rows with snippet `:1805-1827` | Restyle only (frame, header title, footer). |

## 3. Decisions

- **D1. One model change: tool windows become list rows.** `SearchMatch::ToolWindow(usize)` (index into `SearchEverywhere.tool_windows`, copied into the delegate) after a `Header { kind: "Tool windows" }` row (UI-14 14.3 header variant). Filtered by the same fuzzy query; section hidden when nothing matches. The left column is removed. Rejected: keep PhpStorm's column (board explicitly moves them; §10 Q1 lets the owner revert, which is a one-function change).
- **D2. Filter field in the header row.** The picker keeps its query editor private (`head` field, `crates/picker/src/picker.rs:130`, no accessor; the only external-editor constructor `list_with_preview_and_query_editor` `:526` forces a preview backend). So for `Tab::Recent` and `Tab::Locations` the delegate's `PickerDelegate::render_editor` (`picker.rs:361`, receives the editor as `&Arc<dyn ErasedEditor>`) returns the WHOLE header row: title, the 32 px field around `editor.render(window, cx)`, the Opened/Edited switch and the keycap. The frame header (`Frame::render` `header` arg) gets an empty `div()` for these two tabs. Cost: Recent Files is no longer dragged by its header (the resize grip stays). Rejected: patching `picker` for an accessor (upstream edit); two search rows.
- **D3. Opened | Edited = `zenith_ui::Segmented`**, bound to `edited_only`. ⌘E with Recent open flips it (PhpStorm behaviour); ⌘E from any other tab opens Recent.
- **D4. Preview = own read-only editor**, as Find in Files does: `Editor::for_buffer(buffer, Some(project), window, cx)` then `set_read_only(true)`; buffer from `project.get_open_buffer(path, cx)` or `project.open_buffer(path, cx)` (async). Line = newest row for that path in `recent_locations` (D-data above), else row 0. Rejected: the picker's preview backend (`Picker::list_with_preview`, `crates/picker/src/picker.rs:502`) because its layout under the fork's `embedded()` frame is unverified and it is chosen at picker creation.
- **D5. Agent tag via the umbrella.** `zenith_search::set_agent_buffers_source(fn(EntityId, &App) -> HashSet<BufferId>)`; `zenith_agent_review::pending_buffer_ids(project_id, cx)`; wired in `crates/zenith/src/zenith.rs` under `#[cfg(all(feature = "search", feature = "agent_review"))]`. Same pattern as UI-14 D6.
- **D6. Edited tag text.** "edited" (accent, pencil icon) when the buffer has an undo stack; "unsaved" variant not drawn separately (board shows one tag). In the Edited list the right tag is also "edited" (no time; §10 Q3).
- **D7. Remove from list (`zenith_search::RemoveFromRecent`, ⌘⌫ in `SearchEverywhere > Editor`).** Removes the selected file from the delegate's list now and calls `Pane::remove_navigation_history_paths` on every pane, so it stays gone next time (unless the file is still open in a tab, where it returns: board text says "remove from list", which is this).
- **D8. Popup default size** `PopupKind::Recent` width stays 48 rem (768 px) because the list (372) plus preview needs room: set `default_width` to `rems(70.)` (1120 px) and `min_width` to `rems(48.)`. Clamped to the window by the built `Frame::max_size` (`popup.rs:174`).

## 4. Design → code mapping

| Board element | GPUI building block | Theme key / token | Size |
|---|---|---|---|
| Header | `h_flex().h(px(52.)).pl(px(16.)).pr(px(12.)).gap(px(10.))` | bg `c.background` | 52 |
| Title | `Label` `Custom(T::FS_HEAD)` SEMIBOLD | `c.text` | 14 |
| Filter field | the picker editor in a 32 px field (UI-15 `field_with` look: `T::BG_FIELD`, `c.border_variant`, focus `c.border_focused` + halo) | as UI-15 | 32 |
| Opened/Edited | `zenith_ui::Segmented::new("zenith-recent-mode", "Show", vec!["Opened", "Edited"], edited_only as usize).on_select(..)` | kit | 24 items |
| ⌘E | `KeyCaps::for_action(&RecentFiles, window)` | kit | 18 |
| List column | `v_flex().w(px(372.)).py(px(4.)).border_r_1().border_color(c.border_variant)` holding the picker | `c.border_variant` | 372 |
| Section caps | UI-14 `Header` row, text "Recent files" / "Recently edited files" / "Tool windows" | `c.text_placeholder` | 24 |
| File row | UI-14 `se_view::row` with `height: px(32.)` (the helper takes a height parameter) and `px(10.)` | selected `c.ghost_element_selected`, hover `c.ghost_element_hover` (`ListItem` paints ghost_*) | 32 |
| Folder middle ellipsis | `Label::new(dir).truncate_start()` is upstream "start" truncation; board wants middle: use `HighlightedLabel::truncate_middle` (`crates/ui/src/components/label/highlighted_label.rs:83`) with no positions | `c.text_placeholder` | `T::FS_SMALL` |
| Edited tag | `h_flex().gap(px(4.))` `Icon::new(IconName::Pencil).size(XSmall).color(Color::Accent)` + `Label::new("edited").size(Custom(T::FS_PILL)).color(Color::Accent)` | `c.text_accent` | 11 |
| Agent tag | same with `IconName::ZenithBot` (exists, `crates/icons/src/icons.rs`) + "agent", `Color::Custom(T::rgb(T::AGENT))` | `T::AGENT` | 11 |
| Tool-window row | `se_view::row` icon `tool_window.icon` tinted `tool_window_color` (`:277-291`), end `KeyCaps::for_action(&*tool_window.toggle, window)` | kit | 32 |
| Preview | `v_flex().flex_1().bg(c.editor_background)`; header 30 px px 14: icon, name, folder, `zenith_ui::Pill::new(.., format!("line {} · last position", row+1))` | `c.editor_background` | 30 + rest |
| Footer | UI-14 `se_view::footer` | kit | 34 |
| No match | `EmptyState::new(IconName::MagnifyingGlass, format!("Nothing matches \u{201c}{q}\u{201d}")).description("No recent file or tool window has that name.").action(ZButton::secondary("zenith-recent-clear", "Clear filter"))` | kit | kit |

## 5. Build chunks

Gate preamble for every chunk (exact):
```
export CARGO_INCREMENTAL=0 DEVELOPER_DIR=/Applications/Xcode-27.2.0.app/Contents/Developer CARGO_TARGET_DIR=/Users/radiustheme/GithubRepos/zenith/target
df -h ~        # stop if less than 30 GiB free
cargo check -p zenith
cargo nextest run -p zenith_search
cargo clippy -p zenith_search --tests -- -D warnings
```
Fork rule: README.md must start with the `> [!IMPORTANT]` review line; add it if missing, never remove it. Existing tests `test_recent_files_popup` (`zenith_search.rs:2182`) and `test_recent_locations_*` must keep passing; where one asserts the old left column (`zenith-tool-windows` selector) STOP and report it to the owner (a test that contradicts the board), do not edit it.

### Chunk 16.1 — Header, segmented switch, tool windows in the list, rows with tags

- Files: EDIT `zenith_search.rs`, `se_view.rs`, `popup.rs`.
- Steps:
  1. `popup.rs` `default_width`/`min_width` for `Recent`: `rems(70.)` / `rems(48.)`.
  2. `SearchMatch::ToolWindow(usize)`; `SearchDelegate.tool_windows: Vec<(SharedString, IconName, Box<dyn Action>)>` filled where `modal.tool_windows` is set today (`:366-371`, also set `picker.delegate.tool_windows` and `picker.refresh`).
  3. `search_recent` (`:1068`): after the file matches, fuzzy-match tool-window names with the same query (`StringMatchCandidate::new(ix, name)`) and append `Header { kind: "Tool windows", .. }` + `ToolWindow(ix)` rows when any match. Prepend `Header { kind: if edited_only { "Recently edited files" } else { "Recent files" }, .. }` when files exist.
  4. `confirm` for `ToolWindow(ix)`: `cx.emit` dismiss on the modal then `window.dispatch_action(toggle.boxed_clone(), cx)` (same as `:744-747`).
  5. Delete `render_tool_windows` and the `Tab::Recent` body branch (`:516-521`); Recent body = list column (372 px) + preview slot (chunk 16.2 fills it; here an empty `div().flex_1().bg(c.editor_background)`).
  6. Header (D2): in `SearchDelegate::render_editor`, for `Tab::Recent` return `h_flex().h(px(52.)).pl(px(16.)).pr(px(12.)).gap(px(10.))` with the title `Label`, the field (`h_flex().flex_1().h(px(32.))` styled as UI-15's `field_with`, holding `editor.render(window, cx)`), `Segmented` bound to `self.edited_only` whose `on_select` uses `cx.listener(|picker: &mut Picker<Self>, ix, window, cx| { picker.delegate.edited_only = ix == 1; picker.refresh(window, cx); })`, and `KeyCaps::for_action(&RecentFiles, window)`; for `Tab::Locations` the same row with title "Recent Locations" and no switch. Other tabs: UI-14's 44 px search row. In `SearchEverywhere::render` (`:466-469`) pass `div()` as the frame header for these two tabs and delete `render_popup_header`. If `Segmented::on_select`'s closure type does not accept a `cx.listener(..)`, capture `cx.entity().downgrade()` and update the picker through it.
  7. `open` (`:337-345`): when the modal is on `Tab::Recent` and `RecentFiles` comes again, flip `edited_only` and refresh instead of `hide_modal`.
  8. Row tags in `render_match` for `File` on `Tab::Recent`: `edited` when the open buffer has an undo stack (move the predicate `:1081-1086` into `fn is_edited(project, path, cx) -> bool` and use it in both places); `agent` when its buffer id is in `self.agent_buffers` (16.3; empty set here). Folder label with `truncate_middle`.
- Tests:
  - `test_recent_lists_tool_windows_below_files`: workspace with the test panel used in `test_opens_with_a_panel_that_reads_the_workspace` (`:2510`); open Recent; the last rows are `Header{kind:"Tool windows"}` then `ToolWindow(_)`; type a query that matches no tool window → no `ToolWindow` rows.
  - `test_cmd_e_again_switches_to_edited`: open Recent; dispatch `RecentFiles`; modal still open and `edited_only == true`; again → `false`.
  - `test_edited_tag_on_changed_buffer`: open `a.php`, type a char, open Recent; `is_edited(..)` true for `a.php`.
- Commit: `feat(zenith_search): Recent Files header, Opened/Edited switch and tool windows in the list`
- Reviewers: `code-reviewer`, `accessibility-engineer`.

### Chunk 16.2 — Preview at the last position, remove from list, footer, empty state

- Files: EDIT `zenith_search.rs`, `se_view.rs`, `assets/keymaps/zenith.json`.
- Steps:
  1. Action `RemoveFromRecent` in the `actions!(zenith_search, [...])` list (`:57-105`) with doc comment "Removes the selected file from Recent Files.". Keymap: in the `"SearchEverywhere > Editor"` block (`assets/keymaps/zenith.json:217-225`) add `"secondary-backspace": "zenith_search::RemoveFromRecent"`. Handler on the modal root (`:525-531`): when the selection is a `File` on `Tab::Recent`, remove it from `delegate.recent_files`, then for each `workspace.panes()` call `pane.update(cx, |pane, cx| pane.remove_navigation_history_paths(&HashSet::from_iter([path.clone()]), cx))` (`collections::HashSet`; add `collections.workspace = true` to `Cargo.toml` if not present), then `picker.refresh`.
  2. Preview: field `preview: Option<Entity<Editor>>`, `_preview_load: Task<()>` on `SearchEverywhere`. Implement `PickerDelegate::selected_index_changed` (`crates/picker/src/picker.rs:215`) to return a closure that calls `modal.update(cx, |m, cx| m.update_recent_preview(window, cx))`. `update_recent_preview`: selected `File { project_path }` → row = first `recent_locations` entry with that path, else 0; buffer = `project.get_open_buffer(&path, cx)` or `project.open_buffer(path, cx)` awaited in `_preview_load`; editor = `cx.new(|cx| { let mut e = Editor::for_buffer(buffer, Some(project), window, cx); e.set_read_only(true); e })`; scroll with `change_selections(SelectionEffects::scroll(Autoscroll::center()), ..)` to `Point::new(row, 0)` (as `find_in_files.rs:581-586`), then tint the row with `editor.highlight_background(HighlightKey::PickerPreview, &[range_of_row], |_, theme| theme.colors().editor_active_line_background, cx)` (`find_in_files.rs:575-580`). Tool-window or header selection → no preview (`EmptyState::new(IconName::File, "No preview")`).
  3. Preview header per §4 with the "line N · last position" pill.
  4. Footer: `se_view::footer` with `(↑↓, "navigate")`, `(menu::Confirm, "open")`, `(menu::SecondaryConfirm, "open in split")`, `(RemoveFromRecent, "remove from list")`, `(menu::Cancel, "close")`; skip hints with no keys.
  5. No match: in `render_footer`, when `matches` is empty and the query is not, render the empty state of §4; "Clear filter" sets the picker query to "" (`picker.set_query("", window, cx)`; `Picker::set_query` exists, see `file_finder.rs:220`).
- Tests:
  - `test_remove_from_recent_drops_the_file`: open `a.php` then `b.php`, close `a.php`; open Recent; select `a.php`; dispatch `RemoveFromRecent`; `matches` has no `a.php`; close and reopen Recent → still none.
  - `test_recent_preview_shows_last_position`: open `a.php`, move the cursor to row 5, open `b.php`; open Recent and select `a.php`; the preview editor's newest selection head row is 5.
  - `test_recent_no_match_clear_filter`: type "zzz"; click `zenith-recent-clear`; query is "".
- Commit: `feat(zenith_search): Recent Files preview, remove from list, footer and empty state`
- Reviewers: `code-reviewer`, `performance-engineer` (opening a buffer per selection change: debounce 50 ms with `cx.background_executor().timer` inside the task).

### Chunk 16.3 — Agent tag source, Recent Locations restyle

- Files: NEW `crates/zenith_search/src/agent_files.rs`; EDIT `zenith_search.rs`, `crates/zenith_agent_review/src/zenith_agent_review.rs`, `crates/zenith/src/zenith.rs`.
- Steps:
  1. `agent_files.rs`:
     ```rust
     use collections::HashSet;
     use gpui::{App, EntityId, Global};
     use text::BufferId;
     pub type AgentBuffersSource = fn(EntityId, &App) -> HashSet<BufferId>;
     struct AgentBuffersGlobal(AgentBuffersSource);
     impl Global for AgentBuffersGlobal {}
     pub fn set_agent_buffers_source(source: AgentBuffersSource, cx: &mut App) { cx.set_global(AgentBuffersGlobal(source)); }
     pub(crate) fn agent_buffers(project_id: EntityId, cx: &App) -> HashSet<BufferId> {
         cx.try_global::<AgentBuffersGlobal>().map(|g| (g.0)(project_id, cx)).unwrap_or_default()
     }
     ```
     `pub use agent_files::{AgentBuffersSource, set_agent_buffers_source};` in `zenith_search.rs`. Read once in `open` (`project.entity_id()`) into `delegate.agent_buffers`.
  2. `zenith_agent_review.rs`: 
     ```rust
     /// Buffers with agent edits not yet reviewed, in this project.
     pub fn pending_buffer_ids(project_id: gpui::EntityId, cx: &gpui::App) -> collections::HashSet<text::BufferId> {
         let Some(review) = AgentReview::global(cx) else { return Default::default() };
         review.read(cx).threads().iter()
             .filter(|t| t.project_id == project_id)
             .filter_map(|t| t.thread.upgrade())
             .flat_map(|thread| thread.read(cx).action_log().read(cx).changed_buffers(cx).map(|(b, _)| b.read(cx).remote_id()).collect::<Vec<_>>())
             .collect()
     }
     ```
     APIs: `AgentReview::global` `queue.rs:147`, `threads` `:152`, `AcpThread::action_log` `crates/acp_thread/src/acp_thread.rs:4353`, `ActionLog::changed_buffers` `crates/action_log/src/action_log.rs:1023`. `zenith_agent_review/Cargo.toml` has `collections` (line 20); add `text.workspace = true` if it is missing.
  3. Umbrella `zenith.rs` after `zenith_agent_review::init(cx);`: `#[cfg(all(feature = "search", feature = "agent_review"))] zenith_search::set_agent_buffers_source(zenith_agent_review::pending_buffer_ids, cx);`.
  4. Recent Locations: header row comes from 16.1 step 6; footer hints `navigate`, `open`, `open in split`, `close`; rows keep two lines but use `se_view::row_two_line` (UI-14 14.2).
- Tests:
  - `test_agent_tag_from_source`: in the test, `set_agent_buffers_source(|_, cx| ..)` returning the buffer id of open `a.php` (store it in a `static OnceLock<BufferId>` set by the test); open Recent; `delegate.agent_buffers.contains(&id)`.
  - `zenith_agent_review`: `test_pending_buffer_ids_empty_without_threads`: `pending_buffer_ids(project.entity_id(), cx).is_empty()` after `init`.
- Gate: add `-p zenith_agent_review -p zenith`.
- Commit: `feat(zenith_search): agent tag on Recent Files rows and Recent Locations look`
- Reviewers: `code-reviewer`.

## 6. Upstream hooks

None. Total 0/5.

## 7. Visual acceptance

Against `18-recent-files.png`, on a screenshot of the running app:
- [ ] ⌘E: header 52 px with title, 32 px filter field, Opened | Edited segmented, `⌘E` keycap.
- [ ] Left list 372 px: "RECENT FILES" caps, 32 px rows, "edited" accent tag on changed files, "agent" orange tag (with icon) on a file an agent changed.
- [ ] "TOOL WINDOWS" section under files with names and keycaps; no action ids; a tool window without a key has no keycap.
- [ ] Right preview at the last cursor line, header pill "line N · last position".
- [ ] Footer hints with the real keys.
- [ ] ⌘E again → "RECENTLY EDITED FILES".
- [ ] Filter "zzz" → empty state, "Clear filter" works.
- [ ] ⌘⌫ removes a closed file from the list.
- [ ] ⌘⇧E Recent Locations: same frame and footer, two-line rows.
- [ ] Keyboard walk: ⌘E → type → Tab to the Opened/Edited switch → ←/→ switches → Tab back → ↑/↓ → ↵ opens; Esc closes and focus returns.

## 8. Risks and pitfalls

- Opening a buffer for every selection change: debounce (16.2 step 2) and keep only the last task (`_preview_load` replaced = old one cancelled).
- Tool windows read panel state: keep the deferred read at `:359-373` (reading panels during `open` panics, test `:2510`).
- `selected_index_changed` returns a closure run later with `&mut Window, &mut App`; do not borrow the delegate inside it, go through the modal's `WeakEntity`.
- The Switcher (⌃Tab) uses the same Recent tab: releasing ⌃ confirms (`:657-674`); tool-window rows are confirmable too, which is PhpStorm's behaviour.
- `read_only` preview: never call `save` on it.

## 9. Builder prompt (paste-ready)

```
You are a Rust/GPUI implementer on Zenith, a fork of the Zed editor.
Repo: /Users/radiustheme/GithubRepos/zenith. Start from branch `develop` with UI-14 chunks 14.1-14.3 merged; create `ui/16-recent-files`.
Follow UI-16-recent-files-locations.md, chunk 16.1 only, then stop and report. Repeat for 16.2 and 16.3, one chunk per session.
Fork rules:
- Code only in crates/zenith_search, crates/zenith_agent_review, crates/zenith (umbrella) and assets/keymaps/zenith.json, as the chunk says. No upstream file.
- README.md must start with the `> [!IMPORTANT]` review line; add it if missing, never remove it.
- Nothing user-visible says "Zed".
- Colours from cx.theme() or zenith_ui::tokens; no hex literals.
- Never push, never delete or weaken a test, never run cargo clean.
- A test that contradicts the plan: stop and report it, do not change it.
Gates (unpiped, report exit codes):
  export CARGO_INCREMENTAL=0 DEVELOPER_DIR=/Applications/Xcode-27.2.0.app/Contents/Developer CARGO_TARGET_DIR=/Users/radiustheme/GithubRepos/zenith/target
  df -h ~   (stop if under 30 GiB free)
  cargo check -p zenith
  cargo nextest run -p zenith_search   (plus crates the chunk names)
  cargo clippy -p zenith_search --tests -- -D warnings
If an API in the plan does not compile, STOP and report; do not guess.
Report: files changed, gate commands with exit codes, tests added, screenshots for the owner (§7).
```

## 10. Open questions for the owner

1. **Tool windows: in the list (board) or PhpStorm's left column (built)?** Recommendation: board (filterable, keyboard reachable).
2. **⌘E again: switch to Edited (PhpStorm, board) or close (built)?** Recommendation: switch.
3. **"2 min ago" in the Edited list.** No edit time is recorded today; it needs a per-buffer last-edit timestamp (new state in `zenith_search` observing buffer edits, or local history plan 05). Recommendation: later; show "edited".
4. **⌥↵ split / ⌘⌫ remove keys** are board assumptions. Recommendation: split = whatever `menu::SecondaryConfirm` is; ⌘⌫ for remove (PhpStorm uses ⌫ in its list; ⌘⌫ avoids eating Backspace in the filter).
