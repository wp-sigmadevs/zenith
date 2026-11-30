# UI-49 — Extensions

| | |
|---|---|
| Boards | v3 `g10-editor-run/59-extensions.html` |
| Feature plan | project-docs/plan/16 (extension/LS-first) |
| Depends on | UI-00, UI-01 (`TextField::search`, `Segmented`, `ZTab`, `Badge`, `Count`, `ZButton`, `Progress`, `Skeleton`, `ZBanner`, `EmptyState`, `KeyCap`, `InlineMessage`); UI-18 not required (uses upstream `StatusToast`) |
| Tier | T2 (installs code that downloads and runs programs; fetches and renders untrusted README text from the network) |
| Size | L, 6 chunks, about 24 builder-hours |
| Upstream lines | 2 (root `Cargo.toml` for `zenith_extensions`) |
| Crates | NEW `zenith_extensions`; EDIT fork files `crates/settings_content/src/zenith.rs`, `crates/zenith/{Cargo.toml,src/zenith.rs}`, `assets/keymaps/zenith.json` |

Verified against `~/GithubRepos/zed` `develop` @ `e18075c028`. `c.` / `s.` / `T::` as in UI-00-01-NAMES.md.

## 1. Target (what the board shows)

1. **Extensions tab** (center item, tab "Extensions" with a cube icon). Three columns:
   - CATEGORIES sidebar 200 px (`border_r` `c.border_variant`, pad 10 0): caps header (`T::FS_CAPS`, `T::TRACK_CAPS`, `c.text_muted`), rows `T::H_ROW` with name left and count right (`c.text_muted`, tabular): All 142, Languages, Language servers, Themes, Snippets, WordPress, Laravel, Agents and MCP, Formatters. Selected row `c.element_selected`, `T::R_CTL`.
   - List column 560 px: search field 32 high with focus ring and ⌘F key cap; row of segmented tabs "Marketplace | Installed 9 | Updates 2" (Updates count as an amber/agent tag) and right "6 of 142" (`c.text_muted`). Rows min 68 px, pad 10 12, gap 12, radius `T::R_CARD`: 40 px letter avatar (radius `T::R_ISLAND`, bold `T::FS_TITLE`), name semibold `T::FS_BASE` + "Verified" tag + kind tag + version (`c.text_muted`), one-line description (ellipsis, `c.text_muted`), "Publisher · 48.2k installs" `T::FS_SMALL`; right: primary "Install" (84 wide) or a green "✓ Installed" tag. Selected row bg `c.element_selected`.
   - Detail pane (rest): header 48 px avatar, name `T::FS_HEAD`, Verified tag, "Larkspur Labs · 1.4.2 · GPL-3.0-or-later · 48.2k installs", primary "Install" right. Tabs Readme | Changelog | Permissions (underline). Readme (markdown) left; right column DETAILS (Version, Updated, Size, Platforms, Repository) and PERMISSIONS (Downloads a program …, Reads project files …, No network access declared "Declared by the extension, not enforced").
   - Status bar left: "9 extensions installed, 2 updates".
   - Keyboard legend: ⌘F search, ↑↓ move, ↵ install, esc cancel or close. Note: "Verified is a labelled badge with a check; install state is a word, never colour alone."
2. **Installed tab, updates available**: "Update all" button; rows "1.4.1 to 1.4.2" + changelog line + "Update" (secondary); up-to-date row with "Installed" tag; footer "↻ Auto-update on, checked 2 min ago".
3. **Install progress**: row "Installing, you can keep working." + "Cancel esc"; 4 px progress bar; step list (Fetched manifest ✓, Downloading wp-hooks-ls 0.9.1, 2.1 of 4.2 MB, Verify checksum, Install and start the language server); note "Extensions install in the background. Progress also shows in the status bar."
4. **Install failed**: "Not installed." + Retry (primary); red banner "Install failed: checksum mismatch" + body; "Show log", "Report a problem". **Offline**: amber banner "Could not reach downloads.example.com" / "Check your connection. Installed extensions keep working." + Retry.
5. **Trust prompt** (dialog "Install and run a program?"): program, source, SHA-256, runs as; warning "Zenith does not sandbox extension programs…"; radios "Trust this extension only" / "Trust every extension by Larkspur Labs"; "Do not install esc" (focused, safe) / "Install and trust ↵". Note "You can revoke trust in Settings, Extensions, Trusted publishers."
6. **Empty search**: search field with text and ×; cube icon; "No extensions match “blade formatterz”"; "Try a shorter name, or browse a category."; buttons Formatters, Languages, "Clear search esc".
7. **Loading marketplace**: amber row with spinner "Loading the marketplace…"; 3 skeleton rows.
8. **Uninstall with undo**: row returns to "Uninstalled." + Install; note "No confirmation dialog: Undo restores the extension and its settings for 30 s."; toast "Uninstalled WordPress Hooks. The language server was stopped." + "Undo ⌘Z".
9. **Permissions tab, installed**: capability rows, "✓ Trusted on 14 Nov 2026", "Revoke trust".

