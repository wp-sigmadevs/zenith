# UI-45 — Interpreters

| | |
|---|---|
| Boards | v3 `g7-deploy-data/46-interpreters.html` + `.png` (NOTES.md §46) |
| Feature plan | project-docs/plan/11-docker-interpreters.md (NOT STARTED), project-docs/plan/35-php-toolchain.md (local PHP detection and status item BUILT in `zenith_php_tools`) |
| Depends on | UI-00, UI-01 (all chunks), UI-41 chunk 41.1 (`DialogFrame::max_width`, `footer_start`) |
| Tier | **T2.** Spawns `docker`, `docker compose` and `ssh` with values the user typed or detected from a cloned project (compose file, service, container, host, PHP path); reads `docker-compose.yml`/`composer.json` from the project (untrusted); SSH host-key handling. Opus plan, gates, Opus R1 full diff, R2 fix diff, cap 3. `security-engineer` on 45.1, 45.2, 45.3; `accessibility-engineer` on 45.3, 45.4. |
| Size | L, 4 chunks, about 18 builder-hours |
| Upstream lines | 2 (root `Cargo.toml`: workspace member + workspace dependency) |
| Crates | `zenith_interpreters` (NEW, GPL-3.0-or-later), `zenith` umbrella (feature `interpreters`), `settings_content/src/zenith.rs` (fork file) |

Verified against `~/GithubRepos/zed`, branch `develop` @ `e18075c028`.

## 1. Target (what the board shows)

Main frame: "CLI Interpreter" dialog over a dimmed window (≈1006 x 656 px), header 44 px with X.
- **Left list** (≈274 px, bg `--bg-ring`, `--r-ctl`): toolbar + − duplicate search. Rows 2 lines: type icon, name 600 weight ("app (compose)", "PHP 8.3 (local)", "legacy-php74", "staging-ssh"), sub line `--fs-small` `--text-2` ("docker-compose.yml · app", "/opt/homebrew/bin/php", "docker · php:7.4-cli", "deploy@example.com"); right pill: "✓ 8.3.12" green, "⚠ 7.4.33" amber, "not tested" grey. Selected `--sel`.
- **Right form** (label column 140 px): info banner "**Detected in this project.** docker-compose.yml has service app (image php:8.3-fpm) and vendor/bin/sail exists." + "Use detected"; Name (focused, ring); Type segmented with icons: Local | Docker | Docker Compose | SSH; Configuration files "docker-compose.yml" + "Browse…"; Service dropdown "app   php:8.3-fpm ⌄"; PHP executable "php" with trailing "in the container"; Run with radios "docker compose exec (service is running)" (on) / "docker compose run --rm (start a new container)".
- **PATH MAPPINGS** caps caption; table header Local path | Path on interpreter; rows mono "~/Sites/larkspur-shop → /var/www/html", "…/vendor → /var/www/html/vendor", × per row; selected row `--sel`. "+ Add mapping" + note "Used for run, tests, Xdebug breakpoints and stack-trace links."
- **Result banner** ok: "**PHP 8.3.12 (cli) detected.** Xdebug 3.3.2 loaded · Composer 2.7.7 · composer.json requires ^8.2: OK" + mono line "$ZENITH_EXEC = docker compose exec -T app".
- **Footer**: "Test ⌘T" left; Cancel esc, OK ⌘↩ right.
- **Status bar**: right chip "Interpreter: app (compose) ⌄", "PHP 8.3.12".

States strip:
- **Local**: PHP executable + Browse…; Detected "✓ PHP 8.3.12" pill + "php.ini: /opt/homebrew/etc/php/8.3/php.ini"; "No path mappings: local paths are used as they are."
- **Docker**: Image or container "larkspur-api-app-1" with pill "running" + chevron; PHP executable "/usr/local/bin/php"; Run with "docker exec"; mapping "~/Sites/larkspur-api → /app".
- **SSH**: Host / Port, User, Authentication "Key pair · ~/.ssh/id_ed25519", PHP executable "/usr/bin/php"; info "🔒 Host keys come from known_hosts; unknown or changed keys are refused, never auto-accepted."
- **Test result states**: Idle "Not tested yet"; Testing "Running docker compose exec -T app php -v …" + Cancel; Success "PHP 8.3.12 detected. Xdebug 3.3.2 · Composer 2.7.7"; Docker not running (error, Retry); Service missing ("Service app is not defined. docker-compose.yml has: web, db, redis."); No PHP in container ("php: command not found. Set the PHP executable, e.g. /usr/local/bin/php."); No mapping (warn, "Add"); Version mismatch (warn "PHP 7.4.33 detected. composer.json requires ^8.1.").
- **Status bar picker**: caption "INTERPRETER", rows with check, type icon, name, version right ("not tested"), "Configure interpreters…".
- **Task variables and path rewriting**: `$ZENITH_EXEC`, `$ZENITH_REMOTE_FILE`; a terminal stack trace `/var/www/html/app/...php:42` link opens the local file through the mapping.

