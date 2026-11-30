# UI-24 — Live templates and postfix completion

| | |
|---|---|
| Boards | v3 `g3-php/25-live-templates-and-postfix.html` + `.png` |
| Feature plan | project-docs/plan/26-live-templates-postfix.md (M1 postfix engine and M2 surround/live templates built, fork-side; M3 "custom templates" missing) |
| Depends on | UI-00 (tokens `STOP_BG`, `STOP_LINE`), UI-01 (`KeyCap`), UI-25 chunk 25.2 (`AnchoredMenu`, `cursor_menu_position`) for 24.4 |
| Tier | T1. Chunk 24.1 parses user JSON from `~/.config/zenith/live-templates` (untrusted file input) → T2 for that chunk: Opus review + `security-engineer`. |
| Size | L, 6 chunks, about 17 builder-hours |
| Upstream lines | 1 (`HighlightKey::ZenithTabstop` variant, `crates/editor/src/display_map.rs`, same shape as `ZenithEnv`/`ZenithTodo` at `:187-188`) |
| Crates | `zenith_postfix`; `crates/editor` (1 line); `assets/keymaps/zenith.json` unchanged |

Verified against `~/GithubRepos/zed`, branch `develop` @ `e18075c028`.

## 1. Target (what the board shows)

- **Section 1, completion popup** (typing `fore` at statement start in PHP): the editor's normal completion menu (`.cl` 520 wide, rows 26 high, radius `--r-popover`) lists live templates first, then language-server items. Row = kind glyph box (20×20, radius `--r-key`, mono 11 bold; T = template on `--tab-active`, P/"." = postfix on `--ok-bg`, ƒ/M on `--bg-hint`) + mono label with the typed prefix bold in `--accent-text` + small detail (`--text-2`, 12) + right tag (11, `--text-3`: "Live template", "Postfix", "Postfix · TS", "function", "method"). Footer `.cf` 26 high: "↩ insert ⇥ replace ⌃Space docs" + "6 items".
- **Docs aside** (`.cd` 340 wide, padding 12 14): title "foreach" + pill "Live template"; text "Iterate over an array or collection. Tab stops are filled in order."; code block (bg editor, mono 12/20) with the body; footer "user template: ~/.config/zenith/live-templates".
- **Section 2, postfix**:
  - A `$orders.n` → `.notnull`, `.null`, `.not` (Postfix) mixed with real items (`now`, `number_format`, `nl2br`). Only keys matching the typed prefix show.
  - B TypeScript `fetchOrders().a` → `.await` "await fetchOrders()", `.const` "const … = fetchOrders()" tagged "Postfix · TS".
  - C After `.foreach`: `foreach ($orders as $order) {` with `$order` as a selected stop; HUD pill "Replaced $orders.foreach ⌘Z restores the typed text"; one undo step.
  - D Inside a string `'.n'`: nothing offered; pill "Inside a string: no postfix, no live template".
- **Section 3, tab stops**:
  - E Expanded `fore`: `$items` active (fill `--stop-bg` + 1.5 px solid accent ring), `$item` pending (1 px dashed `--stop-line`, fill accent 10 %); `$END$` pending as a dashed caret box. HUD "Tab stop 1 of 3 · ⇥ next · ⇧⇥ back · Esc finish".
  - F Stop 2: finished stop 1 solid green outline; HUD "Tab stop 2 of 3 · name guessed from $orders: $order".
  - G Last stop `$END$`: decorations gone.
  - H Surround With: selection stays highlighted; menu (`.menu2` 300 wide, padding 4, rows 28, radius 6) titled "Surround with" + "⌥⌘T"; rows `t try / catch — catch \Throwable $e`, `i if — if (…) { }`, `f foreach — foreach (…)`, `w while — while (…)`, `f function — function () { }`.
- Board assumptions (its NOTES block): HUD pill is assumed (no hint by default); kind glyph + right label; `foreachk`/`forelse` are example user templates; postfix in PHP only when the text after the dot starts a known key; ⌥⌘T is a placeholder.

## 2. Today (verified in code)

