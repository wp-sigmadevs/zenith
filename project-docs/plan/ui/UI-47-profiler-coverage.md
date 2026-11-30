# UI-47 — Profiler and coverage

| | |
|---|---|
| Boards | v3 `g8-run-agents/48-profiler-coverage.html` (A: profiler Item, B: coverage, strip 1-3) |
| Feature plan | project-docs/plan/30-profiler-coverage.md (NOT BUILT, fork-findings.md:394) |
| Depends on | UI-00, UI-01 (`Segmented`, `TextField::search`, `ZButton`, `Badge`, `Progress`, `Spinner`, `EmptyState`, `ZBanner`, switch), UI-46 (crate `zenith_test_runner`, its settings, `command.rs`, `runner.rs`: coverage is built inside it) |
| Tier | T2 (parses untrusted files up to hundreds of MB: cachegrind, Clover XML, LCOV) |
| Size | L, 7 chunks, about 28 builder-hours |
| Upstream lines | 2 (root `Cargo.toml`: `members` + `[workspace.dependencies]` for `zenith_profiler`) |
| Crates | NEW `zenith_profiler`; EXISTING after UI-46 `zenith_test_runner` (new modules `coverage*`); fork files `crates/zenith/{Cargo.toml,src/zenith.rs}`, `assets/keymaps/zenith.json` |

Verified against `~/GithubRepos/zed` `develop` @ `e18075c028`. `c.` / `s.` / `T::` as in UI-00-01-NAMES.md.

## 1. Target (what the board shows)

**A. Profiler Item** (center tab "cachegrind.out.1764512", flame icon):
1. Breadcrumb row "profiles › cachegrind.out.1764512" (UI-04 breadcrumb, nothing to build); legend right: 12×12 squares radius 4 + label `T::FS_SMALL` `c.text_muted`: "WordPress core" `T::FLAME_CORE`, "Plugin: larkspur-gallery" `T::FLAME_PLUGIN`, "vendor/" `T::FLAME_VENDOR`, "PHP internal" `T::FLAME_INTERNAL`.
2. Toolbar (height 40, pad 0 10, gap 6, bottom border `c.border`): segmented "Flame graph | Call tree | Flat list" (container pad 2, radius 7, bg `c.border`; on item bg `c.background` + ring); search field 230×26 "Filter functions"; toggle "✓ Hide < 1%" ON (bg `c.element_selected`); right: "1.84 s · 48,213 calls · peak 42 MB · 312 MB parsed in 6.8 s" (`T::FS_SMALL`, `c.text_muted`); "Run with profiler" (marked later on the board).
3. Flame graph (area 274 high, margin 0 14): axis ticks every 25 % ("0", "460 ms", "920 ms", "1.38 s"), tick = 1 px `c.border_variant` line 220 high + label `T::FS_PILL` `c.text_placeholder`. Bars 22 high, 24 px row pitch, radius 4, text `T::FS_SMALL` `T::ON_PRIMARY`, pad 0 6, ellipsis; colour by category. Label `name` or `name ×N` when calls > 1. Selected bar: 2 px ring (`c.text`). Hover tooltip 330 wide: mono name, grid "Inclusive 405 ms · 22.0%", "Self 112 ms · 6.1%", "Calls 214", "Memory +6.4 MB", "Source src/Item.php:42" (`c.text_accent`).
4. Table (left, flex 1): header 28 high bg `c.border`, caps: Function (flex), Calls 70, Self 80, "Inclusive ↓" 80, "% of total" 130 (bar 70×6 `c.icon_accent` + %). Rows 24 high, mono `T::FS_SMALL`, tree indent; "hot" badge (warn) on the selected function; selected row `c.element_selected`.
5. Details pane (right, 520 wide, left border `c.border`, pad 12 16, gap 8): mono name; primary "Open src/Item.php:42 ⌘↩"; note "path map /var/www/html → ./"; caps "CALLERS" rows 26 high (name, calls 40 wide, inclusive 62 wide); caps "CALLEES" + "calls · inclusive"; warn card (bg `s.warning_background`, `s.warning`, radius 8, pad 8 10): "**Called 214 times per request.** Each call runs 3 get_post_meta queries."
6. Strip 1 loading: header "cachegrind.out.1764512" + "Cancel esc"; spinner "Parsing in the background…", "214 / 312 MB"; bar 68 % `c.icon_accent`; text "Streaming parser, name compression resolved. The editor stays responsive; views fill in when the parse ends."; dim row "Flame graph · Call tree · Flat list: waiting for data".
7. Strip 2 error: "Profile could not be read"; error card "Unexpected end of file at line 3,118,402: the file looks truncated."; text "Xdebug stops writing when the request is killed. Showing the 89% that parsed is possible; totals will be low."; buttons "Show partial profile" (primary), "Reveal in Finder".

**B. Coverage**:
8. Editor gutter: 6 px bar left of line numbers: covered `s.success`, uncovered `s.error_border` + row tint `s.error_background`, partial striped amber. Breadcrumb right "52.4% of this file · 3 lines uncovered, 2 partial".
9. Coverage tool window (bottom): toolbar: "▶ Run with coverage ⌃⇧R" primary; "Coverage" + switch ON; "Below 80%" ghost filter; "PHPUnit · pcov ▾"; right "Clover from build/logs/clover.xml · 12:04:18".
10. Summary (height 44, gap 14): "82.4%" (`T::FS_DISPLAY` semibold), two lines "lines · 1,204 / 1,461" / "methods 74.1% · classes 66.7%", bar 260 (`s.success`), pill "✓ ≥ 80% target" (ok); right "Diff coverage (changed lines only): later".
11. Table: header 28 (bg `c.border`): "Directory / file ↑ name" (flex), Coverage 120, % 52, "Lines ↓" 100. Rows 24, indent 18 per level, folder/file icons; bar colour ≥ 80 % `s.success`, ≥ 60 % `s.warning`, else `s.error_border` (and % text `s.error`); "22 / 42" mono `c.text_muted`.
12. Status bar: "✓ Coverage: 82.4%".
13. Strip 3 empty: chart icon, "No coverage data yet", "Run tests with coverage. Needs pcov or Xdebug in coverage mode in the selected interpreter.", primary "▶ Run with coverage".

Decoration only: title bar ("Profile: gallery request" config, "Tests idle" chip), project tree, editor text, status bar's "cachegrind.out… · 312 MB".

## 2. Today (verified in code)

