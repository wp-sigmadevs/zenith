# UI-27 — Laravel tools (Routes, Artisan, Keys, route-name completion)

| | |
|---|---|
| Boards | v3 `g4-frameworks/28-laravel.html` |
| Feature plan | project-docs/plan/25-laravel-tools.md (crate `zenith_laravel`, wired: `crates/zenith/src/zenith.rs:60`, feature `laravel` default on `crates/zenith/Cargo.toml:16,33`) |
| Depends on | UI-00, UI-01 (`TextField`, `Pill`, `Badge`, `ZTab`, `ZButton`, `ZCheckbox`, `ZBanner`, `EmptyState`, `Skeleton`, `Spinner`, `KeyCaps`, `field`), UI-03 chunk 3.2 (`zenith_ui::ToolWindowHeader`), UI-26 chunk 26.1 (same panel-top pattern; copy it) |
| Tier | T1 for 27.1, 27.2, 27.6. T2 for 27.3, 27.4, 27.5 (run project PHP code, parse its JSON output, read `.env` secrets) |
| Size | L, 6 chunks, about 22 builder-hours |
| Upstream lines | 0 |
| Crates | `zenith_laravel` (existing), `zenith_php_tools` (existing: completion detail, chunk 27.6) |

> **Status (2026-12-31):** Framework panels part two (rounds 1 and 2 of [the plan](feedback/2026-12-30-framework-panels-part-two-plan.md)): built, checked on screen against the boards on 2026-12-31 (build `93553af`). Sections 2 and 5 describe the code before the build.
>
> - Implemented in `crates/zenith_laravel`; settings `zenith.laravel.enabled`, `zenith.laravel.dock` (default `right`).
> - Built: header with options menu, filter, re-index, All / Web / API chips, Routes and Views tabs, columns, all routes including groups and resources, loading and empty states, footer, route icon, default width 620.
> - Deviations: routes are read from the route files, not `route:list`. Enter opens the route line, footer "open route".
> - Not built: chunks 27.2 to 27.6 (controller action, `route:list`, Artisan, Keys, completion detail).

Verified against `/Users/radiustheme/GithubRepos/zed`, branch `develop` @ `e18075c028`. Names: UI-00-01-NAMES.md. Errata patterns (ERRATA-UI-00-01.md) apply: `FontWeight` via `gpui::FontWeight`; key tests on buttons add a `KeyUpEvent`; settings test init `let store = SettingsStore::test(cx); cx.set_global(store);`.

## 1. Target (what the board shows)

- **Panel** (left island): title "Laravel" (UI-03 header), section tabs 36 px "Routes 42", "Artisan 96", "Keys 214".
- **Routes tab**: filter "Filter routes by URI, name or action" + ⌘F keycap, ↻ re-index; chips "✓ All 42", "Web 28", "API 14"; column header 24 px caps "METHOD · URI · NAME · ACTION"; rows 22-24 px: method badge (GET ok tint, POST accent, PUT warn, DELETE err; always text), URI mono, name mono muted, action mono `c.text_accent` (ellipsis). Selected row `c.element_selected`, hover `c.element_hover`. Footer "✓ 42 routes · route:list 0.9 s", right "⏎ open action".
- **Editor completion** inside `to_route('orders.`: menu rows "GET orders.index /orders"; aside "App\Http\Controllers\OrderController@index · middleware web, auth / routes/web.php:21"; hint bar "⏎ insert ⇥ replace ⌘B go to route ⎋ close · 9 of 42 routes".
- **Bottom island**: terminal tabs "artisan route:list" (JSON output, "Process finished with exit code 0 in 0.9 s") and "Tinker".
- **Artisan tab**: filter "make:", section "MAKE", rows `make:controller  Create a new controller class` (selected); form card: title "make:controller", "Name *" text field (focused), checkboxes `--resource` (on), `--api`, `--invokable`, `--force`, "--model" field "Order", command preview `php artisan make:controller OrderController --resource --model=Order` (mono, `T::BG_FIELD`), buttons "▷ Run ⌘⏎" (primary) and "Stop" (disabled), note "Required field missing disables Run".
- **Keys tab**: segmented "Config | Lang | Env" + filter. Config rows `app.name  'Orderdesk'  app.php:16`; footer "config · 112 keys", "⏎ jump". Env rows `APP_KEY  ••••••••  .env:3`; footer "🔒 Secret values are masked".
- **States**: Empty ("No routes found", "php artisan route:list returned an empty list. Add routes to routes/web.php or routes/api.php.", "Open routes/web.php" primary, "↻ Refresh"); Loading ("Running php artisan route:list --json", skeleton rows); Error ("artisan exited with code 1", stderr excerpt, "↻ Retry", "Open bootstrap/providers.php", "LAST GOOD LIST · 4 MIN AGO · STALE" with the old rows); Artisan running ("php artisan migrate --seed", "■ Stop ⌘.", "Running · 3.2 s", streamed output, footer "Output streams as it arrives").

Decoration: title bar ("artisan serve" run config, owned by UI-02/UI-48), status bar "Laravel 11 · orderdesk", "PHP 8.4 · Herd" (UI-05/UI-21).

## 2. Today (verified in code)