| Element | Status | Where | Gap |
|---|---|---|---|
| Postfix engine PHP + JS/TS, singular deduction | BUILT | `crates/zenith_postfix/src/zenith_postfix.rs:62` `get_available_postfix_templates`, `:187` `deduce_singular`, `:218` `extract_expression_and_trigger`, `:306` `expand_postfix`; tests `:592-650` | none |
| Postfix by action `secondary-alt-shift-x` | BUILT | `editor_actions.rs:31-35` `expand_at_cursor` `:111`; keymap `assets/keymaps/zenith.json:244` | Not in the completion popup. |
| Live templates (built-in PHP 5, JS 5) with tab stops via `insert_snippet` | BUILT | `live_templates.rs:15-68`; `template_to_snippet` `zenith_postfix.rs:546`; `expand_template` `editor_actions.rs:265-295` | Not in the completion popup. |
| Live template list by action `secondary-alt-shift-j` | BUILT | `editor_actions.rs:62-99` (`ChoicePicker`) | Keep. |
| User templates `~/.config/zenith/live-templates` | MISSING | plan 26 "Template storage" | Board aside names it. |
| Completion popup items | MISSING | wrapping provider pattern exists: `crates/zenith_php_tools/src/string_completions.rs:48-66` (`editor.zenith_completion_provider()` `crates/editor/src/completions.rs:1609`) | New provider. |
| Docs aside, right tag | BUILT upstream | `CompletionDocumentation::SingleLineAndMultiLinePlainText` → right label `crates/editor/src/code_context_menus.rs:1095-1112`, aside `:1256-1259` | Use it. |
| Kind glyph | PARTIAL upstream | letter column only when setting `completion_menu_item_kind` is `"symbol"` (`assets/settings/default.json:434` = `"off"`); letters plain text, `SNIPPET` → "s" (`code_context_menus.rs:1749`) | Board's boxed T/P glyphs need an upstream render change (Q2). |
| Menu footer "↩ insert ⇥ replace … 6 items" | MISSING upstream | `code_context_menus.rs` has no footer | Upstream render change: OUT (Q3). |
| Tab stop decorations | MISSING | upstream tracks stops in private `snippet_stack` (`editor.rs:1006`); key contexts `in_snippet`, `has_next_tabstop` (`editor.rs:2829-2838`) | Fork tracker + background highlight. |
| Tab stop HUD | MISSING | — | Status-bar item (D5). |
| Surround With | PARTIAL | `editor_actions.rs:36-61` centred `ChoicePicker` with labels only | Anchored menu with mnemonics and previews. |
| Undo one step after postfix | BUILT (untested) | `replace_with_cursor` `editor_actions.rs:156` one `edit` | Add a test. |
| "Inside a string" notice | MISSING | — | Toast when an action is refused. |

## 3. Decisions

- **D1. Popup items come from a fork-side wrapping `CompletionProvider`, not a language server.** Plan 26 picked an LS (option A), but M1/M2 were built fork-side and the wrap pattern is proven (`string_completions.rs`). The provider reuses the existing engine. Rejected now: `zenith-snippets-ls` (weeks, duplicates the engine). Q1 asks the owner to confirm the plan 26 change.
- **D2. Items are snippet completions shaped like upstream's own** (`crates/editor/src/completions.rs:1413-1450`): `CompletionSource::Lsp { server_id: LanguageServerId(usize::MAX), resolved: true, lsp_completion: CompletionItem { kind: SNIPPET, insert_text_format: SNIPPET, text_edit, sort_text } }`. That makes upstream insert them with tab stops and skip resolve.
- **D3. When items appear.** Live templates: the word before the cursor is a prefix of an abbreviation, the word starts the statement (only whitespace before it on the line, or after `{`/`;`), and the scope is not string or comment. Postfix: `extract_expression_and_trigger` finds `expr.partial`, `partial` is a prefix of a known key (PHP rule from the board and plan 26 risk), scope not string or comment. Scope test: `snapshot.language_scope_at(offset).and_then(|s| s.override_name())` is `Some("string")` or `Some("comment")` (pattern `crates/editor/src/editor.rs:5911`).
- **D4. Tab stop decorations through a fork tracker.** Upstream's snippet state is private. The fork knows the stops for snippets it inserts (it parsed them: `snippet::Snippet { tabstops }`, `crates/snippet/src/snippet.rs:6-15`). A `TabstopTracker` (per editor, entity map) stores anchor ranges, highlights them with `Editor::highlight_background` (`editor.rs:9613`) under a new `HighlightKey::ZenithTabstop(usize)` (1 upstream line), and follows the cursor (`EditorEvent::SelectionsChanged`) to know the active stop. Background highlights are fills only: pending = `T::STOP_BG` at half alpha, active = `T::STOP_BG` (and the selection itself), finished = nothing. Dashed and green outlines are not possible without upstream render changes (Q4).
- **D5. HUD = status-bar item**, not an in-editor pill: "Tab stop 1 of 3 · ⇥ next · ⇧⇥ back · Esc finish" while a tracked snippet is active. An overlay inside the editor needs an upstream hook. The board marks the HUD as an assumption.
- **D6. Surround With = anchored `ui::ContextMenu` at the selection end**, shown with `zenith_ui::AnchoredMenu` and positioned by `zenith_refactor::cursor_menu_position` (both from UI-25 chunk 25.2, shared with Refactor This). Rows have a mnemonic key (letter) and a muted preview.
- **D7. User templates** load from `paths::config_dir().join("live-templates")`: every `*.json` file, an array of `{ "abbreviation", "description", "body", "languages": ["php"|"js"|"ts"] }`. Limits: file ≤ 256 KiB, ≤ 500 templates per file, abbreviation `[A-Za-z_][A-Za-z0-9_]{0,31}`; bad files are logged and skipped. User templates with an existing abbreviation replace the built-in. Loaded once at init and again when the folder changes (`fs.watch`), never per keystroke.
- **D8. Not built here:** guessing a later stop's default from an earlier stop ("name guessed from $orders", board F) needs mid-snippet evaluation (Q5); the "Replaced $orders.foreach" pill (Q6).

