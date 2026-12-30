# UI-31 — Problems and inspections

| | |
|---|---|
| Boards | v3 `g5-panels/32-problems-inspections.html` + `.png` (notes: `g5-panels/NOTES.md` §32) |
| Feature plan | project-docs/plan/21-project-inspections.md (M1a, M1b, M3a, M3b, B0-B2 built; ESLint/tsc/Psalm/Rector, MCP tools, pre-commit not built) |
| Depends on | UI-00 (tokens, Zenith Dark), UI-01 chunks 1.2 (`ZButton`), 1.3 (`Badge`, `Progress`, `Spinner`), `ToolSwitch`, 1.5 (`TextField`, `Select`), 1.6 (`ZBanner`, `EmptyState`). UI-03 owns the bottom-dock tab row ("Run / Problems 10 / TODO 15 / Terminal", ⋮, ×). UI-05 owns the status-bar counts. UI-09 owns the trust dialog. |
| Tier | T2 (processes, concurrency, file writes), per the 2026-12-30 plan; security review needed. Adds a `git merge-base` call. |
| Size | L, 6 chunks, about 16 builder-hours |
| Upstream lines | 0 |
| Crates | `zenith_ui` (one builder method), `zenith_problems` (panel), `zenith_inspections` (run state), `zenith` umbrella (one feature line) |

Verified against the fork `~/GithubRepos/zed`, branch `develop` @ `e18075c028`. Every `path:line` is in that checkout. Colours use UI-00 §4 names: `c.` = `cx.theme().colors()`, `s.` = `cx.theme().status()`, `T::` = `zenith_ui::tokens::`.

## Status (2026-12-30): built, not merged; tests on GitHub

- Part two was built from [feedback/2026-12-30-problems-part-two-plan.md](feedback/2026-12-30-problems-part-two-plan.md) (see its "As built"). It supersedes chunks 31.4 and 31.5 and the `fix_path` step of 31.6.
- §2, the chunks and the builder prompt are history: their `path:line` values are from `e18075c028` in the old checkout and no longer match.
- Not as written below: severity switches are `ToolSwitch`, not `Pill`; Stop and Fix All are bordered; the banner shows the merge base and a baseline line (§10 Q2), with no pattern count.
- The pinned gpui has no live-region API: whether VoiceOver speaks the run status is unverified.

## 1. Target (what the board shows)

Bottom dock, Problems tab active. Top to bottom:

1. **Dock tab row** 34 px: `Run`, `Problems 10`, `TODO 15`, `Terminal`, then ⋮ and ×. Owned by UI-03. This plan only keeps `Panel::icon_label` correct (the count after "Problems").
2. **Toolbar** 34 px (`.tool`: h 34, px 10, gap 6, 1 px top and bottom border `--bg-ring`). Left to right:
   - `Scope: Since branch ▾` (select). Menu (state card 1): header `SCOPE`, entries `Current File`, `Project`, `Since branch` (checked), `Changed files (git)`, footnote "Since branch hides findings on lines unchanged since the merge base."
   - `Analyzers: PHPStan, PHPCS, ESLint ▾` (select). Menu: header `ANALYZERS`, checkable `PHPStan`, `PHPCS (WordPress)`, `ESLint`, `tsc --noEmit`, `Psalm`, `Rector (suggestions)`.
   - `▶ Run` primary button 24 px (shows the focus ring on the board), `■ Stop` ghost (disabled when idle), `🔧 Fix All (this scope)` ghost, `Group by: File ▾` select.
   - Right side: three severity switches with counts `⊗ 4`, `⚠ 5`, `ⓘ 1` (selected = on), then a search field `Filter problems` (26 px).
3. **Banner** (strip, info tone): bold `New since branch:` + "10 problems on lines changed since `main` (merge base `4c91f0a`). 23 older problems hidden." Second line small, `--text-2`: "Baseline `phpstan-baseline.neon` applied · 41 ignored patterns · stale entries are not listed". Right: `Show all problems` secondary button, × close. Strip = `--tab-active` fill with a 3 px `--accent` bar on the left, padding 8 12.
4. **Tree** (rows 24 px, `--h-row`):
   - File row: chevron, file icon, bold name `OrderController.php`, muted dir `src/Rest/OrderController.php`, count chip `5`.
   - Problem row (indent 1): severity icon (⊗ error `--err`, ⚠ warning amber, ⓘ info `--accent-text`), message, flexible gap, rule in mono muted (`WordPress.Security.ValidatedSanitizedInput.InputNotSan…`, truncated), analyzer tag (`PHPCS` blue, `PHPStan` orange, `ESLint` green; 18 px tag, radius 5, 11 px semibold), `line:col` right-aligned muted (`37:15`).
   - Selected row: `--sel` fill, radius 6.
5. **Quick-fix menu** (opened on the selected `cart.php` row, anchored at the row): caps header `QUICK FIX`, `Fix this file with PHPCBF` with key hint `⌥↩` (highlighted), `Fix all WordPress.WhiteSpace problems in project`, `Preview changes…`; separator; header `SUPPRESS`, `Add // phpcs:ignore WordPress.WhiteSpace…`, `Add to phpstan-baseline.neon`; separator; `Jump to source` with `↩`.
6. **Status bar** (UI-05): `⊗ 4  ⚠ 5  PHPStan 6.2s · PHPCS 1.9s · ESLint 3.1s`.
7. **Keyboard note** (design note, not UI): "Tab order: Scope → Analyzers → Run → Stop → Fix All → Group by → severity switches → filter → list. ↑↓ move, ↩ jump to source, ⌥↩ quick fix menu. Severity is shown by icon and label, never colour alone."

State cards under the window:

- **Running, per-analyzer progress**: one block per analyzer: spinner + name + `148 / 240 files` + 4 px progress bar; done analyzer: ✓ + `done · 1.9 s · 6 found`, full bar; queued: clock icon + `queued`. Footer: `Run` disabled, `Stop` enabled, `Fix All` disabled, "7 problems so far".
- **Empty**: green check tile, title `No problems since main`, text "38 changed files checked in 6.2 s with PHPStan, PHPCS and ESLint. 23 older problems hidden.", buttons `Show all problems`, `▶ Run again`.
- **Failure**: error card `PHPStan failed (exit 255)` + mono text "Allowed memory size of 134217728 bytes exhausted", buttons `Show output`, `Retry with --memory-limit=1G`.
- **Untrusted fallback**: warning card "**Showing all problems.** This project is not trusted, so git is not run and branch comparison is off." + `Trust project…`.

Decoration only: the editor area above the dock, title bar, rails, the dock tab row (UI-03), the status bar (UI-05).

## 2. Today (verified in code)