| Element | Status | Where | Gap |
|---|---|---|---|
| Panel, ⌘⇧8, dock, priority 12 | BUILT | `laravel_panel.rs:427-474`, `zenith.json:28` | none |
| Title "Laravel" + `Server` icon + count | PARTIAL | `laravel_panel.rs:529-547` | drop icon and count (header is UI-03) |
| Tabs Routes / Views (`Button`) | PARTIAL | `laravel_panel.rs:479-563`, `ShowRoutes`/`ShowViews` `:19-30`, ←/→ `zenith.json:129-133` | board: Routes / Artisan / Keys; Views missing on board (§10 Q2) |
| Filter field | PARTIAL | `set_search_query` `:111`, no input rendered | add `TextField::search` |
| Chips All / Web / API | MISSING | none | derive from the route file name |
| Routes table columns | PARTIAL | `render_row` `:309-345`: method label coloured, URI + name, `file:line` | header row, badge tones, action column |
| Route source | PARTIAL | static parse of `routes/*.php`, named routes only (`parse_route_file` `zenith_laravel.rs:316-392`: a route without `->name(` is skipped) | board = `php artisan route:list --json` (all routes): chunk 27.3 |
| Enter opens | PARTIAL | `activate` `:237` opens the route's line in `routes/*.php` | board footer "open action" = controller method: §10 Q3 |
| Empty | PARTIAL | `:565-571` one muted line | `EmptyState` with actions |
| Loading / error / stale | MISSING | static parse has none | come with 27.3 |
| Route-name completion | BUILT (plain) | `add_string_completions` `setup.rs:135`, `zenith_php_tools/src/string_completions.rs:46-131` (label = name only) | method, URI and action detail: chunk 27.6 |
| Completion hint bar, "N of M routes" | UPSTREAM-HEAVY | `editor/src/code_context_menus.rs` (upstream menu) | OUT |
| ⌘B go to route | MISSING | no definition provider (plan 25 "Go-to" unchecked) | LS/semantics work, plan 25; OUT here |
| Artisan tab | MISSING | none | chunk 27.4 (T2) |
| Tinker | MISSING | none | one terminal task action, chunk 27.4 |
| Keys tab (config/lang/env) | MISSING | parsers exist: `parse_config_keys` `zenith_laravel.rs:394`, `parse_env_file` `:450`; deliberately not indexed (`setup.rs:5-7`: ".env holds secrets") | chunk 27.5 (T2, §10 Q4) |
| Artisan running output in panel | MISSING | none | run in a terminal tab instead (§3 D3) |

## 3. Decisions

- **D1. Same panel-top pattern as UI-26.** Filter `TextField::search`, chips as `Pill`, column header, footer, `FocusRingExt`/`ListItem::focused` rows. Copy chunk 26.1's code shape; do not make a shared widget in this plan. The title row is UI-03's `ToolWindowHeader`.
- **D2. Tabs = `ZTab` row** (`h_flex().role(Role::TabList)`), order Routes, Views, Artisan, Keys (Views kept until §10 Q2 says drop it). ←/→ in the panel move between tabs (extend the existing `ShowRoutes`/`ShowViews` with `NextTab`/`PreviousTab`).
- **D3. Artisan runs in a terminal tab, not in the panel.** `Workspace::schedule_resolved_task` (`workspace/src/tasks.rs:70`) with a `TaskTemplate { command: "php", args: ["artisan", ...] }`, as `zenith_scratches/src/zenith_scratches.rs:296-361` does. The board's bottom-island "artisan route:list" tab is exactly that. The terminal gives Stop (its own kill), output streaming and exit code. Rejected: an in-panel console (a second terminal implementation). The board's in-panel running card becomes: after Run, the panel shows "Running in terminal: php artisan migrate --seed" with a "Show terminal" button.
- **D4. `route:list --json` is the route source when PHP and artisan run; the static parse stays as the fallback** (no PHP, untrusted folder, artisan failed: "stale" list). Running artisan boots the app (service providers run): only on a trusted worktree (`worktree_trusted`, already used `setup.rs`), only on panel open, on ↻, and on save of a file under `routes/` (debounced 1 s). Never at startup without the panel visible.
- **D5. All process calls go through `util::command::new_command`** (used by `zenith_inspections/src/zenith_inspections.rs:158`), argv as separate args, cwd = the Laravel root, a 30 s timeout, stdout capped at 8 MiB. Plan 25 named `zenith_core::process`; that crate is not built and will not be (plan 15), so this is the existing pattern.
- **D6. Completion detail through the shared `StringCompletionSource`** (fork crate `zenith_php_tools`): add a default method returning detail text; the route source fills it. Rejected: an upstream change to the completion menu for badges and the hint bar.
- **D7. Keys/env values are masked by rule** (§5 27.5), never logged, never sent anywhere. The index holds values only for keys that are not secret-like.

## 4. Design → code mapping

