# UI-34 — Local History

| | |
|---|---|
| Boards | v3 `g5-panels/35-local-history.html` + `.png` (notes: `g5-panels/NOTES.md` §35) |
| Feature plan | project-docs/plan/05-local-history.md (C1 storage, C2 capture, C5 external changes and recover: done in fork) |
| Depends on | UI-00, UI-01 chunks 1.3 (`Badge`, `Tone`), 1.5 (`Segmented`), 1.7 (`ZBanner`). Toast look: UI-18. |
| Tier | T1 (UI on an existing view; one read-only store query added) |
| Size | M, 3 chunks, about 10 builder-hours |
| Upstream lines | 0 |
| Crates | `zenith_local_history` |

Verified against `~/GithubRepos/zed`, branch `develop` @ `e18075c028`. `c.` = `cx.theme().colors()`, `s.` = `cx.theme().status()`, `T::` = `zenith_ui::tokens::`. Paths without a crate are in `crates/zenith_local_history/src/`.

## 1. Target (what the board shows)

1. **Center tab** `Local History: OrderController.php` (history icon).
2. **Toolbar** (34 px): bold path `src/Rest/OrderController.php`, muted `14 revisions · today 14:32`; right: Segmented `All | Labeled | External`, accent button `Revert to this revision ⌥⇧R` (focus ring), `Copy content ⌥⇧C`.
3. **Revision list** (left, about 390 px): day headers `TODAY`, `YESTERDAY`, `MON 24 NOV` (caps, muted). Rows 44 px: a 28 px source icon chip, title (`Saved`, `Before agent edit`, `Reformat`, `Git checkout`, `Opened`, `Before revert`, `Changed outside Zenith`), subtitle (`Manual save`, `Claude Code · orders n+1`, `PHP-CS-Fixer · PSR-12`, `feat/orders-api → feat/column-override`, `First time this file was opened`, `Taken before "Revert to 15:44"`, `Written by another process`); right column time `14:20` above a mono size delta `+86 B` / `-214 B` / `baseline`. External rows: 3 px orange left bar and an orange `↗ external` tag. Selected row: accent fill.
4. **Diff** side by side: left header `14:05 · Before agent edit  read-only` with hunk header `@@ -33,10 +33,14 @@ create_item()`; right header `Current  saved 14:20` with `3 hunks · +18 −6`. Red removed and green added rows, gutters.
5. **List footer**: `Keeping 14 days · 38 MB of 500 MB` (clock icon).
6. **Status strip**: `Revision 3 of 14   3 hunks  +18  −6`; right `⇥ next control  ⇧⇥ previous`.
7. **Keyboard note**: "Tab order: filter → Revert → Copy → revision list → diff. ⌥⇧H show history, ⌥⇧R revert, ⌥⇧C copy. Source is an icon plus a word; external changes also carry the label 'external'. Focus ring shown on Revert."

State cards:
- **Reverted · Undo**: card "Reverted OrderController.php to 14:05" / "One undoable edit. A 'Before revert' revision was saved." + `Undo ⌘Z`; list now starts with `Before revert` (`Taken before "Revert to 14:05"`).
- **Recover Deleted Files**: field `Filter deleted files`; rows: file icon, bold name, muted folder, right `deleted 2 d ago`; footer `Never overwrites an existing file.` + `Cancel` + `Recover` (primary).
- **Empty and not recorded**: "Only the opening revision exists / Save the file to add revisions. Snapshots are also taken when it changes outside Zenith."; info banner "History is not recorded for wp-config.php / Private files, .env*, ignored and symlinked files are never stored."
- **Revision source legend**: Saved (disk), Opened (eye), Agent (robot, label "Before agent edit"), Git (branch, label "Git checkout"), Format (wrench, label "Reformat"), External (arrow, orange bar), Revert (undo arrow).

## 2. Today (verified in code)

