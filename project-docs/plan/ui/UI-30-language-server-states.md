# UI-30 — PHP language server: status item, code lens, hover states

| | |
|---|---|
| Boards | v3 `g4-frameworks/31-language-server-states.html` |
| Feature plans | project-docs/plan/41-php-language-server.md (M3 lens done, M4 lens → Usages merged), project-docs/plan/42-phpantom-main-build.md |
| Depends on | UI-00 (Zenith Dark theme file, tokens), UI-01 (`Spinner`, `Progress`, `Badge`/`Tone`, `KeyCaps`, `FocusRingExt`), UI-05 chunk 5.1 (`ZenithStatusOrder`, `crates/zenith/src/status_order.rs`: this plan adds one entry), UI-26 chunk 26.5 (the `SemanticsProvider` wrapper pattern; both wrappers chain) |
| Tier | T1, with 30.3 T2 (it parses language-server text into the hover card and adds a wrapper that must forward 13 trait methods) |
| Size | M, 4 chunks, about 14 builder-hours |
| Upstream lines | 0 (1 more if §10 Q1 = yes: `global_lsp_settings.button` default) |
| Crates | `zenith_php_tools` (new `server_status.rs`, `php_hover.rs`), `zenith_look` (`hover_card.rs` footer), `zenith` umbrella (`status_order.rs` entry), `assets/themes/zenith/zenith.json` (UI-00 file, one key) |

Verified against `/Users/radiustheme/GithubRepos/zed`, branch `develop` @ `e18075c028`. Names: UI-00-01-NAMES.md; errata: ERRATA-UI-00-01.md (settings test init `let store = SettingsStore::test(cx); cx.set_global(store);`, ids before stateful methods, KeyUp after key presses on buttons, `gpui::FontWeight`, `aria_toggled(gpui::Toggled)`, `aria_numeric_value(f64)`).

## 1. Target (what the board shows)

- **Status item** (right side, first after the centre: `aria-label="PHP language server status"`, a button), five states:
  1. Starting: spinner + "PHPantom starting…".
  2. Indexing: spinner + "Indexing 18,420 / 29,611 files", a 90 px progress bar, "62%" (text twin so it is not colour alone).
  3. Ready: green check + "PHPantom 0.11.1" (quiet; click opens the menu).
  4. Error: tinted pill, alert icon, "PHPantom stopped · exit code 101", then "↻ Restart" (one click).
  5. Restarting: spinner + "Restarting PHPantom…", then back to Starting.
- **Item menu** (click): header "✓ PHPantom 0.11.1", sub "Ready · indexed in 2.1 s · 412 MB"; "↻ Restart language server" (selected first), "Show server log", "⚙ PHP language server settings…", "Stop server" (disabled while starting, hint "disabled while starting").
- **Code lens** above methods: "7 references", "3 references · 1 implementation", "0 references" (muted, not a link), "Loading references…" (spinner, while indexing). Link colour = accent; hover underline; keyboard focus ring; ⏎/click opens the references list, one reference jumps straight there.
- **Hover card**: header `⬡ App\Services\TaxCalculator` + "method" tag, signature, docblock, `@param/@return/@throws` rows, footer `app/Services/TaxCalculator.php:48` with "⌘B definition", "⌥F7 usages". Variants: "Resolving calculate …" skeleton; "No information yet — The language server is still indexing, so this symbol is not resolved. Hover again when indexing finishes."; signature only + "No documentation comment on this method."
- **Tab order**: editor → lens links (⇥ between, ⏎ activates) → status items.

Decoration: the code sample, title bar, tabs, breadcrumbs, other status items (UI-05).

## 2. Today (verified in code)