| Board element | Building block | Theme key / token | Size |
|---|---|---|---|
| Tabs | `zenith_ui::ZTab::new(id, "Routes 42", selected).on_click(..)` in `h_flex().role(Role::TabList)` | `c.tab_active_background`, underline `c.border_focused` | `T::H_TAB` 36 |
| Filter, ↻, chips, footer | as UI-26 §4 | as UI-26 | as UI-26 |
| Method badge | `zenith_ui::Badge::new(method, tone)`: GET/HEAD `Tone::Ok`, POST `Tone::Info`, PUT/PATCH `Tone::Warn`, DELETE `Tone::Error`, other `Tone::Neutral` | Tone colours | 18 |
| URI / name / action | `Label` `.buffer_font(cx)` `LabelSize::Small`; name `Color::Muted`; action `Color::Accent` `.truncate()` | `c.text`, `c.text_muted`, `c.text_accent` | |
| Column widths | fixed: method 64 px, name 124 px, action flex; URI flex 1.2 (use `div().w(px(..))` and `flex_1()`) | | |
| Artisan list section header | `Label::new("MAKE")` `LabelSize::Custom(T::FS_CAPS)` 600 muted, 24 px | `c.text_muted` | |
| Artisan form card | `v_flex().p(px(12.)).gap(px(8.)).rounded(T::R_CARD).border_1().border_color(c.border_variant).bg(c.background)` + `zenith_ui::field("Name *", text_field)` + `ZCheckbox::new(id, state).label("--resource")` | | inputs `T::H_INPUT` |
| Command preview | `div().p(px(8.)).rounded(T::R_CTL).bg(T::rgb(T::BG_FIELD)).child(Label::new(cmd).buffer_font(cx).size(LabelSize::Small))` | `T::BG_FIELD` | |
| Run | `ZButton::primary("artisan-run", "Run").icon(IconName::PlayOutlined).key_hint(..)`, `.disabled(!valid)` | `T::PRIMARY` | `T::H_BTN` |
| Keys segmented | `zenith_ui::Segmented::new("keys-kind", "Key source", vec!["Config", "Lang", "Env"], ix).on_select(..)` | | 24 |
| Masked value | `Label::new("••••••••")` muted + `Icon::new(IconName::Lock)` (`icons/src/icons.rs:190`) in the footer | | |
| Error banner | `zenith_ui::ZBanner::new(Tone::Error, stderr_excerpt).title("artisan exited with code 1").action(ZButton::primary("retry","Retry").icon(IconName::RotateCw))` | `s.error_background`, text `s.error` | |
| Loading | `Spinner::new("Loading routes")` + `Label::new("Running php artisan route:list --json")` + 8 × `Skeleton::new(("route-skel", i), relative(1.), px(10.))` | `s.hint_background` | |
| Empty | `EmptyState::new(IconName::ZenithListChecks, "No routes found")` (icon choice: §10 Q6) | | |

## 5. Build chunks

Branch `ui/27-laravel-tools` from `develop`. README `> [!IMPORTANT]` line rule applies.

Gate (every chunk; add `-p zenith_php_tools` for 27.6):
```
export CARGO_INCREMENTAL=0 DEVELOPER_DIR=/Applications/Xcode-27.2.0.app/Contents/Developer CARGO_TARGET_DIR=/Users/radiustheme/GithubRepos/zed/target
df -h ~        # stop if less than 30 GiB free
cargo check -p zenith
cargo nextest run -p zenith_laravel
cargo clippy -p zenith_laravel --tests -- -D warnings
```

### Chunk 27.1 — Panel top, tabs, filter, chips, footer (T1)