| Element | Status | Where | Gap |
|---|---|---|---|
| Problems panel in bottom dock, ⌘6 | BUILT | `crates/zenith_problems/src/zenith_problems.rs:198` `ProblemsPanel`, `Panel` impl `:746-800`, `assets/keymaps/zenith.json:21` | none |
| File / Project Errors tabs (chips in own header) | PARTIAL | `tab_chip` `:557`, `render_header` `:616`, `Tab` `:88` | Board replaces them with the Scope select. The header row itself (title, ⋮, hide) is UI-03's to restyle. |
| Tree grouped by file, keyboard nav, Enter jumps, collapse | BUILT | `rebuild_rows` `:344`, `select_*` `:368-416`, `activate` `:447`, `open` `:468`, keymap `zenith.json:157-164` | Row height 28 (`ROW_HEIGHT` `:45`) vs board 24. |
| Rule, analyzer tag, `line:col` on a row | MISSING | `collect` `:169` keeps message, row, severity only | `Diagnostic.source` / `.code` exist (`crates/language/src/diagnostic.rs:240`, fields `source`, `code`); inspections fill them (`publish_params` `crates/zenith_inspections/src/zenith_inspections.rs:379-410`: `code` = rule, `source` = `"phpcs"`/`"phpstan"`). |
| Info severity icon | PARTIAL | `Severity::icon` `:109-117` draws a green check | Board: blue ⓘ. |
| Severity switches with counts | MISSING | none | new |
| Text filter | MISSING | none | new (`TextField::search`, UI-01 1.5) |
| Group by File / Severity / Analyzer / Rule | PARTIAL | file only | new grouping |
| Scope: Current File, Project, Changed files, Since branch | PARTIAL | actions `InspectCurrentFile`, `InspectProject`, `InspectChangedFiles`, `ToggleNewSinceBranch` `zenith_inspections.rs:537-553`; handlers `:880`, `:962`, `:646`, `new_since_branch.rs:167` | Exist as command-palette actions only; the panel cannot run them, see progress or stop them. |
| Analyzers PHPStan, PHPCS | BUILT (logic) | `InspectionSettings` `zenith_inspections.rs:497-535`, settings content `crates/settings_content/src/zenith.rs:283-305` | No UI toggle. |
| Analyzers ESLint, tsc, Psalm, Rector | MISSING (feature) | `Analyzer` has `Phpcs`, `Phpstan` only `:45-48` | Feature work of plan 21 M2. OUT of this plan: the menu lists what exists. |
| Run / Stop / per-analyzer progress | MISSING | batch runs are `.detach()`ed (`:737`, `:866`, `:922`, `:990`, `new_since_branch.rs:215`); `run_limited` returns only at the end `:576-586` | Needs a run-state entity and a kept `Task` (dropping it kills processes: `kill_on_drop(true)` `:474`). |
| Fix All (this scope) | PARTIAL | `FixFileWithPhpcbf` on the active file `:1140-1232`, `run_fix` `:145-166` | No batch over a file list. |
| Since-branch banner (base, hidden count) | PARTIAL | `base_branch` `new_since_branch.rs:101` gives the branch name; `mark_hidden` `:75` keeps a bool per file | Needs a hidden count per file. Merge-base sha and "41 ignored patterns" are not computed (§10 Q2). |
| Quick fix: Fix this file with PHPCBF | BUILT (logic) | `fix_current_file` `:1140` (active editor only) | Needs a path-based entry. |
| Quick fix: Fix all `<sniff>` in project | MISSING | none | §10 Q3 (not in this plan). |
| Quick fix: Preview changes | OUT | plan 09 preview | §10 Q3. |
| Suppress: `// phpcs:ignore` / `@phpstan-ignore` | BUILT (logic) | `suppression_edit` `suppress.rs:15`, `SuppressProvider::apply` `suppress.rs:151` (editor code action ⌘.) | Panel menu entry missing. |
| Suppress: Add to phpstan-baseline.neon | MISSING | none | §10 Q4 (not in this plan). |
| Failure card + Show output | PARTIAL | failures go to a notification `report_run` `:1013-1033` | Needs per-analyzer failure text in run state. "Retry with --memory-limit=1G" §10 Q5. |
| Untrusted fallback | PARTIAL | `base_branch` returns `Err("The project is not trusted.")` `new_since_branch.rs:107-109`; trust action `workspace::ToggleWorktreeSecurity` `crates/workspace/src/workspace.rs:496` | Banner missing. |
| Status-bar counts | UI-05 | | Per-analyzer timings: §10 Q6. |
| Dock tab row | UI-03 | | |

## 3. Decisions

