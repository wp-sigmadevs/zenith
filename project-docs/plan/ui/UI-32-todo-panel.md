# UI-32 — TODO panel

| | |
|---|---|
| Boards | v3 `g5-panels/33-todo.html` + `.png` (notes: `g5-panels/NOTES.md` §33) |
| Feature plan | project-docs/plan/27-todo-panel.md (panel, scopes, grouping, highlight, author/age filters and commit prompt built in fork `zenith_todo`) |
| Depends on | UI-00, UI-01 chunks 1.2 (`ZButton`), 1.3 (`Badge`, `Progress`), `ToolSwitch`, 1.4 (`Segmented`), 1.5 (`TextField`, `Select`), 1.6 (`ZBanner`, `EmptyState`); UI-31 chunk 31.1 (`ZBanner::strip`). UI-03 owns the dock tab row; UI-05 owns the status item "15 TODO · 2 new in this commit"; UI-36 owns the Commit panel warning card (it calls the API from chunk 32.4). |
| Tier | T1 (UI; reads git through existing `Repository` APIs only) |
| Size | M, 5 chunks, about 11 builder-hours |
| Upstream lines | 0 |
| Crates | `zenith_ui` (one builder method), `zenith_todo` |

Verified against the fork `~/GithubRepos/zed`, branch `develop` @ `e18075c028`. `c.` = `cx.theme().colors()`, `s.` = `cx.theme().status()`, `T::` = `zenith_ui::tokens::`. All file:line in `crates/zenith_todo/src/zenith_todo.rs` unless named.

## Status (2026-12-30): built, not merged; tests on GitHub

- Part two (scan, blame, "You", commit banner) was built from [feedback/2026-12-30-todo-part-two-plan.md](feedback/2026-12-30-todo-part-two-plan.md) (see its "As built"). It supersedes chunk 32.4.
- §2, the chunks and the builder prompt are history: their `path:line` values are from `e18075c028` in the old checkout and no longer match.
- The pinned gpui has no live-region API: whether VoiceOver speaks scan or banner changes is unverified.

## 1. Target (what the board shows)

Bottom dock, TODO tab (`TODO 15`). Rows from the top:

1. **Toolbar** 34 px (`.tool`): segmented scope `Current File | Project | Changed Files` (Project on), segmented group `✓ File | Pattern` (File on), `Author: Anyone ▾` (focus ring shown), `Age: Any ▾`; right: muted `Updated 12:41 on save`, `⟳ Refresh` ghost button.
2. **Pattern switches row** 34 px: one pill per pattern, each = coloured 8 px swatch + name + count: `TODO 8` (blue), `FIXME 3` (red), `HACK 1` (orange), `XXX 0` (grey, dimmed), `shortcut: 2` (green), `@todo 1` (teal). Selected = on. Right: `Filter text` search field.
3. **Commit banner** (warning strip, 3 px amber bar): bold "This commit adds 2 TODO items (1 FIXME, 1 TODO) in 2 changed files." + small "Review them before committing. Existing items are not counted." + `Review` button + ×.
4. **Tree**, rows 24 px. File row: chevron, file icon, bold `Assets.php`, muted `includes/Core/Assets.php`, count chip `4`. Item row: pattern tag (18 px badge in the pattern colour: `TODO`, `FIXME`, `HACK`, `shortcut:`, `@todo`), text (inline code in mono), author avatar (18 px initials circle) + name (`You`, `Nadia Karim`, `Tomás Ruiz`), age (`2 d`, or amber clock + `143 d stale`), line `L111` right-aligned. Selected row `--sel`.
5. **Editor** (above the dock): marker words drawn bold with a tinted background per pattern (`TODO` blue, `FIXME` red, `shortcut:` green), and a TODO icon in the gutter on marker lines (red for FIXME).
6. **Status bar** (UI-05): `≔ 15 TODO   ⚠ 2 new in this commit`.
7. **Keyboard note**: "Tab order: Scope → Group by → Author → Age → Refresh → pattern switches → filter → list. ↑↓ move, ↩ jump to line, ⌘⇧6 toggle panel. Each pattern is a coloured swatch plus its name; stale age adds a clock icon and the word 'stale'."

