# UI-53 — PhpStorm and WebStorm migration

| | |
|---|---|
| Boards | v3 `g8-run-agents/51-migration.html` (+ `.png`) |
| Feature plan | project-docs/plan/31-phpstorm-migration.md (not started) |
| Depends on | UI-00, UI-01 chunks 1.1-1.6 (`DialogFrame`, `ZButton`, `ZCheckbox`, `ZRadio`, `Segmented`, `Badge`, `ZBanner`, `EmptyState`, `KeyCaps`); owner fixtures (Q1) before chunk 53.4 |
| Tier | **T2.** Parses untrusted XML from a project's `.idea` folder (a cloned repo is untrusted) and writes the user's config files, including task commands that run later. Opus plan (this), Opus R1 + `security-engineer` on 53.3 and 53.4, R2 on fix diffs, cap 3. |
| Size | L, 6 chunks, about 30 builder-hours for milestone 1 (plan 31: 1-2 weeks + keymap table) |
| Upstream lines | 2 (root `Cargo.toml` members + workspace dependency) |
| Crates | `zenith_migrate` (NEW), `zenith_ui` (2 additions), `zenith` (umbrella feature) |

Fork checked at `e18075c028` (branch `develop`).

## 1. Target (what the board shows)

### 1a. Wizard dialog, step 2 "Choose" (main)
- Scrim over the window (`T::rgba(T::SCRIM)`), dialog 1120 × 730 px, radius `T::R_MODAL` 12, `T::shadow_dialog_lg()`.
- Header 48 px (padding 0 10 0 18, border-bottom `c.border`): "Import from JetBrains" 14 px / 600; stepper "✓ Detect — ② Choose — ③ Preview — ④ Report" (done = check in `s.success`, current = filled `c.icon_accent` circle with number + 600 label, future = outlined circle muted); close ✕.
- Source line: `PS` product badge (pink 20 px) "PhpStorm 2025.2", path "~/Library/Application Support/JetBrains/PhpStorm2025.2 · project lumen-gallery"; right: "Scope" + segmented `✓ Global and project | Global | This project`.
- Table header 11 px caps muted: SETTING, FOUND IN YOUR IDE, IMPORTED TO (mono), STATUS. Rows 34 px: checkbox, setting name, what was found, target (mono 12 px), scope word (project / global), status tag `✓ Ready` (ok), `⚠ Partly mapped` (warn), `ⓘ Report only` (neutral). Keymap row selected (`c.element_selected`).
- 13 rows: Run configurations; Servers and Xdebug path mappings; PHP interpreters and Docker; Data sources; Keymap; Live templates; File templates; Code style; Excluded folders; HTTP client environments; Bookmarks; Inspection profile (unchecked); Installed plugins (unchecked).
- Info note (info bg): "Keymap: 142 of 160 JetBrains actions map to Zenith actions. The other 18 are listed in the report. Passwords and tokens are never imported."
- Footer 52 px (border-top): "11 of 13 selected"; `Back`, `Cancel esc`, `Preview changes ⏎` (primary, focused).

### 1b. Other steps and states
- Detect: "3 JetBrains installations found. Pick the one to import from." radio rows (PhpStorm 2025.2 `Newest`, WebStorm 2025.2, PhpStorm 2024.3 `Older`) with product badges and mono paths; checkboxes "Global settings: keymap, templates, plugins list" and "This project: lumen-gallery/.idea" + `found` tag; `Choose another folder…`; footer "Nothing is written until you confirm the preview." + `Cancel esc`, `Next ⏎`.
- Nothing found: search icon, "No JetBrains installation found", body naming the folders looked in, red line "Could not read …/PhpStorm2025.2/keymaps: permission denied.", `Choose a folder…` (primary), `Grant folder access`; footer `Cancel`, `Next` (disabled).
- Preview: left list "6 FILES WILL CHANGE" with `merge` / `new` tags (`.zenith/tasks.json` merge, `.zenith/debug.json` merge, `.zenith/databases.json` new, `.editorconfig` new, `~/.config/zenith/keymap.json` merge, `~/.config/zenith/snippets…` new); right: file name, `+9 −0`, JSON with added lines on `--diff-add-bg` with `+`; warn bar "Existing files are merged, never overwritten. Backups: tasks.json.backup-2026-11-30"; footer "6 files · 14 additions", `Back`, `Cancel`, `✓ Apply ⏎`.
- Report: tags `✓ 38 imported`, `⚠ 6 skipped`, `ⓘ 18 unsupported`, "Backups saved next to each file"; sections Imported (Run configurations "6 tasks, 3 debug", Path mappings "2 servers", Live templates "28"), Skipped (Data source "prod-replica" "password not imported, enter in Keychain"; File template "Blade Component" "uses #foreach"), Suggested extensions from your plugin list, Unsupported keymap actions; footer `Copy report`, `Open tasks.json`, `Done ⏎`.

## 2. Today (verified in code)