- **D1. Keep the panel, replace the tab chips with a toolbar.** The `Tab` enum stays (the inspection widget calls `ShowFileProblems` / `show_tab`, `inspection_widget.rs:22`). Scope maps to it: `Current File` → `Tab::File`; `Project` → `Tab::Project`; `Changed files (git)` and `Since branch` → new `Tab::LastRun` (the files of the last panel run, every severity). Rejected: one list for every scope (would change the Project tab's errors-only rule that `project_errors_tree_drops_warnings` pins, `zenith_problems.rs:948`).
- **D2. `zenith_problems` depends on `zenith_inspections`.** The toolbar needs run state and run/stop calls. Plan 02 allows a feature-to-feature edge when the plan says so; this one says so. Umbrella: `problems = ["dep:zenith_problems", "inspections"]`. Rejected: dispatching actions through `zed_actions` only (no way to read progress).
- **D3. Run state lives in `zenith_inspections`** as one `Entity<InspectionRun>` per project, kept in a global map. The batch `Task` is stored in it; Stop drops the task, which drops the futures and kills the tool processes (`kill_on_drop(true)` `zenith_inspections.rs:474`, `:159`). Progress counts files per analyzer as each file finishes. All analyzers of one file run in one job, so their counters move together (board shows different counts per analyzer; accepted).
- **D4. The menu lists only analyzers that exist** (PHPStan, PHPCS). Board entries ESLint, tsc, Psalm, Rector come with plan 21 M2; until then they are not shown (a disabled entry would promise a feature). Toggling writes `zenith.inspections.phpstan` / `.phpcs` with `settings::update_settings_file` (`crates/settings/src/settings_file.rs:269`).
- **D5. Strip banner = one new `ZBanner::strip()` method in `zenith_ui`** (chunk 31.1). UI-01's `ZBanner` is a rounded card (UI-01 §4 `.bn`); the g5 boards (32-36) use a full-width strip with a 3 px left bar (`.ban`). Same component, one modifier. UI-32..UI-35 reuse it.
- **D6. Quick-fix menu = `ui::ContextMenu` at the row**, opened by right-click or `alt-enter` (action `zenith_problems::ShowQuickFixes`) on the selected problem row. Entries built here: Fix this file with PHPCBF (PHPCS rows), Suppress (PHPCS and PHPStan rows; reuses `suppression_edit`), Jump to source. Board entries "Fix all `<sniff>` in project", "Preview changes…", "Add to phpstan-baseline.neon" are left out (§10 Q3, Q4).
- **D7. Severity switches and text filter are panel state, not settings.** They reset on restart. Rejected: persisting (no board or plan asks).
- **D8. Row accessible text (`row_text`, `:491`) is unchanged.** Existing tests assert it (`"a.rs (1)"`, `"error: bad x:2"`). New visuals (rule, tag, `line:col`) are extra children only.
- **D9. Row height 24 px** (`T::H_ROW`) replaces 28 (`ROW_HEIGHT` `:45`); toolbar 34 px is a board value with no token: `px(34.)` with a comment `// board .tool`.

## 4. Design → code mapping

| Board element | GPUI building block | Theme key / setting | Size |
|---|---|---|---|
| Toolbar row | `h_flex()` in `ProblemsPanel::render_toolbar` (new) | border top/bottom `c.border` | h `px(34.)`, px `px(10.)`, gap `px(6.)` |
| Scope / Analyzers / Group by | `ui::PopoverMenu::new(id).trigger(zenith_ui::Select::new(id, label, value)).menu(..)` (`popover_menu.rs:150,182,169`), menu `ContextMenu::build` (`context_menu.rs:358`), `header` `:585`, `toggleable_entry` `:699`, `separator` `:590`, `label` `:781` | UI-01 `.dd` | `T::H_INPUT` 26 |
| Run | `ZButton::primary("zenith-problems-run", "Run").icon(IconName::PlayFilled)` | `T::PRIMARY` | `T::H_BTN` 24 |
| Stop | `ZButton::secondary(..).icon(IconName::Stop).toolbar().disabled(!running)` (bordered) | | 24 |
| Fix All (this scope) | `ZButton::secondary(..).icon(IconName::ZenithWrench).toolbar()` (bordered) | | 24 |
| Severity switch | `zenith_ui::ToolSwitch` (icon, count) | board switch | 24 |
| Filter field | `cx.new(|cx| TextField::search(window, cx, "Filter problems"))` | UI-01 `.inp` | w `px(200.)`, h `T::H_INPUT` |
| Banner strip | `ZBanner::new(Tone::Info, msg).title("New since branch:").strip()` (31.1) | bg `c.tab_active_background`, bar `c.icon_accent` | pad 8 12, bar 3 px |
| Untrusted banner | `ZBanner::new(Tone::Warn, ..).title("Showing all problems.").strip()` | bg `s.warning_background`, bar `s.warning` | |
| Failure banner | `ZBanner::new(Tone::Error, ..).title("PHPStan failed").strip()` | bg `T::rgba(T::ERR_BG_2)`, bar `s.error_border` | |
| File row | `ui::ListItem` (existing `render_row` `:509`) + `Badge::new(count, Tone::Neutral)` | name `c.text` bold, dir `c.text_muted` | h `T::H_ROW` 24 |
| Problem row icon | `Icon::new(IconName::XCircle).color(Color::Error)`, `IconName::Warning` + `Color::Warning`, `IconName::Info` + `Color::Accent` | `s.error_border`? no: `Color::Error` resolves to `s.error`; accept (UI-00 D5 text-safe red) | `IconSize::Small` 14 |
| Rule | `Label::new(rule).size(LabelSize::Small).color(Color::Muted).buffer_font(cx).truncate()` in `div().max_w(px(400.))` | `c.text_muted` | `T::FS_SMALL` |
| Analyzer tag | `Badge::new("PHPCS", Tone::Info)`, `Badge::new("PHPStan", Tone::Warn)`, `Badge::new(other.to_uppercase(), Tone::Neutral)` | UI-01 `.bdg` | 18 |
| `line:col` | `Label::new(format!("{}:{}", row + 1, col + 1)).size(LabelSize::Small).color(Color::Muted)` in `div().w(px(56.)).flex().justify_end()` | | |
| Quick-fix menu | `ContextMenu::build` at the row (pattern `zenith_scratches/src/zenith_scratches.rs:775` `deploy_context_menu`), `header("Quick fix")`, `entry(label, Some(action), handler)` `:609` | upstream menu | |
| Running block | `Spinner::new(name)`, `Progress::new(id, done/total, name)`, `IconName::Check` + `Color::Success`, `IconName::Clock` | UI-01 | bar 4 px |
| Empty | `EmptyState::new(IconName::Check, "No problems since main").description(..).action(..)` | UI-01 | |

`LabelCommon::buffer_font(self, cx: &App)` is at `crates/ui/src/components/label/label_like.rs:66` (impl for `Label` `label.rs:256`). `ListItem::height(impl Into<DefiniteLength>)` `list_item.rs:272`; `ListItem::on_secondary_mouse_down` `list_item.rs:185`.

## 5. Build chunks

Gate preamble for every chunk (exact):
```
export CARGO_INCREMENTAL=0 DEVELOPER_DIR=/Applications/Xcode-27.2.0.app/Contents/Developer CARGO_TARGET_DIR=/Users/radiustheme/GithubRepos/zed/target
df -h ~        # stop if less than 30 GiB free
cargo check -p zenith
cargo nextest run -p <crates of the chunk>
cargo clippy -p <crates of the chunk> --tests -- -D warnings
```
Fork rule for every chunk: README.md must start with the `> [!IMPORTANT]` review line (fork `CLAUDE.md`); add it if missing, never remove it.

### Chunk 31.1 — `ZBanner::strip()` (g5 strip banner)

- Goal: the full-width banner of boards 32-36. Skip this chunk if `ZBanner` already has `strip`.
- Files: EDIT `crates/zenith_ui/src/surface.rs` (from UI-01 1.6).
- Steps:
  1. Add a field `strip: bool` to `ZBanner` (default `false` in `new`).
  2. Add `pub fn strip(mut self) -> Self { self.strip = true; self }` with doc `/// Full-width strip (g5 boards): no radius, no border, 3 px tone bar on the left.`
  3. In `RenderOnce::render`, when `strip`: no `rounded`, no `border_1`; `.w_full().px(px(12.)).py(px(8.)).bg(fill)` and a left bar drawn as the first child `div().absolute().left_0().top_0().bottom_0().w(px(3.)).bg(bar)` inside a `relative()` container. `fill`/`bar` by tone: Info `c.tab_active_background` / `c.icon_accent`; Warn `s.warning_background` / `s.warning`; Error `T::rgba(T::ERR_BG_2)` / `s.error_border`; Ok `s.success_background` / `s.success`; Neutral and Agent fall back to the card colours of UI-01. Actions stay right-aligned, gap 8.
- Test (in `surface.rs` tests): `strip_banner_has_no_radius_field`: build `ZBanner::new(Tone::Info, "x").strip()` and assert `banner.strip == true` (private field, same module). Plus `test_strip_banner_renders`: render it in a window with `.debug_selector(|| "zenith-banner-bar".into())` on the bar; `cx.debug_bounds("zenith-banner-bar").unwrap().size.width == px(3.)`.
- Gate: crates `zenith_ui`.
- Commit: `feat(zenith_ui): strip variant of the banner for tool windows`
- Done when: both tests pass.

### Chunk 31.2 — Rows: rule, analyzer tag, `line:col`, info icon, severity switches, filter

- Goal: problem rows look like the board and can be filtered by severity and text.
- Files: EDIT `crates/zenith_problems/src/zenith_problems.rs`, `crates/zenith_problems/Cargo.toml` (add `zenith_ui.workspace = true`, `ui_input.workspace = true`).
- Steps:
  1. `Problem` (`:120`): add `source: Option<SharedString>`, `rule: Option<SharedString>`, `column: u32`. In `collect` (`:169`) fill them: `source: entry.diagnostic.source.clone().map(Into::into)`, `rule: match &entry.diagnostic.code { Some(lsp::NumberOrString::String(code)) => Some(code.clone().into()), Some(lsp::NumberOrString::Number(code)) => Some(code.to_string().into()), None => None }`, `column: entry.range.start.column`. (`collect` is also used by `inspection_widget.rs`; the new fields are ignored there.)
  2. `Severity::icon` (`:109`): Info → `Icon::new(IconName::Info).color(Color::Accent)`. Keep the comment line "Shape and colour both differ".
  3. `ROW_HEIGHT` (`:45`): delete the const; in `render_row` use `.height(zenith_ui::tokens::H_ROW)` (`ListItem::height(impl Into<DefiniteLength>)` `list_item.rs:272`; `Rems` converts).
  4. Panel fields: `show: [bool; 3]` (error, warning, info; all `true`), `filter: Entity<zenith_ui::TextField>`, `_filter_subscription: gpui::Subscription`. `ProblemsPanel::new` gets `window: &mut Window` (the call site `:75` already has `window`). Create: `let filter = cx.new(|cx| zenith_ui::TextField::search(window, cx, "Filter problems"));` then `let weak = cx.weak_entity(); let sub = filter.read(cx).editor().subscribe(Box::new(move |event, _, cx| { if event == ui_input::ErasedEditorEvent::BufferEdited { weak.update(cx, |this, cx| this.rebuild_rows(cx)).ok(); } }), window, cx);` (`ErasedEditor::subscribe` `crates/ui_input/src/ui_input.rs:29-34`, event enum `:40-43`).
  5. `fn visible(&self, problem: &Problem, needle: &str) -> bool`: severity switch on, and when `needle` is not empty, `message`, `rule` or `source` contains it (ASCII case-insensitive: compare `to_lowercase()`).
  6. `rebuild_rows` (`:344`): read `let needle = self.filter.read(cx).text(cx).to_lowercase();`; push `Row::Problem(file_ix, ix)` only for visible problems; skip a file whose problems are all hidden.
  7. `fn counts(&self) -> [usize; 3]` over `self.files()` (before filtering). Render three `Pill`s in a `h_flex().gap(px(4.))`: ids `zenith-problems-show-errors|warnings|info`, label = count, icon `XCircle|Warning|Info`, `.selected(self.show[i])`, `.on_click` flips `show[i]` and calls `rebuild_rows`. Accessible label: wrap each in `div().aria_label(format!("{} {}, {}", count, word, if on {"shown"} else {"hidden"}))` only if `Pill` has no label override (check UI-01 1.3 code).
  8. `render_row` problem branch (`:539`): after the message add `div().flex_1()`, then `rule` label (step mapping §4), then the analyzer `Badge` (`"phpcs"` → `"PHPCS"` `Tone::Info`; `"phpstan"` → `"PHPStan"` `Tone::Warn`; other `Some(s)` → `s.to_uppercase()` `Tone::Neutral`; `None` → nothing), then `line:col`. Keep `line_label()` for `row_text` (D8).
  9. File row: replace `problems_label` text child with `Badge::new(file.problems.len().to_string(), Tone::Neutral)`. Keep `problems_label` fn and its test (`problems_label_pluralises`); use it as the badge's tooltip `Tooltip::text(problems_label(n))`.
  10. Put the pills and the filter in a temporary right-aligned group inside the existing `render_header` (`:616`), after the tab chips. Chunk 31.4 moves them into the toolbar.
- Tests (in `mod tests`, reuse `fixture` `:862`, `publish` `:834`, `texts` `:916`):
  - `severity_switch_hides_warnings`: open `a.rs` (`open_file`), File tab shows 3 problem rows; set `panel.show[1] = false` + `rebuild_rows`; `texts` == `["a.rs (3)", "error: bad x:2", "info: hint z:4"]`. (The file row label keeps the full count, D8.)
  - `filter_matches_message_and_rule`: publish on `/p/b.rs` one diagnostic with `code: Some(lsp::NumberOrString::String("Squiz.Foo".into()))`, `source: Some("phpcs".into())`; switch to Project tab; `filter.set_text("squiz", window, cx)`; `cx.run_until_parked()`; `texts` == `["b.rs (1)", "error: bad b:1"]`; `set_text("nomatch")` → `texts` empty.
  - `collect_reads_rule_source_and_column`: from the fixture buffer of `a.rs`, `collect(&snapshot, false)[0]` has `column == 4`, `rule == None`, `source == None`; and a published diagnostic with code/source gives `Some("Squiz.Foo")` / `Some("phpcs")`.
  - Existing tests must pass unchanged.
- Gate: crates `zenith_problems`.
- Commit: `feat(zenith_problems): rule, analyzer and position on rows; severity and text filters`
- Done when: tests pass and the app shows the rule, tag and `line:col` on a PHPCS finding.

### Chunk 31.3 — Group by File / Severity / Analyzer / Rule

- Goal: the `Group by` select regroups the tree.
- Files: EDIT `crates/zenith_problems/src/zenith_problems.rs`.
- Steps:
  1. `#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)] enum GroupBy { #[default] File, Severity, Analyzer, Rule }` with `fn label(self) -> &'static str` ("File", "Severity", "Analyzer", "Rule").
  2. Add `group_by: GroupBy` to the panel. New `enum Row { File(usize), Problem(usize, usize), Group(usize) }` is NOT used: instead build, for non-File grouping, `groups: Vec<(SharedString, Vec<(usize, usize)>)>` (title, list of `(file_ix, problem_ix)`) and a new `Row::Header(usize)` plus `Row::Grouped(usize, usize)` (group ix, position in group). Keep `Row::File` and `Row::Problem` for `GroupBy::File` so existing tests keep their exact rows.
  3. Group keys: Severity → "Errors", "Warnings", "Info" (in that order); Analyzer → `source` uppercased or "Other"; Rule → `rule` or "No rule" (sorted by title). Collapse state for groups: `collapsed_groups: HashSet<SharedString>`.
  4. `row_text` for `Header(g)` = `format!("{} ({})", title, len)`; for `Grouped(g, i)` = `format!("{}: {}{} {}", severity.word(), message, line_label, file name)`. `activate` on `Grouped` opens the problem like `Row::Problem`; on `Header` toggles collapse. `select_parent`/`select_child` treat `Header` like `File`.
  5. Grouped problem rows show the file name in muted text after the message (board shows the file in the File grouping only; this keeps the location visible).
  6. Render a `Group by: {label}` `Select` in the header group from 31.2; its menu has four `toggleable_entry`s that set `group_by` and call `rebuild_rows`.
- Tests:
  - `group_by_severity`: Project tab replaced by File tab on `a.rs`; `group_by = Severity`; `texts` == `["Errors (1)", "error: bad x:2 a.rs", "Warnings (1)", "warning: unused y:3 a.rs", "Info (1)", "info: hint z:4 a.rs"]`.
  - `enter_on_grouped_row_opens_file`: as `keyboard_selects_and_enter_lands_on_the_range` (`:989`), with `group_by = Rule`; Enter on the second row moves the editor cursor to row 1 col 4.
- Gate: crates `zenith_problems`.
- Commit: `feat(zenith_problems): group problems by severity, analyzer or rule`
- Done when: the four groupings work with mouse and keyboard.

### Chunk 31.4 — Run state in `zenith_inspections` (run, progress, stop, hidden count)

> Superseded by the 2026-12-30 plan.

- Goal: a per-project run that the panel can start, watch and stop.
- Files: NEW `crates/zenith_inspections/src/run_state.rs`; EDIT `crates/zenith_inspections/src/zenith_inspections.rs`, `crates/zenith_inspections/src/new_since_branch.rs`, `crates/zenith_inspections/src/tests.rs`.
- Steps:
  1. `run_state.rs`:
     ```rust
     use crate::Analyzer;
     use gpui::{App, AppContext as _, Context, Entity, EntityId, Global, Task};
     use project::{Project, WorktreeId};
     use std::{collections::HashMap, path::PathBuf, time::{Duration, Instant}};

     #[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
     pub enum Scope { CurrentFile, Project, ChangedFiles, #[default] SinceBranch }
     impl Scope { pub fn label(self) -> &'static str { match self { Scope::CurrentFile => "Current File", Scope::Project => "Project", Scope::ChangedFiles => "Changed files (git)", Scope::SinceBranch => "Since branch" } } }

     #[derive(Clone, Debug, Default)]
     pub struct AnalyzerProgress { pub done: usize, pub total: usize, pub failure: Option<String>, pub elapsed: Option<Duration> }

     #[derive(Default)]
     pub struct InspectionRun {
         pub scope: Scope,
         pub files: Vec<(WorktreeId, PathBuf)>,
         pub progress: Vec<(Analyzer, AnalyzerProgress)>,
         pub started: Option<Instant>,
         pub finished: Option<Duration>,
         pub base: Option<Result<String, String>>,
         task: Option<Task<()>>,
     }
     impl InspectionRun {
         pub fn is_running(&self) -> bool { self.task.is_some() }
         /// Drops the batch; `kill_on_drop` ends the tool processes.
         pub fn stop(&mut self, cx: &mut Context<Self>) { self.task = None; cx.notify(); }
         pub(crate) fn begin(&mut self, scope: Scope, files: Vec<(WorktreeId, PathBuf)>, analyzers: &[Analyzer], cx: &mut Context<Self>) { /* set fields, progress = analyzers.map(|a| (a, AnalyzerProgress { total: files.len(), ..Default::default() })), started = Some(Instant::now()), finished = None, base = None; cx.notify() */ }
         pub(crate) fn set_task(&mut self, task: Task<()>) { self.task = Some(task); }
         pub(crate) fn file_done(&mut self, outcomes: &[(Analyzer, Option<String>)], cx: &mut Context<Self>) { /* per analyzer: done += 1; failure = failure.or(error) */ }
         pub(crate) fn finish(&mut self, cx: &mut Context<Self>) { self.task = None; self.finished = self.started.map(|s| s.elapsed()); for (_, p) in &mut self.progress { p.elapsed = self.finished; } cx.notify(); }
     }

     #[derive(Default)]
     struct Runs(HashMap<EntityId, Entity<InspectionRun>>);
     impl Global for Runs {}

     /// The run state of `project`, created on first use and dropped with the project.
     pub fn run_state(project: &Entity<Project>, cx: &mut App) -> Entity<InspectionRun> { /* get or insert cx.new(|_| InspectionRun::default()); on insert: cx.observe_release(project, |_, cx| { cx.default_global::<Runs>().0.remove(&id); }).detach() */ }
     ```
     APIs: `App::observe_release` `crates/gpui/src/app.rs:2824`, `App::default_global` (used at `zenith_inspections.rs:1311`).
  2. `Report` (`zenith_inspections.rs:1006`): add `pub analyzers: Vec<(Analyzer, Option<String>)>` (the analyzers that ran on the file and their error). Fill it in `inspect_path_with` inside the `lsp_store.update` loop (`:1532-1556`): `Ok` → `(analyzer, None)`, `Err(error)` → `(analyzer, Some(format!("{error:#}")))`. Update every `Report { .. }` literal to add `..Default::default()` (literals at `:1433-1438`, `:1513-1516`, `:1520-1523`).
  3. `run_limited` (`:576`): add a sibling `async fn run_limited_each<Job, Fut, Output>(jobs: Vec<Job>, limit: usize, mut each: impl FnMut(Output))` using `buffer_unordered(limit.max(1))` and `while let Some(out) = stream.next().await { each(out) }`. Keep `run_limited` and its test.
  4. `inspect_files` (`:763`): add a parameter `run: Option<Entity<InspectionRun>>`. Replace the `for each in run_limited(..)` loop with `run_limited_each(.., |each| { if let Some(run) = &run { run.update(cx, |run, cx| run.file_done(&each.analyzers, cx)).ok(); } report.errors.extend(each.errors); report.notes.extend(each.notes); })` (the closure needs `cx` by `&mut`: collect into a `Vec` inside the closure is NOT acceptable because progress must be live; use `let cx2 = cx.clone();` (`AsyncWindowContext: Clone`) and `run.update(&mut cx2.clone(), ..)` inside). After the loop: `run.update(cx, |run, cx| run.finish(cx))`. Existing callers pass `None`.
  5. New public entry `pub fn run_scope(workspace: &mut Workspace, scope: Scope, window: &mut Window, cx: &mut Context<Workspace>)`: builds the file list exactly like the four handlers (move the file-list part of each handler into `fn files_for_current_file`, `fn files_for_project` (already `project_php_files` `:937`), `fn files_for_changed(.., include_branch: bool)`). `SinceBranch` = turn the folder switch on if it is off (`new_since_branch::set_on` for every visible folder) then the changed-files list with branch files. `ChangedFiles` = turn the switch off (`set_on(.., false)`), changed files only. `CurrentFile` and `Project` leave the switch as it is. Then `let run = run_state(&project, cx); run.update(cx, |r, cx| r.begin(scope, files.clone(), &analyzers, cx));` and spawn the batch with `cx.spawn_in(window, ..)`; store the task with `run.update(cx, |r, _| r.set_task(task))` instead of `.detach()`. Keep notifications (`notify`) as today. The four action handlers stay and call their old code (no behaviour change for the command palette).
  6. `pub fn stop(project: &Entity<Project>, cx: &mut App)` = `run_state(project, cx).update(cx, |r, cx| r.stop(cx))`.
  7. Hidden count: in `new_since_branch.rs` change `NewSinceBranch.hidden: HashSet<PathBuf>` to `HashMap<PathBuf, usize>`; `mark_hidden(path, count: usize, cx)` inserts when `count > 0`, else removes; update its one caller (`zenith_inspections.rs:1555`: compute `hidden += problems.len() - shown.len()` as `usize`) and `files_to_rerun` (reads keys). Add `pub fn hidden_count(cx: &App) -> usize` (sum) and `pub fn is_on_for(project: &Entity<Project>, cx: &mut App) -> Option<bool>` (first visible non-single-file folder, `is_on`). Make `base_branch` reachable: `pub fn base_branch_name(project, cx) -> Task<Result<String, String>>` for the first folder.
  8. `pub use run_state::{AnalyzerProgress, InspectionRun, Scope, run_state};` and `pub use` for `run_scope`, `stop` in `zenith_inspections.rs`.
- Tests (`tests.rs`, use the stub-tool harness `saved_php_diagnostics` `tests.rs:383-494` as the pattern):
  - `run_state_counts_files_and_finishes`: project with `a.php` and `b.php`, stub `phpcs` as in the harness; `cx.update(|cx| run_scope_for_test(&project, Scope::Project, cx))` (a `#[cfg(test)]` variant without a window that calls the same internals); wait with the same polling loop until `!run.read(cx).is_running()`; assert `progress == [(Analyzer::Phpcs, AnalyzerProgress { done: 2, total: 2, failure: None, .. })]` (PHPStan has no config, so it does not appear: assert `progress.len() == 1` only if the phpstan analyzer is filtered by `args` returning `None`; else assert its `done == 2` too. The builder reads `Analyzer::args` `:82-111` and writes the literal that matches).
  - `stop_kills_the_batch`: stub `phpcs` = `#!/bin/sh\nsleep 30\n`; start; `run.update(|r, cx| r.stop(cx))`; `cx.run_until_parked()`; `is_running() == false`; and the stub's marker file written after `sleep` does not exist after 1 s.
  - `hidden_count_sums_files`: `mark_hidden(a, 3)`, `mark_hidden(b, 2)`, `mark_hidden(a, 0)` → `hidden_count == 2`.
  - `test_run_limited_never_exceeds_the_limit` keeps passing; add `run_limited_each_reports_each_output`: 3 jobs → closure called 3 times.
- Gate: crates `zenith_inspections`.
- Commit: `feat(zenith_inspections): per-project run state with progress and stop`
- Done when: tests pass; command-palette actions behave as before.
- Reviewers: code-reviewer (dropped-task and process-kill paths), security-engineer not needed (no new process or git call; trust gates unchanged, but the reviewer confirms `run_scope` reaches git only through `base_branch`).

### Chunk 31.5 — Toolbar and panel states

> Superseded by the 2026-12-30 plan.

- Goal: the board toolbar, banners and state blocks, wired to 31.4.
- Files: EDIT `crates/zenith_problems/src/zenith_problems.rs`, `crates/zenith_problems/Cargo.toml` (add `zenith_inspections.workspace = true`, `fs.workspace = true`), `crates/zenith/Cargo.toml` (line `problems = ["dep:zenith_problems"]` → `problems = ["dep:zenith_problems", "inspections"]`).
- Steps:
  1. Panel fields: `scope: zenith_inspections::Scope` (default `SinceBranch` when the project is local, else `CurrentFile`), `run: Option<Entity<InspectionRun>>` (from `run_state(&project, cx)` in `new` when local), `_run_subscription` = `cx.observe(&run, |this, run, cx| { if !run.read(cx).is_running() { this.on_run_finished(cx) } cx.notify() })`, `banner_closed: bool`, `base: Option<Result<String, String>>`.
  2. `set_scope(scope)`: store; set `self.tab` (`CurrentFile` → `Tab::File`, `Project` → `Tab::Project`, others → `Tab::LastRun`); `rebuild_rows`. Add `Tab::LastRun` to `files()` (`:253`): a `last_run_files: Vec<FileNode>` filled like `refresh_project` (`:300`) but from `run.files` and with `collect(&snapshot, false)` (every severity). Refresh it in `diagnostics_changed` when `tab == LastRun`.
  3. `render_toolbar(window, cx)` (new), placed between header and body in `render` (`:705`). Children in board order:
     - Scope `PopoverMenu` (`zenith-problems-scope`), trigger `Select::new("zenith-problems-scope-t", "Scope", format!("Scope: {}", self.scope.label()))`; menu `header("Scope")`, four `toggleable_entry(label, scope == this, IconPosition::Start, None, handler)` where the handler is `move |window, cx| panel.update(cx, |p, cx| p.set_scope(s, cx))` (`panel = cx.weak_entity()`; use `.ok()`), then `separator()`, `label("Since branch hides findings on lines unchanged since the merge base.")`.
     - Analyzers `PopoverMenu`, trigger value = `"Analyzers: " + names joined ", "` (from `InspectionSettings::get_global(cx)`: PHPStan if `phpstan`, PHPCS if `phpcs`); menu `header("Analyzers")`, `toggleable_entry("PHPStan", s.phpstan, ..)`, `toggleable_entry("PHPCS", s.phpcs, ..)`; handler writes `settings::update_settings_file(<dyn fs::Fs>::global(cx), cx, move |content, _| { let i = content.zenith.get_or_insert_default().inspections.get_or_insert_default(); i.phpstan = Some(on); })` (pattern `crates/zenith_menus/src/zenith_menus.rs:119`). Both content structs derive `Default` (`crates/settings_content/src/zenith.rs:6`, `:282`).
     - Run: `ZButton::primary(..).icon(IconName::PlayFilled).disabled(running || !local)`, on click → `workspace.update(cx, |ws, cx| zenith_inspections::run_scope(ws, self.scope, window, cx))`.
     - Stop: `ZButton::ghost(..).icon(IconName::Stop).disabled(!running)` → `zenith_inspections::stop(&project, cx)`.
     - Fix All (this scope): `ZButton::ghost(..).icon(IconName::ToolHammer).disabled(running || phpcs_files.is_empty())` → `zenith_inspections::fix_files(&workspace, files, window, cx)` (step 6).
     - Group by select (moved from 31.3), `div().flex_1()`, severity pills and filter (moved from 31.2).
     Remove the two `tab_chip` children from `render_header`; keep `tab_chip` deleted (no other caller; grep first). Keep the header title, ⋮ menu and hide button (UI-03 restyles them).
  4. Banners, above the list, one at a time, in this order of priority:
     - Untrusted (scope Since branch or Changed files, `base == Some(Err(m))` with `m == "The project is not trusted."`): `ZBanner::new(Tone::Warn, "This project is not trusted, so git is not run and branch comparison is off.").title("Showing all problems.").strip().action(ZButton::secondary("zenith-problems-trust", "Trust project…").on_click(|_, window, cx| window.dispatch_action(Box::new(workspace::ToggleWorktreeSecurity), cx)))`.
     - Failure (any `progress.failure`): one strip per failed analyzer, `Tone::Error`, title `format!("{} failed", display_name)`, message = first line of the failure, action `Show output` → step 5.
     - Since branch (`scope == SinceBranch`, `base == Some(Ok(name))`, `!banner_closed`): title `New since branch:`, message `format!("{n} problems on lines changed since {name}. {h} older problems hidden.")` (`n` = visible problem count, `h` = `hidden_count`), second line when `<root>/phpstan-baseline.neon` exists: `Baseline phpstan-baseline.neon applied.`; actions `Show all problems` (sets scope `Project`) and a close `ZButton::icon_only(.., IconName::Close, "Close banner", Ghost)` → `banner_closed = true`.
     Look up `base` once per run start with `zenith_inspections::base_branch_name(&project, cx)`; store in `self.base` from a spawned task kept in `self.base_task: Task<()>`.
  5. Show output: open the failure text in a new read-only buffer tab: `let buffer = project.update(cx, |p, cx| p.create_local_buffer(&text, None, false, cx));` (`crates/project/src/project.rs:3235`), then `workspace.add_item_to_active_pane(Box::new(cx.new(|cx| { let mut e = Editor::for_buffer(buffer, Some(project), window, cx); e.set_read_only(true); e })), None, true, window, cx)` (`Workspace::add_item_to_active_pane(item, destination_index, focus_item, window, cx)` `crates/workspace/src/workspace.rs:5166`; `Editor::for_buffer(buffer, project, window, cx)` `crates/editor/src/editor.rs:1881`).
  6. `zenith_inspections::fix_files` (add to `zenith_inspections.rs`, next to `fix_current_file` `:1140`): for each PHP file of the last run, saved and trusted, call `run_fix` with `max_parallel` through `run_limited`, then one `notify` "PHPCBF fixed N files." and re-inspect the fixed files with `inspect_files(.., Some(run))`. Skip dirty buffers (`Project::get_open_buffer(&ProjectPath, &App)` `crates/project/src/project.rs:3556` + `Buffer::is_dirty`) and say how many were skipped.
  7. Running block: when `run.is_running()`, render above the list a `v_flex().gap(px(8.)).p(px(10.))` with one row per `(analyzer, progress)`: `Spinner` (or `Icon::new(IconName::Check).color(Color::Success)` when `done == total`), bold name, `div().flex_1()`, text `"{done} / {total} files"` or `"done · {secs:.1} s · {found} found"`, and under it `Progress::new(id, done as f32 / total.max(1) as f32, name)`. Footer text `"{n} problems so far"` (visible rows count).
  8. Empty state: when not running, rows empty, and `run.finished.is_some()`: `EmptyState::new(IconName::Check, title)` where title = `"No problems since {base}"` for Since branch, else `"No problems found"`; description `"{files} files checked in {secs:.1} s with {analyzer names}."`; actions `Show all problems` (Since branch only) and `Run again` (`ZButton::secondary(..).icon(IconName::PlayFilled)`). Keep today's muted text (`:683-686`) when no run has happened.
  9. `Panel::icon_label` (`:778`): count of every visible problem when `tab == LastRun`, else keep `error_count`.
- Tests (`zenith_problems` `mod tests`; the fixture is not local-tool-backed, so drive state directly):
  - `scope_menu_maps_to_tabs`: `set_scope(Scope::CurrentFile)` → `tab == Tab::File`; `Project` → `Tab::Project`; `SinceBranch` → `Tab::LastRun`.
  - `running_block_shows_progress`: set `run` state via `run.update(|r, cx| r.begin(Scope::Project, vec![(id, "/p/a.rs".into())], &[Analyzer::Phpcs], cx))` (make `begin` `pub` behind `#[cfg(any(test, feature = "test-support"))]` in 31.4, add `test-support` feature to `zenith_inspections` and enable it in `zenith_problems` dev-dependencies); `cx.debug_bounds("zenith-problems-running")` is `Some` (give the block that selector).
  - `untrusted_banner_has_trust_button`: `panel.base = Some(Err("The project is not trusted.".into()))`, scope Since branch → `cx.debug_bounds("zenith-problems-trust")` is `Some`.
  - `stop_disabled_when_idle`: idle run → the Stop `ZButton` is disabled: assert through a panel helper `fn stop_enabled(&self, cx) -> bool` == false.
- Gate: crates `zenith_problems zenith_inspections`; also `cargo check -p zenith`.
- Commit: `feat(zenith_problems): inspections toolbar, run progress and result states`
- Done when: in the app, Problems → Run with Scope Project on a PHP project shows the running block, then the tree; Stop during a run ends it.
- Reviewers: code-reviewer, accessibility-engineer (toolbar tab order, button labels).

### Chunk 31.6 — Quick-fix menu

- Goal: right-click or ⌥↩ on a problem row opens the board's menu.
- Files: EDIT `crates/zenith_problems/src/zenith_problems.rs`, `assets/keymaps/zenith.json`, `crates/zenith_inspections/src/zenith_inspections.rs` (one pub fn).
- Steps:
  1. Action: add `ShowQuickFixes` to `actions!(zenith_problems, [...])` (`:28-42`) with doc `/// Opens the quick-fix menu on the selected problem.`
  2. Keymap: in the existing `"context": "ProblemsPanel"` block (`zenith.json:158`), add `"alt-enter": "zenith_problems::ShowQuickFixes",`.
  3. Panel field `context_menu: Option<(Entity<ContextMenu>, Point<Pixels>, Subscription)>`; copy `deploy_context_menu` and its render from `crates/zenith_scratches/src/zenith_scratches.rs:569`, `:775` (the `deferred(anchored()..)` part is in that file's `render`; the builder copies it exactly). Right-click on a problem row: `ListItem::on_secondary_mouse_down` (`list_item.rs:185`) → `deploy_context_menu(position, ix)`. ⌥↩: position = the row's bounds origin; if not tracked, use `window.mouse_position()` as today's fallbacks do in fork code, or anchor below the toolbar.
  4. Menu content for `Row::Problem(f, p)` (or `Grouped`):
     - `header("Quick fix")`.
     - If `source == "phpcs"`: `entry("Fix this file with PHPCBF", None, ..)` → `zenith_inspections::fix_path(&workspace, path, window, cx)`: new `pub fn fix_path` = `fix_current_file` (`:1140`) with the path given instead of read from the active item; refactor `fix_current_file` to call it (same messages, same checks: local, `.php`, not dirty, trusted).
     - `separator()`, `header("Suppress")`.
     - If `source` is `phpcs` or `phpstan`: `entry(format!("Add // phpcs:ignore {rule}") or "Add @phpstan-ignore {rule}", ..)`. Handler: open the buffer (`project.open_buffer(path)`), then `buffer.update(|b, cx| { let text = b.text(); if let Some((range, new)) = zenith_inspections::suppression_edit(analyzer, &text, row, column, rule.as_deref()) { b.edit([(range, new)], None, cx); } })`. `suppression_edit` signature `suppress.rs:15-21`; `Analyzer` from `source` (`"phpcs"` → `Analyzer::Phpcs`). If it returns `None`, show a notification "This line can't take a suppression comment." via `workspace.show_notification` (pattern `zenith_inspections.rs:1126-1138`).
     - `separator()`, `entry("Jump to source", Some(menu::Confirm.boxed_clone()), ..)` → `activate(ix)`.
  5. On a file or header row the menu has only `Jump to source` disabled: do not open the menu (return early).
- Tests:
  - `quick_fix_menu_opens_on_problem_row`: select row 1, dispatch `ShowQuickFixes`; `panel.context_menu.is_some()`.
  - `quick_fix_menu_not_on_file_row`: select row 0; dispatch; `is_none()`.
  - `suppress_inserts_phpcs_ignore`: FakeFs file `/p/c.php` = `"<?php\n$a = 1;\n"`, publish a diagnostic on row 1 with `source: Some("phpcs")`, `code: Some(String("Generic.Foo"))`; run the suppress handler through a helper `fn suppress(&mut self, ix, window, cx)`; buffer text == the text `suppression_edit` returns for the same input (call it in the test for the expected literal: `"<?php\n// phpcs:ignore Generic.Foo\n$a = 1;\n"` is the expected value; the builder confirms by reading `suppress.rs` tests and uses their exact format).
- Gate: crates `zenith_problems zenith_inspections`.
- Commit: `feat(zenith_problems): quick-fix menu with PHPCBF fix and suppress`
- Done when: ⌥↩ on a PHPCS row shows the menu; Suppress adds the comment; Fix runs PHPCBF.
- Reviewers: code-reviewer, accessibility-engineer.

## 6. Upstream hooks

None. All edits are in fork files: `crates/zenith_ui/**`, `crates/zenith_problems/**`, `crates/zenith_inspections/**`, `crates/zenith/Cargo.toml`, `assets/keymaps/zenith.json`. Root `Cargo.toml` already has `zenith_inspections` and `zenith_ui` in `[workspace.dependencies]` (verify `zenith_ui` was added by UI-00 0.1). Total 0/5.

## 7. Visual acceptance

Owner, in the app (Zenith Dark), WordPress plugin project with a `phpcs.xml` and `phpstan.neon`, side by side with `32-problems-inspections.png`:

1. Problems toolbar is one 34 px row: Scope, Analyzers, Run (solid blue, 24 px), Stop (disabled when idle), Fix All (this scope), Group by, then on the right three severity switches with counts and a 26 px filter field.
2. Scope menu: header SCOPE, four entries with a check on the current one, the footnote text.
3. Analyzers menu lists PHPStan and PHPCS with checks; unticking PHPStan writes `"phpstan": false` into settings.json.
4. Run with Scope Project: the running block shows a spinner, `n / N files` and a 4 px blue bar per analyzer; Run is disabled, Stop enabled; Stop ends it and the block goes away.
5. Since branch on a branch with changes: info strip banner (blue-tinted fill, 3 px blue bar on the left), bold "New since branch:", counts, "Show all problems" and ×.
6. Rows are 24 px; a PHPCS row shows rule in mono grey, a blue `PHPCS` tag, `37:15` right-aligned; PHPStan tag is amber.
7. Severity switches toggle rows; typing in the filter narrows rows by message or rule.
8. Group by Severity shows Errors / Warnings / Info headers.
9. ⌥↩ on a PHPCS row: menu with QUICK FIX, Fix this file with PHPCBF, SUPPRESS, Add // phpcs:ignore …, Jump to source.
10. Untrusted folder + Since branch: amber strip "Showing all problems. …" with Trust project…
11. Break `phpstan.neon` (invalid key): red strip "PHPStan failed" with Show output; Show output opens a tab with the message.
12. Empty run on a clean branch: check tile, "No problems since main", file count and time, Show all problems, Run again.
13. Keyboard walk: Tab from the list goes Scope → Analyzers → Run → Stop → Fix All → Group by → switches → filter → list; ↑/↓ move, ↩ opens the file at the problem, ⌥↩ opens the menu; every control shows the 2 px blue ring.

## 8. Risks and pitfalls

- **R1. Entity re-entrancy.** The panel observes `InspectionRun`; `run_scope` updates the run inside a `Workspace` update. Never call `run_scope` from inside `panel.update(..)` that also reads the workspace: dispatch through `workspace.update` from a click handler (`cx.listener` gives `&mut Context<ProblemsPanel>`; take `self.workspace.upgrade()` and call `workspace.update(cx, ..)`).
- **R2. Dropped `Task` = stopped run.** In 31.4 the batch task must be stored in `InspectionRun.task`; a `let _ = cx.spawn(..)` or forgetting `set_task` silently cancels the run at once. The `run_state_counts_files_and_finishes` test catches it.
- **R3. Progress updates from a background closure.** `run_limited_each`'s closure runs on the foreground async context; update the entity there, never from `background_spawn`.
- **R4. `Report` literals.** Adding a field breaks every `Report { errors, notes }` literal; add `..Default::default()`, do not drop data.
- **R5. Tests that pin row text** (D8). Do not change `row_text` for `File`/`Problem` rows.
- **R6. Settings write.** Use `update_settings_file`; never write `settings.json` by hand. `get_or_insert_default` needs `Default` on the content structs.
- **R7. Trust.** `run_scope` must not call git directly; all since-branch git goes through `base_branch` (`new_since_branch.rs:101-109`), which checks trust first. code-reviewer checks this.
- **R8. Large projects.** Project scope opens up to 200 buffers (`MAX_FILES` `:50`); LastRun uses the same cap.
- **R9. Test patterns (ERRATA-UI-00-01).** Settings in a new test: `let store = SettingsStore::test(cx); cx.set_global(store);`. A test that presses Space/Enter on a kit button must also send `cx.simulate_event(gpui::KeyUpEvent { keystroke: gpui::Keystroke::parse("space").unwrap() })` (clicks fire on key-up, `zenith_deploy/src/dialog.rs:4357-4359`). `FontWeight` comes from `gpui`, not the prelude. Any `group_active`/`on_click` on a `div` needs `.id(..)` first.

## 9. Builder prompt (paste-ready)

```
You are a Rust/GPUI implementer on Zenith, a fork of the Zed editor.
Repo: /Users/radiustheme/GithubRepos/zed. Start from branch develop; create branch ui/31-problems-inspections.
Follow the plan file UI-31-problems-inspections.md, chunk 31.1 (then repeat for 31.2 … 31.6, one commit each, in order).
Rules:
- Fork code only in crates/zenith_* and assets/keymaps/zenith.json. Upstream files: none in this plan.
- Nothing user-visible says "Zed".
- README.md must start with the "> [!IMPORTANT]" review line; add it if missing, never remove it.
- Never delete, skip or weaken a test; existing tests in zenith_problems and zenith_inspections must pass unchanged.
- Never push. Commit with the message the chunk gives (conventional commits).
- If an API named in the plan does not compile, stop and report the compiler error; do not guess another API.
Gates (run after the last edit, report each exit code):
  export CARGO_INCREMENTAL=0 DEVELOPER_DIR=/Applications/Xcode-27.2.0.app/Contents/Developer CARGO_TARGET_DIR=/Users/radiustheme/GithubRepos/zed/target
  df -h ~   (stop if under 30 GiB free)
  cargo check -p zenith
  cargo nextest run -p <crates named in the chunk>
  cargo clippy -p <crates named in the chunk> --tests -- -D warnings
Report: files changed, each gate command with its exit code, test names added, and which §7 checks need a screenshot from the owner.
```

## 10. Open questions for the owner

1. **Project scope severity.** Today "Project" lists errors only (PhpStorm's "Project Errors"); the board's Since-branch list shows warnings and info too. Recommendation: keep Project = errors only, Since branch / Changed files = every severity of the run's files (this plan).
2. **Banner details** "(merge base 4c91f0a)" and "41 ignored patterns · stale entries are not listed": the sha needs one more git call (`git merge-base`), the pattern count needs a NEON parse. Recommendation: drop both for now; show "Baseline phpstan-baseline.neon applied." when the file exists.
3. **"Fix all `<sniff>` problems in project" and "Preview changes…"**: need PHPCBF `--sniffs=` over every PHP file and plan 09's preview. Recommendation: later, with plan 09.
4. **"Add to phpstan-baseline.neon"**: writing NEON safely is its own feature (PHPStan's `--generate-baseline` rewrites the whole file). Recommendation: later; offer `@phpstan-ignore` only.
5. **"Retry with --memory-limit=1G"** (board assumption): recommendation: add later as a setting `zenith.inspections.phpstan_memory_limit` instead of a one-off retry.
6. **Status-bar timings** "PHPStan 6.2s · PHPCS 1.9s": recommendation: UI-05 shows them from `InspectionRun.progress[..].elapsed` after a panel run; confirm you want them.
7. **ESLint, tsc, Psalm, Rector** in the Analyzers menu: hidden until plan 21 M2 lands (D4). Confirm.
8. **Default scope**: board shows Since branch. Recommendation: Since branch for git projects, Current File otherwise.
