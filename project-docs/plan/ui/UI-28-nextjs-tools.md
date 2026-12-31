# UI-28 — Next.js tools (route tree, server/client badges, client-hook check, server actions)

| | |
|---|---|
| Boards | v3 `g4-frameworks/29-nextjs.html` |
| Feature plan | project-docs/plan/40-nextjs-react-tools.md (crate `zenith_nextjs`, wired: `crates/zenith/src/zenith.rs:62`, feature `nextjs` default on `crates/zenith/Cargo.toml:16,34`) |
| Depends on | UI-00, UI-01 (`TextField`, `Pill`, `Badge`, `Count`, `ZBanner`, `EmptyState`, `Skeleton`, `Spinner`, `KeyCaps`), UI-03 chunk 3.2 (`zenith_ui::ToolWindowHeader`), UI-26 chunk 26.1 (panel-top pattern), UI-27 chunk 27.6 (completion badge and detail in `zenith_php_tools`), UI-31 (Problems panel shows the diagnostic and its quick fix) |
| Tier | T1 (all chunks). Reads project files with the existing bounded reader; no process, no network |
| Size | M, 5 chunks, about 14 builder-hours |
| Upstream lines | 0 |
| Crates | `zenith_nextjs` (existing) |

> **Status (2026-12-31):** Framework panels part two (rounds 1 and 2 of [the plan](feedback/2026-12-30-framework-panels-part-two-plan.md)): built, checked on screen against the boards on 2026-12-31 (build `93553af`). Sections 2 and 5 describe the code before the build.
>
> - Implemented in `crates/zenith_nextjs`; settings `zenith.nextjs.enabled`, `zenith.nextjs.dock` (default `right`).
> - Built: header with options menu, filter, re-scan, chips, route tree, badges, Pages Router, server actions, layouts and boundaries, apps in subfolders, version footer, loading, empty and unread-files states, default width 480.
> - Deviations: the error card is "could not be opened or is too large" (no TSX check). The chips have no left / right keys; those fold the tree. Icon stays `Code`.
> - Not built: chunks 28.3 to 28.5 (client-hook diagnostics, quick fix, completion detail), "Create app/page.tsx", "used in N files".

Verified against `/Users/radiustheme/GithubRepos/zed`, branch `develop` @ `e18075c028`. Names: UI-00-01-NAMES.md; errata patterns from ERRATA-UI-00-01.md (`gpui::FontWeight`, KeyUp after key presses on buttons, `let store = SettingsStore::test(cx); cx.set_global(store);`).

## 1. Target (what the board shows)

- **Panel**: title "Next.js" (UI-03 header). Filter "Filter routes, files or methods" + ⌘F, ↻ re-scan. Chips "✓ All 31", "Pages 19", "APIs 8". Column header "ROUTE · KIND · RUNS ON".
- **Section "APP/ · APP ROUTER"** (caps 11 px): a tree by URL. Row: chevron, URL in mono (`/about`, route group in muted parens "(marketing)"), right side: kind badges in this order LOADING/ERROR/LAYOUT then PAGE or HTTP methods + API, then runs-on badge "SERVER" (icon + text, ok tint) or "CLIENT" (icon + text, accent tint). `/shop/*` selected row has "⚠ 1" warn badge. Catch-all shows `/shop/*`, optional catch-all `/shop{/*}`, dynamic `/blog/:slug`.
- **Section "PAGES/ · PAGES ROUTER"**: `/legacy/faq PAGE CLIENT`, `/api/health GET API`.
- **Section "SERVER ACTIONS · 4"**: ⚡ `addToCart` … `actions/cart.ts:8`.
- **Section "LAYOUTS AND BOUNDARIES · 9"**: `app/layout.tsx LAYOUT SERVER`, `app/error.tsx ERROR CLIENT`.
- **Footer**: "✓ next 15.1 · 31 routes", right "⏎ open file".
- **Editor**: completion inside `router.push("/shop/` and `<Link href="/b`: rows "PAGE /shop/* catch-all · app/shop/[...slug]/page.tsx"; hint bar "⏎ insert ⌘B open page ⎋ close · 5 of 31 routes".
- **Problems island**: "⚠ useState only works in a Client Component. Add "use client" to this file. app/shop/[...slug]/page.tsx:6 · Server Component", "⌥⏎ fix"; QUICK FIXES "Add "use client" to app/shop/[...slug]/page.tsx", "Move the stateful part into a new Client Component". Tab "Server Actions 4".
- **Cards**: squiggle under `useState` + hover "useState needs a Client Component … Add "use client" ⌥⏎"; Server Actions list with "used in 2 files" / "unused"; Empty "No app/ or pages/ folder" ("Create app/page.tsx", "Open next.config.mjs"); Loading "Scanning app/ and pages/" + skeleton; Error "Could not read 2 route files … not valid TSX … Open file, Re-scan, PARTIAL RESULTS"; Legend; row states (hover, selected, focus ring).