Board notes say marketplace, verified badge, permission declarations and trust scopes are design proposals; Larkspur Labs is fictional.

## 2. Today (verified in code)

| Element | Status | Where | Gap |
|---|---|---|---|
| Extensions page (search, All/Installed/Not installed, category filter, install, update, uninstall, version picker, dev extensions) | BUILT upstream | `crates/extensions_ui/src/extensions_ui.rs` `ExtensionsPage` `:392`, filters `:291-295`, render `:1474`, empty state `:989`; card `components/extension_card.rs` | look and layout differ from the board; upstream file, cannot restyle in place |
| Store API | BUILT upstream | `ExtensionStore` `crates/extension_host/src/extension_host.rs`: `fetch_extensions(search, provides, cx)` `:661`, `fetch_extensions_with_update_available` `:687`, `install_latest_extension` `:975`, `install_extension(id, version)` `:851`, `upgrade_extension` `:1009`, `uninstall_extension` `:1040`, `extension_status` `:571`, `installed_extensions` `:565`, `extension_manifest_for_id` `:597`, `check_for_updates` `:778`, `Event` `:207-213`, `ExtensionStatus` `:198-204` | reuse; fork already calls these in `crates/zenith_welcome/src/plugins.rs:97-120` |
| Marketplace data | PARTIAL | `cloud_api_types::ExtensionMetadata` `crates/cloud_api_types/src/extension.rs:67-73` (id, name, version, description, authors, repository, provides, published_at, download_count) | no readme, changelog, license, size, platforms, verified flag, capabilities |
| Categories | PARTIAL | `ExtensionProvides` `cloud_api_types/src/extension.rs:38-53` | WordPress, Laravel, Formatters are not provides values: keyword categories (§3 D3) |
| Updates list | PARTIAL | upstream auto-updates every installed extension (`check_for_updates` `:778`, per-id `auto_update_extensions` `crates/extension_host/src/extension_settings.rs:17`) | no Updates tab, no "checked N min ago" |
| Install progress | PARTIAL | only `ExtensionStatus::Installing / Upgrading` | step list and MB progress MISSING (not exposed); show indeterminate progress |
| Install failure | MISSING | install tasks `detach_and_log_err` (`:857-858`, `:1006-1007`); no failure event | detect Installing → NotInstalled without `ExtensionInstalled` (§3 D5); reason = "See the log" |
| Checksum verification | OUT | upstream does not check a published SHA-256 for downloads | board proposal; no data |
| Offline banner | PARTIAL | `ExtensionFetchState::Failed` in upstream page | restyle in our page |
| README / details | MISSING | none | fetch the repository README (§3 D4) |
| Permissions | PARTIAL | installed manifest `capabilities` `crates/extension/src/extension_manifest.rs:120`; types `crates/extension/src/capabilities.rs:14-20` (process:exec, download_file, npm:install); grants are GLOBAL `granted_extension_capabilities` (`assets/settings/default.json:2447-2451`, all `*`), checked in `crates/extension_host/src/capability_granter.rs:23-60` | list declared capabilities for installed extensions; per-extension trust is UPSTREAM-HEAVY |
| Trust prompt before a binary runs, trusted publishers, revoke trust | UPSTREAM-HEAVY | would need a consent hook inside `extension_host` `CapabilityGranter` (upstream, private module `extension_host.rs:1`) | OUT (Q1) |
| Verified badge | OUT | no data | Q2 |
| Uninstall undo | MISSING | `uninstall_extension` returns `Task<Result<()>>` | toast + reinstall same version |
| Toast host | BUILT upstream | `notifications::status_toast::StatusToast` `crates/notifications/src/status_toast.rs:20-71`; `Workspace::toggle_status_toast` `crates/workspace/src/workspace.rs:8988` | 10 s default (`toast_layer.rs:15`); use `auto_dismiss(false)` + own 30 s timer |
| Status bar summary | MISSING | `StatusBar::add_left_item` `status_bar.rs:355` | new item |

## 3. Decisions