| Element | Status | Where | Gap |
|---|---|---|---|
| PHPantom as the PHP server | BUILT | `default.json:2644` `"language_servers": ["phpantom", …]`; binary path + config writer `zenith_php_tools/src/phpantom.rs` | none |
| Restart PHPantom | BUILT | `restart_phpantom(project, cx)` `zenith_php_tools/src/php_config.rs:412` (restarts for open PHP buffers) | none (already `pub`) |
| Server state sources | BUILT (upstream) | binary status events: `LspStoreEvent::LanguageServerUpdate { name, message: StatusUpdate(Binary(..)) }` `project/src/lsp_store.rs:15900-15935` (Starting / Stopped / `Failed { error }` with stderr, `:747-758`); running servers + progress: `project.language_server_statuses(cx)` `project/src/project.rs:4427` → `LanguageServerStatus { name, server_readable_version, server_version, pending_work: BTreeMap<_, LanguageServerProgress { title, message, percentage }> }` `lsp_store.rs:4779`, `:16822`; decode pattern `activity_indicator/src/activity_indicator.rs:124-170` | no Zenith item reads them |
| Generic LSP UI | BUILT (upstream) | `lsp_button` (left icon + menu with restart/stop and memory, `language_tools/src/lsp_button.rs:100-125, 363-370`); `activity_indicator` (left, prints "(62%)" progress text, `activity_indicator.rs:418`) | not the board's item; UI-05 Q4 turns the icon off when this lands |
| Status item | MISSING | — | the whole item, 5 states, menu |
| Crash after start ("exit code 101") | MISSING (upstream gap) | `lsp/src/lsp.rs` keeps the `Child` (`:141`) but no status is emitted when a running server exits; only a failed start gives `BinaryStatus::Failed` | §10 Q2: error state covers failed starts only |
| Memory | BUILT pattern | sysinfo descendant sum `lsp_button.rs:100-125`; `LanguageServer::process_id` `lsp/src/lsp.rs:1493`; `lsp_store.language_server_for_id` `lsp_store.rs:12107`; `sysinfo` is a workspace dep (`Cargo.toml:994`) | copy |
| Server log | BUILT | action `dev::OpenLanguageServerLogs` `language_tools/src/lsp_log_view.rs:140` | dispatch by name |
| PHP settings dialog | BUILT | `zenith_external_libraries::ConfigurePhpIncludePaths` opens `PhpModal` (`zenith_php_tools/src/php_modal.rs:21,39-47`) | reuse |
| Stop server | BUILT (upstream) | `project.stop_language_servers_for_buffers(buffers, HashSet::default(), cx)` `project/src/project.rs:4276` | wire |
| Code lens data + click → Usages | BUILT | server lenses; `zenith_show_locations` `editor/src/code_lens.rs:2246-2323` (M4) | none |
| Lens look | PARTIAL | `zenith_look/src/code_lens.rs`: UI font, "N reference(s)" → "N usage(s)", blame author after the lens | board says "references", no author, accent colour: §10 Q3; colour via theme key `editor.code_lens.foreground` (`settings_content/src/theme.rs:849`) |
| Lens keyboard focus (⇥ between lenses) | MISSING | lens divs have ids but no `tab_index`/focus (`code_lens.rs:693-747`); Tab in the editor indents | §10 Q4 (out of this plan) |
| "Loading references…" lens | MISSING | lenses come from the server; nothing is drawn until it answers | out (server-dependent) |
| Hover card | PARTIAL | Zenith card `editor/src/hover_popover/zenith_card.rs`, renderer `zenith_look/src/hover_card.rs:58-123` (diagnostic + server markdown) | footer key hints (30.4); "No information yet" + "No documentation comment" (30.3); header/`@param` table/footer path are server text (§10 Q5) |
| Hover "Resolving…" skeleton | MISSING | the card shows only when the hover task finishes (`hover_popover.rs:685`) | needs an upstream hover hook: out (§10 Q6) |

## 3. Decisions

- **D1. Item lives in `zenith_php_tools`** (owns PHPantom, `PHPANTOM_SERVER` = `"phpantom"` `php_config.rs:60`). Shown only when the project has a PHP worktree (same rule as `PhpStatus`, `zenith_php_tools.rs:822`) and the configured PHP server list starts with `phpantom`. Other servers: hidden (§10 Q7).
- **D2. One pure reducer** `ServerState::apply(event) -> ServerState` feeds the item, the menu and the hover wrapper; everything else reads it. No polling: state changes only on `LspStoreEvent`s; memory is read once when the menu opens.
- **D3. Error = failed start** (`BinaryStatus::Failed { error }`). Text: `"PHPantom stopped · " + exit_text(error)` where `exit_text` returns `"exit code N"` if the error holds `exit status: N`/`exit code N`, else the first line cut to 48 chars. Crash detection after a good start needs upstream: §10 Q2.
- **D4. Hover extras by wrapping `SemanticsProvider`** (as UI-26 D1). Only PHP buffers. The wrapper never changes server text; it only adds a plain block when (a) the server returns nothing while PHPantom indexes, or (b) the hover has a code block and no prose.
- **D5. Lens colour by theme key, not code.** `"editor.code_lens.foreground"` in Zenith Dark = the accent token (UI-00 §4.1). Upstream fades it 20 % (`code_lens.rs:677`) and turns it `text` on hover. Underline on hover and the muted "0 references" need an upstream edit: dropped (§10 Q4).

