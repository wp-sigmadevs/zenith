# UI-35 — Terminal

| | |
|---|---|
| Boards | v3 `g5-panels/36-terminal.html` + `.png` (notes: `g5-panels/NOTES.md` §36) |
| Feature plan | project-docs/plan/38-terminal.md (not started; config-first); project-docs/plan/43-ai-terminal.md (ON HOLD: OUT) |
| Depends on | UI-00 0.2 (`--term-bg` → `c.terminal_background` #1e1f22, ANSI colours from the theme). Dock tool-window tabs and bell dot: UI-08 (shell). Status bar: UI-05. |
| Tier | T1 (UI; spawns user-configured commands through the existing task runner, same path as scratches) |
| Size | S, 2 chunks, about 6 builder-hours |
| Upstream lines | 5 (root `Cargo.toml` 2, `crates/terminal_view/src/terminal_view.rs` 1, `crates/terminal_view/src/terminal_panel.rs` 2) |
| Crates | `zenith_terminal` (new, GPL-3.0-or-later), `settings_content` (fork file `src/zenith.rs`), `zenith` (umbrella), `terminal_view` (hooks only) |

Verified against `~/GithubRepos/zed`, branch `develop` @ `e18075c028`. `c.` = `cx.theme().colors()`.

## 1. Target (what the board shows)

1. **Dock tab** `Terminal` with an orange bell count `1` (agent waiting).
2. **Session tabs** (34 px): `zsh` + `split 2` tag (two panes in one tab), `php artisan serve` + spinner, `npm run dev` + spinner, `claude · orders-n+1` + orange `Waiting` tag; `+` (focus ring) and a chevron; right: split icon and `⋮`.
3. **Terminal body** on `--term-bg`: prompt segments (folder `lumen-gallery`, branch `feat/column-override ✎2 ↑1`, `php 8.5`) then commands and output.
4. **New-terminal menu**: `SHELL PROFILES`: `zsh` + `default` tag + check, `bash`, `fish`, `zsh in Docker · app` + muted `docker compose exec`; `AI SESSIONS`: Claude Code, Codex, Gemini CLI `agy`, `Resume agent session…`; then `Split terminal`, `Terminal settings…`.
5. **Status bar**: `Agents: 1 waiting · 1 running`.
6. **Keyboard note**: "Tab order: dock tabs → session tabs → New terminal → Split → options → active pane. Menu: ↑ ↓ ⏎ esc. Agent state is an icon plus a word (Waiting, Running, Done, Error), plus a bell dot on the dock tab. Focus ring shown on New terminal. Prompt branch segment shows ✎ changed files and ↑ commits ahead as text."

State cards:
- **AI session tab, waiting for approval** (`IDE linked`, `Guards on` chips, Claude Code transcript and approval prompt).
- **Agents status item menu** (Waiting / Running / Done / Error sessions, `New agent session`).
- **Tab states**: idle shell; command running (spinner); process exited (`exited 130` tag); agent running / done / error.
- **Exited process**: `[Process exited with code 130]` / `Press ⏎ to restart · ⌘W to close`.

## 2. Today (verified in code)

| Element | Status | Where | Gap |
|---|---|---|---|
| Bottom-dock terminal panel, tabs, panel icon | BUILT | upstream `crates/terminal_view/src/terminal_panel.rs`; fork icon `IconName::ZenithTerminal` `:1809` | Look comes from the theme (UI-00). |
| Split panes | BUILT (different model) | split menu `terminal_panel.rs:184-205` (Split Right/Left/Up/Down), `PaneGroup` | Upstream splits the panel into panes, each with its own tabs; the board's "one tab holding two panes" (`split 2` tag) is the JetBrains model. Not rebuilt (D2). |
| `+` new menu | PARTIAL | `terminal_panel.rs:148-172`: `New Terminal`, `Spawn Task` | No shell profiles, no Split terminal, no Terminal settings entries. |
| Shell profiles (bash, fish, Docker) | MISSING | terminal shell is one setting (`crates/terminal/src/terminal_settings.rs:23`, `util::shell::Shell` `crates/util/src/shell.rs:10`) | Chunk 35.1. |
| Task tab states (running, success, failure, rerun) | BUILT (upstream look) | `crates/terminal_view/src/terminal_view.rs:1606-1628` (`PlayFilled` running, `Check` success, `XCircle` failure, rerun button) | Board: spinner and `exited 130` tag. The exit code is not in `TaskStatus::Completed { success }`. UPSTREAM-HEAVY (§10 Q2). |
| Plain shell exit | BUILT (upstream: tab closes) | `Event::CloseTerminal` `crates/terminal/src/terminal.rs:3342`, `:3380` → `terminal_view.rs:1328` | Board's "Press ⏎ to restart" is UPSTREAM-HEAVY (§10 Q2). |
| Task finished line | BUILT | `terminal.rs:3420-3445` ("Task `x` finished with exit code: N") | Text differs from the board; upstream. |
| Terminal background, ANSI colours | UI-00 | `c.terminal_background`, `theme/src/styles/colors.rs:277` | |
| Prompt segments (folder, branch, PHP version) | OUT | drawn by the user's shell prompt, not the IDE | Shell config (zed-kit, plan 03) plus a Nerd Font (plan 38). §10 Q3. |
| AI SESSIONS menu section, AI session tab, Waiting/Running tags, `IDE linked` / `Guards on` chips, Agents status item and menu, bell count, `Agents:` status text | OUT | plan 43 ON HOLD | |
| Keyboard: menu ↑ ↓ ⏎ esc | BUILT | upstream `ContextMenu` | `+` opens with the mouse only: chunk 35.2 adds a palette action. |

## 3. Decisions

- **D1. New crate `zenith_terminal`** for shell profiles: settings, detection, spawning and the menu entries. The upstream `+` menu gets one extension hook (D3). Rejected: a fork module inside `terminal_view` (the fork rule puts fork code in `zenith_*` crates; `project_panel/src/zenith_libraries` is an older exception).
- **D2. Keep upstream's split model.** Splitting gives side-by-side panes in the panel; the board's in-tab split would rewrite `TerminalPanel`'s `PaneGroup` handling. The menu's `Split terminal` dispatches upstream `SplitRight`.
- **D3. Menu hook = a global extender.** `terminal_view` cannot depend on `zenith_terminal` (it would be a cycle: `zenith_terminal` needs `TerminalPanel`). `zenith_terminal` sets a `gpui::Global` holding `Rc<dyn Fn(ContextMenu, &mut Window, &mut App) -> ContextMenu>`; the hook calls it when present. The global type lives in the fork file `crates/terminal_view/src/zenith_menu.rs` (8 lines, a fork file like `zenith_libraries/`), declared with one `mod` line.
- **D4. A profile runs as a task** (same path as scratches: `TaskTemplate` → `resolve_task` → `Workspace::schedule_resolved_task`, `crates/workspace/src/tasks.rs:70`; pattern `crates/zenith_scratches/src/zenith_scratches.rs:297-361`): `use_new_terminal: true`, `allow_concurrent_runs: true`, `reveal: Always`, `hide: Never`, `show_summary: false`, `show_command: false`, cwd = first visible worktree root. The tab is titled with the profile name and shows upstream's task icon. Rejected: changing the terminal shell setting per spawn (upstream has no per-terminal shell parameter on `NewTerminal`, `crates/workspace/src/workspace.rs:646-650`).
- **D5. The default profile is upstream `New Terminal`.** Its label is the file name of `TerminalSettings.shell.program()` (`crates/util/src/shell.rs:28-34`), tagged with a check. Other built-ins: `zsh`, `bash`, `fish` when found on `PATH` (`which` crate, workspace dep `Cargo.toml:1077`), detected once in the background at init. User profiles come from `zenith.terminal.profiles`.
- **D6. Profiles come from merged settings**, like task definitions: a project settings file can add one, and it runs only when the user picks it from the menu (the same trust level as a project `tasks.json`). Restricting to user settings is §10 Q5.
- **D7. Keyboard access:** new action `zenith_terminal::OpenNewTerminalMenu` (command palette) opens the `+` menu (`Pane::new_item_context_menu_handle` `crates/workspace/src/pane.rs:445`, `PopoverMenuHandle::show` `crates/ui/src/components/popover_menu.rs:62`). `NewTerminalWithProfile { profile }` is JSON-able so users can bind keys to profiles in their keymap.

## 4. Design → code mapping

| Board element | GPUI building block | Theme key | Size |
|---|---|---|---|
| `SHELL PROFILES` header | `ContextMenu::header("Shell profiles")` (`crates/ui/src/components/context_menu.rs:585`) | upstream menu | upstream |
| `zsh` default + check | `ContextMenu::toggleable_entry(name, true, IconPosition::End, Some(NewTerminal.boxed_clone()), handler)` (`:699`) | | |
| `bash`, `fish` | `toggleable_entry(name, false, IconPosition::End, None, handler)` | | |
| `zsh in Docker · app` + muted command | `ContextMenu::custom_entry(render, handler)` (`:756`): `h_flex().gap_2().child(Label::new(name)).child(Label::new(command_line).color(Color::Muted).size(LabelSize::Small))` | `c.text_muted` | |
| `Split terminal` | `ContextMenu::action("Split terminal", SplitRight::default().boxed_clone())` (`:786`) | | |
| `Terminal settings…` | `action("Terminal settings…", Box::new(zed_actions::OpenSettingsPage { page: "Terminal".into(), target: None }))` (`crates/zed_actions/src/lib.rs:161-167`; page title `crates/settings_ui/src/page_data.rs:8209`) | | |
| Separators | `ContextMenu::separator()` (`:590`) | | |

The `default` tag pill from the board is shown as the check only (upstream menu rows have no tag slot); §10 Q4.

## 5. Build chunks

Gate preamble (exact):
```
export CARGO_INCREMENTAL=0 DEVELOPER_DIR=/Applications/Xcode-27.2.0.app/Contents/Developer CARGO_TARGET_DIR=/Users/radiustheme/GithubRepos/zed/target
df -h ~        # stop if less than 30 GiB free
cargo check -p zenith
cargo nextest run -p zenith_terminal -p terminal_view -p settings_content
cargo clippy -p zenith_terminal -p terminal_view --tests -- -D warnings
```
README `> [!IMPORTANT]` line: add if missing, never remove.

### Chunk 35.1 — `zenith_terminal`: profiles, detection, spawning

- Files: NEW `crates/zenith_terminal/Cargo.toml`, `crates/zenith_terminal/src/zenith_terminal.rs` (other `zenith_*` crates carry no licence file, only `license = "GPL-3.0-or-later"` in Cargo.toml, e.g. `crates/zenith_scratches/Cargo.toml:6`); EDIT root `Cargo.toml` (members + `[workspace.dependencies]`: 2 upstream lines), `crates/settings_content/src/zenith.rs` (fork file), `crates/zenith/Cargo.toml` (feature `terminal = ["dep:zenith_terminal"]`, add to `default`), `crates/zenith/src/zenith.rs` (`#[cfg(feature = "terminal")] zenith_terminal::init(cx);` in `init` `:28`).
- Steps:
  1. `Cargo.toml` (crate): `license = "GPL-3.0-or-later"`, `publish.workspace = true`, `[lib] path = "src/zenith_terminal.rs"`; deps `gpui`, `settings`, `task`, `terminal` (for `TerminalSettings`), `terminal_view`, `ui`, `util`, `which`, `workspace`, `zed_actions`, `serde`, `schemars`; dev-deps `gpui` with `test-support`, `settings` with `test-support`. Copy the layout of `crates/zenith_scratches/Cargo.toml`.
  2. `settings_content/src/zenith.rs`: field `pub terminal: Option<ZenithTerminalSettingsContent>,` in `ZenithSettingsContent` (`:7`), and:
     ```rust
     /// Settings for Zenith's terminal additions.
     #[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema, MergeFrom)]
     pub struct ZenithTerminalSettingsContent {
         /// Extra entries for the terminal's new-terminal menu, each run in a new terminal tab.
         ///
         /// Default: []
         pub profiles: Option<Vec<ZenithTerminalProfileContent>>,
     }

     #[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
     pub struct ZenithTerminalProfileContent {
         /// Menu label and tab title, e.g. "zsh in Docker · app".
         pub name: String,
         /// Program to run, e.g. "docker".
         pub command: String,
         /// Arguments, e.g. ["compose", "exec", "app", "zsh"].
         #[serde(default)]
         pub args: Vec<String>,
     }
     ```
     `Option<Vec<T>>` merges through `impl<T: Clone> MergeFrom for Vec<T>` (`crates/settings_content/src/merge_from.rs:75`): a later file replaces the whole list, so the profile struct needs no `MergeFrom` derive.
     No `assets/settings/default.json` change (the field defaults to empty in code).
  3. `zenith_terminal.rs`:
     ```rust
     #[derive(Clone, Debug, PartialEq, Eq)]
     pub struct Profile { pub name: String, pub command: String, pub args: Vec<String> }

     #[derive(Clone, Debug, PartialEq, Eq, RegisterSetting)]
     pub struct TerminalProfilesSettings { pub profiles: Vec<Profile> }
     // Settings::from_settings: content.zenith.terminal.profiles, else empty.

     /// Opens a terminal running the named profile (settings or a detected shell).
     #[derive(Clone, PartialEq, Deserialize, JsonSchema, gpui::Action)]
     #[action(namespace = zenith_terminal)]
     #[serde(deny_unknown_fields)]
     pub struct NewTerminalWithProfile { pub profile: String }

     actions!(zenith_terminal, [
         /// Opens the terminal's new-terminal menu with shell profiles.
         OpenNewTerminalMenu,
     ]);

     /// Shells found on PATH at start, in this order.
     struct DetectedShells(Vec<String>);
     impl gpui::Global for DetectedShells {}

     /// File name of a shell program: "/bin/zsh" → "zsh".
     pub fn shell_name(program: &str) -> String;

     /// One menu row: label, muted command line (custom profiles only), is_default.
     pub fn menu_rows(default: &str, detected: &[String], custom: &[Profile]) -> Vec<(String, Option<String>, bool)>;

     fn profile_task(profile: &Profile, cwd: Option<PathBuf>) -> Option<task::ResolvedTask>;
     fn spawn_profile(workspace: &mut Workspace, name: &str, window: &mut Window, cx: &mut Context<Workspace>);
     pub fn init(cx: &mut App);
     ```
     - `menu_rows`: first `(default, None, true)`; then each detected name `!= default`; then each custom profile `(name, Some(command + " " + args.join(" ")), false)`.
     - `profile_task`: `TaskTemplate { label: profile.name.clone(), command: profile.command.clone(), args: profile.args.clone(), use_new_terminal: true, allow_concurrent_runs: true, reveal: RevealStrategy::Always, hide: HideStrategy::Never, show_summary: false, show_command: false, ..TaskTemplate::default() }.resolve_task("zenith_terminal", &TaskContext { cwd, ..TaskContext::default() })`.
     - `spawn_profile`: name equal to the default shell name → `window.dispatch_action(workspace::NewTerminal::default().boxed_clone(), cx)`; a detected shell → `Profile { name, command: name, args: vec![] }`; else the settings profile by name; unknown name → `workspace.show_toast(Toast::new(NotificationId::unique::<NewTerminalWithProfile>(), format!("No terminal profile named \"{name}\". Add it under zenith.terminal.profiles in settings.")), cx)`. cwd as `run_scratch` computes it (`zenith_scratches.rs:345-354`).
     - `init`: register settings; `cx.background_spawn(async { ["zsh", "bash", "fish"].into_iter().filter(|s| which::which(s).is_ok()).map(String::from).collect::<Vec<_>>() })` then `cx.set_global(DetectedShells(..))` from a `cx.spawn`; register `NewTerminalWithProfile` on the workspace (`cx.observe_new(|workspace: &mut Workspace, _, _| workspace.register_action(..))`, pattern `zenith_scratches.rs:242`).
- Tests (`#[cfg(test)] mod tests` in the crate):
  - `shell_name_takes_the_file_name`: `shell_name("/bin/zsh") == "zsh"`; `shell_name("/opt/homebrew/bin/fish") == "fish"`; `shell_name("bash") == "bash"`.
  - `menu_rows_put_the_default_first_and_skip_its_duplicate`: `menu_rows("zsh", &["zsh".into(), "bash".into(), "fish".into()], &[Profile { name: "zsh in Docker · app".into(), command: "docker".into(), args: vec!["compose".into(), "exec".into(), "app".into(), "zsh".into()] }])` equals `[("zsh", None, true), ("bash", None, false), ("fish", None, false), ("zsh in Docker · app", Some("docker compose exec app zsh"), false)]` (as `String`s).
  - `profile_task_runs_in_a_new_terminal`: for the Docker profile and `cwd = Some("/p".into())`: `resolved.command == Some("docker".into())`, `resolved.args == ["compose","exec","app","zsh"]`, `resolved.use_new_terminal`, `resolved.label == "zsh in Docker · app"`, `resolved.cwd == Some(PathBuf::from("/p"))` (field names of `SpawnInTerminal`, `crates/task/src/task.rs:41-78`).
  - `profiles_come_from_settings` (`#[gpui::test]`): `let store = SettingsStore::test(cx); cx.set_global(store);` (ERRATA 1), `TerminalProfilesSettings::register(cx)`, update user settings with one profile, assert `TerminalProfilesSettings::get_global(cx).profiles.len() == 1`.
- Gate: preamble with crates `zenith_terminal settings_content`. Commit: `feat(zenith_terminal): shell profiles that open in a new terminal tab`.
- Done when: binding `{"cmd-alt-t": ["zenith_terminal::NewTerminalWithProfile", {"profile": "bash"}]}` in a user keymap opens a `bash` terminal tab in the project folder.

### Chunk 35.2 — Profiles in the `+` menu; palette action

- Files: NEW `crates/terminal_view/src/zenith_menu.rs` (fork file); EDIT `crates/terminal_view/src/terminal_view.rs` (1 line), `crates/terminal_view/src/terminal_panel.rs` (2 lines), `crates/zenith_terminal/src/zenith_terminal.rs`.
- Steps:
  1. `zenith_menu.rs`:
     ```rust
     //! Zenith: lets a Zenith crate add entries to the terminal's new-terminal menu.
     use gpui::{App, Global, Window};
     use std::rc::Rc;
     use ui::ContextMenu;

     pub struct ZenithNewTerminalMenu(pub Rc<dyn Fn(ContextMenu, &mut Window, &mut App) -> ContextMenu>);
     impl Global for ZenithNewTerminalMenu {}

     pub(crate) fn extend(menu: ContextMenu, window: &mut Window, cx: &mut App) -> ContextMenu {
         match cx.try_global::<ZenithNewTerminalMenu>().map(|hook| hook.0.clone()) {
             Some(hook) => hook(menu, window, cx),
             None => menu,
         }
     }
     ```
  2. `terminal_view.rs` after `pub mod terminal_scrollbar;` (`:5`): `pub mod zenith_menu;` (upstream line 1).
  3. `terminal_panel.rs:157`: `ContextMenu::build(window, cx, |menu, _, _| {` → `ContextMenu::build(window, cx, |menu, window, cx| {` (upstream line 2); after the `Spawn Task` `.action(..)` (`:166-169`) add `.map(|menu| crate::zenith_menu::extend(menu, window, cx))` (upstream line 3). `ContextMenu::build`'s closure gets `&mut Context<ContextMenu>`, which derefs to `&mut App`. `FluentBuilder::map` is in `ui::prelude` (already imported at `:26`).
  4. `zenith_terminal::init`: `cx.set_global(terminal_view::zenith_menu::ZenithNewTerminalMenu(Rc::new(|menu, _, cx| extend_menu(menu, cx))))`. `extend_menu`: `menu.separator().header("Shell profiles")`, then `menu_rows(..)`: default row `toggleable_entry(label, true, IconPosition::End, Some(workspace::NewTerminal::default().boxed_clone()), |window, cx| window.dispatch_action(workspace::NewTerminal::default().boxed_clone(), cx))`; detected rows `toggleable_entry(label, false, IconPosition::End, Some(NewTerminalWithProfile { profile }.boxed_clone()), handler dispatching that action)`; custom rows `custom_entry` (§4) with the same handler; then `.separator().action("Split terminal", SplitRight::default().boxed_clone()).action("Terminal settings…", Box::new(zed_actions::OpenSettingsPage { page: "Terminal".into(), target: None }))`.
  5. `OpenNewTerminalMenu` on the workspace: `workspace.focus_panel::<TerminalPanel>(window, cx)`; then `if let Some(pane) = workspace.panel::<TerminalPanel>(cx).and_then(|panel| panel.read(cx).pane())` (`Panel::pane` `terminal_panel.rs:1823`) → `window.defer(cx, move |window, cx| pane.read(cx).new_item_context_menu_handle.show(window, cx))` (deferred so the panel has rendered the `+` button that owns the handle).
- Tests:
  - `zenith_terminal`: `open_new_terminal_menu_is_registered`: `#[gpui::test]` with a test workspace: `cx.dispatch_action(OpenNewTerminalMenu)` does not panic and focuses the terminal panel. Menu content is covered by `menu_rows` (35.1); `ContextMenu` has no public accessor for its items (`crates/ui/src/components/context_menu.rs`, only a private test module at `:2655`), so the rendered menu is a §7 check.
  - `terminal_view`: none new; existing tests pass (the hook is a no-op without the global).
- Gate: preamble. Commit: `feat(zenith_terminal): shell profiles, split and settings in the new-terminal menu`.
- Done when: `+` shows upstream's two entries, then `Shell profiles` (default with check, detected shells, settings profiles with their command), `Split terminal`, `Terminal settings…`; palette `zenith terminal: open new terminal menu` opens it.

## 6. Upstream hooks

| File | Line | Change | Count |
|---|---|---|---|
| `Cargo.toml` (root) | `members` | `"crates/zenith_terminal",` | 1 |
| `Cargo.toml` (root) | `[workspace.dependencies]` | `zenith_terminal = { path = "crates/zenith_terminal" }` | 1 |
| `crates/terminal_view/src/terminal_view.rs` | after `:5` | `pub mod zenith_menu;` | 1 |
| `crates/terminal_view/src/terminal_panel.rs` | `:157` | closure args `|menu, _, _|` → `|menu, window, cx|` | 1 |
| `crates/terminal_view/src/terminal_panel.rs` | after `:169` | `.map(|menu| crate::zenith_menu::extend(menu, window, cx))` | 1 |

Total 5/5. `crates/terminal_view/src/zenith_menu.rs` is a new fork file. Upstream sync risk: `terminal_panel.rs` is busy upstream; the hook sits inside one builder chain and is easy to re-apply.

## 7. Visual acceptance

Owner, app on Zenith Dark, next to `36-terminal.png`:

1. Open the terminal panel. `+` menu: `New Terminal`, `Spawn Task`, separator, `Shell profiles`, `zsh ✓` (or your default shell), `bash`, `fish` (each only if installed), any `zenith.terminal.profiles` entry with its command in grey, separator, `Split terminal`, `Terminal settings…`.
2. `bash` opens a new tab titled `bash` in the project folder. A profile `{"name": "zsh in Docker · app", "command": "docker", "args": ["compose","exec","app","zsh"]}` opens a tab inside the container (needs a running compose service).
3. `Split terminal` splits the panel right; `Terminal settings…` opens the settings page `Terminal`.
4. Keyboard walk: command palette → `zenith terminal: open new terminal menu` → menu opens; ↑ ↓ move, Enter runs, Escape closes and focus returns to the terminal.
Known differences: profile tabs show upstream's task icon; split is panel panes, not an in-tab split; no AI sessions (plan 43 OUT); no `default` pill (check mark instead).

## 8. Risks and pitfalls

- **R1. Upstream budget is full (5/5).** Any extra hook (tab badges, exit footer) needs another plan or an upstream PR.
- **R2. Profiles list replaces, not merges:** a project settings file with `profiles` hides the user's list (`Vec` merge replaces, `merge_from.rs:75`). Acceptable; §10 Q5 covers project files.
- **R3. Deferred menu show:** if the panel was closed, the `+` button renders on the next frame; `window.defer` covers one frame. If the menu does not open on the first press, report it (do not add a timer).
- **R4. Detected shells** are local `PATH` lookups; on a remote project the spawned task runs on the remote host, where that shell may not exist. The task fails visibly in its tab; acceptable for 0.1 (§10 Q5).
- **R5. Test patterns (ERRATA-UI-00-01):** settings init in two statements; key-press tests need the key-up event; `FontWeight` from `gpui` if used.

## 9. Builder prompt (paste-ready)

```
You are a Rust/GPUI implementer on Zenith, a fork of the Zed editor.
Repo: /Users/radiustheme/GithubRepos/zed. Start from branch develop; create branch ui/35-terminal.
Follow UI-35-terminal.md, chunk 35.1, then chunk 35.2 (one commit each).
Rules:
- New code goes in crates/zenith_terminal (GPL-3.0-or-later) and the new fork file crates/terminal_view/src/zenith_menu.rs.
- Upstream edits are exactly the five lines in §6. No other upstream line.
- crates/settings_content/src/zenith.rs, crates/zenith/** are fork files.
- Nothing user-visible says "Zed".
- Keybindings only in assets/keymaps/zenith.json (this plan adds none).
- README.md must start with the "> [!IMPORTANT]" review line; add it if missing, never remove it.
- Never delete, skip or weaken a test. Never push. Use the chunk's commit message.
- If an API in the plan does not compile, stop and report the error; do not guess.
Gates after the last edit of each chunk (report each exit code):
  export CARGO_INCREMENTAL=0 DEVELOPER_DIR=/Applications/Xcode-27.2.0.app/Contents/Developer CARGO_TARGET_DIR=/Users/radiustheme/GithubRepos/zed/target
  df -h ~   (stop if under 30 GiB free)
  cargo check -p zenith
  cargo nextest run -p zenith_terminal -p terminal_view -p settings_content
  cargo clippy -p zenith_terminal -p terminal_view --tests -- -D warnings
Report: files changed, upstream lines changed (must be 5), gate commands with exit codes, tests added, §7 items for the owner.
```

## 10. Open questions for the owner

1. **In-tab split** (`split 2`). Recommendation: keep upstream's panel panes; an in-tab split rewrites `TerminalPanel` (UPSTREAM-HEAVY).
2. **Tab states and exit footer** (spinner, `exited 130` tag, "Press ⏎ to restart"). Needs `terminal_view` tab and exit changes plus the exit code in `TaskStatus`. Recommendation: upstream PR or a later plan with its own hook budget; keep upstream icons for now.
3. **Prompt segments** (folder, branch with ✎/↑, PHP version). Shell-side. Recommendation: ship a Starship config in zed-kit (plan 03) and the Nerd Font from plan 38; no IDE code.
4. **`default` pill** in the menu. Recommendation: the check mark is enough.
5. **Remote projects and project files:** hide detected shells on remote projects (one `project.is_local()` check), and should a project's `.zed`-style settings be allowed to define profiles (they run commands)? Recommendation: yes to the local check; user settings only for profiles (read them from the user settings layer, not the merged value) if you want project files excluded.
6. **Docker profiles from `docker-compose.yml`** (auto-listing services). Recommendation: later, with the Docker/Sail work; settings profiles cover it now.

## Deferred owner request: terminal sessions survive a restart (2026-12-02)
- Owner request: [feedback item 12](feedback/2026-12-02.md). The design is in [2026-12-02-plan-A-live-toggles-and-12.md](feedback/2026-12-02-plan-A-live-toggles-and-12.md), item 12.
- Approach: opt-in tmux-backed sessions in a new `zenith_terminal` crate, 4 upstream lines.
- The owner moved this here on 2026-12-02 ("push the terminal works for later in the UI plan"), so it is built with this plan, after the mockup UI work.
- Related: "A", making Tools-menu toggles apply live so fewer restarts are needed, is in the same plan doc and is deferred with it.
