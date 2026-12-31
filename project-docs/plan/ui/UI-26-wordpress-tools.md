# UI-26 — WordPress tools (Hooks tool window, gutter marks, hook hover)

| | |
|---|---|
| Boards | v3 `g4-frameworks/27-wordpress.html` (+ original `claude-design/HookHover.dc.html`) |
| Feature plan | project-docs/plan/19-wordpress-tools.md (code in `crates/zenith_wordpress`, wired: `crates/zenith/src/zenith.rs:58`, feature `wordpress` on by default `crates/zenith/Cargo.toml:16,32`) |
| Depends on | UI-00 (tokens, theme), UI-01 (kit: `TextField`, `Pill`, `Badge`, `Count`, `Progress`, `EmptyState`, `KeyCaps`, `FocusRingExt`), UI-03 chunk 3.2 (`zenith_ui::ToolWindowHeader`; rail button stays UI-03's) |
| Tier | T1 for chunks 26.1 to 26.4. T2 for chunk 26.5 (project text rendered as markdown with links: untrusted input) |
| Size | M, 5 chunks, about 12 builder-hours |
| Upstream lines | 0 |
| Crates | `zenith_wordpress` (existing). Reads `editor`, `markdown`, `url` (workspace deps already in the tree) |

> **Status (2026-12-31):** Framework panels part two (rounds 1 and 2 of [the plan](feedback/2026-12-30-framework-panels-part-two-plan.md)): built, checked on screen against the boards on 2026-12-31 (build `93553af`). Sections 2 and 5 describe the code before the build.
>
> - Implemented in `crates/zenith_wordpress`; settings `zenith.wordpress.enabled`, `zenith.wordpress.dock` (default `right`).
> - Built: panel title and header with options menu, filter, re-index, chips with counts, column header, pattern badge, jump tooltip, footer with core version, progress, empty and unread-files states, `ZenithHook` icon, default width 460.
> - Deviations: an unread-files card ("Could not read N files") is built, unlike D4. No section tabs (D2).
> - Not built: gutter marks, hook hover, REST / Blocks / Enqueue, "Set WordPress core path…".

Verified against `/Users/radiustheme/GithubRepos/zed`, branch `develop` @ `e18075c028`. `c.` = `cx.theme().colors()`, `s.` = `cx.theme().status()`, `T::` = `zenith_ui::tokens::` (UI-00-01-NAMES.md).

## 1. Target (what the board shows)

Main window, left island = WordPress tool window, 470 px wide on the board (panel default today 340 px, keep).

- **Header** 36 px (`--h-panel-head`): title "WordPress" `FS_HEAD` 600, `⋮` and `×` 24 px icon buttons. Owned by UI-03 (tool-window header). This plan only changes the title text.
- **Section tabs** 36 px (`--h-tab`): "Hooks 214", "REST 18", "Blocks 6", "Enqueue 11". Active tab: `c.tab_active_background` + 2 px `c.border_focused` underline. Counts `FS_PILL` `c.text_muted`.
- **Filter row**: field 28 px, radius `R_CTL` 6, `T::BG_FIELD`, placeholder "Filter hooks", trailing keycap "⌘F"; then a 24 px re-index icon button (`↻`).
- **Chips** 24 px pills, radius `R_PILL`: "✓ All 214" (selected: `c.element_selected`, text 600), "Actions 147", "Filters 67". Count in `FS_PILL` muted.
- **Column header** 24 px, `FS_PILL` 600 caps, `c.text_muted`, bottom 1 px `c.border_variant`: "HOOK" left, "SOURCE" and "USES" right.
- **Hook row** 24 px (`--h-row`), margin 0 6 px, radius `R_CTL`: chevron, kind badge "A" (action, `Tone::Ok`) or "F" (filter, `Tone::Info`) 18 px, name in mono `FS_BASE`, optional "pattern" badge (`Tone::Neutral`) for a dynamic name like `save_post_{$post_type}`, right: source ("core", "larkspur-shop", "plugin") `FS_SMALL` muted, uses count pill (`Count`).
- **Expanded hook** (`wp_enqueue_scripts`): one definition line "↗ do_action … script-loader.php:2012", then listener lines: icon (⚡ method, `<>` closure), callback in `c.text_accent` mono ("Assets::enqueue"), badge "p10", "0 args" muted, right "Assets.php:18" mono muted. Selected listener: `c.element_selected`. Tooltip on hover: "Jump to includes/Core/Assets.php:18 ⏎".
- **Footer** 26 px: "✓ 214 hooks · 38 files · core 6.8", right keycaps "↑↓" and "⏎ jump".
- **Editor**: lines 16-18 carry a ⚡ mark in the gutter (hook calls); the jumped-to line is tinted and the caret is on it.
- **Other sections** (REST, Blocks, Enqueue tabs): designed on the board, plan 19 "later" items.
- **States**: Empty ("No hooks indexed yet", buttons "Set WordPress core path…" and "Index project only"); Loading ("Indexing hooks in wp-includes 1,204 / 3,980 files", 4 px progress, skeleton rows, footer "Panel stays usable: results stream in"); Error ("Hook index stopped … exited with code 101", Retry, Open log, "LAST GOOD INDEX · 2 MIN AGO · STALE", footer "⚠ Showing stale results"); Row states (default, hover `c.element_hover`, selected `c.element_selected`, keyboard focus ring 2 px `c.border_focused`, pattern).
- **Hook hover** (HookHover board): over a hook string in the editor, a card: hook name, kind ("action"/"filter"), "3 listeners", one line per listener `Assets::enqueue()  includes/Core/Assets.php:11`, footer hint "⌥⏎ go to listeners".

Decoration only: the title bar, rails, editor tabs and status bar (other plans), sample data ("core 6.8", "wp-env").

## 2. Today (verified in code)

| Element | Status | Where | Gap |
|---|---|---|---|
| Panel, dock, toggle action, ⌘⇧7 | BUILT | `wp_hooks_panel.rs:436-483`, `zenith.json:25` | none |
| Panel title "WordPress Hooks" with icon | PARTIAL | `wp_hooks_panel.rs:531-551` | board says "WordPress"; header chrome is UI-03 |
| Panel icon `ZenithBookCopy` | PARTIAL | `wp_hooks_panel.rs:468-474` | board rail uses a hook glyph: `IconName::ZenithHook` exists (`icons/src/icons.rs:311`), unused |
| Section tabs | MISSING | none | REST/Blocks/Enqueue have no indexer (plan 19 "later"): see §3 D2 |
| Filter field | PARTIAL | `set_search_query` `wp_hooks_panel.rs:311`, no input rendered | add `TextField::search` |
| Re-index button | MISSING | none | needs an event to `Wiring` |
| Chips All/Actions/Filters | PARTIAL | `wp_hooks_panel.rs:489-571` (`Button` Filled/Subtle, no counts) | swap to `Pill` with counts |
| Column header | MISSING | none | add |
| Hook row | PARTIAL | `render_row` `wp_hooks_panel.rs:337-358`: 26 px, end slot "3L / 1D" | kind badge, pattern badge, uses `Count`, 24 px |
| Source column | MISSING | none | board assumption (NOTES: "source column is invented"): §10 Q2 |
| Definition line | PARTIAL | `wp_hooks_panel.rs:359-378` ("[def]" + "file:line") | "do_action"/"apply_filters" text + location right |
| Listener line | PARTIAL | `wp_hooks_panel.rs:379-403` ("[10]" + callback + location) | icon, accent callback, "p10" badge, "N args" |
| Jump to line, caret on line | BUILT | `activate` `:281`, `open_at_line` `:596` | the caret line gets `c.editor_active_line_background` already: that is the board's tint |
| Jump tooltip | MISSING | none | `ListItem::tooltip` |
| Keyboard (↑↓ ←→ ⏎ Esc) | BUILT | `:202-277`, `zenith.json:120-125` | none |
| Keyboard focus ring on row | PARTIAL | `toggle_state(selected)` only | add `ListItem::focused` |
| Footer | MISSING | none | add |
| Loading progress | MISSING | worker `setup.rs:270-337` keeps no counts | add counts in `Wiring`, show `Progress` |
| Empty state | MISSING | core hooks always listed (`hook_summaries` `zenith_wordpress.rs:377`), so the list is never empty | empty = no PHP file indexed, or filter matches nothing |
| Error state | OUT | in-process indexer, no server process; a panic in the worker ends the app (Zed panic hook), a bad file is skipped (`apply_changes` `setup.rs:376`) | nothing can show "stopped"; §10 Q4 |
| REST / Blocks / Enqueue tabs | OUT | no data | plan 19 "later"; §10 Q1 |
| "Set WordPress core path…" | OUT | no `core_path` setting (`ZenithWordPressSettingsContent` `settings_content/src/zenith.rs:221` has only `enabled`) | plan 19 logic work; §10 Q3 |
| Gutter ⚡ marks | MISSING | none | copy the crease-button pattern of `zenith_http/src/gutter.rs:35-127` |
| Hook hover card | MISSING | `WordPressIndex::hover` `zenith_wordpress.rs:473` exists, no caller | wrap the editor's `SemanticsProvider` (0 upstream lines) |
| "⌥⏎ go to listeners" | MISSING | ⌥⏎ is taken in Editor (`default-macos.json:167` `editor::OpenSelectionsInMultibuffer`) | new action, palette only until §10 Q5 |

## 3. Decisions

- **D1. Keep the panel, restyle it.** All data already exists (`HookSummary`, `find_definitions`, `find_listeners`). No language server (plan 19 `wp-hooks-ls` stays unbuilt): the hover is done by wrapping the editor's `SemanticsProvider` (`editor/src/editor.rs:12026` trait, `set_semantics_provider` `:3323`), which feeds the existing Zenith hover card (`editor/src/hover_popover/zenith_card.rs`, renderer `zenith_look/src/hover_card.rs`). Rejected: an LSP server (weeks of work, a process to ship) and an upstream hook in `hover_popover.rs` (hot file).
- **D2. No section tab row until a second section exists.** A single "Hooks" tab is noise. REST/Blocks/Enqueue need three new indexers (plan 19 "later"), owner call (§10 Q1). When they come, the tab row is `ZTab` in `h_flex().role(Role::TabList)` (UI-01).
- **D3. Gutter marks = empty inline creases with a custom toggle**, exactly as `zenith_http/src/gutter.rs:88-101` does. Rejected: runnables gutter (needs `runnables.scm` and spawns tasks, see that file's doc comment), `highlight_gutter` (`editor.rs:9639`, a colour strip, not a button).
- **D4. Error state is not built.** Nothing in-process can produce it (§2). Rejected: inventing a fake failure path.
- **D5. Index progress lives in `Wiring`** (it owns the queue) and is pushed to the panel with the existing `notify_panel` (`setup.rs:339`). The panel never reads `Wiring`.
- **D6. Re-index**: the panel emits `ReindexRequested`; `Wiring` subscribes when it creates the panel (`ensure_panel` `setup.rs:196`) and re-queues every file of every WordPress root.
- **D7. Hover links** use `file://` URLs with `#L<line>`: `open_markdown_url` (`hover_popover.rs:1153`) opens them at that line. Every piece of project text is passed through `markdown::Markdown::escape` (`markdown/src/markdown.rs:1100`).

## 4. Design → code mapping

| Board element | GPUI building block | Theme key / token | Size |
|---|---|---|---|
| Filter field | `zenith_ui::TextField::search(window, cx, "Filter hooks")` (UI-01 1.5) + `KeyCap::new("⌘")`,`KeyCap::new("F")` via `KeyCaps::for_action(&FocusHookFilter, window)` | `T::BG_FIELD`, `c.border_variant` | `T::H_INPUT` 26 (board 28: kit wins) |
| Re-index | `ZButton::icon_only("wp-reindex", IconName::RotateCw, "Re-index hooks", ZButtonVariant::Ghost)` | ghost | `T::H_BTN` 24 |
| Chips | `zenith_ui::Pill::new(id, "All 214").selected(..).on_click(..)` | `c.element_selected` | `T::H_PILL` 20 (board 24: kit wins) |
| Column header | `h_flex().h(T::H_ROW).px(px(14.))` + `Label` `LabelSize::Custom(T::FS_CAPS)` weight 600 `Color::Muted`, `.border_b_1().border_color(c.border_variant)` | `c.text_muted` | 24 |
| Row | `ui::ListItem` (`list/list_item.rs`) `.height(T::H_ROW)` `.rounded()` `.toggle_state(selected)` `.focused(selected && panel_focused)` (`:262`) `.tooltip(..)` (`:193`) | `c.element_selected`, `c.element_hover`, `c.border_focused` | 24 |
| Kind badge | `zenith_ui::Badge::new("A", Tone::Ok)` / `Badge::new("F", Tone::Info)` | Tone colours (UI-01 §4) | 18 |
| Pattern badge | `Badge::new("pattern", Tone::Neutral)` | `s.hint_background` | 18 |
| Uses | `zenith_ui::Count::new(listeners)` | `s.hint_background` | 18 |
| Listener callback | `Label::new(..).color(Color::Accent)` + `.buffer_font(cx)` | `c.text_accent` | `FS_SMALL` |
| Priority badge | `Badge::new(format!("p{priority}"), Tone::Neutral)` | | 18 |
| Location | `Label::new("Assets.php:18").size(LabelSize::XSmall).color(Color::Muted).buffer_font(cx)` | `c.text_muted` | |
| Footer | `h_flex().h(T::H_STATUS).px(px(10.)).border_t_1().border_color(c.border_variant)` + `Label` `LabelSize::Small` muted + `KeyCaps` | | 26 |
| Indexing | `zenith_ui::Progress::new("wp-index-progress", done as f32 / total as f32, "Indexing hooks")` + `Spinner::new("Indexing hooks")` | `c.icon_accent` | bar 4 |
| Empty | `zenith_ui::EmptyState::new(IconName::ZenithHook, "No hooks indexed yet")` | | |
| Gutter ⚡ | `ui::IconButton::new(.., IconName::BoltOutlined)` `.icon_size(IconSize::XSmall)` `.icon_color(Color::Accent)` in a `Crease::inline` toggle | `c.icon_accent` | fold column |
| Hover card | markdown `HoverBlock` rendered by `zenith_look/src/hover_card.rs` | existing card | existing |

Text size: `LabelSize::Custom(T::FS_BASE)` (rems from a 16 px base), as UI-01 does. `buffer_font` = `Label::buffer_font(cx)` (`ui/src/components/label/label_like.rs`, used across `ui`).

## 5. Build chunks

Every chunk: branch `ui/26-wordpress-tools` from `develop`. Fork rule: README.md must start with the `> [!IMPORTANT]` review line; add it if missing, never remove it.

Gate (every chunk):
```
export CARGO_INCREMENTAL=0 DEVELOPER_DIR=/Applications/Xcode-27.2.0.app/Contents/Developer CARGO_TARGET_DIR=/Users/radiustheme/GithubRepos/zed/target
df -h ~        # stop if less than 30 GiB free
cargo check -p zenith
cargo nextest run -p zenith_wordpress
cargo clippy -p zenith_wordpress --tests -- -D warnings
```

### Chunk 26.1 — Panel top: title, filter field, re-index, chips with counts, column header, footer

- Goal: the panel above and below the list looks like the board.
- Files: EDIT `crates/zenith_wordpress/Cargo.toml` (add `zenith_ui.workspace = true`), `crates/zenith_wordpress/src/wp_hooks_panel.rs`, `crates/zenith_wordpress/src/setup.rs`, `crates/zenith_wordpress/src/zenith_wordpress.rs`, `assets/keymaps/zenith.json`.
- Steps:
  1. `zenith_wordpress.rs`, in `impl WordPressIndex` after `file_count_under` (anchor: `pub fn file_count_under(&self, root: &Path) -> usize {`), add:
     ```rust
     /// How many files are indexed.
     pub fn file_count(&self) -> usize {
         self.indexed_files.len()
     }
     ```
  2. `wp_hooks_panel.rs` actions: extend the `gpui::actions!(zenith_wordpress, [...])` list (anchor `FilterFilterHooks` at `:30`) with
     ```rust
     /// Moves the keyboard to the WordPress panel's filter field.
     FocusHookFilter,
     /// Reads every PHP file of the WordPress folders again.
     ReindexHooks,
     ```
  3. Add an event type and emitter:
     ```rust
     /// Asks the workspace wiring to read every file again.
     pub struct ReindexRequested;
     impl EventEmitter<ReindexRequested> for WpHooksPanel {}
     ```
  4. New fields on `WpHooksPanel`: `filter: Entity<zenith_ui::TextField>`, `counts: (usize, usize, usize)` (all, actions, filters), `files: usize`, `_filter_sub: Subscription`. `new` gains `window: &mut Window` (it is called inside `self.window.update(cx, |_, window, cx| ...)` at `setup.rs:202`, so `window` is available; update the 6 test call sites `WpHooksPanel::new(WeakEntity::new_invalid(), index, cx)` to build the panel inside a window: replace `cx.new(|cx| WpHooksPanel::new(..))` in `#[gpui::test] fn ...(cx: &mut App)` tests by `cx.add_window(|window, cx| WpHooksPanel::new(.., window, cx))` and read with `panel.update(cx, |panel, window, cx| ..)`; for the `fixture` use `cx.new(|cx| WpHooksPanel::new(weak, index, window, cx))` inside `workspace.update_in`).
     ```rust
     let filter = cx.new(|cx| zenith_ui::TextField::search(window, cx, "Filter hooks"));
     // Copy the field's text into the query whenever the field notifies.
     let _filter_sub = cx.observe(&filter, |this, filter, cx| {
         let text = filter.read(cx).text(cx);
         if text != this.search_query {
             this.set_search_query(text, cx);
         }
     });
     ```
     (`ErasedEditor` has no typed `subscribe`, so observe the `TextField` entity.) If `TextField` does not `cx.notify()` on edits (check `field.rs` once UI-01 lands: it must forward the editor's change), stop and report: do not poll.
  5. In `reload_hooks` (anchor `self.hooks = read_index(&self.index).hook_summaries();`) compute counts after that line:
     ```rust
     let actions = self.hooks.iter().filter(|h| h.kind == HookKind::Action).count();
     self.counts = (self.hooks.len(), actions, self.hooks.len() - actions);
     self.files = read_index(&self.index).file_count();
     ```
  6. Replace the header and chip block in `render` (anchor: the `.child(h_flex().p_2()` that holds `Label::new("WordPress Hooks")` down to the `filter_button("filter-filters", ...)` child, `:530-571`) with:
     - Title row: `zenith_ui::ToolWindowHeader::new("wp-header", "WordPress")` (UI-03 chunk 3.2, `crates/zenith_ui/src/tool_window.rs`) with `.on_hide(cx.listener(|this, _, window, cx| this.hide(window, cx)))` where `hide` upgrades `self.workspace` and calls `workspace.update(cx, |w, cx| w.close_panel::<WpHooksPanel>(window, cx))` (`workspace/src/workspace.rs:5043`). No icon (board has none). UI-03 3.2 must be merged first; if it is not, stop and report. Any `FontWeight` you still need is `gpui::FontWeight` (in no prelude; the file already writes it so at `:351`).
     - Filter row: `h_flex().gap(px(6.)).px(px(10.)).py(px(6.)).child(div().flex_1().child(self.filter.clone())).child(ZButton::icon_only("wp-reindex", IconName::RotateCw, "Re-index hooks", ZButtonVariant::Ghost).on_click(cx.listener(|_, _, _, cx| cx.emit(ReindexRequested))))`.
     - Chips row: `h_flex().gap(px(6.)).px(px(10.)).pb(px(6.))` with three `Pill`s: `Pill::new("wp-chip-all", format!("All {}", self.counts.0)).selected(self.filter_kind.is_none()).icon(IconName::Check)` (icon only when selected), `"Actions {n}"` → `Some(HookKind::Action)`, `"Filters {n}"` → `Some(HookKind::Filter)`; `.on_click(cx.listener(move |this, _, _, cx| this.set_filter_kind(kind, cx)))`.
     - Column header (see §4) with `Label::new("HOOK")` left, `h_flex().gap(px(16.))` right with "SOURCE" (only if §10 Q2 = yes) and "USES".
  7. After the `uniform_list(..)` child add the footer: left `Icon::new(IconName::Check).size(IconSize::XSmall).color(Color::Success)` + `Label::new(format!("{} hooks · {} files", self.shown_hooks, self.files))`; right `KeyCaps::new(vec![KeyCap::new("↑"), KeyCap::new("↓")])`, `KeyCap::new("⏎")`, `Label::new("jump")`.
  8. Handlers on the root `v_flex` (next to `.on_action(cx.listener(Self::cancel))`):
     ```rust
     .on_action(cx.listener(|this, _: &FocusHookFilter, window, cx| {
         window.focus(&this.filter.focus_handle(cx), cx);
     }))
     .on_action(cx.listener(|_, _: &ReindexHooks, _, cx| cx.emit(ReindexRequested)))
     ```
     Esc in the filter (`menu::Cancel` reaches the panel root) already focuses the editor: keep. Down arrow in the filter must move into the list: bind it (step 10).
  9. `setup.rs` `Wiring::ensure_panel` (anchor `let panel = cx.new(|cx| WpHooksPanel::new(workspace.clone(), index, cx));`): pass `window`, then after `self.panel = panel.ok().flatten();` add
     ```rust
     if let Some(panel) = &self.panel {
         self._subscriptions.push(cx.subscribe(panel, |this, _, _: &ReindexRequested, cx| this.reindex(cx)));
     }
     ```
     and the method:
     ```rust
     /// Queues every PHP file of every WordPress folder again.
     fn reindex(&mut self, cx: &mut Context<Self>) {
         let worktrees: Vec<Entity<Worktree>> = self.project.read(cx).visible_worktrees(cx)
             .filter(|w| self.wordpress.contains_key(&w.read(cx).id())).collect();
         for worktree in worktrees {
             let snapshot = worktree.read(cx).snapshot();
             self.queue(php_files(&snapshot), true, cx);
         }
     }
     ```
     `php_files` runs a walk of the snapshot on the main thread; it is the same call `scan` makes in the background (`setup.rs:183`). Move it off: `let files = cx.background_spawn(async move { php_files(&snapshot) })` inside `cx.spawn(async move |this, cx| ...)` and `this.update(cx, |this, cx| this.queue(files, true, cx))`; store the task in a new field `reindex: Option<Task<()>>` (a dropped Task cancels).
  10. `assets/keymaps/zenith.json`, in the existing `"context": "WpHooksPanel"` block (anchor `"right": "menu::SelectChild",` under `// Collapse / expand a hook`): add `"secondary-f": "zenith_wordpress::FocusHookFilter"`. Add a new block after it:
      ```json
      {
        // Down from the WordPress filter field moves into the hook list.
        "context": "WpHooksPanel > Editor",
        "bindings": { "down": "menu::SelectNext" }
      },
      ```
      `menu::SelectNext` bubbles from the field's editor to the panel root, which handles it (`:510`). The base keymap binds `down` in `"Editor"` to `editor::MoveDown`; `"WpHooksPanel > Editor"` is deeper and wins, the same way `"Picker > Editor"` binds `down` to `menu::SelectNext` in `assets/keymaps/default-macos.json`.
- Tests (in `wp_hooks_panel.rs` tests):
  - `test_counts_follow_the_index`: index with `"<?php\ndo_action('zz_a');\napply_filters('zz_f', 1);\n"`; after `index_changed`, `counts == (core + 2, core_actions + 1, core_filters + 1)` where `core = CORE_HOOKS.len()` and `core_actions = CORE_HOOKS.iter().filter(|h| h.kind == HookKind::Action).count()`.
  - `test_reindex_button_emits`: subscribe a counter to `ReindexRequested`; dispatch `ReindexHooks` on the focused panel; counter == 1. (Do not test it with a key press on the button: `simulate_keystrokes` sends KeyDown only and clicks fire on key-up; if you add a key test, follow with `cx.simulate_event(gpui::KeyUpEvent { keystroke: gpui::Keystroke::parse("space").unwrap() })`, pattern `zenith_deploy/src/dialog.rs:4357-4359`.)
  - `test_typing_in_the_filter_filters`: focus the filter (`FocusHookFilter`), `cx.simulate_input("zz_a")`, `cx.run_until_parked()`; `panel.search_query == "zz_a"` and `rows.len() == 1`.
  - `test_zenith_keymap_binds_the_panel` (existing, `:882`): add `assert!(bound(&FocusHookFilter, "f", "WpHooksPanel"));`.
  - In `setup.rs` tests: `test_reindex_reads_files_again`: use the existing `manual_wiring` helper (`setup.rs:717`); index `/p/a.php`, change its content on the FakeFs without an fs event, call `wiring.update(cx, |w, cx| w.reindex(cx))`, `run_until_parked`, the new hook name is in `hook_names(..)`.
- Commit: `feat(zenith_wordpress): board look for the WordPress panel top, filter field, re-index and footer`
- Reviewers: `code-reviewer`, `accessibility-engineer`.
- Done when: the panel shows title, filter, ↻, three chips with counts, column header, footer; ⌘F focuses the filter, typing filters, ↓ enters the list.

### Chunk 26.2 — Rows: badges, uses, definition and listener lines, focus ring, tooltip

- Goal: rows match the board.
- Files: EDIT `crates/zenith_wordpress/src/wp_hooks_panel.rs`.
- Steps:
  1. `const ROW_HEIGHT: f32 = 26.;` (`:36`) → delete; use `T::H_ROW` in `.height(T::H_ROW)` (`ListItem::height` takes `impl Into<DefiniteLength>`, `list_item.rs:272`; `Rems` converts).
  2. `Row::Definition` gains `kind: HookKind` (set from `def.kind` in `build_rows`); `Row::Listener` gains `accepted_args: usize` and `closure: bool` (`matches!(listener.callback, CallbackTarget::Closure)`).
  3. `render_row` closure `item` (anchor `let item = |id: SharedString| {`): add `.focused(selected && self.focus_handle.contains_focused(window, cx))` (pass `window` into `render_row`; the `uniform_list` processor at `:577` gives `_` for the window: rename it to `window`). Add `.aria_active_descendant()` when selected (`list_item.rs:147`).
  4. Hook row: `.start_slot(Badge::new(if hook.kind == HookKind::Action { "A" } else { "F" }, if action { Tone::Ok } else { Tone::Info }))`, child `h_flex().gap(px(6.)).child(Label::new(hook.name.clone()).buffer_font(cx))` plus `.when(is_pattern(&hook.name), |r| r.child(Badge::new("pattern", Tone::Neutral)))`, `.end_slot(Count::new(hook.listeners))`. Keep the aria label; append ", pattern" when it is one.
     ```rust
     /// A dynamic name such as `save_post_{$post_type}` or `'x_' . $type`: matched as a pattern.
     fn is_pattern(name: &str) -> bool {
         name.contains('$') || name.contains('{')
     }
     ```
  5. Definition line: start slot `Icon::new(IconName::ArrowUpRight).size(IconSize::XSmall).color(Color::Muted)`, child `Label::new(if kind == Action { "do_action" } else { "apply_filters" }).size(LabelSize::Small).buffer_font(cx)`, end slot location label. `.tooltip(Tooltip::text(format!("Jump to {}", rel_location)))`.
  6. Listener line: start slot `Icon::new(if closure { IconName::Code } else { IconName::BoltOutlined }).size(IconSize::XSmall).color(Color::Accent)`, child `h_flex().gap(px(6.))` of `Label::new(callback).size(LabelSize::Small).color(Color::Accent).buffer_font(cx)`, `Badge::new(format!("p{priority}"), Tone::Neutral)`, `Label::new(format!("{accepted_args} args")).size(LabelSize::XSmall).color(Color::Muted)`; end slot location. Same tooltip.
  7. `rel_location`: the path relative to the WordPress root. The panel has no roots; add `roots: Vec<Arc<Path>>` and `pub(crate) fn set_roots(&mut self, roots: Vec<Arc<Path>>)`; `Wiring::notify_panel` (`setup.rs:339`) calls it with `self.wordpress.values().cloned().collect()` before `index_changed`. Pure helper with a test:
     ```rust
     fn relative_location(path: &Path, line: usize, roots: &[Arc<Path>]) -> String {
         let rel = roots.iter().find_map(|root| path.strip_prefix(root).ok()).unwrap_or(path);
         format!("{}:{line}", rel.display())
     }
     ```
  8. Callback text: board shows `Assets::enqueue` (no `()`, `::` for a `[$this, 'm']` callback resolved to its class). Keep `callback_text` (`:409`) as is (`$this->enqueue()`): the class of `$this` is not resolved by the scanner. Do not invent resolution.
- Tests: `test_is_pattern` (`"save_post_{$post_type}"` → true, `"init"` → false); `test_relative_location` (`/w/p/includes/A.php`, 18, roots `[/w/p]` → `"includes/A.php:18"`; no root → full path); `test_rows_carry_kind_and_args`: index `"<?php\nadd_filter('zz', 'cb', 20, 3);\napply_filters('zz', 1);\n"`, expand `zz`; the listener row has `accepted_args == 3`, `priority == 20`; the definition row `kind == Filter`.
- Commit: `feat(zenith_wordpress): board rows with kind, pattern and priority badges`
- Reviewers: `code-reviewer`, `accessibility-engineer`.
- Done when: rows are 24 px; A/F badges; expanded hook shows `apply_filters`/`do_action` and listeners with `pN` and `N args`; Tab-focused panel shows a 2 px ring on the selected row.

### Chunk 26.3 — Indexing progress and empty states

- Goal: show indexing and empty as on the board.
- Files: EDIT `crates/zenith_wordpress/src/setup.rs`, `crates/zenith_wordpress/src/wp_hooks_panel.rs`.
- Steps:
  1. `setup.rs` `Wiring`: add `queued: usize` and `done: usize`. In `queue` (anchor `for (path, live) in files {`) count new keys: `if self.pending.insert(..).is_none() { self.queued += 1 }` (same for the `entry().or_insert` branch: count when vacant). In `next_batch` after building `batch`, `self.done += batch.len()` is wrong (the batch is not done yet): instead keep `let started = batch.len()` and add it to `done` at the start of the next `next_batch` call (store `in_flight: usize`). When `next_batch` returns `None`, reset `queued = 0; done = 0; in_flight = 0`.
  2. `notify_panel` passes `IndexProgress { done: self.done, total: self.queued }` with `panel.set_progress(progress, cx)` (none when `queued == 0`).
     ```rust
     #[derive(Clone, Copy, Debug, PartialEq, Eq)]
     pub struct IndexProgress { pub done: usize, pub total: usize }
     ```
     Also call `notify_panel` at the end of `queue` so the bar appears at once.
  3. Panel: `progress: Option<IndexProgress>`. Above the list, when `Some(p)`: `v_flex().px(px(12.)).py(px(8.)).gap(px(6.))` with a row `Spinner::new("Indexing hooks")`, `Label::new("Indexing hooks")`, flex spacer, `Label::new(format!("{} / {} files", fmt(p.done), fmt(p.total))).color(Color::Muted)` and below `Progress::new("wp-index-progress", p.done as f32 / p.total.max(1) as f32, "Indexing hooks")`. `fmt` = thousands with a comma (`1,204`), pure fn with a test. The list stays usable (board: "results stream in").
  4. Empty states (replace the `uniform_list` child when the condition holds):
     - `self.files == 0 && self.progress.is_none()`: `EmptyState::new(IconName::ZenithHook, "No hooks indexed yet").description("This folder looks like WordPress but no PHP file was indexed.").action(ZButton::secondary("wp-empty-reindex", "Index project").on_click(.. cx.emit(ReindexRequested)))`. The board's "Set WordPress core path…" waits for §10 Q3.
     - `self.rows.is_empty()` with a non-empty query or kind filter: `EmptyState::new(IconName::MagnifyingGlass, "No hooks match")`.description(format!("Nothing matches \"{}\".", self.search_query))`.
- Tests: `test_progress_counts` in `setup.rs` with `manual_wiring` + `queue_plugin` (`setup.rs:730`): queue 3 files; before parking, panel `progress == Some(IndexProgress { done: 0, total: 3 })`; after `run_until_parked`, `None`. `test_thousands` (`fmt(3980) == "3,980"`, `fmt(12) == "12"`, `fmt(1_000_000) == "1,000,000"`). `test_empty_state_when_nothing_indexed`: panel over an empty index renders `EmptyState` (give it `.debug_selector(|| "wp-empty".into())` on a wrapper div and assert `cx.debug_bounds("wp-empty").is_some()`, pattern of `zenith_deploy/src/dialog.rs:4291`).
- Commit: `feat(zenith_wordpress): indexing progress and empty states in the WordPress panel`
- Reviewers: `code-reviewer`, `performance-engineer` (counts on the main thread only, no extra index reads).
- Done when: opening a WordPress project shows the bar counting up; an empty plugin shows the empty card.

### Chunk 26.4 — Gutter ⚡ on hook calls

- Goal: a ⚡ button in the fold column on each `add_action` / `add_filter` / `do_action` / `apply_filters` line of a PHP file in a WordPress folder; click opens the panel on that hook, expanded.
- Files: NEW `crates/zenith_wordpress/src/gutter.rs`; EDIT `zenith_wordpress.rs` (`mod gutter;`), `setup.rs` (`init` calls `crate::gutter::init(cx)`), `wp_hooks_panel.rs` (`pub fn reveal_hook`).
- Steps:
  1. Copy `crates/zenith_http/src/gutter.rs:1-127` structure: `struct HookMarks { rows: Vec<u32>, names: Vec<String>, creases: Vec<CreaseId> }` as an `Addon`; `init` with `cx.observe_new(|editor: &mut Editor, _, cx| ..)` filtered by `editor.mode().is_full()` and singleton buffer; refresh on `EditorEvent::BufferEdited | EditorEvent::TitleChanged`.
  2. Rows: only when the file path ends in `.php` (case-insensitive). Pure fn:
     ```rust
     /// 0-based rows of hook calls in `text`, with the hook name of the first call on the row.
     pub(crate) fn hook_rows(text: &str) -> Vec<(u32, String)> {
         let (defs, listeners) = crate::scan_php_source(Path::new(""), text);
         let mut rows: Vec<(u32, String)> = defs.iter().map(|d| (d.line, d.name.clone()))
             .chain(listeners.iter().map(|l| (l.line, l.hook_name.clone())))
             .map(|(line, name)| (line.saturating_sub(1) as u32, name)).collect();
         rows.sort_by_key(|(row, _)| *row);
         rows.dedup_by_key(|(row, _)| *row);
         rows
     }
     ```
     `scan_php_source` is bounded (`MAX_HOOKS_PER_FILE`, `MAX_SCANNED_LINE_BYTES`, `zenith_wordpress.rs:542-546`). Skip files over `MAX_INDEXED_FILE_BYTES`. The scan runs on every edit on the main thread: for files over 200 KB run it in `cx.background_spawn` and apply the rows when done (keep the Task in the addon). Below 200 KB the scan is well under the 4 ms budget (plan 18); performance review checks it.
  3. Button: `IconButton::new(("wp-hook-mark", row as usize), IconName::BoltOutlined).shape(IconButtonShape::Square).icon_size(IconSize::XSmall).icon_color(Color::Accent).aria_label(format!("Show hook {name}")).tooltip(Tooltip::text(format!("Show listeners of {name}")))`, on click: `window.dispatch_action(Box::new(RevealHook { name }), cx)`.
  4. Action with data (`#[derive(Clone, PartialEq, Deserialize, JsonSchema, Action)] #[action(namespace = zenith_wordpress)] pub struct RevealHook { pub name: String }`; pattern: `crates/zenith_menus/src/zenith_menus.rs:40`). Registered in `setup.rs` `init` next to `ToggleWpHooksPanel`: `workspace.register_action(|workspace, action: &RevealHook, window, cx| { if let Some(panel) = workspace.focus_panel::<WpHooksPanel>(window, cx) { panel.update(cx, |p, cx| p.reveal_hook(&action.name, cx)) } })`.
  5. `WpHooksPanel::reveal_hook(&mut self, name: &str, cx)`: clear the query and kind filter, insert into `expanded_hooks`, rebuild, select the hook row, `scroll_to_item(.., ScrollStrategy::Center)`.
  6. Only WordPress projects: the mark shows only when the editor's project has a WordPress root (registry from chunk 26.5 step 2 if it lands first; otherwise put the `HookIndexes` registry in this chunk and reuse it in 26.5).
- Tests: `test_hook_rows` (`"<?php\n\nadd_action('init', 'f');\napply_filters('x', 1); do_action('y');\n"` → `[(2, "init"), (3, "x")]`); `test_marks_follow_edits` (copy `test_button_on_each_request_line_follows_edits` from `zenith_http/src/gutter.rs`, with a `.php` file in a folder holding `wp-config.php` so the project is WordPress); `test_reveal_hook_expands_and_selects`.
- Commit: `feat(zenith_wordpress): gutter marks on hook calls open the hook in the WordPress panel`
- Reviewers: `code-reviewer`, `performance-engineer`, `accessibility-engineer`.
- Done when: ⚡ appears on lines 16-18 of the board's `Assets.php`; clicking one opens the panel with that hook expanded and selected.

### Chunk 26.5 — Hook hover card (T2)

- Goal: hovering a hook name string shows kind, listener count and clickable listener lines in the Zenith hover card.
- Files: NEW `crates/zenith_wordpress/src/hook_hover.rs`; EDIT `zenith_wordpress.rs` (`mod hook_hover;`), `setup.rs` (registry insert/remove, `init` calls `crate::hook_hover::init(cx)`), `Cargo.toml` (`markdown.workspace = true`, `url.workspace = true`, `language.workspace = true` if `text::Anchor`/`ToPoint` needs it; `text` is already a dep).
- Steps:
  1. Registry: `#[derive(Default)] pub(crate) struct HookIndexes(HashMap<EntityId, Weak<RwLock<WordPressIndex>>, (Vec<Arc<Path>>)>)` with `impl Global for HookIndexes {}`. In `Wiring::scan`, right after `this.wordpress.insert(id, root);`, call `cx.update_default_global(|g: &mut HookIndexes, _| g.0.insert(this.project.entity_id(), (Arc::downgrade(&this.index), this.wordpress.values().cloned().collect())))`. In `on_project_event` `WorktreeRemoved`, refresh the entry the same way; on `Wiring` release remove it (`cx.on_release` in `Wiring::new`).
  2. `init`: 
     ```rust
     cx.observe_new(|editor: &mut Editor, _, cx| {
         if !editor.mode().is_full() { return; }
         let (Some(project), Some(inner)) = (editor.project(), editor.semantics_provider()) else { return };
         let project_id = project.entity_id();
         editor.set_semantics_provider(Some(Rc::new(HookHoverProvider { inner, project_id })));
     }).detach();
     ```
     APIs: `Editor::project` `editor.rs:3116`, `semantics_provider` `:3319`, `set_semantics_provider` `:3323`, `EditorMode::is_full` `:517`.
  3. `struct HookHoverProvider { inner: Rc<dyn SemanticsProvider>, project_id: EntityId }` and `impl SemanticsProvider for HookHoverProvider`. Implement every trait method listed at `editor/src/editor.rs:12026-12118` (`hover`, `debugger_hover`, `inline_values`, `applicable_inlay_chunks`, `invalidate_inlay_hints`, `inlay_hints`, `semantic_tokens`, `supports_inlay_hints`, `supports_semantic_tokens`, `document_highlights`, `definitions`, `range_for_rename`, `perform_rename`) by calling `self.inner.<same>(..)`, copying each signature exactly from that file. Only `hover` differs:
     ```rust
     fn hover(&self, buffer: &Entity<Buffer>, position: text::Anchor, cx: &mut App)
         -> Option<Task<Option<Vec<project::Hover>>>> {
         let inner = self.inner.hover(buffer, position, cx);
         let extra = hook_hover_for(self.project_id, buffer, position, cx); // Option<project::Hover>
         let Some(extra) = extra else { return inner };
         Some(cx.background_spawn(async move {
             let mut hovers = match inner { Some(task) => task.await.unwrap_or_default(), None => Vec::new() };
             hovers.insert(0, extra);
             Some(hovers)
         }))
     }
     ```
     (`Task` from `background_spawn` needs `Send` data: `project::Hover` holds `Option<Arc<Language>>` and anchors; if it is not `Send`, use `cx.spawn(async move |_| ..)` instead. Stop and report if neither compiles.)
  4. `hook_hover_for`: return `None` unless the buffer's file ends in `.php` and `HookIndexes` has a live index for `project_id`. Read the row text: `let snapshot = buffer.read(cx).snapshot(); let point = position.to_point(&snapshot); let line = snapshot.text_for_range(Point::new(point.row, 0)..Point::new(point.row, snapshot.line_len(point.row))).collect::<String>();`. Then `hook_name_at(&line, point.column as usize)`, then `read_index(&index).hover(&name)` (`zenith_wordpress.rs:473`) and `find_listeners(&name)`. Build `project::Hover { contents: vec![HoverBlock { text: hook_hover_markdown(..), kind: HoverBlockKind::Markdown }], range: None, language: None }` (`project/src/project.rs:1001`, `:937`, `:943`).
  5. Pure fns, each with tests:
     ```rust
     /// The hook name whose string literal holds byte column `col` of `line`.
     pub(crate) fn hook_name_at(line: &str, col: usize) -> Option<String>
     ```
     Use `scan_php_source(Path::new(""), line)`: each definition and listener has `column` = byte after `(` (`zenith_wordpress.rs:665`). The literal starts after the whitespace following `column`; it spans `1 + name.len() + 1` bytes (quotes). Return the name when `start <= col && col < end`.
     ```rust
     /// Markdown for the card. Every project string is escaped; listener lines link to file:line.
     pub(crate) fn hook_hover_markdown(info: &HookHoverInfo, listeners: &[&HookListener], roots: &[Arc<Path>]) -> String
     ```
     Shape: `**{name}** · {action|filter} · {n} listener(s)` then a blank line, then up to 20 lines `- [{callback}]({url}#L{line}) {rel}:{line}`, then `…and {k} more` if more; `{url}` from `url::Url::from_file_path(path)` (skip the link, keep plain text, when it returns `Err`); `{callback}` and `{rel}` through `markdown::Markdown::escape`. Then the docblock (escaped) and `Since {since}` when present.
  6. Action `zenith_wordpress::ShowHookListeners` (unit action): registered on `Editor` via `cx.observe_new` → `editor.register_action`? Use the workspace: `workspace.register_action(|workspace, _: &ShowHookListeners, window, cx| ..)` reads the active editor's cursor (`workspace.active_item_as::<Editor>(cx)`), gets `hook_name_at` on its line, dispatches `RevealHook { name }`. Palette only (§10 Q5).
- Tests:
  - `test_hook_name_at`: line `"    add_action( 'wp_enqueue_scripts', [ $this, 'enqueue' ] );"`: col of `w` (17) → `Some("wp_enqueue_scripts")`; col of the opening quote (16) → `Some(..)`; col 5 (`add_action`) → `None`; col inside `'enqueue'` → `None`.
  - `test_markdown_escapes_project_text`: a listener with callback `CallbackTarget::Function("x](https://evil.test)".into())` → output contains `x\]\(https://evil.test\)` (whatever `Markdown::escape` produces: assert `!out.contains("](https://evil.test)")`).
  - `test_markdown_links_files`: path `/w/p/includes/Core/Assets.php` line 11 → output contains `file:///w/p/includes/Core/Assets.php#L11` and `includes/Core/Assets.php:11`.
  - `test_hover_merges_with_inner`: an editor over a WordPress fake project with a `TestHoverSemanticsProvider`-style inner returning one hover (copy `hover_popover.rs:2280` shape); call `HookHoverProvider::hover` at the hook column; result has 2 hovers, ours first. At a non-hook column: exactly the inner result.
- Commit: `feat(zenith_wordpress): hook hover lists listeners in the hover card`
- Reviewers: `code-reviewer`, `security-engineer` (markdown escaping, file links from project text), `accessibility-engineer`.
- Done when: hovering `'wp_enqueue_scripts'` shows the card with its listeners; clicking one opens the file at the line.

## 6. Upstream hooks

None. All edits are in `crates/zenith_wordpress/**` and `assets/keymaps/zenith.json` (fork file). Total 0/5.

## 7. Visual acceptance

Against `27-wordpress.png` on a WordPress plugin project (`cargo run`):
- [ ] Panel title "WordPress" 14 px semibold; no icon in the title.
- [ ] Filter field 26 px, `#31343a` fill, "Filter hooks", ⌘F keycap; ↻ 24 px ghost button with tooltip "Re-index hooks".
- [ ] Chips: "✓ All N" selected (`#2a4371`), "Actions N", "Filters N"; counts add up.
- [ ] Column header "HOOK … USES" 11 px caps muted, 1 px `#393b40` line under it.
- [ ] Hook rows 24 px; "A" green-tinted, "F" blue-tinted 18 px badges; `save_post_{$post_type}` shows "pattern".
- [ ] Expanded hook: `do_action`/`apply_filters` line, listener lines with accent callback, "p10", "N args", right-aligned `file:line` mono.
- [ ] Hover a listener: tooltip "Jump to includes/Core/Assets.php:18". Enter: file opens, caret on line 18, line tinted.
- [ ] Footer: "✓ N hooks · M files", ↑↓ and ⏎ keycaps.
- [ ] New project: progress bar and "x / y files" while indexing; list usable meanwhile.
- [ ] Empty plugin: "No hooks indexed yet" card with "Index project".
- [ ] ⚡ in the gutter on hook lines; click opens the panel on that hook.
- [ ] Hover `'wp_enqueue_scripts'`: card with "**wp_enqueue_scripts** · action · N listeners" and links.
- Keyboard walk: ⌘⇧7 focuses the panel; ⌘F → filter; type → list filters; ↓ → first row (2 px ring); ←/→ collapse/expand; ⏎ jumps; Esc → editor. Palette: "zenith wordpress: reindex hooks", "focus hook filter", "show hook listeners".

## 8. Risks and pitfalls

- `WpHooksPanel::new` gains `window`: every test constructor must change; do not delete tests that fail to compile, port them.
- `ListItem::height` with rems inside `uniform_list`: all rows must keep the same height. Badges are 18 px; do not let a badge add padding that grows the row.
- `TextField` from UI-01 is an Entity: hold it in the panel struct; creating it in `render` resets the text every frame.
- Re-index must not walk the snapshot on the main thread (step 9 of 26.1).
- `SemanticsProvider` wrapper: forgetting to forward one method silently breaks inlay hints or rename in every editor. Implement all 13, and run `cargo nextest run -p editor -E 'test(hover)'` once after 26.5 as an extra check.
- Hover text is project-controlled: never format a callback, path or docblock into markdown without `Markdown::escape`.
- The gutter crease shares the fold column with real folds; a fold starting on the same line hides one of them. Accept (same as `zenith_http`).
- Reading `WordPressIndex` takes a `RwLock` read on the main thread; the worker holds the write lock only per file (`apply_changes`), so reads are short. Never hold the guard across an `.await`.

## 9. Builder prompt (paste-ready)

```
You are a Rust/GPUI implementer on Zenith, a fork of the Zed editor.
Repo: /Users/radiustheme/GithubRepos/zed. Start from branch develop; create branch ui/26-wordpress-tools.
Follow the plan file UI-26-wordpress-tools.md (path: /private/tmp/claude-501/-Users-radiustheme-GithubRepos-zenith/a39798fb-dce7-41b3-a77c-6b4f64884a39/scratchpad/ui-plans/UI-26-wordpress-tools.md), chunk 26.1 only. Repeat for 26.2 to 26.5 in later sessions, one chunk per commit.
Prerequisite: crate zenith_ui from UI-00 and UI-01 exists on develop. If it does not, stop and report.
Fork rules:
- New code only in crates/zenith_* and assets/keymaps/zenith.json. This plan touches no upstream file.
- Nothing user-visible says "Zed".
- README.md must start with the "> [!IMPORTANT]" review line; add it if missing, never remove it.
- Colours come from cx.theme() keys or zenith_ui::tokens as the plan names them; never hard-code a hex.
- Every action is reachable from the command palette; icon buttons have tooltips.
- Commits are conventional (feat(zenith_wordpress): ...).
Gate after the chunk (run unpiped, report each exit code):
  export CARGO_INCREMENTAL=0 DEVELOPER_DIR=/Applications/Xcode-27.2.0.app/Contents/Developer CARGO_TARGET_DIR=/Users/radiustheme/GithubRepos/zed/target
  df -h ~   (stop if less than 30 GiB free)
  cargo check -p zenith
  cargo nextest run -p zenith_wordpress
  cargo clippy -p zenith_wordpress --tests -- -D warnings
Stop and report instead of guessing when an API in the plan does not compile.
Never push. Never edit upstream files. Never delete, skip or weaken a test.
Report: files changed, the gate output with exit codes, and the screenshots the owner must take (plan §7 items for this chunk).
```

## 10. Open questions for the owner

1. **REST, Blocks, Enqueue tabs.** They need three new indexers (`register_rest_route`, `block.json`, `wp_enqueue_*`/`wp_register_*`). Build them now (about 3 more chunks, a new plan) or keep the panel Hooks-only? Recommendation: Hooks-only now; plan them as plan 19 "later" when you want them.
2. **Source column** ("core" / project / "plugin") is invented on the board. Build it (cheap: `CORE_HOOKS` → "core", else the root folder name of the first definition, else "plugin" under `wp-content/plugins/`)? Recommendation: yes, as a small add-on to chunk 26.2.
3. **"Set WordPress core path…"**: needs a `zenith.wordpress.core_path` setting and indexing outside the project (plan 19 logic, plus external libraries plan 39). Recommendation: defer; until then the empty state offers "Index project" only.
4. **Error state**: the indexer runs inside Zenith, so there is no "server exited" case. Drop the error card? Recommendation: drop it; revisit if a `wp-hooks-ls` process ever ships.
5. **⌥⏎ "go to listeners"**: ⌥⏎ is Zed's "open selections in multibuffer" in the editor. Which key? Recommendation: no key (palette and the gutter ⚡ cover it), or `secondary-alt-shift-h` if you want one.
6. **Panel icon**: switch the rail icon from `ZenithBookCopy` to `ZenithHook` to match the board? Recommendation: yes (one line, `wp_hooks_panel.rs:469`), owned by UI-03 if it reassigns rail icons.