Decoration: title bar "next dev", status bar "Next.js 15 · storefront", "Node 22 · pnpm" (other plans).

## 2. Today (verified in code)

| Element | Status | Where | Gap |
|---|---|---|---|
| Panel, ⌘⇧9, dock, priority 13 | BUILT | `nextjs_panel.rs:17-33`, `:497`, `zenith.json:31` | none |
| Title "Next.js App Router" + `Code` icon | PARTIAL | `nextjs_panel.rs:433-436` | "Next.js", no icon |
| Chips All / Pages / Route handlers (`Button`) | PARTIAL | `nextjs_panel.rs:375-467`, `NextJsFilter` `:41-64`, ←/→ `zenith.json:138-142` | `Pill` with counts; label "APIs" |
| Filter field | MISSING | none (no query in the panel) | add |
| Re-scan | MISSING | none | add (same as UI-26 D6) |
| Flat list, one row per special file | PARTIAL | `render_row` `nextjs_panel.rs:253-294`, `routes_sorted` `zenith_nextjs.rs:173` | tree by URL with merged kinds |
| Kind badges | PARTIAL | `nextjs_panel.rs:255-263` coloured text | `Badge` with tones |
| Runs on SERVER/CLIENT | MISSING | `detect_component_boundary` `zenith_nextjs.rs:277` exists, not stored (non-handler files are not read: `setup.rs:478-485`) | store boundary per route |
| Route group label "(marketing)" | MISSING | `calculate_route_path` drops groups `zenith_nextjs.rs:213` | display only |
| Catch-all display `/shop/*`, `/shop{/*}` | PARTIAL | `calculate_route_path` gives `/shop/*{slug}`, `/shop/*{slug}?` (`:222-231`) | display fn; keep the index value (completion tests rely on it) |
| Pages Router section | MISSING | `classify` only `app/`, `src/app/` (`zenith_nextjs.rs:72-85`) | add `pages/` |
| Server Actions section | MISSING | `ComponentBoundary::ServerAction` `:29` only | index `"use server"` files and exported functions |
| "used in N files" | MISSING | none | needs a project-wide reference count: §10 Q3 |
| Client-hook diagnostic | MISSING | `analyze_component_safety` `zenith_nextjs.rs:305` exists, no caller | publish as diagnostics |
| Quick fix "Add "use client"" | MISSING | none | `CodeActionProvider` like `zenith_inspections/src/suppress.rs:197-222` |
| Quick fix "Move the stateful part…" | OUT | a refactoring, not a text insert | §10 Q4 |
| Warning count on row | MISSING | none | from the same analysis |
| Route path completion | BUILT (plain) | `RoutePaths` `setup.rs:374-406` | badge + detail via UI-27 27.6 |
| Completion hint bar, ⌘B open page | UPSTREAM-HEAVY | upstream completion menu | OUT |
| Empty / loading | PARTIAL | one muted line | `EmptyState`, progress |
| Error "not valid TSX" | OUT | the indexer does not parse TSX; an unreadable file is skipped (`setup.rs:478-488`) | §10 Q5 |
| Footer "next 15.1" | MISSING | none | version from `package.json` `dependencies.next` (string as written) |

## 3. Decisions

