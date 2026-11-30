# UI-29 — Composer and npm panel ("Packages")

| | |
|---|---|
| Boards | v3 `g4-frameworks/30-composer-npm.html` |
| Feature plan | project-docs/plan/24-package-manager-panel.md (not started: no crate, no code) |
| Depends on | UI-00, UI-01 (`TextField`, `Segmented`, `ZButton`, `Badge`, `Count`, `ZBanner`, `ZCheckbox`, `DialogFrame`, `EmptyState`, `Skeleton`, `Spinner`, `KeyCaps`), UI-03 chunk 3.2 (`zenith_ui::ToolWindowHeader`), UI-26 26.1 (panel-top pattern), UI-27 27.3 (process runner pattern), UI-18 (toast look; this plan uses the workspace `Toast` until UI-18 lands) |
| Tier | T2 (runs `composer`/`npm` in the project, parses their JSON, calls registries over the network, mutates `composer.lock`/`vendor`/`node_modules`) |
| Size | L, 6 chunks, about 26 builder-hours |
| Upstream lines | 3 (root `Cargo.toml` `members` + `[workspace.dependencies]`; one setting in the Zenith block of `assets/settings/default.json`) |
| Crates | `zenith_packages` (NEW, GPL-3.0-or-later), `zenith` umbrella (feature `packages`), `settings_content` Zenith file `crates/settings_content/src/zenith.rs` (fork file), `zenith_php_tools` (make `find_composer` public) |

Verified against `/Users/radiustheme/GithubRepos/zed`, branch `develop` @ `e18075c028`. Names: UI-00-01-NAMES.md; errata: ERRATA-UI-00-01.md (settings test init `let store = SettingsStore::test(cx); cx.set_global(store);`, `gpui::FontWeight`, KeyUp after key presses on buttons, ids before stateful methods, dialog focus cycling copied from `zenith_deploy/src/dialog.rs:1511-1532`).

## 1. Target (what the board shows)

- **Panel "Packages"** (left island, rail icon = a cube): `ToolWindowHeader` with ⋮ and ×.
- **Row 1**: segmented "✓ Composer | npm", then `composer.json · larkspur/orderdesk` (mono, muted), ↻.
- **Row 2**: filter "Filter packages" + ⌘F (focused: 2 px ring), "+ Require…" secondary button.
- **Row 3**: ghost buttons "↻ Check outdated", "↑ Update all…", "◯ Audit".
- **Warning banner** (`Tone::Warn`): "composer.lock is out of date", "composer.json requires stripe/stripe-php ^15.0 but the lock file has 14.8.0.", button "⬇ Update lock file…".
- **Column header**: "PACKAGE · WANTED · INSTALLED · STATUS".
- **SCRIPTS 5** (collapsible): ▷ `test  @php artisan test`, … selected row tinted.
- **DEPENDENCIES 9**: `laravel/framework ^11.9 11.9.2 ↑ 11.31.0` (warn badge with arrow icon), row actions on hover/focus ↑ (update) and 🗑 (remove); `league/commonmark … ⊘ Advisory` (error badge); ✓ when current.
- **DEV DEPENDENCIES 5**, **AUDIT 1 ⊘ 1 advisory** (collapsed).
- **Footer**: "✓ Outdated checked 4 min ago", right "2 outdated · 1 advisory".
- **Bottom island**: terminal-like tab "composer update" with "Running · 6.4 s", "■ Stop ⌘.", streamed output.
- **Status bar**: "⚠ composer.lock out of date", "📦 2 outdated".
- **Require dialog**: search field "guzzle", source switch "Packagist | npm", results (name, description, version, "2 M installs/day"), "Constraint" `^7.9`, "Dev dependency (--dev)" checkbox, preview `composer require guzzlehttp/guzzle:^7.9`, "Cancel Esc", "Require ⏎".
- **Update dialog**: "Update laravel/framework?", "Runs this command in ~/Sites/orderdesk. It changes composer.lock and installs into vendor/.", command box, info "9 packages will change: …", "Cancel Esc", "Update ⏎".
- **Remove**: toast "Removed league/csv · composer remove league/csv ran. Still imported in app/Exports/OrderExport.php and …" with "Undo ⌘Z".
- **States**: npm/pnpm view (`package.json · pnpm (pnpm-lock.yaml)`, audit row "minimatch < 3.0.5 · Regular expression denial of service · moderate", "Fix…"), Empty ("No composer.json or package.json", "Zenith looks in every folder of the project, including monorepo packages.", "Run composer init…", "Run npm init"), Loading ("Checking Packagist for newer versions…", "Runs on demand, never at startup.", skeleton, "Cancel"), Error ("Could not reach packagist.org", "composer outdated exited with code 100: network is unreachable.", "Retry", "Show output", "INSTALLED VERSIONS (NOT CHECKED)").

Decoration: title bar, editor content, status bar items other than the two above.

## 2. Today (verified in code)