## 4. Design → code mapping

| Board element | GPUI / editor building block | Theme key / token | Notes |
|---|---|---|---|
| Popup row label | `CodeLabel { text: "fore  foreach ($ITER$ as …)", filter_range: 0..abbr.len(), runs: vec![] }` | upstream menu | label text is abbreviation, two spaces, body on one line, cut at 60 chars with "…" |
| Right tag | `CompletionDocumentation::SingleLineAndMultiLinePlainText { single_line: "Live template" \| "Postfix" \| "Postfix · TS", plain_text: Some(aside) }` | `Color::Muted` (upstream) | |
| Aside text | `plain_text`: description, blank line, body, blank line, source line ("built-in" or "user template: ~/.config/zenith/live-templates/<file>") | upstream popover | |
| Order | `sort_text`: live templates `"0"`, postfix `"1"` | | upstream `snippet_sort_order: "inline"` (`default.json:367`) |
| Tab stop fill | `highlight_background(HighlightKey::ZenithTabstop(0), ranges, \|ix, _\| ...)` | active `T::rgba(T::STOP_BG)`, pending `T::rgba(T::STOP_BG).opacity(0.5)` | |
| HUD | `StatusItemView` with `Label` `LabelSize::Small` | `Color::Muted`; numbers `Color::Default` | |
| Surround menu | `ui::ContextMenu::build` with `.header("Surround with")` and `custom_entry` rows | `c.elevated_surface_background` (upstream menu) | width `px(300.)` |
| Menu row | `h_flex().h(px(28.)).gap(px(8.))`: `KeyCap::new("t")` (UI-01), `Label` 13, preview `Label` buffer font `T::FS_SMALL` `Color::Muted` `ml_auto` | UI-01 `KeyCap` | |
| "Inside a string" | `workspace::Toast::new(NotificationId::unique::<PostfixRefused>(), "Inside a string: no postfix, no live template").autohide()` (`crates/workspace/src/workspace.rs:743,761`), shown with `workspace.show_toast` (`notifications.rs:163`) | upstream toast | |

## 5. Build chunks

Gate preamble for every chunk:
```
export CARGO_INCREMENTAL=0 DEVELOPER_DIR=/Applications/Xcode-27.2.0.app/Contents/Developer CARGO_TARGET_DIR=/Users/radiustheme/GithubRepos/zed/target
df -h ~          # stop if less than 30 GiB free
```

### Chunk 24.1 — User live templates (file input boundary)