## 2. Today (verified in code)

| Element | Status | Where | Gap |
|---|---|---|---|
| Local PHP discovery + version (`php -v`) | BUILT | `crates/zenith_php_tools/src/php_config.rs:68-165` (`PhpInterpreter`, `probe_php`, `probe_interpreters`, `list_interpreters`) | reuse its rules; no Xdebug/php.ini |
| User PHP override (`zenith.php_tools.php_binary`) | BUILT | `php_config.rs:210-240`, settings `crates/settings_content/src/zenith.rs:142-148` | stays the source for host tools |
| Interpreter picker in "PHP Include Paths…" dialog | BUILT (local only) | `crates/zenith_php_tools/src/php_modal.rs:891-899` | not a CLI-interpreter config |
| "PHP x.y" status item | BUILT | `crates/zenith_php_tools/src/zenith_php_tools.rs:703`, `status_view.rs` | the board's "PHP 8.3.12" item: keep it |
| Interpreter model (Local / Docker / Compose / SSH), store, path mappings | MISSING | plan 11 Architecture | this plan |
| CLI Interpreter dialog | MISSING | dialog pattern `crates/zenith_deploy/src/dialog.rs` | this plan |
| Test (probe through docker/ssh) + error states | MISSING | probe + timeout pattern `php_config.rs:75-145` | this plan |
| Detection (compose, sail) | MISSING | plan 11 Architecture | this plan (compose + sail; ddev/lando later) |
| Status bar interpreter picker | MISSING | status item pattern `crates/zenith_agent_review/src/status.rs:27-33` | this plan |
| Composer version in result | OUT | needs a second spawn (`composer --version` in the target) | §10 Q3 |
| `$ZENITH_EXEC` / `$ZENITH_REMOTE_FILE` task variables | UPSTREAM-HEAVY | task variables come from upstream `ContextProvider`s / task inventory | §10 Q1 (shown as text only) |
| Stack-trace path rewriting in the terminal | UPSTREAM-HEAVY | `terminal_view` link handling (plan 11 Risks) | §10 Q2 |
| Xdebug config, Docker panel | OUT | plan 11 milestones 3, 5 | n/a |

## 3. Decisions