## 4. Design → code mapping

| Board element | Building block | Theme key / token | Size |
|---|---|---|---|
| Item (ready) | `ButtonLike::new("php-server-status")` + `Icon::new(IconName::Check).size(IconSize::XSmall).color(Color::Success)` + `Label::new("PHPantom 0.11.1").size(LabelSize::Small)`; `.tooltip(Tooltip::text("PHP language server"))`; `aria_label("PHP language server status")` | | `T::H_STATUS` |
| Starting / Restarting | `zenith_ui::Spinner::new()` + label | `Color::Muted` | |
| Indexing | `Spinner` + `Label` (`progress_text`) + `div().w(px(90.)).child(zenith_ui::Progress::new(pct as f32 / 100.).aria_label("Indexing"))` + `Label::new(format!("{pct}%"))` | `text_accent` bar | |
| Error | `h_flex().id(..).px(px(6.)).rounded(T::R_CTL).bg(cx.theme().status().error_background)` + `Icon::new(IconName::XCircle).color(Color::Error)` + `Label::new(text).weight(gpui::FontWeight::SEMIBOLD)` + `Button::new("php-server-restart", "Restart").icon(IconName::RotateCw).label_size(LabelSize::Small)` | `status.error_background` | |
| Menu | `PopoverMenu::new("php-server-menu").menu(..)` with `ContextMenu::build`: `.custom_row(header)` (icon + name 600 + muted sub line), `.entry("Restart language server", Some(Box::new(RestartPhpServer)), ..)`, `.entry("Show server log", ..)`, `.entry("PHP language server settings…", ..)`, Stop as `.item(ContextMenuEntry::new("Stop server").handler(..).disabled(starting))` (`ui/src/components/context_menu.rs:184,600`); the hint "disabled while starting" goes in the header sub line when disabled. `custom_row` is at `:743` | | |
| Hover "No information yet" | `project::Hover { contents: vec![HoverBlock { text, kind: HoverBlockKind::Markdown }], range: None, language: None }` (`project/src/project.rs:1001,937,943`) | | |
| Hover footer | `h_flex().gap_2().px_2().py_1().border_t_1()` + `KeyBinding::for_action_in(&editor::actions::GoToDefinition, &focus, cx)` + "definition", same for `zenith_search::ShowUsages` built with `cx.build_action("zenith_search::ShowUsages", None)` (`gpui/src/app.rs:2941`) + "usages" | `border_variant` | |
| Lens colour | theme JSON key `"editor.code_lens.foreground"` | accent | |

## 5. Build chunks

Branch `ui/30-ls-states` from `develop`. README `> [!IMPORTANT]` rule applies.

Gate (every chunk):
```
export CARGO_INCREMENTAL=0 DEVELOPER_DIR=/Applications/Xcode-27.2.0.app/Contents/Developer CARGO_TARGET_DIR=/Users/radiustheme/GithubRepos/zed/target
df -h ~        # stop if less than 30 GiB free
cargo check -p zenith
cargo nextest run -p zenith_php_tools
cargo clippy -p zenith_php_tools --tests -- -D warnings
```
30.4 adds `-p zenith_look -p zenith` to nextest and clippy.

### Chunk 30.1 — Server state model (pure) and project subscription