| Element | Status | Where | Gap |
|---|---|---|---|
| Center item per file, ⌥⇧H, reuse of an open tab | BUILT | `show_file_history` `history_view.rs:70-98`, keymap `assets/keymaps/zenith.json` workspace block | Tab text `History: {name}` (`:811-813`) → `Local History: {name}`. |
| Revision list with keyboard select, focus ring, a11y labels | BUILT | `render_row` `:508-550`, list `:576-627` (`uniform_list`, `ROW_HEIGHT` 44 `:43`, `LIST_WIDTH` 320 `:42`) | No day headers, no source icon chip, no right-hand time column, no external marker. `uniform_list` cannot mix 24 px headers with 44 px rows. |
| Titles and size delta | BUILT | `row_title` `:761`, `source_name` `:750`, `size_delta` `:773` | Pinned by tests: titles `["Saved","Saved","Opened"]`, deltas `["+1B","+1B","4B"]` (`history_view_tests.rs:187-188`), `"Agent · turn 3"` (`:960`), `"Before revert"` (`:591`). Keep the functions; the board's `Changed outside Zenith` and `Before agent edit` go in the subtitle (D3). |
| Side-by-side diff against the current buffer | BUILT | `mount_diff` `:420-450` (`git_ui_core::FileDiffView`, `SplittableEditor`; default `"diff_view_style": "split"` `assets/settings/default.json:438`) | Per-side headers and the hunk summary missing. |
| Revert (one undoable edit, `before-revert` revision first) | BUILT | `revert` `:353-403`, `capture::capture(&buffer, "before-revert", cx)` `:376` | Result is a status line; board shows a card with Undo. |
| Copy content | BUILT | `copy_revision` `:405` | Label `Copy revision text` → board `Copy content`. |
| Revert / Copy buttons with key hints and blockers | BUILT | `:655-716` (`ui::Button`, `track_focus`, `KeyBinding::for_action_in`) | They sit in the diff pane header; board puts them in a full-width toolbar. |
| Tab order list → Revert → Copy | BUILT | `FocusNextControl`/`FocusPreviousControl` `:490-506`; pinned by `test_history_view_tab_moves_between_the_list_and_the_buttons` `history_view_tests.rs:885-904` | Board order starts at the filter. Keep the pinned order and add the filter after Copy (D5). |
| All / Labeled / External filter | MISSING | | NOTES call it inferred; built here (D4). |
| Retention footer | MISSING | `Store::stored_bytes` private `store.rs:332`; settings `retention_days`, `max_db_size_mb` `zenith_local_history.rs:16-22` | Needs one read job (chunk 34.2). |
| Status strip `Revision 3 of 14 · 3 hunks +18 −6` | MISSING | status div `:910-927` shows only the last action | |
| Empty state | PARTIAL | `Render` `:892-895` "No local history for {name} yet." | Board text differs; single-baseline note missing. |
| Not-recorded notice | MISSING | `load` `:212-217` returns an empty list for a non-viewable file, shown as "No local history … yet" (misleading) | Pinned: state stays `Ready` with empty entries (`history_view_tests.rs:357-361`). Add a flag (D6). |
| Recover Deleted Files picker | BUILT | `recover.rs` (picker, `row_detail` `:272`, `footer_text` `:486`, `render_match` `:607`, `render_footer` `:641`) | Row look and footer buttons differ. `row_detail` and `footer_text` strings pinned (`recover_tests.rs:623`, `:628-633`). |
| Labels `Git checkout`, `Reformat` | OUT | not recorded by `capture.rs` (sources: open, save, external, before-revert, agent) | Feature work, plan 05 parity item "Labels: auto events" (unchecked). Not a UI gap. |
| Revert Hunk | OUT | board does not draw it (NOTES) | plan 05 milestone 2. |

## 3. Decisions

