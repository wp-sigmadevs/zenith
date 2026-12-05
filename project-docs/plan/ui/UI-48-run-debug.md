# UI-48 — Run and debug

| | |
|---|---|
| Boards | v3 `g10-editor-run/58-run-debug.html` (+ original `claude-design/Debugging.dc.html`, `Run.dc.html`) |
| Feature plan | project-docs/plan/03-config-layer.md (tasks/debug config), project-docs/plan/14-ui-toolbar.md (run widget: BUILT in `zenith_title_bar/src/run.rs`) |
| Depends on | UI-00, UI-01 (`DialogFrame`, `TextField`, `Segmented`, `ZCheckbox`, `ZButton`, `Select`, `InlineMessage`, `StatusDot`, `KeyCap`), UI-45 (interpreters, for "Run on"; until then "This machine" only). UI-46 and UI-47 do not depend on this plan; UI-46's "Edit configurations…" switches to this dialog once it ships. |
| Tier | T2 (writes project `tasks.json` / `debug.json` that run commands; spawns the project's PHP interpreter for "Validate setup") |
| Size | L, 6 chunks (+1 owner-gated keymap chunk), about 22 builder-hours |
| Upstream lines | 2 (root `Cargo.toml` for `zenith_run_configs`) |
| Crates | NEW `zenith_run_configs`; EDIT `zenith_ui` (one small kit addition), fork file `crates/zenith_title_bar/src/run.rs` (1 line), `crates/zenith/{Cargo.toml,src/zenith.rs}`, `assets/keymaps/zenith.json` |

Verified against `~/GithubRepos/zed` `develop` @ `e18075c028`. `c.` / `s.` / `T::` as in UI-00-01-NAMES.md.

## 1. Target (what the board shows)

1. **Paused Xdebug session** (main window): editor with breakpoint gutter marks (filled red = line, red "?" = conditional, hollow = disabled, amber diamond = logpoint, blue ▶ = paused line with row bg `c.element_selected`) and inline values (`$code = "SPRING20"`, italic, `c.text_placeholder`). Bottom tool window tabs "Run | Debug: phpunit CartServiceTest | Problems 3 | Terminal". Debug toolbar (resume, pause-ish, stop red, step over/into/out, run to cursor, mute breakpoints, more) and a right key-hint row "F8 over  F7 into  ⇧F8 out  ⌥F9 run to cursor  ⌘F8 breakpoint". Three columns: FRAMES ("Xdebug 3.4 · 127.0.0.1:9003 · connected", frames with file:line right, vendor frames muted, "9 vendor frames hidden"), VARIABLES (tree with type at right; selected `$coupon = null` row; focus ring on `$code`), WATCHES (expressions, an evaluation error in `s.error`, "+ New watch, press ↵"). Status bar left "Paused at CartService.php:33".
2. **Keyboard legend** (design note under the window): ⌃R run, ⌃D debug, ⌘F2 stop, F8 step over, F7 step into, ⌥⌘R resume.
3. **Run/Debug Configurations dialog** (card "⌃⌥R to open"): title "Run/Debug Configurations" + ×. Left tree ~220 px with toolbar (+, ×, copy, sort): groups PHP Script / PHPUnit / Pest / npm / Templates; selected "phpunit: CartServiceTest" with an "edited" tag. Right form (label column 150 px right-aligned `c.text_muted`, gap 10, rows 26): Name; Run on (select "Docker: php:8.5-cli", 260 wide); Test scope segmented (Method | Class | Directory | Config file); Class (error border `s.error_border`, Browse icon button) + error "Class not found. Check the spelling or pick one with Browse."; Method; Configuration file + Browse + note "Found, PHPUnit 11.4"; Environment (`APP_ENV=testing;DB_CONNECTION=sqlite`); Test runner options; checkboxes "Debug with Xdebug" (on), "Collect coverage"; caps "BEFORE LAUNCH" with row "Run npm script: build" + ×. Footer (top border `c.border_variant`, bg `c.background`): left error "1 error: Run and Apply are disabled until fixed" (`s.error`); Cancel, Apply (disabled), Run ⌃R (primary, disabled), Debug ⌃D (primary, disabled, FOCUSED: stays focusable, aria-disabled).
4. **Other configuration types**: PHP Script (File + Browse, Arguments, Interpreter); Pest (Test scope, Directory + Browse, Options); npm (package.json + Browse, Command, Script, Node "Project, v22.11.0", note "Using .nvmrc").
5. **Run tool window** (3 states): toolbar 32 high (rerun, stop, restore; right hints "⌘R rerun ⌘F2 stop"); mono output 20 px lines (`✔` lines `T::OK_SOFT`, `✘` lines `T::ERR_SOFT`, file:line links underlined); footer: spinner "Running 00:04.2 … 2 passed, 1 running" / ✓ "Process finished with exit code 0 00:00.9" (`s.success`) / ✗ "Process finished with exit code 1 00:01.1" (`s.error`).
6. **Debugger, waiting for connection**: pulsing dot (`T::AGENT`), "Listening for Xdebug on 127.0.0.1:9003", text "Waiting for an incoming connection. Set a breakpoint, then load the page or run a script.", code card (# browser URL, # CLI `php -dxdebug.mode=debug bin/import-coupons.php`), caps "PATH MAPPINGS" `/var/www/html to ~/Sites/larkspur-shop`, buttons "Stop listening ⌘F2", "Validate setup".
7. **Debugger, connection timed out**: ✗ "No connection after 60 s" (`s.error`), "Xdebug never reached Zenith. Checked:" then a checklist (✓ "Port 9003 is open on this machine"; ✗ "xdebug.client_host is not reachable from the container" + "Currently 127.0.0.1. Inside Docker use host.docker.internal."; ✓ "Path mapping /var/www/html is set"; ✗ "xdebug.start_with_request is off" + "Set to yes, or send the XDEBUG_SESSION cookie."); buttons "Open Debug settings" (primary), "Retry ⌘R".
8. **Breakpoints list**: rows with checkbox, kind glyph, `File.php:24`, kind pill right (line, conditional, disabled, logpoint, on uncaught); condition / log text under the name; "Any exception" row; footer hints "⌘F8 toggle  ⇧⌘F8 list  right-click gutter for condition".

Decoration only: title bar, project tree, editor text, the Keyboard legend line, footnotes.

## 2. Today (verified in code)

| Element | Status | Where | Gap |
|---|---|---|---|
| Debug panel: frames, variables, console, breakpoints, modules | BUILT upstream | `crates/debugger_ui/src/session/running/{stack_frame_list,variable_list,console,breakpoint_list}.rs`; panes enum `crates/debugger_ui/src/persistence.rs:19-28` | look follows UI-00 theme; layout is upstream's |
| Watches | PARTIAL (upstream) | watchers live inside the Variables list (`variable_list.rs:40-43` `AddWatch`/`RemoveWatch`, `DapEntry::Watcher` `:101`) | no separate WATCHES column; accepted (§3 D6) |
| Vendor frames collapsed | BUILT upstream | `stack_frame_list.rs:88` `StackFrameEntry::Collapsed`, `:304-305` (Deemphasize / Subtle hints) | wording differs; accept |
| Inline values in editor | BUILT upstream | `assets/settings/default.json:872` `inlay_hints.enabled: true`, `:876` `show_value_hints: true` | none |
| Breakpoint gutter kinds | BUILT upstream | icons `debug_breakpoint`, `debug_disabled_breakpoint`, `debug_log_breakpoint`, `debug_disabled_log_breakpoint` (`assets/icons/`); list kinds `breakpoint_list.rs:41`, `:69-70` (Condition, HitCondition), exceptions `:177` | conditional "?" glyph and kind pills differ; accept |
| Debug toolbar | BUILT upstream | actions `crates/debugger_ui/src/debugger_ui.rs:33-69` | key-hint row MISSING, UPSTREAM-HEAVY (inside `debugger_ui`); OUT |
| "Xdebug 3.4 · 127.0.0.1:9003 · connected" frame header | UPSTREAM-HEAVY | would be inside `stack_frame_list.rs` | OUT; the status item (chunk 48.4) shows connection state |
| Status bar "Paused at File:line" | MISSING | session API: `DapStore::sessions` `crates/project/src/debugger/dap_store.rs:602`, `DapStoreEvent` `:59-69`, `SessionEvent::Stopped` `crates/project/src/debugger/session.rs:796`, `Session::threads` `:1804`, `thread_status` `:1800`, `stack_frames` `:2494-2498`, `ThreadStatus` `:99-106` | new status item |
| Waiting-for-connection card, timeout checklist | MISSING | none | status item + popover card (48.4, 48.5) |
| Run widget (config dropdown ▶ 🐞 ■ ↻) | BUILT (fork) | `crates/zenith_title_bar/src/run.rs:1-60`, menu `:471-503`, "Edit Configurations…" → `zed_actions::OpenProjectTasks` `:497-500` | point "Edit Configurations…" at the new dialog |
| Run/Debug Configurations dialog | MISSING | upstream `debugger_ui::new_process_modal` (`crates/debugger_ui/src/new_process_modal.rs`, 1667 lines) is a one-shot launcher, not a config editor | new dialog |
| Run tool window (header, exit-code footer) | PARTIAL (upstream) | task terminals with `show_summary` (`crates/task/src/task.rs:71`); clickable `path:line` already in terminals | footer strip and Run tab OUT here (Q2; UI-35 owns the terminal) |
| tasks.json / debug.json locations | BUILT (fork) | `paths::local_tasks_file_relative_path` `crates/paths/src/paths.rs:503`, `local_debug_file_relative_path` `:526` (`.zenith/…`, fork-findings.md:28) | write there |
| Comment-preserving JSON array edits | BUILT upstream | `settings_json::append_top_level_array_value_in_json_text` `crates/settings_json/src/settings_json.rs:548`, `replace_top_level_array_value_in_json_text` `:414` (caller `crates/settings/src/keymap_file.rs:955-962`), `parse_json_with_comments` `:794` | reuse |
| PhpStorm debug keys | PARTIAL | JetBrains base keymap is the default (`assets/settings/default.json:39`) and binds F7/F8/⇧F8, `ctrl-f2` Stop, `ctrl-f8` breakpoint (`assets/keymaps/macos/jetbrains.json:16-23,73`) | ⌃R/⌃D/⌘F2/⌥⌘R/⌥F9/⌘F8 are board assumptions: Q1, chunk 48.6 |

## 3. Decisions

- **D1. New crate `zenith_run_configs`** for the dialog and the debug status item. Rejected: inside `zenith_title_bar` (always built, depended on by upstream `title_bar`; a large dialog there grows every build). It depends on `zenith_title_bar` for `RunModel::for_project` / `select` (`run.rs:136`, `:173`) so Run / Debug in the dialog launch through the existing widget; `zenith_title_bar` is infrastructure, not a feature crate (plan 02 rule is about feature crates).
- **D2. Source of truth = `.zenith/run-configurations.json`** (our file, plain JSON, one entry per configuration with its form fields). On Apply we regenerate the matching entries in `.zenith/tasks.json` (always) and `.zenith/debug.json` (PHP kinds with "Debug with Xdebug" on). Generated entries carry the tag `"zenith-run-config"` (TaskTemplate `tags`) or the config key `"zenith_run_config": true` (DebugScenario `config` is free JSON, `crates/task/src/debug_format.rs:274`); only entries with that mark are replaced or removed. Hand-written tasks are never touched. Rejected: parsing the form back from generated commands (lossy), keeping configs only in our file (upstream task inventory reads only tasks.json/debug.json, `crates/project/src/task_inventory.rs:765`, `:884`).
- **D3. Kinds v1:** PHPUnit, Pest, PHP Script, npm. Debug only for PHP kinds (Xdebug launch with `program`, as `docs/src/languages/php.md:183-188`). npm Debug disabled with tooltip. "Templates", "Before launch", "Collect coverage", the sort button and Node version detection are OUT (Q3).
- **D4. "Run on"** is a `Select` with one entry "This machine" until UI-45 provides interpreters; then it lists them and adds their command prefix. Board's "Docker: php:8.5-cli" waits for UI-45.
- **D5. Validation without a language server:** Class = a file named `<last segment>.php` exists in a visible worktree (worktree snapshot `entry_for_path` walk of entries whose file name matches; capped at 50 000 entries); File / Directory / Configuration file / package.json = path exists (`std::fs` in the background); Method must be a PHP identifier (ASCII letters, digits, `_`, not starting with a digit). Any error disables Apply, Run and Debug; the footer says "N error(s): Run and Apply are disabled until fixed". Disabled buttons stay focusable (board focus note): `ZButton::disabled(true)` keeps `tab_index` only if UI-01 allows; if not, the error text has the focus instead (R4).
- **D6. Paused-session look is upstream.** Watches stay inside Variables; the key-hint row and the frame-list header are OUT (would need `debugger_ui` edits beyond one line; escalation rule in lead-engineer.md).
- **D7. Debug connection state lives in a status-bar item** ("Paused at CartService.php:33", "Listening for Xdebug on 127.0.0.1:9003" with a pulsing dot, "No Xdebug connection after 60 s"); clicking it opens a popover with the board's waiting card (6) or timeout checklist (7). Waiting = a session for adapter `Xdebug` is started (`is_started`, `session.rs:1111`) and reports no threads. Rejected: drawing the cards inside the Debug panel (upstream-heavy).
- **D8. Checklist without guessing:** "Port N is open" = `std::net::TcpStream::connect_timeout(127.0.0.1:N, 200 ms)` succeeds (the adapter listens). "Path mapping is set" = the scenario's `pathMappings` object is non-empty, or the config runs on this machine. `xdebug.mode`, `xdebug.start_with_request`, `xdebug.client_host` = output of the interpreter running `php -r 'echo ini_get("xdebug.mode"), "\n", ini_get("xdebug.start_with_request"), "\n", ini_get("xdebug.client_host");'` (trusted worktree only; 5 s timeout). "client_host is not reachable from the container" is shown only when the config runs in a container and `client_host` is `127.0.0.1` or `localhost`.
- **D9. Dialog width.** The kit `DialogFrame` is 560 wide (UI-01 §4). This dialog needs ~900. Add `DialogFrame::max_width(Pixels)` and `DialogFrame::footer_note(impl IntoElement)` (left-aligned footer slot) to `zenith_ui` in chunk 48.0, same naming style as UI-01.

## 4. Design → code mapping

| Board element | GPUI building block | Theme key | Size |
|---|---|---|---|
| Dialog | `zenith_ui::DialogFrame::new("run-configs", "Run/Debug Configurations", &focus).max_width(px(900.)).on_close(..)` inside a `ModalView` (`crates/workspace/src/modal_layer.rs:49`; pattern `impl ModalView for DeploymentDialog {}` `crates/zenith_deploy/src/dialog.rs:295-296`) opened with `workspace.toggle_modal(window, cx, |window, cx| ..)` (`crates/workspace/src/workspace.rs:8958`) | UI-01 `.modal` | min(900, viewport − 32) × 560 body |
| Left tree | `v_flex().w(px(220.)).border_r_1().border_color(c.border_variant)` + toolbar `h_flex().h(px(32.))` of `ZButton::icon_only(.., IconName::Plus / IconName::Trash / IconName::Copy, label, Ghost)`; rows `ui::ListItem` (`list_item.rs:70`) with `.indent_level`, `.toggle` | selected `c.element_selected` | rows `T::H_ROW` 24 |
| "edited" tag | `zenith_ui::Badge::new("edited", Tone::Info)` | | 18 |
| Form row | `h_flex().gap(px(10.))` of `div().w(px(150.)).child(Label::new(..).color(Color::Muted))` right-aligned (`.flex().justify_end()`) + control `flex_1()` | `c.text_muted` | row 26, gap 10 |
| Text fields | `cx.new(|cx| zenith_ui::TextField::new(window, cx, ""))`, `.set_error(Some(..), cx)` | UI-01 `.inp` | `T::H_INPUT` 26 |
| Browse | `ZButton::icon_only(.., IconName::Folder, "Browse", ZButtonVariant::Secondary)` → `workspace.prompt_for_open_path(..)` (`workspace.rs:3558-3565`) | | 24 |
| Field error | `zenith_ui::InlineMessage::new(Tone::Error, "Class not found. Check the spelling or pick one with Browse.")` | `s.error` | |
| Field note | `Label::new("Found").size(LabelSize::Custom(T::FS_SMALL)).color(Color::Muted)` | | |
| Test scope | `zenith_ui::Segmented::new("scope", "Test scope", ["Method", "Class", "Directory", "Config file"], ix)` | UI-01 `.seg` | |
| Run on | `zenith_ui::Select::new("run-on", "Run on", "This machine")` in `PopoverMenu` | | w 260 |
| Checkboxes | `zenith_ui::ZCheckbox::new("debug-xdebug", state).label("Debug with Xdebug")` | | 16 |
| Footer | `.footer_note(InlineMessage::new(Tone::Error, "1 error: Run and Apply are disabled until fixed"))`, `.footer(ZButton::secondary("cancel", "Cancel").large())`, Apply, `ZButton::primary("run", "Run").large().key_hint("⌃R")`, `ZButton::primary("debug", "Debug").large().key_hint("⌃D")` | | `T::H_BTN_LG` 32 |
| Status item | `StatusItemView` (`crates/workspace/src/status_bar.rs:42`): `Icon::new(IconName::Debug)` + `Label` `T::FS_SMALL`; listening adds `zenith_ui::StatusDot::new("xdebug-dot", Tone::Agent).running()` | `T::AGENT` dot, error `s.error` | `T::FS_SMALL` |
| Waiting / timeout card | `ui::PopoverMenu` anchored to the status item with a custom view: `v_flex().w(px(420.)).p(px(14.)).gap(px(8.)).bg(c.background).rounded(T::R_POPOVER).shadow(T::shadow_popup())`; code card `div().bg(c.editor_background).rounded(T::R_CARD).px(px(10.)).py(px(8.))` mono `T::FS_SMALL`; checklist rows `h_flex().gap(px(8.))` with `IconName::Check` `Color::Success` or `IconName::XCircle` `Color::Error` + text + sub-line `c.text_muted` | | 420 |

## 5. Build chunks

Gate preamble (exact):
```
export CARGO_INCREMENTAL=0 DEVELOPER_DIR=/Applications/Xcode-27.2.0.app/Contents/Developer CARGO_TARGET_DIR=/Users/radiustheme/GithubRepos/zed/target
df -h ~        # stop if less than 30 GiB free
cargo check -p zenith
cargo nextest run -p zenith_run_configs     # plus crates named in the chunk
cargo clippy -p zenith_run_configs --tests -- -D warnings
```
README.md keeps the `> [!IMPORTANT]` review line. ERRATA-UI-00-01.md patterns: `let store = SettingsStore::test(cx); cx.set_global(store);`; `.id(..)` before `.role/.aria_label/.on_click/.tooltip` (`crates/gpui/src/elements/div.rs:1353`); key tests send the key-up (`crates/zenith_deploy/src/dialog.rs:4357-4359`); dialog focus cycling uses the kit's `move_focus` (copied from `crates/zenith_deploy/src/dialog.rs:1511-1532`), and focus tests need a focusable sibling outside the dialog; `aria_toggled` takes `gpui::Toggled`; `FontWeight` from `gpui`.

### Chunk 48.0 — kit: wide dialog and footer note

- Goal: `DialogFrame` supports a wider max width and a left footer note.
- Files: EDIT `crates/zenith_ui/src/surface.rs` (from UI-01 chunk 1.6).
- Steps: add fields `max_width: Option<Pixels>`, `footer_note: Option<AnyElement>`; `pub fn max_width(mut self, w: Pixels) -> Self`, `pub fn footer_note(mut self, el: impl IntoElement) -> Self`. Width = `min(max_width.unwrap_or(dialog_width(..)), viewport − 32 px)`. Footer = `h_flex().justify_between()` with the note on the left and the existing right-aligned buttons group on the right (unchanged when no note).
- Tests (`zenith_ui`): `wide_dialog_clamps_to_viewport` (viewport 700 px, max 900 → 668 px); `footer_note_left_of_buttons` (note bounds.right < first button bounds.left).
- Gate: `-p zenith_ui`. Commit: `feat(zenith_ui): wide dialog frame and footer note`

### Chunk 48.1 — crate, configuration model, file sync

- Goal: read and write run configurations and regenerate the tasks.json / debug.json entries.
- Files: NEW `crates/zenith_run_configs/{Cargo.toml,src/zenith_run_configs.rs,src/model.rs,src/store.rs,src/generate.rs}`; EDIT root `Cargo.toml` (2 lines), umbrella `crates/zenith/{Cargo.toml,src/zenith.rs}`.
- Steps:
  1. `script/new-crate zenith_run_configs`; deps: `anyhow`, `collections`, `editor`, `fs`, `gpui`, `menu`, `paths`, `project`, `serde`, `serde_json`, `settings`, `settings_json`, `task`, `ui`, `util`, `workspace`, `zed_actions`, `zenith_php_tools`, `zenith_title_bar`, `zenith_ui`. Root `Cargo.toml`: after `    "crates/zenith_refactor",` insert `    "crates/zenith_run_configs",`; after `zenith_refactor = { path = "crates/zenith_refactor" }` insert `zenith_run_configs = { path = "crates/zenith_run_configs" }`. Umbrella feature `run_configs` (default on) + `zenith_run_configs::init(cx)` after the profiler line.
  2. `model.rs`:
     ```rust
     #[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
     #[serde(tag = "kind", rename_all = "snake_case")]
     pub enum ConfigKind {
         Phpunit { scope: TestScope, class: String, method: String, directory: String, config_file: String, env: String, options: String },
         Pest { directory: String, options: String },
         PhpScript { file: String, arguments: String },
         Npm { package_json: String, command: String, script: String },
     }
     #[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
     #[serde(rename_all = "snake_case")]
     pub enum TestScope { Method, Class, Directory, ConfigFile }
     #[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
     pub struct RunConfiguration { pub name: String, pub debug: bool, #[serde(flatten)] pub kind: ConfigKind }
     #[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
     pub struct ConfigFile { pub version: u32 /* 1 */, pub configurations: Vec<RunConfiguration> }
     ```
     Paths in fields are worktree-relative strings.
  3. `generate.rs`:
     - `pub fn task_json(c: &RunConfiguration) -> serde_json::Value` → `{"label": name, "command": program, "args": [...], "env": {..}, "cwd": "$ZED_WORKTREE_ROOT", "tags": ["zenith-run-config"]}` (TaskTemplate fields `crates/task/src/task_template.rs`; `$ZED_WORKTREE_ROOT` is upstream's variable name, not user-visible).
       PHPUnit: program `vendor/bin/phpunit`; args: `--configuration <config_file>` when set; then options split on ASCII whitespace; then scope: Method → `--filter`, `"<ClassShortName>::<method>"`; Class → the class file path when found by validation, else `--filter <ClassShortName>`; Directory → directory; ConfigFile → nothing more. Env: split `env` on `;`, each `KEY=VALUE` (skip empty, reject keys that are not `[A-Za-z_][A-Za-z0-9_]*` in validation).
       Pest: `vendor/bin/pest` + directory + options. PhpScript: `php` + file + arguments split. Npm: `npm` + command (+ script when command is `run`); `cwd` = directory of package.json.
     - `pub fn debug_json(c: &RunConfiguration) -> Option<serde_json::Value>` (PHP kinds with `debug: true`): `{"label": name, "adapter": "Xdebug", "request": "launch", "program": <program or script file>, "args": [...], "cwd": "$ZED_WORKTREE_ROOT", "env": {..}, "zenith_run_config": true}`.
  4. `store.rs` (all IO through `<dyn fs::Fs>` from `workspace.app_state().fs`, `workspace.rs:2981`; `Fs::load` / `atomic_write` `crates/fs/src/fs.rs:153,157`):
     - `pub async fn load(fs, root) -> anyhow::Result<ConfigFile>`: `<root>/.zenith/run-configurations.json`; missing → default.
     - `pub async fn save(fs, root, file: &ConfigFile) -> anyhow::Result<()>`: write ours (pretty JSON), then sync tasks.json at `root.join(paths::local_tasks_file_relative_path().as_std_path())` (`paths.rs:503`) and debug.json at `local_debug_file_relative_path()` (`:526`): load text (missing → `"[]"`), `settings_json::parse_json_with_comments::<Vec<serde_json::Value>>` (`settings_json.rs:794`); walk from the LAST index to the first: an entry that is ours (task: `tags` array contains `"zenith-run-config"`; debug: `zenith_run_config == true`) is replaced by the regenerated value for its label (`replace_top_level_array_value_in_json_text(&text, &[] as &[&str], Some(&v), None, ix, tab)` `:414`) or removed (`new_value: None`) when that configuration is gone or has `debug: false`; then append the new ones with `append_top_level_array_value_in_json_text(&text, &v, tab)` (`:548`); `tab = settings_json::infer_json_indent_size(&text)` (`:674`). Apply each returned `(range, string)` with `text.replace_range(range, &string)`. Write with `atomic_write`.
     - Never edit entries without our mark; if tasks.json does not parse, return `Err` and write nothing (the dialog shows "tasks.json has a syntax error; fix it first" with an "Open tasks.json" button → `zed_actions::OpenProjectTasks`).
- Tests (FakeFs `fs::FakeFs::new(cx.executor())`):
  - `phpunit_method_args` → args == `["--configuration", "phpunit.xml.dist", "--testdox", "--colors=always", "--filter", "CartServiceTest::test_applies_coupon"]`.
  - `env_split` (`"APP_ENV=testing;DB_CONNECTION=sqlite"` → 2 keys).
  - `save_keeps_hand_written_tasks`: tasks.json `[{"label":"Serve","command":"php artisan serve"}]` + one config → result has 2 entries, `Serve` first and unchanged, comments in the file kept (start text with `// my tasks\n[...]`, assert it still starts with `// my tasks`).
  - `save_removes_deleted_config` and `debug_off_removes_scenario`.
  - `broken_tasks_json_writes_nothing` (text `"[{"` → `Err`, file unchanged, our file unchanged).
- Commit: `feat(zenith_run_configs): run configuration model and tasks.json sync`
- Reviewers: security-engineer (writes files that run commands; must never rewrite user entries).

### Chunk 48.2 — dialog shell and entry points

- Goal: the dialog opens from the run widget, lists configurations by kind, adds, copies, removes, and saves.
- Files: NEW `src/dialog.rs`; EDIT `src/zenith_run_configs.rs`, `crates/zenith_title_bar/src/run.rs` (1 line), `assets/keymaps/zenith.json`.
- Steps:
  1. Actions: `actions!(zenith_run_configs, [ /// Opens the Run/Debug Configurations dialog. EditConfigurations ]);` registered per workspace in `init` (pattern `crates/zenith_problems/src/zenith_problems.rs:51-60`) → `workspace.toggle_modal(window, cx, |window, cx| RunConfigsDialog::new(workspace_weak, root, window, cx))` using the first visible worktree root; no worktree → do nothing.
  2. `crates/zenith_title_bar/src/run.rs`: replace the anchor line `        Box::new(zed_actions::OpenProjectTasks),` (inside `configuration_items`, `:499`) with `        cx.build_action("zenith_run_configs::EditConfigurations", None).unwrap_or_else(|_| Box::new(zed_actions::OpenProjectTasks)),` (fork file; name lookup keeps the title bar free of a dependency, fork-findings.md:33).
  3. `RunConfigsDialog { focus_handle, workspace, root, file: ConfigFile, original: ConfigFile, selected: Option<usize>, form: Option<Form>, errors: Vec<SharedString>, load: Option<Task<()>>, save: Option<Task<()>> }`. Load in `new` via `cx.spawn_in`. Render with `DialogFrame` (48.0). Tree: one group header per kind ("PHP Script", "PHPUnit", "Pest", "npm") always shown; configs under their group sorted by name; "edited" badge when `file.configurations[ix] != original…[ix]`.
  4. Tree toolbar: "+" opens a `ContextMenu` with the 4 kinds → new config `name: "<kind>: Unnamed"` with empty fields; "Copy" duplicates with " (copy)"; "Remove" deletes (no confirm; Cancel restores everything).
  5. Footer: Cancel (`cx.emit(DismissEvent)`), Apply (save, stay open), Run (Apply, then `RunModel::for_project(&project, cx)?.update(cx, |m, cx| m.select(format!("task:{name}"), cx))` (`run.rs:136`, `:173`, id format `:57-61`) and `window.dispatch_action(Box::new(zenith_title_bar::RunSelected), cx)` (re-exported at `crates/zenith_title_bar/src/zenith_title_bar.rs:17` with `RunModel`, `DebugSelected`)), Debug (same with `debug:{name}` and `DebugSelected`). Dismiss after Run/Debug.
  6. Keymap (append): `{ "context": "RunConfigsDialog", "bindings": { "ctrl-r": "zenith_run_configs::RunFromDialog", "ctrl-d": "zenith_run_configs::DebugFromDialog" } }` (add both actions); these are dialog-local, safe whatever Q1 decides.
- Tests: `opens_from_action` (`workspace.active_modal::<RunConfigsDialog>(cx).is_some()`, `crates/workspace/src/workspace.rs:8947`), `add_copy_remove`, `cancel_discards` (file on FakeFs unchanged after Cancel), `apply_writes_tasks` (tasks.json gets the label).
- Gate adds `-p zenith_title_bar`. Commit: `feat(zenith_run_configs): Run/Debug Configurations dialog shell`

### Chunk 48.3 — forms and validation

- Goal: the four forms of §1.3-1.4 with validation that disables Run/Apply/Debug.
- Files: NEW `src/form.rs`, `src/validate.rs`; EDIT `src/dialog.rs`.
- Steps:
  1. `Form` holds one `Entity<TextField>` per text field of the selected kind, the scope index, the debug checkbox; built from the config when selection changes; every field subscribes with `field.read(cx).editor().subscribe(..)` on `ErasedEditorEvent::BufferEdited` (`crates/ui_input/src/ui_input.rs:29-43`) to copy text into `file.configurations[ix]` and re-run validation (debounced 200 ms with `cx.background_executor().timer`).
  2. Rows per kind exactly as §1.3 / §1.4 labels. PHPUnit: Name, Run on, Test scope, then Class + Browse and Method only for Method/Class scopes, Directory + Browse for Directory, Configuration file + Browse (always), Environment, Test runner options, checkbox "Debug with Xdebug". Pest: Name, Run on, Directory + Browse, Options, Debug checkbox. PHP Script: Name, Run on, File + Browse, Arguments, Debug checkbox. npm: Name, package.json + Browse, Command, Script (only when Command is `run`).
  3. `validate.rs` (background; returns `Vec<(Field, String)>`): rules of D5; empty Name → "Name is required."; duplicate Name in the same file → "Another configuration has this name."; Class not found → "Class not found. Check the spelling or pick one with Browse."; missing path → "File not found." / "Directory not found."; Configuration file found → note "Found".
  4. Footer note when errors: `format!("{n} error{}: Run and Apply are disabled until fixed", if n == 1 { "" } else { "s" })`. Debug disabled also for npm (tooltip "Debug is available for PHP configurations").
  5. Browse: `prompt_for_open_path` with `PathPromptOptions { files: !dir, directories: dir, multiple: false, prompt: None }` (`crates/gpui/src/platform.rs:3032-3040`), `OpenPathPromptMode::SelectPath` (`workspace.rs:1608`), lister `project::DirectoryLister::Local(project, fs)` (`crates/zenith_welcome/src/open_choice.rs:132`); result stored relative to the root when inside it.
- Tests: `class_not_found_disables_run` (FakeFs without the class file → Run disabled, footer text literal "1 error: Run and Apply are disabled until fixed"), `class_found_by_file_name`, `method_identifier_rule` (`"1abc"` error, `"test_x"` ok), `scope_switch_shows_directory_field`, `tab_walk` (Tab from Name reaches Run on, scope, Class…; uses `FocusNextControl`, needs the outside sibling per errata).
- Commit: `feat(zenith_run_configs): configuration forms and validation`
- Reviewers: accessibility-engineer.

### Chunk 48.4 — debug status item and waiting card

- Goal: status bar shows the debug connection state; click shows the waiting card.
- Files: NEW `src/debug_status.rs`; EDIT `src/zenith_run_configs.rs`.
- Steps:
  1. `DebugStatus { project, state: DebugState, started_at: Option<Instant>, port: u16, mappings: Vec<(String, String)>, _subs: Vec<Subscription>, _timer: Option<Task<()>> }`, `enum DebugState { Idle, Listening, Paused { file: SharedString, line: u32 }, Running, TimedOut(Vec<Check>) }`.
  2. Subscribe to `project.read(cx).dap_store()` (`crates/project/src/project.rs:2285`) events `DapStoreEvent::DebugClientStarted(id)` / `DebugClientShutdown(id)` (`dap_store.rs:59-69`); for a started session `cx.subscribe(&session, ..)` on `SessionEvent::Stopped(_)`, `Threads`, `StackTrace` (`session.rs:793-810`) and recompute: no threads and started → `Listening` (start a 60 s timer; on expiry, if still Listening → `TimedOut(checks)` from 48.5); any thread `ThreadStatus::Stopped` → `Paused` from `session.update(cx, |s, cx| s.stack_frames(thread_id, cx))` (`:2494`), first frame's `dap.source.path` file name + `dap.line`; else `Running`. Port/mappings: from the `DebugScenario` the run widget started (store the last scenario in a global when `zenith_run_configs` launches it; default port 9003, mappings from `config["pathMappings"]` object).
  3. Render (`impl StatusItemView`, add with `bar.add_left_item(item, window, cx)` `crates/workspace/src/status_bar.rs:355`): Paused → `IconName::DebugPause` + `format!("Paused at {file}:{line}")`; Listening → `StatusDot::new(.., Tone::Agent).running()` + `format!("Listening for Xdebug on 127.0.0.1:{port}")`; TimedOut → `IconName::XCircle` `Color::Error` + "No Xdebug connection after 60 s"; Idle/Running → nothing.
  4. Click → `PopoverMenu` with the waiting card (§1.6): title, text, code card with two lines: `# CLI` and `php -dxdebug.mode=debug <script or vendor/bin/phpunit>` from the last scenario (omit the `# browser` line: we do not know the site URL), PATH MAPPINGS rows, buttons "Stop listening" (`cx.build_action("debugger::Stop", None)`, `crates/debugger_ui/src/debugger_ui.rs:55`) and "Validate setup" (48.5).
- Tests: pure fn `state_from(threads: &[(ThreadStatus)], started: bool) -> DebugStateKind` table test; `label_for_paused` literal "Paused at CartService.php:33"; `timer_moves_to_timed_out` (`cx.executor().advance_clock(Duration::from_secs(61))`).
- Commit: `feat(zenith_run_configs): debug connection status and waiting card`
- Reviewers: performance-engineer (`stack_frames` is called only on `Stopped`, never per frame).

### Chunk 48.5 — Validate setup and timeout checklist

- Goal: board state 7.
- Files: NEW `src/checks.rs`; EDIT `src/debug_status.rs`.
- Steps:
  1. `pub struct Check { pub ok: bool, pub title: String, pub hint: Option<String> }`.
  2. `fn port_check(port) -> Check` (D8; `std::net::TcpStream::connect_timeout(&SocketAddr::from(([127, 0, 0, 1], port)), Duration::from_millis(200))`), run in `background_spawn`. Title "Port {port} is open on this machine" / "Nothing listens on port {port}".
  3. `fn mapping_check(mappings, in_container) -> Check`: "Path mapping {from} is set" / "No path mapping for the container path" + hint "Add pathMappings to the debug configuration."
  4. `async fn ini_checks(interpreter_prefix, root) -> Vec<Check>`: only when `zenith_php_tools::worktree_trusted(..)`; spawn `util::command::new_command("php")` (prefix words first when set; pattern `crates/zenith_php_tools/src/zenith_php_tools.rs:1451`) with args `["-r", <D8 script>]`, `current_dir(root)`, 5 s timeout via `futures::select` with a timer; parse 3 lines. Checks: `xdebug.mode` contains `debug` ("Xdebug is in debug mode" / "xdebug.mode is '{v}'", hint "Set xdebug.mode=debug."); `start_with_request` is `yes` or `trigger` ("xdebug.start_with_request is off", hint "Set to yes, or send the XDEBUG_SESSION cookie."); container + `client_host` in `127.0.0.1|localhost` → "xdebug.client_host is not reachable from the container", hint `format!("Currently {v}. Inside Docker use host.docker.internal.")`. Process failure → one Check "Could not run php: {error}".
  5. Timeout card (§1.7) renders the checks; "Open Debug settings" → `zed_actions::OpenProjectDebugTasks` (`crates/zed_actions/src/lib.rs:840`); "Retry" → `cx.build_action("debugger::RerunSession", None)` (`debugger_ui.rs:45`).
- Tests: `mapping_check_messages`, `ini_parse` (pure fn on `"debug\nno\n127.0.0.1\n"` with container=true → 2 failures, literal titles), `untrusted_skips_ini` (returns no ini checks).
- Commit: `feat(zenith_run_configs): Xdebug setup checks after a connection timeout`
- Reviewers: security-engineer (runs the project's interpreter; trust gate; timeout).

### Chunk 48.6 — PhpStorm run/debug keys (only after the owner answers Q1)

- Goal: the board's keys, if the owner confirms them.
- Files: EDIT `assets/keymaps/zenith.json`.
- Steps: append one `Workspace` block: `"ctrl-r": "zenith_run::RunSelected"`, `"ctrl-d": "zenith_run::DebugSelected"`, `"cmd-f2": "zenith_run::StopRun"`, `"cmd-alt-r": "debugger::Continue"`, `"alt-f9": "editor::RunToCursor"` (`crates/editor/src/actions.rs:401`), `"cmd-f8": "editor::ToggleBreakpoint"`, `"cmd-shift-f8": "debugger::FocusBreakpointList"`. Known clashes to accept or drop per the owner: `ctrl-r` = `projects::OpenRecent` (`default-macos.json:713`), `cmd-f2` = `editor::SelectAllMatches` (`:592`), `cmd-alt-r` = `task::Rerun` (`:794`), `cmd-f8` = `editor::GoToHunk` (`:1011`), `ctrl-d` = `editor::Delete` in Editor (`:62`, more specific context wins there: so ⌃D would not debug while typing; bind it in `Editor` context too only if the owner says so).
- Tests: the umbrella test `every_menu_action_name_resolves` style: add a test in `zenith_run_configs` that `cx.build_action(name, None)` is Ok for every action name used in this block.
- Commit: `feat(zenith_run_configs): PhpStorm run and debug shortcuts`

## 6. Upstream hooks

| File | Anchor line | Inserted line(s) | Why it cannot live in a zenith crate |
|---|---|---|---|
| `Cargo.toml` | `    "crates/zenith_refactor",` | `    "crates/zenith_run_configs",` | explicit `members` |
| `Cargo.toml` | `zenith_refactor = { path = "crates/zenith_refactor" }` | `zenith_run_configs = { path = "crates/zenith_run_configs" }` | `[workspace.dependencies]` |

Fork files: `crates/zenith_title_bar/src/run.rs` (1 line), `crates/zenith_ui/src/surface.rs`, `crates/zenith/*`, `assets/keymaps/zenith.json`. No `debugger_ui`, `workspace` or `editor` edits.

## 7. Visual acceptance

- [ ] Title-bar run dropdown "Edit Configurations…" opens "Run/Debug Configurations" (about 900 px wide, 12 px radius, dimmed window behind).
- [ ] Left tree 220 px: PHP Script, PHPUnit, Pest, npm groups; +, copy, remove work; edited configs show an "edited" badge.
- [ ] PHPUnit form: labels right-aligned in a 150 px column, 26 px fields; Test scope segmented switches the visible fields; a wrong class name turns the field border red with "Class not found. Check the spelling or pick one with Browse."; footer shows "1 error: Run and Apply are disabled until fixed"; Run/Apply/Debug disabled.
- [ ] Apply writes `.zenith/tasks.json` (and `debug.json` with Debug with Xdebug on) without touching hand-written entries or comments; the config appears in the title-bar dropdown.
- [ ] Run (⌃R in the dialog) closes the dialog and runs; Debug (⌃D) starts Xdebug.
- [ ] Paused session: upstream Debug panel with frames, variables (watches inside), breakpoints; editor inline values; status bar "Paused at File.php:N".
- [ ] Listening: status bar pulsing dot + "Listening for Xdebug on 127.0.0.1:9003"; click shows the waiting card with CLI line and path mappings; Stop listening stops.
- [ ] After 60 s without connection: red "No Xdebug connection after 60 s"; card shows the checklist with ✓/✗ and hints; Open Debug settings opens debug.json; Retry restarts.
- [ ] Keyboard: Tab walks the dialog fields in order and wraps; Esc closes; focus ring on every control.

## 8. Risks and pitfalls

- R1. **Never rewrite user tasks.** Only entries with our mark are replaced; indexes shift after each edit, so edit from the last index to the first (test `save_keeps_hand_written_tasks`).
- R2. **Shell injection:** fields go into `args` arrays, never concatenated into one shell string; Environment keys validated; tasks run through the user's shell only as upstream already does for tasks.json.
- R3. **Re-entrancy:** the dialog is a modal inside the workspace; do not `workspace.update` from within a `workspace.update` callback; use the `WeakEntity<Workspace>` and `window.defer` for Run/Debug dispatch after dismiss.
- R4. **Disabled-but-focusable Debug button** (board focus note) conflicts with the kit's "disabled = no tab_index" (UI-01 D5). Do not hack the kit; keep focus on the first invalid field instead (Q4).
- R5. **Session APIs** take `&mut Context<Session>` (`stack_frames`); call them inside `session.update`, only on `Stopped`.
- R6. **Port check** connects to the adapter's own listener; a quick connect/close might be seen by the adapter as a client. vscode-php-debug drops non-DBGp connections; if it logs errors, switch the check to "port in use" via binding a `TcpListener` (fails when in use) instead.

## 9. Builder prompt (paste-ready)

```
You are a Rust/GPUI implementer on Zenith, a fork of the Zed editor.
Repo: /Users/radiustheme/GithubRepos/zed. Start from `develop`; create `ui/48-run-debug`.
Follow UI-48-run-debug.md (in the ui-plans folder you were given), chunk 48.0 only.
Rules:
- New code in crates/zenith_run_configs (GPL-3.0-or-later) or the named zenith_ui file. Upstream: only the 2 root Cargo.toml lines in §6. Fork file crates/zenith_title_bar/src/run.rs: only the one line in 48.2.
- Never edit debugger_ui, workspace or editor.
- Generated tasks.json/debug.json entries carry the zenith mark; never modify an entry without it.
- Use only APIs the plan cites with file:line; if one does not compile, stop and report.
- Shortcuts only in assets/keymaps/zenith.json; chunk 48.6 only after the owner answered Q1.
- Nothing user-visible says "Zed". README.md keeps its `> [!IMPORTANT]` line.
- Never push, never delete, skip or weaken tests.
Gates (unpiped, report exit codes):
  export CARGO_INCREMENTAL=0 DEVELOPER_DIR=/Applications/Xcode-27.2.0.app/Contents/Developer CARGO_TARGET_DIR=/Users/radiustheme/GithubRepos/zed/target
  df -h ~   (stop if under 30 GiB free)
  cargo check -p zenith
  cargo nextest run -p zenith_ui -p zenith_run_configs
  cargo clippy -p zenith_ui -p zenith_run_configs --tests -- -D warnings
Commit with the chunk's message. Report: files changed, gates with exit codes, tests added, what you could not do, screenshots the owner must take.
Repeat for chunk 48.N (N = 1..5; 6 only after Q1), one chunk per session.
```

## 10. Open questions for the owner

1. PhpStorm keys (⌃R run, ⌃D debug, ⌘F2 stop, ⌥⌘R resume, ⌥F9 run to cursor, ⌘F8 breakpoint, ⇧⌘F8 list) override upstream bindings (Open Recent, Select All Matches, Rerun task, Go to Hunk). Bind globally? Recommendation: yes for ⌃R, ⌃D (Workspace, not Editor), ⌘F2, ⌘F8; skip ⌥⌘R. This is also UI-53's territory: decide once there.
2. Run tool window (header buttons, exit-code footer, "Run" tab separate from Terminal): upstream task terminals already show output and a finished summary. Build a Zenith Run panel later (with UI-35), or accept upstream? Recommendation: accept upstream for v1.
3. Out of v1: Templates, Before launch, Collect coverage in the dialog, Node version detection, sort. OK? Recommendation: Collect coverage next (ties to UI-47), the rest later.
4. The board focuses a disabled Debug button; the kit removes disabled controls from the tab order. Keep the kit rule? Recommendation: keep it.
5. "Edit configurations…" shortcut: board 47 shows ⌘⇧, and board 58 ⌃⌥R. Which one? Recommendation: none until Q1 is settled.
6. Plan 03 / 14 doc note for docs-editor: run configurations now live in `.zenith/run-configurations.json` and generate tagged entries in `.zenith/tasks.json` / `debug.json`.