| Element | Status | Where | Gap |
|---|---|---|---|
| Import action, crate, any importer | MISSING | no `zenith_migrate` | Whole plan |
| Project config folder name | BUILT | `crates/paths/src/paths.rs:454 local_settings_folder_name() = ".zenith"`, `:503 .zenith/tasks.json`, `:526 .zenith/debug.json` | Plan 31 says `.zed/`; the board and code say `.zenith/`. Doc fix |
| Global config files | BUILT | `paths.rs:282 keymap_file`, `:294 tasks_file`, `:300 debug_scenarios_file`, `:364 snippets_dir` (under `config_dir()`) | none |
| JetBrains base keymap | BUILT | fork default `BaseKeymap::JetBrains` (`crates/zenith_welcome/src/customize.rs:70-76`) | Only custom bindings would need mapping (later milestone) |
| Task / debug JSON shapes | BUILT upstream | `crates/task/src/task_template.rs:24 TaskTemplate { label, command, args, env, cwd, .. }`, `crates/task/src/debug_format.rs:265 DebugScenario { adapter, label, build, config, tcp_connection }`; Xdebug adapter name `"Xdebug"`, `"request": "launch"`, `"port": 9003` (`docs/src/languages/php.md:174-190`) | none |
| JSON-with-comments merge | BUILT upstream | `crates/settings_json/src/settings_json.rs:548 append_top_level_array_value_in_json_text(text, &Value, tab_size) -> (Range<usize>, String)`, `:794 parse_json_with_comments`, `:674 infer_json_indent_size` (feature `editing`, default on, `settings_json/Cargo.toml:16`) | Use as is |
| XML reader | BUILT dep | `quick-xml = "0.41"` (`Cargo.toml:930`): `Reader::from_str`, `read_event` (`quick-xml-0.41.0/src/reader/slice_reader.rs:27,75`), `try_get_attribute` (`events/mod.rs:304`), `unescape_value` (`events/attributes.rs:299`) | Use as is |
| Line diff for preview | BUILT dep | `similar = "2.7"` (`Cargo.toml:978`) | Use `similar::TextDiff::from_lines` |
| Dialog frame at 1120 px | PARTIAL | UI-01 `DialogFrame` is fixed to `min(W_DIALOG 560, viewport − 32)` (UI-01 chunk 1.6) | Needs `.width(px)` (chunk 53.1) |
| Stepper (Detect / Choose / Preview / Report) | MISSING | not in UI-01 | New `zenith_ui::Stepper` (chunk 53.1) |
| Rows other than milestone 1 (keymap, templates, data sources, interpreters, code style, excluded folders, bookmarks, inspections, plugins) | OUT for this plan | plan 31 milestones 2-5 | Listed as "Not imported yet" (Decision 3) |

## 3. Decisions

1. **New crate `zenith_migrate`** (plan 31), umbrella feature `migrate` in the default set. Logic (detect, parse, plan, write) is UI-free and unit-tested; the wizard is a `ModalView`.
2. **Milestone 1 importers only** (plan 31 M1): run configurations (PHPUnit and npm, local interpreter) → `.zenith/tasks.json`; PHP servers with path mappings → `.zenith/debug.json` Xdebug launch entries; HTTP client environments (`http-client.env.json`, `http-client.private.env.json`) → report "used as is, no conversion" (plan 08 reads them directly). Everything else is plan 31 M2-M5.
3. **Choose step shows only rows that have an importer**, plus one muted line "Not imported yet: keymap, live templates, file templates, code style, data sources, interpreters, excluded folders, bookmarks, inspection profile, plugins." Rejected: showing all 13 rows with fake states (they would promise work that does not exist).
4. **Never overwrite** (plan 31): JSON arrays are appended with `append_top_level_array_value_in_json_text` (keeps comments and formatting); an entry whose `label` already exists is skipped and reported. Before the first write to an existing file, copy it to `<name>.backup-<YYYY-MM-DD>` (add `-2`, `-3` if taken). New files are created with their parent dir.
5. **Untrusted input rules (T2):**
   - Read at most 5 MiB per XML file; skip larger with "skipped: file too large".
   - Only the known configuration `type`s are mapped; anything else is "unsupported", never guessed.
   - Every imported string (command, args, paths) must be free of control characters (`char::is_control`) and newlines; else skip the entry.
   - `$PROJECT_DIR$` / `$MODULE_DIR$` are replaced by the project root; the result must stay inside the project (no `..` after normalising); else skip.
   - Commands are fixed per type (`vendor/bin/phpunit`, `npm`), never taken from the XML. Only arguments come from the XML (test directory, script name), each as one `args` element (never joined into a shell string).
   - Imported tasks never get `hooks` (no auto-run).
   - Secrets are never read: no `*.local.xml` data-source passwords, no Keychain.
   - The preview shows every written line; nothing is written before Apply.