- Goal: D7. Files: EDIT `crates/zenith_postfix/src/live_templates.rs`, `zenith_postfix.rs` (re-exports), `Cargo.toml` (add `fs.workspace = true`, `paths.workspace = true`, `futures.workspace = true`).
- Steps:
  1. Change `LiveTemplate` (`live_templates.rs:8-12`) fields to `Cow<'static, str>` and add `pub source: TemplateSource` (`enum TemplateSource { BuiltIn, User(PathBuf) }`). Built-in consts use `Cow::Borrowed("...")` and `TemplateSource::BuiltIn` (both are `const`-constructible). Callers: `editor_actions.rs:71-99` and `:265-295` read `t.abbreviation`, `t.description`, `template.body`: change each to `&*t.abbreviation`, `&*t.description`, `&*template.body`.
  2. Add the parser:
     ```rust
     pub const USER_FILE_MAX: u64 = 256 * 1024;
     pub const USER_TEMPLATES_MAX: usize = 500;
     /// Templates from one user JSON file for `lang`; entries with a bad abbreviation,
     /// an empty body or an unknown language are skipped.
     pub fn parse_user_file(text: &str, path: &Path, lang: LanguageKind) -> anyhow::Result<Vec<LiveTemplate>>
     fn is_abbreviation(s: &str) -> bool // [A-Za-z_][A-Za-z0-9_]{0,31}
     ```
     Language match: `"php"` ↔ `lang.is_php()`; `"js"`/`"ts"` ↔ `lang.is_js_or_ts()` (`zenith_postfix.rs:38-46`). Take at most `USER_TEMPLATES_MAX` entries. Also reject a body that `Snippet::parse(&template_to_snippet(body, &LiveTemplateContext::default()))` refuses.
  3. Add a global store: `pub struct UserTemplates(Vec<(PathBuf, String)>)` (`impl gpui::Global`) holding raw file texts; `pub fn load_user_templates(fs: Arc<dyn Fs>, cx: &mut App)` spawns: list `paths::config_dir().join("live-templates")` with `fs.read_dir`, keep `*.json`, skip files whose `fs.metadata(..).len > USER_FILE_MAX`, `fs.load` each, then `cx.update(|cx| cx.set_global(UserTemplates(..)))`. Watch with `fs.watch(&dir, Duration::from_millis(500))` and reload on each event batch. Call it from `init` (`editor_actions.rs:29`) with `<dyn Fs>::global(cx)` (as `crates/zenith_welcome/src/customize.rs:96`).
  4. `pub fn templates_for(lang: LanguageKind, cx: &App) -> Vec<LiveTemplate>`: built-ins (`live_templates(lang)`, cloned), then each user file's `parse_user_file` (log and skip errors with `log::warn!` naming the file), a user template replacing a built-in with the same abbreviation. Make the `LiveTemplates` action (`editor_actions.rs:62`) use `templates_for`.
- Tests (`live_templates.rs` `#[cfg(test)]`):
  - `test_parse_user_file_keeps_valid_entries`: text `[{"abbreviation":"foreachk","description":"foreach with key","body":"foreach ($$$ITER$ as $$$KEY$ => $$$ITEM$) {\n    $END$\n}","languages":["php"]},{"abbreviation":"9bad","description":"x","body":"x","languages":["php"]},{"abbreviation":"clg2","description":"log","body":"console.log($END$);","languages":["js"]}]` with `LanguageKind` PHP → abbreviations `["foreachk"]`; with JS → `["clg2"]`.
  - `test_parse_user_file_rejects_non_array`: `{"abbreviation":"x"}` → `Err`.
  - `test_user_file_count_is_capped`: 501 valid entries → 500 templates.
  - `test_user_template_replaces_builtin`: `templates_for` with a `UserTemplates` global holding `fore` (body `"X$END$"`) → exactly one `fore`, body `"X$END$"`, source `User(..)`.
  - `test_oversized_file_is_skipped` (`#[gpui::test]`, FakeFs with a 300 KiB file and a valid small one in the folder, `paths::config_dir()` path as in `crates/zenith_templates` tests) → only the small file's template loads.
- Gate: `cargo check -p zenith` ; `cargo nextest run -p zenith_postfix` ; `cargo clippy -p zenith_postfix --tests -- -D warnings`
- Commit: `feat(zenith_postfix): user live templates from the config folder`
- Reviewers: `code-reviewer` (Opus), `security-engineer`.

### Chunk 24.2 — Live templates and postfix in the completion popup