- Files: EDIT `crates/zenith_laravel/Cargo.toml` (+`zenith_ui.workspace = true`), `src/laravel_panel.rs`, `src/setup.rs`, `src/zenith_laravel.rs`, `assets/keymaps/zenith.json`.
- Steps:
  1. `LaravelPanelTab` (`laravel_panel.rs:40`) gains `Artisan` and `Keys`. `build_rows`/`render_row`/`activate`/`row_id`/`row_label` get `LaravelPanelTab::Artisan | LaravelPanelTab::Keys => {}` arms that render nothing until 27.4/27.5 (rows empty).
  2. Actions: add to the `actions!` list (`:19`) `FocusRouteFilter`, `ReindexLaravel`, `NextTab`, `PreviousTab`, `ShowArtisan`, `ShowKeys`, `FilterAllRoutes`, `FilterWebRoutes`, `FilterApiRoutes` (doc comment each).
  3. Route group: pure fn in `zenith_laravel.rs`:
     ```rust
     #[derive(Clone, Copy, Debug, PartialEq, Eq)]
     pub enum RouteGroup { Web, Api, Other }
     /// `routes/api.php` → Api, `routes/web.php` → Web, other files → Other. Middleware decides
     /// when it is known (route:list): `api` → Api, `web` → Web.
     pub fn route_group(file: &Path, middleware: &[String]) -> RouteGroup
     ```
     Panel field `group_filter: Option<RouteGroup>`, applied in `build_rows` for the Routes tab.
  4. Header and tabs: replace the title block and the `tab_button` row (`:479-563`, anchors `let tab_button =` and `.child(tab_button("tab-views"`) with `zenith_ui::ToolWindowHeader::new("laravel-header", "Laravel")` (UI-03 3.2, as in UI-26 26.1) and a `ZTab` row: labels `format!("Routes {}", self.routes.len())`, `format!("Views {}", self.views.len())`, `"Artisan"` (count added in 27.4), `"Keys"` (count added in 27.5).
  5. Filter row, chips (Routes tab only: "All n", "Web n", "API n"), column header (`METHOD` 64 px, `URI` flex, `NAME` 124 px, `ACTION` flex), footer (`"{n} routes · {source}"` where source = `"routes/*.php"` now, `"route:list {secs:.1} s"` after 27.3; right keycap ⏎ + "open"). Copy UI-26 26.1 steps 4-8 with names `route_filter`, `ReindexRequested` event, `FocusRouteFilter`.
  6. `Wiring` (`setup.rs`) subscribes to `ReindexRequested` in `ensure_panel` (anchor `self.panel = panel.ok().flatten();`, line after `let panel = cx.new(|cx| LaravelPanel::new(workspace.clone(), index, cx));` at `:231`) and re-queues every route and view file of every Laravel root (snapshot walk in `cx.background_spawn`, Task stored in a field).
  7. Keymap: in the `"context": "LaravelPanel"` block (`zenith.json:129`) replace `"left": "zenith_laravel::ShowRoutes"`, `"right": "zenith_laravel::ShowViews"` by `"left": "zenith_laravel::PreviousTab"`, `"right": "zenith_laravel::NextTab"`, and add `"secondary-f": "zenith_laravel::FocusRouteFilter"`. Add `{ "context": "LaravelPanel > Editor", "bindings": { "down": "menu::SelectNext" } }` (same check as UI-26 26.1 step 10). Update the test `test_zenith_keymap_binds_the_panel` (`laravel_panel.rs:976`) to the new bindings: assert `NextTab` on `right`, `PreviousTab` on `left`, `FocusRouteFilter` on `f`.
  8. Rows (Routes tab): `ListItem` `.height(T::H_ROW)` (delete `ROW_HEIGHT` `:37`), `.focused(selected && focused)`; start slot `h_flex().w(px(64.)).child(Badge::new(route.method.clone(), method_tone(&route.method)))`; child URI, name, action (`route.action.clone().unwrap_or_else(|| "Closure".into())`). Keep the aria label from `row_label`.
     ```rust
     fn method_tone(method: &str) -> Tone {
         match method.split('|').next().unwrap_or("") {
             "GET" | "HEAD" => Tone::Ok, "POST" => Tone::Info,
             "PUT" | "PATCH" => Tone::Warn, "DELETE" => Tone::Error, _ => Tone::Neutral,
         }
     }
     ```
  9. Empty state for Routes: `EmptyState::new(.., "No routes found").description("Add routes to routes/web.php or routes/api.php.").action(ZButton::primary("open-web", "Open routes/web.php").on_click(..open root/routes/web.php..)).action(ZButton::secondary("refresh", "Refresh").icon(IconName::RotateCw).on_click(.. cx.emit(ReindexRequested)))`. The panel needs the root: add `roots: Vec<Arc<Path>>` + `set_roots` exactly as UI-26 26.2 step 7.
- Tests: `test_method_tone` (`"GET|HEAD"` → Ok, `"DELETE"` → Error, `"OPTIONS"` → Neutral); `test_route_group` (`routes/api.php` → Api, `routes/web.php` → Web, `routes/admin.php` → Other, middleware `["api"]` wins over file → Api); `test_group_chips_filter_rows` (index with WEB and an `api.php` file; `set_group_filter(Some(Api))` → only api rows); `test_tabs_cycle` (`NextTab` from Keys wraps to Routes; `PreviousTab` from Routes goes to Keys); keymap test updated as in step 7. Existing tests that call `ShowViews` keep passing (the action stays).
- Commit: `feat(zenith_laravel): board look for the Laravel panel top, tabs, chips and route rows`
- Reviewers: `code-reviewer`, `accessibility-engineer`.
- Done when: four tabs, filter, chips, table header, badge rows, footer match the board (static data).

### Chunk 27.2 — Enter opens the controller action (T1)