| Element | Status | Where | Gap |
|---|---|---|---|
| Profiler crate, cachegrind parser | MISSING | no `cachegrind` in `crates/` | all |
| Open a file type as a custom center Item | BUILT upstream | `workspace::register_project_item::<T>` `crates/workspace/src/workspace.rs:1240`; tried newest-registered first (`:1207-1210` `.iter().rev()`); `project::ProjectItem::try_open` `crates/project/src/project.rs:192-203`; example `ImageItem::try_open` `crates/project/src/image_store.rs:286-304`, `ImageView` `crates/image_viewer/src/image_viewer.rs:1075` | implement for `cachegrind.out.*` |
| Item trait | BUILT upstream | `crates/workspace/src/item.rs:171-214`; fork example `crates/zenith_local_history/src/history_view.rs:808-830` | copy |
| Relative-position bars (flame) | BUILT upstream pattern | `.left(relative(..))` `crates/miniprofiler_ui/src/miniprofiler_ui.rs:497`; `relative` `crates/gpui/src/geometry.rs:3816` | reuse |
| Rich tooltip | BUILT upstream | `ui::Tooltip::element` `crates/ui/src/components/tooltip.rs:160` | reuse |
| Search field change events | BUILT upstream | `ErasedEditor::subscribe` + `ErasedEditorEvent::BufferEdited` `crates/ui_input/src/ui_input.rs:29-43` (UI-01 `TextField::editor()`) | reuse |
| Reveal in Finder | BUILT upstream | `App::reveal_path` `crates/gpui/src/app.rs:2211` | reuse |
| Coverage parsers, model | MISSING | none | all |
| Gutter bars | BUILT upstream | `Editor::highlight_gutter::<T>` `crates/editor/src/editor.rs:9639`, `clear_gutter_highlights::<T>` `:9650`; painted 0.275 × line height wide at the gutter's left edge (`crates/editor/src/element.rs:5716-5747`), i.e. ~6.6 px at 24 px lines | reuse; one colour per marker type |
| Row tint | BUILT upstream | `highlight_rows::<T>` `editor.rs:9332` | reuse |
| Striped partial mark | UPSTREAM-HEAVY | `paint_quad(fill(..))` only (`element.rs:5746`) | solid `s.warning` bar (§3 D6) |
| Breadcrumb "52.4% of this file…" | OUT here | breadcrumbs are UI-04 | Q3 |
| Diff coverage, Run with profiler | OUT | plan 30 "later" | not built |
| Run tests with coverage | MISSING | UI-46 `command.rs` has no coverage flags | add |

## 3. Decisions