- Goal: board sections 1 and 2 A, B, D. Files: NEW `crates/zenith_postfix/src/completions.rs`; EDIT `zenith_postfix.rs` (`mod completions;`), `editor_actions.rs` (`init` registers it), `Cargo.toml` (add `project.workspace = true`, `lsp.workspace = true`, `fuzzy.workspace = true`, `anyhow.workspace = true`).
- Steps:
  1. In `init`: `cx.observe_new(|editor: &mut Editor, _, _| { if !editor.mode().is_full() { return; } let Some(inner) = editor.zenith_completion_provider() else { return; }; editor.set_completion_provider(Some(Rc::new(TemplateCompletionProvider { inner }))); }).detach();` (copy `string_completions.rs:48-66`, without the project filter).
  2. `impl CompletionProvider for TemplateCompletionProvider`: `completions` calls `inner.completions(..)` first, then `fn extra(&self, buffer, position, cx) -> Option<CompletionResponse>`, and merges as `string_completions.rs:140-160` does (inner failure still shows ours). `resolve_completions`, `apply_additional_edits_for_completion` forward to `inner` (`:163-189`). `is_completion_trigger`: `inner.is_completion_trigger(..) || (text == "." && lang.is_some())`.
  3. `extra`: language from the buffer file (`LanguageKind::from_path`, as `buffer_language` `editor_actions.rs:105`); line prefix = text from line start to cursor (cap 1024 chars like `MAX_LINE_CHARS`); scope check D3; then
     - `pub(crate) fn template_matches(prefix_line: &str, templates: &[LiveTemplate]) -> Vec<(usize /*word start byte*/, &LiveTemplate)>`: the trailing word (`[A-Za-z0-9_]+`), non-empty, the text before it trimmed ends with nothing, `{`, `;` or `}`; templates whose abbreviation starts with the word.
     - `pub(crate) fn postfix_matches(prefix_line: &str, lang: LanguageKind) -> Vec<(usize /*expr start byte*/, PostfixResult)>`: `extract_expression_and_trigger` → `(expr, partial)`; for each key in `get_available_postfix_templates(lang)` that starts with `partial` (`partial` may be empty in JS/TS, not in PHP), `expand_postfix(&format!("{expr_line}{key}"), lang)` where `expr_line` is the prefix without `partial`.
     Build `Completion`s per D2 and §4: replace range = word start (templates) or expression start (postfix) .. cursor; `new_text` = `template_to_snippet(body, &template_context(buffer, cursor))` for templates (`template_context` `editor_actions.rs:297`, make `pub(crate)`), and for postfix the replacement with `$0` inserted at `cursor_offset` after escaping with `push_snippet_literal` (`zenith_postfix.rs:533`, make `pub(crate)`). `insert_text_mode: None`, `confirm: Some(..)` from 24.3 (`None` in this chunk). Postfix right tag: `"Postfix"` in PHP, `"Postfix · TS"` in JS/TS.
  4. `CompletionResponse { completions, display_options: CompletionDisplayOptions::default(), is_incomplete: true }`.
- Tests (`completions.rs`; pure ones are `#[test]`):
  - `test_template_matches_at_statement_start`: `"        fore"` with PHP templates → abbreviations `["fore"]`; `"$x = fore"` → empty; `"{ fore"` → `["fore"]`.
  - `test_postfix_matches_only_known_key_prefixes_in_php`: `"        $orders.n"` → keys `["notnull","null","not"]` in the order of `get_available_postfix_templates`; `"$label = 'Order #' . $order->id . '.n"` → handled by the scope check, so the pure function still returns items here: assert the editor test below instead; `"$a.zz"` → empty; `"$a."` (empty partial) → empty in PHP.
  - `test_postfix_matches_in_ts_after_a_call`: `"  const res = fetchOrders().a"` with TS → keys `["await"]`; replacement of the `await` item == `"await fetchOrders()"`.
  - `test_completions_in_an_editor` (`#[gpui::test]`, copy `route_completions_at` from `crates/zenith_laravel/src/setup.rs:1067-1089`, filter `CompletionSource::Lsp { server_id: LanguageServerId(usize::MAX), .. }` instead of `Custom`): PHP buffer `"<?php\nfunction f() {\n    fore\n}\n"` at the end of `fore` → labels start with `"fore"`; PHP buffer `"<?php\n$l = 'a.n';\n"` at the offset after `.n` → empty.
- Gate: as 24.1.
- Commit: `feat(zenith_postfix): live templates and postfix items in the completion menu`
- Reviewers: `code-reviewer`, `performance-engineer` (runs on every completion request; must stay well under 1 ms for a 1024-char line).

### Chunk 24.3 — Tab stop tracker, highlights and status item (1 upstream line)