- Files: NEW `crates/zenith_php_tools/src/server_status.rs`; EDIT `zenith_php_tools.rs` (`mod server_status;`), `Cargo.toml` (add `proto.workspace = true`: not a dep today; `activity_indicator/Cargo.toml:29` has it).
- Steps:
  1. Pure model:
     ```rust
     #[derive(Clone, Debug, PartialEq)]
     pub(crate) enum ServerState {
         Hidden,
         Starting,
         Indexing { text: SharedString, percent: Option<u8> },
         Ready { version: Option<SharedString>, indexed_in: Option<Duration> },
         Failed { text: SharedString },
         Stopped,
         Restarting,
     }
     pub(crate) enum ServerEvent { Binary(BinaryStatus), Running { version: Option<SharedString> }, Progress(Vec<ProgressView>), Removed, RestartClicked }
     pub(crate) struct ProgressView { pub title: Option<String>, pub message: Option<String>, pub percentage: Option<usize> }
     impl ServerState { pub(crate) fn apply(&self, event: ServerEvent, now: Instant, indexing_since: &mut Option<Instant>) -> ServerState }
     pub(crate) fn progress_text(p: &ProgressView) -> SharedString   // "Indexing 18,420 / 29,611 files": title then message, joined by a space, max 60 chars, "Indexing…" when both empty
     pub(crate) fn exit_text(error: &str) -> SharedString          // D3
     ```
     Rules: `Binary(Starting | CheckingForUpdate | Downloading)` → `Starting` (from `Restarting` too). `Binary(Failed{error})` → `Failed`. `Binary(Stopped)` → `Stopped` unless current is `Restarting`. `Progress(non-empty)` → `Indexing` with the first entry that is not `is_disk_based_diagnostics_progress` (if all are, keep the current state); sets `indexing_since` if `None`. `Progress(empty)` / `Running` → `Ready { indexed_in: indexing_since.take().map(|t| now - t) }` (keep an earlier `indexed_in` when none). `RestartClicked` → `Restarting`. `Removed` → `Stopped`.
  2. Entity `PhpServerStatus { project: WeakEntity<Project>, state: ServerState, server_id: Option<LanguageServerId>, indexing_since: Option<Instant>, _sub: Subscription }`. `cx.subscribe(&project.read(cx).lsp_store(), ..)`: decode `LspStoreEvent::LanguageServerUpdate` with `name == "phpantom"` exactly as `activity_indicator.rs:124-170` (binary status) and, for `WorkStart`/`WorkProgress`/`WorkEnd` variants, rebuild `Progress(..)` from `project.language_server_statuses(cx)` for the server named `phpantom` (take its id into `server_id`, version from `server_readable_version.or(server_version)`). `LanguageServerAdded(id, name, _)` with that name → `Running`. `LanguageServerRemoved(id)` matching `server_id` → `Removed`. Emit `cx.notify()` on change.
  3. Global per project lookup for the hover wrapper: `pub(crate) fn is_indexing(project: &Entity<Project>, cx: &App) -> bool` (reads `language_server_statuses` directly: phpantom has non-empty `pending_work` excluding disk-based diagnostics). No global map needed.
- Tests (pure): `test_starting_then_ready` (Binary Starting → Running v"0.11.1" → `Ready { version: Some("0.11.1"), indexed_in: None }`); `test_indexing_then_ready_records_time` (Progress at t0 → Progress(empty) at t0+2.1 s → `indexed_in == Some(2.1 s)`); `test_failed_text` (`exit_text("server exited: exit status: 101\n-- stderr --\npanic")` → `"exit code 101"`; `exit_text("No such file or directory (os error 2)")` → that line); `test_restart_flow` (Failed → RestartClicked → `Restarting`; Binary Stopped keeps `Restarting`; Binary Starting → `Starting`); `test_progress_text` (`title "Indexing"`, `message "18,420 / 29,611 files"` → `"Indexing 18,420 / 29,611 files"`; 200-char message cut to 60 with `…`); `test_disk_based_progress_ignored`. A `#[gpui::test]` `test_subscription_reads_events` with `FakeLanguageServer` named `phpantom` (`language_registry.register_fake_lsp("PHP", FakeLspAdapter { name: "phpantom", ..Default::default() })`; copy the setup already in this crate: `rg -n 'register_fake_lsp' crates/zenith_php_tools/src/php_modal.rs`): start → state `Ready`; send `$/progress` begin with percentage 62 → `Indexing { percent: Some(62) }`.
- Commit: `feat(zenith_php_tools): PHPantom server state from language server events`
- Reviewers: `code-reviewer`.

### Chunk 30.2 — Status item with five states, Restart, order