Only if §10 Q3 = yes. Goal: Enter on a route opens the controller method; ⌥Enter (or the row menu) opens the route definition line.
- Files: EDIT `src/zenith_laravel.rs`, `src/laravel_panel.rs`.
- Steps:
  1. Pure fn `pub fn action_target(action: &str) -> Option<(String, Option<String>)>`: `"App\\Http\\Controllers\\OrderController@index"` → `("App\\Http\\Controllers\\OrderController", Some("index"))`; `"[OrderController::class, 'index']"` → `("OrderController", Some("index"))`; `"InvoiceController"` → `("InvoiceController", Some("__invoke"))`; `"Closure"` → `None`.
  2. Class to file: PSR-4 from the root `composer.json` `autoload.psr-4` (read with `read_regular(path, 1 MiB)` from `zenith_php_tools` `zenith_php_tools.rs:78`, parse with `serde_json`): longest matching namespace prefix → directory + rest with `\` → `/` + `.php`. Short class names (no namespace) map under `App\Http\Controllers\`. Method line: first line matching `function {method}(` in the file (read bounded, in `cx.background_spawn`). Not found → open the file at line 1.
  3. `activate` for Routes uses this; a new action `OpenRouteDefinition` (palette + `alt-enter` in `LaravelPanel`) keeps the old behaviour.
- Tests: `test_action_target` (the four literals above); `test_psr4_path` (`{"autoload":{"psr-4":{"App\\":"app/"}}}` + `App\Http\Controllers\OrderController` → `app/Http/Controllers/OrderController.php`).
- Commit: `feat(zenith_laravel): enter on a route opens its controller method`
- Reviewers: `code-reviewer`.

### Chunk 27.3 — Routes from `php artisan route:list --json`, loading, error, stale (T2)

- Goal: all routes (named or not, resource routes) with middleware, as artisan reports them; loading and error states.
- Files: NEW `crates/zenith_laravel/src/artisan.rs`; EDIT `zenith_laravel.rs` (`mod artisan;`), `setup.rs`, `laravel_panel.rs` (`util` is already a dependency, `Cargo.toml:29`).
- Steps:
  1. `artisan.rs`:
     ```rust
     #[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize)]
     pub struct ArtisanRoute {
         #[serde(default)] pub domain: Option<String>,
         pub method: String,               // "GET|HEAD"
         pub uri: String,                  // "orders/{order}" ("/" for the root)
         #[serde(default)] pub name: Option<String>,
         #[serde(default)] pub action: Option<String>,
         #[serde(default)] pub middleware: Vec<String>,
     }
     /// Parses route:list --json. Bounded: at most MAX_INDEXED_ROUTES entries; fields over
     /// 512 bytes drop the entry (same caps as parse_route_file).
     pub fn parse_route_list(json: &[u8]) -> anyhow::Result<Vec<ArtisanRoute>>
     ```
     Unknown fields are ignored (serde default). Middleware entries may be objects in some versions: deserialize `middleware` with `#[serde(default, deserialize_with = "strings_only")]` that keeps string items and skips others.
  2. Runner:
     ```rust
     pub struct ArtisanOutput { pub status: Option<i32>, pub stdout: Vec<u8>, pub stderr: String, pub elapsed: Duration }
     /// Runs `php artisan <args>` in `root`. Bounded: 30 s, stdout 8 MiB, stderr 64 KiB.
     pub async fn run_artisan(root: &Path, args: &[&str], executor: &BackgroundExecutor) -> anyhow::Result<ArtisanOutput>
     ```
     Build exactly like `zenith_inspections/src/zenith_inspections.rs:158-164`: `util::command::new_command("php").arg("artisan").args(args).current_dir(root).kill_on_drop(true).output()` (`util/src/command.rs:16,108,117`). Never pass through a shell. Timeout: `use gpui::FutureExt as _;` then `.with_timeout(Duration::from_secs(30), executor).await` (`gpui/src/util.rs:64-67`; used at `zenith_deploy/src/secrets.rs:112`); on timeout `kill_on_drop` ends the process. Cap: truncate `stdout` to 8 MiB and `stderr` to 64 KiB after `output()` returns (the pipe is read whole; the timeout bounds it in time). Program: `"php"` from PATH until UI-21/UI-45 give a project interpreter (§10 Q5).
  3. `Wiring` (`setup.rs`): field `route_list: RouteListState` with
     ```rust
     pub enum RouteListState { Idle, Running { started: Instant }, Ready { routes: Vec<ArtisanRoute>, elapsed: Duration }, Failed { code: Option<i32>, stderr: String, at: SystemTime, last_good: Vec<ArtisanRoute> } }
     ```
     `fn load_route_list(&mut self, cx)`: only for the first Laravel root that is trusted (`worktree_trusted`); spawn `run_artisan(root, &["route:list", "--json"])` in `cx.background_spawn`, then parse in the background too, then `this.update` to store and `notify_panel`. Store the Task in `route_list_task` (dropping it cancels). Triggers: panel first shown (`Panel::set_active` → emit an event the wiring hears, or call from `ensure_panel` once), `ReindexRequested`, and a save under `routes/` (from `on_entries_changed`, debounced with `cx.background_executor().timer(Duration::from_secs(1))`).
  4. Panel: when `Ready`, the Routes tab lists `ArtisanRoute`s (map into `RouteDefinition`-like rows: `file_path` unknown → Enter uses 27.2 action target or does nothing with a toast "No source for this route"). Footer "`{n} routes · route:list {elapsed:.1} s`". When `Running` and no previous list: spinner line "Running php artisan route:list --json" + 8 skeleton rows. When `Failed`: `ZBanner` (title `format!("artisan exited with code {code}")`, message = first 3 lines of stderr, each cut to 200 chars, rendered as plain `Label`, never markdown), actions Retry (emits `ReindexRequested`) and, when stderr names a file `at <path>:<line>` inside the root, "Open {rel}" (regex-free: find `" at "` then split at the last `:`; only paths under the root); then a caps header `format!("LAST GOOD LIST · {} AGO · STALE", ago)` and the stale rows; footer `Icon::new(IconName::Warning).color(Color::Warning)` + "Showing stale results". When artisan is not runnable (spawn error: no `php`), fall back to the static parse silently and footer "routes/*.php".
- Tests: `test_parse_route_list` with literal fixture
  `[{"domain":null,"method":"GET|HEAD","uri":"orders","name":"orders.index","action":"App\\Http\\Controllers\\OrderController@index","middleware":["web","auth"]},{"domain":null,"method":"POST","uri":"api/v1/webhooks/stripe","name":null,"action":"App\\Http\\Controllers\\Api\\StripeWebhook","middleware":["api"]}]` → 2 routes, second `name == None`, `middleware == ["api"]`; `test_parse_route_list_rejects_non_array` (`{"a":1}` → `Err`); `test_parse_route_list_skips_oversized_fields` (a 600-byte uri entry dropped); `test_middleware_objects_are_skipped` (`"middleware":["web",{"x":1}]` → `["web"]`); `test_stderr_file_link` (`"Class \"X\" not found at /app/bootstrap/providers.php:5"` with root `/app` → `Some(("bootstrap/providers.php", 5))`; a path outside root → `None`); `test_failed_keeps_last_good` (state machine: Ready(2 routes) then a failure → `Failed.last_good.len() == 2`). No test runs a real `php`.
- Commit: `feat(zenith_laravel): routes from artisan route:list with loading, error and stale states`
- Reviewers: `code-reviewer`, `security-engineer` (runs project code; parses its output; trust gate; timeouts), `performance-engineer` (never on startup, background only).
- Done when: a Laravel app lists all routes with middleware chips; breaking `bootstrap/providers.php` shows the error banner with the stale list.

### Chunk 27.4 — Artisan tab and Tinker (T2)

- Goal: command list from `php artisan list --format=json`, an arguments form, a command preview, Run in a terminal tab; Tinker action.
- Files: EDIT `src/artisan.rs`, `src/laravel_panel.rs`, `src/setup.rs`, `Cargo.toml` (`task.workspace = true`).
- Steps:
  1. Parse (Symfony Console JSON descriptor):
     ```rust
     #[derive(Debug, Clone, serde::Deserialize)] pub struct ArtisanList { #[serde(default)] pub commands: Vec<ArtisanCommand> }
     #[derive(Debug, Clone, serde::Deserialize)] pub struct ArtisanCommand { pub name: String, #[serde(default)] pub description: String, #[serde(default)] pub hidden: bool, #[serde(default)] pub definition: CommandDefinition }
     #[derive(Debug, Clone, Default, serde::Deserialize)] pub struct CommandDefinition { #[serde(default)] pub arguments: BTreeMap<String, ArgumentDef>, #[serde(default)] pub options: BTreeMap<String, OptionDef> }
     #[derive(Debug, Clone, serde::Deserialize)] pub struct ArgumentDef { pub name: String, #[serde(default)] pub is_required: bool, #[serde(default)] pub is_array: bool, #[serde(default)] pub description: String }
     #[derive(Debug, Clone, serde::Deserialize)] pub struct OptionDef { pub name: String, #[serde(default)] pub accept_value: bool, #[serde(default)] pub is_value_required: bool, #[serde(default)] pub description: String }
     ```
     `arguments`/`options` can be `[]` (an empty JSON array) instead of `{}` for commands without any: use a `deserialize_with` that maps an empty array to an empty map. Drop `hidden` commands and the global options (`help`, `quiet`, `verbose`, `version`, `ansi`, `no-ansi`, `no-interaction`, `env`).
  2. Load once per panel open of the Artisan tab (same runner, `["list", "--format=json"]`), cached in `Wiring` until ↻. Tab label "Artisan {n}".
  3. List: filter field (prefix match on name, then substring), grouped by the part before `:` (`make`, `migrate`, ...; commands without `:` under "GENERAL"), caps section rows (non-selectable, `Role::Heading`? use `ListItem::selectable(false)` `list_item.rs:162`). Row: name mono + description muted.
  4. Form (below the list, for the selected command): one `TextField` per argument (label `name` + " *" if required), one `ZCheckbox` per flag option (`accept_value == false`), one `TextField` per value option (label `--name`). Preview:
     ```rust
     /// The argv after `php`; shown joined with spaces, each part quoted only when it has a space or quote.
     pub fn artisan_argv(cmd: &ArtisanCommand, args: &[(String, String)], flags: &[String], values: &[(String, String)]) -> Vec<String>
     ```
     Run is disabled while a required argument is empty (note "Required field missing disables Run").
  5. Run: build `TaskTemplate { label: format!("artisan {}", cmd.name), command: "php".into(), args: argv, cwd: Some(root), ..Default::default() }`, `resolve_task("zenith_artisan", &TaskContext { cwd: Some(root.into()), ..Default::default() })` and `workspace.schedule_resolved_task(TaskSourceKind::UserInput, task, false, window, cx)` (API `workspace/src/tasks.rs:70`; pattern `zenith_scratches.rs:296-361`). Only on a trusted worktree. Bind `secondary-enter` to `zenith_laravel::RunArtisanCommand` in `"LaravelPanel"` and `"LaravelPanel > Editor"`. After Run, the panel shows `Label::new(format!("Running in terminal: php {}", argv.join(" ")))` + `ZButton::secondary("show-term", "Show terminal")` dispatching `terminal_panel::ToggleFocus` (`terminal_view/src/terminal_panel.rs:45-51`).
  6. Tinker: action `zenith_laravel::OpenTinker` (palette; a "Tinker" `ZButton::ghost` in the Artisan tab header row) = same task with args `["artisan", "tinker"]`, label "Tinker".
- Tests: `test_parse_artisan_list` (fixture with `make:controller` having argument `name` required, options `resource` flag, `model` value, plus `help` global and one `hidden: true` command → 1 command, 1 argument, 2 options after dropping globals); `test_empty_array_definition` (`"arguments": []` parses); `test_artisan_argv` (`make:controller`, name `OrderController`, flags `["resource"]`, values `[("model","Order")]` → `["artisan","make:controller","OrderController","--resource","--model=Order"]`); `test_preview_quotes_spaces` (value `"a b"` → preview contains `--model="a b"` while argv keeps `--model=a b`); `test_run_disabled_without_required`.
- Commit: `feat(zenith_laravel): artisan command list, arguments form and run in terminal`
- Reviewers: `code-reviewer`, `security-engineer` (argv built from user input; no shell), `accessibility-engineer` (form labels, tab order).
- Done when: Artisan tab lists commands; filling the form and ⌘⏎ opens a terminal tab running the exact previewed command.

### Chunk 27.5 — Keys tab: config, lang, env with masking (T2, only after §10 Q4)

- Files: EDIT `src/setup.rs` (index `config/*.php`, `lang/**/*.php`, `.env`), `src/zenith_laravel.rs`, `src/laravel_panel.rs`.
- Steps:
  1. Index config with the existing `parse_config_keys` (`zenith_laravel.rs:394`) and env with `parse_env_file` (`:450`). Lang: keys of `lang/{locale}/*.php` via `parse_config_keys` with the file stem as prefix (same array syntax).
  2. Masking (pure fn, the only place that decides):
     ```rust
     const SECRET_WORDS: &[&str] = &["KEY", "SECRET", "PASSWORD", "PASS", "TOKEN", "PRIVATE", "CREDENTIAL", "AUTH", "SALT", "DSN"];
     /// True when a value must not be shown: a secret-like key, or a URL with a password.
     pub fn is_secret(key: &str, value: &str) -> bool
     ```
     `EnvDefinition.example_value` (`zenith_laravel.rs:37-42`) is set to `None` at index time when `is_secret`; the panel shows "••••••••" for `None`. Config values: show the literal text of the right-hand side only when it is a quoted string or number; `env('X')` calls show as written (the board does).
  3. Tab: `Segmented` Config | Lang | Env, filter, rows `key  value  file:line` (Enter jumps), footer `"config · {n} keys"` / `"🔒 Secret values are masked"` for Env.
- Tests: `test_is_secret` (`APP_KEY` → true, `DB_PASSWORD` → true, `STRIPE_WEBHOOK_SECRET` → true, `APP_NAME` → false, `DATABASE_URL` with `mysql://u:p@h/db` → true, `APP_URL` `https://x.test` → false); `test_env_index_drops_secret_values`.
- Commit: `feat(zenith_laravel): keys tab with config, lang and env keys, secrets masked`
- Reviewers: `code-reviewer`, `security-engineer`.

### Chunk 27.6 — Route completion detail (T1)

- Goal: completion rows read "GET orders.index" with the URI beside and action + file in the aside.
- Files: EDIT `crates/zenith_php_tools/src/string_completions.rs`, `crates/zenith_laravel/src/setup.rs`.
- Steps:
  1. Trait `StringCompletionSource` (`string_completions.rs:27`): add
     ```rust
     /// Text shown with a value: (beside the label, under it in the aside). Default: none.
     fn detail(&self, _value: &str) -> Option<(SharedString, Option<SharedString>)> { None }
     /// A prefix shown before the value in the menu, e.g. the HTTP method. Default: none.
     fn badge(&self, _value: &str) -> Option<SharedString> { None }
     ```
  2. In `response` (`:107-131`): label = `badge` + `" "` + value when a badge exists, with `CodeLabel::filtered(text, text.len(), Some(&value), Vec::new())` (`language_core/src/code_label.rs:114`) so filtering stays on the value; `documentation = detail.map(|(single, aside)| CompletionDocumentation::SingleLineAndMultiLinePlainText { single_line: single, plain_text: aside })` (`project/src/lsp_store.rs:16889`). `new_text` unchanged.
  3. `RouteNames` (`setup.rs:373-403`): `badge` = route method's first part; `detail` = (`"/" + uri` trimmed of a double slash, `Some(format!("{action}\n{rel_file}:{line}"))`; with route:list data add `"middleware " + middleware.join(", ")`).
- Tests: in `zenith_php_tools`: `test_badge_does_not_change_inserted_text` (a test source with badge "GET" → completion `new_text == "orders.index"`, `label.text == "GET orders.index"`, `label.filter_range` covers `orders.index`); in `zenith_laravel` extend `route_completions_at` (`setup.rs:1067`) checks to read `label.text`.
- Commit: `feat(zenith_php_tools): string completions can carry a badge and detail; routes use them`
- Reviewers: `code-reviewer`.

## 6. Upstream hooks

None. Edits: `crates/zenith_laravel/**`, `crates/zenith_php_tools/src/string_completions.rs`, `assets/keymaps/zenith.json`. Total 0/5.

## 7. Visual acceptance

Against `28-laravel.png`, on a Laravel 11 app with PHP on PATH:
- [ ] Tabs "Routes N · Views N · Artisan N · Keys N", active tab tinted with 2 px blue underline.
- [ ] Filter "Filter routes by URI, name or action" + ⌘F; ↻; chips All/Web/API with counts.
- [ ] Header "METHOD URI NAME ACTION" caps; rows 24 px; GET green, POST blue, PUT amber, DELETE red badges, text always present; action blue, ellipsis on overflow.
- [ ] Footer "N routes · route:list 0.9 s".
- [ ] Completion in `to_route('orders.`: "GET orders.index" rows, "/orders" beside, aside with action and `routes/web.php:21`.
- [ ] Artisan: commands grouped, `make:controller` form, preview string equals what the terminal tab runs; Run disabled with empty Name.
- [ ] Tinker opens a terminal tab "Tinker".
- [ ] Keys/Env: `APP_KEY`, `DB_PASSWORD` show "••••••••".
- [ ] Empty, loading (spinner + skeleton), error (banner, Retry, stale list, footer warning) as on the board.
- Keyboard walk: ⌘⇧8 → panel; ←/→ tabs; ⌘F filter; ↓ list; ⏎ opens; Artisan: Tab through fields and checkboxes, ⌘⏎ runs. Palette: "zenith laravel: reindex", "open tinker", "run artisan command".

## 8. Risks and pitfalls

- Running artisan executes project code. Only for trusted worktrees, never on startup, always with a timeout; never through a shell (`sh -c` is forbidden here).
- `route:list` output size: cap stdout at 8 MiB before parsing; parse on the background executor.
- A slow artisan (Docker/Sail) must not block: everything after spawn is async; the panel shows Loading.
- Stderr goes into a `Label`, never markdown, and is cut (3 lines × 200 chars).
- `.env` values never enter logs (`log::` calls must not format values).
- The existing tests use `ShowRoutes`/`ShowViews`; keep both actions.
- `ListItem::selectable(false)` for section headers so ↑/↓ skip them: the panel's own `select_next` must skip header rows too (they are rows in `rows`); simplest: keep headers out of `rows` and render them inside the row element of the first command of each group (fixed height grows: no). Use a separate `uniform_list` item kind with the same 24 px height, and make `select_next`/`select_previous` skip it.

## 9. Builder prompt (paste-ready)

```
You are a Rust/GPUI implementer on Zenith, a fork of the Zed editor.
Repo: /Users/radiustheme/GithubRepos/zed. Start from branch develop; create branch ui/27-laravel-tools.
Follow /private/tmp/claude-501/-Users-radiustheme-GithubRepos-zenith/a39798fb-dce7-41b3-a77c-6b4f64884a39/scratchpad/ui-plans/UI-27-laravel-tools.md, chunk 27.1 only. Repeat for 27.2 to 27.6 in later sessions, one chunk per commit; skip 27.2 and 27.5 unless the owner answered §10 Q3 / Q4 with yes.
Prerequisite: crate zenith_ui (UI-00, UI-01) exists on develop. If not, stop and report.
Fork rules:
- New code only in crates/zenith_* and assets/keymaps/zenith.json. No upstream file is touched.
- Nothing user-visible says "Zed".
- README.md must start with the "> [!IMPORTANT]" review line; add it if missing, never remove it.
- Colours from cx.theme() keys or zenith_ui::tokens as named in the plan; no hex literals.
- Processes: util::command::new_command with separate args, never a shell; only on trusted worktrees; with the plan's timeout and caps.
- Conventional commits (feat(zenith_laravel): ...).
Gate after the chunk (run unpiped, report each exit code):
  export CARGO_INCREMENTAL=0 DEVELOPER_DIR=/Applications/Xcode-27.2.0.app/Contents/Developer CARGO_TARGET_DIR=/Users/radiustheme/GithubRepos/zed/target
  df -h ~   (stop if less than 30 GiB free)
  cargo check -p zenith
  cargo nextest run -p zenith_laravel   (add -p zenith_php_tools for 27.6)
  cargo clippy -p zenith_laravel --tests -- -D warnings
Stop and report instead of guessing when an API in the plan does not compile.
Never push. Never edit upstream files. Never delete, skip or weaken a test.
Report: files changed, gate output with exit codes, screenshots needed (plan §7 items of this chunk).
```

## 10. Open questions for the owner

1. **Run `php artisan route:list --json` / `list --format=json`** (boots the app, runs service providers) on trusted projects when the panel opens? Recommendation: yes, trusted only, never at startup (chunks 27.3, 27.4).
2. **Views tab**: the board drops it (Routes/Artisan/Keys). Keep it as a fourth tab? Recommendation: keep (it exists and works).
3. **Enter = open controller action** (board footer) instead of the route line? Recommendation: yes (chunk 27.2); route line on ⌥⏎.
4. **Keys tab reads `.env` and `config/`** (today deliberately not read, `setup.rs:5-7`). Allow with masking? Recommendation: yes for config and lang; env keys only with values masked by `is_secret`.
5. **Which PHP runs artisan**: `php` on PATH, or the interpreter picked in UI-21/UI-45 (Herd, Sail, Docker)? Recommendation: PATH now; switch to the project interpreter when UI-45 lands (Sail needs `./vendor/bin/sail artisan`).
6. **Stop shortcut ⌘. and in-panel running card** are board inventions (NOTES). With D3 the terminal owns Stop. Accept? Recommendation: yes.
7. **Empty-state icon**: board shows a routes glyph; `IconName::ZenithListChecks` or a new icon? Recommendation: reuse an existing icon.