- **D1. New fork page, same entry points.** New crate `zenith_extensions` with center `Item` `ExtensionsView`. It takes over `zed_actions::Extensions` (`crates/zed_actions/src/lib.rs:103-113`; used by title bar `title_bar.rs:1426`, app menu `app_menus.rs:101`, `cmd-shift-x` `default-macos.json:780`, fork welcome `zenith_welcome/src/plugins.rs:9`) with a **capture-phase** listener: `workspace.register_action_renderer(|div, _, _, cx| div.capture_action(cx.listener(|workspace, action: &zed_actions::Extensions, window, cx| { cx.stop_propagation(); open(workspace, action, window, cx) })))` (`workspace.rs:8923-8929`, `div.rs:459`). Capture runs before upstream's bubble handler (`crates/gpui/src/window.rs:7178-7199` before `:7200`), so zero upstream edits. Kill switch `zenith.extensions.enabled` (default true): when false the listener calls `cx.propagate()` and the upstream page opens. Rejected: editing `extensions_ui` (upstream, 1667 lines), a second action and hiding the first (menus and title bar still dispatch the upstream one).
- **D2. Data model.** `Catalog` = remote `Vec<ExtensionMetadata>` from ONE `fetch_extensions(None, None, cx)` per page open (refresh button + Retry), plus `installed_extensions()`. Search, category and tab filter run locally on that list (fuzzy on name, id, description; `fuzzy::match_strings` style is not needed: case-insensitive substring, ranked name-prefix first). Counts in the sidebar and "N of M" come from the same list. Installed tab works offline. shortcut: one full fetch, upgrade to server-side paging if the registry grows past ~5 000 entries.
- **D3. Categories.** All; Languages (`Languages` or `Grammars`); Language servers (`LanguageServers`); Themes (`Themes` or `IconThemes`); Snippets (`Snippets`); Debuggers (`DebugAdapters`; board has none, added because PHP Xdebug lives there); Agents and MCP (`ContextServers` or `AgentServers`); WordPress, Laravel, Formatters = keyword categories: id/name/description contains (case-insensitive) `wordpress|wp-|woocommerce`, `laravel|blade|livewire`, `format|prettier|lint|fixer|pint`. Keywords are a const table in `category.rs`.
- **D4. Readme.** Only when the detail pane shows an extension whose repository is `https://github.com/<owner>/<repo>` (strict parse: 2 path segments of `[A-Za-z0-9_.-]`, optional `.git` suffix stripped). Fetch `https://raw.githubusercontent.com/<owner>/<repo>/HEAD/README.md` with `cx.http_client().get(url, AsyncBody::empty(), true)` (`crates/gpui/src/app.rs:2242`, `crates/http_client/src/http_client.rs:127-132`), 10 s timeout, read at most 256 KiB, non-UTF-8 → error. Cache per (id, version) in memory. Render with `markdown::Markdown::new(text, None, None, cx)` (`crates/markdown/src/markdown.rs:666`) + `MarkdownElement::new(entity, style)` (`:1871`). Images are not loaded: before rendering, replace every `![` with `[` (turns images into links, no tracking pixels). Links open only for `http`/`https` schemes. Setting `zenith.extensions.fetch_readme` (default true; Q3). Rejected: a server-side readme (registry has none).
- **D5. Install failure** is inferred: `InstallTracker` records ids seen `Installing`/`Upgrading`; when the status leaves that state without an `Event::ExtensionInstalled(id)` since it began, the id is `Failed { at }`. UI: red `ZBanner` "Install failed" + "Something went wrong while installing. Details are in the log." + Retry (`install_latest_extension`) + "Show log" (`zed::OpenLog`, `crates/workspace/src/workspace.rs:11080-11088`). "Report a problem" opens the extension repository's `/issues` page when it is on GitHub, else hidden. No checksum wording.
- **D6. Permissions tab** (installed only): one row per `manifest.capabilities` entry: `ProcessExec` → "Runs a program" + `command args…`; `DownloadFile` → "Downloads files" + `host/path`; `NpmInstallPackage` → "Installs an npm package" + package (fields `crates/extension/src/capabilities/*.rs`). Each row adds "Allowed by your settings" or "Blocked by your settings" from `ExtensionSettings::get_global(cx).granted_capabilities` (`extension_settings.rs:20`) using the public `allows` methods (`process_exec_capability.rs:15`, `download_file_capability.rs:13`, `npm_install_package_capability.rs:11`). Not installed: "Permissions are listed after install. The registry does not publish them." Footer text: "Zenith does not sandbox extension programs. They can read the files you can read." Trust/revoke buttons OUT (Q1).
- **D7. Install progress:** `Progress::indeterminate` + "Installing, you can keep working." No Cancel (the store cannot cancel). Step list OUT.
- **D8. Uninstall undo:** uninstall at once; `StatusToast` "Uninstalled {name}." + action "Undo" → `install_extension(id, old_version)`; `auto_dismiss(false)` and a 30 s timer that emits `DismissEvent` on the toast. Undo reinstalls (needs network); settings are never touched by uninstall, so nothing else to restore. Keymap `cmd-z` → `zenith_extensions::UndoUninstall` in context `ZenithExtensions` only.
- **D9. Not built:** Changelog tab, license, size, platforms, verified badge, trust prompt, trusted publishers, cancel install, MB progress (registry or upstream data missing). Version picker and dev extensions stay reachable: header ghost buttons "Install dev extension…" (`cx.build_action("zed::InstallDevExtension", None)`, `extensions_ui.rs:54`) and a row context menu "Open classic extensions page" (dispatches `zed_actions::Extensions` with the kill switch bypass flag set for one dispatch).
- **D10. Kit:** no new component. Letter avatar is local (`avatar.rs`, 40 px, colour `cx.theme().players().color_for_participant(hash(id) % 8).cursor` `crates/theme/src/styles/players.rs:147`).

## 4. Design → code mapping