- **D1. Keep the view, change its layout.** All work stays in `history_view.rs`, `recover.rs`, `capture.rs`. No new crate, no upstream file.
- **D2. Switch the list from `uniform_list` to `gpui::list` with a `ListState`** (`crates/gpui/src/elements/list.rs:24`, `ListState::new` `:313`, `reset` `:354`, `scroll_to_reveal_item` `:679`), because day headers (24 px) and rows (44 px) differ in height. `entries` and `selected` keep their meaning (entry indices; tests read both). A new `rows: Vec<ListRow>` maps list rows to entries.
- **D3. Pinned strings stay.** `row_title`, `source_name`, `size_delta`, `row_detail`, `footer_text`, and the row `aria_label` formula are unchanged. New visual text (subtitle, right-hand time, day header) comes from new functions. Known differences from the board: external rows are titled `External change` (subtitle `Changed outside Zenith`), agent rows `Agent · turn N` (subtitle `Before agent edit`).
- **D4. Filter = `Segmented` All / Labeled / External.** Labeled = `revision.label.is_some()`; External = `revision.source == "external"`. Selection keeps its entry; if the filter hides it, select the first visible entry. Filter state is per tab, not persisted.
- **D5. Tab order:** list → Revert → Copy → filter → list (through `window.focus_next`, as today). The pinned test keeps list → Revert → Copy. Set it with handle tab indexes inside a `tab_group` root (`crates/gpui/src/elements/div.rs:833`, `:844`; handle `FocusHandle::tab_index` `crates/gpui/src/window.rs:586`): list 0, Revert 1, Copy 2. UI-01's `Segmented` has no `tab_index` setter (its items are `tab_index(0)`, UI-01 1.5); painted before the list, its items tie at 0 and come first in the cycle, so the full cycle is filter → list → Revert → Copy → filter. The diff editor is not a tab stop (no `tab_stop` call in `crates/editor/src`); Enter still moves into the diff, as today.
- **D6. Not recorded = a flag, not a state.** `not_recorded: bool` set in `load` when `capture::is_viewable` is false. Rendered as an Info `ZBanner` in place of the empty placeholder. Message from the board; no per-reason detection.
- **D7. Revert result = `ZBanner` (Info) in the status strip with an `Undo` button.** `revert` keeps the `TransactionId` from `buffer.end_transaction(cx)` (`crates/language/src/buffer.rs:2552`); Undo calls `buffer.undo_transaction(id, cx)` (`:3334`, returns `bool`). No `⌘Z` hint on the button: ⌘Z belongs to the focused editor. The plain status text for screen readers stays (`:910-927`).
- **D8. Buttons stay `ui::Button`.** Tests read `revert_focus`/`copy_focus` (`history_view_tests.rs:544-549`) and `ZButton` (UI-01 1.2) has no `track_focus`. Revert gets `ButtonStyle::Tinted(TintColor::Accent)` for the board's accent look.
- **D9. Retention footer** reads the store size through a new `Job::Usage` on the existing worker queue (`capture.rs:49-96`), so it never touches SQLite on the main thread. Text: `Keeping {days} days · {used} MB of {max} MB`, `used` rounded up to whole MiB (the cap is MiB: `max_db_size_mb`).

## 4. Design → code mapping

| Board element | GPUI building block | Theme key | Size |
|---|---|---|---|
| Toolbar | `h_flex().h(px(34.)).px(px(10.)).gap(px(6.)).border_b_1().border_color(c.border_variant)` | `c.editor_background` | 34 |
| Path + count | `Label::new(path).weight(FontWeight::SEMIBOLD)` + `Label::new("14 revisions · today 14:32").size(LabelSize::Small).color(Color::Muted)` | `c.text`, `c.text_muted` | `T::FS_SMALL` |
| Filter | `zenith_ui::Segmented::new("zenith-history-filter", "Show revisions", ["All","Labeled","External"], ix).on_select(..)` | UI-01 `.seg` | 18 |
| Day header | `div().h(T::H_ROW).px_2().child(Label::new("TODAY").size(LabelSize::Custom(T::FS_CAPS)).color(Color::Muted))`, `.role(Role::Heading)` | `c.text_muted` | 24 |
| Source chip | `div().size(px(28.)).rounded(T::R_CTL).bg(c.element_background).flex().items_center().justify_center().child(Icon::new(icon).size(IconSize::Small).color(colour))` | external/agent: `Color::Warning`; others `Color::Muted` | 28 |
| Row | `ListItem` (existing builder `:518-530`) child `h_flex().gap_2()`: chip, `v_flex().flex_1()` (title + subtitle), `v_flex().items_end()` (time + delta mono `.buffer_font(cx)` `label_like.rs:66`) | selected: `ListItem::toggle_state` | 44 |
| External marker | `ListItem` has no border styling, so wrap it: `h_flex().child(div().w(px(3.)).h_full().when(external, |bar| bar.bg(s.warning))).child(list_item)` + `Badge::new("external", Tone::Warn)` with `IconName::ArrowUpRight` | `s.warning`, `s.warning_background` | tag 18 |
| Diff side headers | `h_flex()` with two `div().w_1_2()` halves when `EditorSettings::get_global(cx).diff_view_style == DiffViewStyle::Split` (`crates/editor/src/editor_settings.rs:72`), else one row | `c.text_muted`, `c.border_variant` | 28 |
| List footer | `h_flex().h(T::H_ROW).px_2().gap_1().border_t_1()` + `Icon::new(IconName::ZenithHistory)` + text | `c.text_muted` | 24 |
| Status strip | existing `zenith-history-status` div; left `Revision 3 of 14`, hunk summary with `Color::Success` `+18` and `Color::Error` `−6`; right two `KeyCaps`-style hints `⇥ next control`, `⇧⇥ previous` (`ui::KeyBinding::for_action_in(&FocusNextControl, ..)`) | | 24 |
| Revert card | `ZBanner::new(Tone::Info, "One undoable edit. A \"Before revert\" revision was saved.").title(format!("Reverted {name} to {time}")).action(Button::new("zenith-history-undo", "Undo"))` | UI-01 banner | |
| Not-recorded | `ZBanner::new(Tone::Info, "Private files, .env*, ignored and symlinked files are never stored.").title(format!("History is not recorded for {name}"))` | | |