- **D1. New crate `zenith_interpreters`** (plan 11 name), feature `interpreters`, off by default until a consumer (test runner, scratches, run) uses it (§10 Q4). Depends on no other feature crate.
- **D2. Interpreters live in the user data dir, never in project files.** `paths::data_dir()/interpreters/interpreters.json` (mode 0600), entries keyed by project root. Reason: an interpreter is a command prefix; a cloned repo that sets it would run commands (`docker`, `ssh`) on the next Run. Plan 11 proposed `.zed/settings.json` `zenith.interpreter`: rejected for this reason. Project files are only read to PROPOSE ("Use detected"), the user confirms with OK.
- **D3. Every spawn is argv, never a shell string**; values validated before use (§5 45.1 `validate`); `kill_on_drop(true)` + timeout (pattern `php_config.rs:79-83`, `:110-121`). SSH: `BatchMode=yes`, `StrictHostKeyChecking=yes`, `--` before the destination (plan 37 rules 4, 7).
- **D4. Compose services come from `docker compose -f <file> config --format json`**, run only when the user picks Docker Compose or presses Test / Use detected. No in-process YAML parsing of the project file (`serde_yaml` would expose us to alias bombs). Output capped at 1 MiB, parsed with `serde_json`.
- **D5. Detection banner without spawning**: file existence only (`docker-compose.yml`, `compose.yaml`, `docker-compose.yaml`, `vendor/bin/sail`); service names and image appear after the compose call above.
- **D6. `$ZENITH_EXEC` is shown as text** (the board's mono line) but not exported to tasks yet (D-UPSTREAM-HEAVY, §10 Q1).
- **D7. Segmented with icons**: UI-01 `Segmented` takes labels only; icons are dropped (labels carry the meaning). Rejected: a parallel icon segmented control.

## 4. Design → code mapping

| Board element | GPUI building block | Theme key / token | Size |
|---|---|---|---|
| Dialog | `DialogFrame::new("interp-dialog", "CLI Interpreter", &focus).max_width(px(1006.)).footer_start(..)` | per UI-01 | 1006 px max |
| List box | `v_flex().role(Role::ListBox).w(px(274.)).bg(c.border).border_1().border_color(c.border_variant).rounded(T::R_CTL)` | `c.border` | n/a |
| List row | focusable row (copy `focusable_press` `zenith_deploy/src/dialog.rs:1554-1580`), `h(px(40.))`, icon + 2 labels + `Badge` | selected `c.element_selected` | 40 px |
| Version pill | `Badge::new("✓ 8.3.12", Tone::Ok)` / `Tone::Warn` (mismatch) / `Badge::new("not tested", Tone::Neutral)` | per UI-01 | 18 px |
| Type icons | Local `IconName::Screen`, Docker `IconName::Box`, Compose `IconName::Server`, SSH `IconName::Link` | `c.icon_muted` | 14 px |
| Detect banner | `ZBanner::new(Tone::Info, ..).title("Detected in this project.").action(ZButton::secondary("interp-use-detected","Use detected"))` | per UI-01 | n/a |
| Fields | `zenith_ui::TextField` + `field` (label column 140 px: `h_flex` with `div().w(px(140.))` label) | per UI-01 | 26 px |
| Type | `Segmented::new("interp-type", "Type", ["Local","Docker","Docker Compose","SSH"], ix)` | per UI-01 | 22 px |
| Service | `Select` + `PopoverMenu` + `ContextMenu` (entry label `"{service}   {image}"`) | per UI-01 | 26 px |
| Run with | `div().role(Role::RadioGroup)` + 2 `ZRadio` | per UI-01 | 16 px |
| Mappings table | rows `h(T::H_ROW)`, two mono columns `flex_1`, `ZButton::icon_only(.., IconName::Close, "Remove mapping", Ghost)` | selected `c.element_selected` | 24 px |
| Section caption | `Label` `LabelSize::Custom(T::FS_CAPS)` `Color::Muted` "PATH MAPPINGS" | `c.text_muted` | 11 px |
| Result | `ZBanner` Ok / Error / Warn + mono `Label` for `$ZENITH_EXEC` (`.buffer_font(cx)`) | per UI-01 | n/a |
| Footer | `ZButton::secondary("interp-test","Test").icon(IconName::Link).key_hint(KeyCaps::for_action(&TestInterpreter, window))`; Cancel / OK large with keycaps | per UI-01 | 32 px |
| Status picker | `StatusItemView` + `PopoverMenu` with `ContextMenu::header("Interpreter")` (`context_menu.rs:585`), `custom_entry` rows (`:756`), `separator` (`:590`), `entry("Configure interpreters…")` (`:609`) | menu | n/a |

## 5. Build chunks

Gate preamble (exact):
```
export CARGO_INCREMENTAL=0 DEVELOPER_DIR=/Applications/Xcode-27.2.0.app/Contents/Developer CARGO_TARGET_DIR=/Users/radiustheme/GithubRepos/zed/target
df -h ~        # stop if less than 30 GiB free
cargo check -p zenith --features interpreters
cargo nextest run -p zenith_interpreters
cargo clippy -p zenith_interpreters --tests -- -D warnings
```
Every chunk: README.md keeps its `> [!IMPORTANT]` line. Tests init settings with `let store = SettingsStore::test(cx); cx.set_global(store);`. `FontWeight` from `gpui`. Space-key tests need `cx.simulate_event(gpui::KeyUpEvent { keystroke: gpui::Keystroke::parse("space").unwrap() })` after `simulate_keystrokes`. Tests never run real `docker` or `ssh`: the runner is behind a trait (45.2).

### Chunk 45.1 — Crate, model, validation, argv, mappings, store

- Goal: `zenith_interpreters` with the model, validation, exec argv builders, path mapping and the user-data store; all pure or FakeFs-tested.
- Files: `script/new-crate zenith_interpreters` (check `git diff Cargo.toml` = exactly the 2 lines in §6); NEW `src/model.rs`, `src/argv.rs`, `src/mapping.rs`, `src/store.rs`; EDIT `crates/zenith/Cargo.toml` (`interpreters = ["dep:zenith_interpreters"]`, not in `default`; optional dep), `crates/zenith/src/zenith.rs` (`#[cfg(feature = "interpreters")] zenith_interpreters::init(cx);` after `deploy` at `:75-76`; `"zenith_interpreters" => cfg!(feature = "interpreters"),` in `linked`, `:139` area), `crates/settings_content/src/zenith.rs` (`pub interpreters: Option<ZenithInterpretersSettingsContent>` with `enabled: Option<bool>` default true, copy `ZenithDeploySettingsContent` `:127-138` minus `dock`).
- Deps: `anyhow`, `collections`, `futures`, `gpui`, `log`, `menu`, `paths`, `project`, `serde`, `serde_json`, `settings`, `smol`, `ui`, `util`, `uuid` (v4), `which`, `workspace`, `zenith_ui` (all `.workspace = true`).
- `model.rs`:
  ```rust
  #[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)] #[serde(tag = "kind", rename_all = "snake_case")]
  pub enum Target {
      Local { php: String },
      Docker { container: String, php: String },
      Compose { file: String /* relative to the project root */, service: String, php: String, run_mode: RunMode },
      Ssh { host: String, port: u16, user: String, identity: Option<String>, php: String },
  }
  #[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)] #[serde(rename_all = "snake_case")]
  pub enum RunMode { #[default] Exec, RunRm }
  #[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
  pub struct PathMapping { pub local: String /* absolute */, pub remote: String /* absolute POSIX */ }
  #[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
  pub struct Interpreter { pub id: String, pub name: String, pub target: Target, pub mappings: Vec<PathMapping>, #[serde(default)] pub last_version: Option<String> }
  ```
- `argv.rs`:
  ```rust
  /// Rejects what could become an option or a second command: empty, leading '-', control chars,
  /// whitespace, and for names anything outside [A-Za-z0-9._-]; for paths anything outside
  /// [A-Za-z0-9._/+@-] (no spaces, quotes, $, `, ;, |, &, <, >, \, *, ?).
  pub fn validate(target: &Target, project_root: &Path) -> Result<(), String>;
  /// The program and arguments that run `php <args>` in the target. Never a shell string.
  pub fn php_argv(target: &Target, project_root: &Path, php_args: &[&str]) -> Vec<String>;
  /// "$ZENITH_EXEC" for display: the argv before the PHP executable, each part shell-quoted.
  pub fn exec_display(target: &Target) -> String;
  ```
  Shapes: Local `[php, args..]`. Docker `["docker","exec","-i",container,php,args..]`. Compose Exec `["docker","compose","-f",<root>/file,"exec","-T",service,php,args..]`; RunRm `[..,"run","--rm","-T",service,php,args..]`. SSH `["ssh","-o","BatchMode=yes","-o","StrictHostKeyChecking=yes","-p",port, (if identity: "-i", identity), "--", "user@host", <one remote command string: php and args each single-quoted>]`. Compose `file` must be relative, no `..`, resolve inside `project_root`. SSH `identity` must be absolute or start with `~/` (expanded with `util::paths::home_dir()`, `crates/util/src/paths.rs:27`). Host must not start with `-` (plan 37 rule 7).
- `mapping.rs`: `pub fn to_remote(mappings: &[PathMapping], local: &Path) -> Option<String>` and `pub fn to_local(mappings: &[PathMapping], remote: &str) -> Option<PathBuf>`: longest matching prefix wins, whole path components only (`/app` does not match `/application`), result never contains `..`. `pub fn covers(mappings, project_root) -> bool` (for the "No mapping" warning).
- `store.rs`: `InterpreterStore` Global entity; file `paths::data_dir().join("interpreters").join("interpreters.json")`, schema `{ "projects": { "<abs project root>": { "active": Option<id>, "interpreters": [Interpreter] } } }`; written with mode 0600 (copy `create_private_dir`/`write_private` from `crates/zenith_http/src/history.rs:1039-1060`, comment `// shortcut: copy; extract to zenith_core with plan 15`). Load/save on background tasks; file > 1 MiB → error, start empty, keep the old file as `interpreters.json.bad`.
- Security steps: validation runs on load AND before every spawn (`php_argv` is only callable through a `ValidTarget` newtype returned by `validate`, so an unvalidated target cannot be spawned); no secrets stored (SSH uses keys/agent; no passwords).
- Tests: `validate` rejects `service = "-x"`, `container = "a b"`, `php = "php; rm -rf /"`, `file = "../x.yml"`, `file = "/etc/compose.yml"`, `host = "-oProxyCommand=x"`; accepts the board values. `php_argv` compose exec literal: `["docker","compose","-f","/p/docker-compose.yml","exec","-T","app","php","-v"]`. SSH literal argv with `--` before `deploy@staging.example.com` and remote string `"'/usr/bin/php' '-v'"`. `exec_display` == `"docker compose exec -T app"` (board text; `-f` omitted when the file is the default `docker-compose.yml`). `to_remote` longest prefix (`~/Sites/x/vendor/a.php` → `/var/www/html/vendor/a.php` with both board mappings), component boundary, `to_local` inverse. Store round trip with mode 0600 (`std::os::unix::fs::PermissionsExt`).
- Commit: `feat(zenith_interpreters): model, validation, argv, path mappings and store`