| Element | Status | Where | Gap |
|---|---|---|---|
| Whole panel, dialogs, states | MISSING | no crate (`ls crates | grep zenith` has no `zenith_packages`); plan 24 has no progress table | everything |
| Composer binary lookup | PARTIAL | `find_composer` private, `zenith_php_tools/src/zenith_php_tools.rs:1004-1015` (PATH, Herd, Homebrew, managed phar) | make it `pub` |
| PHP / tool trust gate | BUILT | `worktree_trusted` (`zenith_php_tools` export, used `zenith_wordpress/src/setup.rs:24,147`) | reuse |
| Bounded file reads | BUILT | `read_regular` `zenith_php_tools.rs:78` | reuse |
| Process runner pattern | BUILT | `util::command::new_command(..).kill_on_drop(true).output()` `zenith_inspections/src/zenith_inspections.rs:158-164`; timeout `gpui::FutureExt::with_timeout` `gpui/src/util.rs:64-67` | reuse |
| Run in terminal | BUILT | `Workspace::schedule_resolved_task` `workspace/src/tasks.rs:70`, template pattern `zenith_scratches/src/zenith_scratches.rs:296-361` | reuse for scripts and mutations |
| HTTP | BUILT | `workspace.client().http_client()` `zenith_php_tools.rs:1187`; GET helper shape `zenith_php_tools.rs:613-632` | copy for registry search |
| Modal | BUILT | `workspace.toggle_modal` `workspace/src/workspace.rs:8958`; `impl ModalView` `zenith_php_tools/src/php_modal.rs:910` | reuse with UI-01 `DialogFrame` |
| Toast with action | BUILT | `Toast::new(id, msg).on_click("Undo", ..)` `workspace/src/workspace.rs:743,752`; `workspace.show_toast` `zenith_scratches.rs:375` | reuse |
| Status bar item | BUILT | `status_bar.add_left_item(item, window, cx)` `zenith_navbar/src/zenith_navbar.rs:77` | reuse |
| In-panel streamed output with Stop | OUT | terminal owns it (UI-27 D3) | §10 Q2 |
| "Still imported in …" on remove | MISSING | needs a project text search | §10 Q5 |
| Inline manifest hints, go to package source | OUT | plan 24 "later" | not on this board |

## 3. Decisions