- Goal: D4, D5. Files: EDIT `crates/editor/src/display_map.rs` (one line), NEW `crates/zenith_postfix/src/tabstops.rs`, EDIT `editor_actions.rs`, `completions.rs`.
- Steps:
  1. Upstream line: add `ZenithTabstop(usize),` after `ZenithTodo(usize),` (`display_map.rs:188`).
  2. `tabstops.rs`:
     ```rust
     pub struct TabstopTracker { stops: Vec<Range<Anchor>>, active: usize, _sub: Subscription }
     /// Starts tracking `snippet`'s stops inserted at `start` (multi-buffer offset); replaces any older tracking.
     pub fn track(editor: &Entity<Editor>, start: MultiBufferOffset, snippet: &Snippet, window: &mut Window, cx: &mut App)
     pub fn status(editor: &Entity<Editor>, cx: &App) -> Option<(usize /*1-based active*/, usize /*total*/)>
     ```
     Storage: a global `TabstopTrackers(HashMap<EntityId, TabstopTracker>)`. Stop ranges = first range of each `TabStop` shifted by `start` (`$0` is the last stop as in the snippet parser). `_sub = cx.subscribe_in(editor, window, |..., event: &EditorEvent, ..| ...)`: on `SelectionsChanged`, set `active` to the stop containing the newest selection head; if none contains it, or the active stop is the last one, drop the tracker and `clear_background_highlights(HighlightKey::ZenithTabstop(0), cx)`. On `Edited` re-highlight (anchors move by themselves). Highlights: pending stops (index > active) with `T::rgba(T::STOP_BG).opacity(0.5)`, active with `T::rgba(T::STOP_BG)`; finished (index < active) not drawn. The highlight colour fetcher receives the range index (`|ix, _theme| ...` signature `editor.rs:9617`), so pass one range list and colour by index.
     shortcut: tracks only the newest cursor; multi-cursor snippets show no highlights. Upgrade when the editor exposes its snippet stack.
  3. Hook the two insert paths: `expand_template` (`editor_actions.rs:265-295`) calls `track` right after `insert_snippet` with the insertion start; completion items get `confirm: Some(Arc::new(move |_, window, cx| { if let Some(editor) = weak.upgrade() { tabstops::track(&editor, start, &snippet, window, cx); } false }))` where `weak = cx.weak_entity()` from `completions(.., cx: &mut Context<Editor>)` and `start` is the replace range start (upstream calls `confirm` after inserting, `crates/editor/src/completions.rs:1028-1031`).
  4. Status item `TabstopStatus` (`impl StatusItemView`) in `tabstops.rs`: follows the active editor (`set_active_pane_item`), observes the global, renders nothing when `status` is `None`, else `h_flex().gap(px(6.))` with `Icon::new(IconName::Zap).size(IconSize::XSmall)`, `Label "Tab stop {a} of {n}"` and `Label "⇥ next · ⇧⇥ back · Esc finish"` (`Color::Muted`). Add it in `init` via `workspace.status_bar().update(cx, |bar, cx| bar.add_left_item(item, window, cx))` (as `crates/zenith_agent_review/src/status.rs:32` does).
- Tests (`tabstops.rs`, `#[gpui::test]` with an editor on a PHP buffer; settings init per ERRATA 1):
  - `test_tracker_follows_tab`: insert the `fore` template via `expand_template` in `"<?php\nfore"` → `status == Some((1, 3))` and `editor.has_background_highlights(HighlightKey::ZenithTabstop(0))` (`editor.rs:9789`) is true; `editor.next_snippet_tabstop(&NextSnippetTabstop, window, cx)` (`editor.rs:5366`) → `Some((2, 3))`; again → `None` (last stop reached) and `has_background_highlights` is false.
  - `test_moving_away_ends_tracking`: after insert, move the cursor to row 0 → `status == None`.
  - `test_completion_confirm_tracks`: run the 24.2 editor test, then call the item's `confirm` closure → `status == Some((1, 3))`.
- Gate: `cargo check -p zenith` ; `cargo nextest run -p zenith_postfix -p editor` ; `cargo clippy -p zenith_postfix -p editor --tests -- -D warnings`
- Commit: `feat(zenith_postfix): highlight live template tab stops and show the active stop`
- Reviewers: `code-reviewer` (upstream line), `accessibility-engineer` (status text is the non-colour cue).

### Chunk 24.4 — Surround With anchored menu