State cards:
- **Author and age menus**: `AUTHOR (GIT BLAME)`: Anyone, You, Nadia Karim (checked), Tomás Ruiz, Not committed yet. `AGE`: Any, Last 7 days, Last 30 days, Older than 90 days (checked), Older than 1 year.
- **Empty, filters match nothing**: removable chips `Author: Nadia Karim ×`, `Age: > 90 days ×`; icon, title `No TODO items match`, text "15 items in 5 files are hidden by the active filters.", `Clear filters`.
- **Scanning, first open**: spinner `Scanning 1,204 files` `61%` + bar; text "Respects .gitignore and file_scan_exclusions. Results appear as files finish."; partial results; `■ Stop`.
- **Commit panel warning**: UI-36.

## 2. Today (verified in code)

| Element | Status | Where | Gap |
|---|---|---|---|
| Panel, ⌘⇧6, bottom dock, dock setting | BUILT | `TodoPanel` `:514`, `Panel` impl `:1518-1577`, `assets/keymaps/zenith.json:19` | none |
| Scope Project / Current File / Changed Files | PARTIAL | `scope_chip` `:1084`, header `:1327-1350` | Chips in the header, not a segmented control. |
| Group by File / Pattern | PARTIAL | strip button `:1231-1237`, `set_group_by` `:930` | Toggle in the left strip; board: segmented in the toolbar. |
| Author filter | PARTIAL | `DropdownMenu` `:1158-1164`, `set_author_filter` `:849` | "All Authors" vs "Anyone"; no caps header; no "You" (§10 Q2). |
| Age filter | PARTIAL | `Age` `:444-468`, chips `:1165-1174` | Board: menu with "Older than 90 days / 1 year" (older-than). Today only "within" ages. |
| Updated time, Refresh | PARTIAL | Refresh in strip `:1238-1244`, action `Refresh` | No "Updated hh:mm" text. |
| Pattern switches with counts | MISSING | patterns from settings `DEFAULT_PATTERNS` `:59-66` | new (panel filter state) |
| Text filter | MISSING | | new |
| Summary row and project row | BUILT | `Row::Summary`, `Row::Project` `:376-381`, `rebuild_rows` `:893` | Board omits them; tests pin them (`tree_has_summary_project_and_file_nodes` `:1789`). Kept (D3). |
| File row | PARTIAL | `Row::Group` render `:1279-1294` | No dir path, count is text "2 items" not a chip. |
| Item row | PARTIAL | `:1295-1320` (line number + text in the marker colour) | No tag, author, age, `L` prefix; row 26 px (`ROW_HEIGHT` `:384`). Author/time exist on the item (`TodoItem.blame` `:439`). |
| Stale marker | MISSING | | new (90-day threshold, §10 Q3) |
| Commit warning | PARTIAL | `hold_commit` `:1427-1495` (modal prompt on commit, called from `crates/git_ui/src/git_panel.rs:4382`), `new_todo_lines` `:1386` | No panel banner; no reusable count API for UI-36/UI-05. |
| Editor highlight | PARTIAL | `apply_markers` `:311-346`: text colour + bold, classes `colour_class` `:204` | Board adds a background tint. Gutter icon: §10 Q4 (UPSTREAM-HEAVY: editor gutter). |
| Scanning state | PARTIAL | `summary_text` "Scanning…" `:397`, `rescan` `:676`, `search` `:637-674` (collects every result, then `finish`) | No progress bar, no Stop, results arrive at the end. Percentage needs a scanned-file count the search does not report (D6). |
| Filtered-empty state | MISSING | | new |

## 3. Decisions