- **D1. New crate `zenith_packages`** (plan 24 names it). One panel per workspace, created only when a trusted local worktree has a `composer.json` or `package.json` (same `Wiring` shape as `zenith_wordpress/src/setup.rs:58-212`). Behind umbrella feature `packages` (default on).
- **D2. Mutations (require, update, update all, remove, install, init, audit fix) and scripts run as terminal tasks** via `schedule_resolved_task`, never inside the panel. The terminal gives output, Stop and exit code (board bottom island). After the task, the panel re-reads manifests (worktree change events on `composer.lock` / lockfiles do this).
- **D3. Read-only queries (`outdated`, `audit`) run in the background** with `util::command::new_command`, `kill_on_drop(true)`, 120 s timeout (network), stdout cap 16 MiB. Only on demand (buttons) — never at startup (plan 24 rule, board "Runs on demand, never at startup"). Results cached in memory per manifest with the time checked ("checked 4 min ago"); no disk cache in this plan (plan 24's TTL store needs `zenith_core`, not built).
- **D4. Every mutation asks first with the exact argv** (plan 24). Remove is the exception the board draws: it runs at once and offers Undo (= `require name:constraint` with the old constraint). §10 Q4.
- **D5. Package manager for npm** comes from the lockfile: `pnpm-lock.yaml` → pnpm, `yarn.lock` → yarn, `bun.lockb`/`bun.lock` → bun, else npm. Outdated/audit JSON parsing is implemented for npm and pnpm only in this plan (yarn/bun: buttons hidden; §10 Q3).
- **D6. Installed versions**: Composer from `composer.lock` (`packages[]`, `packages-dev[]`); npm-family from `node_modules/<name>/package.json` `version` (works for npm, pnpm, yarn, bun without parsing their lockfiles).
- **D7. "Lock out of date" = name check**: a package in `require`/`require-dev` (or `dependencies`/`devDependencies`) with no installed/locked version, or a locked package no longer required. The board's version-constraint case needs a Composer/semver constraint engine: §10 Q6.
- **D8. Registry search** over HTTPS only: `https://packagist.org/search.json?q=<urlencoded>&per_page=15` and `https://registry.npmjs.org/-/v1/search?text=<urlencoded>&size=15`; 10 s timeout; response cap 2 MiB; 250 ms debounce; results shown as plain labels.

## 4. Design → code mapping

| Board element | Building block | Theme key / token | Size |
|---|---|---|---|
| Header | `zenith_ui::ToolWindowHeader::new("packages-header", "Packages")` | | 36 |
| Composer/npm switch | `zenith_ui::Segmented::new("pkg-manager", "Package manager", vec!["Composer".into(), "npm".into()], ix).on_select(..)` (npm label = detected manager name: "npm"/"pnpm"/"yarn"/"bun") | | 24 |
| Manifest label | `Label::new("composer.json · larkspur/orderdesk").buffer_font(cx).size(LabelSize::Small).color(Color::Muted).truncate()`; a `ui::PopoverMenu` with `ContextMenu` lists other manifests (monorepo) | | |
| Filter | `TextField::search(window, cx, "Filter packages")` + ⌘F | as UI-26 | 26 |
| Require… | `ZButton::secondary("pkg-require", "Require…").icon(IconName::Plus)` (npm: "Add…") | | 24 |
| Check outdated / Update all… / Audit | `ZButton::ghost(..)` with `IconName::RotateCw`, `IconName::ArrowUp` (`icons.rs:40`), `IconName::Warning` (no `Shield` icon exists) | | 24 |
| Lock banner | `ZBanner::new(Tone::Warn, message).title("composer.lock is out of date").action(ZButton::secondary("pkg-lock", "Update lock file…").icon(IconName::Download))` | `s.warning_background`, `s.warning_border` | |
| Section row | `ListItem` `.toggle(Some(expanded))` + caps `Label` (`T::FS_CAPS`, 600, muted) + `Count::new(n)` | | 24 |
| Script row | `ListItem` start `Icon::new(IconName::PlayOutlined).color(Color::Success)`, name mono, command mono muted truncated | | 24 |
| Dependency row | name mono (`truncate`), wanted mono muted (64 px), installed mono (72 px), status: `Icon::new(IconName::Check).color(Color::Success)` / `Badge::new(format!("↑ {latest}"), Tone::Warn)` / `Badge::new("Advisory", Tone::Error)` with `Icon::new(IconName::XCircle)` before it | `s.warning`, `s.error` | 24 |
| Row actions | `.end_slot_on_hover(h_flex().child(ZButton::icon_only("upd-{name}", IconName::ArrowUp, "Update {name}", ZButtonVariant::Ghost)).child(ZButton::icon_only("rm-{name}", IconName::Trash, "Remove {name}", ZButtonVariant::Ghost)))` (`ListItem::end_slot_on_hover` `ui/src/components/list/list_item.rs:236`, swaps the status slot on hover); when the row is keyboard-selected render the same buttons as the normal `end_slot` instead | | 24 |
| Footer | as UI-26: `Icon::new(IconName::Check)` + "Outdated checked {ago}", right "{n} outdated · {m} advisory" | | 26 |
| Dialogs | `zenith_ui::DialogFrame::new(id, title, &focus)` in a `ModalView`; command box `div().p(px(8.)).rounded(T::R_CTL).bg(T::rgb(T::BG_FIELD))` + mono `Label`; info `ZBanner::new(Tone::Info, ..)`; footer `ZButton::secondary("cancel","Cancel").key_hint(..)`, `ZButton::primary("ok","Update").key_hint(..)` | | `T::W_DIALOG` 560 |
| Status items | `Button::new(..)` in a `StatusItemView` (copy `zenith_navbar/src/zenith_navbar.rs` around `:77`): warn icon + "composer.lock out of date"; `IconName::Box` + "{n} outdated"; click focuses the panel | | `T::H_STATUS` |

## 5. Build chunks

Branch `ui/29-packages` from `develop`. README `> [!IMPORTANT]` rule applies.

Gate (every chunk):
```
export CARGO_INCREMENTAL=0 DEVELOPER_DIR=/Applications/Xcode-27.2.0.app/Contents/Developer CARGO_TARGET_DIR=/Users/radiustheme/GithubRepos/zed/target
df -h ~        # stop if less than 30 GiB free
cargo check -p zenith
cargo nextest run -p zenith_packages
cargo clippy -p zenith_packages --tests -- -D warnings
```
Chunk 29.1 also runs `cargo nextest run -p settings_content -p zenith_php_tools`.

### Chunk 29.1 — Crate, setting, model (pure parsing)

- Files: NEW `crates/zenith_packages/{Cargo.toml, src/zenith_packages.rs, src/model.rs}` (via `script/new-crate zenith_packages`, GPL default, `script/new-crate:1-80`); EDIT root `Cargo.toml` (2 lines, §6), `crates/zenith/Cargo.toml` (feature + dep), `crates/zenith/src/zenith.rs` (init call), `crates/settings_content/src/zenith.rs` (setting), `assets/settings/default.json` (upstream file with a Zenith block: add `"packages": { "enabled": true },` with a one-line comment after the `"nextjs"` block at `:3088-3091`; counted in §6; then run `cargo nextest run -p settings` per CLAUDE.md).
- Steps:
  1. `Cargo.toml` of the crate: deps `anyhow`, `collections`, `editor`, `gpui`, `http_client`, `menu`, `project`, `serde`, `serde_json`, `settings`, `task`, `ui`, `util`, `workspace`, `worktree`, `zenith_php_tools`, `zenith_ui` (all `.workspace = true`); dev-deps as `crates/zenith_wordpress/Cargo.toml` dev-deps.
  2. `crates/zenith/Cargo.toml`: in `default = [...]` (line 16) append `"packages"`; add `packages = ["dep:zenith_packages"]` after `menus = ["dep:zenith_menus"]` (`:41`); add `zenith_packages = { workspace = true, optional = true }` after `zenith_menus = …` (`:59`). `crates/zenith/src/zenith.rs`: after the `zenith_menus::init(cx);` line (`:78`) add the same two-line `#[cfg(feature = "packages")]` + `zenith_packages::init(cx);` pair the file uses for every crate (copy the shape at `:76-78`).
  3. Setting: in `ZenithSettingsContent` (`settings_content/src/zenith.rs:7-60`) add `/// Settings for the Packages (Composer and npm) tool window.\n pub packages: Option<ZenithPackagesSettingsContent>,` and the struct with `pub enabled: Option<bool>` (doc "Default: true"), derive list copied from `ZenithWordPressSettingsContent` (`:221`). Runtime `PackagesSettings { enabled: bool }` copied from `WordPressSettings` (`zenith_wordpress/src/setup.rs:40-56`).
  4. `zenith_php_tools.rs:1004`: `fn find_composer` → `pub fn find_composer` and add it to the crate's re-exports if the file has a `pub use` list for such helpers (it does not need one: callers write `zenith_php_tools::find_composer`).
  5. `model.rs` (pure, no gpui):
     ```rust
     #[derive(Clone, Copy, Debug, PartialEq, Eq)] pub enum Ecosystem { Composer, Node(NodeManager) }
     #[derive(Clone, Copy, Debug, PartialEq, Eq)] pub enum NodeManager { Npm, Pnpm, Yarn, Bun }
     #[derive(Clone, Debug, PartialEq, Eq)] pub struct Script { pub name: String, pub command: String }
     #[derive(Clone, Debug, PartialEq, Eq)] pub struct Dependency { pub name: String, pub wanted: String, pub installed: Option<String>, pub dev: bool }
     #[derive(Clone, Debug, PartialEq, Eq)] pub struct Manifest { pub path: PathBuf, pub ecosystem: Ecosystem, pub package_name: Option<String>, pub scripts: Vec<Script>, pub deps: Vec<Dependency> }
     /// composer.json + composer.lock text (lock may be missing).
     pub fn parse_composer(path: &Path, manifest: &str, lock: Option<&str>) -> anyhow::Result<Manifest>
     /// package.json text + installed versions by name.
     pub fn parse_package_json(path: &Path, manifest: &str, manager: NodeManager, installed: &HashMap<String, String>) -> anyhow::Result<Manifest>
     pub fn node_manager(dir_entries: &[&str]) -> NodeManager // from lockfile names (D5)
     /// D7: names required but not locked, and locked but not required.
     pub fn lock_drift(m: &Manifest, locked_names: &[String]) -> Vec<String>
     ```
     Composer scripts can be a string or an array of strings: join arrays with ` && ` for display. `platform` keys `php` and `ext-*` are dependencies with `installed` from the lock's `platform` section if present, else `None` (board shows `php ^8.2 8.4.1`: the PHP version comes from UI-21 later; show "–" now).
     Caps: manifest and lock read with `read_regular(path, 4 MiB)`; at most 2,000 deps and 200 scripts per manifest.
  6. Discovery (pure over a list of relative paths): `pub fn manifest_paths(paths: impl Iterator<Item = &RelPath>) -> Vec<RelPathBuf>`: `composer.json` and `package.json` at depth ≤ 3, not under `vendor/`, `node_modules/`, `.git/`, `bower_components/`.
- Tests (literal fixtures in the test module): `test_parse_composer` (require `php ^8.2`, `laravel/framework ^11.9`, require-dev `laravel/pint ^1.13`, scripts `test` string and `post-update-cmd` array; lock with `laravel/framework 11.9.2`, dev `laravel/pint v1.17.2` → installed `"1.17.2"` with the leading `v` stripped); `test_parse_package_json` (deps `next ^15.0.0`, devDeps `zod ^3.23.8`, installed `{"next": "15.0.3"}` → zod installed `None`); `test_node_manager` (`["pnpm-lock.yaml"]` → Pnpm, `[]` → Npm, `["bun.lockb"]` → Bun); `test_lock_drift` (required `a`,`b`, locked `b`,`c` → `["a","c"]`); `test_manifest_paths` (`composer.json`, `packages/ui/package.json`, `node_modules/x/package.json`, `a/b/c/d/package.json` → first two only); `test_settings_default_enabled`.
- Commit: `feat(zenith_packages): new crate with manifest and lockfile model`
- Reviewers: `code-reviewer`, `security-engineer` (parsing project files).

### Chunk 29.2 — Panel: switch, filter, sections, rows, banner, empty

- Files: NEW `src/setup.rs`, `src/panel.rs`; EDIT `src/zenith_packages.rs`, `assets/keymaps/zenith.json`.
- Steps:
  1. `setup.rs`: copy `zenith_wordpress/src/setup.rs:58-212` (init, `Wiring`, trust subscription, `refresh`, `ensure_panel`), replacing WordPress detection with `manifest_paths` over the worktree snapshot (background). Re-read a manifest when its `composer.json`/`composer.lock`/`package.json`/lockfile/`node_modules/.package-lock.json` changes (`WorktreeUpdatedEntries`, as `setup.rs:240-268`), debounced 500 ms.
  2. Actions `actions!(zenith_packages, [TogglePackagesPanel, FocusPackageFilter, ReloadPackages, CheckOutdated, AuditPackages, UpdateAllPackages, RequirePackage, UpdateSelectedPackage, RemoveSelectedPackage, RunSelectedScript, ShowComposer, ShowNode])`, each with a doc comment. Register `TogglePackagesPanel` like `zenith_wordpress/src/setup.rs:61-63`.
  3. `panel.rs`: `PackagesPanel` with `impl Panel` (copy `wp_hooks_panel.rs:436-483`): `persistent_name` "PackagesPanel", `panel_key` "packages_panel", position Left, `icon` `IconName::Box` (`icons/src/icons.rs:57`), tooltip "Packages", `activation_priority` 16 (taken: 0-3, 5-15, 99, 200; see `zenith_deploy/src/panel.rs:2392` = 15, `zenith_agent_review/src/panel.rs:37` = 14) with the same uniqueness test as `wp_hooks_panel.rs:944-950` (`TAKEN_BY_OTHERS` = `[0,1,2,3,5,6,7,8,9,10,11,12,13,14,15,99]`).
  4. Rows enum: `Section { kind: SectionKind, count: usize }`, `Script(usize)`, `Dep(usize)`, `Advisory(usize)` (filled in 29.4), flat in a `uniform_list` at `T::H_ROW`. Sections collapse with ←/→ and Enter (as `wp_hooks_panel.rs:233-264`); Audit starts collapsed. Filter matches name (and script command).
  5. Top rows, banner, column header and footer per §4. Banner shows when `lock_drift` is non-empty: message `"{manifest} requires {names} but the lock file does not have {it/them}."` (first 3 names, then "and N more"); action dispatches `UpdateLockFile` (29.3).
  6. Empty state when no manifest: `EmptyState::new(IconName::Box, "No composer.json or package.json").description("Zenith looks in every folder of the project, including monorepo packages.").action(ZButton::primary("init-composer", "Run composer init…")).action(ZButton::secondary("init-npm", "Run npm init"))` (both run terminal tasks, 29.3).
  7. Keymap: `"context": "PackagesPanel"` block with `"left": "menu::SelectParent"`, `"right": "menu::SelectChild"`, `"secondary-f": "zenith_packages::FocusPackageFilter"`, `"secondary-backspace": "zenith_packages::RemoveSelectedPackage"`; and `{"context": "PackagesPanel > Editor", "bindings": {"down": "menu::SelectNext"}}`. No global toggle key (§10 Q1).
- Tests: `test_rows_and_sections` (manifest with 2 scripts, 3 deps, 1 dev → rows: Section Scripts, 2 scripts, Section Deps, 3, Section Dev, 1; collapsing Scripts removes 2 rows); `test_filter` (`"lara"` keeps `laravel/*` deps and drops scripts without a match); `test_banner_on_drift`; `test_empty_state`; `test_activation_priority_is_unique`; `test_zenith_keymap_binds_the_panel` (copy `wp_hooks_panel.rs:881-904` shape).
- Commit: `feat(zenith_packages): Packages tool window with scripts and dependencies`
- Reviewers: `code-reviewer`, `accessibility-engineer`.
- Done when: opening a Laravel or Next.js project shows the panel with sections and versions from the lock/node_modules.

### Chunk 29.3 — Scripts and mutations as terminal tasks, confirm dialog, remove with Undo

- Files: NEW `src/commands.rs`, `src/confirm.rs`; EDIT `src/panel.rs`, `src/setup.rs`.
- Steps:
  1. `commands.rs` pure argv builders (program + args, never a shell string):
     ```rust
     pub struct Cmd { pub program: String, pub args: Vec<String>, pub cwd: PathBuf }
     pub fn run_script(eco: Ecosystem, name: &str, cwd: &Path) -> Cmd   // composer run-script <n> | npm run <n> | pnpm run <n> | yarn run <n> | bun run <n>
     pub fn update(eco: Ecosystem, name: Option<&str>, cwd: &Path) -> Cmd // composer update <n> --with-all-dependencies | npm update <n> | pnpm update <n> | yarn upgrade <n> | bun update <n>
     pub fn require(eco: Ecosystem, name: &str, constraint: Option<&str>, dev: bool, cwd: &Path) -> Cmd // composer require [--dev] n[:c] | npm install [--save-dev] n[@c] | pnpm add [-D] | yarn add [-D] | bun add [-d]
     pub fn remove(eco: Ecosystem, name: &str, dev: bool, cwd: &Path) -> Cmd
     pub fn update_lock(eco: Ecosystem, cwd: &Path) -> Cmd // composer update --lock | npm install | pnpm install | yarn install | bun install
     pub fn init(eco: Ecosystem, cwd: &Path) -> Cmd
     /// Shown text: program and args joined, each quoted with '…' when it holds a space or a quote.
     pub fn display(cmd: &Cmd) -> String
     ```
     `program` for Composer = `zenith_php_tools::find_composer(home, &path_dirs)` (made public in 29.1); for a `.phar` the program is `php` with the phar as first arg (copy `zenith_inspections::launch`, `zenith_inspections.rs:438`). Package names are validated before use: Composer `^[a-z0-9]([_.-]?[a-z0-9]+)*/[a-z0-9](([_.]|-{1,2})?[a-z0-9]+)*$` and npm `^(@[a-z0-9-~][a-z0-9-._~]*/)?[a-z0-9-~][a-z0-9-._~]*$`, written as hand loops (no regex crate dependency; this keeps the input loop linear), max 214 bytes; a name starting with `-` is rejected (no option injection). Constraints: max 64 bytes, no whitespace, no leading `-`.
  2. Run: `TaskTemplate { label: format!("{} {}", program_short, args.join(" ")), command, args, cwd: Some(cwd.display().to_string()), ..Default::default() }` → `resolve_task("zenith_packages", &TaskContext { cwd: Some(cwd), ..Default::default() })` → `workspace.schedule_resolved_task(TaskSourceKind::UserInput, task, false, window, cx)` (`workspace/src/tasks.rs:70`; pattern `zenith_scratches.rs:296-361`). Trusted worktree only.
  3. `confirm.rs`: `ConfirmCommand` `ModalView` (`impl ModalView for ConfirmCommand {}`, opened with `workspace.toggle_modal(window, cx, |window, cx| ConfirmCommand::new(..))`), body: description `"Runs this command in {cwd_display}. It changes {lockfile} and installs into {vendor|node_modules}/."`, the `display(cmd)` box, optional `ZBanner::new(Tone::Info, ..)`; footer Cancel (Esc) and primary button (Enter). Enter on the dialog root confirms only when focus is not on a kit control (UI-01 rule); Esc emits `DismissEvent`. Used by Update, Update all, Update lock file, Require (29.5), init.
  4. Remove: runs at once (D4; if §10 Q4 = confirm, route it through `ConfirmCommand` and skip the toast), then `workspace.show_toast(Toast::new(NotificationId::unique::<RemovePackage>(), format!("Removed {name}. {display}")).on_click("Undo", move |window, cx| { /* schedule require(name, old_constraint, dev) */ }), cx)` (`workspace/src/workspace.rs:743,752`).
  5. Scripts: Enter / click / ▷ runs `run_script`. Row actions ↑ and 🗑 (§4).
- Tests: `test_argv_builders` (Composer update `laravel/framework` → `["update","laravel/framework","--with-all-dependencies"]`; pnpm require dev `zod` `^3.23` → `["add","-D","zod@^3.23"]`; composer require `guzzlehttp/guzzle` `^7.9` → `["require","guzzlehttp/guzzle:^7.9"]`); `test_name_validation` (`guzzlehttp/guzzle` ok, `@scope/pkg` ok for npm, `--version` rejected, `a b` rejected, 215 bytes rejected); `test_display_quotes` (arg `a b` → `'a b'`); `test_confirm_enter_runs_once` (probe dialog; focus the primary button; `simulate_keystrokes("enter")` then `KeyUpEvent` per ERRATA 3; counter 1).
- Commit: `feat(zenith_packages): run scripts and package commands in a terminal with confirmation`
- Reviewers: `code-reviewer`, `security-engineer` (argv from user input and project names), `accessibility-engineer` (dialog focus).

### Chunk 29.4 — Check outdated and audit (background), loading and error states, status items

- Files: NEW `src/queries.rs`; EDIT `src/panel.rs`, `src/setup.rs`.
- Steps:
  1. Parsers (pure):
     ```rust
     /// composer outdated --direct --format=json → {"installed":[{"name","version","latest","latest-status"}]}
     pub fn parse_composer_outdated(json: &[u8]) -> anyhow::Result<HashMap<String, String>>  // name → latest, only "semver-safe-update" | "update-possible"
     /// npm outdated --json → {"<name>":{"current","wanted","latest"}}; pnpm outdated --format json → same keys
     pub fn parse_node_outdated(json: &[u8]) -> anyhow::Result<HashMap<String, String>>
     pub struct Advisory { pub package: String, pub title: String, pub severity: String, pub affected: String, pub link: Option<String> }
     /// composer audit --format=json → {"advisories":{"<pkg>":[{"title","severity","affectedVersions","link"}]}} (advisories can be [] when empty)
     pub fn parse_composer_audit(json: &[u8]) -> anyhow::Result<Vec<Advisory>>
     /// npm audit --json → {"vulnerabilities":{"<name>":{"severity","range","via":[{"title","url"}|"<name>"]}}}
     pub fn parse_npm_audit(json: &[u8]) -> anyhow::Result<Vec<Advisory>>
     ```
     All fields `#[serde(default)]`, unknown fields ignored; strings over 1 KiB cut; at most 5,000 entries.
  2. Runner: as UI-27 27.3 step 2 (`new_command(program).args(..).current_dir(dir).kill_on_drop(true).output()` + `.with_timeout(Duration::from_secs(120), executor)`). Exit codes: `npm outdated` exits 1 when something is outdated and `npm audit` exits 1 when it finds advisories: treat stdout as the result whenever it parses, and an error only when it does not parse and the code is non-zero. Composer exit 100 = network error (board).
  3. State per manifest: `QueryState { Idle, Running { started, cancel: Task<()> }, Done { at: SystemTime }, Failed { code: Option<i32>, stderr: String } }` for outdated and audit. Cancel button drops the task (kill_on_drop ends the process).
  4. UI: Loading = spinner + "Checking Packagist for newer versions…" (npm: "Checking the npm registry…") + caption "Runs on demand, never at startup." + skeleton rows + footer "Cancel". Error = `ZBanner::new(Tone::Error, format!("{tool} exited with code {code}: {first_stderr_line}")).title(format!("Could not reach {host}"))` (host = packagist.org / registry.npmjs.org when stderr mentions network, else title "Check failed") with Retry and "Show output" (opens a read-only buffer with stdout+stderr: `workspace.open_abs_path` is not possible for memory text; create a buffer with `project.update(cx, |p, cx| p.create_local_buffer(&text, None, false, cx))` (`project/src/project.rs:3235`) and open it with `Editor::for_buffer` in the active pane (`workspace.add_item_to_active_pane(Box::new(editor), None, true, window, cx)`; as `zenith_local_history/src/history_view.rs:89`); caps header "INSTALLED VERSIONS (NOT CHECKED)". Done = status badges on rows, Audit section rows `"{package} {affected}"`, second line `"{title} · {severity}"`, action "Fix…" (npm: `npm audit fix` via confirm dialog; composer: `update {package}` via confirm).
  5. Status items: `PackagesStatus` view added with `status_bar.add_left_item` (pattern `zenith_navbar/src/zenith_navbar.rs:77`), showing "⚠ {lock} out of date" when drift, and "{n} outdated" after a check; click runs `TogglePackagesPanel`. Tooltips on both.
- Tests: fixture tests for the four parsers (one entry each, plus `"advisories": []`, plus npm `via` as a string), `test_nonzero_exit_with_valid_json_is_success`, `test_cancel_drops_the_task` (state goes back to Idle).
- Commit: `feat(zenith_packages): outdated and audit checks on demand with loading and error states`
- Reviewers: `code-reviewer`, `security-engineer`, `performance-engineer`.

### Chunk 29.5 — Require dialog with registry search

- Files: NEW `src/require.rs`; EDIT `src/panel.rs`, `Cargo.toml` (`url.workspace = true` for query encoding).
- Steps:
  1. `RequireDialog` `ModalView` in `DialogFrame::new("pkg-require", "Require package", &focus)` (npm: "Add package"): `TextField::search(.., "Search packages")`, a `Segmented` "Packagist | npm" (defaults to the panel's ecosystem), results list (`uniform_list`, max 15, row: `IconName::Box`, name mono 600, description muted one line, right version and "{n} installs/day" / "weekly downloads" when the API gives it), `field("Constraint", constraint_field)` prefilled with `^{major}.{minor}` of the selected result, `ZCheckbox::new("dev", ..).label("Dev dependency (--dev)")`, preview box `display(require(..))`, footer Cancel / Require.
  2. Search: debounce 250 ms (`cx.background_executor().timer(Duration::from_millis(250)).await` inside `cx.spawn`), keep only the latest Task (drop the previous). HTTP GET with `http_client` (shape `zenith_php_tools.rs:613-632`), `.with_timeout(10 s)`, body read capped at 2 MiB, `url::form_urlencoded::byte_serialize` for the query. Parse Packagist `{"results":[{"name","description","downloads"}]}`; npm `{"objects":[{"package":{"name","version","description"}}]}`. Packagist results lack a version: fetch `https://repo.packagist.org/p2/{name}.json` for the selected row only (`packages.{name}[0].version`).
  3. Require → validate name/constraint (29.3 rules) → schedule the task (no second confirm: the dialog is the confirmation).
  4. Offline: inline `InlineMessage::new(Tone::Error, "Could not reach packagist.org")` under the search field; the name can still be typed by hand (Require enabled when the name validates).
- Tests: `test_parse_packagist_search`, `test_parse_npm_search`, `test_constraint_from_version` (`7.9.2` → `^7.9`, `v1.17.2` → `^1.17`, `dev-main` → empty), `test_latest_search_wins` (two searches; the first result arrives after the second → ignored), `test_require_disabled_for_invalid_name`. HTTP via `http_client::FakeHttpClient` (dev-dep `http_client = { workspace = true, features = ["test-support"] }`, as `crates/zenith_php_tools/Cargo.toml:40`).
- Commit: `feat(zenith_packages): require dialog with Packagist and npm search`
- Reviewers: `code-reviewer`, `security-engineer` (network, response parsing), `accessibility-engineer`.

### Chunk 29.6 — Monorepo manifest picker and npm/pnpm variants

- Files: EDIT `src/panel.rs`.
- Steps: the manifest label becomes a `PopoverMenu` trigger listing every manifest of the current ecosystem (`ContextMenu::build` + `toggleable_entry`, UI-01 `Select` pattern); the Segmented second option shows the detected manager name ("npm", "pnpm (pnpm-lock.yaml)"); hide Check outdated / Audit for yarn and bun (D5) with a tooltip "Not supported for yarn yet" on a disabled button.
- Tests: `test_manifest_picker_switches_rows`, `test_yarn_disables_checks`.
- Commit: `feat(zenith_packages): pick a manifest in monorepos; manager-specific labels`
- Reviewers: `code-reviewer`, `accessibility-engineer`.

## 6. Upstream hooks

| File | Anchor | Inserted | Why not in a zenith crate |
|---|---|---|---|
| `Cargo.toml` (root) | `    "crates/zenith_nextjs",` (`:268`) | `    "crates/zenith_packages",` (keep the list sorted: place it where `zenith_p…` sorts) | workspace `members` is explicit |
| `Cargo.toml` (root) | `zenith_nextjs = { path = "crates/zenith_nextjs" }` (`:571`) | `zenith_packages = { path = "crates/zenith_packages" }` (sorted) | `[workspace.dependencies]` |
| `assets/settings/default.json` | `"nextjs": {` block (`:3088-3091`, inside the existing Zenith block) | `"packages": { "enabled": true },` + comment (3 lines, 1 setting) | defaults live in this file |

Total 3/5 (the default.json lines sit inside an existing Zenith block). Fork files edited (not counted): `crates/zenith/**`, `crates/settings_content/src/zenith.rs`, `crates/zenith_php_tools/src/zenith_php_tools.rs`, `assets/keymaps/zenith.json`.

## 7. Visual acceptance

Against `30-composer-npm.png`, on a Laravel app with Composer, then a pnpm Next.js app:
- [ ] Rail cube icon opens "Packages"; segmented "Composer | npm"; manifest label mono muted; ↻.
- [ ] Filter + ⌘F; "+ Require…"; ghost "Check outdated", "Update all…", "Audit".
- [ ] Drift: amber banner with "Update lock file…".
- [ ] Header "PACKAGE WANTED INSTALLED STATUS"; sections with counts; ▷ scripts; ✓ current; "↑ 11.31.0" amber badge; "Advisory" red badge with icon; row ↑ and 🗑 on hover and on keyboard selection.
- [ ] Footer "Outdated checked N min ago", "N outdated · M advisory".
- [ ] Update: dialog with the exact command; Update runs it in a terminal tab.
- [ ] Remove: runs, toast with Undo.
- [ ] Require dialog: search results, constraint, --dev, preview equals the terminal command.
- [ ] Loading with Cancel; offline error with Retry, Show output, "INSTALLED VERSIONS (NOT CHECKED)".
- [ ] Status bar: "⚠ composer.lock out of date", "N outdated".
- Keyboard walk (board tab order): switch → filter → Require… → Check outdated → Update all… → Audit → banner action → table (↑↓, ←→ fold, ⏎ run/open, ⌘⌫ remove). Palette: every action in step 29.2.2.

## 8. Risks and pitfalls

- Never build a shell string: `program` + `args` only, both for tasks and background queries.
- Package names and constraints come from users and from project files: validate with the hand-written loops (linear time), reject leading `-`.
- `npm outdated` / `npm audit` exit 1 on success-with-findings: do not show them as errors.
- No query at startup or on file change: only buttons (plan 24, board caption).
- `node_modules/<name>/package.json` reads: bounded (`read_regular`, 1 MiB) and only for direct dependencies (≤ 2,000).
- Activation priority 16 may collide with another wave-2 plan that also picks 16: the uniqueness test catches it; take the next free number then.
- Remove without confirm is a data-changing action; Undo depends on the registry being reachable. Owner must accept (§10 Q4).

## 9. Builder prompt (paste-ready)

```
You are a Rust/GPUI implementer on Zenith, a fork of the Zed editor.
Repo: /Users/radiustheme/GithubRepos/zed. Start from branch develop; create branch ui/29-packages.
Follow /private/tmp/claude-501/-Users-radiustheme-GithubRepos-zenith/a39798fb-dce7-41b3-a77c-6b4f64884a39/scratchpad/ui-plans/UI-29-composer-npm-panel.md, chunk 29.1 only. Repeat for 29.2 to 29.6 in later sessions, one chunk per commit.
Prerequisites: crate zenith_ui (UI-00, UI-01) and UI-03 chunk 3.2 (ToolWindowHeader) are on develop. If not, stop and report.
Fork rules:
- New code in crates/zenith_packages (GPL-3.0-or-later, made with script/new-crate). Upstream files: only the 2 root Cargo.toml lines in plan §6.
- Nothing user-visible says "Zed".
- README.md must start with the "> [!IMPORTANT]" review line; add it if missing, never remove it.
- Colours from cx.theme() keys or zenith_ui::tokens as named in the plan; no hex literals.
- Processes: program + args, never a shell; trusted worktrees only; the plan's timeouts and caps; no query at startup.
- Conventional commits (feat(zenith_packages): ...).
Gate after the chunk (run unpiped, report each exit code):
  export CARGO_INCREMENTAL=0 DEVELOPER_DIR=/Applications/Xcode-27.2.0.app/Contents/Developer CARGO_TARGET_DIR=/Users/radiustheme/GithubRepos/zed/target
  df -h ~   (stop if less than 30 GiB free)
  cargo check -p zenith
  cargo nextest run -p zenith_packages   (29.1 also: -p settings_content -p zenith_php_tools)
  cargo clippy -p zenith_packages --tests -- -D warnings
Stop and report instead of guessing when an API in the plan does not compile.
Never push. Never edit upstream files beyond plan §6. Never delete, skip or weaken a test.
Report: files changed, gate output with exit codes, screenshots needed (plan §7 items of this chunk).
```

## 10. Open questions for the owner

1. **Toggle key** for Packages: none on the board. Recommendation: palette and rail only; or `secondary-shift-p`… is taken by the command palette, so no key.
2. **Running output**: in a terminal tab (plan) instead of the board's in-panel console with "Stop ⌘."? Recommendation: terminal tab.
3. **yarn and bun** outdated/audit: their JSON differs. Hide the buttons for now? Recommendation: yes; add later.
4. **Remove runs without a confirm** and offers Undo (board). Accept, or confirm like Update? Recommendation: confirm like Update (safer, same code); drop Undo.
5. **"Still imported in …"** after a remove needs a project text search of the package's namespaces. Build later? Recommendation: later.
6. **Lockfile drift by version constraint** (board's `^15.0` vs `14.8.0`) needs Composer/npm constraint matching. Name-only drift now (D7), constraint check later? Recommendation: yes; alternatively run `composer validate` on demand.
7. **"Update all…" scope**: Composer `update` (whole tree) vs only direct deps? Recommendation: `composer update` / `npm update` as the commands define it, shown in the confirm dialog.