- **D1. Panel-top as UI-26 26.1** (filter `TextField::search`, ↻ → `ReindexRequested` → `Wiring`, `Pill` chips with counts, caps column header, footer). Chips map to `NextJsFilter::{All, Pages, RouteHandlers}` (labels "All", "Pages", "APIs").
- **D2. Tree rows are built, not stored**: `build_rows` produces a flat `Vec<Row>` of section headers, URL nodes (with depth) and leaf rows (server actions, boundary files), all 24 px, so `uniform_list` keeps working (same trick as `WpHooksPanel`, `wp_hooks_panel.rs:43-61`). Expansion state = `HashSet<String>` of URL paths, default all expanded.
- **D3. One URL node merges every special file of that URL** (page, layout, loading, error, route handler). Enter opens the page file (else the handler, else the layout). The "LAYOUTS AND BOUNDARIES" section lists each layout/error/loading/template/not-found file by its project-relative path; Enter opens it.
- **D4. Boundary read**: every indexed file is read with the existing bounded `read_regular` (`MAX_ROUTE_FILE_BYTES`), and `detect_component_boundary` stores `boundary` on `AppRoute`. Same reader, same caps: no new risk.
- **D5. Client-hook check = diagnostics** pushed with `LspStore::merge_lsp_diagnostics` exactly as `zenith_inspections::push_diagnostics` (`zenith_inspections/src/zenith_inspections.rs:414-435`), server id `LanguageServerId(usize::MAX - 4)` (`-1`,`-2` inspections, `-3` `zenith_look/src/bulb.rs:17`). Source "Next.js". They then show as squiggles, in the hover card and in Problems (UI-31) with no extra UI. Run on save of a `.js/.jsx/.ts/.tsx` file under `app/`, `src/app/`, `pages/`, `components/` and at index time.
- **D6. Quick fix "Add "use client"" = an editor `CodeActionProvider`** copied from `zenith_inspections/src/suppress.rs` (`add_code_action_provider` call at `zenith_inspections.rs:1242`): inserts `"use client";\n\n` at offset 0 when the file has a `Next.js` diagnostic.
- **D7. Server Actions section in the panel**, not a bottom tab (board NOTES: "placement is mine"; §10 Q2).

## 4. Design → code mapping

| Board element | Building block | Theme key / token | Size |
|---|---|---|---|
| Section header | `h_flex().h(T::H_ROW).px(px(12.))` + `Label` `LabelSize::Custom(T::FS_CAPS)` `gpui::FontWeight::SEMIBOLD` `Color::Muted` (text "APP/ · APP ROUTER") | `c.text_muted` | 24 |
| URL node | `ListItem` `.indent_level(depth)` `.indent_step_size(px(16.))` `.toggle(Some(expanded))` when it has children, `.height(T::H_ROW)`, child `Label::new(display_path).buffer_font(cx)` + group `Label::new("(marketing)").size(LabelSize::XSmall).color(Color::Muted)` | | 24 |
| Kind badge | `Badge::new("PAGE", Tone::Neutral)`, `"LAYOUT"` Neutral, `"LOADING"` Neutral, `"ERROR"` `Tone::Error` with `IconName::XCircle` (badge has no icon API in UI-01: put `Icon::new(IconName::XCircle).size(IconSize::XSmall).color(Color::Error)` before the badge inside an `h_flex().gap(px(2.))`), `"API"` `Tone::Info` | Tone colours | 18 |
| HTTP method | `Badge::new(m, method_tone(m))` (same tone map as UI-27 27.1 step 8: GET Ok, POST Info, PUT/PATCH Warn, DELETE Error) | | 18 |
| SERVER / CLIENT | `h_flex().gap(px(2.))` of `Icon::new(IconName::Server)` / `Icon::new(IconName::Screen)` (XSmall) + `Badge::new("SERVER", Tone::Ok)` / `Badge::new("CLIENT", Tone::Info)`. Board's client fill is `--client-bg` = `T::CLIENT_BG`; `Tone::Info` uses `s.info_background`; accept Tone (§10 Q6) | `s.success_background`, `s.info_background` | 18 |
| Warning count | `Badge::new(format!("{n}"), Tone::Warn)` after `Icon::new(IconName::Warning).color(Color::Warning)` | `s.warning` | 18 |
| Server action row | `ListItem` start `Icon::new(IconName::BoltOutlined).color(Color::Accent)`, name mono, end `Label` `rel:line` muted | | 24 |
| Footer | as UI-26 | | 26 |
| Empty | `EmptyState::new(IconName::Code, "No app/ or pages/ folder")` | | |