Icon map (`source_icon(source) -> IconName`, all present in `crates/icons/src/icons.rs`): `save` → `IconName::File` (no disk icon exists), `open` → `Eye`, `agent` → `AiClaude`, `external` → `ArrowUpRight`, `before-revert` → `Undo`, other → `ZenithHistory`.

Subtitle map (`row_subtitle(entry) -> String`): `save` → `Manual save`, `open` → `First time this file was opened`, `external` → `Changed outside Zenith`, `before-revert` → `Taken before a revert`, `agent` → `Before agent edit`, other → the label or empty. Right column: `time_format::format_time(local)` (`crates/time_format/src/time_format.rs:55`) above `size_delta`.

## 5. Build chunks

Gate preamble (exact):
```
export CARGO_INCREMENTAL=0 DEVELOPER_DIR=/Applications/Xcode-27.2.0.app/Contents/Developer CARGO_TARGET_DIR=/Users/radiustheme/GithubRepos/zed/target
df -h ~        # stop if less than 30 GiB free
cargo check -p zenith
cargo nextest run -p zenith_local_history
cargo clippy -p zenith_local_history --tests -- -D warnings
```
README `> [!IMPORTANT]` line: add if missing, never remove. Every existing test in `history_view_tests.rs` and `recover_tests.rs` passes unchanged. Test settings init, where a test builds its own app: `let store = SettingsStore::test(cx); cx.set_global(store);` (ERRATA 1). The existing `fixture` (`history_view_tests.rs:42`) already does this; reuse it.

### Chunk 34.1 — Revision list: day headers, source chips, time column, filter