- Goal: board H. File: EDIT `crates/zenith_postfix/src/editor_actions.rs:36-61`, `Cargo.toml`.
- Steps:
  1. Requires UI-25 chunk 25.2 (`zenith_ui::AnchoredMenu`, `zenith_refactor::cursor_menu_position`); if missing, stop and report.
  2. In the `SurroundWith` handler: `let position = zenith_refactor::editor_actions::cursor_menu_position(&editor, window, cx);` then `workspace.toggle_modal(window, cx, |_, cx| zenith_ui::AnchoredMenu::new(menu, position, cx))`. Add `zenith_ui.workspace = true` to `crates/zenith_postfix/Cargo.toml`.
  3. Menu: `ContextMenu::build(window, cx, |menu, _, _| menu.header("Surround with") ...)`, one `custom_entry` per `SURROUNDS` (`editor_actions.rs:21-27`) rendering per §4 with mnemonic and preview: `("t", "try / catch", "catch \\Throwable $e" | "catch (error)")`, `("i", "if", "if (…) { }")`, `("o", "foreach" | "for…of", "foreach (…)" | "for (… of …)")`, `("w", "while", "while (…)")`, `("f", "function", "function () { }")` (PHP / JS previews). Handler = existing `surround_selection` (`:195`). Mnemonic: the letter is a `KeyCap` hint only; `ui::ContextMenu` has no type-to-select, so rows are picked with ↑↓ and Enter (letter keys: Q7).
  4. Keep `ChoicePicker` for the LiveTemplates list.
- Tests (`#[gpui::test]`, workspace with a PHP editor, select lines 2-3):
  - `test_surround_menu_wraps_with_try`: dispatch `SurroundWith`, `cx.simulate_keystrokes("enter")` (first row) → buffer contains `"try {"` and `"} catch (\\Throwable $e) {"`; menu closed.
  - `test_surround_menu_is_next_to_the_selection`: after dispatch, the menu's bounds is the `AnchoredMenu` modal whose position y ≥ editor `last_bounds().origin.y` (read the position through a `pub fn position(&self) -> Point<Pixels>` on `AnchoredMenu`, added in UI-25 25.2).
  - `test_escape_closes_without_edit`: Esc → buffer unchanged.
- Gate: as 24.1.
- Commit: `feat(zenith_postfix): Surround With menu at the selection`
- Reviewers: `code-reviewer`, `accessibility-engineer`.

### Chunk 24.5 — Refusal notice and undo test

- Goal: board C (one undo step) and D. File: EDIT `editor_actions.rs`.
- Steps:
  1. `ExpandPostfix` and `LiveTemplates`: before expanding, run the D3 scope check at the cursor; when it is string or comment, `workspace.show_toast(Toast::new(NotificationId::unique::<PostfixRefused>(), "Inside a string: no postfix, no live template").autohide(), cx)` (comment: "Inside a comment: no postfix, no live template") and return. Add `struct PostfixRefused;`.
  2. Move the scope helper used by 24.2 to `pub(crate) fn scope_blocks_templates(snapshot: &BufferSnapshot, offset: usize) -> Option<&'static str>` returning `"string"`/`"comment"`, used by both.
- Tests:
  - `test_postfix_expansion_is_one_undo_step`: buffer `"<?php\n$orders.foreach"`, cursor at end, dispatch `ExpandPostfix` → text contains `"foreach ($orders as $order) {"`; `editor.undo(&Undo, window, cx)` once → text == `"<?php\n$orders.foreach"`.
  - `test_postfix_in_string_shows_notice`: buffer `"<?php\n$l = 'a.not';\n"`, cursor after `not` → text unchanged and `workspace.read(cx).has_notification(&NotificationId::unique::<PostfixRefused>())` (`crates/workspace/src/notifications.rs:74`) is true.
- Gate: as 24.1.
- Commit: `feat(zenith_postfix): explain why postfix is refused in strings and comments`
- Reviewers: `code-reviewer`.

### Chunk 24.6 — Kind glyph setting (owner decision, Q2)

- Goal: show a letter per item. Only after Q2 = "setting only". File: EDIT `assets/settings/default.json:434` `"completion_menu_item_kind": "off"` → `"symbol"`.
- Steps: change the value; run the `editor` and `settings` suites (the crates that read it).
- Tests: none new; the touched crates' suites must pass (`CLAUDE.md` rule for `default.json`).
- Gate: `cargo check -p zenith` ; `cargo nextest run -p editor -p settings` ; `cargo clippy -p editor --tests -- -D warnings`
- Commit: `feat(settings): show completion kind letters by default`
- Reviewers: `code-reviewer`.

## 6. Upstream hooks

| File | Lines | What |
|---|---|---|
| `crates/editor/src/display_map.rs` | 1 | `ZenithTabstop(usize),` in `HighlightKey` (24.3) |
| `assets/settings/default.json` | 1 (value) | only if Q2 = setting (24.6) |