Icons verified in `crates/icons/src/icons.rs`: `Server` (:233), `BoltOutlined` (:55), `XCircle` (:291), `Warning` (:289), `Code` (:74). `Screen` (:230).

## 5. Build chunks

Branch `ui/28-nextjs-tools` from `develop`. README `> [!IMPORTANT]` rule applies.

Gate (every chunk):
```
export CARGO_INCREMENTAL=0 DEVELOPER_DIR=/Applications/Xcode-27.2.0.app/Contents/Developer CARGO_TARGET_DIR=/Users/radiustheme/GithubRepos/zed/target
df -h ~        # stop if less than 30 GiB free
cargo check -p zenith
cargo nextest run -p zenith_nextjs
cargo clippy -p zenith_nextjs --tests -- -D warnings
```

### Chunk 28.1 — Index: boundary, pages router, server actions

- Goal: the index knows everything the panel shows.
- Files: EDIT `crates/zenith_nextjs/src/zenith_nextjs.rs`, `src/setup.rs`.
- Steps:
  1. `AppRoute` (`zenith_nextjs.rs:33`) gains `pub boundary: ComponentBoundary` and `pub router: Router` with `pub enum Router { App, Pages }`. `ComponentBoundary` gets `#[derive(Clone, Copy, Debug, PartialEq, Eq)]` if it lacks it (check `:25`).
  2. `classify` (`:72`): also accept `pages/` and `src/pages/` for `.js/.jsx/.ts/.tsx` files (not `_app`, `_document`, `_error` stems: skip those). Return a `Router`. Pages Router path: `pages/legacy/faq.tsx` → `/legacy/faq`; `pages/index.tsx` → `/`; `pages/api/health.ts` → `/api/health` kind `RouteHandler` with methods `[]` (Pages API exports a default handler: show "API" without methods). Add `pub fn pages_route_path(rel_without_ext: &Path) -> (String, bool, Vec<String>)` reusing `calculate_route_path` on the parent plus the stem (stem `index` adds nothing).
  3. `apply_changes` (`setup.rs:441`): read every classified file (not only handlers; anchor `let source = if kind == AppRouterKind::RouteHandler {`): `read_regular(&path, MAX_ROUTE_FILE_BYTES as u64 + 1)` for all; pass the text to `route_for`, which sets `boundary = detect_component_boundary(content)`.
  4. Server actions: new struct and index map, filled from any `.ts/.tsx/.js/.jsx` file under the root (outside `node_modules`, `.next`) whose first statement is `"use server"`:
     ```rust
     #[derive(Clone, Debug, PartialEq, Eq)]
     pub struct ServerAction { pub name: String, pub file_path: PathBuf, pub line: usize }
     /// `export async function addToCart(` and `export const placeOrder = async (` in a "use server" file.
     pub fn server_actions(file_path: &Path, content: &str) -> Vec<ServerAction>
     ```
     Bounded: lines over 4 KiB skipped, at most 500 per file. Index API: `pub fn server_actions_sorted(&self) -> Vec<ServerAction>`. Files outside `app/`/`pages/` are new to the walk: extend `indexable_files` (`setup.rs:417`) with a second filter for `.ts/.tsx/.js/.jsx` up to `Caps::per_worktree` and read only the first 512 bytes to decide (`detect_component_boundary` on that prefix); read the full file only when it is a "use server" file.
  5. `pub fn next_version(root: &Path) -> Option<String>`: `package.json` via `read_regular(.., 1 MiB)`, `serde_json`, `dependencies.next` or `devDependencies.next`, strip leading `^~`.
- Tests: `test_boundary_is_stored` (page with `'use client'` → `ClientComponent`; without → `ServerComponent`); `test_pages_router_paths` (`pages/index.tsx` → `/`, `pages/legacy/faq.tsx` → `/legacy/faq`, `pages/blog/[slug].tsx` → `/blog/:slug`, `pages/_app.tsx` → not indexed, `pages/api/health.ts` → `/api/health` RouteHandler); `test_server_actions` (`"use server";\nexport async function addToCart(id) {}\nexport const placeOrder = async () => {}\nfunction helper() {}\n` → `[addToCart:2, placeOrder:3]`); `test_not_use_server_has_no_actions`; `test_next_version` (`{"dependencies":{"next":"^15.1.0"}}` → `"15.1.0"`). Existing `calculate_route_path` tests stay unchanged.
- Commit: `feat(zenith_nextjs): index component boundary, pages router and server actions`
- Reviewers: `code-reviewer`, `performance-engineer` (more files read: bounded and batched).

### Chunk 28.2 — Panel top, tree rows, sections, badges, footer

- Files: EDIT `crates/zenith_nextjs/Cargo.toml` (+`zenith_ui.workspace = true`), `src/nextjs_panel.rs`, `src/setup.rs`, `assets/keymaps/zenith.json`.
- Steps:
  1. Panel-top: copy UI-26 26.1 steps 2-9 with names `FocusRouteFilter`, `RescanRoutes`, `ReindexRequested`, placeholder "Filter routes, files or methods". Title row `zenith_ui::ToolWindowHeader::new("nextjs-header", "Next.js")` (UI-03 3.2). Chips replace the `filter_button` row (`nextjs_panel.rs:375-467`): `Pill::new("nx-all", format!("All {}", n_all)).selected(filter == All)`, "Pages {n}", "APIs {n}". Column header "ROUTE" left, "KIND" and "RUNS ON" right.
  2. Query: `search_query: String`, matched (lowercase `contains`) against the URL, the file's relative path and the method names.
  3. Rows:
     ```rust
     enum Row {
         Section { title: SharedString },                       // not selectable
         Url { path: String, depth: usize, files: Vec<usize>, has_children: bool }, // indexes into routes
         Action(usize),                                         // into server_actions
         Boundary(usize),                                       // into routes (layout/error/loading/template/not-found)
     }
     ```
     `build_rows`: section "APP/ · APP ROUTER" then App routes grouped by `url_path` (BTreeMap), depth = number of `/`-segments minus 1 (root `/` depth 0), a node is hidden when a collapsed ancestor exists; section "PAGES/ · PAGES ROUTER" (only when non-empty); "SERVER ACTIONS · {n}"; "LAYOUTS AND BOUNDARIES · {n}". The chip filter applies to URL rows (Pages = has a Page file; APIs = has a RouteHandler); sections with no rows are dropped.
  4. Selection skips `Section` rows: in `select_next`/`select_previous` loop until a non-section row (keep the wrap rules of the existing handlers).
  5. ←/→: `menu::SelectParent` collapses / goes to the parent URL, `menu::SelectChild` expands (copy `wp_hooks_panel.rs:233-264`). Keymap: the `"NextJsPanel"` block (`zenith.json:138`) currently binds left/right to `PreviousFilter`/`NextFilter`; change to `"left": "menu::SelectParent"`, `"right": "menu::SelectChild"`, and move filter cycling to `"secondary-left"`/`"secondary-right"` (§10 Q1). Update `test_zenith_keymap_binds_the_panel` in `nextjs_panel.rs` accordingly.
  6. URL row render: display path = `display_route(url_path)`:
     ```rust
     /// `/shop/*{slug}` → `/shop/*`, `/shop/*{slug}?` → `/shop{/*}`; others unchanged.
     pub fn display_route(url_path: &str) -> String
     ```
     Group label: the first `(group)` segment of the page file's path relative to `app/` (pure fn `route_group(rel: &Path) -> Option<String>`). Right side, in order: `LOADING` if a loading file, `ERROR` if an error file, `LAYOUT` if a layout, then `PAGE` or the handler's methods + `API`, then the runs-on badge of the page (or layout) file, then the warning count (chunk 28.3, `0` = hidden).
  7. Enter/click: `Url` → open page, else handler, else layout (D3); `Action` → open at line (copy `open_at_line` `wp_hooks_panel.rs:596-621`); `Boundary` → open file. Tooltip on every row: `Tooltip::text(rel_path)`.
  8. Footer: `next {version} · {n} routes` (version omitted when `None`), keycap ⏎ + "open file".
  9. Empty: when the index has no route and no action: `EmptyState::new(IconName::Code, "No app/ or pages/ folder").description("Found next in package.json but no routes directory. Create app/page.tsx to get started.").action(ZButton::primary("nx-create", "Create app/page.tsx")).action(ZButton::secondary("nx-config", "Open next.config.mjs"))`. Create: `workspace.project().update(cx, |p, cx| p.create_entry(ProjectPath { worktree_id, path: rel_path("app/page.tsx").into() }, false, cx))` (`project/src/project.rs:2697`, returns `Task<Result<CreatedEntry>>`; spawn, await, then open the path). Open config: the first existing of `next.config.mjs`, `.ts`, `.js`.
  10. Loading: progress line "Scanning app/ and pages/" + `Progress` as UI-26 26.3 (`queued`/`done` in `Wiring`), skeleton rows only while `routes` is empty.
- Tests: `test_display_route` (`/shop/*{slug}` → `/shop/*`, `/shop/*{slug}?` → `/shop{/*}`, `/blog/:slug` unchanged); `test_route_group` (`(marketing)/about/page.tsx` → `Some("marketing")`); `test_tree_rows` (routes `/`, `/blog`, `/blog/:slug`, `/api/orders`: rows = Section, `/` depth 0, `/api/orders` depth 1, `/blog` depth 1, `/blog/:slug` depth 2; collapse `/blog` hides `/blog/:slug`); `test_selection_skips_sections` (from the last row of a section, down lands on the first row of the next section); `test_filter_query_matches_method` (query `patch` keeps `/api/orders/:id` with PATCH); keymap test updated.
- Commit: `feat(zenith_nextjs): route tree with kind, method and server/client badges`
- Reviewers: `code-reviewer`, `accessibility-engineer`.
- Done when: the panel shows the four sections, merged URL nodes, badges and footer as on the board.

### Chunk 28.3 — Client-hook diagnostics and warning counts

- Files: NEW `crates/zenith_nextjs/src/rsc_check.rs`; EDIT `zenith_nextjs.rs` (`mod rsc_check;`), `setup.rs`, `nextjs_panel.rs`, `Cargo.toml` (`lsp.workspace = true` if absent).
- Steps:
  1. `const SERVER_ID: lsp::LanguageServerId = lsp::LanguageServerId(usize::MAX - 4);` with the comment "-1/-2 zenith_inspections, -3 zenith_look bulb".
  2. Message text: change `analyze_component_safety` (`zenith_nextjs.rs:350-353`) message to the board's `"{hook} only works in a Client Component. Add \"use client\" to this file."` and add `pub column: usize` (byte offset of the hook) to `RscDiagnostic` (`:43`). Update its existing test expectations to the new literal.
  3. `fn publish(project: &Entity<Project>, path: &Path, found: &[RscDiagnostic], cx: &mut App)`: build `lsp::PublishDiagnosticsParams` like `publish_params` (`zenith_inspections.rs:379-411`): range = hook start..hook end on that line, severity WARNING, `source: Some("Next.js".into())`, `code: Some(NumberOrString::String("client-hook-in-server-component".into()))`; then `project.read(cx).lsp_store().update(cx, |store, cx| store.merge_lsp_diagnostics(DiagnosticSourceKind::Other, vec![DocumentDiagnosticsUpdate { diagnostics: params, result_id: None, registration_id: None, server_id: SERVER_ID, disk_based_sources: Cow::Borrowed(&["Next.js".to_string()]) }], |_, _, _| false, cx))`. An empty `found` clears the file.
  4. Run in `apply_changes` results: after a batch, for each live App/Pages file with `boundary == ServerComponent`, run `analyze_component_safety` on the text already read (background), collect `(path, Vec<RscDiagnostic>)`, then publish on the main thread in `next_batch`'s update. Keep a `HashMap<PathBuf, usize>` of warning counts in `Wiring` and pass it to the panel with `index_changed` (or store counts in the index: `pub fn warnings(&self, path) -> usize`).
  5. Panel shows `⚠ n` on URL rows whose page file has `n > 0`.
- Tests: `test_message_and_column` (`"import { useState } from \"react\";\nexport default function P() {\n  const [a, b] = useState(1);\n}\n"` → one diagnostic line 3, column 17, message starts `useState only works in a Client Component`); `test_publish_sets_and_clears` (FakeFs project, publish one, read `lsp_store.diagnostic_summary`-style count = 1 for SERVER_ID; publish empty → 0; copy the read-back from `zenith_inspections/src/tests.rs:204` area); `test_client_file_has_none`.
- Commit: `feat(zenith_nextjs): warn about client hooks in server components`
- Reviewers: `code-reviewer`, `performance-engineer`.

### Chunk 28.4 — Quick fix: Add "use client"

- Files: NEW `crates/zenith_nextjs/src/use_client_fix.rs`; EDIT `zenith_nextjs.rs`, `setup.rs` (register on new editors).
- Steps:
  1. Copy `zenith_inspections/src/suppress.rs` structure (`SuppressProvider`, `impl editor::CodeActionProvider` `:197-222`, registration `editor.add_code_action_provider(Rc::new(UseClientProvider))` (`editor/src/code_actions.rs:579`, one argument) inside `cx.observe_new(|editor: &mut editor::Editor, _, _| ..)` filtered by `editor.mode().is_full() && editor.project().is_some()`, exactly as `zenith_inspections.rs:1240-1244`).
  2. `code_actions`: if the buffer has a diagnostic from `SERVER_ID` intersecting `range`, return one `CodeAction` titled `Add "use client" to {rel_path}`; `lsp_action` built the same way `suppress.rs` builds its `LspAction` (copy that function; change the title).
  3. `apply_code_action`: one edit inserting `"use client";\n\n` at offset 0 in a transaction (copy `suppress.rs`'s transaction code, `:150-194`).
- Tests: `test_fix_offered_only_with_the_diagnostic`; `test_fix_inserts_directive_at_top` (buffer text after apply starts with `"use client";\n\nimport`).
- Commit: `feat(zenith_nextjs): quick fix adds "use client"`
- Reviewers: `code-reviewer`.

### Chunk 28.5 — Route completion detail

- Depends on UI-27 27.6 (`StringCompletionSource::badge` / `detail`).
- Files: EDIT `crates/zenith_nextjs/src/setup.rs` (`RoutePaths` `:374-406`).
- Steps: `badge(value)` = `"PAGE"` when a Page route has that URL, else `"API"`; `detail(value)` = (kind word: `"catch-all"` for `*{`…`}`, `"optional catch-all"` for `?`, `"dynamic segment"` for `:`, else the route group in parens or empty; aside `Some(rel_path_of_page)`). Completion `new_text` stays the index URL; display uses `display_route` in the label only if `CodeLabel::filtered` keeps filtering on the typed prefix: label text = `format!("PAGE {}", display_route(v))` with filter text = the typed prefix part, so leave the label value as the raw URL when `display_route(v) != v` (filtering on `/shop/*{slug}` must still match `/shop/`).
- Tests: extend the existing completion test in `setup.rs` to read `label.text == "PAGE /about"` and documentation single line `"(marketing)"`.
- Commit: `feat(zenith_nextjs): route completions show kind and file`
- Reviewers: `code-reviewer`.

## 6. Upstream hooks

None. Edits: `crates/zenith_nextjs/**`, `assets/keymaps/zenith.json`. Total 0/5.

## 7. Visual acceptance

Against `29-nextjs.png`, on a Next.js 15 App Router project:
- [ ] Title "Next.js"; filter + ⌘F; ↻; chips "All N", "Pages N", "APIs N".
- [ ] Header "ROUTE · KIND · RUNS ON"; section captions 11 px caps muted.
- [ ] `/` row: LAYOUT, PAGE, SERVER (icon + text); `/cart`: PAGE, CLIENT; `/api/orders/:id`: GET, PATCH, DELETE, API.
- [ ] `/about (marketing)`; `/shop/*` and `/shop{/*}` spelled like the board.
- [ ] Pages Router, Server Actions (⚡ name, `file:line`), Layouts and boundaries sections.
- [ ] A server page calling `useState`: amber squiggle, hover card text, Problems entry, row "⚠ 1"; ⌘. offers `Add "use client"`; applying it clears the warning after save.
- [ ] Completion in `router.push("/sh`: "PAGE /shop/*" rows with "catch-all" and the file.
- [ ] Empty project: "No app/ or pages/ folder" with the two buttons; scanning: spinner + progress.
- Keyboard walk: ⌘⇧9; ⌘F; ↓ into tree (skips captions); ←/→ fold; ⏎ opens; Esc → editor. Palette: "zenith nextjs: rescan routes", "focus route filter".

## 8. Risks and pitfalls

- Reading every special file (not only handlers) multiplies I/O at index time: keep `FILES_PER_BATCH` and the bounded reader; the walk for server actions reads 512 bytes per script file first.
- `merge_lsp_diagnostics` with a made-up server id: use exactly `usize::MAX - 4`; a collision with another Zenith id would wipe that tool's diagnostics.
- Section rows inside `uniform_list` must keep 24 px like other rows.
- The keymap change (step 5 of 28.2) changes existing behaviour of ←/→: needs the owner's yes (§10 Q1) before merging.
- Do not change `calculate_route_path` output: route completion and its tests depend on it; the board spelling is display-only.

## 9. Builder prompt (paste-ready)

```
You are a Rust/GPUI implementer on Zenith, a fork of the Zed editor.
Repo: /Users/radiustheme/GithubRepos/zed. Start from branch develop; create branch ui/28-nextjs-tools.
Follow /private/tmp/claude-501/-Users-radiustheme-GithubRepos-zenith/a39798fb-dce7-41b3-a77c-6b4f64884a39/scratchpad/ui-plans/UI-28-nextjs-tools.md, chunk 28.1 only. Repeat for 28.2 to 28.5 in later sessions, one chunk per commit (28.5 needs UI-27 chunk 27.6 merged).
Prerequisite: crate zenith_ui (UI-00, UI-01) exists on develop for 28.2 on. If not, stop and report.
Fork rules:
- New code only in crates/zenith_* and assets/keymaps/zenith.json. No upstream file is touched.
- Nothing user-visible says "Zed".
- README.md must start with the "> [!IMPORTANT]" review line; add it if missing, never remove it.
- Colours from cx.theme() keys or zenith_ui::tokens as named in the plan; no hex literals.
- Files are read only with zenith_php_tools::read_regular and the plan's size caps.
- Conventional commits (feat(zenith_nextjs): ...).
Gate after the chunk (run unpiped, report each exit code):
  export CARGO_INCREMENTAL=0 DEVELOPER_DIR=/Applications/Xcode-27.2.0.app/Contents/Developer CARGO_TARGET_DIR=/Users/radiustheme/GithubRepos/zed/target
  df -h ~   (stop if less than 30 GiB free)
  cargo check -p zenith
  cargo nextest run -p zenith_nextjs
  cargo clippy -p zenith_nextjs --tests -- -D warnings
Stop and report instead of guessing when an API in the plan does not compile.
Never push. Never edit upstream files. Never delete, skip or weaken a test (update a literal only where the plan says the text changes).
Report: files changed, gate output with exit codes, screenshots needed (plan §7 items of this chunk).
```

## 10. Open questions for the owner

1. **←/→ in the Next.js panel** today cycle the filter; the board's tree uses them to fold. Move filter cycling to ⌘←/⌘→? Recommendation: yes.
2. **Server Actions placement**: panel section (built) or a bottom-island tab as drawn? Recommendation: panel section only.
3. **"used in N files" / "unused"** on server actions needs a project-wide reference search (text search per action). Build it? Recommendation: later, via the TypeScript language server's references, not our own scan.
4. **"Move the stateful part into a new Client Component"** quick fix is a refactoring. Drop it? Recommendation: drop; keep "Add "use client"".
5. **Error state "not valid TSX"**: our indexer does not parse TSX, so it cannot fail that way. Drop the card? Recommendation: drop.
6. **CLIENT badge fill**: kit `Tone::Info` (`s.info_background`) or the board's `--client-bg` (`T::CLIENT_BG`)? Recommendation: `Tone::Info` (one less special case); keep `CLIENT_BG` unused.
