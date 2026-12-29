# 02 — Fork Architecture & Conventions

Principle: **all zenith code lives in new crates**; upstream files get only one-line hooks. That keeps weekly merges cheap.

## Layout

```
crates/
  zenith/               # umbrella: zenith::init(cx) calls every feature's init (Cargo feature per crate, see 17)
  zenith_core/          # superseded: not built (see 15); shared UI lives in zenith_ui
  zenith_scratches/
  zenith_local_history/
  zenith_ide_server/
  zenith_test_runner/
  zenith_http/
  zenith_refactor/
  zenith_git_merge/     # or patches inside git_ui if unavoidable
  zenith_db/
```

Upstream touch points (target: ≤ 5 lines total across upstream files per feature):
- `Cargo.toml` workspace `members` are explicit: 2 lines per new crate (~254-264 and ~539-549), verified @ b4130a774e.
- `crates/zed/Cargo.toml` → depend on `zenith`.
- `crates/zed/src/main.rs` → `zenith::init(cx)`.
- `crates/zed/src/zed.rs` → no edit needed for panels: observe `Workspace` creation and `add_panel` (pattern: `zenith_todo.rs:114-122`, verified @ b4130a774e).
- Planned (plan 44, not built): app-menu swap: `zenith::app_menus(upstream_builder, cx)` called from `main.rs:861` and `zed.rs:2343` (line numbers from plan 44 audit @ `503fca5ea7`), and the 4 renamed lines in upstream `app_menus.rs` reverted. See [44](44-phpstorm-parity-round1.md) item 14.
- `assets/keymaps/default-macos.json` → avoid; ship our own keymap file merged at init if possible.

## Zed building blocks (verify each against current source)

| Need | Zed mechanism |
|---|---|
| Dockable panel | `workspace::Panel` trait (+ `Focusable`, `Render`, `EventEmitter<PanelEvent>`); copy `outline_panel` as template |
| Center tab/view | `workspace::Item` trait (e.g. diff views, HTTP response, DB grid) |
| Commands | `actions!(namespace, [Foo, Bar])` + `cx.on_action` / `workspace.register_action` |
| Settings | `settings::Settings` impl + JSON schema; read with `MySettings::get_global(cx)` |
| Persistence | `db` crate (SQLite via `sqlez`), `db::static_connection!` (`db/src/db.rs:247`; not `define_connection!`) is the shared DB; large stores get their own file (pattern: `crates/agent/src/db.rs`); migrations are `Domain::MIGRATIONS` |
| Buffer/file events | `project::Project` / `BufferStore` events (e.g. saved, reloaded) |
| File system | `fs::Fs` trait (works for local + remote) |
| Running processes | `task` crate / terminal for user-visible; `smol::process` / `util::command` for background |
| LSP access | `project.lsp_store()` requests (code actions, workspace edits) |
| Git | `git` crate (repo ops), `git_ui` (UI) |
| UI components | `ui` crate (`ListItem`, `Button`, `Tooltip`, `ContextMenu`, `Table`?) |
| Feature gating | `feature_flags` crate or our own setting `zenith.<feature>.enabled` |
| Tests | `gpui::TestAppContext`, `project::FakeFs`, `#[gpui::test]` |

## Conventions

- Setting namespace: `"zenith": { "<feature>": { ... } }` in `settings.json`.
- Action namespace: `zenith_<feature>::*`, all discoverable in command palette.
- Every feature: on/off setting, default **on** in our fork.
- Every feature crate: unit tests + at least one `#[gpui::test]` UI smoke test.
- Commit prefix: conventional with crate scope, e.g. `feat(zenith_local_history): ...` (settles the old `zenith(<feature>)` style; the commit hook rejects it).
- Each feature doc in `plan/` updated to ✅ with "Implemented in" crate path + notes on deviations.

## Approved upstream hooks (UI-00 branch `ui/00-design-tokens`)

Rule: an inline edit in an upstream file is a **call site only** (one line, or a formatter-wrapped call). Everything else goes in a block **appended at the end of the file** (before its test module where one exists). Line numbers are at `6a39d257cd`; re-grep after a sync.