### Chunk 45.2 — Probe runner, detection, error classification (T2)

- Goal: Test runs `php -v` (and `php --ini` for Local) in the target with a timeout and returns a typed result; detection finds compose files and sail; compose services listed through `docker compose config`.
- Files: NEW `src/probe.rs`, `src/detect.rs`.
- Steps:
  1. Runner trait so tests never spawn:
     ```rust
     pub struct Output { pub status: Option<i32>, pub stdout: String, pub stderr: String }
     #[async_trait::async_trait] // add async-trait.workspace = true to Cargo.toml
     pub trait Runner: Send + Sync { async fn run(&self, argv: &[String], cwd: &Path) -> anyhow::Result<Output>; }
     pub struct SystemRunner; // util::command::new_command(argv[0]) .args(&argv[1..]).current_dir(cwd).kill_on_drop(true).output(); stdout/stderr each capped at 256 KiB (lossy UTF-8)
     ```
     `docker` program resolution: `which::which("docker")`, else the first existing of `/usr/local/bin/docker`, `/opt/homebrew/bin/docker`, `/Applications/Docker.app/Contents/Resources/bin/docker` (GUI apps on macOS do not inherit the shell `PATH`). `ssh`: `/usr/bin/ssh`.
  2. `pub async fn test(runner: &dyn Runner, target: &ValidTarget, root: &Path, executor: &BackgroundExecutor) -> TestResult` with a 20 s timeout (`futures::future::select` + `executor.timer`, pattern `php_config.rs:110-121`; dropping the run kills the child):
     ```rust
     pub enum TestResult {
         Ok { php: String, xdebug: Option<String>, ini: Option<String> },
         DockerNotRunning, ServiceMissing { service: String, available: Vec<String> },
         NoPhp { php: String }, HostKey, Timeout, Failed(String /* cleaned stderr, 300 chars */),
     }
     ```
     Classification of a failed run (in this order): stderr contains `"Cannot connect to the Docker daemon"` or `"Is the docker daemon running"` → `DockerNotRunning`; `"no such service"` → `ServiceMissing` (available = services from step 4 when known); exit 127 or `"executable file not found"` or `"command not found"` → `NoPhp`; `"Host key verification failed"` or `"REMOTE HOST IDENTIFICATION HAS CHANGED"` → `HostKey`; else `Failed`. PHP version: reuse the rule of `zenith_php_tools::parse_php_version` by copying it (`zenith_php_tools.rs`, grep `fn parse_php_version`); Xdebug: line containing `"with Xdebug v"` → the token after `v`.
  3. `composer.json` check: `pub fn php_requirement(composer_json: &str) -> Option<String>` (`require.php`, input ≤ 256 KiB) and `pub fn satisfies(version: &str, requirement: &str) -> Option<bool>` supporting `^X.Y`, `~X.Y`, `>=X.Y`, `X.Y.*` and `||` alternatives; anything else → `None` ("not checked"). Linear, no regex.
  4. `detect.rs`: `pub async fn files(fs: &dyn Fs, root: &Path) -> Detected { compose_file: Option<String>, sail: bool }` (existence only, names from D5). `pub async fn compose_services(runner, root, file) -> anyhow::Result<Vec<(String, Option<String> /* image */)>>` = run `["docker","compose","-f",<root>/file,"config","--format","json"]`, parse `services` keys and `image`, cap 1 MiB, validate each service name with the 45.1 rule (drop invalid ones).