| Board element | GPUI building block | Theme key | Size |
|---|---|---|---|
| Page | `impl Item for ExtensionsView` (`crates/workspace/src/item.rs:171-214`), tab text "Extensions", icon `IconName::Blocks`; `h_flex()` 3 columns | `c.background` | |
| Sidebar | `v_flex().w(px(200.)).border_r_1().border_color(c.border_variant).py(px(10.))`; header `Label` caps `T::FS_CAPS`; rows `h_flex().id(..).h(T::H_ROW).px(px(8.)).mx(px(6.)).rounded(T::R_CTL)` + `Count`-style right label | selected `c.element_selected` | 200 |
| Search | `cx.new(|cx| TextField::search(window, cx, "Search extensions"))` + `KeyCap::new("⌘F")` suffix | UI-01 `.inp` | h 32 |
| Tabs | `zenith_ui::Segmented::new("ext-tabs", "Extension lists", ["Marketplace", "Installed", "Updates"], ix)` with counts in the labels ("Installed 9"); Updates count `Badge::new(n, Tone::Agent)` | | 22 |
| Result count | `Label::new(format!("{shown} of {total}")).color(Color::Muted).size(LabelSize::Small)` | | |
| Row | `h_flex().id(("ext-row", ix)).min_h(px(68.)).px(px(12.)).py(px(10.)).gap(px(12.)).rounded(T::R_CARD)` in `uniform_list` (`gpui::uniform_list`, like upstream `extensions_ui.rs:728-742`) | selected `c.element_selected`, hover `c.element_hover` | 68 |
| Kind tag | `Badge::new("Language server", Tone::Neutral)` | | `T::H_PILL` |
| Install button | `ZButton::primary(("install", ix), "Install")` w 84; installed `Badge::new("Installed", Tone::Ok)` with check icon; update `ZButton::secondary(.., "Update")` | | `T::H_BTN` |
| Detail header | avatar 48, `Label` `T::FS_HEAD` semibold, meta line `c.text_muted`, `ZButton::primary("detail-install", "Install").large()` | | |
| Detail tabs | `h_flex().role(Role::TabList)` of `ZTab::new(..)` "Readme", "Permissions" | | `T::H_TAB` |
| Readme | `MarkdownElement` in a scrollable `div().id("readme").overflow_y_scroll()` | | |
| Details column | `v_flex().w(px(270.)).border_l_1()` rows `h_flex().justify_between()` label `c.text_muted` / value | | 270 |
| Banners | `ZBanner::new(Tone::Error, ..)`, `ZBanner::new(Tone::Warn, ..)` with `.title()` `.action()` | | |
| Loading | `ZBanner::new(Tone::Warn, "Loading the marketplace…")` + 3 × (`Skeleton::new(.., px(40.), px(40.))` + 2 text skeletons) | | |
| Empty | `EmptyState::new(IconName::Blocks, format!("No extensions match “{q}”")).description("Try a shorter name, or browse a category.")` + 3 `ZButton::secondary` | | |
| Toast | `StatusToast::new(text, cx, |t, _| t.icon(Icon::new(IconName::Trash)).auto_dismiss(false).action("Undo", ..))` | | |

## 5. Build chunks

Gate preamble (exact):
```
export CARGO_INCREMENTAL=0 DEVELOPER_DIR=/Applications/Xcode-27.2.0.app/Contents/Developer CARGO_TARGET_DIR=/Users/radiustheme/GithubRepos/zed/target
df -h ~        # stop if less than 30 GiB free
cargo check -p zenith
cargo nextest run -p zenith_extensions
cargo clippy -p zenith_extensions --tests -- -D warnings
```
README.md keeps the `> [!IMPORTANT]` review line. ERRATA-UI-00-01.md patterns apply: `let store = SettingsStore::test(cx); cx.set_global(store);`; `.id(..)` before `.role/.aria_label/.on_click/.tooltip` (`crates/gpui/src/elements/div.rs:1353`); key tests also send the key-up (`crates/zenith_deploy/src/dialog.rs:4357-4359`); `aria_toggled` takes `gpui::Toggled`; `FontWeight` from `gpui`.

### Chunk 49.1 — crate, catalog model, takeover of the Extensions action