- **D1. Toolbar replaces header chips and the left strip's group toggle.** Scope = `Segmented` (UI-01 1.4), Group by = `Segmented` with options `File`, `Pattern`. As built: the left strip is gone, as on the board.
- **D2. Pattern switches and text filter are panel state** (not settings), like Problems (UI-31 D7). A pattern turned off hides its rows and its editor highlight stays.
- **D3. Summary and project rows.** As built: removed, as on the board.
- **D4. Age gets two older-than values.** Add `Age::OlderThan90Days` and `Age::OlderThanYear` with a `min_seconds()`; the menu lists `Any`, `Last 7 days`, `Last 30 days`, `Last year`, `Older than 90 days`, `Older than 1 year`. As built: `Last year` is not in the menu; `Age::Year` is test-only.
- **D5. Stale = last change older than 90 days**, a constant `STALE_DAYS: i64 = 90` (board assumption, §10 Q3).
- **D6. Scanning: indeterminate bar, streamed results, Stop.** `project.search` does not report scanned files, so no percentage; the bar is `Progress::indeterminate`. Results are applied as each `SearchResult::Buffer` arrives (the board's "Results appear as files finish"). Stop drops `scan_task`.
- **D7. Commit banner in the panel; prompt on commit stays.** New `pub fn new_todos(repository, staged, cx) -> Task<Vec<NewTodo>>` (extracted from `hold_commit`) feeds the banner here, the UI-36 commit card and the UI-05 status item. `hold_commit` keeps its prompt until UI-36 replaces it. As built: there is no `new_todos` function; the banner recomputes when the panel is shown, on Refresh, save, HEAD change and active-repository change, and never while hidden or untrusted.
- **D8. Pattern colours.** Map by `colour_class` (`:204`, pinned by `colour_per_marker` `:1645`): 0 (FIXME, XXX) → `Tone::Error`, 1 (HACK) → `Tone::Warn`, 2 (TODO, @TODO) → `Tone::Info`, 3 (others, SHORTCUT:) → `Tone::Ok`. As built: XXX and @todo have their own classes (grey, teal). Swatch colour = `tone.mark(&theme)`.
- **D9. Pattern switch = `zenith_ui::ToolSwitch::swatch`**, not a `Pill`.

## 4. Design → code mapping

| Board element | GPUI building block | Theme key | Size |
|---|---|---|---|
| Toolbar row | `h_flex()` `render_toolbar` (new) | border top/bottom `c.border` | h 34 (board `.tool`), px 10, gap 6; pattern row h 36 |
| Scope | `Segmented::new("zenith-todo-scope", "Scope", ["Current File", "Project", "Changed Files"], ix)` | UI-01 `.seg` | item 22 |
| Group by | `Segmented::new("zenith-todo-group", "Group by", ["File", "Pattern"], ix)` | | |
| Author / Age | `PopoverMenu` + `Select::new(id, "Author", format!("Author: {name}"))`; `ContextMenu::build` (`crates/ui/src/components/context_menu.rs:358`), `header` `:585`, `toggleable_entry` `:699` | | `T::H_INPUT` |
| Updated text | `Label::new(..).size(LabelSize::Small).color(Color::Muted)` | `c.text_muted` | `T::FS_SMALL` |
| Refresh | `ZButton::secondary("zenith-todo-refresh", "Refresh").icon(IconName::RotateCw)` (bordered) | | 24 |
| Pattern switch | `ToolSwitch::new(id, on).swatch(..).label(..).count(..)` | swatch per D8 | 24 |
| Filter | `TextField::search(window, cx, "Filter text")` | | w 220 |
| Commit banner | `ZBanner::new(Tone::Warn, msg).title(..).strip().action(ZButton::secondary(..,"Review")).action(close)` | `s.warning_background`, bar `s.warning` | |
| File row | `ListItem` + `Label` bold name + muted dir + `Badge::new(n, Tone::Neutral)` | | `T::H_ROW` 24 |
| Pattern tag | `Badge::new(pattern, tone)` | D8 | 18 |
| Avatar | `div().size(px(18.)).rounded_full().bg(T::rgb(T::AVATAR[hash % 3])).child(Label::new(initials).size(LabelSize::Custom(T::FS_CAPS)).weight(FontWeight::BOLD).color(Color::Custom(c.border)))` | `T::AVATAR` | 18 |
| Age | `Label` muted; stale: `h_flex().child(Icon::new(IconName::Clock).color(Color::Warning).size(IconSize::XSmall)).child(Label::new("143 d stale").color(Color::Warning).weight(FontWeight::MEDIUM))` | `s.warning` | |
| Line | `Label::new(format!("L{}", row + 1)).size(LabelSize::Small).color(Color::Muted)` right-aligned `w(px(48.))` | | |
| Empty (filters) | `EmptyState::new(IconName::ListX, "No TODO items match").description(..).action(ZButton::secondary(..,"Clear filters"))` + removable `Pill`s | | |
| Scanning | `Spinner::new("Scanning")`, `Progress::indeterminate("zenith-todo-scan", "Scanning")`, `ZButton::ghost(.., "Stop").icon(IconName::Stop)` | | |
| Editor tint | `HighlightStyle { color, background_color, font_weight }` (`crates/gpui/src/style.rs:580-591`) | class 0 `s.error_background`, 1 `s.warning_background`, 2 `s.info_background`, 3 `s.success_background` | |

## 5. Build chunks

Gate preamble (exact):
```
export CARGO_INCREMENTAL=0 DEVELOPER_DIR=/Applications/Xcode-27.2.0.app/Contents/Developer CARGO_TARGET_DIR=/Users/radiustheme/GithubRepos/zed/target
df -h ~        # stop if less than 30 GiB free
cargo check -p zenith
cargo nextest run -p <crates of the chunk>
cargo clippy -p <crates of the chunk> --tests -- -D warnings
```
README `> [!IMPORTANT]` line: add if missing, never remove. Existing `zenith_todo` tests must pass unchanged (row texts are pinned: keep `row_text` `:984-1000` as is).

### Chunk 32.1 — `Pill::swatch` (kit)

> Superseded: `ToolSwitch` has the swatch.

- Goal: a coloured 8 px square before a pill's label.
- Files: EDIT `crates/zenith_ui/src/badge.rs` (UI-01 1.3).
- Steps: add field `swatch: Option<Hsla>` to `Pill`, `pub fn swatch(mut self, colour: Hsla) -> Self`. In render, when set, put `div().size(px(8.)).rounded(T::R_HAIR).bg(colour).flex_none()` before the label (after the icon if both). The swatch is decoration: the label text carries the meaning.
- Test: `pill_swatch_renders`: a `Pill::new("p", "TODO 8").swatch(gpui::red())` in a test window with `.debug_selector(|| "zenith-pill-swatch".into())` on the swatch; `cx.debug_bounds("zenith-pill-swatch").unwrap().size.width == px(8.)`. Settings init per ERRATA: `let store = SettingsStore::test(cx); cx.set_global(store);`.
- Gate: crates `zenith_ui`. Commit: `feat(zenith_ui): colour swatch on pills`.

### Chunk 32.2 — Toolbar: scope, group by, author, age, updated, refresh

- Files: EDIT `crates/zenith_todo/src/zenith_todo.rs`, `crates/zenith_todo/Cargo.toml` (add `zenith_ui.workspace = true`, `time.workspace = true`, `time_format.workspace = true`).
- Steps:
  1. `Age` (`:444`): add `OlderThan90Days`, `OlderThanYear`. `max_seconds` returns `None` for both; add `fn min_seconds(self) -> Option<i64>` (`Some(90 * DAY)`, `Some(365 * DAY)`, else `None`). Replace `Age::CHIPS` with `const MENU: [(Age, &'static str); 6] = [(Any,"Any"),(Week,"Last 7 days"),(Month,"Last 30 days"),(Year,"Last year"),(OlderThan90Days,"Older than 90 days"),(OlderThanYear,"Older than 1 year")]` and `fn short(self) -> &'static str` for the trigger and chip text (`"Any"`, `"7 d"`, `"30 d"`, `"1 y"`, `"> 90 days"`, `"> 1 year"`).
  2. `passes_filters` (`:491`): add `&& age.min_seconds().is_none_or(|min| now - time > min)`. The `age == Age::Any` early return stays.
  3. New `fn render_toolbar(&self, window, cx) -> impl IntoElement` (34 px row, §4): scope `Segmented` (index order Current File 0, Project 1, Changed Files 2; `on_select` → `panel.update(cx, |p, cx| p.set_scope(scope, cx))` with `let panel = cx.weak_entity()`), group `Segmented` (`set_group_by`), Author select (menu: `header("Author (git blame)")`, `toggleable_entry("Anyone", ..)` for `None`, then the authors set as today `:1129-1153`; rename the label "All Authors" → "Anyone"), Age select (menu `header("Age")` + `MENU`), `div().flex_1()`, updated label, Refresh `ZButton`.
  4. Updated text: field `updated: Option<(time::OffsetDateTime, bool /*on save*/)>`, set in `finish` (`:767`) with `false` and in `rescan_buffer`'s completion with `true`. Text: `format!("Updated {}{}", time_format::format_time(t.to_offset(time::UtcOffset::current_local_offset().unwrap_or(time::UtcOffset::UTC))), if on_save {" on save"} else {""})` (`format_time` `crates/time_format/src/time_format.rs:55`; local offset pattern `crates/zenith_local_history/src/history_view.rs:792-795`).
  5. `render` (`:1326`): header keeps only the `TODO` title (UI-03 restyles it); add `.child(self.render_toolbar(window, cx))` after it. Delete `scope_chip`, `chip` and `render_filters` (grep: no other callers). Remove the group-by button from `render_strip` (`:1231-1237`).
- Tests:
  - `age_older_than_filters`: `now = 1_000_000_000`, `day = 86400`; item 100 days old passes `OlderThan90Days`, item 40 days old does not; item 400 days old passes `OlderThanYear`.
  - `filters_by_author_and_age` (existing) passes unchanged.
  - `scope_segment_sets_scope`: `panel_fixture` (`:1738`); call the panel helper `fn select_scope(&mut self, ix: usize, cx)` used by the segmented callback with `0` → `panel.scope == Scope::CurrentFile`.
- Gate: crates `zenith_todo zenith_ui`. Commit: `feat(zenith_todo): toolbar with scope, grouping, author and age menus`.

### Chunk 32.3 — Pattern switches, text filter, row visuals

- Files: EDIT `crates/zenith_todo/src/zenith_todo.rs`, `crates/zenith_todo/Cargo.toml` (add `ui_input.workspace = true`).
- Steps:
  1. Fields: `hidden_patterns: HashSet<SharedString>`, `filter: Entity<zenith_ui::TextField>`, `_filter_subscription: Subscription`. `TodoPanel::new` gains `window: &mut Window`; its one caller is `init` `:150` (`cx.new(|cx| TodoPanel::new(workspace, cx))`, inside `observe_new` where `window` is unwrapped at `:143`): change it to `TodoPanel::new(workspace, window, cx)`. Subscribe as UI-31 31.2 step 4 (`ErasedEditor::subscribe` `crates/ui_input/src/ui_input.rs:29-34`, `ErasedEditorEvent::BufferEdited` `:41`) → `rebuild_rows`.
  2. `visible()` (`:860`): also drop items whose `pattern` is in `hidden_patterns`, and, when the filter text is not empty, items whose `text` and `path` do not contain it (lowercase compare). Pattern counts for the pills use the author/age-filtered items, before pattern and text filtering.
  3. Pattern row (34 px, below the toolbar): one `Pill` per configured pattern label in settings order (labels = `pattern_label` of each pattern's literal text: derive the label list once from `TodoSettings::patterns` by stripping `\b` and regex escapes; for the six defaults this gives `TODO`, `FIXME`, `HACK`, `XXX`, `@TODO`, `SHORTCUT:`; show them as the user typed: `TODO`, `FIXME`, `HACK`, `XXX`, `@todo`, `shortcut:` by keeping the stripped pattern text for display and `pattern_label` for matching). Zero count → the pill gets `.disabled`-look via `opacity(0.5)` on a wrapper but stays clickable. Right: the filter field.
  4. Rows: `ROW_HEIGHT` (`:384`) → `T::H_ROW` via `ListItem::height` (`crates/ui/src/components/list/list_item.rs:272`). File group row: after the name add the muted directory (`Path::new(key).parent()`), replace `items_label` text with `Badge::new(count.to_string(), Tone::Neutral)` and give it `Tooltip::text(items_label(count))`.
  5. Item row (`:1295`): children `Badge::new(display_label, tone)` (D8), text `Label` (colour `c.text`, not the marker colour any more), `div().flex_1()`, avatar + author (when `blame` is `Some`), age cell `w(px(96.))`: `format!("{} d", days)` or the stale form when `days > STALE_DAYS`, line cell `L{n}`. Days = `(unix_now() - time) / 86400`. Initials: first letter of the first two words, uppercased; `"Not Committed Yet"` → no avatar, text `Not committed yet`. Avatar colour index = `author.bytes().fold(0usize, |h, b| h.wrapping_mul(31).wrapping_add(b as usize)) % 3`.
  6. Group-by-pattern rows keep today's `path:line` location (`:1303-1307`) as muted text after the text.
- Tests:
  - `pattern_switch_hides_rows`: `panel_fixture`; `panel.hidden_patterns.insert("FIXME".into())` + `rebuild_rows`; `texts` == `["Found 2 TODO items in 2 files", "project - 2 items", "a.txt 1 item", "1 // TODO: one", "b.txt 1 item", "1 // TODO: three"]`.
  - `text_filter_matches_item_text`: `filter.set_text("three", ..)`; `run_until_parked`; `texts` == `["Found 1 TODO item in 1 file", "project - 1 item", "b.txt 1 item", "1 // TODO: three"]`.
  - `stale_after_ninety_days`: `fn age_text(days: i64) -> (String, bool)`; `age_text(2) == ("2 d", false)`, `age_text(143) == ("143 d stale", true)`.
  - `initials_from_author`: `initials("Nadia Karim") == "NK"`, `initials("You") == "Y"`.
- Gate: crates `zenith_todo`. Commit: `feat(zenith_todo): pattern switches, text filter and richer rows`.

### Chunk 32.4 — Scanning state, filtered-empty state, commit banner

> Superseded by the 2026-12-30 plan.

- Files: EDIT `crates/zenith_todo/src/zenith_todo.rs`.
- Steps:
  1. Streaming: change `search` (`:637`) to return the `SearchResults` receiver loop as a stream of batches: keep the signature's error part, but make the future take a `this: WeakEntity<TodoPanel>` and an `AsyncApp` and call `this.update(cx, |this, cx| this.add_results(found_batch, cx))` every 25 buffers and at the end (`add_results` = the part of `finish` `:767-782` that appends `todo_items(..)` and rebuilds rows). `finish` sets `scanning = false`, `updated`, `limit_reached`. Builder reads `rescan` `:676-725` fully first and keeps its scope logic.
  2. Stop: `fn stop_scan(&mut self, cx)`: `self.scan_task = Task::ready(()); self.scanning = false; self.message = Some("Scan stopped.".into()); cx.notify()`. Dropping the task drops `task_handle` (`:662`), which ends the project search.
  3. Scanning block (when `scanning`): above the list `v_flex().id("zenith-todo-scanning").p(px(10.)).gap(px(6.))`: `h_flex` Spinner + bold `Scanning project`, `Progress::indeterminate(..)`, muted text "Respects .gitignore and file_scan_exclusions. Results appear as files finish.", `ZButton::ghost("zenith-todo-stop", "Stop").icon(IconName::Stop)`.
  4. Filtered-empty: when `items` is not empty and `visible()` is empty: chips for each active filter (`Pill::new(.., format!("Author: {a}")).icon(IconName::Close).on_click(clear author)`; same for age `format!("Age: {}", age.short())`, patterns, text), then `EmptyState` with description `format!("{n} items in {f} files are hidden by the active filters.")` and `Clear filters` (clears all four). The summary/project rows still render above (D3).
  5. `pub struct NewTodo { pub path: String, pub text: String, pub label: SharedString }` and `pub fn new_todos(repository: &Entity<Repository>, staged: bool, cx: &mut App) -> Task<Vec<NewTodo>>`: the diff + `new_todo_lines` part of `hold_commit` (`:1437-1458`), plus `label = pattern_label(matched)` from `regex.find(text)`. `hold_commit` calls it (same behaviour, same prompt text).
  6. Banner: field `new_todos: Vec<NewTodo>`, `commit_banner_closed: bool`. Refresh in `rescan` and on save (`rescan_buffer`) when the project has an active repository (`Project::active_repository(&self, cx: &App) -> Option<Entity<Repository>>` `crates/project/src/project.rs:6807`) with `staged = false`. Show when not empty and not closed: title `format!("This commit adds {n} TODO items ({breakdown}) in {f} changed files.")` with `breakdown` = counts per label, highest first, `"1 FIXME, 1 TODO"`; message "Review them before committing. Existing items are not counted."; `Review` → `set_scope(Scope::ChangedFiles)`; × → `commit_banner_closed = true` until the set changes.
  7. Public counts for UI-05: `impl TodoPanel { pub fn counts(&self) -> (usize, usize) }` = (`visible().len()`, `new_todos.len()`).
- Tests:
  - `stop_ends_scanning`: `panel_fixture`; `rescan` then immediately `stop_scan`; `scanning == false`, `summary()` == `"Scan stopped."`.
  - `filtered_empty_lists_hidden_count`: set `author_filter = Some("Nobody".into())` with blame stubbed (set `item.blame = Some(("Alice".into(), now))` on each item); render; `cx.debug_bounds("zenith-todo-filtered-empty")` is `Some`; `fn hidden_text(&self) -> String` == `"3 items in 2 files are hidden by the active filters."`.
  - `breakdown_text`: `breakdown(&[label("FIXME"), label("TODO")]) == "1 FIXME, 1 TODO"`; three TODO and one HACK → `"3 TODO, 1 HACK"`.
  - `new_todos_in_a_diff` (existing `:1916`) passes unchanged.
- Gate: crates `zenith_todo`; also `cargo check -p git_ui` (it calls `hold_commit`). Commit: `feat(zenith_todo): streamed scan with stop, filter empty state and commit banner`.

### Chunk 32.5 — Editor marker tint

- Files: EDIT `crates/zenith_todo/src/zenith_todo.rs`.
- Steps: in `apply_markers` (`:316-317`) build `let fills = [status.error_background, status.warning_background, status.info_background, status.success_background];` and `let colours = [status.error, status.warning, status.info, status.success];` (class 3 moves from `hint` to `success` to match the board's green `shortcut:`); set `background_color: Some(fills[class])` in the `HighlightStyle` (`crates/gpui/src/style.rs:590`). The panel tag tones (D8) already match these.
- Test: extend nothing; add `marker_highlight_has_background`: as `opening_a_file_colours_its_markers` (`:1655`), `let (style, ranges) = editor.text_highlights(HighlightKey::ZenithTodo(2), cx).expect("TODO coloured");` (`Editor::text_highlights` returns `Option<(HighlightStyle, &[Range<Anchor>])>`, `crates/editor/src/editor.rs:9932-9937`); assert `ranges.len() == 1` and `style.background_color.is_some()`.
- Gate: crates `zenith_todo`. Commit: `feat(zenith_todo): tinted background on TODO markers in the editor`.

## 6. Upstream hooks

None. `HighlightKey::ZenithTodo(usize)` already exists upstream (plan 27 progress: one upstream line, already spent). `git_ui` calls `zenith_todo::hold_commit` already (`git_panel.rs:4382`); its signature does not change. Total 0/5.

## 7. Visual acceptance

Owner, app on Zenith Dark, a WordPress plugin with TODO comments, next to `33-todo.png`:

1. Toolbar 34 px: segmented `Current File | Project | Changed Files`, segmented `File | Pattern`, `Author: Anyone ▾`, `Age: Any ▾`, right `Updated hh:mm` and `Refresh`.
2. Save a file: the text becomes `Updated hh:mm on save`.
3. Pattern row: switches with a coloured square, name and count; `XXX 0` dimmed; clicking `FIXME` hides FIXME rows.
4. Typing in `Filter text` narrows rows.
5. Item row 24 px: coloured tag, text, initials avatar + author, `2 d` or amber clock `143 d stale`, `L111` at the right.
6. Author menu header `AUTHOR (GIT BLAME)`, `Anyone` first; Age menu has the six entries.
7. Filters that match nothing: chips with ×, "No TODO items match", hidden count, `Clear filters`.
8. Open a large project and the panel: spinner, indeterminate bar, rows appearing while it scans; `Stop` ends it.
9. Add `// FIXME x` to a changed file and save: amber strip "This commit adds 1 TODO item (1 FIXME) in 1 changed file." Review switches to Changed Files.
10. Editor: `TODO` bold blue on a blue tint, `FIXME` red on a red tint, `shortcut:` green on a green tint.
11. Keyboard walk: Tab goes Scope → Group by → Author → Age → Refresh → pattern switches → filter → list; ↑↓ move; ↩ opens the line; ⌘⇧6 toggles the panel; focus ring visible on each.

Known difference: no gutter icon (§10 Q4). Your own lines show as `You` (global git name or email).

## 8. Risks and pitfalls

- **R1. Pinned row texts.** `row_text` and the summary wording are asserted in 4 tests; change visuals only.
- **R2. Dead code under clippy.** Removing `Age::Year` from the menu makes it test-only: keep it in `MENU` (D4).
- **R3. Streaming re-entrancy.** `add_results` runs in `this.update` from the async search loop; do not call `rescan` from inside it (it replaces `scan_task`, dropping the running loop).
- **R4. Dropped task.** Store the scan task in `scan_task`; a detached or dropped task stops the scan silently.
- **R5. Banner git work.** `new_todos` uses `Repository::diff` (same as `hold_commit`); it must not run per keystroke: only on rescan and save.
- **R6. Plural wording** "1 TODO items" in the banner is board wording with a number; write `item`/`items` by count (`items_label` style) to avoid "1 items".
- **R7. Test patterns (ERRATA-UI-00-01):** settings init in two statements; KeyUp after a Space/Enter press on a kit control; `FontWeight` from `gpui`.

## 9. Builder prompt (paste-ready)

```
You are a Rust/GPUI implementer on Zenith, a fork of the Zed editor.
Repo: /Users/radiustheme/GithubRepos/zed. Start from branch develop; create branch ui/32-todo-panel.
Follow UI-32-todo-panel.md, chunk 32.1 (then repeat for 32.2 … 32.5 in order, one commit each).
Rules:
- Fork code only in crates/zenith_* and assets/keymaps/zenith.json; no upstream file edits in this plan.
- Nothing user-visible says "Zed".
- README.md must start with the "> [!IMPORTANT]" review line; add it if missing, never remove it.
- Never delete, skip or weaken a test; all existing zenith_todo tests pass unchanged.
- Never push. Use the chunk's commit message.
- If an API in the plan does not compile, stop and report the error; do not guess.
Gates after the last edit (report each exit code):
  export CARGO_INCREMENTAL=0 DEVELOPER_DIR=/Applications/Xcode-27.2.0.app/Contents/Developer CARGO_TARGET_DIR=/Users/radiustheme/GithubRepos/zed/target
  df -h ~   (stop if under 30 GiB free)
  cargo check -p zenith
  cargo nextest run -p <crates named in the chunk>
  cargo clippy -p <crates named in the chunk> --tests -- -D warnings
Report: files changed, gate commands with exit codes, tests added, §7 items that need the owner's screenshot.
```

## 10. Open questions for the owner

1. **Board drops the summary row, project row and left strip.** Tests pin the rows and the strip holds Previous/Next/Expand/Collapse. Recommendation: keep both now; decide with UI-03 (tool-window chrome).
2. **"You" in the author list** needs the git user name (`git config user.name`, one more git call per project, trust-gated). Recommendation: later; show the author name.
3. **Stale threshold** 90 days (board assumption). Recommendation: keep 90 as a constant; make it a setting only if asked.
4. **Gutter TODO icon** needs an editor gutter hook (upstream `editor` crate, hot code). Recommendation: skip; the tinted marker is enough.
5. **XXX grey, @todo teal** on the board vs the three-tone classes pinned by `colour_per_marker`. Recommendation: accept red/blue; a new class needs a test change you approve.
6. **Commit prompt vs board card**: the modal "Commit Anyway / Review" stays until UI-36 builds the card. Confirm.