- Files: EDIT `history_view.rs`, `Cargo.toml` (`zenith_ui.workspace = true`).
- Steps:
  1. Types:
     ```rust
     #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
     enum Filter { #[default] All, Labeled, External }

     enum ListRow { Day(SharedString), Entry(usize) }

     fn passes(filter: Filter, revision: &Revision) -> bool {
         match filter {
             Filter::All => true,
             Filter::Labeled => revision.label.is_some(),
             Filter::External => revision.source == "external",
         }
     }

     /// `TODAY`, `YESTERDAY`, else `TUE 24 NOV`, in the local offset.
     fn day_label(ts: i64, now: OffsetDateTime, offset: UtcOffset) -> SharedString { .. }
     fn row_subtitle(entry: &Entry) -> &'static str { .. } // §4 map
     fn source_icon(source: &str) -> IconName { .. }       // §4 map
     ```
     `day_label`: `OffsetDateTime::from_unix_timestamp(ts)?.to_offset(offset).date()` against `now.to_offset(offset).date()`; older dates: `format!("{} {} {}", &weekday.to_string()[..3], date.day(), &month.to_string()[..3]).to_uppercase()`.
  2. `LocalHistoryView` fields: replace `scroll_handle: UniformListScrollHandle` with `list_state: ListState`, add `filter: Filter`, `rows: Vec<ListRow>`. `fn rebuild_rows(&mut self)`: walk `entries` in order, skip `!passes`, push `ListRow::Day` when the day label changes, then `ListRow::Entry(ix)`; `self.list_state.reset(self.rows.len())`. Call it at the end of `load`'s success branch (`:221-225`, before `select(0, ..)`) and from `set_filter`.
  3. `select` (`:240`): replace `self.scroll_handle.scroll_to_item(ix, gpui::ScrollStrategy::Center)` (`:247-248`) with `if let Some(row) = self.rows.iter().position(|r| matches!(r, ListRow::Entry(e) if *e == ix)) { self.list_state.scroll_to_reveal_item(row) }`.
  4. `select_next`/`select_previous`/`select_first`/`select_last` (`:452-474`): step through `self.rows` entry indices (visible entries only). With `Filter::All` the order is the same as today, so `history_view_tests.rs:195-216` pass unchanged.
  5. `set_filter(&mut self, filter, window, cx)`: set, `rebuild_rows`, and if the selected entry is hidden select the first visible one (or clear the diff with `note = Some("No revisions match this filter.")`).
  6. `render_row` (`:508`): keep the `ListItem` builder lines `:518-530` (id, spacing, height, rounded, toggle_state, role, `aria_label(format!("{title}, {detail}, {delta}"))`, active descendant, on_click). Replace the `.child(..)` (`:531-549`) with the §4 row: chip, title + subtitle, time + delta. External rows add the left bar (wrapper, §4) and the Badge. The row's `aria_label` already contains `External change`.
  7. Day header element: `h_flex().id(("zenith-history-day", row_ix)).h(T::H_ROW).px_2().role(Role::Heading).child(..)`.
  8. List: `list(self.list_state.clone(), cx.processor(|this, ix, _, cx| this.render_list_row(ix, cx)))` with `.flex_1()`. `LIST_WIDTH` 320 → 384.
  9. Filter Segmented in the list's top (moved to the toolbar in 34.2): `Segmented::new("zenith-history-filter", "Show revisions", vec!["All".into(), "Labeled".into(), "External".into()], self.filter as usize).on_select(cx.listener(...))`. `on_select` takes `Fn(usize, &mut Window, &mut App)`: capture `let view = cx.entity().downgrade();` and call `view.update(cx, |this, cx| this.set_filter(..))` (the `cx.listener` form does not fit that signature).
  10. `tab_content_text` (`:811`): `format!("Local History: {}", self.name)`.
- Tests (in `history_view_tests.rs`, new):
  - `day_label_names_today_yesterday_and_dates`: `now = OffsetDateTime::from_unix_timestamp(1_796_040_000)` (2026-11-30 12:00 UTC, Monday), offset UTC: `day_label(1_796_040_000 - 3600, now, UtcOffset::UTC) == "TODAY"`; `day_label(1_795_942_800, now, UTC) == "YESTERDAY"` (2026-11-29 09:00); `day_label(1_795_514_400, now, UTC) == "TUE 24 NOV"` (2026-11-24 10:00).
  - `filter_keeps_labeled_and_external_rows`: three `Revision`s (sources `save` label None; `agent` label `Some("agent:s:r:3")`; `external` label None): `passes(Filter::All, ..)` all true; `Labeled` → only the agent one; `External` → only the external one.
  - `test_history_view_groups_rows_under_day_headers`: fixture `open_and_save(&fixture, "a.txt", &["1", "2"], cx)` (`:102`), open history: `rows` is `[Day("TODAY"), Entry(0), Entry(1), Entry(2)]` (match on variants).
  - Existing list, selection, focus and Escape tests pass unchanged.
- Gate: preamble. Commit: `feat(zenith_local_history): day headers, source chips and a revision filter`.
- Done when: the list shows TODAY header, chips, right-hand time and delta; the filter hides rows; arrows skip headers.

### Chunk 34.2 — Toolbar, diff headers, hunk summary, retention footer, tab order