- Goal: `zed::Extensions` opens an empty `ExtensionsView` tab; the catalog model filters and counts.
- Files: NEW `crates/zenith_extensions/{Cargo.toml,src/zenith_extensions.rs,src/catalog.rs,src/category.rs,src/view.rs}`; EDIT root `Cargo.toml` (2 lines), `crates/zenith/{Cargo.toml,src/zenith.rs}`, `crates/settings_content/src/zenith.rs`.
- Steps:
  1. `script/new-crate zenith_extensions`; deps `anyhow`, `cloud_api_types`, `collections`, `extension`, `extension_host`, `futures`, `gpui`, `http_client`, `markdown`, `menu`, `notifications`, `settings`, `theme`, `ui`, `util`, `workspace`, `zed_actions`, `zenith_ui`. Root `Cargo.toml`: after `    "crates/zenith_deploy",` insert `    "crates/zenith_extensions",`; after `zenith_deploy = { path = "crates/zenith_deploy" }` insert `zenith_extensions = { path = "crates/zenith_extensions" }`. Umbrella feature `extensions` (default on) + `zenith_extensions::init(cx)`; it must run after `extensions_ui::init` (`crates/zed/src/main.rs:791`) only for readability; capture order does not depend on it.
  2. Settings (fork file `settings_content/src/zenith.rs`, pattern of existing nested structs): `pub extensions: Option<ZenithExtensionsSettingsContent>` with `enabled: Option<bool>`, `fetch_readme: Option<bool>`; Rust side `ExtensionsPageSettings { enabled: bool /* true */, fetch_readme: bool /* true */ }` (`impl Settings`, pattern `crates/zenith_laravel/src/setup.rs:66-79`).
  3. `catalog.rs`:
     ```rust
     pub struct Entry { pub id: Arc<str>, pub name: String, pub description: String, pub authors: Vec<String>,
         pub repository: Option<String>, pub version: Arc<str>, pub provides: BTreeSet<ExtensionProvides>,
         pub downloads: Option<u64>, pub published: Option<DateTime<Utc>>,
         pub installed: Option<Arc<str>> /* installed version */, pub update: Option<Arc<str>>, pub dev: bool }
     pub enum Tab { Marketplace, Installed, Updates }
     pub fn merge(remote: &[ExtensionMetadata], installed: &BTreeMap<Arc<str>, ExtensionIndexEntry>, updates: &[ExtensionMetadata]) -> Vec<Entry>;
     pub fn filter<'a>(entries: &'a [Entry], tab: Tab, category: Category, query: &str) -> Vec<&'a Entry>;
     pub fn counts(entries: &[Entry]) -> BTreeMap<Category, usize>;
     pub fn installs_label(n: u64) -> String; // 48_213 → "48.2k installs", 950 → "950 installs", 1_200_000 → "1.2M installs"
     ```
     Installed-only extensions (dev or not in the registry) come from the manifest (`ExtensionIndexEntry` `extension_host.rs:284-287`; `ExtensionManifest::provides()` `extension_manifest.rs:131`). Ranking: name starts with query, then name contains, then id/description contains; ties by downloads desc.
  4. `category.rs`: `enum Category { All, Languages, LanguageServers, Themes, Snippets, Debuggers, AgentsAndMcp, WordPress, Laravel, Formatters }` + `fn matches(&Entry) -> bool` per D3 + `fn label()`.
  5. `zenith_extensions.rs::init`: `cx.observe_new(|workspace: &mut Workspace, _, _| { workspace.register_action_renderer(..capture as D1..); })`. `open(workspace, action, window, cx)`: reuse an existing `ExtensionsView` in the active pane (`workspace.active_pane().read(cx).items().find_map(|i| i.downcast::<ExtensionsView>())`, same as upstream `extensions_ui.rs:136-170`), else `workspace.add_item_to_active_pane(Box::new(view), None, true, window, cx)` (`workspace.rs:5166`). `action.category_filter` maps to `Category`, `action.id` selects that extension.
  6. `view.rs`: `ExtensionsView { workspace, store: Entity<ExtensionStore>, entries: Vec<Entry>, fetch: FetchState { Loading, Ready, Failed(SharedString) }, tab, category, query_field: Entity<TextField>, selected: Option<Arc<str>>, list: UniformListScrollHandle, focus_handle, _subs }`; on new: `store.fetch_extensions(None, None, cx)` and `fetch_extensions_with_update_available(cx)` in `cx.spawn`; `cx.subscribe(&store, ..)` on `Event::ExtensionsUpdated | ExtensionInstalled | ExtensionUninstalled` → re-merge. Render a placeholder text in this chunk.
- Tests: `installs_label_values` (literal values above); `filter_wordpress_keyword` (entry "WP Hooks" desc "wordpress hooks" → in WordPress, not Laravel); `filter_query_ranking` (query "bla": "Blade" before "Tablar"); `merge_marks_installed_and_update`; `capture_opens_zenith_page` (dispatch `zed_actions::Extensions::default()` in a `#[gpui::test]` workspace (fixture `crates/zenith_problems/src/zenith_problems.rs:863-905`); assert active item downcasts to `ExtensionsView`); `disabled_falls_back` (settings `enabled: false` → no `ExtensionsView` opened). The test workspace needs `extension_host` test init; if building a real `ExtensionStore` is too heavy, test `open` with an injected `Option<Entity<ExtensionStore>> = None` path that shows "Extensions are not available" and still opens the view.
- Commit: `feat(zenith_extensions): extensions page model and action takeover`

### Chunk 49.2 — list column and actions

