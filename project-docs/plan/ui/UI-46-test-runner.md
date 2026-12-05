# UI-46 — Test runner

| | |
|---|---|
| Boards | v3 `g8-run-agents/47-test-runner.html` (+ original `claude-design/Run.dc.html`) |
| Feature plan | project-docs/plan/07-test-runner.md (NOT BUILT: no crate, fork-findings.md:394) |
| Depends on | UI-00 (crate `zenith_ui`, tokens), UI-01 (`ZButton`, `Pill`, `Select`, `Progress`, `Spinner`, `EmptyState`, `ZBanner`, `KeyCap`), UI-03 (tool-window header is drawn by the dock, not by this panel). UI-47 adds the Coverage toggle; UI-48 later replaces "Edit configurations…" with its dialog. |
| Tier | T2 (spawns project binaries `vendor/bin/phpunit` etc.; parses a report file the project's code can write, i.e. untrusted input) |
| Size | L, 8 chunks, about 26 builder-hours |
| Upstream lines | 2 (root `Cargo.toml`: one `members` line, one `[workspace.dependencies]` line) |
| Crates | NEW `zenith_test_runner`; fork files `crates/settings_content/src/zenith.rs`, `crates/zenith/{Cargo.toml,src/zenith.rs}`, `assets/keymaps/zenith.json` |

Verified against the fork `~/GithubRepos/zed`, branch `develop` @ `e18075c028`. Every `path:line` is in that checkout. `c.` = `cx.theme().colors()`, `s.` = `cx.theme().status()`, `T::` = `zenith_ui::tokens::` (UI-00-01-NAMES.md).

## 1. Target (what the board shows)

Window 1568 px. Tests tool window docked bottom (island, `T::R_ISLAND` 10, bg `c.background`). Header "Tests" + ⋮ + × comes from the dock header (UI-03), not from this plan.

1. **Toolbar** (height 36, pad 0 10, gap 6, bottom border 1 px `c.border`):
   - Run-config trigger: secondary button 24 high, language badge "U" 16×16 (`T::LANG_PHP`), label "PHPUnit · tests/Feature", chevron. Opens the menu in 5.
   - 1 px × 18 separator `c.border_variant`.
   - Rerun: ghost icon button 24×24 (`IconName::Rerun`) + text "⌘R" (`T::FS_PILL`, `c.text_placeholder`).
   - "Rerun failed (3)" secondary button with `IconName::HistoryRerun` and keycap "⇧⌘R"; shown FOCUSED (2 px `c.border_focused` ring).
   - "Stop": disabled (nothing running): transparent, dashed border, `c.text_placeholder`, `IconName::Stop`.
   - Separator. "Failed only" toggle button, ON: bg `c.element_selected`, text `c.text`, `IconName::Filter`. "Sort: status ▾" ghost button (board icon ⇅; no such icon exists, see §4).
   - Right: "Coverage" + switch 34×20 ON (UI-47 owns it; this plan leaves a slot).
2. **Summary row** (height 40, pad 0 14, gap 10, bottom border `c.border`): pills "3 failed" (error tone), "41 passed" (ok), "2 skipped" (neutral), text "46 tests · 2.41 s · finished 12:04:18" (`T::FS_SMALL`, `c.text_muted`), right: stacked bar 260×6, radius 4, segments ok / `s.error_border` / `c.text_placeholder`, `aria-label` "41 passed, 3 failed, 2 skipped".
3. **Tree** (left, 500 px wide, right border `c.border`, pad 4 0): rows `T::H_ROW` 24, pad-left 10 (class) / 26 (test), gap 6, `T::FS_BASE`.
   - Class row: chevron, status icon, bold class name (`Tests\Feature\OrderControllerTest`), muted summary " 2 failed · 9 passed", right duration "412 ms" (mono, `T::FS_SMALL`, `c.text_placeholder`). Failed class: name in `s.error`.
   - Test row: status icon (✓ `s.success`, ✗ `s.error_border`, skipped circle `c.text_placeholder`), name, optional muted suffix ("data set #0 expired yesterday", "no webhook secret" = skip reason), right duration. Failed test name `s.error`. Selected row bg `c.element_selected`.
4. **Details** (right, flex 1, pad 12 16, gap 10):
   - Head: ✗ icon, test name (`T::FS_HEAD` semibold), pill "Failed", right "48 ms".
   - Message: mono `T::FS_SMALL`, `s.error`: `PHPUnit\Framework\ExpectationFailedException: Expected response status code [422] but received 500.`
   - "EXPECTED / ACTUAL" caps label, two columns (1 px gap `c.border`, radius `T::R_CARD`), column head caps on `T::BG_FIELD` ("− Expected", "+ Actual"), lines 22 high mono `T::FS_SMALL`; removed lines bg `s.error_background` text `s.error`; added lines bg `s.success_background` text `s.success`.
   - Buttons: "Show Diff" primary (`IconName::Diff`), "Debug test" secondary (`IconName::Debug`), "Rerun test" secondary + keycap "⌘R"; right hint "Click a frame to open file:line" (`T::FS_SMALL`, `c.text_placeholder`).
   - "STACK TRACE" caps; frame rows 22 high: link `path:line` (mono `T::FS_SMALL`, `c.text_accent`, underline), then muted function text; vendor frames: link and text `c.text_placeholder` plus pill "vendor" (16 high, `T::BG_FIELD`, `c.text_muted`).
5. **Run-config menu** (popover 360 wide, `T::R_POPOVER`, `T::shadow_popup()`, pad 4): caps "RUN CONFIGURATION"; rows 28 high: check on the selected, badge, name, right command (`vendor/bin/phpunit`, `vendor/bin/pest`, `npx jest`); separator; "New configuration…" (`IconName::Plus`); "Edit configurations…" with "⌘⇧,".
6. **Editor**: failed line 45 row tint `s.error_background` and ✗ in the gutter; line 41 ✓. Coverage bars + legend belong to UI-47.
7. **Status bar** left: "✕ 3 tests failed" (`s.error`). **Title bar** right: chip "Tests: 3 failed 3" (owned by UI-02 activity chip; OUT here).
8. **Strip state 1, Running (live)**: header "Running · PHPUnit tests/Feature" with spinner, "Stop ⌘." button; pills "▸ 18 / 46" (info), "17 passed", "1 failed", "0.9 s"; progress bar (ok / error segments); live rows (✓ 3 ms, ✗ 5 ms, spinner "…"); "28 queued"; footnote "Live via TeamCity stream; the tree updates as tests finish, the final JUnit report replaces it on exit." (footnote is a design note, not UI).
9. **Strip state 2, Empty**: shield icon tile, "No test framework detected", text "Zenith looks for `vendor/bin/phpunit`, `vendor/bin/pest` and Jest or Vitest in `package.json`. Nothing found in larkspur-shop.", buttons "Set command in settings" (primary) and "Run a task instead" (secondary).
10. **Strip state 3, Error**: head ✗ "Report could not be read"; error banner "PHPUnit exited with code 255 and wrote no JUnit file."; text "Expected storage/zenith/junit-7f3a.xml. The test process most likely crashed before reporting (a fatal error in a bootstrap file)."; output snippet (mono); buttons "Open terminal output" (primary, `IconName::Terminal`), "Rerun ⌘R".

Decoration only: window chrome, project tree, editor text, the title-bar chip.

## 2. Today (verified in code)

| Element | Status | Where | Gap |
|---|---|---|---|
| Test crate, model, parsers | MISSING | grep finds no `junit`/`teamcity` in `crates/zenith*` | everything |
| Running a command in a terminal tab and getting its exit code | BUILT upstream | `Workspace::spawn_in_terminal` `crates/workspace/src/tasks.rs:228` returns `Task<Option<Result<ExitStatus>>>`; `SpawnInTerminal` `crates/task/src/task.rs:41` (`Default`); in-tree caller `crates/vim/src/command.rs:2455-2476` | reuse |
| Killing a task terminal | BUILT (fork) | `crates/zenith_title_bar/src/run.rs:281-299` (`local_terminal_handles`, `terminal.task()`, `kill_active_task`) | copy the pattern |
| Run widget in the title bar (tasks + debug scenarios) | BUILT (fork) | `crates/zenith_title_bar/src/run.rs:1-60` | not a test config list; leave alone |
| Gutter ▶ on test methods | UPSTREAM / extension | runnables come from the PHP extension's `runnables.scm` (not in this repo) | unchanged |
| Gutter ✓ / ✗ after a run | UPSTREAM-HEAVY | no gutter-icon provider; fold-column crease trick (`crates/zenith_http/src/gutter.rs:1-8`) collides with the method's own fold toggle | v1: row tint on the failing line only (§3 D7) |
| Row tint API | BUILT upstream | `Editor::highlight_rows::<T>` `crates/editor/src/editor.rs:9332`, `clear_row_highlights::<T>` `:9442` | reuse |
| Debug a test | BUILT upstream | `Workspace::start_debug_session` `crates/workspace/src/tasks.rs:207`; `DebugScenario` `crates/task/src/debug_format.rs:265`; Xdebug "Debug this test" config `docs/src/languages/php.md:183-188` | build the scenario |
| Open file at line | BUILT (fork pattern) | `crates/zenith_laravel/src/laravel_panel.rs:391-417` (`open_abs_path` + `go_to_singleton_buffer_point`) | copy |
| Read a file safely (no FIFO hang, size cap) | BUILT (fork) | `zenith_php_tools::read_regular` `crates/zenith_php_tools/src/zenith_php_tools.rs:78` | reuse |
| Worktree trust | BUILT (fork) | `zenith_php_tools::worktree_trusted` `crates/zenith_php_tools/src/zenith_php_tools.rs:1043` | gate every run |
| XML parser | BUILT (dep) | `quick-xml = "0.41"` root `Cargo.toml:930`; `Reader::from_str` + `read_event` (`~/.cargo/registry/.../quick-xml-0.41.0/src/reader/slice_reader.rs:75`), `Event::GeneralRef` for `&lt;` etc. (`events/mod.rs:1818`), `escape::resolve_predefined_entity` (`escape.rs:837`) | reuse |
| Bottom dock panel pattern | BUILT (fork) | `ProblemsPanel` `crates/zenith_problems/src/zenith_problems.rs:51-77` (init + `add_panel`), `:746-800` (`impl Panel`) | copy |
| Status bar item | BUILT upstream | `StatusBar::add_left_item` `crates/workspace/src/status_bar.rs:355`; fork caller `crates/zenith_agent_review/src/status.rs:32` | reuse |
| Show Diff | PARTIAL | no "diff two strings" item; `Project::create_local_buffer` `crates/project/src/project.rs:3235` + Diff grammar `crates/grammars/src/diff/config.toml` | open the diff as a read-only Diff buffer (§3 D6) |
| Kit controls | MISSING until UI-01 | UI-01 §5 | depend |
| Title-bar "Tests: 3 failed" chip | OUT | UI-02 | not here |
| Coverage toggle and gutter | OUT here | UI-47 | slot only |

## 3. Decisions

- **D1. New crate `zenith_test_runner`** (plan 07 name). Not a language server: it needs a panel, a status item and process control (plan 16 A3). Depends on `zenith_php_tools` for `read_regular` and `worktree_trusted` (precedent: `zenith_laravel` imports both, `crates/zenith_laravel/src/setup.rs:27-29`). Rejected: copying the helpers (third copy; they move to `zenith_core` when plan 15 lands).
- **D2. Run in a terminal tab with `Workspace::spawn_in_terminal`, read the report on exit.** The user sees real output (board 3 "Open terminal output"), Stop reuses the run widget's kill pattern, Docker prefixes just work. Rejected: a hidden `util::command` child process (no visible output, a second process-management path).
- **D3. Report files live in the project: `<worktree>/.zenith/test-reports/<run-id>.xml`** (and `.teamcity` for live progress), with a `.gitignore` containing `*` written once into that folder. A container run (setting `prefix`) can only write inside the mounted project; one code path for both. The board's `storage/zenith/...` path is illustrative. Owner question Q1.
- **D4. Report = untrusted input.** Read with `read_regular(path, 64 MiB)`; at most 100 000 test cases; failure text cut at 64 KiB; no regex anywhere (hand-written splitting); the parser returns `Err` instead of panicking on any malformed input. Only a trusted worktree runs (`worktree_trusted`), else the panel shows "Trust this folder to run tests".
- **D5. Frameworks v1:** PHPUnit (`--log-junit`, live `--log-teamcity`), Pest (`--log-junit`; live via `--log-teamcity` when Pest passes it through, else indeterminate progress), Vitest (`--reporter=junit --outputFile=<path>`), Jest (`--json --outputFile=<path>`, a second small parser). Detection with `std::fs` in the background (vendor is git-ignored and may not be in the worktree snapshot).
- **D6. Show Diff** opens a read-only editor tab on a local buffer with language "Diff" holding `--- Expected` / `+++ Actual` text. Rejected: `git_ui::TextDiffView` (built around a source editor selection, `crates/git_ui/src/text_diff_view.rs:45-60`).
- **D7. No gutter ✓/✗ in v1.** Only the failing frame's line (first non-vendor frame in that file) gets a row tint `s.error_background` via `highlight_rows::<FailedLine>`. Gutter icons need an upstream gutter provider (plan 16 A2 table, "Gutter decoration provider"). Owner question Q3.
- **D8. Configurations:** auto one per detected framework ("PHPUnit · all") plus user entries from setting `zenith.test_runner.configurations`. "New configuration…" and "Edit configurations…" open the project settings file (`zed_actions::OpenProjectSettings`, `crates/zed_actions/src/lib.rs:49`) until UI-48 ships its dialog.
- **D9. Stack frames show `path:line` only.** JUnit text from PHPUnit gives no function per frame; the board's second column is dropped. Vendor frames: path contains `/vendor/` or `/node_modules/`.
- **D10. Error state shows no output snippet.** We do not read the terminal buffer; the banner + "Open terminal output" (focuses `terminal_panel::ToggleFocus`, looked up with `cx.build_action`, fork-findings.md:33) replace it.
- **D11. Shortcuts** are panel-context only (they would clash globally: `cmd-r` = `workspace::ToggleRightDock` `assets/keymaps/default-macos.json:736`, `cmd-shift-r` = `task::Spawn` `:791`). Board shortcuts are assumptions (NOTES.md g8): Q2.

## 4. Design → code mapping

| Board element | GPUI building block | Theme key / setting | Size |
|---|---|---|---|
| Panel | `impl Panel for TestsPanel` (pattern `zenith_problems.rs:746`) | bg `c.background` | default 260 px high, bottom dock |
| Toolbar | `h_flex()` | border-b `c.border` | h 36 (`px(36.)`), px 10, gap 6 |
| Config trigger | `zenith_ui::Select` in `ui::PopoverMenu` (`crates/ui/src/components/popover_menu.rs:128`) | UI-01 `.dd` | `T::H_BTN` |
| Config menu | `ui::ContextMenu::build` + `.header("Run configuration")` + `.toggleable_entry(..)` (`crates/zenith_title_bar/src/run.rs:471-503` shows the same calls) | upstream menu | upstream |
| Rerun | `ZButton::icon_only(id, IconName::Rerun, "Rerun", ZButtonVariant::Ghost)` + `KeyCaps::for_action(&Rerun, window)` | UI-01 | 24 |
| Rerun failed | `ZButton::secondary(id, "Rerun failed (3)").icon(IconName::HistoryRerun).key_hint("⇧⌘R")` | UI-01 | 24 |
| Stop | `ZButton::secondary(id, "Stop").icon(IconName::Stop).disabled(!running)` | UI-01 disabled = opacity .4 (board dashed border not in kit; accepted) | 24 |
| Failed only | `ZButton::ghost(..).icon(IconName::Filter)`; when on wrap: `div().bg(c.element_selected).rounded(T::R_CTL)` | `c.element_selected` | 24 |
| Sort | `ZButton::ghost(id, "Sort: status").icon(IconName::ChevronDown)` in `PopoverMenu` with 3 entries | | 24 |
| Separator | `div().w(px(1.)).h(px(18.)).bg(c.border_variant)` | `c.border_variant` | 1×18 |
| Summary pills | `zenith_ui::Badge::new("3 failed", Tone::Error)`, `Tone::Ok`, `Tone::Neutral` | UI-01 `.bdg` | 18 |
| Summary text | `Label::new(..).size(LabelSize::Custom(T::FS_SMALL)).color(Color::Muted)` | `c.text_muted` | |
| Stacked bar | `h_flex().w(px(260.)).h(px(6.)).rounded(px(4.)).bg(c.border)` with 3 children `w(relative(f))` | `s.success`, `s.error_border`, `c.text_placeholder` | 260×6 |
| Tree | `uniform_list("zenith-tests-rows", n, cx.processor(..))` (`crates/gpui/src/elements/uniform_list.rs:22`) of `ui::ListItem` (`crates/ui/src/components/list/list_item.rs:70`, `.indent_level` `:203`, `.toggle` `:213`, `.on_toggle` `:218`, `.on_click` `:172`) | selected `c.element_selected` | row `T::H_ROW` 24; tree `px(500.)` |
| Status icons | `Icon::new(IconName::Check).color(Color::Success)`, `IconName::XCircle` + `Color::Error`, `IconName::Dash` + `Color::Placeholder`, running: `zenith_ui::Spinner::new("Running")` | | `IconSize::Small` 14 |
| Durations | `Label::new("412 ms").buffer_font(cx).size(LabelSize::Custom(T::FS_SMALL)).color(Color::Placeholder)` | | |
| Details head | `h_flex().gap(px(8.))` + `Label` `T::FS_HEAD` semibold + `Badge::new("Failed", Tone::Error)` | | |
| Message | `Label::new(msg).buffer_font(cx).size(LabelSize::Custom(T::FS_SMALL)).color(Color::Error)` | `s.error` | |
| Expected / Actual | `h_flex()` 2 × `v_flex().flex_1().bg(c.editor_background)`; line `div().h(px(22.)).px(px(10.))` | removed `s.error_background` / `s.error`; added `s.success_background` / `s.success`; head bg `T::rgb(T::BG_FIELD)` | 22 per line |
| Caps labels | `Label::new("EXPECTED / ACTUAL").size(LabelSize::Custom(T::FS_CAPS)).weight(FontWeight::SEMIBOLD).color(Color::Placeholder)` | | |
| Show Diff / Debug test / Rerun test | `ZButton::primary(..).icon(IconName::Diff)`, `ZButton::secondary(..).icon(IconName::Debug)`, `ZButton::secondary(..).icon(IconName::Rerun).key_hint("⌘R")` | UI-01 | 24 |
| Frame row | `h_flex().id(..).h(px(22.)).cursor_pointer().on_click(..)` + `Label` underline (`.underline()`) | link `c.text_accent`; vendor `c.text_placeholder` + `Badge::new("vendor", Tone::Neutral)` | 22 |
| Running header | `zenith_ui::Spinner` + `Label` | | |
| Running progress | `zenith_ui::Progress::new(id, done/total, "Tests")` (`Tone::Error` once a test failed) or `Progress::indeterminate` when total unknown | UI-01 `.pb` | 4 high (board 6; kit wins) |
| Empty | `zenith_ui::EmptyState::new(IconName::ZenithListChecks, "No test framework detected").description(..).action(..)` | UI-01 | |
| Error | `zenith_ui::ZBanner::new(Tone::Error, "PHPUnit exited with code 255 and wrote no JUnit file.")` + text + buttons | UI-01 | |
| Status item | `StatusItemView` with `Icon XCircle` + `Label "3 tests failed"` `Color::Error`, click = focus panel | `s.error` | `T::FS_SMALL` |
| Failed line tint | `editor.highlight_rows::<FailedLine>(range, |cx| cx.theme().status().error_background, RowHighlightOptions::default(), cx)` (`editor.rs:9332`) | `s.error_background` | |

There is no `ArrowUpDown` icon (`crates/icons/src/icons.rs`); the Sort button uses `IconName::ChevronDown` trailing only. `FontWeight` is not in any prelude: `use gpui::FontWeight;`. Any element that calls `.role(..)`, `.aria_label(..)`, `.on_click(..)` or `.group_active(..)` needs `.id(..)` first (`StatefulInteractiveElement`, `crates/gpui/src/elements/div.rs:1353`, `role` `:1357`, `aria_label` `:1379`).

## 5. Build chunks

Gate preamble for every chunk (exact):
```
export CARGO_INCREMENTAL=0 DEVELOPER_DIR=/Applications/Xcode-27.2.0.app/Contents/Developer CARGO_TARGET_DIR=/Users/radiustheme/GithubRepos/zed/target
df -h ~        # stop if less than 30 GiB free
cargo check -p zenith
cargo nextest run -p zenith_test_runner
cargo clippy -p zenith_test_runner --tests -- -D warnings
```
Fork rule: README.md must start with the `> [!IMPORTANT]` review line (fork `CLAUDE.md`); add it if missing, never remove it.

### Chunk 46.1 — crate, model, JUnit parser

- Goal: `zenith_test_runner` exists, is linked by the umbrella, and turns a JUnit XML string into a `TestReport`.
- Files: NEW `crates/zenith_test_runner/{Cargo.toml,src/zenith_test_runner.rs,src/model.rs,src/junit.rs,src/fixtures/phpunit11.xml,src/fixtures/pest3.xml,src/fixtures/vitest.xml}`; EDIT root `Cargo.toml` (2 lines), `crates/zenith/Cargo.toml` (feature + dep), `crates/zenith/src/zenith.rs` (2 lines).
- Steps:
  1. From the fork root: `script/new-crate zenith_test_runner` (GPL default, `script/new-crate:22-33`).
  2. `crates/zenith_test_runner/Cargo.toml` `[dependencies]`: `anyhow`, `editor`, `gpui`, `language`, `menu`, `project`, `quick-xml`, `serde`, `serde_json`, `settings`, `task`, `ui`, `util`, `workspace`, `zed_actions`, `zenith_php_tools`, `zenith_ui` (all `.workspace = true`). `[dev-dependencies]`: copy `crates/zenith_problems/Cargo.toml` dev block, plus `tempfile.workspace = true`.
  3. Root `Cargo.toml`: after `    "crates/zenith_templates",` insert `    "crates/zenith_test_runner",`; after `zenith_templates = { path = "crates/zenith_templates" }` insert `zenith_test_runner = { path = "crates/zenith_test_runner" }`.
  4. `crates/zenith/Cargo.toml`: add `"test_runner"` to the `default` list; add `test_runner = ["dep:zenith_test_runner"]` under `[features]`; add `zenith_test_runner = { workspace = true, optional = true }`. `crates/zenith/src/zenith.rs` inside `pub fn init`, after the `zenith_menus::init(cx);` line: `#[cfg(feature = "test_runner")]` / `zenith_test_runner::init(cx);`.
  5. `src/model.rs`:
     ```rust
     use std::path::PathBuf;
     use gpui::SharedString;

     #[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
     pub enum TestStatus { Failed, Errored, Running, Queued, Passed, Skipped } // sort order = "Sort: status"

     #[derive(Clone, Debug, PartialEq)]
     pub struct Frame { pub path: PathBuf, pub line: u32, pub vendor: bool }

     #[derive(Clone, Debug, PartialEq, Default)]
     pub struct Failure {
         pub kind: String,          // JUnit `type` attribute, e.g. PHPUnit\Framework\ExpectationFailedException
         pub message: String,       // first message line
         pub expected: Vec<String>, // lines after "--- Expected" that start with "-" or " "
         pub actual: Vec<String>,   // lines that start with "+" or " "
         pub frames: Vec<Frame>,
         pub raw: String,           // full text, cut at MAX_FAILURE_BYTES
     }

     #[derive(Clone, Debug, PartialEq)]
     pub struct TestCase {
         pub name: SharedString,           // "test_expired_coupon_is_invalid"
         pub detail: Option<SharedString>, // "data set #0" or the skip message
         pub class: SharedString,          // group key
         pub file: Option<PathBuf>,
         pub line: Option<u32>,
         pub duration_ms: u64,
         pub status: TestStatus,
         pub failure: Option<Failure>,
     }

     #[derive(Clone, Debug, Default, PartialEq)]
     pub struct TestReport { pub classes: Vec<TestClass> }
     #[derive(Clone, Debug, PartialEq)]
     pub struct TestClass { pub name: SharedString, pub file: Option<PathBuf>, pub cases: Vec<TestCase> }

     #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
     pub struct Counts { pub passed: usize, pub failed: usize, pub skipped: usize, pub total: usize, pub duration_ms: u64 }
     ```
     plus `impl TestReport { pub fn counts(&self) -> Counts; pub fn failed(&self) -> impl Iterator<Item = &TestCase>; }` and `impl TestClass { pub fn status(&self) -> TestStatus /* worst of its cases */; pub fn duration_ms(&self) -> u64; }`. `Errored` counts as failed.
  6. `src/junit.rs`: `pub fn parse_junit(xml: &str, root: &Path) -> anyhow::Result<TestReport>`.
     - `let mut reader = quick_xml::Reader::from_str(xml);` loop `reader.read_event()?` until `Event::Eof`.
     - Keep a stack of open `testsuite` names. On `Event::Start(e)` / `Event::Empty(e)` with `e.local_name().as_ref() == b"testcase"`: read attributes with `e.try_get_attribute("name")?` etc. (pattern `crates/mermaid_render/src/render.rs:655-661`): `name`, `class` (PHPUnit), `classname` (Vitest), `file`, `line`, `time` (seconds, f64 → `(t * 1000.0).round() as u64`). Group key = `class`, else `classname`, else top of the suite stack, else `"(no class)"`.
     - Data sets: if `name` contains `" with data set "` split there: `name` = left, `detail` = `"data set " + right` (PHPUnit `test_x with data set #0`).
     - Inside a testcase: `failure` → `Failed`, `error` → `Errored`, `skipped` → `Skipped` (its `message` attribute becomes `detail`). Collect text from `Event::Text(t)` (`t.decode()?`, `crates/mermaid_render/src/postprocess/strip_foreignobject.rs:52`), `Event::CData(c)` (`c.decode()?`) and `Event::GeneralRef(r)`: `if r.is_char_ref() { r.resolve_char_ref()? }` else `quick_xml::escape::resolve_predefined_entity(&r.decode()?)` (quick-xml 0.41 reports `&lt;` as its own event; forgetting this drops `<` and `>` from messages).
     - Paths: `file` attribute absolute; make it relative display later, keep absolute in `TestCase.file`. Apply path mappings in chunk 46.3, not here.
     - Caps: `const MAX_CASES: usize = 100_000;` once reached, stop adding cases and return what was read. `const MAX_FAILURE_BYTES: usize = 64 * 1024;` cut `raw` at a char boundary (`raw.floor_char_boundary(MAX)` is unstable: use `let mut end = MAX; while !raw.is_char_boundary(end) { end -= 1 }`).
     - Classes keep first-seen order; cases keep file order.
  7. `src/junit.rs`: `pub(crate) fn parse_failure_text(kind: &str, text: &str) -> Failure`:
     - Lines = `text.lines()`. Skip a first line that contains `"::"` and no space (PHPUnit repeats `Class::method`).
     - `message` = first remaining non-empty line, trimmed.
     - Diff: find a line equal to `--- Expected` and a later `+++ Actual`; after it skip one `@@ @@` line; until the first blank line: `-x` → expected `x`, `+x` → actual `x`, ` x` → both.
     - Frames: every trailing line `l` where `l.trim().rsplit_once(':')` gives `(path, n)`, `n.parse::<u32>()` is ok and `path` ends with `.php`, `.js`, `.ts`, `.mjs`, `.cjs`, `.jsx`, `.tsx` → `Frame { vendor: path.contains("/vendor/") || path.contains("/node_modules/") }`. Jest style `at fn (path:line:col)`: strip a trailing `)` and the `:col` first, then the same rule.
  8. `src/zenith_test_runner.rs`: `mod junit; pub mod model; pub fn init(_cx: &mut gpui::App) {}` (filled in 46.4).
  9. Fixtures: write by hand from the shapes above; `phpunit11.xml` must contain a nested data-set suite, one failure with the `--- Expected` diff block, one `&lt;` entity, one `<skipped/>`, and absolute frame paths with one under `/vendor/`.
- Tests (`#[cfg(test)] mod tests` in `junit.rs`, plain `#[test]`):
  - `parses_phpunit_counts`: fixture → `counts()` == `Counts { passed: 2, failed: 1, skipped: 1, total: 4, .. }` (match the fixture you wrote).
  - `data_set_becomes_detail`: case `"test_expired_coupon_is_invalid"` has `detail == Some("data set #0")`.
  - `entity_is_kept`: message contains `"<422>"` when the XML had `&lt;422&gt;`.
  - `diff_split`: expected == `["  {", "\"status\": 422,", "  }"]`-style literal from the fixture; actual likewise.
  - `vendor_frame_flagged`: last frame `vendor == true`, first `false`, first line == 45.
  - `malformed_xml_is_err`: `parse_junit("<testsuite><testcase", root)` returns `Err`, does not panic.
  - `case_cap`: a generated XML with `MAX_CASES + 5` testcases yields exactly `MAX_CASES` cases.
- Commit: `feat(zenith_test_runner): crate, test model and JUnit parser`
- Done when: the 7 tests pass and `cargo check -p zenith` is green.

### Chunk 46.2 — settings, detection, command builder

- Goal: know which frameworks a worktree has and build the exact command line for a run.
- Files: EDIT `crates/settings_content/src/zenith.rs`; NEW `crates/zenith_test_runner/src/settings.rs`, `src/detect.rs`, `src/command.rs`.
- Steps:
  1. `crates/settings_content/src/zenith.rs`: in `ZenithSettingsContent` after the `open_project` field add
     ```rust
     /// Settings for the Tests tool window.
     pub test_runner: Option<ZenithTestRunnerSettingsContent>,
     /// Container path prefix to project-relative prefix, e.g. {"/var/www/html": "."}.
     /// Used by the Tests tool window, coverage and the profiler (UI-46, UI-47).
     pub path_mappings: Option<std::collections::BTreeMap<String, String>>,
     ```
     and at the end of the file:
     ```rust
     /// Settings for the Tests tool window.
     #[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema, MergeFrom)]
     pub struct ZenithTestRunnerSettingsContent {
         /// Whether the Tests tool window is offered. Default: true
         pub enabled: Option<bool>,
         /// Extra run configurations shown above the detected ones.
         pub configurations: Option<Vec<ZenithTestConfigurationContent>>,
     }
     #[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema, MergeFrom)]
     pub struct ZenithTestConfigurationContent {
         pub name: String,
         pub framework: ZenithTestFramework,
         /// Project-relative directory or file. Unset: the whole project.
         pub path: Option<String>,
         /// Overrides the binary, e.g. "vendor/bin/phpunit" or "npx vitest run".
         pub command: Option<String>,
         /// Prepended to the command, e.g. "docker compose exec -T app".
         pub prefix: Option<String>,
     }
     #[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema, MergeFrom)]
     #[serde(rename_all = "snake_case")]
     pub enum ZenithTestFramework { Phpunit, Pest, Jest, Vitest }
     ```
     (enum pattern `zenith.rs:74-76`; `Vec<T: Clone>` and `BTreeMap` merge impls `crates/settings_content/src/merge_from.rs:75`, `:105`.) Do not touch `assets/settings/default.json`: missing = default, as `LaravelSettings` does (`crates/zenith_laravel/src/setup.rs:66-79`).
  2. `src/settings.rs`: `#[derive(Clone, Debug, PartialEq, RegisterSetting)] pub struct TestRunnerSettings { pub enabled: bool, pub configurations: Vec<ZenithTestConfigurationContent>, pub path_mappings: Vec<(String, String)> }` with `impl Settings` copying `crates/zenith_laravel/src/setup.rs:66-79` (`enabled` default true; `path_mappings` from `content.zenith.path_mappings`, the top-level key, not from `test_runner`). Sort `path_mappings` longest container prefix first.
  3. `src/detect.rs`: `pub fn detect(root: &Path) -> Vec<Framework>` (sync, call it from `cx.background_spawn`): `root.join("vendor/bin/pest").is_file()` → Pest; `vendor/bin/phpunit` → PHPUnit; `zenith_php_tools::read_regular(&root.join("package.json"), 1024 * 1024)` → `serde_json::from_slice::<serde_json::Value>`; look in `devDependencies` and `dependencies` objects for keys `"vitest"` and `"jest"`. Order: Pest, PHPUnit, Vitest, Jest. `pub enum Framework { Phpunit, Pest, Jest, Vitest }` with `fn label(self) -> &'static str` ("PHPUnit", "Pest", "Jest", "Vitest") and `fn default_command(self) -> &'static str` ("vendor/bin/phpunit", "vendor/bin/pest", "npx jest", "npx vitest run") and `fn badge(self) -> (&'static str, u32)` (("U", T::LANG_PHP) for both PHP ones, ("J", T::LANG_JS) for both JS ones).
  4. `src/command.rs`:
     ```rust
     pub struct RunSpec { pub program: String, pub args: Vec<String>, pub report: PathBuf, pub live: Option<PathBuf> }
     pub enum Filter { All, Tests(Vec<(String /*class*/, String /*name*/)>) }
     pub fn build(config: &TestConfig, filter: &Filter, report: &Path, live: &Path) -> RunSpec
     ```
     `program` = first word of `prefix` if set, else first word of `command`; `args` = remaining words of prefix, then of command, then framework flags, then `config.path`. Split words on ASCII whitespace only (no quoting support; documented `shortcut:` comment). Report paths passed to the tool are rewritten through the reverse path mapping when `prefix` is set (host `<root>/.zenith/test-reports/x.xml` → container `/var/www/html/.zenith/test-reports/x.xml`).
     Flags: PHPUnit and Pest `--log-junit <report>` and `--log-teamcity <live>`; Vitest `--reporter=junit --outputFile=<report>` (live = None); Jest `--json --outputFile=<report>` (live = None).
     Filter (Rerun failed / Rerun test): PHPUnit/Pest: two args `--filter` and the method names joined with `|`, each name with every char of `\ ^ $ . | ? * + ( ) [ ] { }` escaped by a backslash, e.g. `["--filter", "test_a|test_b"]` (method names only; PHPUnit treats the value as a pattern). Jest/Vitest: `-t` with the same escaped `|` join.
- Tests (`#[test]`):
  - `detects_pest_before_phpunit` (tempfile dir with both binaries) → `[Pest, Phpunit]`.
  - `detects_vitest_in_dev_dependencies` → `[Vitest]`.
  - `bad_package_json_is_ignored` (content `"{"`) → `[]`.
  - `phpunit_args`: config `path = Some("tests/Feature")`, Filter::All → args == `["--log-junit", "<report>", "--log-teamcity", "<live>", "tests/Feature"]` (literal strings with the temp paths).
  - `prefix_maps_report_path`: prefix `"docker compose exec -T app"`, mapping `/var/www/html` → `.` → program `"docker"`, report arg starts with `/var/www/html/.zenith/test-reports/`.
  - `filter_escapes`: names `["a.b", "c"]` → arg `"a\\.b|c"`.
- Gate: add `-p settings_content` to `nextest`.
- Commit: `feat(zenith_test_runner): settings, framework detection and command builder`
- Done when: tests pass; a user `settings.json` with `"zenith": {"test_runner": {"enabled": false}}` validates (no schema error in the settings editor).

### Chunk 46.3 — Jest JSON parser and path mapping

- Goal: Jest results and container paths become the same `TestReport`.
- Files: NEW `src/jest.rs`, `src/fixtures/jest.json`; EDIT `src/model.rs` (add `pub fn map_paths(&mut self, mappings: &[(String, String)], root: &Path)`).
- Steps:
  1. `parse_jest(json: &str) -> anyhow::Result<TestReport>`: `serde_json::from_str::<serde_json::Value>`; for each `testResults[]` (file = `name`), each `assertionResults[]`: class = `ancestorTitles.join(" › ")` or the file name, `name` = `title`, `status` "passed" / "failed" / "pending" / "skipped" / "todo", `duration` ms, failure = `failureMessages.join("\n")` → `parse_failure_text("", ..)`. Jest prints `Expected:` / `Received:` lines: in `parse_failure_text` also fill `expected` from a line starting `Expected:` and `actual` from `Received:` when no `--- Expected` block exists.
  2. `map_paths`: for every `file` and `Frame.path` that starts with a container prefix, replace it with `root.join(host_prefix)` and normalise `.` (`root.join(".").join("tests/x")` → strip `/./`).
- Tests: `parses_jest_counts`, `jest_expected_received`, `maps_container_frames` (`/var/www/html/app/X.php:3` → `<root>/app/X.php`), `unmapped_paths_unchanged`.
- Commit: `feat(zenith_test_runner): Jest JSON results and container path mapping`

### Chunk 46.4 — panel shell: config menu, runs, tree, empty and error states

- Goal: the Tests tool window runs a configuration in a terminal tab and shows the finished tree.
- Files: NEW `src/panel.rs`, `src/runner.rs`; EDIT `src/zenith_test_runner.rs`, `assets/keymaps/zenith.json`.
- Steps:
  1. Actions in `src/zenith_test_runner.rs`:
     ```rust
     gpui::actions!(zenith_test_runner, [
         /// Toggles focus on the Tests tool window.
         ToggleFocus,
         /// Runs the selected test configuration.
         Run,
         /// Runs the last test run again.
         Rerun,
         /// Runs only the tests that failed in the last run.
         RerunFailed,
         /// Runs the selected test in the Tests tool window.
         RerunSelected,
         /// Stops the running tests.
         Stop,
         /// Shows only failed tests.
         ToggleFailedOnly,
         /// Debugs the selected test.
         DebugSelected,
     ]);
     ```
     `init(cx)`: `TestRunnerSettings::register(cx);` then `cx.observe_new(|workspace: &mut Workspace, window, cx| { ... })` exactly like `crates/zenith_problems/src/zenith_problems.rs:51-77`: register `ToggleFocus` → `workspace.toggle_panel_focus::<TestsPanel>(window, cx)`; if `TestRunnerSettings::get_global(cx).enabled`, `let panel = cx.new(|cx| TestsPanel::new(workspace, window, cx)); workspace.add_panel(panel, window, cx);`.
  2. `src/runner.rs`: state owned by the panel.
     ```rust
     pub enum RunState {
         Idle,
         NoFramework,
         Untrusted,
         Running { config: TestConfig, started: std::time::Instant, live: LiveProgress, task_id: task::TaskId },
         Finished { config: TestConfig, report: TestReport, finished_at: SharedString },
         ReportMissing { config: TestConfig, exit_code: Option<i32>, report: PathBuf },
         ParseError { config: TestConfig, message: String },
     }
     ```
     `fn start(panel: &mut TestsPanel, filter: Filter, window, cx)`:
     a. Pick the worktree root: first visible worktree (`project.read(cx).visible_worktrees(cx).next()`), `root = worktree.read(cx).abs_path()` (`crates/worktree/src/worktree.rs:887`).
     b. `if !zenith_php_tools::worktree_trusted(&project, worktree_id, cx) { state = Untrusted; return }`.
     c. `run_id = format!("{:x}", std::time::SystemTime::now().duration_since(UNIX_EPOCH)?.as_millis())`; dir = `root/.zenith/test-reports`; in `cx.background_spawn`: `std::fs::create_dir_all(&dir)`, write `dir/.gitignore` = `"*\n"` if missing, remove `*.xml`/`*.json`/`*.teamcity` older than the newest 5 (keep the folder small).
     d. `spec = command::build(..)`; `SpawnInTerminal { id: TaskId(format!("zenith-tests-{run_id}")), label: config.name.clone(), full_label: config.name.clone(), command: Some(spec.program), args: spec.args, command_label: <program + args joined>, cwd: Some(root.to_path_buf()), use_new_terminal: false, allow_concurrent_runs: false, reveal: RevealStrategy::NoFocus, reveal_target: RevealTarget::Dock, hide: HideStrategy::Never, shell: task::Shell::System, show_summary: true, show_command: true, show_rerun: false, ..Default::default() }` (fields `crates/task/src/task.rs:41-79`, enums `crates/task/src/task_template.rs:103-139`).
     e. `let exit = workspace.update(cx, |ws, cx| ws.spawn_in_terminal(spawn, window, cx));` then `cx.spawn_in(window, async move |this, cx| { let status = exit.await; let parsed = cx.background_spawn(read_and_parse(report_path, framework, root, mappings)).await; this.update(cx, |this, cx| this.finish(status, parsed, cx)) })`. Store the returned `Task` in `self.run_task` (a dropped Task cancels).
     f. `read_and_parse`: `zenith_php_tools::read_regular(&report, 64 * 1024 * 1024)`; `None` → `ReportMissing { exit_code: status.and_then(|s| s.ok()).and_then(|s| s.code()) }`; bytes → `String::from_utf8_lossy` → `parse_junit` or `parse_jest` → `map_paths`; `Err(e)` → `ParseError { message: e.to_string() }`.
     g. `stop`: copy `crates/zenith_title_bar/src/run.rs:281-299` matching `TaskId(format!("zenith-tests-{run_id}"))`.
  3. `src/panel.rs` `TestsPanel`: fields `workspace: WeakEntity<Workspace>`, `project: Entity<Project>`, `focus_handle`, `configs: Vec<TestConfig>`, `selected_config: usize`, `state: RunState`, `rows: Vec<Row>` (flattened visible tree), `selected_row: Option<usize>`, `collapsed: HashSet<SharedString>`, `failed_only: bool`, `sort: Sort { Status, Name, Duration }`, `scroll: UniformListScrollHandle`, `run_task: Option<Task<()>>`, `detect_task: Option<Task<()>>`.
     - `impl Panel`: copy `zenith_problems.rs:746-800`; `persistent_name` "Tests Panel", `panel_key` "TestsPanel", `DockPosition::Bottom`, `default_size` `px(260.)`, `icon` `IconName::ZenithListChecks`, `icon_tooltip` "Tests", `icon_label` = failed count when > 0, `toggle_action` `ToggleFocus`, `activation_priority` `const ACTIVATION_PRIORITY: u32 = 21;` with the test from `crates/zenith_laravel/src/laravel_panel.rs:1023-1026` (taken: 0, 1, 2, 3, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 99).
     - `TestsPanel::new` starts detection: `cx.background_spawn(async move { detect(&root) })` → `configs` = settings configurations then one `TestConfig { name: format!("{} · all", fw.label()), framework, path: None, command: None, prefix: None }` per detected framework; empty → `RunState::NoFramework`.
     - Rows: `enum Row { Class(usize), Case(usize, usize) }` rebuilt by `fn rebuild_rows(&mut self)` from `report`, `collapsed`, `failed_only` (keep classes with any failed case and only failed cases), `sort`.
     - Render: `v_flex().key_context("TestsPanel").track_focus(&self.focus_handle)` + `.on_action(cx.listener(..))` for every action + toolbar + summary row (only in `Finished`) + body: `h_flex()` of tree `div().w(px(500.)).border_r_1().border_color(c.border)` and details (chunk 46.5; in this chunk an empty `div().flex_1()`).
     - Body by state: `NoFramework` → `EmptyState::new(IconName::ZenithListChecks, "No test framework detected").description("Zenith looks for vendor/bin/phpunit, vendor/bin/pest and Jest or Vitest in package.json. Nothing found in <root name>.")` with two actions: `ZButton::primary("tests-set-command", "Set command in settings")` → `window.dispatch_action(Box::new(zed_actions::OpenProjectSettings), cx)`; `ZButton::secondary("tests-run-task", "Run a task instead")` → `window.dispatch_action(zed_actions::Spawn::modal().boxed_clone(), cx)` (pattern `run.rs:385`). `Untrusted` → `EmptyState` "Trust this folder to run tests". `ReportMissing` → header row (`IconName::XCircle` + "Report could not be read"), `ZBanner::new(Tone::Error, format!("{} exited with code {} and wrote no {} file.", fw.label(), code_or_unknown, if jest {"JSON"} else {"JUnit"}))`, text `format!("Expected {}. The test process most likely crashed before reporting (a fatal error in a bootstrap file).", report_rel)`, buttons "Open terminal output" (`cx.build_action("terminal_panel::ToggleFocus", None)`) and "Rerun" + `KeyCap`. `ParseError` → same with "Report could not be parsed: {message}".
     - Config menu: `PopoverMenu::new("tests-config").trigger(Select::new("tests-config-trigger", "Run configuration", label)).menu(move |window, cx| Some(ContextMenu::build(window, cx, |menu, _, _| menu.header("Run configuration") ... .separator().entry("New configuration…", None, ..).action("Edit configurations…", Box::new(zed_actions::OpenProjectSettings)))))`; each config row `toggleable_entry(name, selected, IconPosition::Start, None, handler)` (same calls as `run.rs:471-503`). The board's right-hand command text is dropped: `ContextMenu` entries have no secondary text (§8 R6).
  4. `assets/keymaps/zenith.json`, append before the final `]`:
     ```json
     {
       "context": "TestsPanel",
       "bindings": {
         "cmd-r": "zenith_test_runner::Rerun",
         "cmd-shift-r": "zenith_test_runner::RerunFailed",
         "cmd-.": "zenith_test_runner::Stop",
         "up": "menu::SelectPrevious",
         "down": "menu::SelectNext",
         "left": "menu::SelectParent",
         "right": "menu::SelectChild",
         "enter": "menu::Confirm"
       }
     }
     ```
     Leave the `Workspace` block OUT: `cmd-shift-t` is `pane::ReopenClosedItem` (`assets/keymaps/default-macos.json:750`). No global key until the owner picks one (Q2). `menu::SelectParent` / `SelectChild` exist (`crates/menu/src/menu.rs:30-32`): handle them with `on_action` (left = collapse the selected class or jump to its class row; right = expand).
- Tests (`#[gpui::test]`, fixture like `crates/zenith_problems/src/zenith_problems.rs:863-905` with `FakeFs`; the run itself is not spawned in tests: call `panel.set_report(report, cx)` (a `#[cfg(test)] pub(crate) fn` that sets `RunState::Finished` and rebuilds rows)):
  - `panel_is_registered` → `workspace.panel::<TestsPanel>(cx).is_some()`.
  - `failed_only_keeps_failed_rows`: fixture report (2 classes, 1 failure) → rows == `[Class(0), Case(0, 1)]`.
  - `collapse_hides_cases` and `down_key_moves_selection` (simulate `down`, assert `selected_row == Some(1)`).
  - `no_framework_state`: empty FakeFs root, run `cx.run_until_parked()` → `matches!(state, RunState::NoFramework)` (detection runs on the real fs path `/p` which does not exist on disk → empty → NoFramework).
  - `report_missing_message`: `panel.finish(Some(Ok(exit_status_with_code(255))), Err(missing), cx)` → rendered text contains `"exited with code 255"` (use `ExitStatus::from_raw(255 << 8)` from `std::os::unix::process::ExitStatusExt`).
- Commit: `feat(zenith_test_runner): Tests tool window, run configurations and result tree`
- Done when: in the app, a Laravel project with PHPUnit shows "PHPUnit · all", Run opens a terminal tab, and on exit the tree fills.

### Chunk 46.5 — details pane, Show Diff, open frame, failed-line tint

- Goal: selecting a test shows the board's right pane; frames open files.
- Files: NEW `src/details.rs`; EDIT `src/panel.rs`.
- Steps:
  1. `fn render_details(case: &TestCase, root: &Path, window, cx) -> AnyElement` following §1.4 and §4. Expected / Actual block only when `failure.expected` or `failure.actual` is non-empty. Lines starting with `-` in expected get the removed style, `+` in actual the added style, others `c.text`.
  2. Frame click: `open(workspace, frame.path.clone(), Some(frame.line), window, cx)` copied from `crates/zenith_laravel/src/laravel_panel.rs:391-417` (1-based line → `Point::new(line - 1, 0)`). Displayed path = path relative to `root` (`path.strip_prefix(root)`), else absolute.
  3. Failed-line tint: after a run finishes, for every failed case take its first non-vendor frame; for each open editor whose buffer file abs path equals it: `editor.update(cx, |e, cx| { e.clear_row_highlights::<FailedLine>(); e.highlight_rows::<FailedLine>(anchor_range, |cx| cx.theme().status().error_background, RowHighlightOptions::default(), cx) })` (`crates/editor/src/editor.rs:9332`, `:9442`; anchors via `buffer.read(cx).snapshot(cx).anchor_before(Point::new(line - 1, 0))..anchor_before(Point::new(line, 0))`). Also on `cx.observe_new::<Editor>` for editors opened later (pattern `crates/zenith_http/src/gutter.rs:35-50`). Clear all on the next run start. `struct FailedLine;`.
  4. Show Diff: `let text = format!("--- Expected\n+++ Actual\n@@ @@\n{}\n", lines)`; `let language = project.read(cx).languages().language_for_name("Diff")` (`crates/language/src/language_registry.rs:636`) awaited in `cx.spawn_in`; `let buffer = project.update(cx, |p, cx| p.create_local_buffer(&text, language.ok(), false, cx))` (`crates/project/src/project.rs:3235`; remote projects panic there, so hide Show Diff when `project.read(cx).is_remote()`); `let editor = cx.new(|cx| { let mut e = Editor::for_buffer(buffer, Some(project), window, cx); e.set_read_only(true); e })` (`editor.rs:1881`, `:3451`); `workspace.add_item_to_active_pane(Box::new(editor), None, true, window, cx)` (`crates/workspace/src/workspace.rs:5166`).
  5. Rerun test (`RerunSelected`): `Filter::Tests(vec![(class, name)])`. Debug test: chunk 46.7.
- Tests: `details_show_message_and_frames` (render to `VisualTestContext`, assert the debug text contains `"OrderControllerTest.php:45"`), `diff_block_hidden_without_diff`, `failed_line_highlighted` (open `/p/tests/A.php` in a real `Editor` on FakeFs, set a report whose frame points there, assert `editor.read(cx).highlighted_rows::<FailedLine>(cx).count() == 1`, accessor `crates/editor/src/editor.rs:9447`).
- Commit: `feat(zenith_test_runner): failure details, stack frames and Show Diff`

### Chunk 46.6 — live progress, Stop, Rerun failed, status item

- Goal: board strip state 1 and the toolbar buttons work while running.
- Files: NEW `src/teamcity.rs`, `src/status.rs`; EDIT `src/runner.rs`, `src/panel.rs`.
- Steps:
  1. `teamcity.rs`: `pub fn parse_line(line: &str) -> Option<TcEvent>`; lines look like `##teamcity[testFinished name='x' duration='5' flowId='1']`. Strip the `##teamcity[` prefix and `]` suffix; first word = event; then `key='value'` pairs where the value escape is `|` + one of `' | n r [ ]` (`|n` → `\n`). Events used: `testCount count`, `testStarted name`, `testFinished name duration`, `testFailed name message`, `testIgnored name message`, `testSuiteStarted name`. Unknown → `None`. Cap a line at 64 KiB.
  2. `LiveProgress { total: Option<usize>, done: usize, passed: usize, failed: usize, recent: VecDeque<(SharedString, TestStatus, u64)> /* last 3 */, current: Option<SharedString> }`.
  3. In `runner::start`, when `spec.live` is Some, also spawn a poller: `loop { cx.background_executor().timer(Duration::from_millis(250)).await; read new bytes from offset (std::fs::File + seek, in background_spawn); split on '\n', keep the partial last line; feed parse_line; this.update(..) }`; stop when the run task ends (keep the poller `Task` in the `Running` state so it drops with it).
  4. Running render: header `Spinner` + `format!("Running · {}", config.name)` + Stop `ZButton::secondary("tests-stop", "Stop").icon(IconName::Stop).key_hint("⌘.")`; badges `format!("▸ {done} / {total}")` (`Tone::Info`), passed (`Tone::Ok`), failed (`Tone::Error`), elapsed seconds `format!("{:.1} s")` (re-render with a 100 ms timer only while running); `Progress::new(..)` or `Progress::indeterminate(..)` when `total` is None; recent rows; `format!("{} queued", total - done)`.
  5. Toolbar: Rerun = rerun the last `(config, filter)`; Rerun failed = `Filter::Tests(report.failed())`, disabled when none; Stop disabled unless `Running`.
  6. `status.rs`: `TestsStatusItem` (`impl StatusItemView`, `set_active_pane_item` no-op) shows `IconName::XCircle` + `"{n} tests failed"` in `Color::Error` only when the last report has failures; click → `ToggleFocus`. Add it in `init` with `workspace.status_bar().update(cx, |bar, cx| bar.add_left_item(item, window, cx))` (`crates/zenith_agent_review/src/status.rs:32`). It observes the panel entity (`cx.observe(&panel, ..)`).
- Tests: `teamcity_escapes` (`name='a|'b|nc'` → `a'b\nc`), `teamcity_counts` (feed 5 fixture lines → `done 2, failed 1, total Some(46)`), `stop_disabled_when_idle`, `status_item_hidden_when_green`.
- Commit: `feat(zenith_test_runner): live TeamCity progress, stop, rerun failed and status item`

### Chunk 46.7 — Debug test

- Goal: "Debug test" starts an Xdebug session running that one test.
- Files: EDIT `src/panel.rs`, `src/command.rs`.
- Steps:
  1. PHP only (PHPUnit, Pest). Scenario per `docs/src/languages/php.md:183-188`:
     ```rust
     let scenario = task::DebugScenario {
         adapter: "Xdebug".into(),
         label: format!("Debug {}", case.name).into(),
         build: None,
         config: serde_json::json!({
             "request": "launch",
             "program": framework.default_command(),     // or the config's command
             "args": ["--filter", escaped_name],
             "cwd": root.to_string_lossy(),
         }),
         tcp_connection: None,
     };
     workspace.start_debug_session(scenario, task::TaskContext::default().into(), None, Some(worktree_id), window, cx);
     ```
     (`crates/task/src/debug_format.rs:265-282`, `crates/workspace/src/tasks.rs:207`; `.into()` as in `crates/zenith_title_bar/src/run.rs:443`.) A config with `prefix` (container) cannot be launched this way: disable the button with tooltip "Debugging inside a container needs a listening Xdebug configuration (Run > Debug configurations)".
  2. Jest / Vitest: button disabled, tooltip "Debug is available for PHPUnit and Pest" (Q4).
- Tests: `debug_scenario_for_phpunit` (pure fn `debug_scenario(&config, &case, root) -> Option<DebugScenario>`; assert `config["args"] == json!(["--filter", "test_x"])`), `no_debug_for_jest` → `None`.
- Commit: `feat(zenith_test_runner): debug a single test with Xdebug`

### Chunk 46.8 — accessibility pass

- Goal: every control is keyboard reachable and named.
- Files: EDIT `src/panel.rs`, `src/details.rs`.
- Steps: tree rows `.aria_role(Role::TreeItem)` + `.aria_label("{name}, {status word}, {ms} ms")` (`list_item.rs:109`, `:117`); tree container `div().id("tests-tree").role(Role::Tree)`; status never by colour alone (icon shape differs: Check / XCircle / Dash); stacked bar `div().id("tests-bar").role(Role::Image).aria_label("41 passed, 3 failed, 2 skipped")` (`div.rs:1357`, `:1379`, both need `.id`); frame rows `h_flex().id(("frame", ix)).role(Role::Link).tab_index(0)` (`div.rs:833`) with an `on_action(menu::Confirm)` handler that opens the frame; every icon-only button has a tooltip (`ui::Tooltip::text`). Key tests that press Space/Enter on a focused control must send the key-up too: `cx.simulate_keystrokes("space"); cx.simulate_event(gpui::KeyUpEvent { keystroke: gpui::Keystroke::parse("space").unwrap() });` (pattern `crates/zenith_deploy/src/dialog.rs:4357-4359`); `simulate_keystrokes` alone sends only KeyDown.
- Tests: `tree_rows_have_labels` (inspect the a11y label of row 1 equals `"test_store_rejects_invalid_coupon, failed, 48 ms"` via a pure `fn row_label(..) -> String` unit test).
- Commit: `feat(zenith_test_runner): roles and labels for the Tests tool window`
- Reviewers: accessibility-engineer (UI), security-engineer (46.4: process spawn, report path, trust), code-reviewer (all).

## 6. Upstream hooks

| File | Anchor line | Inserted line(s) | Why it cannot live in a zenith crate |
|---|---|---|---|
| `Cargo.toml` | `    "crates/zenith_templates",` | `    "crates/zenith_test_runner",` | workspace `members` is explicit |
| `Cargo.toml` | `zenith_templates = { path = "crates/zenith_templates" }` | `zenith_test_runner = { path = "crates/zenith_test_runner" }` | `[workspace.dependencies]` |

Fork files edited (not upstream): `crates/settings_content/src/zenith.rs` (forces a `settings_content` rebuild, about 2.5 h for a release bundle, fork-findings.md:42), `crates/zenith/Cargo.toml`, `crates/zenith/src/zenith.rs`, `assets/keymaps/zenith.json`. `Cargo.lock` changes automatically.

## 7. Visual acceptance

Owner ticks against `47-test-runner.png` on a screenshot of `cargo run` with a Laravel project that has a failing PHPUnit test:
- [ ] Tests window docks bottom; rail icon is the list-check icon; ⌘⇧T (if bound, Q2) focuses it.
- [ ] Toolbar 36 px high; config trigger shows "PHPUnit · all"; Rerun, "Rerun failed (N)" with ⇧⌘R keycap, Stop disabled at rest.
- [ ] Summary row: red "N failed", green "N passed", grey "N skipped" pills; "N tests · X s · finished HH:MM:SS"; 260 px bar with green, red, grey parts.
- [ ] Tree 500 px wide, 24 px rows, class rows bold with "x failed · y passed", durations right in mono; failed names red; selection blue (`c.element_selected`).
- [ ] Failed only shows only failing classes and tests; Sort: status puts failed first.
- [ ] Details: name + red "Failed" pill + ms; red mono message; Expected / Actual two columns with red and green rows (when the failure has a diff); Show Diff opens a Diff tab; frames are blue underlined, vendor frames grey with a "vendor" pill; clicking a frame opens file:line.
- [ ] The failing line in the open test file has a red row tint.
- [ ] While running: spinner header, "▸ done / total", pills, progress bar, last 3 tests, "N queued"; Stop ⌘. stops the terminal task.
- [ ] Empty project: "No test framework detected" with both buttons.
- [ ] Delete the report mid-run (or break bootstrap): red banner "PHPUnit exited with code 255 and wrote no JUnit file." and "Open terminal output" focuses the terminal.
- [ ] Status bar shows "✕ N tests failed" in red; it disappears after a green run.
- [ ] Keyboard walk: Tab from the config trigger → Rerun → Rerun failed → Stop → Failed only → Sort → tree; ↑/↓ move the selection; ←/→ collapse/expand; Enter on a frame opens it; ⌘R reruns; every focused control shows the 2 px blue ring.

## 8. Risks and pitfalls

- R1. **Dropped tasks.** The `Task` from `spawn_in_terminal` and the poller must be stored in the panel; `let _ = ...` cancels the run's completion handling.
- R2. **Re-entrancy.** Never call `workspace.update` inside `panel.update` from a workspace action handler; actions registered on the workspace receive `&mut Workspace` already, use `workspace.panel::<TestsPanel>(cx)` then `panel.update`.
- R3. **Main thread.** `detect`, report reads and parsing run in `cx.background_spawn`; a 50 MB JUnit parse must never run in `update`.
- R4. **quick-xml entities.** Version 0.41 splits `&lt;` into `Event::GeneralRef`; ignoring it silently loses characters (test `entity_is_kept`).
- R5. **Trust and paths.** Never run anything for an untrusted worktree. Never pass report paths from settings into the shell unescaped: report paths are generated by us; user `command`/`prefix` are split on whitespace and passed as args, never as one shell string (`Shell::System` still runs them through the shell: keep `show_command: true` so the user sees exactly what runs).
- R6. **ContextMenu has no right-aligned secondary text**; the board's command column is dropped. Do not build a custom menu for it.
- R7. **Data-set names** differ by PHPUnit major (`with data set #0` vs `with data set "name"`); the split keeps whatever follows.
- R8. **Report folder in the project**: if `.gitignore` creation fails, still run, but log it; never delete files outside `.zenith/test-reports`.
- R9. **Settings content edit** recompiles almost everything; batch chunk 46.2 with other `settings_content` work if possible.

## 9. Builder prompt (paste-ready)

```
You are a Rust/GPUI implementer on Zenith, a fork of the Zed editor.
Repo: /Users/radiustheme/GithubRepos/zed. Start from branch `develop`; create `ui/46-test-runner`.
Follow the plan file UI-46-test-runner.md (in the ui-plans folder you were given), chunk 46.1 only.
Rules:
- New code goes in crates/zenith_test_runner (GPL-3.0-or-later). Upstream files: only the 2 root Cargo.toml lines in §6.
- Use only APIs the plan cites with file:line. If one does not compile, stop and report the error; do not invent another API.
- Shortcuts go in assets/keymaps/zenith.json only; never edit upstream keymaps.
- Nothing user-visible may say "Zed".
- README.md must start with the `> [!IMPORTANT]` review line; add it if missing, never remove it.
- Never push, never edit upstream files beyond §6, never delete, skip or weaken tests.
Gates (run unpiped, report each exit code):
  export CARGO_INCREMENTAL=0 DEVELOPER_DIR=/Applications/Xcode-27.2.0.app/Contents/Developer CARGO_TARGET_DIR=/Users/radiustheme/GithubRepos/zed/target
  df -h ~   (stop if under 30 GiB free)
  cargo check -p zenith
  cargo nextest run -p zenith_test_runner
  cargo clippy -p zenith_test_runner --tests -- -D warnings
Commit with the message given in the chunk (conventional commits; a hook rejects others).
Report: files changed, each gate command with its exit code, test names added, anything you could not do, screenshots the owner must take (UI chunks).
Repeat for chunk 46.N with N = 2..8, one chunk per session.
```

## 10. Open questions for the owner

1. Report folder: `<project>/.zenith/test-reports/` with its own `.gitignore` (needed for Docker runs). OK, or prefer the system temp dir for local runs? Recommendation: project folder, one code path.
2. Shortcuts are board assumptions: ⌘R Rerun, ⇧⌘R Rerun failed, ⌘. Stop (panel only), ⌃⇧R run at cursor (not planned here), ⌘⇧T focus Tests (likely taken by Reopen Closed Tab). Recommendation: panel-only keys as planned; no global key until you pick one.
3. Gutter ✓/✗ icons need an upstream gutter-decoration hook (plan 16 A2). Recommendation: ship the row tint now, propose the upstream PR later.
4. Debug for Jest/Vitest (JavaScript adapter) and for container runs: later? Recommendation: later; PHP local only in v1.
5. Title-bar "Tests: N failed" chip: should UI-02's activity chip show test results? Recommendation: yes, as a UI-02 follow-up reading `TestsPanel`'s failed count.
6. Run configurations live in settings until UI-48's dialog exists. OK?