- Files: EDIT `server_status.rs`, `zenith_php_tools.rs` (registration), `crates/zenith/src/status_order.rs` (UI-05), no keymap change (palette actions only).
- Steps:
  1. `impl Render for PhpServerStatus` per §4; `Hidden` renders `div()`. `impl StatusItemView` copied from `PhpStatus` (`zenith_php_tools.rs:930-942`).
  2. Actions `actions!(zenith_php_tools, [RestartPhpServer, StopPhpServer, ShowPhpServerMenu])` with doc comments. `RestartPhpServer`: `state.apply(RestartClicked)` then `php_config::restart_phpantom(&project, cx)` (`php_config.rs:412`). If no PHP buffer is open (`restart_phpantom` is a no-op then), do not enter `Restarting`; the menu sub line says "Open a PHP file to start the server".
  3. Register in the same `cx.observe_new(|workspace: &mut Workspace, ..|)` block as `PhpStatus` (`zenith_php_tools.rs:694-703`): `let server = cx.new(|cx| PhpServerStatus::new(project.clone(), cx)); workspace.status_bar().update(cx, |bar, cx| bar.add_right_item(server, window, cx));` (right items draw reversed; UI-05's order list fixes the place).
  4. UI-05 `status_order.rs`: put `TypeId::of::<zenith_php_tools::PhpServerStatus>()` first in `right` (UI-05 D2 says UI-30 adds it there); make the type `pub` and re-export it from the crate root.
  5. Error pill Restart button: `on_click` dispatches `RestartPhpServer`; `KeyUp`-safe (errata 3) since it is a kit/`Button`.
- Tests: `test_item_text_per_state` (render each state into a `VisualTestContext` and read labels via `debug_selector`s `"php-server-label"`, `"php-server-percent"`); `test_restart_button_sets_restarting` (focus the button, `simulate_keystrokes("space")` + `KeyUpEvent` per ERRATA 3 → `Restarting`); `test_hidden_without_php`.
- Commit: `feat(zenith_php_tools): PHPantom status bar item with starting, indexing, ready, error and restarting states`
- Reviewers: `code-reviewer`, `accessibility-engineer`.

### Chunk 30.3 — Item menu, memory, hover wrapper (T2)

- Files: EDIT `server_status.rs`; NEW `crates/zenith_php_tools/src/php_hover.rs`; EDIT `Cargo.toml` (`sysinfo.workspace = true`, `markdown.workspace = true` if escaping is needed).
- Steps:
  1. Menu (§4) on item click and on `ShowPhpServerMenu`. Header sub line: `"{Ready|Indexing|Starting|Stopped} · indexed in {s:.1} s · {mb} MB"` (each part only when known). Memory: on open, `cx.background_spawn` a sysinfo read of the server pid and its descendants (copy `lsp_button.rs:100-125`; pid from `lsp_store.read(cx).language_server_for_id(id)?.process_id()`, `lsp/src/lsp.rs:1493`); format MB with 0 decimals. Entries: Restart → `RestartPhpServer`; "Show server log" → `window.dispatch_action(cx.build_action("dev::OpenLanguageServerLogs", None)?, cx)`; "PHP language server settings…" → `zenith_external_libraries::ConfigurePhpIncludePaths`; "Stop server" → `StopPhpServer` (`project.stop_language_servers_for_buffers(php_buffers, HashSet::default(), cx)`, `project/src/project.rs:4276`), disabled in `Starting`/`Restarting`/`Stopped`, end hint "disabled while starting". Focus starts on Restart (board).
  2. `php_hover.rs`: `PhpHoverProvider { inner: Rc<dyn SemanticsProvider>, project: WeakEntity<Project> }`, installed by `cx.observe_new(|editor: &mut Editor, _, cx| ..)` only for `editor.mode().is_full()` (pattern UI-26 26.5 step 2; `editor.rs:3116,3319,3323`). Forward all 13 trait methods (`editor/src/editor.rs:12026-12118`), copy each signature exactly. `hover`: if the buffer's language name is not `"PHP"` → `self.inner.hover(..)`. Else capture `indexing = server_status::is_indexing(&project, cx)` now, then:
     ```rust
     let inner = self.inner.hover(buffer, position, cx);
     Some(cx.spawn(async move |_| {
         let mut hovers = match inner { Some(t) => t.await.unwrap_or_default(), None => Vec::new() };
         if hovers.iter().all(|h| h.contents.is_empty()) && indexing { return Some(vec![no_info_yet()]); }
         for h in &mut hovers { if code_only(&h.contents) { h.contents.push(no_docblock()); } }
         Some(hovers)
     }))
     ```
     Pure helpers with tests: `fn code_only(blocks: &[HoverBlock]) -> bool` (every block is `HoverBlockKind::Code{..}`, or `Markdown` whose text, after trimming, is a single fenced code block: starts with ```` ``` ```` and the only other fence is the final line); `fn no_info_yet() -> project::Hover` with text `"**No information yet**\n\nThe language server is still indexing, so this symbol is not resolved. Hover again when indexing finishes."`; `fn no_docblock()` = `HoverBlock { text: "No documentation comment.".into(), kind: HoverBlockKind::PlainText }` (generic wording: the kind "method" is not known reliably; §10 Q5).
     Chaining with UI-26's `HookHoverProvider`: both wrap whatever provider the editor has; whichever `init` runs later is outermost. Both forward every method, so order does not matter. Add a test that installs both (if UI-26 has landed) or two `PhpHoverProvider`s and checks the inner hover is returned once.
- Tests: `test_code_only` (```` "```php\npublic function a(): void\n```" ```` → true; with a docblock paragraph → false; `[]` → false); `test_hover_adds_no_info_while_indexing` (fake inner returns `Some(vec![])`, `indexing = true` → one hover with the text above); `test_hover_unchanged_when_ready`; `test_non_php_untouched`; `test_wrapper_forwards_definitions` (fake inner counts calls); `test_menu_stop_disabled_while_starting`; `test_memory_format` (`412_345_678` bytes → `"412 MB"`: decimal MB, `bytes / 1_000_000`, said in a doc comment).
- Commit: `feat(zenith_php_tools): language server menu and hover states while indexing`
- Reviewers: `code-reviewer`, `security-engineer` (hover text into markdown: only fixed strings are added, server text untouched), `accessibility-engineer` (menu).

### Chunk 30.4 — Hover footer hints and lens colour

- Files: EDIT `crates/zenith_look/src/hover_card.rs`, `assets/themes/zenith/zenith.json` (UI-00 file).
- Steps:
  1. `hover_card.rs` `render`: when `has_docs` and the editor upgrades, append a footer (§4): `KeyBinding::for_action_in(&editor::actions::GoToDefinition, &editor.read(cx).focus_handle(cx), cx)` + `Label::new("definition")`, and for `zenith_search::ShowUsages` via `cx.build_action("zenith_search::ShowUsages", None).ok()` (skip that half when it is `Err`: feature off). Both halves are clickable: `on_click` → `editor.update(cx, |e, cx| window.dispatch_action(action.boxed_clone(), cx))` after `hide_hover`. Ids `"hover-def"`, `"hover-usages"`; `.role(Role::Button)`, `.tab_index(0isize)`. The board's file path in the footer is out (§10 Q5).
  2. `zenith.json` Zenith Dark (and High Contrast): `"editor.code_lens.foreground": "<accent token hex as UI-00 §4.1 writes it>"`. If UI-00 has not landed, stop and report.
- Tests: `test_footer_shows_bindings` in `zenith_look/src/tests.rs` (card with docs → labels "definition" and "usages"); `test_no_footer_without_docs`; theme: `cargo nextest run -p theme_settings` must stay green (the key is parsed by `settings_content/src/theme.rs:849`).
- Commit: `feat(zenith_look): hover card footer with definition and usages keys; accent code lens`
- Reviewers: `code-reviewer`, `accessibility-engineer`.

## 6. Upstream hooks

None. (`zenith_look`, `zenith_php_tools`, `zenith` and `assets/themes/zenith/` are fork files. If §10 Q1 = yes: `assets/settings/default.json:2866` `"button": true` → `false` under `global_lsp_settings`, 1 line, coordinated with UI-05 Q4.)

## 7. Visual acceptance

On a Laravel app with PHPantom, compared with `31-language-server-states.png`:
- [ ] Open a PHP file: "PHPantom starting…" with spinner, then "Indexing … N%" with a bar and the percent as text, then "✓ PHPantom 0.11.1".
- [ ] Break the binary path (`lsp.phpantom.binary.path` to a missing file), restart: red pill "PHPantom stopped · …" with Restart; click Restart: "Restarting PHPantom…" then Starting.
- [ ] Click the item: menu with header, "Ready · indexed in N s · N MB", Restart focused, Show server log opens the LSP log, settings opens the PHP dialog, Stop disabled while starting.
- [ ] Code lenses in accent colour; click opens Usages (plan 41 M4).
- [ ] Hover a symbol during indexing: "No information yet" card. Hover a method without a docblock: signature + "No documentation comment.". Every docs card has the "⌘B definition · ⌥F7 usages" footer.
- Keyboard: Tab from the editor into the status bar reaches the item; Enter opens the menu; ↑↓ moves; Esc closes. Palette: "Restart Php Server", "Stop Php Server", "Show Php Server Menu".

## 8. Risks and pitfalls

- The `SemanticsProvider` wrapper must forward all 13 methods; a missed one silently breaks inlay hints, rename or highlights for PHP. Test each forward that has a fake.
- Event decoding copies upstream's proto status shape; an upstream sync that changes `update_language_server::Variant` breaks the build here (good: loud).
- PHPantom's progress text and hover markdown are not specified (plan 41 "UNKNOWN"). The item shows the server's text verbatim; the "code only" check must stay conservative (false when unsure).
- `restart_phpantom` does nothing without an open PHP buffer: the menu must say so rather than show "Restarting…" forever (30.2 step 2).
- sysinfo process scans are slow on big machines: only on menu open, in the background.

## 9. Builder prompt (paste-ready)

```
You are a Rust/GPUI implementer on Zenith, a fork of the Zed editor.
Repo: /Users/radiustheme/GithubRepos/zed. Start from branch develop; create branch ui/30-ls-states.
Follow /private/tmp/claude-501/-Users-radiustheme-GithubRepos-zenith/a39798fb-dce7-41b3-a77c-6b4f64884a39/scratchpad/ui-plans/UI-30-language-server-states.md, chunk 30.1 only. Later sessions: 30.2, 30.3, 30.4, one chunk per commit.
Prerequisites: zenith_ui (UI-00, UI-01) on develop; UI-05 chunk 5.1 before 30.2; UI-00 theme before 30.4. If missing, stop and report.
Fork rules:
- Code only in zenith_php_tools, zenith_look, zenith (status_order.rs) and the Zenith theme file. No upstream file edits.
- Nothing user-visible says "Zed".
- README.md must start with the "> [!IMPORTANT]" review line; add it if missing, never remove it.
- Colours from cx.theme() keys or zenith_ui::tokens; no hex literals in Rust.
- Never change language-server text; only add the fixed strings the plan gives.
- Conventional commits (feat(zenith_php_tools): ..., feat(zenith_look): ...).
Gate after the chunk (run unpiped, report each exit code):
  export CARGO_INCREMENTAL=0 DEVELOPER_DIR=/Applications/Xcode-27.2.0.app/Contents/Developer CARGO_TARGET_DIR=/Users/radiustheme/GithubRepos/zed/target
  df -h ~   (stop if less than 30 GiB free)
  cargo check -p zenith
  cargo nextest run -p zenith_php_tools   (30.4: add -p zenith_look -p zenith -p theme_settings)
  cargo clippy -p zenith_php_tools --tests -- -D warnings   (30.4: add -p zenith_look)
Stop and report instead of guessing when an API in the plan does not compile.
Never push. Never delete, skip or weaken a test.
Report: files changed, gate output with exit codes, screenshots needed (plan §7 items of this chunk).
```

## 10. Open questions for the owner

1. **Upstream LSP icon** (left status bar): turn `global_lsp_settings.button` off once this item ships (1 default line, = UI-05 Q4)? Recommendation: yes.
2. **Crash after start**: Zed reports only failed starts. Showing "stopped · exit code 101" for a server that dies later needs an upstream hook in `lsp_store.rs` (watch the child's exit). Accept failed-start-only for now? Recommendation: yes; revisit if PHPantom crashes in practice.
3. **Lens wording**: board says "7 references"; `zenith_look` turns it into "7 usages" plus the blame author (plan 44 #4, PhpStorm). Keep plan 44? Recommendation: keep plan 44; the board predates it.
4. **Lens keyboard focus** (⇥ between lenses, focus ring, underline on hover, muted "0 references"): needs edits in upstream `editor/src/code_lens.rs` render and a key context inside the editor. Defer? Recommendation: defer; keyboard users get the same list through `zenith_search::ShowUsages` (⌥F7) on the symbol.
5. **Structured hover** (FQN header + "method" tag, `@param` table, file:line footer): needs parsing PHPantom's markdown and a definition request per hover. Defer until PHPantom's hover format is recorded (plan 41 M0 open item)? Recommendation: defer.
6. **"Resolving…" skeleton**: needs a hook in `hover_popover.rs` (show a card before the task ends). Skip? Recommendation: skip.
7. **Other PHP servers** (Intelephense, Phpactor): show the same item with their name? Recommendation: PHPantom only now; the state model is server-agnostic, so adding a name list later is small.
8. **Stop server** is on the board but in no plan. Keep it? Recommendation: keep (one menu row; upstream API exists).