- Goal: §1.1 list column with working Install / Update / Uninstall.
- Files: NEW `src/list.rs`, `src/avatar.rs`; EDIT `src/view.rs`, `assets/keymaps/zenith.json`.
- Steps:
  1. Search row: `TextField::search` subscribed (`ErasedEditorEvent::BufferEdited`, `crates/ui_input/src/ui_input.rs:29-43`) → `query` → refilter (no network). ⌘F `KeyCap` suffix.
  2. Tabs row + "N of M" per §4. Installed count = installed entries; Updates count = entries with `update`.
  3. Rows in `uniform_list("ext-list", n, ..)`; row content per §1.1 (verified tag never drawn: D9). Kind tag = first of provides in order LanguageServers, Languages, Themes, Snippets, DebugAdapters, ContextServers, IconThemes. Publisher line = `authors.first()` without the `<email>` part, else "Unknown publisher".
  4. Buttons by `store.read(cx).extension_status(id)` (`extension_host.rs:571`): NotInstalled → "Install" (`install_latest_extension`); Installing/Upgrading → disabled "Installing…"; Installed(v) with update → "Update" (`upgrade_extension(id, new, cx).detach_and_log_err(cx)`); Installed → `Badge::new("Installed", Tone::Ok)`; Removing → disabled "Removing…". Each button `.aria_label(format!("Install {name}"))` (pattern `zenith_welcome/src/plugins.rs:100`).
  5. Row right-click `ContextMenu`: "Uninstall" (installed, not dev), "Copy extension ID", "Open repository" (http(s) only, `cx.open_url`), "Open classic extensions page".
  6. Actions `actions!(zenith_extensions, [FocusSearch, InstallSelected, UndoUninstall, Refresh])`; key context `ZenithExtensions`; `zenith.json` block `{ "context": "ZenithExtensions", "bindings": { "cmd-f": "zenith_extensions::FocusSearch", "cmd-z": "zenith_extensions::UndoUninstall" } }` and `{ "context": "ZenithExtensions && !Editor", "bindings": { "up": "menu::SelectPrevious", "down": "menu::SelectNext", "enter": "zenith_extensions::InstallSelected", "escape": "menu::Cancel" } }` (escape clears search, then moves focus to the pane).
- Tests: `install_button_states` (pure fn `row_action(status, update) -> RowAction` table with all 5 statuses); `arrow_moves_selection` (key test with key-up per errata); `uninstall_menu_hidden_for_dev`.
- Commit: `feat(zenith_extensions): marketplace list with install and update`
- Reviewers: accessibility-engineer.

### Chunk 49.3 — sidebar, empty, loading and offline states