- Security steps (security-engineer): only argv from `ValidTarget`; timeout + kill_on_drop on every spawn; output caps; stderr cleaned of control/bidi characters before display; `docker compose config` runs only on a user action and only on a compose file inside the project root; no auto-accept of SSH keys (StrictHostKeyChecking=yes).
- Tests (FakeRunner returning scripted `Output`s, recording argv): `classifies_docker_not_running`, `classifies_service_missing`, `classifies_no_php` (status 127), `classifies_host_key`, `ok_parses_php_and_xdebug` (stdout `"PHP 8.3.12 (cli) (built: …)\nCopyright …\n    with Xdebug v3.3.2, Copyright …"` → php "8.3.12", xdebug "3.3.2"), `timeout_returns_timeout` (fake that never resolves), `satisfies("8.3.12","^8.2") == Some(true)`, `satisfies("7.4.33","^8.1") == Some(false)`, `satisfies("8.3.1",">=8.1 <9") == None`, `compose_services_parses_json` (`{"services":{"app":{"image":"php:8.3-fpm"},"db":{}}}` → `[("app",Some("php:8.3-fpm")),("db",None)]`), `compose_services_drops_bad_names` (`"-x"` dropped).
- Commit: `feat(zenith_interpreters): probe runner, detection and error classification`