- Files: EDIT `history_view.rs`, `capture.rs`, `store.rs`.
- Steps:
  1. `store.rs:332`: `fn stored_bytes` → `pub(crate) fn stored_bytes`.
  2. `capture.rs` `Job` (`:49`): add `Usage { reply: oneshot::Sender<Result<u64>> }`; worker match (`:232-260` area): `Job::Usage { reply } => { reply.send(store.stored_bytes()).ok(); }`; helper after `list` (`:398-415`), same shape:
     ```rust
     /// Bytes the history database uses. 0 when no database exists yet.
     pub(crate) fn usage(cx: &App) -> Task<Result<u64>> {
         let (reply, receiver) = oneshot::channel();
         let sent = send(cx, Job::Usage { reply });
         cx.background_spawn(async move {
             if !sent { return Ok(0); }
             receiver.await.unwrap_or(Ok(0))
         })
     }
     ```
  3. `history_view.rs`: field `used_bytes: Option<u64>`; in `load` spawn `capture::usage(cx)` alongside the list and store it. Pure fn:
     ```rust
     fn retention_text(days: u32, used_bytes: u64, max_mb: u64) -> String {
         format!("Keeping {days} days · {} MB of {max_mb} MB", used_bytes.div_ceil(1024 * 1024))
     }
     ```
     Footer under the list (§4), settings from `LocalHistorySettings::get_global(cx)`.
  4. Hunk summary: `fn hunk_stats(&self, cx: &App) -> Option<(usize, u32, u32)>`: from `self.diff`, `let snapshot = pane.diff.read(cx).snapshot(cx); let base = snapshot.base_text();` (`crates/buffer_diff/src/buffer_diff.rs:507`), for each `hunk in snapshot.hunks(&current.text)` (same call as `history_view_tests.rs:159-164`): added += `hunk.range.end.row - hunk.range.start.row`; deleted += `base.offset_to_point(hunk.diff_base_byte_range.end).row - base.offset_to_point(hunk.diff_base_byte_range.start).row`. Remove `#[cfg_attr(not(test), allow(dead_code))]` on `DiffPane::diff` (`:110`): it is now used. Pure formatter:
     ```rust
     fn summary_text(hunks: usize, added: u32, deleted: u32) -> String {
         let noun = if hunks == 1 { "hunk" } else { "hunks" };
         format!("{hunks} {noun} · +{added} −{deleted}")
     }
     ```
  5. Toolbar (§4) above the split: path (`self.project_path.path.as_unix_str()`), `"{n} revisions · {format_time(newest.ts)}"`, filter Segmented (moved from 34.1), Revert and Copy buttons moved unchanged from `:655-716` except: Revert `.style(ButtonStyle::Tinted(TintColor::Accent))`, Copy label `Copy content`. Remove the old diff-pane header row (`:636-718`).
  6. Diff side headers (§4): left `"{time} · {row_title(entry)}"` + muted `read-only`; right `Current` + muted `unsaved changes` when `self.is_dirty(cx)`; under them the hunk summary on the right.
  7. Status strip: when no action status is shown, `Revision {pos} of {visible}` + summary; right side the two key hints. The `Role::Status` element keeps announcing only `self.status` (do not put the per-selection text in the live region).
  8. Tab order (D5): root `v_flex()` gets `.tab_group()`; in `new` (`:164`): `focus_handle: cx.focus_handle().tab_stop(true).tab_index(0)`, `revert_focus: cx.focus_handle().tab_index(1)`, `copy_focus: cx.focus_handle().tab_index(2)`. Segmented keeps its own `tab_index(0)` items.
- Tests:
  - `retention_text_rounds_up_to_whole_megabytes`: `retention_text(14, 39_845_888, 500) == "Keeping 14 days · 38 MB of 500 MB"`; `retention_text(14, 1, 500) == "Keeping 14 days · 1 MB of 500 MB"`; `retention_text(1, 0, 1) == "Keeping 1 days · 0 MB of 1 MB"` (plural kept simple; see §10 Q4).
  - `summary_text_counts`: `summary_text(3, 18, 6) == "3 hunks · +18 −6"`; `summary_text(1, 1, 0) == "1 hunk · +1 −0"`.
  - `test_history_view_counts_hunks_of_the_selected_revision`: `history_on_the_oldest_revision` (`:513`, buffer `"21base"`, oldest revision `"base"`): `hunk_stats` is `Some((1, 1, 0))`. If the fixture text yields a different literal, the builder reports it instead of changing the assert to match.
  - `store.rs`: `stored_bytes_counts_blobs_and_rows`: empty store → `0`; after one `record` of `b"abc"` → `> 0`.
  - Pinned `test_history_view_tab_moves_between_the_list_and_the_buttons` passes unchanged.
- Gate: preamble. Commit: `feat(zenith_local_history): toolbar, diff headers, hunk summary and retention footer`.
- Done when: toolbar matches the board; footer shows days and MB; Tab walks list → Revert → Copy → filter → list.

### Chunk 34.3 — Revert card with Undo, not-recorded and baseline notices, recover picker look