Total 1 (2 with 24.6) of 5.

## 7. Visual acceptance

`cargo run`, open a Laravel controller and a `.ts` file.

- [ ] PHP, empty line in a method, type `fore`: popup shows `fore` (and user `foreachk` if installed) above LS items; right tag "Live template"; aside shows description, body, source line.
- [ ] Enter: `foreach ($items as $item) {` with `items` selected and filled, `item` lightly filled; status bar "Tab stop 1 of 3 · ⇥ next · ⇧⇥ back · Esc finish".
- [ ] Tab: stop 2 active, stop 1 fill gone; Tab at `$END$`: fills and status gone.
- [ ] `$orders.n`: `.notnull`, `.null`, `.not` with "Postfix"; `$orders.zz`: none; inside `'a.n'`: none.
- [ ] TS `fetchOrders().a`: `.await` "Postfix · TS"; Enter → `await fetchOrders()`.
- [ ] `$orders.foreach` + ⌥⌘⇧X: expands; ⌘Z once restores the typed text.
- [ ] ⌥⌘⇧X inside a string: toast "Inside a string: no postfix, no live template".
- [ ] Select two lines, ⌥⌘⇧T: menu opens under the selection, header "Surround with", rows with letter keys and previews; `t` wraps in try/catch; Esc leaves the text.
- [ ] A user file `~/.config/zenith/live-templates/php.json` adds `foreachk` without restart.

## 8. Risks and pitfalls

- **Provider chain order.** `zenith_php_tools` (strings) and this crate both wrap on `observe_new`. Each forwards to `inner`, so order does not matter, but both must forward `resolve_completions` and `apply_additional_edits_for_completion` or LS items lose their details.
- **Fake LSP source.** Items use `LanguageServerId(usize::MAX)` like upstream snippets. Code that looks up that server id must already tolerate it (upstream does it); do not use another id.
- **Completion noise in PHP.** `.` is concatenation; the known-key prefix rule plus the string/comment check are the guard. Empty partial in PHP shows nothing.
- **Per-keystroke cost.** `extra` runs on each request; no allocation of the full buffer, only the current line (capped), and the templates list is cloned from a global.
- **User JSON is untrusted.** Size, count and abbreviation limits; snippet bodies are parsed before use; never `unwrap`.
- **Tracker leaks.** Drop the tracker when the editor is released (`cx.on_release` on the editor entity) as well as on finish.

## 9. Builder prompt (paste-ready)

```
You are a Rust/GPUI implementer on Zenith, a fork of the Zed editor.
Repo: /Users/radiustheme/GithubRepos/zed. Start from branch develop; create branch ui/24-live-templates.
Follow UI-24-live-templates-postfix.md exactly, chunk 24.1 now (then 24.2 … 24.5; 24.6 only if the owner answered Q2 "setting").
Fork rules:
- New code only in crates/zenith_postfix. The only upstream edit is the one HighlightKey line in 24.3.
- Nothing user-visible says "Zed".
- Theme keys and zenith_ui::tokens only; no hex colours.
- User template files are untrusted: keep every limit in 24.1.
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

1. **Plan 26 said "language server" (works in stock Zed).** This plan keeps the fork-side engine and adds a fork completion provider. OK to record that change in plan 26?
2. **Kind glyphs.** Board shows boxed T/P/ƒ glyphs. Upstream can show plain letters with the setting `completion_menu_item_kind: "symbol"` (snippets show "s"). Options: (a) setting only (24.6, 1 value), (b) upstream render change for boxed glyphs (about 30 lines in `code_context_menus.rs`, over budget). Recommend (a).
3. **Menu footer** "↩ insert ⇥ replace ⌃Space docs · N items" needs an upstream render change. Recommend: out.
4. **Dashed pending / green finished outlines.** Background highlights are fills only. Recommend: accept fills + status text.
5. **Guessed defaults** ("name guessed from $orders: $order", board F) need re-evaluation after each stop. Recommend: later; postfix `.foreach` already deduces the singular.
6. **"Replaced $orders.foreach · ⌘Z restores" pill.** Recommend: no (a toast on every expansion is noise); undo already works.
7. **Surround mnemonics.** Board uses "f" for both foreach and function. Plan shows t, i, o, w, f as hints only; making the letters work needs type-to-select in `ui::ContextMenu` (upstream). OK as hints?