6. **Scope segmented control** filters rows by scope (global / project). In milestone 1 every importer is project-scope, so "Global" shows the empty text "Nothing to import at global scope yet." Rejected: hiding the control (board shows it; later milestones add global rows).
7. **Entry points:** action `zenith_migrate::ImportFromJetBrains` (command palette, Search Everywhere's Find Action). No default key. The Settings button (board text "or Settings") waits for UI-11.
8. **`zenith_ui` additions** (the brief's rule: missing kit parts go in our own chunk inside `zenith_ui`): `DialogFrame::width(Pixels)` override and `Stepper`. Same naming style as UI-01.

## 4. Design → code mapping

| Board element | GPUI building block | Theme key / setting | Size |
|---|---|---|---|
| Dialog | `DialogFrame::new("zenith-migrate", "Import from JetBrains", &focus).width(px(1120.))` (53.1) inside `MigrateWizard: ModalView` with `fade_out_background → true` | `c.background`; shadow is DialogFrame's `T::shadow_float()` (board: `shadow_dialog_lg`; accepted difference, §7) | 1120 × 730 (height = `min(730, viewport − 64)`) |
| Stepper | `zenith_ui::Stepper::new("migrate-steps", &["Detect","Choose","Preview","Report"], current)` | done `s.success`, current `c.icon_accent`, future `c.text_muted` | 22 px circles, 13 px labels, 28 px connectors |
| Product badge | `div().size(px(20.)).rounded(T::R_BADGE)` + 2 letters 10 px bold | PS `T::rgb(T::AVATAR[0])` (0x8a4a7c, closest token to the board's pink), WS `T::rgb(T::LANG_TS)` (0x50a8ff), IJ `T::rgb(T::AVATAR[2])`; letters `c.background` | 20 px |
| Scope control | `Segmented::new("migrate-scope", "Scope", vec!["Global and project","Global","This project"], selected).on_select(..)` | UI-01 | 24 px |
| Table rows | `uniform_list` of `h_flex().h(px(34.))` rows; checkbox `ZCheckbox::new(id, state)`; target in mono: `div().font_buffer(cx).text_size(rems_from_px(12.))` (`crates/ui/src/styles/typography.rs:13 fn font_buffer`) | selected `c.element_selected` | 34 px |
| Status tags | `Badge::new("Ready", Tone::Ok)`, `("Partly mapped", Tone::Warn)`, `("Report only", Tone::Neutral)`, `("Not found", Tone::Neutral)` | | 18 px |
| Note | `ZBanner::new(Tone::Info, text)` | `s.info_background` | |
| Footer | DialogFrame `.footer(..)`: count label, `ZButton::secondary("back","Back")`, `ZButton::ghost("cancel","Cancel").key_hint(KeyCaps::new(vec![KeyCap::new("esc")]))`, `ZButton::primary("next","Preview changes").key_hint(KeyCaps::for_action(&menu::Confirm, window))` | | 52 px |
| Detect radios | `div().role(Role::RadioGroup)` with `ZRadio::new(id, label, selected).on_select(..)` rows 46 px | | |
| Nothing found | `EmptyState::new(IconName::MagnifyingGlass, "No JetBrains installation found").description(..).action(ZButton::primary(..,"Choose a folder…"))`; error line `InlineMessage::new(Tone::Error, ..)` | `s.error` | |
| Preview file list | left `v_flex().w(px(240.))` rows 24 px with `Badge::new("merge", Tone::Info)` / `("new", Tone::Ok)` | | |
| Preview diff | right: `uniform_list` of lines from `similar::TextDiff::from_lines(before, after)`; added lines `bg(c.editor_diff_hunk_added_background)` + "+" mark; mono | `--diff-add-bg` | 22 px lines |
| Backup bar | `ZBanner::new(Tone::Warn, "Existing files are merged, never overwritten.").title("Backups: <names>")` | | |
| Report | sections with `Icon` + header 13 px / 600 and rows `h_flex` label + right muted detail | | 24 px rows |

Dialog `Enter`: footer primary is the default; per UI-01 rules Enter on a focused kit control is handled by the control, so the wizard binds `menu::Confirm` on its root only to the primary action when no control handles it.

## 5. Build chunks

Common gates (each chunk):
`export CARGO_INCREMENTAL=0 DEVELOPER_DIR=/Applications/Xcode-27.2.0.app/Contents/Developer CARGO_TARGET_DIR=/Users/radiustheme/GithubRepos/zed/target`
`df -h ~` (stop if < 30 GiB free)
`cargo check -p zenith` ; `cargo nextest run -p <crates of the chunk>` ; `cargo clippy -p <crates of the chunk> --tests -- -D warnings`.
Branch `ui/53-migration` from `develop`.

### Chunk 53.1 — `zenith_ui`: `DialogFrame::width` and `Stepper`

- Files: EDIT `crates/zenith_ui/src/surface.rs`; NEW `crates/zenith_ui/src/stepper.rs`; EDIT `crates/zenith_ui/src/zenith_ui.rs` (`pub mod stepper; pub use stepper::Stepper;`).
- Steps:
  1. `DialogFrame`: add field `width: Option<Pixels>` and `pub fn width(mut self, width: Pixels) -> Self`. In render use `self.width.map(|w| w.min(window.viewport_size().width - px(32.))).unwrap_or_else(|| dialog_width(..))`.
  2. `Stepper`:
     ```rust
     #[derive(IntoElement)]
     pub struct Stepper { id: ElementId, steps: Vec<SharedString>, current: usize }
     impl Stepper { pub fn new(id: impl Into<ElementId>, steps: &[&str], current: usize) -> Self }
     ```
     Render `h_flex().id(id).gap(px(10.)).role(Role::List).aria_label(format!("Step {} of {}", current + 1, steps.len()))`; per step `h_flex().gap(px(8.))` with a 22 px circle (done: `Icon::new(IconName::Check)` `Color::Success` in an outlined circle; current: filled `c.icon_accent`, number in `c.background`, label weight 600 `c.text`; future: 1 px `c.border_variant` outline, number and label `c.text_muted`), then a 28 × 1 px connector `c.border_variant` between steps. Each step `role(Role::ListItem)`, `aria_label("Detect, done" | "Choose, current step" | "Preview, not started")`.
- Tests: `dialog_frame_width_clamps`: helper `fn frame_width(w: Option<Pixels>, viewport: Pixels) -> Pixels` extracted and tested: `(Some(1120), 1400) == 1120`, `(Some(1120), 900) == 868`, `(None, 1400) == 560`. `stepper_aria_labels`: pure `fn step_label(step, ix, current) -> String`: `("Detect",0,1) == "Detect, done"`, `("Choose",1,1) == "Choose, current step"`, `("Report",3,1) == "Report, not started"`.
- Commit: `feat(zenith_ui): dialog width override and stepper`
- Reviewers: `code-reviewer`, `accessibility-engineer`.

### Chunk 53.2 — Crate and detection

- Files: NEW `crates/zenith_migrate/{Cargo.toml, src/zenith_migrate.rs, src/detect.rs, src/tests.rs}`; EDIT root `Cargo.toml` (§6), `crates/zenith/Cargo.toml`, `crates/zenith/src/zenith.rs`.
- Steps:
  1. `script/new-crate zenith_migrate` (GPL-3.0-or-later). Deps: `anyhow`, `chrono`, `gpui`, `menu`, `paths`, `project`, `quick-xml`, `serde`, `serde_json`, `settings_json`, `similar`, `ui`, `util`, `workspace`, `zenith_ui`, `fs` (`.workspace = true`). Dev: `gpui`/`workspace`/`project`/`settings` with `test-support`, `tempfile`, `pretty_assertions`.
  2. Root `Cargo.toml`: after `    "crates/zenith_local_settings_trust",` (or any `zenith_*` member line; use the alphabetical neighbour) add `    "crates/zenith_migrate",`; in `[workspace.dependencies]` next to the other `zenith_*` lines add `zenith_migrate = { path = "crates/zenith_migrate" }`. Umbrella: `migrate = ["dep:zenith_migrate"]`, add `"migrate"` to `default`, optional dep, `#[cfg(feature = "migrate")] zenith_migrate::init(cx);`, and `"zenith_migrate" => cfg!(feature = "migrate"),` in `fn linked` (`crates/zenith/src/zenith.rs:131-150`).
  3. Declare `actions!(zenith_migrate, [ImportFromJetBrains])` with the doc comment `/// Imports run configurations and debug servers from PhpStorm or WebStorm.` Do not register a handler yet; chunk 53.5 registers it with the wizard. `pub fn init(_cx: &mut App) {}` for now.
  4. `detect.rs` (pure, std::fs, called from a background task):
     ```rust
     #[derive(Clone, Debug, PartialEq, Eq)]
     pub struct Installation { pub product: Product, pub version: String, pub dir: PathBuf }
     #[derive(Clone, Copy, Debug, PartialEq, Eq)] pub enum Product { PhpStorm, WebStorm, IntelliJIdea }
     #[derive(Debug, PartialEq, Eq)] pub struct Detection { pub installations: Vec<Installation>, pub project_idea: Option<PathBuf>, pub errors: Vec<(PathBuf, String)> }
     /// Lists `<root>/<Product><Version>` dirs, newest version first; `.idea` under `project_root`.
     pub fn detect(jetbrains_root: &Path, project_root: Option<&Path>) -> Detection
     pub fn default_jetbrains_root() -> PathBuf // util::paths::home_dir().join("Library/Application Support/JetBrains")
     pub fn parse_dir_name(name: &str) -> Option<(Product, String)> // "PhpStorm2025.2" -> (PhpStorm, "2025.2")
     ```
     Version order: split on `.`, compare numerically. Permission errors on reading a dir go to `errors` with the text `"permission denied"`; a missing root is not an error (empty list).
- Tests: `parse_dir_name("PhpStorm2025.2") == Some((PhpStorm, "2025.2"))`, `("WebStorm2024.3")`, `("IntelliJIdea2025.1")`, `("GoLand2025.2") == None`, `("PhpStorm") == None`; `detect_orders_newest_first` (tempdir with `PhpStorm2024.3`, `PhpStorm2025.2`, `WebStorm2025.2` ⇒ order PhpStorm2025.2, WebStorm2025.2, PhpStorm2024.3; ties by product name); `detect_finds_project_idea`; `detect_reports_permission_denied` (unix: dir mode 000 ⇒ one error with "permission denied"; restore mode in the test's end).
- Commit: `feat(zenith_migrate): crate and JetBrains detection`

### Chunk 53.3 — Plan and write: merge, backups, never overwrite (S)

- Goal: turn importer output into previewable writes, and apply them safely.
- Files: NEW `src/plan.rs`, `src/write.rs`; EDIT `tests.rs`.
- Steps:
  1. `plan.rs`:
     ```rust
     pub enum Target { ProjectTasks, ProjectDebug }   // more in later milestones
     pub struct Entry { pub target: Target, pub label: String, pub value: serde_json::Value }
     pub struct PlannedFile { pub path: PathBuf, pub exists: bool, pub before: String, pub after: String, pub added_lines: usize, pub skipped_labels: Vec<String> }
     /// Builds the new text of each target file from its current text (empty when missing).
     pub fn plan(project_root: &Path, entries: &[Entry], read: impl Fn(&Path) -> Option<String>) -> anyhow::Result<Vec<PlannedFile>>
     ```
     For each target path (`project_root.join(paths::local_tasks_file_relative_path().as_std_path())` and the debug one): `before` = current text or `"[]\n"` when missing; parse with `settings_json::parse_json_with_comments::<Vec<serde_json::Value>>` (error ⇒ return `Err` naming the file: never write into a file we cannot parse); collect existing labels; for each new entry with a new label, apply `append_top_level_array_value_in_json_text(&text, &value, infer_json_indent_size(&text))` and splice the returned range; equal label ⇒ push to `skipped_labels`. `added_lines` = count of `similar` insert lines.
  2. `write.rs`:
     ```rust
     /// Writes each planned file. Existing files are first copied to `<name>.backup-<date>`.
     /// Refuses a target that is a symlink. Returns the backup paths.
     pub fn apply(files: &[PlannedFile], today: chrono::NaiveDate) -> anyhow::Result<Vec<PathBuf>>
     pub fn backup_path(path: &Path, today: chrono::NaiveDate, exists: impl Fn(&Path) -> bool) -> PathBuf
     ```
     Order per file: `symlink_metadata` ⇒ symlink ⇒ `Err`; backup with `std::fs::copy` when `exists`; write `after` to `<path>.tmp` then `rename` (atomic replace). Create parent dirs for new files. Run on the background executor from the UI.
- Tests:
  - `plan_appends_and_keeps_comments`: before `"[\n  // existing: Format with Pint\n  { \"label\": \"Pint\", \"command\": \"vendor/bin/pint\" }\n]\n"`, one entry `PHPUnit: Feature tests` ⇒ `after` still contains `// existing: Format with Pint` and parses to 2 entries; `added_lines > 0`.
  - `plan_skips_duplicate_label`: entry label `Pint` ⇒ `after == before`, `skipped_labels == ["Pint"]`.
  - `plan_missing_file_creates_array`: no file ⇒ `exists == false`, `after` parses to 1 entry.
  - `plan_refuses_unparseable_file`: before `"[ { oops"` ⇒ `Err` whose message contains `tasks.json`.
  - `backup_path_adds_suffix`: `tasks.json` + 2026-11-30 ⇒ `tasks.json.backup-2026-11-30`; when that exists ⇒ `tasks.json.backup-2026-11-30-2`.
  - `apply_writes_backup_then_file` (tempdir): original text preserved in the backup, new text in place.
  - `apply_refuses_symlink_target` (unix): target is a symlink ⇒ `Err`, link target unchanged.
- Commit: `feat(zenith_migrate): merge into tasks and debug files with backups`
- Reviewers: `code-reviewer`, `security-engineer`.

### Chunk 53.4 — Milestone 1 importers from `.idea` (S)

- Precondition: owner fixtures (Q1) copied to `crates/zenith_migrate/test-data/<name>/.idea/…` (sanitized: no hostnames, no usernames). If there are none, stop and report; do not invent XML.
- Files: NEW `src/xml.rs`, `src/run_configs.rs`, `src/servers.rs`, `src/report.rs`; EDIT `tests.rs`.
- Steps:
  1. `xml.rs`: `pub const MAX_XML: u64 = 5 << 20;` `pub fn read_xml(path: &Path) -> Result<String, Skip>` (size check via metadata before reading; `Skip::TooLarge`, `Skip::Unreadable(String)`); `pub fn safe_str(s: &str) -> Option<&str>` (None if any `char::is_control`); `pub fn project_relative(raw: &str, project_root: &Path) -> Option<String>`: replace `$PROJECT_DIR$` and `$MODULE_DIR$` with the root, normalise components, reject `..` that leaves the root, return the path relative to the root with `/` separators.
  2. `run_configs.rs`: walk `<idea>/workspace.xml` and every `<project>/.run/*.run.xml`. With `quick_xml::Reader::from_str(&text)` and a `read_event()` loop, find `configuration` elements (`Event::Start`/`Event::Empty`, `e.name().as_ref() == b"configuration"`), read `name` and `type` via `e.try_get_attribute(..)?.map(|a| a.unescape_value())`. Map, from the fixtures:
     - `type="PHPUnitRunConfigurationType"`: child `TestRunner` attribute `directory` (or `file`) ⇒ `Entry { target: ProjectTasks, label: format!("PHPUnit: {name}"), value: json!({"label": .., "command": "vendor/bin/phpunit", "args": [<project_relative(dir)>], "cwd": "$ZED_WORKTREE_ROOT"}) }`. A configuration that names a remote/Docker interpreter (any `interpreter`/`remote` attribute or child present in the fixture) ⇒ report `Skipped(name, "uses a remote interpreter; import it after plan 11")`.
     - `type="js.build_tools.npm"`: children `command value` (e.g. `run`) and `scripts/script value` ⇒ `{"label": format!("npm: {script}"), "command": "npm", "args": ["run", script]}`; only `command == "run"` is mapped, others ⇒ unsupported.
     - Any other `type` ⇒ `Unsupported(name, type)`.
     Every string through `safe_str`; any `None` ⇒ `Skipped(name, "contains control characters")`.
  3. `servers.rs`: `<idea>/php.xml`, component `PhpProjectServersManager`, each `server` with `name` and `path_mappings/mapping` (`local-root`, `remote-root`) ⇒ `Entry { target: ProjectDebug, label: format!("Xdebug: {name}"), value: json!({"label": .., "adapter": "Xdebug", "request": "launch", "port": 9003, "pathMappings": { remote_root: format!("${{ZED_WORKTREE_ROOT}}/{rel}") /* rel empty ⇒ "${ZED_WORKTREE_ROOT}" */ }}) }`. `remote-root` must be an absolute POSIX path without control chars; `local-root` must pass `project_relative`.
  4. `report.rs`: `pub enum Outcome { Imported { what: String, detail: String }, Skipped { what: String, why: String }, Unsupported { what: String, why: String } }` and `pub fn http_env(project_root) -> Vec<Outcome>` (files `http-client.env.json`, `http-client.private.env.json` found ⇒ `Imported { what: "HTTP client environments", detail: "used as is, no conversion" }`; the private file is never read).
  5. `pub fn import_project(project_root: &Path) -> (Vec<Entry>, Vec<Outcome>)` combines them.
- Tests (golden, from fixtures): for each fixture dir, `import_project` entries serialised with `serde_json::to_string_pretty` equal `test-data/<name>/expected.json` (written by hand from the fixture, reviewed by the owner). Plus unit tests: `project_relative("$PROJECT_DIR$/tests/Unit", "/p") == Some("tests/Unit")`, `("$PROJECT_DIR$/../etc", "/p") == None`, `safe_str("a\nb") == None`, `read_xml` on a 6 MiB file ⇒ `Skip::TooLarge`, an unknown configuration type ⇒ one `Unsupported`, a PHPUnit config whose directory has a newline ⇒ `Skipped`, a `<!DOCTYPE … [<!ENTITY …>]>` file parses without expanding the entity (the value stays literal or the configuration is skipped; never a file read).
- Commit: `feat(zenith_migrate): import PHPUnit and npm run configurations and Xdebug servers`
- Reviewers: `code-reviewer`, `security-engineer`, `php-wordpress-laravel-engineer` (JetBrains formats).

### Chunk 53.5 — Wizard: Detect and Choose

- Files: NEW `src/wizard.rs`; EDIT `zenith_migrate.rs` (register the action), `tests.rs`.
- Steps:
  1. `pub struct MigrateWizard { focus: FocusHandle, step: Step, detection: Option<Detection>, selected_install: usize, include_global: bool, include_project: bool, scope: usize, rows: Vec<ChooseRow>, entries: Vec<Entry>, outcomes: Vec<Outcome>, planned: Vec<PlannedFile>, error: Option<SharedString>, project_root: Option<PathBuf>, workspace: WeakEntity<Workspace>, _task: Option<Task<()>> }`, `enum Step { Detect, Choose, Preview, Report }`. `impl ModalView` with `fade_out_background → true`; `impl EventEmitter<DismissEvent>`; `impl Focusable`.
  2. Register: `workspace.register_action(|workspace, _: &ImportFromJetBrains, window, cx| { let root = first visible worktree abs path; workspace.toggle_modal(window, cx, |window, cx| MigrateWizard::new(root, workspace_weak, window, cx)) })` (`workspace/src/workspace.rs:8958`; pattern `zenith_php_tools/src/php_modal.rs:41`).
  3. `new` spawns `cx.background_spawn(async move { detect(&default_jetbrains_root(), root.as_deref()) })` and stores the result; while running show `Spinner::new("Looking for JetBrains installations")`.
  4. Detect render per §1b; empty state when `installations.is_empty() && project_idea.is_none()`; `errors` ⇒ `InlineMessage::new(Tone::Error, format!("Could not read {}: permission denied.", short_path))`. `Choose a folder…` uses `cx.prompt_for_paths(PathPromptOptions { files: false, directories: true, multiple: false, prompt: None })` and re-runs `detect` with that folder as the root's single installation dir or project. Omit "Grant folder access" (Q3).
  5. Next ⇒ run `import_project` on the background executor ⇒ `Choose` with rows: "Run configurations" (found: "N PHPUnit, M npm"; target `.zenith/tasks.json`; project; status Ready, or Partly mapped when any Skipped/Unsupported for it), "Servers and Xdebug path mappings" (`.zenith/debug.json`), "HTTP client environments" ("used as is, no conversion"; Report only), then the muted "Not imported yet: …" line (Decision 3). Rows without findings show `Badge::new("Not found", Tone::Neutral)` and a disabled checkbox.
  6. Footer counter `format!("{selected} of {total} selected")`; `Preview changes` disabled when nothing selected.
  7. Keys: `menu::Cancel` ⇒ dismiss; `menu::Confirm` on the root ⇒ the step's primary button; Tab cycling copies `move_focus` from `crates/zenith_deploy/src/dialog.rs:1513-1534` (errata 4) unless UI-01's `zenith_ui::focus::move_focus` is merged.
- Tests (`VisualTestContext`, errata 1 and 3): `wizard_opens_from_action` (dispatch `ImportFromJetBrains` ⇒ `workspace.active_modal::<MigrateWizard>(cx).is_some()`); `choose_counts_selection` (pure `fn selected_text(selected, total) == "2 of 3 selected"`); `esc_dismisses`; `empty_detection_shows_empty_state` (inject a `Detection` with no installations through a `#[cfg(test)] fn set_detection`).
- Commit: `feat(zenith_migrate): import wizard detect and choose steps`
- Reviewers: `code-reviewer`, `accessibility-engineer`.

### Chunk 53.6 — Wizard: Preview, Apply, Report (S)

- Files: EDIT `src/wizard.rs`, `tests.rs`.
- Steps:
  1. Preview ⇒ `plan(project_root, &selected_entries, |p| std::fs::read_to_string(p).ok())` on the background executor; plan error ⇒ `ZBanner::new(Tone::Error, msg).title("Cannot merge into this file")` and Apply disabled.
  2. Left list rows: relative file name + `merge` / `new` tag; selected file's diff on the right from `similar::TextDiff::from_lines(&before, &after)` (equal lines muted, inserts on `c.editor_diff_hunk_added_background` with "+"). Header shows `+{added_lines} −0`. Footer `format!("{n} files · {a} additions")`.
  3. Warn bar lists backup names that `apply` will create (`backup_path` with `chrono::Local::now().date_naive()`).
  4. Apply ⇒ `cx.background_spawn(apply(..))`; on error stay on Preview with the error banner (nothing half-written is reported as success: `apply` writes file by file; on the first error it stops and the banner names the files already written and their backups).
  5. Report: counts from `outcomes` + imported entries; sections Imported / Skipped / Unsupported; `Copy report` (plain text, one line per outcome) via `cx.write_to_clipboard(ClipboardItem::new_string(text))`; `Open tasks.json` ⇒ `workspace.open_path` of the project tasks file; `Done` dismisses.
- Tests: `preview_lists_merge_and_new` (one existing tasks.json, no debug.json ⇒ tags `merge`, `new`); `apply_then_report_counts` (tempdir project + fixture: after Apply the tasks file has the new labels, backup exists, report shows `imported == N`); `apply_error_keeps_preview` (target dir read-only ⇒ step stays `Preview`, error set); `report_text_literal` for a fixed outcome list.
- Commit: `feat(zenith_migrate): preview, apply with backups and report`
- Reviewers: `code-reviewer`, `security-engineer`, `accessibility-engineer`.

## 6. Upstream hooks

| File | Anchor line | Inserted line(s) | Why |
|---|---|---|---|
| `Cargo.toml` (root) | the `members` line of the alphabetically previous `zenith_*` crate | `    "crates/zenith_migrate",` | members are explicit |
| `Cargo.toml` (root) | the `[workspace.dependencies]` line of the same neighbour | `zenith_migrate = { path = "crates/zenith_migrate" }` | workspace dependency |

Total 2.

## 7. Visual acceptance

Running app, a project with a `.idea` folder (fixture copy), next to board 51:
- [ ] Command palette "zenith migrate: import from jet brains" opens the dialog over a dimmed window, 1120 px wide (narrower windows: 32 px margin).
- [ ] Stepper shows the current step filled blue, done steps with a green check, future steps outlined.
- [ ] Detect lists installations newest first with radios; Tab reaches the radios, checkboxes, `Choose another folder…`, Cancel, Next; Enter = Next.
- [ ] No installations and no `.idea`: search icon, "No JetBrains installation found", `Choose a folder…`.
- [ ] Choose: three rows (run configurations, Xdebug servers, HTTP environments) with 34 px height, mono targets, tags; the "Not imported yet" line; footer count; `Preview changes` disabled with nothing selected.
- [ ] Preview: file list with merge/new tags; diff shows only added lines in green with "+"; warn bar names the backups.
- [ ] Apply: files written, backups next to them, Report counts match; `Open tasks.json` opens it.
- [ ] Imported tasks appear in the task picker; running one runs `vendor/bin/phpunit tests/Unit` (args separate).
- [ ] Esc closes from any step without writing.
- [ ] Shadow: DialogFrame's float shadow, not the board's large one (accepted difference).

## 8. Risks and pitfalls

- Guessing JetBrains XML: the formats are only as good as the fixtures. Map nothing that is not in a fixture.
- Shell injection: never build a `command` from XML text, never join args into one string.
- Writing into a file that failed to parse would destroy the user's comments or data: `plan` must return `Err` and the UI must block Apply.
- Blocking the main thread: detection, parsing, planning and writing all run on `background_spawn`.
- `quick-xml` has advisories in the current lockfile (fork-findings line 187: "quick-xml x3", shared with upstream). Note it for `security-engineer`; parsing stays bounded (5 MiB, no entity expansion).
- `$ZED_WORKTREE_ROOT` in `cwd` / `pathMappings`: task variables (`crates/task/src/task.rs`) are named `ZED_*` upstream; do not rename them.
- Tests touching file modes (000, read-only) must restore modes so tempdir cleanup works.

## 9. Builder prompt (paste-ready)

```
You are a Rust/GPUI implementer on Zenith, a fork of the Zed editor. This plan is tier T2: it parses untrusted XML from a project's .idea folder and writes the user's config files.
Repo: /Users/radiustheme/GithubRepos/zed, branch develop. Create branch ui/53-migration from develop.
Follow UI-53-phpstorm-migration.md, chunk 53.1 only, then stop and report. (Repeat for 53.2 to 53.6 in order, one commit each, after review. 53.4 needs the owner's fixtures: stop if they are missing.)
Fork rules:
- New code in crates/zenith_migrate and crates/zenith_ui (GPL-3.0-or-later). Upstream edits: only the 2 root Cargo.toml lines in plan §6. crates/zenith/** is a fork crate.
- Keys only in assets/keymaps/zenith.json (none in this plan).
- Nothing user-visible says "Zed" (except "Zed Agent"); task variables named ZED_* stay as they are.
- Never write a file you could not parse; always back up before changing an existing file; never overwrite.
- Never build a shell command from imported text; commands are fixed per type, args come from XML one element each.
- File and XML work runs on background_spawn, never on the main thread.
Gates (after the last edit, unpiped, report exit codes):
  export CARGO_INCREMENTAL=0 DEVELOPER_DIR=/Applications/Xcode-27.2.0.app/Contents/Developer CARGO_TARGET_DIR=/Users/radiustheme/GithubRepos/zed/target
  df -h ~   (stop if less than 30 GiB free)
  cargo check -p zenith
  cargo nextest run -p zenith_ui          (53.1)  /  -p zenith_migrate  (53.2-53.6)
  cargo clippy -p <same crate> --tests -- -D warnings
Stop and report instead of guessing when an API in the plan does not compile.
Never push. Never edit upstream files beyond plan §6. Never delete, skip or weaken a test.
Report: files changed, gate commands with exit codes, screenshots needed (plan §7).
```

## 10. Open questions for the owner

1. Fixtures: chunk 53.4 needs 2-3 sanitized `.idea` folders (and `.run/*.run.xml` if you use them) from real PhpStorm/WebStorm projects, with PHPUnit, npm and an Xdebug server. Recommendation: provide them before 53.4; no importer is written without them.
2. Milestone 1 only (run configs, Xdebug servers, HTTP envs) for this plan, keymap/templates/data sources/interpreters/code style/excluded folders/bookmarks later (plan 31 M2-M5)? Recommendation: yes.
3. "Grant folder access" (board): reading `~/Library/Application Support/JetBrains` needs no macOS permission for a normal app. Recommendation: drop the button; keep `Choose a folder…`.
4. Excluded folders: writing `file_scan_exclusions` in `.zenith/settings.json` replaces the default list and hides `vendor/` from the language servers. Recommendation: report only, even in a later milestone, unless you want it.
5. Docker-interpreter PHPUnit configs (board's `docker compose exec app vendor/bin/phpunit`): skipped until plan 11 (interpreters). Accept?
6. Plan 31 says `.zed/` targets; the code uses `.zenith/`. Recommendation: fix plan 31 (docs-editor).