| File | Inline hook (file:line) | Appended block |
|---|---|---|
| `Cargo.toml` | `:279` member `"crates/zenith_ui"`; `:583` `zenith_ui = { path = "crates/zenith_ui" }` | none |
| `crates/workspace/Cargo.toml` | `:76` `zenith_ui.workspace = true` (workspace depends on `zenith_ui`; owner-approved; `zenith_ui` stays a leaf crate) | none |
| `assets/settings/default.json` | `:647` `title_bar.show_worktree_name` false; `:840` `search.button` false; `:2000` `edit_predictions.button` false; `:2103` `status_bar.active_language_button` false (4 hidden upstream buttons, fork defaults); `:629` `use_system_window_tabs` true (item 6, merge project windows); `:57` `buffer_font_size` 17 (was 15; set in 19998b882b, owner re-confirmed 2026-12-03); `:3087` `zenith.empty_editor.hints` true (empty-pane hint rows; also hidden in a pane too short for them) | none |
| `crates/ui/src/components/tab.rs` | `:80` and `:84` `+ zenith_tab_extra(cx)` | `:248` `TallTabs` global + `zenith_tab_extra` (4 px only while islands are on) |
| `crates/ui/src/traits/styled_ext.rs` | `:8` and `:16` `.rounded(ZENITH_POPUP_RADIUS)` (was `rounded_lg`) | `ZENITH_POPUP_RADIUS`, 10 px |
| `crates/ui/src/components/{tooltip,toggle}.rs` | tooltip `:219` `.rounded(px(6.))`; toggle `:519` `.h(rems_from_px(18_f32))`, `:458` `zenith_thumb(..)`, `:459` `zenith_track(..)`, `:468` disabled knob `ZENITH_KNOB_DISABLED`, `:470` off knob `1.0` (ST2a) | toggle: `ZENITH_SWITCH_ON`, `ZENITH_SWITCH_ON_BORDER_DARK`, `ZENITH_KNOB_DISABLED`, `zenith_visible`, `zenith_off_track`, `zenith_track`, `zenith_thumb` |
| `crates/workspace/src/toolbar.rs` | in `render`, after the empty check: `if let Some(row) = self.zenith_crumb_row(cx) { return row; }` | `impl Toolbar { zenith_crumb_row }` |
| `crates/ui/src/components/context_menu.rs` | none new; edits are inside the existing Zenith fn `zenith_default_icon` (`:1524`, arms `:1531-1546`) | n/a (fn already in upstream impl) |
| `crates/workspace/src/pane.rs` | `:2939` `zenith_active_tab_line(cx)`; `:3128` `zenith_tab_menu(..)`; `pub(crate) zenith_closing: bool` field + its init, and `close_active_item` on an empty pane returns `self.zenith_close_empty(window, cx)` (appended `impl Pane`: an empty pane that is one of several centre panes removes itself, otherwise upstream's close-window branch, moved there); `:4646` the empty-pane render branch tests `has_worktrees` before `should_display_welcome_page` (a split-created pane that survives as the only centre pane no longer renders blank; the welcome page stays gated by the flag); `:4648` `placeholder.child(zenith_empty_editor(cx))` (now reads `zenith.empty_editor.hints` from the merged settings, `:9997`-`:10054`, in the appended block) | `:9984` onward: `zenith_active_tab_line`, `zenith_empty_editor` (`:9997`), `zenith_tab_menu` (`:10088`), `mod zenith_tests` |
| `crates/workspace/src/workspace.rs` | `join_pane_into_active` (empty-pane branch) and `move_all_items` (destination differs) set `zenith_closing = true` on the pane joined away, so Join All / Join Into Next never keep it (`a237d3e3f2`); `:9151` `Some(zenith_float_dock(position, container, self, window, cx))`; `:180` `IslandsActive`; the zoomed overlay (`.children(self.zoomed...)`, ~`:10620`) is inset by `RAIL_WIDTH` (plus the `_2` gap) while `rails` is set, and carries `debug_selector("zenith-zoomed-overlay")` (an absolute child ignores the rail padding, so it covered the rails' neighbours and the tab-bar-end buttons); `:6616` `remove_pane` returns early when `zenith_keep_empty_pane(..)` (an emptied centre pane beside a terminal stays, so the terminal does not fill the editor area; not when another pane already holds a file or is empty, nor when the user closed it via `Pane::zenith_closing`); `:10213` `.on_mouse_down(MouseButton::Left, \|_, w, _\| w.prevent_default())` on the `titlebar-region` div (a click on empty title bar no longer moves focus out of the editor: gpui's track_focus listener skips when the default is prevented; double-click-to-zoom and window drag do not check it, and a test covers the click handler; keyboard FocusNextPart is unchanged) | `:21616` `pub use status_bar::ZenithStatusOrder;`, `RAIL_WIDTH`, float constants (900 / 600 px) and `zenith_float_dock`; then `ZENITH_TOOL_ITEM_KINDS`, `zenith_keep_empty_pane` and `mod zenith_pane_tests` at end of file |
| `crates/workspace/src/dock.rs` | `:1285` `self.zenith_panel_body(..)`; `:1585` drag id; `:527` `resizable()` asks `zenith_blocking_modal(cx)` (a click-through modal does not block resizing) | `:1408` `RailsActive`; `:1818` `impl Dock` Zenith methods and fns (before `mod zenith_tests`, `:2182`); rail labels (item 8.1; `zenith.rails.labels` default OFF since 2026-12-07, icons only): `RailLabels` global, `zenith_rail_icon_size`, `zenith_rail_text`, `zenith_rail_label`. Inline in `PanelButtons::render`: `.icon_size(zenith_rail_icon_size(vertical))`, the button wrapper (vertical: full width, column) with the badge in an inner `relative` div, and `.when_some(zenith_rail_label(..))` under it; `RAIL_WIDTH` 40 to 60 in `workspace.rs` |
| `crates/terminal_view/src/terminal_panel.rs` | the tab-bar-end zoom `IconButton` is wrapped in `div().debug_selector("terminal-zoom-toggle")` (test hook only; no behaviour change). Plan 38 Restore: `:330` `.filter(\|_\| crate::zenith_restore::restore_panel(cx))` in `restore_serialized_state` (`off` skips the layout read and restore; the unset default is `when_opened` since 2026-12-08); `start_visible_tabs(..)` in `finish_restoration` | none (the logic is the new file `crates/terminal_view/src/zenith_restore.rs`) |
| `crates/terminal_view/src/terminal_view.rs` | plan 38 Restore: `:6` `mod zenith_restore;` and, at the top (`:2043`) of `SerializableItem::deserialize`, `if let Some(task) = zenith_restore::deserialize(...) { return task; }` (5 lines after rustfmt, `:2043-2047`; `None` = Zed's code runs); `start_when_visible(..)` at the top of `render`; old text: `zenith_restore_text::init`, `cleared` in `clear`, `restore_into` in `deserialize`, `set_closed` in `on_removed` and `added_to_workspace`; resume session: `mod zenith_resume;`, `.with_resume_bar(self, cx)` at the end of `render` and its `use` | none. Budget note: upstream touches total about 7 lines in 2 files (budget 5), and the fork file `crates/terminal_view/src/zenith_restore.rs` (539 lines) sits inside an upstream crate because it needs private `TerminalView` items; this needs a lead-engineer/owner exception. |
| `crates/terminal_view/src/terminal_element.rs` | plan 38 old text: `zenith_restored_lines` field, `zenith_restored_line::split` after `layout_grid`, `paint` in `paint` (13 lines after rustfmt); `LayoutPoint::new` is `pub(crate)` for a test | none |
| `crates/terminal/src/{terminal,pty_info}.rs` | plan 38 old text: `mod zenith_saved_text;` and its `pub use`; resume session: `zenith_typed` field and `zenith_typed.input(..)` in `input` (5 lines) | `pty_info.rs`: `zenith_foreground_program` |
| `crates/workspace/src/modal_layer.rs` | `:294` `let click_through = zenith_click_through(..)`; `:300` `.map(\|this\| zenith_layer_outer(this, click_through, cx))` replaces `.occlude()` on the layer; `:329` `.map(\|this\| zenith_layer_inner(this, click_through))` (the Find in Files popup leaves the window outside it live, so right- and middle-click work in the Project panel while it is pinned) | `:336` `ClickThroughModals` global, `ModalLayer::zenith_blocking_modal` (used by `dock.rs:527` and the floating dock in `workspace.rs`), `zenith_set_click_through`, `zenith_click_through`, `zenith_layer_outer`, `zenith_layer_inner` (before `mod zenith_tests`) |
| `crates/workspace/src/status_bar.rs` | `:152` `.map(\|el\| zenith_status_padding(el, cx))`; `:363` and `:386` `self.zenith_sort_items(cx);` | `:458` `ZenithStatusOrder`, `zenith_sort`, `zenith_status_padding` |
| `crates/project_panel/src/project_panel.rs` | `:1195` `let search_active = cx.has_global::<zed_actions::zenith_search::Active>();`; `:1255-1257` `.when(search_active, ..)` adds "Replace in Files…"; `:4302-4304` `new_search_in_directory` forwards to Zenith's Find in Files popup while `Active` is set (menu entry and ⌘⇧F); `:7795` `.on_action(cx.listener(Self::replace_in_directory))` | `:8577` Find / Replace in Files forwarding (`zenith_search_directory`, `replace_in_directory`) and `actions!` |
| `crates/auto_update/src/auto_update.rs` | UI-13 13.3 upstream updater neutralised: `if zenith_updates_blocked() { .. }` guard at the top of `check` (shows the "Updates come from GitHub Releases" notice), `poll` (return), `update` (`ensure!`) and `release_notes_url` (`None`), 4 call-site guards of 1-3 lines; appended before `mod tests`: `zenith_updates_blocked()` (`!cfg!(test)`, so upstream's own unit tests still run) and `zenith_updates_notice` (Zenith block). `crates/zenith_look/src/palette.rs`: `filter.hide_namespace("auto_update");` (1 line). `crates/auto_update_ui/src/auto_update_ui.rs` `view_release_notes_locally`: 1 guard (3 lines after rustfmt) showing the same notice, no request to Zed's release-notes API; `init`: a comment in place of the `notify_if_app_was_updated(cx)` call (1 line; `zenith_about::updated` shows the notice) | none |
| `crates/title_bar/src/title_bar.rs` | `:358-364` `.when(!zenith_title_bar::compact(window, cx), ..)` around the project name; `:383` `zenith_title_bar::middle(&self.project, window, cx)` | none |
| `crates/zed_actions/src/lib.rs` | none | `:1021` existing `zenith_search` module: `Active` global (`:1024`), `ReplaceInDirectory` action (`:1035`) |
| `crates/editor/src/code_lens.rs` | `:633` `.filter(\|(row, _)\| !zenith_code_lens_hidden(snapshot, *row))` in `group_lenses_by_row` (a row the hook hides gets no lens block; `zenith_look` hides PHP `define(...)` rows). Older Zenith hooks in this file: `:671`, `:698`, `:766` (style, title, trailing); `:760` `column_width` (an `m`'s advance, not `cx.em_width`, so the lens starts at the code's column; ~10 lines inside `build_code_lens_renderer`) and a `debug_selector` on each lens item (1 line, test only) | `:2354` onward: `set_code_lens_style`, `set_code_lens_hidden` (`:2387`), `zenith_code_lens_hidden` (`:2392`), `mod zenith_style_tests` (incl. `test_code_lens_hidden_rows_get_no_block`) |
| `crates/editor/src/editor.rs` | `:83` `pub use code_lens::set_code_lens_hidden;` (re-export for `zenith_look`); `:325` minimap size `ZENITH_MINIMAP_PX` (3 px); `:9060` minimap font `ZENITH_MINIMAP_FONT` (skeleton minimap, Flow Block, OFL, `assets/fonts/flow-block/`) | const `ZENITH_MINIMAP_FONT` + `zenith_minimap_tests` at end of file |
| `crates/editor/src/input.rs` | `:2515` `if zenith_line_comment_ends_here(&snapshot, &range, start_point) { return None; }` in `comment_delimiter_for_newline` (Enter at the end of a `//`/`#` line comment starts a plain line, PhpStorm style; mid-text Enter keeps the prefix; doc/block and list continuation untouched; the shared `extend_comment_on_newline` default stays true) | end of file: `zenith_line_comment_ends_here` (3 lines). Upstream tests `test_newline_comments`, `_with_multiple_delimiters`, `_with_block_comment`, `test_hard_wrap` expectations updated with `// Zenith:` notes; new `test_zenith_newline_line_comment_end_vs_middle` |
| `crates/editor/src/element.rs` | `:8745` `zenith_mask_style(&mut self.style, &self.editor, cx);` in `EditorElement::request_layout` (a masked editor uses the "Zenith Mask" font so `*` draws as a centred dot; display text stays `*`) | before `mod tests`: `ZENITH_MASK_FONT` (`:11752`), `zenith_mask_style` (`:11754`), `mod zenith_mask_tests` (`:11761`); font built by `script/zenith-mask-font` into `assets/fonts/zenith-mask/` |
| `crates/workspace/src/workspace.rs` | `:10426` the workspace div `.border_t_1()` is now `.when(!cx.has_global::<IslandsActive>(), \|this\| this.border_t_1())` (no line under the title bar in islands mode; owner 2026-12-23) | none |
| `crates/settings_ui/src/{settings_ui,page_data}.rs`, `Cargo.toml` | Software Update switches (12 lines added, over the limit of 5; owner approved 2026-12-24): `SettingsFieldMetadata::unset_shows`; `SettingsPageItem::render` skips the debug "NO DEFAULT" button when a row declares it; `render_toggle_button` shows it when no file has a value; `general_page` lists `zenith_pages::updates_section()` and upstream's `auto_update_section` stays under `#[expect(dead_code)]`; dependency `zenith_about`; `terminal_section()` in the Terminal page, and `opens_elsewhere` decides the arrow on an action row's button (plan 38 old text) | none (code in `zenith_pages.rs`) |
| `crates/settings_ui/src/settings_ui.rs`, `components.rs`, `components/section_items.rs`, `crates/ui/src/components/toggle.rs` | Settings restyle (24 edited places approved by the owner 2026-12-24, plus a second page title): rows, titles, sidebar, file switch, page frame, dropdowns and switch colours call into `zenith_pages` and `zenith_ui`. The full list is in `project-docs/plan/ui/feedback/2026-12-24-settings-restyle-plan.md` | none (code in `zenith_pages/`) |
| `crates/workspace/src/workspace.rs` | `:10014` `.open_window(zenith_first_window(options, cx), {` in `open_workspace_window`: the first project window ignores the splash card's size (`e414518d64`, 2026-12-24) | `zenith_first_window` + `mod zenith_first_window_tests` at end of file |
| `crates/agent/src/sandboxing.rs`, `crates/agent/src/templates/system_prompt.hbs`, `crates/settings_content/src/agent.rs` | the protected project folders and the texts that name them list `.zenith` as well as `.zed` (`c4d46f514f`) | none |
| `crates/picker/src/picker.rs` | `matches_updated`, `ScrollBehavior::RevealSelected`: scroll only when the selected row is `>= 8`, so a first group heading stays in view (`459f243c2f`; over the one-line rule, accepted in the merge review) | none |
| `crates/workspace/src/pane.rs` | `close_items`: `if !zenith_confirm_close(..).await { return Ok(()); }` before the save question, and its dirty filter also requires `can_save` or `can_save_as` (`8a16bf19f6`) | `ZenithTabCloseGuard`, `zenith_confirm_close` + tests |
| `crates/workspace/src/workspace.rs` | `save_all_internal`: the dirty filter also requires `can_save` or `can_save_as`, so a running task or a bell never asks to save files (`2b1ebb3383`) | none |
| `crates/terminal_view/src/{terminal_view,terminal_panel}.rs` | reopen a closed terminal: `mod zenith_reopen;`, `zenith_reopen::init(cx);`, one `.on_action(..)` in each `render` (`175aa85e36`) | none |

GPUI has no hooks: since the merge of `61d40031a8` (2026-12-24) it is upstream's external crate and we use it unpatched (owner decision).

Deviations from the rule, accepted: `context_menu.rs` edits sit inside a Zenith fn that already lives in the upstream `impl`; `dock.rs` keeps its Zenith methods in an `impl Dock` block before the test module, not at the last line.

## Feature doc template

Every plan file 04–12 follows: Goal · Parity checklist · UX · Architecture · Data & settings · Actions & keymap · Milestones · Tests · Risks/open questions · Effort.