### Chunk 45.3 — CLI Interpreter dialog

- Goal: the dialog per §1 with list, detection banner, type-specific forms, mappings, Test with result states, OK/Cancel.
- Files: NEW `src/dialog.rs`; EDIT `src/zenith_interpreters.rs` (actions `actions!(zenith_interpreters, [ConfigureInterpreters, TestInterpreter])` with doc comments; register `ConfigureInterpreters` on `Workspace` like `zenith_deploy/src/dialog.rs:41-48`), `assets/keymaps/zenith.json` (block `{ "context": "InterpreterDialog", "bindings": { "cmd-t": "zenith_interpreters::TestInterpreter", "cmd-enter": "menu::SecondaryConfirm" } }` and the same for `"InterpreterDialog > Editor"`).
- Steps:
  1. `InterpreterDialog` `ModalView` (`fade_out_background` true, `crates/workspace/src/modal_layer.rs:58`), root `key_context("InterpreterDialog")`, body in `DialogFrame` (max 1006 px; below 760 px dialog width the list goes above the form, as UI-41 D3).
  2. Working copy `Vec<Interpreter>` of the current project (key = first visible worktree path, pattern `zenith_deploy/src/dialog.rs:52-56`); store changes only on OK.
  3. List toolbar: `IconButton`s add (Plus), remove (Dash), duplicate (Copy), search (MagnifyingGlass toggles a `TextField::search` filter above the list). Rows per §4; pill from `last_version` + requirement check (amber when `satisfies == Some(false)`).
  4. Detection: on open `detect::files` (background); when a compose file or sail exists and no interpreter of the project uses it, show the banner; text built from what is known: before the services call `"{file} found{sail}."`; after "Use detected" (which calls `compose_services`, a user action) the form gets Name `"{service} (compose)"`, Type Compose, file, service (first service whose image starts with `php` else the first), php `"php"`, Exec, and a mapping `project_root → /var/www/html` ONLY if sail exists (Sail's documented root); else no mapping (the "No mapping" warning shows).
  5. Form per type (Segmented switches `target` variant, keeping `php` and mappings): Local: PHP executable + Browse… (`cx.prompt_for_paths`, files only) + "Detected" pill line after Test + "No path mappings: local paths are used as they are." (mappings hidden). Docker: Image or container `TextField`, PHP executable, Run with (one checked `ZRadio` "docker exec", informative). Compose: Configuration files + Browse… (must resolve inside the project; otherwise `InlineMessage::new(Tone::Error, "The file must be inside the project.")`), Service `Select` (menu from `compose_services`, loaded on first open of the menu, spinner row while loading), PHP executable with trailing muted "in the container", Run with two `ZRadio`s. SSH: Host + Port (80 px), User, Authentication `TextField` ("Key pair · " prefix label, value = identity path or empty for agent), PHP executable, `ZBanner::new(Tone::Info, "Host keys come from known_hosts; unknown or changed keys are refused, never auto-accepted.")`.
  6. Mappings (not Local): caption, table, "+ Add mapping" (appends `{ local: project_root, remote: "" }` and focuses the remote field), note. Validation per row: local absolute and existing dir, remote absolute POSIX; errors as `InlineMessage`.
  7. Test (button, `cmd-t`): `validate` first (error → banner, no spawn); then `probe::test` with `SystemRunner` (Global `Runners` holding `Arc<dyn Runner>` so tests install a fake), task stored in `_test` (Cancel drops it). Testing line: `Spinner` + `format!("Running {} …", exec_display + " php -v")` + Cancel. Results per §1 strings: Ok → `ZBanner(Tone::Ok).title(format!("PHP {php} detected."))` + `"Xdebug {x} loaded"` when known + composer check `"composer.json requires {req}: OK"` / version-mismatch Warn banner; plus mono `"$ZENITH_EXEC = {exec_display}"`. DockerNotRunning → Error + Retry. ServiceMissing → Error `"Service {s} is not defined. {file} has: {available}."`. NoPhp → Error `"{php}: command not found. Set the PHP executable, e.g. /usr/local/bin/php."`. HostKey → Error `"The host key of {host} is unknown or changed. Check ~/.ssh/known_hosts; Zenith never accepts keys."`. Timeout → Error `"No answer after 20 s."` + Retry. And independently, when not Local and `!mapping::covers(..)`: Warn `"No path mapping covers the project folder. Breakpoints and stack-trace links will not resolve."` + "Add" (= Add mapping). `last_version` updated on Ok.
  8. OK (⌘↩, disabled while Name empty or validation fails): save through the store; the first interpreter of a project becomes active.
- Security steps: no spawn on dialog open; spawns only from Test / Use detected / Service menu; all through `ValidTarget`; error text cleaned.
- Tests (fake runner): `use_detected_fills_compose_form` (FakeFs with `docker-compose.yml` + `vendor/bin/sail`, fake services JSON → name "app (compose)", service "app", mapping to `/var/www/html`); `test_shows_service_missing_with_list`; `bad_service_name_never_spawns` (type `-x` → Test → fake runner recorded no argv); `cmd_t_runs_test`; `ok_disabled_without_name`; `local_hides_mappings`.
- Commit: `feat(zenith_interpreters): CLI interpreter dialog with test states`

### Chunk 45.4 — Status bar interpreter picker

- Goal: "Interpreter: {name} ⌄" in the status bar right; menu with interpreters, versions and "Configure interpreters…"; selection sets the project's active interpreter.
- Files: NEW `src/status.rs`; EDIT `src/zenith_interpreters.rs`.
- Steps:
  1. `InterpreterStatus` (`Render` + `workspace::StatusItemView`, `crates/workspace/src/status_bar.rs:42`), added with `add_right_item` (`:373`) in `observe_new::<Workspace>` (pattern `zenith_agent_review/src/status.rs:27-33`). Hidden (renders `div()`) when the project has no interpreter.
  2. Trigger: `zenith_ui::Select::new("interp-status", "Interpreter", format!("Interpreter: {name}"))` inside `ui::PopoverMenu` (`popover_menu.rs:150`, `.trigger` `:182`, `.menu` `:169`), anchored above. Menu: `ContextMenu::build(window, cx, |menu, _, _| menu.header("Interpreter") …)`; one `custom_entry` per interpreter: check icon when active, type icon, name, version right (`last_version` or "not tested"); `separator()`; `entry("Configure interpreters…", Some(Box::new(ConfigureInterpreters)), ..)`.
  3. Selecting sets `active` in the store and saves.
- Tests: `status_hidden_without_interpreters`; `selecting_sets_active` (two interpreters, pick the second through `store.set_active` called by the menu handler → `active == second.id`).
- Commit: `feat(zenith_interpreters): status bar interpreter picker`

## 6. Upstream hooks

| File | Anchor line | Inserted line | Why not in a zenith crate |
|---|---|---|---|
| `Cargo.toml` (root) | `"crates/zenith_http",` (members, line 259) | `    "crates/zenith_interpreters",` | workspace members are explicit |
| `Cargo.toml` (root) | `zenith_http = { path = "crates/zenith_http" }` (line 562) | `zenith_interpreters = { path = "crates/zenith_interpreters" }` | workspace dependency for the umbrella |

Total 2. (If UI-44 lands first, these sit next to its `zenith_db` lines; same count.)

## 7. Visual acceptance

Owner, a build with feature `interpreters`, Zenith Dark, a Laravel Sail project with Docker running, palette "zenith interpreters: configure interpreters":
1. Dialog ≈1006 px over a dimmed window; header "CLI Interpreter" with X.
2. Blue banner "Detected in this project. docker-compose.yml found and vendor/bin/sail exists." with "Use detected"; pressing it fills Name "app (compose)", Type Docker Compose, Service "app   php:8.3-fpm", PHP executable "php in the container", a mapping to /var/www/html.
3. Segmented Local | Docker | Docker Compose | SSH; switching shows each form from §1 (Local hides mappings; SSH shows the known_hosts note).
4. Test (⌘T): "Running docker compose exec -T app php -v …" + Cancel, then green "PHP 8.x.y detected. Xdebug … loaded · composer.json requires ^8.2: OK" and mono "$ZENITH_EXEC = docker compose exec -T app".
5. Stop Docker Desktop, Test: red "Docker is not running" + Retry. Service "web2": red "Service web2 is not defined. docker-compose.yml has: …". Remove mappings: amber "No path mapping covers the project folder." + Add.
6. List rows show versions as green pills; a PHP 7.4 target in a `^8.1` project shows an amber pill.
7. OK (⌘↩) saves; status bar right "Interpreter: app (compose) ⌄" next to "PHP 8.x"; its menu lists interpreters with versions and "Configure interpreters…".
8. Keyboard: Tab order list → banner action → Name → Type segments → fields → Run with → mappings → Add mapping → Test → Cancel → OK; Esc closes.

## 8. Risks and pitfalls

- **Command injection** is the main risk: every value reaches `docker`/`ssh` argv; SSH's remote command goes through the remote shell, so each part is single-quoted and validated. Never build a `sh -c` string.
- **PATH on macOS GUI**: `docker` is often not on the app's `PATH`; use the candidate list in 45.2.
- **Hangs**: `docker compose exec` waits for a TTY without `-T`; always pass `-T`. Every spawn has a timeout; a hang = fail.
- **Dropped Task cancels**: Test and services tasks are stored on the dialog; Cancel drops them; `kill_on_drop(true)` kills the child.
- **Feature off by default**: gate with `cargo check -p zenith --features interpreters`.
- **Do not touch `zenith_php_tools`**: its local PHP override and status item stay; this crate only reads nothing from it (copy `parse_php_version`, do not depend on the crate).

## 9. Builder prompt (paste-ready)

```
You are a Rust/GPUI implementer on Zenith (a Zed fork). Repo: /Users/radiustheme/GithubRepos/zed. Branch: create ui/45-interpreters from develop.
Follow /private/tmp/claude-501/-Users-radiustheme-GithubRepos-zenith/a39798fb-dce7-41b3-a77c-6b4f64884a39/scratchpad/ui-plans/UI-45-interpreters.md, chunk 45.1 only. Repeat for chunk 45.N when told "go".
Prerequisite: crates/zenith_ui exists (UI-01) with DialogFrame::max_width and footer_start (UI-41 chunk 41.1). If not, stop and report.
Fork rules:
- New code only in crates/zenith_interpreters, crates/zenith (umbrella), crates/settings_content/src/zenith.rs and assets/keymaps/zenith.json. Upstream: only the 2 root Cargo.toml lines in §6.
- New crate licence GPL-3.0-or-later (script/new-crate default).
- Nothing user-visible says "Zed".
- README.md must start with the "> [!IMPORTANT]" review line; add it if missing, never remove it.
- Never spawn through a shell; tests never run real docker or ssh (use the FakeRunner).
- Do not add dependencies beyond those listed in the chunk (all already in the root workspace).
- Never delete, skip, loosen or rewrite a test. Never push.
Gates (run unpiped, report exit codes):
  export CARGO_INCREMENTAL=0 DEVELOPER_DIR=/Applications/Xcode-27.2.0.app/Contents/Developer CARGO_TARGET_DIR=/Users/radiustheme/GithubRepos/zed/target
  df -h ~   (stop if under 30 GiB free)
  cargo check -p zenith --features interpreters
  cargo nextest run -p zenith_interpreters
  cargo clippy -p zenith_interpreters --tests -- -D warnings
If an API in the plan does not compile, stop and report the error instead of guessing.
Report: files changed, gate commands with exit codes, tests added, screenshots the owner must take (§7).
```

## 10. Open questions for the owner

1. **`$ZENITH_EXEC` / `$ZENITH_REMOTE_FILE` as task variables**: Zed builds task variables in upstream code (language `ContextProvider`s, task inventory). Exporting ours needs an upstream hook. Recommend: a lead-engineer spike for a one-line hook (upstream-PR candidate), separate plan.
2. **Stack-trace path rewriting in the terminal** needs a `terminal_view` hook (plan 11 Risks). Recommend: later, with UI-35 (terminal).
3. **Composer version in the Test result** needs `composer --version` run in the target. Recommend: add later as a second probe; show only PHP and Xdebug now.
4. **Feature on by default?** Without consumers (test runner, scratches, run), interpreters only test. Recommend: off until plan 11 milestone 2 wires a consumer.
5. **Storage**: plan 11 proposed `.zed/settings.json` `zenith.interpreter`. This plan stores in the user data dir (D2) because a project file could make Zenith run commands. Recommend: approve D2; offer "export to project" later behind the trust gate (UI-09).
6. **ddev / lando detection** (plan 11) not built. Recommend: next, same banner.