- Goal: §1.1 sidebar, §1.6, §1.7, offline banner of §1.4.
- Files: NEW `src/sidebar.rs`, `src/states.rs`; EDIT `src/view.rs`.
- Steps:
  1. Sidebar rows from `Category` with counts from `catalog::counts`; click/Enter selects; `role(Role::List)`, rows `role(Role::ListItem)` + `aria_selected`.
  2. Loading: `FetchState::Loading` and Marketplace tab → banner + 3 skeleton rows (Installed tab shows installed list at once).
  3. Failed: `ZBanner::new(Tone::Warn, "Check your connection. Installed extensions keep working.").title("Could not reach the extension registry").action(ZButton::secondary("retry", "Retry"))` → refetch. No host name (the registry host is upstream's).
  4. Empty: query non-empty and no rows → `EmptyState` + buttons "Formatters", "Languages" (set category, clear query) and "Clear search" with `KeyCap::new("esc")`.
- Tests: `empty_state_text` (literal `No extensions match “blade formatterz”`); `failed_fetch_shows_banner` (inject `FetchState::Failed`); `counts_in_sidebar`.
- Commit: `feat(zenith_extensions): categories, empty, loading and offline states`

### Chunk 49.4 — detail pane, readme and permissions

- Goal: §1.1 detail pane and §1.9 (without trust).
- Files: NEW `src/detail.rs`, `src/readme.rs`, `src/permissions.rs`; EDIT `src/view.rs`.
- Steps:
  1. Header per §4; meta line `{publisher} · {version} · {installs}`.
  2. Tabs Readme / Permissions (`ZTab`, `role(Role::TabList)`, ←/→ switch).
  3. `readme.rs`: `pub fn raw_readme_url(repository: &str) -> Option<String>` (D4 strict parse); `pub async fn fetch(http: Arc<dyn HttpClient>, url: String) -> Result<String>`: status must be 200, read with `futures::AsyncReadExt::take(256 * 1024)`, `String::from_utf8`; timeout 10 s via `futures::select_biased!` with `cx.background_executor().timer`. `pub fn neutralize_images(md: &str) -> String` (D4). States: loading `Skeleton` lines, error `InlineMessage::new(Tone::Neutral, "No README available.")`, setting off "README loading is off in settings." Fallback text = registry description.
  4. Details column: Version, Updated (`published_at` as "12 Nov 2026"), Installs, Repository (link, http(s) only), Authors. Hide rows with no data.
  5. `permissions.rs`: D6 rows; pure `fn describe(cap: &ExtensionCapability, granted: &[ExtensionCapability]) -> (title, detail, allowed: bool)`.
- Tests: `raw_url_strict` (`https://github.com/a/b` ok → `https://raw.githubusercontent.com/a/b/HEAD/README.md`; `https://github.com/a/b.git` ok; `https://github.com/a/b/tree/x`, `http://github.com/a/b`, `https://evil.com/a/b`, `https://github.com/a/../b` → None); `neutralize_images` (`"![x](http://t/p.png)"` → `"[x](http://t/p.png)"`); `readme_cap` (FakeHttpClient returning 300 KiB → `Err`); `describe_exec_blocked` (granted `[]` → allowed false; granted default `*` → true).
- Commit: `feat(zenith_extensions): detail pane with readme and permissions`
- Reviewers: security-engineer (network fetch, untrusted markdown, URL parsing).

### Chunk 49.5 — updates, progress, failure, undo, status item

- Goal: §1.2, §1.3 (indeterminate), §1.4 failure, §1.8, status bar summary.
- Files: NEW `src/tracker.rs`, `src/status_item.rs`; EDIT `src/view.rs`, `src/list.rs`.
- Steps:
  1. Updates tab: rows "{installed} to {new}" + "Update"; "Update all" (secondary, top right) loops `upgrade_extension` for each; footer `↻ Auto-update on, checked {n} min ago` (`ExtensionSettings::get_global(cx).should_auto_update(id)` `extension_settings.rs:32`; "Auto-update off" when false for all); last-check time = our last `fetch_extensions_with_update_available`.
  2. `tracker.rs` `InstallTracker` (D5): `fn on_status(&mut self, id, ExtensionStatus, now)`, `fn on_installed(&mut self, id)`, `fn failed(&self, id) -> bool`, `fn clear(&mut self, id)`. Fed from `cx.observe(&store, ..)` and the event subscription.
  3. Installing row/detail: `Progress::indeterminate(("ext-progress", ix), "Installing")` + "Installing, you can keep working.". Failure: §3 D5 banner in the detail pane, row label "Not installed." + "Retry".
  4. Uninstall: `store.update(cx, |s, cx| s.uninstall_extension(id.clone(), cx))`; remember `(id, version, name)`; `workspace.toggle_status_toast(StatusToast::new(format!("Uninstalled {name}."), cx, |t, _| t.icon(..).auto_dismiss(false).action("Undo", move |_, cx| reinstall(..))), cx)` (`workspace.rs:8988`); 30 s timer → `toast.update(cx, |_, cx| cx.emit(DismissEvent))`; `UndoUninstall` action does the same reinstall within 30 s, else no-op.
  5. `status_item.rs`: left status item "{n} extensions installed" + ", {u} updates" when u > 0 (u from the last update fetch made by the page; no fetch of its own); click dispatches `zed_actions::Extensions { category_filter: None, id: None }`; while any install runs: `Spinner` + "Installing {name}…".
- Tests: `tracker_detects_failure` (Installing → NotInstalled → failed true); `tracker_success` (Installing → installed event → Installed → failed false); `upgrade_failure` (Upgrading → Installed(old) without event → failed); `undo_window` (`cx.executor().advance_clock(Duration::from_secs(31))` → UndoUninstall does nothing); `status_label` (`"9 extensions installed, 2 updates"`, `"1 extension installed"`).
- Commit: `feat(zenith_extensions): updates, install progress and failure, uninstall undo`

### Chunk 49.6 — keyboard and screen reader pass

- Goal: board keyboard legend works; roles and labels.
- Files: EDIT `src/*.rs`.
- Steps: Tab order search → tabs → list → detail (Install, tabs, content) → sidebar is reachable with Shift-Tab from search; list `role(Role::List)`, rows `role(Role::ListItem)` + `aria_label("{name}, {kind}, version {v}, {state}")` where state is "installed", "update available", "not installed"; install state always has a word (board note); focus ring `FocusRingExt` on rows and buttons; Enter on a row installs (not-installed) or opens detail (installed).
- Tests: `row_label_has_state_word`; `tab_order` (Tab from search reaches Marketplace tab, then first row).
- Commit: `feat(zenith_extensions): keyboard and screen reader support`
- Reviewers: accessibility-engineer.

## 6. Upstream hooks

| File | Anchor line | Inserted line(s) | Why it cannot live in a zenith crate |
|---|---|---|---|
| `Cargo.toml` | `    "crates/zenith_deploy",` | `    "crates/zenith_extensions",` | explicit `members` |
| `Cargo.toml` | `zenith_deploy = { path = "crates/zenith_deploy" }` | `zenith_extensions = { path = "crates/zenith_extensions" }` | `[workspace.dependencies]` |

No edits to `extensions_ui`, `extension_host`, `title_bar` or menus: the capture listener (D1) reroutes every existing entry point.

## 7. Visual acceptance

- [ ] ⇧⌘X, the title-bar menu item and the app menu all open the Zenith Extensions tab; with `"zenith": { "extensions": { "enabled": false } }` they open the classic page.
- [ ] Three columns: 200 px categories with counts, 560 px list, detail pane; selected category and row tinted.
- [ ] Rows 68 px: 40 px letter avatar, name, kind tag, version, one-line description, "Publisher · 48.2k installs", Install button or "✓ Installed" tag.
- [ ] Typing filters at once; "6 of 142" updates; ⌘F focuses search; ↑↓ move; ↵ installs; esc clears.
- [ ] Install shows "Installing, you can keep working." with a moving bar; status bar shows "Installing …"; on success the row shows "Installed".
- [ ] A failed install (turn the network off mid-install) shows the red banner, Retry and Show log.
- [ ] Network off on open: amber "Could not reach the extension registry" banner, Installed tab still works.
- [ ] Detail: README of a GitHub-hosted extension renders, images appear as links; Permissions tab lists declared capabilities of an installed extension with Allowed/Blocked.
- [ ] Updates tab lists updates with "Update" and "Update all"; footer shows auto-update state and last check.
- [ ] Uninstall shows a toast with Undo for 30 s; Undo (or ⌘Z in the page) reinstalls the same version.
- [ ] Nothing user-visible says "Zed".

## 8. Risks and pitfalls

- R1. **Capture listener scope:** `capture_action` on the workspace root div catches the action only when dispatched inside that window's workspace focus path; `zed_actions::Extensions` from the app menu with no window (`main.rs:1517`) still reaches upstream. Acceptable; note it.
- R2. **Untrusted markdown:** README text is attacker-controlled. Cap size, no images, http(s) links only, no HTML rendering (check `MarkdownElement` ignores raw HTML; if it renders it, strip `<` tags first). Security review required.
- R3. **Privacy:** README fetch tells GitHub which extension you view. Default on, setting to turn off (Q3).
- R4. **Big lists:** filter on every keystroke over ~1 000 entries is cheap, but do it in `cx.background_spawn` if the list exceeds 5 000 (performance-engineer check; plan 18 budget 4 ms).
- R5. **Failure inference** can misfire if upstream adds intermediate statuses; the pure tracker tests pin today's sequence; re-check after upstream syncs (`extension_host.rs:198-204`).
- R6. **Undo needs network**; if offline the reinstall fails and the failure banner appears. Say so in the toast? No: keep the board text; the banner explains.
- R7. **Item persistence:** do not implement `SerializableItem` (upstream page is not restored either); a restored session shows no Extensions tab.

## 9. Builder prompt (paste-ready)

```
You are a Rust/GPUI implementer on Zenith, a fork of the Zed editor.
Repo: /Users/radiustheme/GithubRepos/zed. Start from `develop`; create `ui/49-extensions`.
Follow UI-49-extensions.md (in the ui-plans folder you were given), chunk 49.1 only.
Rules:
- New code in crates/zenith_extensions (GPL-3.0-or-later). Upstream: only the 2 root Cargo.toml lines in §6. Fork files: settings_content/src/zenith.rs, crates/zenith/*, assets/keymaps/zenith.json.
- Never edit extensions_ui, extension_host, title_bar or app menus; the capture listener reroutes zed::Extensions.
- README fetch: strict GitHub URL parse, 256 KiB cap, 10 s timeout, images neutralized, http(s) links only.
- Use only APIs the plan cites with file:line; if one does not compile, stop and report.
- Nothing user-visible says "Zed" (no registry host name either). README.md keeps its `> [!IMPORTANT]` line.
- Never push, never delete, skip or weaken tests.
Gates (unpiped, report exit codes):
  export CARGO_INCREMENTAL=0 DEVELOPER_DIR=/Applications/Xcode-27.2.0.app/Contents/Developer CARGO_TARGET_DIR=/Users/radiustheme/GithubRepos/zed/target
  df -h ~   (stop if under 30 GiB free)
  cargo check -p zenith
  cargo nextest run -p zenith_extensions
  cargo clippy -p zenith_extensions --tests -- -D warnings
Commit with the chunk's message. Report: files changed, gates with exit codes, tests added, what you could not do, screenshots the owner must take.
Repeat for chunk 49.N (N = 2..6), one chunk per session.
```

## 10. Open questions for the owner

1. Trust prompt before an extension runs a downloaded program, trusted publishers, revoke trust: today grants are global and allow everything (`default.json:2447-2451`). A real prompt needs an upstream hook in `extension_host` (several lines) or an upstream PR. Recommendation: OUT of v1; show declared permissions only; revisit with an upstream PR.
2. "Verified" badge: no registry data. Options: drop it, or keep a Zenith allowlist of publishers. Recommendation: drop.
3. README fetch from GitHub on by default (privacy)? Recommendation: on, with the setting to turn it off.
4. Categories WordPress / Laravel / Formatters are keyword matches and may include false hits. OK? Recommendation: yes; tune the keyword table later.
5. Changelog tab, license, size, platforms, cancel install, step progress: no data upstream. Drop from v1? Recommendation: drop; Changelog could later read `CHANGELOG.md` the same way as the README.
6. Keep the classic page reachable (setting + context menu item)? Recommendation: yes until the Zenith page has run one release.