- Files: EDIT `history_view.rs`, `recover.rs`.
- Steps:
  1. Field `last_revert: Option<(TransactionId, SharedString)>` (time label). In `revert`'s `buffer.update` (`:381-398`): `let id = buffer.end_transaction(cx);` replaces the bare call at `:396`; return `id` from the closure; then in `this.update` set `last_revert = id.map(|id| (id, when.clone().into()))` next to the existing `set_status` (keep that status text: the revert test asserts `starts_with("Reverted to the ")`).
  2. Render: when `last_revert` is set, the status strip shows `ZBanner` (D7) with the `Undo` button: `on_click` → `buffer.update(cx, |b, cx| b.undo_transaction(id, cx))`; on `true` set status `"Revert undone."` and clear `last_revert`; on `false` set `"Nothing to undo: the revert is no longer in the undo history."`. Clear `last_revert` in `select` and `load`.
  3. `not_recorded: bool`: in `load` (`:212-217`) the non-viewable branch returns `Ok((buffer, Vec::new(), true))`; success sets the flag. `Render` (`:892`): `State::Ready if self.entries.is_empty() && self.not_recorded` → not-recorded `ZBanner` inside the existing focusable `placeholder` shell (keep `track_focus` so Escape still closes).
  4. Empty placeholder text (`:893-894`): unchanged (tests may read it; it is the generic case).
  5. Baseline only: when `entries.len() == 1 && entries[0].revision.source == "open"`, the diff pane `note` is `"Only the opening revision exists. Save the file to add revisions. Snapshots are also taken when it changes outside Zenith."`. Set it in `select` only when no diff would show anyway (the single revision equals the file).
  6. `recover.rs` `render_match` (`:607-639`): keep the `ListItem` builder and its `aria_label(format!("{path}, {detail}"))`; visual child becomes `h_flex()`: `Icon::new(IconName::File).color(Color::Muted)`, `HighlightedLabel` of the file name (positions shifted by the folder prefix length; when a match falls in the folder part, show the full path highlighted as today), muted parent folder, `div().flex_1()`, muted `format_time(ts)`.
  7. `recover.rs` `render_footer` (`:641-663`): keep the status `Label` (pinned `footer_text`); add right-aligned `Button::new("zenith-recover-cancel", "Cancel").key_binding(KeyBinding::for_action(&menu::Cancel, cx))` and `Button::new("zenith-recover-confirm", "Recover").style(ButtonStyle::Filled).key_binding(KeyBinding::for_action(&menu::Confirm, cx))` (`crates/ui/src/components/keybinding.rs:84`), dispatching `menu::Cancel` / `menu::Confirm` so the picker's handlers run. Recover is `.disabled(self.selected_file().is_none() || self.blocked.is_some())`.
- Tests:
  - `test_history_view_undo_after_revert_restores_the_edit`: as `test_history_view_revert_replaces_the_text_in_one_undoable_edit` (`:553-559`): edit to `"Z21base"`, dispatch `RevertToRevision`, run until parked, text `"base"`; then `view.update(cx, |view, cx| view.undo_revert(cx))` → text `"Z21base"`, `last_revert` is `None`.
  - Extend nothing in the private test; add `test_history_view_marks_a_private_file_not_recorded`: same setup as `:340-356`, assert `view.not_recorded`.
  - `recover_tests.rs`: `test_recover_footer_buttons_dispatch_picker_actions` is optional; the pinned `footer_text` and `row_detail` tests pass unchanged.
- Gate: preamble. Commit: `feat(zenith_local_history): revert card with undo, not-recorded notice and recover picker look`.
- Done when: revert shows the card and Undo brings the text back; a private file shows the banner; the recover picker shows name, folder, time, Cancel and Recover.

## 6. Upstream hooks

None. Total 0/5.

## 7. Visual acceptance

Owner, app on Zenith Dark, next to `35-local-history.png`, on a PHP file with several saves:

1. ⌥⇧H opens tab `Local History: <file>`; toolbar path, count and newest time; filter `All | Labeled | External`; accent `Revert to this revision ⌥⇧R`; `Copy content ⌥⇧C`.
2. List grouped under `TODAY` / `YESTERDAY` / dated headers; each row has an icon chip, title, subtitle, time and delta. Change the file from a terminal (`echo >> file`): a row with an orange bar and `external` tag appears after reopening history.
3. Split diff with `read-only` on the left, `Current` on the right, `n hunks · +a −d`.
4. Footer `Keeping 14 days · N MB of 500 MB`; status strip `Revision 1 of N`.
5. Revert: card with Undo; Undo returns the text; list starts with `Before revert`.
6. History on `wp-config.php` (open it first): banner "History is not recorded for wp-config.php".
7. Command palette `Recover Deleted Files`: rows with name, folder, time; `Cancel` and `Recover` buttons.
8. Keyboard walk: focus in list; ↑↓ move (headers skipped); Tab → Revert (ring) → Copy → filter options (Tab steps through them; Enter or Space selects, UI-01 1.5 has no arrow keys) → list; Shift-Tab back; Enter in list → diff; Escape → list; Escape → tab closes.
Known differences: titles `External change` and `Agent · turn N` (D3); no `Git checkout`/`Reformat` rows (plan 05 work); Tab goes list → Revert → Copy → filter, board shows filter → Revert → Copy → list (D5).

## 8. Risks and pitfalls

- **R1. `uniform_list` → `list`**: `ListState` must be `reset` whenever `rows` changes, or rows render stale. Tests that read `selected` stay valid because selection is by entry index.
- **R2. Pinned strings** (D3): change visuals only; run the full `zenith_local_history` suite.
- **R3. Undo by id** undoes only the revert transaction, even after later typing (selective undo). Later edits that overlap the reverted range can make the result surprising; the editor's own ⌘Z stays the main path.
- **R4. Tab indexes** are window-wide within the `tab_group`; if the pinned tab test fails, report it rather than editing the test.
- **R5. Test patterns (ERRATA-UI-00-01):** settings init in two statements; `FontWeight` imported from `gpui`; clicks in tests need a key-up after `simulate_keystrokes` (`zenith_deploy/src/dialog.rs:4357-4359`); `aria_toggled` takes `gpui::Toggled`.

## 9. Builder prompt (paste-ready)

```
You are a Rust/GPUI implementer on Zenith, a fork of the Zed editor.
Repo: /Users/radiustheme/GithubRepos/zed. Start from branch develop; create branch ui/34-local-history.
Follow UI-34-local-history.md, chunks 34.1, 34.2, 34.3 in order (one commit each).
Rules:
- Edit only crates/zenith_local_history/**. No upstream file.
- Nothing user-visible says "Zed".
- README.md must start with the "> [!IMPORTANT]" review line; add it if missing, never remove it.
- Never delete, skip or weaken a test. Strings pinned by tests (row_title, source_name, size_delta, row_detail, footer_text, "Reverted to the ...") stay as they are.
- Never push. Use the chunk's commit message.
- If an API in the plan does not compile or a literal in a new test differs, stop and report; do not guess.
Gates after the last edit of each chunk (report each exit code):
  export CARGO_INCREMENTAL=0 DEVELOPER_DIR=/Applications/Xcode-27.2.0.app/Contents/Developer CARGO_TARGET_DIR=/Users/radiustheme/GithubRepos/zed/target
  df -h ~   (stop if under 30 GiB free)
  cargo check -p zenith
  cargo nextest run -p zenith_local_history
  cargo clippy -p zenith_local_history --tests -- -D warnings
Report: files changed, gate commands with exit codes, tests added, §7 items for the owner.
```

## 10. Open questions for the owner

1. **Row titles.** Board: `Changed outside Zenith`, `Before agent edit`. Code and tests: `External change`, `Agent · turn N`. Recommendation: keep the tested titles, board text as subtitle (D3); change titles later with a test update you approve.
2. **Tab order.** Board: filter → Revert → Copy → list. Tested today: list → Revert → Copy. Recommendation: keep the tested order (focus lands in the list when the tab opens); the filter joins the cycle after Copy.
3. **`Git checkout` / `Reformat` labels.** Need capture work in plan 05 (label external changes by cause). Recommendation: a plan 05 chunk, not this UI plan.
4. **Retention text plural** (`Keeping 1 days`). Recommendation: `retention_days` is at least 1 and defaults to 14; accept, or add a one-line plural.
5. **Recover row time.** Board says `deleted 2 d ago`; the store knows only the last revision time, not when the file was deleted. Recommendation: show the last revision time (as today's detail does).