- **D1. Profiler = new crate `zenith_profiler`** (plan 30). It opens through `register_project_item`, so a double-click on `cachegrind.out.*` in the project panel, ⌘O or Search Everywhere opens the profile view instead of a text editor, with 0 upstream lines. Registration happens in `zenith::init`, after `editor::init` (`crates/editor/src/editor.rs:368`), so ours is tried first. Rejected: an "Open as profile" button on the editor (extra step; the text editor would first load a 300 MB file).
- **D2. Coverage lives in `zenith_test_runner`** (modules `coverage`, `clover`, `lcov`, `coverage_panel`), not a separate `zenith_coverage` crate as plan 30 says. Reason: Run with coverage reuses UI-46's runner, configs, report folder and settings; a separate crate would need a feature-crate → feature-crate dependency (plan 02 rule). Plan-doc fix listed in Q6.
- **D3. Cachegrind is aggregated per function, not per call path.** Call tree and flame graph are derived from caller → callee edges: a node's children are its callees with the edge's inclusive cost; recursion is cut when a function is already on the path; depth capped at 64; a function reached from two callers splits its own children proportionally (approximation). Shown to the user as a note in the flame toolbar tooltip: "Built from per-function totals; deep levels are approximate." Q1.
- **D4. Streaming parse in the background** with `std::io::BufReader::lines` over `std::fs::File`, progress = bytes read (an `Arc<AtomicU64>` the view polls every 100 ms), cancel = an `Arc<AtomicBool>` checked every 65 536 lines. Caps: 100 000 functions, 1 000 000 edges, 2 GiB file (refuse above). Truncated = EOF without a `summary:` or `totals:` line, or a cost line mid-block cut: keep what parsed, show strip 2, "Show partial profile" opens it.
- **D5. Categories:** `php:internal` file → internal; path contains `/vendor/` → vendor; path inside a project worktree (after path mapping) → project (legend label "Project: <worktree name>"); else "Outside project" (the board's "WordPress core"). Q2 for WordPress-specific naming.
- **D6. Partial coverage = solid `s.warning` bar.** GPUI gutter highlight paints solid quads only. Rejected: an upstream paint change.
- **D7. Gutter marks via three marker types** `Covered`, `Uncovered`, `Partial` with `highlight_gutter` + `highlight_rows::<Uncovered>`. Applied to every open editor whose file has coverage and to editors opened later (`cx.observe_new::<Editor>`, pattern `crates/zenith_http/src/gutter.rs:35-50`). The "Coverage" switch (Tests toolbar and Coverage toolbar) clears or re-applies them. If the git gutter shows in the same column, both draw there (accepted; R5).
- **D8. Coverage formats:** Clover XML (PHPUnit, Pest: `--coverage-clover <path>`), LCOV (Jest: `--coverage --coverageReporters=lcov --coverageDirectory=<dir>`; Vitest: `--coverage --coverage.reporter=lcov --coverage.reportsDirectory=<dir>`, file `<dir>/lcov.info`). Reports go to UI-46's `.zenith/test-reports/` folder.
- **D9. No breadcrumb text, no "PHPUnit · pcov" driver detection.** The config dropdown shows the UI-46 config name; the coverage driver is unknown until a run fails. The per-file numbers go into the Coverage table and a tooltip on the status item.
- **D10. Out:** flame "Run with profiler" (plan 08 later), diff coverage (plan 30 later). Not rendered at all (no dead buttons).

## 4. Design → code mapping

| Board element | GPUI building block | Theme key | Size |
|---|---|---|---|
| Profile tab | `impl Item for ProfileView` (`tab_content_text` = file name, `tab_icon` `IconName::Flame`) | | |
| Legend | `h_flex().gap(px(12.))` of `div().size(px(12.)).rounded(T::R_KEY).bg(T::rgb(T::FLAME_*))` + `Label` `T::FS_SMALL` muted | `T::FLAME_CORE/PLUGIN/VENDOR/INTERNAL` | 12 |
| View switch | `zenith_ui::Segmented::new("profile-view", "View", ["Flame graph", "Call tree", "Flat list"], ix)` | UI-01 `.seg` | 24 items |
| Filter | `cx.new(|cx| zenith_ui::TextField::search(window, cx, "Filter functions"))`, width `px(230.)` | UI-01 `.inp` | 26 |
| Hide < 1% | `ZButton::ghost("profile-hide-small", "Hide < 1%").icon(IconName::Check)` wrapped in `div().bg(c.element_selected).rounded(T::R_CTL)` when on | `c.element_selected` | 24 |
| Totals text | `Label` `T::FS_SMALL` `Color::Muted` | | |
| Flame area | `div().relative().h(px(274.)).mx(px(14.))`; bar `div().id(("flame", ix)).absolute().left(relative(x)).top(px(24. * depth as f32 + 24.)).w(relative(w)).h(px(22.)).rounded(T::R_KEY).bg(color).px(px(6.)).overflow_hidden().child(Label::new(..).size(LabelSize::Custom(T::FS_SMALL)).color(Color::Custom(T::rgb(T::ON_PRIMARY))).truncate())` | category colour; selected `.border_2().border_color(c.text)` | 22 / 24 pitch |
| Axis tick | `div().absolute().left(relative(k * 0.25)).top_0().h(px(220.)).border_l_1().border_color(c.border_variant).pl(px(4.))` + `Label` `T::FS_PILL` | `c.border_variant`, `c.text_placeholder` | |
| Tooltip | `.tooltip(Tooltip::element(move |_, cx| ...))` grid via `v_flex` of `h_flex` rows | upstream tooltip bg | |
| Table header | `h_flex().h(px(28.)).px(px(14.)).bg(c.border)` caps labels `T::FS_CAPS` semibold `Color::Placeholder` (`use gpui::FontWeight`) | `c.border` | 28 |
| Table rows | `uniform_list("profile-rows", n, cx.processor(..))` (`crates/gpui/src/elements/uniform_list.rs:22`) of `h_flex().id(("prow", ix)).h(T::H_ROW)` | selected `c.element_selected` | 24 |
| % bar | `div().w(px(70.)).h(px(6.)).rounded(px(4.)).bg(c.border).child(div().h_full().w(relative(p)).bg(c.icon_accent))` | `c.icon_accent` | 70×6 |
| hot | `zenith_ui::Badge::new("hot", Tone::Warn)` | `s.warning*` | 18 |
| Details | `v_flex().w(px(520.)).border_l_1().border_color(c.border).px(px(16.)).py(px(12.)).gap(px(8.))` | | 520 |
| Open source | `ZButton::primary("profile-open", "Open src/Item.php:42").icon(IconName::File).key_hint("⌘↩")` | | 24 |
| Hot-spot note | `zenith_ui::ZBanner::new(Tone::Warn, msg).title("Called 214 times per request.")` | `s.warning_*` | |
| Loading | `Spinner::new("Parsing")` + `Progress::new("profile-progress", read/total, "Parsing profile")` + `ZButton::secondary("profile-cancel", "Cancel").key_hint("esc")` | | |
| Error | `ZBanner::new(Tone::Error, ..)` + `ZButton::primary(.., "Show partial profile")` + `ZButton::secondary(.., "Reveal in Finder")` → `cx.reveal_path(&path)` | | |
| Gutter covered / uncovered / partial | `editor.highlight_gutter::<Covered>(ranges, |cx| cx.theme().status().success, cx)`; `Uncovered` → `status().error_border` + `highlight_rows::<Uncovered>(.., |cx| cx.theme().status().error_background, ..)`; `Partial` → `status().warning` | `s.success`, `s.error_border`, `s.error_background`, `s.warning` | ~6.6 px |
| Coverage panel | `impl Panel for CoveragePanel` (pattern `crates/zenith_problems/src/zenith_problems.rs:746-800`) | | bottom, 260 |
| Run with coverage | `ZButton::primary("cov-run", "Run with coverage").icon(IconName::PlayFilled).key_hint("⌃⇧R")` | | 24 |
| Coverage switch | `ui::Switch::new("cov-gutter", state).color(SwitchColor::Custom(T::rgb(T::PRIMARY))).tab_index(0).on_click(..)` (UI-01 note) | | |
| Below 80% | `ZButton::ghost("cov-below", "Below 80%").icon(IconName::Filter)` + selected wrapper | | |
| Config | `zenith_ui::Select` in `PopoverMenu` with UI-46 configs | | |
| Big % | `Label::new("82.4%").size(LabelSize::Custom(T::FS_DISPLAY)).weight(FontWeight::SEMIBOLD)` | | 20 |
| Target pill | `Badge::new("≥ 80% target", Tone::Ok)` / `Badge::new("below 80% target", Tone::Warn)` | | |
| Coverage table | `uniform_list` rows: chevron + `Icon` `IconName::Folder` / `file_icons::FileIcons::get_icon(path, cx)` (as `zenith_problems` does) + name + bar 120 + % 52 + lines 100 | bar colour rule §1.11 | 24 |
| Empty | `EmptyState::new(IconName::ZenithListChecks, "No coverage data yet").description(..).action(ZButton::primary(..))` | | |
| Status item | `StatusItemView`: `Icon Check` `Color::Success` + "Coverage: 82.4%" | | |

## 5. Build chunks

Gate preamble (exact), with the crates named per chunk:
```
export CARGO_INCREMENTAL=0 DEVELOPER_DIR=/Applications/Xcode-27.2.0.app/Contents/Developer CARGO_TARGET_DIR=/Users/radiustheme/GithubRepos/zed/target
df -h ~        # stop if less than 30 GiB free
cargo check -p zenith
cargo nextest run -p <crate>
cargo clippy -p <crate> --tests -- -D warnings
```
README.md must keep the `> [!IMPORTANT]` review line. Errata patterns (ERRATA-UI-00-01.md) apply: test settings init is `let store = SettingsStore::test(cx); cx.set_global(store);`; elements using `.role`, `.aria_label`, `.on_click`, `.tooltip` need `.id(..)` first (`crates/gpui/src/elements/div.rs:1353`); key-press tests send the key-up (`crates/zenith_deploy/src/dialog.rs:4357-4359`); `FontWeight` comes from `gpui`.

### Chunk 47.1 — `zenith_profiler` crate and cachegrind parser

- Goal: parse Xdebug cachegrind files into a compact model, fast and safely.
- Files: NEW `crates/zenith_profiler/{Cargo.toml,src/zenith_profiler.rs,src/cachegrind.rs,src/model.rs,src/fixtures/xdebug3.cachegrind,src/fixtures/truncated.cachegrind}`; EDIT root `Cargo.toml` (2 lines), `crates/zenith/Cargo.toml`, `crates/zenith/src/zenith.rs`.
- Steps:
  1. `script/new-crate zenith_profiler`. `[dependencies]`: `anyhow`, `editor`, `file_icons`, `gpui`, `menu`, `project`, `settings`, `ui`, `ui_input`, `util`, `workspace`, `zenith_ui` (`.workspace = true`). Dev-deps: copy `crates/zenith_problems/Cargo.toml` dev block + `tempfile`.
  2. Root `Cargo.toml`: after `    "crates/zenith_postfix",` insert `    "crates/zenith_profiler",`; after `zenith_postfix = { path = "crates/zenith_postfix" }` insert `zenith_profiler = { path = "crates/zenith_profiler" }`. Umbrella: feature `profiler = ["dep:zenith_profiler"]` in `default`, optional dep, and in `init` after the test-runner line: `#[cfg(feature = "profiler")]` `zenith_profiler::init(cx);`.
  3. `model.rs`:
     ```rust
     pub type FnId = u32;
     #[derive(Clone, Copy, Debug, PartialEq, Eq)]
     pub enum Category { Project, Outside, Vendor, Internal }
     #[derive(Clone, Debug)]
     pub struct Function { pub name: String, pub file: u32 /* index into files */, pub line: u32, pub self_time: u64 /* ns */, pub self_mem: i64, pub calls: u64 }
     #[derive(Clone, Copy, Debug, Default)]
     pub struct Edge { pub calls: u64, pub time: u64 /* inclusive ns */, pub mem: i64 }
     #[derive(Debug, Default)]
     pub struct Profile {
         pub cmd: String, pub files: Vec<String>, pub functions: Vec<Function>,
         pub edges: std::collections::HashMap<(FnId, FnId), Edge>, // (caller, callee)
         pub total_time: u64, pub peak_mem: Option<u64>, pub bytes: u64, pub complete: bool,
     }
     impl Profile {
         pub fn inclusive_time(&self, f: FnId) -> u64; // self_time + sum of outgoing edge times
         pub fn callers(&self, f: FnId) -> Vec<(FnId, Edge)>; // sorted by time desc
         pub fn callees(&self, f: FnId) -> Vec<(FnId, Edge)>;
         pub fn root(&self) -> Option<FnId>; // the function named "{main}", else the one with no callers and the largest inclusive time
     }
     ```
     Precompute `inclusive: Vec<u64>` and adjacency lists `callers_of: Vec<Vec<(FnId, Edge)>>`, `callees_of` once after parsing (in `finish()`), so the view never scans the edge map.
  4. `cachegrind.rs`: `pub fn parse(path: &Path, progress: &AtomicU64, cancel: &AtomicBool) -> Result<Profile, ParseError>` where `pub enum ParseError { Io(String), TooLarge(u64), Cancelled, Truncated { line: u64, partial: Profile }, Malformed { line: u64, message: String } }`.
     Format rules (callgrind format, as written by Xdebug):
     - Header: `events: Time_(10ns) Memory_(bytes)` (Xdebug 3) or `events: Time Memory` (Xdebug 2, Time in µs... treat plain `Time` as 1 µs = 1000 ns); remember the time multiplier (10 for `Time_(10ns)`) and the memory column index (`Memory` or `Memory_(bytes)`), absent = no memory.
     - `cmd: <text>` → `profile.cmd`.
     - Name compression: `fl=(N) name` defines file N; `fl=(N)` reuses it. Same for `fn=`, `cfl=`, `cfn=`, and `fi=`/`fe=` (treat like `fl=` for the current cost lines). Keep `HashMap<u32, u32>` id maps for files and functions; a function key = (file id, name) so the same name in two files stays two functions.
     - After `fn=`: following cost lines (`<position> <time> [<mem>]`) add to that function's `self_time` / `self_mem`; position: number, `+n`/`-n` relative to the last position, or `*` = same; the first position seen sets `line` if `line == 0`.
     - `cfl=` / `cfn=` select the callee; `calls=<count> <target position>` sets pending call; the next cost line is the call's inclusive cost: add to `edges[(current, callee)]` and `functions[callee].calls += count`.
     - `summary: <n>` / `totals: <n>` → `complete = true`, `total_time = n * multiplier`.
     - Peak memory: max over `Memory` columns of `{main}`'s cost lines; display only when present.
     - Ignore unknown `key: value` header lines and blank lines; a cost line that does not parse → `Malformed`.
     - Caps: refuse `metadata.len() > 2 GiB` → `TooLarge`; more than 100 000 functions or 1 000 000 edges → `Malformed { message: "too many functions" }`; a line longer than 64 KiB → skip it (read with `BufRead::read_until(b'\n')` into a reused `Vec<u8>` capped by `take(64 * 1024 + 1)`, not `lines()`, so a huge line cannot exhaust memory).
     - Every 65 536 lines: `progress.store(bytes_read)`, `if cancel.load(Relaxed) { return Err(Cancelled) }`.
     - At EOF without `complete` → `Truncated { line, partial }` (partial has `complete = false`; `total_time` = root inclusive).
  5. `zenith_profiler.rs`: `mod cachegrind; pub mod model; pub fn init(_cx: &mut gpui::App) {}`.
  6. Fixture `xdebug3.cachegrind` (hand-written, ~40 lines): `{main}` calling `Query::fetch_items` (1 call) calling `Item::from_post` (214 calls) calling `get_post_meta` (642) and `php::mysqli_query` in file `php:internal`; one compressed name reuse; one `+2` relative position. `truncated.cachegrind` = the same cut mid-block without `summary:`.
- Tests: `parses_functions_and_calls` (from_post `calls == 214`, `self_time == <fixture value × 10>`), `inclusive_includes_callees` (literal ns), `compressed_names_resolve` (two `fn=(3)` blocks are one function), `relative_positions` (line == 44 for `+2` after 42), `truncated_keeps_partial` (`Err(Truncated { partial, .. })` with `partial.functions.len() == 4`), `cancel_stops` (cancel set before start → `Err(Cancelled)`), `long_line_skipped` (a 100 KiB garbage line does not panic, result Ok), `time_multiplier_xdebug2` (`events: Time Memory`).
- Perf check (not in CI): `#[test] #[ignore] fn parses_500_mb_under_30_s()` generating a synthetic file in a temp dir; the owner runs it once with `cargo nextest run -p zenith_profiler --run-ignored ignored-only` (plan 30 target).
- Commit: `feat(zenith_profiler): streaming cachegrind parser`

### Chunk 47.2 — profile Item: open, loading, error, flat list

- Goal: opening `cachegrind.out.*` shows a profile tab with loading progress, the error strip and a sortable flat list.
- Files: NEW `src/project_item.rs`, `src/view.rs`, `src/flat.rs`; EDIT `src/zenith_profiler.rs`.
- Steps:
  1. `project_item.rs`:
     ```rust
     pub struct ProfileFile { pub abs_path: PathBuf, pub project_path: ProjectPath, pub entry_id: Option<ProjectEntryId> }
     impl project::ProjectItem for ProfileFile {
         fn try_open(project: &Entity<Project>, path: &ProjectPath, cx: &mut App) -> Option<Task<anyhow::Result<Entity<Self>>>> {
             let name = path.path.file_name()?;
             if !name.starts_with("cachegrind.out") || !project.read(cx).is_local() { return None; }
             let abs_path = project.read(cx).absolute_path(path, cx)?;
             let entry_id = project.read(cx).entry_for_path(path, cx).map(|e| e.id);
             let path = path.clone();
             Some(cx.spawn(async move |cx| Ok(cx.new(|_| ProfileFile { abs_path, project_path: path, entry_id }))))
         }
         fn entry_id(&self, _: &App) -> Option<ProjectEntryId> { self.entry_id }
         fn project_path(&self, _: &App) -> Option<ProjectPath> { Some(self.project_path.clone()) }
         fn is_dirty(&self) -> bool { false }
     }
     ```
     (`crates/project/src/project.rs:192-203`; `absolute_path`, `entry_for_path` used the same way in `crates/workspace/src/workspace.rs:1128-1132`; `AsyncApp::new` returns `Entity<T>` `crates/gpui/src/app/async_context.rs:37`; `RelPath::file_name() -> Option<&str>` `crates/path/src/rel_path.rs:152`.)
  2. `view.rs`: `pub struct ProfileView { file: Entity<ProfileFile>, state: LoadState, view: ViewKind, filter: Entity<TextField>, hide_small: bool, selected: Option<FnId>, sort: (Column, bool), rows: Vec<Row>, focus_handle, _parse: Option<Task<()>>, _poll: Option<Task<()>>, progress: Arc<AtomicU64>, cancel: Arc<AtomicBool>, workspace: WeakEntity<Workspace> }`; `enum LoadState { Loading { total: u64 }, Ready(Arc<Profile>), Failed(ParseError) }` (`ParseError::Truncated` keeps `partial`).
     - `impl workspace::item::ProjectItem for ProfileView { type Item = ProfileFile; fn for_project_item(project, pane, item, window, cx) -> Self { ... start parse ... } }` (`crates/workspace/src/item.rs:1249-1264`).
     - `impl Item` (copy the shape of `crates/zenith_local_history/src/history_view.rs:808-825`): `type Event = ();`, `tab_content_text` = file name, `tab_icon` `IconName::Flame`, `tab_tooltip_text` = abs path.
     - `init(cx)`: `workspace::register_project_item::<ProfileView>(cx);` plus `cx.observe_new(|workspace: &mut Workspace, ..| workspace.register_action(|_, _: &OpenProfile, window, cx| ...))` where `OpenProfile` calls `let rx = workspace.prompt_for_open_path(PathPromptOptions { files: true, directories: false, multiple: false, prompt: None }, project::DirectoryLister::Local(workspace.project().clone(), workspace.app_state().fs.clone()), OpenPathPromptMode::SelectPath, window, cx);` (`crates/workspace/src/workspace.rs:3558-3565`, mode enum `:1608`, lister pattern `crates/zenith_welcome/src/open_choice.rs:132`), awaits `rx` in `cx.spawn_in`, and opens the chosen path with `workspace.open_abs_path(path, OpenOptions::default(), window, cx)` (a file outside the project opens in an invisible worktree and still goes through `ProfileFile::try_open`). (`PathPromptOptions` fields `crates/gpui/src/platform.rs:3032-3040`; `Workspace::app_state` `workspace.rs:2981`.)
     - Parse: `let path = file.abs_path.clone(); self._parse = Some(cx.spawn_in(window, async move |this, cx| { let result = cx.background_spawn(async move { cachegrind::parse(&path, &progress, &cancel) }).await; this.update(cx, |this, cx| { this.state = ...; this.rebuild_rows(); cx.notify() }).ok(); }))`. Poll: a second task with `cx.background_executor().timer(Duration::from_millis(100))` that calls `cx.notify()` while `Loading`.
     - Cancel (`menu::Cancel` while loading, button "Cancel"): `cancel.store(true)`; state becomes `Failed(Cancelled)` showing "Parsing cancelled." + "Reload" button.
     - Error rendering: `Truncated` → banner `format!("Unexpected end of file at line {}: the file looks truncated.", fmt_thousands(line))`, text `format!("Xdebug stops writing when the request is killed. Showing the {}% that parsed is possible; totals will be low.", pct_of_bytes)`, "Show partial profile" → `state = Ready(Arc::new(partial))`, "Reveal in Finder" → `cx.reveal_path(&abs_path)` (`crates/gpui/src/app.rs:2211`). `TooLarge`, `Io`, `Malformed` → banner with the message, Reveal only.
  3. `flat.rs`: rows = all functions (filtered by name substring, case-insensitive, from `filter.read(cx).text(cx)`; `hide_small` drops inclusive < 1 % of total), columns per §1.4, sort by clicking the header (`Column::{Name, Calls, Self_, Inclusive}`; default Inclusive desc). Filter field subscription: `filter.read(cx).editor().subscribe(Box::new(move |event, _, cx| if matches!(event, ErasedEditorEvent::BufferEdited) { this.update(cx, |this, cx| { this.rebuild_rows(); cx.notify() }).ok(); }), window, cx)` (`crates/ui_input/src/ui_input.rs:29-43`); keep the `Subscription`.
  4. Totals text: `format!("{} · {} calls · peak {} · {} parsed in {:.1} s", fmt_time(total), fmt_thousands(sum of calls), fmt_mb(peak), fmt_mb(bytes), secs)`; omit the peak part when `peak_mem` is None. `fmt_time`: < 1 ms → "N µs", < 1 s → "N ms", else "N.NN s".
  5. Keyboard: `key_context("ProfileView")`, ↑/↓ `menu::SelectPrevious/Next`, Enter `menu::Confirm` = open source, Esc `menu::Cancel` = cancel while loading.
- Tests (`#[gpui::test]`; parsing reads the real disk, so the view tests inject results through a `#[cfg(test)] pub(crate) fn set_result(&mut self, Result<Profile, ParseError>, cx)`): `try_open_only_cachegrind` (FakeFs project: `ProfileFile::try_open` is `None` for `notes.txt`, `Some` for `cachegrind.out.1`), `flat_sort_by_self`, `hide_small_filters`, `filter_matches_substring`, `truncated_shows_partial_button` (render text contains "Show partial profile"), `fmt_time_units` (`fmt_time(1_840_000_000) == "1.84 s"`, `fmt_time(412_000_000) == "412 ms"`).
- Commit: `feat(zenith_profiler): open cachegrind files as a profile tab with a flat list`

### Chunk 47.3 — call tree and details pane

- Goal: Call tree view and the right-hand details with callers, callees, open source and the hot-spot note.
- Files: NEW `src/tree.rs`, `src/details.rs`, `src/paths.rs`; EDIT `src/view.rs`; EDIT `crates/zenith_profiler/Cargo.toml` (`settings` already there).
- Steps:
  1. `tree.rs`: node = `(FnId, path: Vec<FnId>, edge time)`; expand = callees of the node sorted by time desc, skipping a callee already in `path` (recursion) and stopping at depth 64. Flattened visible rows like UI-46 (`collapsed: HashSet<Vec<FnId>>`; default: expand the hottest chain 6 levels deep, matching the board). Columns as the flat list; "hot" badge when `self_time ≥ 5 %` of total.
  2. `paths.rs`: `pub fn map_path(remote: &str, mappings: &[(String, String)], roots: &[PathBuf]) -> Option<PathBuf>`: mapping prefixes from `content.zenith.path_mappings` (top-level key added by UI-46 chunk 46.2; read through a small `ProfilerSettings` `impl Settings` copying `crates/zenith_laravel/src/setup.rs:66-79`); then an existing absolute path on disk; then `None`. `category(file, ..) -> Category` per D5.
  3. `details.rs` for the selected function: name (mono `T::FS_BASE` medium); `ZButton::primary("profile-open", format!("Open {}:{}", rel, line)).icon(IconName::File).key_hint("⌘↩")` → open like `crates/zenith_laravel/src/laravel_panel.rs:391-417`; disabled with tooltip "No local file for this path; add a path mapping" when `map_path` is None or category Internal; note `format!("path map {} → {}", from, to)` when a mapping applied. Callers / callees lists (rows 26 high, name flex, calls 40, inclusive 62, click selects that function). Hot-spot note when `calls ≥ 100` and inclusive ≥ 10 % of total: title `format!("Called {} times per request.", calls)`; message from the top callee by calls: `format!("Each call runs {} {} calls.", (callee_calls as f64 / calls as f64).round(), callee_name)`.
  4. Binding in `assets/keymaps/zenith.json`: `{ "context": "ProfileView", "bindings": { "cmd-enter": "zenith_profiler::OpenSource", "escape": "menu::Cancel" } }` with `actions!(zenith_profiler, [OpenProfile, OpenSource])`.
- Tests: `tree_cuts_recursion` (fixture with A → B → A: tree depth stops at B), `hot_badge_threshold`, `map_path_prefix` (`/var/www/html/src/Item.php` + mapping `/var/www/html` → `/p` → `/p/src/Item.php`), `hot_spot_message` (literal "Each call runs 3 get_post_meta calls.").
- Commit: `feat(zenith_profiler): call tree, callers and callees, open source`

### Chunk 47.4 — flame graph

- Goal: the board's flame graph with legend, axis, tooltip and selection.
- Files: NEW `src/flame.rs`; EDIT `src/view.rs`.
- Steps:
  1. Layout (pure fn, testable): `pub fn layout(profile: &Profile, root: FnId, min_fraction: f32) -> Vec<Bar>` with `Bar { f: FnId, depth: u16, x: f32, w: f32, calls: u64 }` in fractions of the root's inclusive time. Children of a bar are its callees in time order laid left to right inside the parent's span, each `w = parent_w * edge.time / parent_inclusive`; skip recursion as in 47.3; stop at depth 10 (the board area holds 10 rows: 274 − 24 axis = 250 / 24); drop bars with `w < min_fraction` (`0.002`, i.e. 2 px at 1000 px; `0.01` when Hide < 1 % is on); hard cap 2 000 bars (largest first).
  2. Render inside `div().relative().h(px(274.)).mx(px(14.))`: 4 ticks at x = 0, .25, .5, .75 with labels `fmt_time(total * x)`; then each bar per §4; label `name` or `format!("{name} ×{calls}")` when `calls > 1`; colour from `category`. Click selects (and syncs the table/details); `.tooltip(Tooltip::element(..))` with the 5 rows of §1.3 ("Memory" row only when memory exists).
  3. Legend in the view header row per §4, labels: "Outside project", `format!("Project: {}", worktree_name)`, "vendor/", "PHP internal".
  4. Below the flame: the table (call tree) and details, as on the board (flame view = flame + call tree + details; Call tree view = tree + details; Flat list view = flat + details).
- Tests: `layout_widths_sum` (children of `{main}` fill ≤ its width; literal fractions from the fixture), `min_fraction_drops_tiny`, `bar_cap` (synthetic 5 000 callees → 2 000 bars).
- Commit: `feat(zenith_profiler): flame graph`
- Reviewers: performance-engineer (render of 2 000 absolutely placed divs per frame; if a frame takes over 4 ms, lower the cap), accessibility-engineer.

### Chunk 47.5 — coverage model and parsers (in `zenith_test_runner`)

- Goal: Clover and LCOV become one per-file line map.
- Files: NEW `crates/zenith_test_runner/src/coverage.rs`, `src/clover.rs`, `src/lcov.rs`, fixtures `src/fixtures/clover.xml`, `src/fixtures/lcov.info`.
- Steps:
  1. `coverage.rs`:
     ```rust
     #[derive(Clone, Copy, Debug, PartialEq, Eq)]
     pub enum LineCov { Covered, Uncovered, Partial }
     #[derive(Clone, Debug, Default)]
     pub struct FileCoverage { pub lines: std::collections::BTreeMap<u32, LineCov>, pub methods: Option<(u32, u32)> /* covered, total */ }
     #[derive(Clone, Debug, Default)]
     pub struct CoverageReport { pub files: std::collections::BTreeMap<PathBuf, FileCoverage>, pub classes: Option<(u32, u32)>, pub source: PathBuf, pub finished_at: SharedString }
     impl FileCoverage { pub fn counts(&self) -> (u32 /*covered incl. partial*/, u32 /*total*/, u32 /*partial*/) }
     impl CoverageReport { pub fn totals(&self) -> (u32, u32); pub fn methods(&self) -> Option<(u32, u32)>; pub fn percent(&self) -> f32 }
     ```
  2. `clover.rs` (quick-xml exactly like UI-46 `junit.rs`): `<file name=..>` → path; `<line num count type truecount falsecount>`: `count > 0` → Covered, `0` → Uncovered; `type="cond"` with `truecount == 0 || falsecount == 0` but `count > 0` → Partial. `<file><metrics methods coveredmethods/>` → `methods`. Project-level `<metrics classes=.. >`: PHPUnit has no `coveredclasses` attribute; count classes as covered when their `<class><metrics coveredmethods == methods>` → `classes`. Caps: 200 000 files, 5 000 000 lines; `Err` on malformed XML.
  3. `lcov.rs`: line-based: `SF:<path>`, `DA:<line>,<count>[,<checksum>]`, `BRDA:<line>,<block>,<branch>,<taken>` (`-` = 0), `FNF:`/`FNH:` → methods, `end_of_record`. A line with `DA` count > 0 and any `BRDA` taken 0 on that line → Partial. No regex; `split_once(':')`, `split(',')`.
  4. Path mapping: reuse UI-46 `model::map_paths` logic as a shared fn `fn map_one(path: &Path, mappings, root) -> PathBuf` (move it from `model.rs` into `paths.rs` of `zenith_test_runner` and call it from both).
- Tests: `clover_counts` (literal covered/total), `clover_partial_cond`, `lcov_partial_from_brda`, `lcov_relative_paths_resolved_against_root`, `malformed_clover_is_err`.
- Commit: `feat(zenith_test_runner): Clover and LCOV coverage parsers`

### Chunk 47.6 — run with coverage, gutter marks, toggle, status item

- Goal: "Run with coverage" produces a report, marks editors, and the Coverage switches toggle the marks.
- Files: EDIT `src/command.rs`, `src/runner.rs`, `src/panel.rs` (Tests toolbar switch), NEW `src/coverage_marks.rs`, `src/coverage_status.rs`; EDIT `assets/keymaps/zenith.json`.
- Steps:
  1. `command::build(.., coverage: Option<&Path>)`: PHPUnit/Pest add `--coverage-clover <path>`; Jest `--coverage --coverageReporters=lcov --coverageDirectory=<dir>`; Vitest `--coverage --coverage.reporter=lcov --coverage.reportsDirectory=<dir>` (report = `<dir>/lcov.info`). Same container path rewrite as the JUnit path.
  2. Action `zenith_test_runner::RunWithCoverage` (add to the `actions!` list); runner parses the coverage file after the JUnit report in the same background task; missing file → coverage state `Missing` (empty state text of §1.13).
  3. A global `CoverageStore { report: Option<Arc<CoverageReport>>, show_marks: bool }` kept as an `Entity` owned by the Tests panel and shared with the Coverage panel (`TestsPanel::coverage(&self) -> Entity<CoverageStore>`).
  4. `coverage_marks.rs`: `struct Covered; struct Uncovered; struct Partial;` `fn apply(editor: &mut Editor, file: Option<&FileCoverage>, show: bool, cx: &mut Context<Editor>)`: clear all three (`clear_gutter_highlights::<T>` `editor.rs:9650`, `clear_row_highlights::<Uncovered>` `:9442`); if `show`, group consecutive rows per kind into `Range<Anchor>` (`snapshot.anchor_before(Point::new(row, 0))..snapshot.anchor_before(Point::new(row + 1, 0))`; rows are 1-based in reports) and call `highlight_gutter::<Covered>(ranges, |cx| cx.theme().status().success, cx)` etc. (`editor.rs:9639`). Wire: `cx.observe(&store, ..)` re-applies to every open editor (`workspace.items_of_type::<Editor>(cx)`), and `cx.observe_new::<Editor>` applies to new ones (pattern `crates/zenith_http/src/gutter.rs:35-50`); editor file path = `editor.buffer().read(cx).as_singleton()?.read(cx).file()?.as_local()?.abs_path(cx)` (`File::as_local` `crates/language/src/buffer.rs:361`, `LocalFile::abs_path` `:466-468`; fork caller `crates/zenith_http/src/editor_actions.rs:104`); iterate editors with `workspace.items_of_type::<Editor>(cx)` (`crates/workspace/src/workspace.rs:4510`).
  5. Tests toolbar slot from UI-46 (right end of the toolbar): `h_flex().gap(px(8.))` with `Label::new("Coverage")` (`T::FS_SMALL`, `Color::Muted`) + `ui::Switch` bound to `store.show_marks`.
  6. `coverage_status.rs`: status item "Coverage: 82.4%" (`IconName::Check` `Color::Success` ≥ 80 %, else `IconName::Warning` `Color::Warning`), hidden without a report; tooltip with lines/methods; click focuses the Coverage panel.
  7. Keymap: append `{ "context": "TestsPanel || CoveragePanel", "bindings": { "ctrl-shift-r": "zenith_test_runner::RunWithCoverage" } }`. Not global: `ctrl-shift-r` is free in `default-macos.json` and `zenith.json` today, but plan 07 reserves it for "run test at cursor" (Q4).
- Tests: `coverage_flags_phpunit` (args contain `"--coverage-clover"`), `marks_applied_and_cleared` (`editor.read(cx).highlighted_rows::<Uncovered>(cx).count()` = number of uncovered runs, 0 after toggling off; `crates/editor/src/editor.rs:9447`), `status_hidden_without_report`.
- Commit: `feat(zenith_test_runner): run with coverage and gutter coverage marks`

### Chunk 47.7 — Coverage tool window

- Goal: board B's Coverage panel and strip 3.
- Files: NEW `src/coverage_panel.rs`; EDIT `src/zenith_test_runner.rs` (register panel + `ToggleCoverageFocus` action).
- Steps:
  1. `CoveragePanel` (`impl Panel`, bottom, `persistent_name` "Coverage Panel", `panel_key` "CoveragePanel", icon `IconName::Check`, tooltip "Coverage", `activation_priority` 22, with the collision test from UI-46).
  2. Toolbar per §4 (Run with coverage, switch, Below 80%, config `Select` sharing UI-46's selected config, right text `format!("{} from {} · {}", kind /*"Clover"|"LCOV"*/, rel_source, finished_at)`).
  3. Summary row per §1.10 (no diff-coverage text, D10). Methods / classes parts appear only when present.
  4. Table: build a directory tree from `files` relative to the worktree root (`BTreeMap` path components), aggregate counts per directory, sort by name asc (header click toggles name / lines); "Below 80%" keeps rows < 80 % and their parents. Row click on a file opens it (`open_abs_path`, `crates/zenith_laravel/src/laravel_panel.rs:391-417`). Folders expand/collapse with ←/→.
  5. Empty state per §1.13; button dispatches `RunWithCoverage`.
- Tests: `tree_aggregates_dirs` (literal `app` 812/1036 from a fixture), `below_80_filter`, `empty_state_without_report`, `bar_colour_rule` (pure fn: 79.9 → warning, 59.9 → error, 80 → success).
- Commit: `feat(zenith_test_runner): Coverage tool window`
- Reviewers for 47.1-47.7: security-engineer (47.1 and 47.5 parsers: caps, no panic, no unbounded memory), performance-engineer (47.1 parse speed, 47.4 render), accessibility-engineer (47.2-47.4, 47.7), code-reviewer.

## 6. Upstream hooks

| File | Anchor line | Inserted line(s) | Why it cannot live in a zenith crate |
|---|---|---|---|
| `Cargo.toml` | `    "crates/zenith_postfix",` | `    "crates/zenith_profiler",` | explicit `members` |
| `Cargo.toml` | `zenith_postfix = { path = "crates/zenith_postfix" }` | `zenith_profiler = { path = "crates/zenith_profiler" }` | `[workspace.dependencies]` |

Coverage adds no upstream line (inside `zenith_test_runner`). Fork files: `crates/zenith/Cargo.toml`, `crates/zenith/src/zenith.rs`, `assets/keymaps/zenith.json`.

## 7. Visual acceptance

Against `48-profiler-coverage.png`, on `cargo run`:
- [ ] Double-click `cachegrind.out.*` in the project panel opens a "cachegrind.out…" tab with a flame icon (not a text editor).
- [ ] While parsing a large file: spinner, "N / M MB", blue bar, Cancel (Esc) works and the UI stays responsive.
- [ ] Truncated file: red card "Unexpected end of file at line …", "Show partial profile" opens the partial data, "Reveal in Finder" opens Finder.
- [ ] Toolbar: 3-way segmented control, "Filter functions" field narrows rows as you type, "Hide < 1%" toggles, totals text on the right.
- [ ] Legend: four colour squares with labels.
- [ ] Flame: 22 px bars, 24 px rows, rounded 4, white text, "×N" suffix, 4 time ticks; hover shows the 5-row tooltip; click selects with a 2 px ring and syncs the table and details.
- [ ] Table: 28 px header, columns Function / Calls / Self / Inclusive ↓ / % of total with 70 px bars; "hot" badge on hot functions.
- [ ] Details 520 px: Open file:line (⌘↩) opens the mapped file; path-map note; callers, callees; amber note for functions called ≥ 100 times.
- [ ] Coverage run (⌃⇧R if bound): gutter green bars on covered lines, red bars + red row tint on uncovered, amber on partial; switch off removes them in every open editor.
- [ ] Coverage panel: 82.4 %-style big number, lines/methods/classes text, 260 px bar, target pill; table with 120 px bars coloured by the 80/60 rule, "covered / total" mono; Below 80% filters.
- [ ] Status bar "✓ Coverage: N%".
- [ ] No coverage: "No coverage data yet" with the Run with coverage button.
- [ ] Keyboard: Tab through toolbar controls with the 2 px ring; ↑/↓ in tables; Enter opens; ←/→ collapse/expand.

## 8. Risks and pitfalls

- R1. **Parsing on the main thread** freezes the app for seconds: only `cx.background_spawn` calls `cachegrind::parse`, `parse_clover`, `parse_lcov`.
- R2. **Memory**: keep names once (`Vec<String>` + ids); never keep the file's lines. A 500 MB profile has ~50 k functions, fine; the edge map is the big part (cap 1 M).
- R3. **Callgrind subtleties**: the cost line after `calls=` is the call's inclusive cost, not the caller's self cost. Getting this wrong doubles self time (test `inclusive_includes_callees`).
- R4. **Registration order**: `zenith_profiler::init` must run after `editor::init` or the editor wins (`workspace.rs:1207-1210`, newest first).
- R5. **Gutter overlap**: git diff bars paint in the same column (`element.rs:5711-5715`); with coverage on, the user sees both. Accepted for v1.
- R6. **`highlight_gutter` replaces per type**: one call per marker type with all ranges; calling it per line keeps only the last.
- R7. **Flame render cost**: 2 000 absolute divs plus tooltips per frame; keep bars `Copy` data, build elements only for visible ones, measure with the performance-engineer.
- R8. **Re-entrancy**: the coverage store notifies editors; never `update` the store from inside an editor observer.

## 9. Builder prompt (paste-ready)

```
You are a Rust/GPUI implementer on Zenith, a fork of the Zed editor.
Repo: /Users/radiustheme/GithubRepos/zed. Start from branch `develop` (after UI-46 is merged); create `ui/47-profiler-coverage`.
Follow UI-47-profiler-coverage.md (in the ui-plans folder you were given), chunk 47.1 only.
Rules:
- New code goes in crates/zenith_profiler (GPL-3.0-or-later) or, for chunks 47.5-47.7, crates/zenith_test_runner. Upstream files: only the 2 root Cargo.toml lines in §6.
- Use only APIs the plan cites with file:line. If one does not compile, stop and report; do not invent another.
- Parsing never runs on the main thread; every parser has size caps and returns Err instead of panicking.
- Shortcuts only in assets/keymaps/zenith.json. Nothing user-visible says "Zed".
- README.md keeps its `> [!IMPORTANT]` review line (add if missing, never remove).
- Never push, never edit upstream files beyond §6, never delete, skip or weaken tests.
Gates (unpiped, report each exit code):
  export CARGO_INCREMENTAL=0 DEVELOPER_DIR=/Applications/Xcode-27.2.0.app/Contents/Developer CARGO_TARGET_DIR=/Users/radiustheme/GithubRepos/zed/target
  df -h ~   (stop if under 30 GiB free)
  cargo check -p zenith
  cargo nextest run -p zenith_profiler
  cargo clippy -p zenith_profiler --tests -- -D warnings
Commit with the chunk's message. Report: files changed, gates with exit codes, tests added, what you could not do, screenshots the owner must take.
Repeat for chunk 47.N (N = 2..7), one chunk per session; chunks 47.5-47.7 use -p zenith_test_runner in the gates.
```

## 10. Open questions for the owner

1. Call tree and flame graph are derived from per-function totals (cachegrind has no call paths); deep levels are approximate. Acceptable, with the tooltip note? Recommendation: yes.
2. Legend names: generic "Project / Outside project / vendor/ / PHP internal", or detect WordPress core ("WordPress core", "Plugin: <name>") when `zenith_wordpress` sees a WP project? Recommendation: generic now, WP naming as a later small chunk.
3. Per-file "52.4% of this file · 3 lines uncovered, 2 partial" in the breadcrumb row: add to UI-04's breadcrumb as a slot? Recommendation: yes, a UI-04 follow-up; until then the status-item tooltip shows it.
4. ⌃⇧R for Run with coverage is a board assumption (NOTES g8). Bind globally if free? Recommendation: panel-only until you confirm.
5. Load an existing coverage file (e.g. `build/logs/clover.xml` from CI) by action? Recommendation: yes, a small follow-up action "Open Coverage Report…".
6. Plan doc fix for docs-editor: plan 30 names crate `zenith_coverage`; coverage now lives in `zenith_test_runner` (D2).
