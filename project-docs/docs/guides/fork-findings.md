# Fork engineering findings

Facts learned while building Zenith in the fork (`wp-sigmadevs/zed`). Moved verbatim from `CLAUDE.md` §Findings on 2026-11-18; add new findings here under the matching heading, not in `CLAUDE.md`.

## Build, bundle and disk

- Release builds: `script/bundle-mac -i` (dev channel → `Zenith Dev.app`); `-d` debug. Unsigned → ad-hoc codesign, universal links off. `-i` exits 1 *after* "Installed application bundle" (upstream script then mv-s the moved app for the DMG); app is fine (seen again 2026-11-22: the dmg `mv` fails, app installed). Build regenerates `assets/licenses.md` (stays clean).
- Timings (home, first run): `cargo check -p zed` 11m 13s; bundle zed binaries 11m 10s + remote_server 7m 49s. Plan 17 targets these.
- Disk/time (work machine, 2026-11-16): `target/` reached 73–80 GiB; `cargo clean` freed 80.1 GiB. Full release bundle from clean 115m 11s; full `./script/clippy` after it 8m 45s; incremental bundle after small UI edits ≈ 51m (35m + 16m). Never `cargo clean`/delete `target/` while a build or clippy runs: it killed clippy (`os error 2`).
- Disk (work machine, 2026-11-17): `cargo test -p zed` ≈ +18 GiB; `target/debug/incremental` grows to ≈ 26 GiB (`rm -r` is safe when nothing builds); `./script/clippy` builds the release profile. After big test runs `cargo clean -p <crates>`. Keep ≥ 30 GiB free.
- Disk (home, 2026-11-16): target/ grew 93 → ~120 GiB from one session of per-crate `cargo test` + clippy + one release bundle; disk hit 0 mid-run (ENOSPC breaks Bash/Edit entirely). `cargo clean` freed 135.8 GiB. Check `df -h ~` before test/bundle runs; keep ≥ 30 GiB.
- Per-crate gates are cheap after a warm build: `cargo check` 8 crates ≈ 52 s; `cargo test -p project --test integration <filter>` ≈ 1 min; incremental release bundle 12 min.
- Release bundle can fail on `webrtc-sys` build: it downloads `webrtc-mac-arm64-release.zip` (255 MB) from GitHub releases with no retry; on a flaky line it times out (2026-11-17 home). Fix: `curl -L -C - …` until complete, `unzip -t`, unzip, then `LK_CUSTOM_WEBRTC=<dir>/mac-arm64-release ./script/bundle-mac -i` (`webrtc-sys/build/src/lib.rs` `custom_dir()` skips the download).
- Release bundle 2026-11-18 (work machine, after Rust-file changes in ~10 crates): 39 → 25 GiB free while compiling; `project` alone compiled > 53 min in release; not finished when the session ended (owner shut down).
- `metal` not found (work machine, 2026-11-22): `xcode-select` points at CommandLineTools, so the bundle fails with `unable to find utility "metal"`. Run with `DEVELOPER_DIR=/Applications/Xcode-27.2.0.app/Contents/Developer`. Install the Metal Toolchain with `xcodebuild -downloadComponent MetalToolchain -buildVersion 27B47`; the plain command fails fetching the catalog for 27B52.
- Test runs: `CARGO_INCREMENTAL=0` keeps `target/debug` from growing past the disk budget (2026-11-22).
- Disk (home, 2026-11-18/19): one session of per-crate tests on editor/zed/workspace took `target/` to 98 GiB (debug 72, incremental 10–38). `cargo clean --profile dev` freed 74.8 GiB and `--profile release` (clippy) 7.2 GiB; keeping `target/aarch64-apple-darwin` (19 GiB) keeps the next bundle incremental.

## Rebrand and branding

- Rebrand choke points: `crates/paths/src/paths.rs` APP_NAME (+ assert in zed main.rs that APP_NAME_LOWERCASE == bin name), `release_channel` display_name/app_id, `client.rs` ZED_URL_SCHEME + open_listener literals, `install_cli_binary.rs` CLI path, auto-update off via build env `ZED_UPDATE_EXPLANATION`, crash upload off when `ZED_MINIDUMP_ENDPOINT` unset, telemetry defaults in `assets/settings/default.json`. Keychain creds keyed by server URL (keep `zed.dev`).
- Fork's own `CLAUDE.md` hard rule: any source edit ⇒ prepend `> [!IMPORTANT]` + review line to README.md; only the human removes it.
- Rebrand keep-as-"Zed" list (services, User-Agent, MCP/DAP client names, fonts/icons/themes, base keymap "Zed", internal `zed:///` mention + `zed://schemas/` URIs, Windows-only names): HANDOFF.md §2b. Logo = contents of `assets/images/zed_logo.svg` + `zed_x_copilot.svg` (no code hook).
- No-Zed-branding rule (owner, 2026-11-16): nothing user-visible says "Zed". Cheapest levers: `command_palette::humanize_action_name` shows `zed::` as `zenith:` (display only; ids stay `zed::` so keymaps work; also feeds which-key); `title_bar.show_sign_in` default false; own copies in `zenith_welcome` instead of upstream edits. Still Zed-pointing: "zenith: get merch", "zenith: open docs" (zed.dev).

## `.zenith` project dir

- `.zenith` project dir (fork `823272e9d0`): choke point `crates/paths/src/paths.rs` (`local_settings_folder_name` = `.zenith`; `legacy_*` = `.zed`; `is_local_settings_folder_name`). Settings for both folders share one key (parent dir) in `SettingsStore`, so `project_settings.rs::load_merged_local_settings` loads both and merges (`util::merge_json_value_into`, `.zenith` wins). Tasks/debug key by the folder itself ⇒ both listed. Other touch points: worktree always-scan, `agent/src/tools/tool_permissions.rs::is_local_settings_component` (security: both folders prompt), task_inventory `.vscode` hiding, debugger new_process_modal, json_schema_store, security/alert modal text. ~10 upstream files; expect merge conflicts there.

## Upstream files, settings and keymap

- Zenith keymap: `assets/keymaps/zenith.json` loads after the base keymap (`zed.rs` `load_default_keymap`, `settings::ZENITH_KEYMAP_PATH`), so it wins over JetBrains bindings. Loading `.unwrap()`s: every action named there must be linked into the app, and a test that loads it must link the action's crate (`KeymapFile::load_asset` fails on unknown actions). `"secondary-…"` = cmd on macOS, ctrl elsewhere. Don't edit upstream default keymaps.
- Optional actions without a crate dependency: `cx.build_action("debugger::Start", None).ok()`.
- Changing `assets/settings/default.json` breaks upstream tests that assume the old default; pin the old value inside those tests (done for project_panel `test_focus_follows_mouse_into_blank_area`, git_ui `test_history_tab_pane_navigation_focuses_rendered_panel`). Run the touched crates' tests after any default change.
- Upstream file edits that can't be one line: append a block at end of file (e.g. `command_palette.rs` shared-history fns): modified upstream lines conflict on sync, an appended block rarely does.
- An action shown by an upstream menu but handled in a zenith crate lives in `zed_actions` (appended `pub mod zenith_inspections`), so the upstream crate needs no dependency on ours.
- Zenith reads `~/.config/zenith/settings.json`, not Zed's `~/.config/zed/settings.json`; a setting the owner has in Zed (e.g. `project_panel.folder_indicator: "both"`) is missing in Zenith unless it is a Zenith default or copied over (2026-11-18).
- Every keymap loaded in `zed.rs` `load_default_keymap` must go through `filter_disabled_ai_bindings`, or `test_disable_ai_filters_keybindings` fails once it binds an AI action.
- Changing editor defaults broke upstream editor tests: indent-guide colouring (`setup_indent_guides_editor`) and the 1.8 line height (`code_lens::test_code_lens_resolve_only_visible`); both now pin the old values. Two `zed` tests already failed before that (zenith action namespaces, project panel docked left) and were updated (2026-11-18).
- Zenith chrome switches: `workspace::IslandsActive` (set by `zenith_rails`) gates the tab accent line, root location, picker 🔍/`esc` field, Go to Line dialog; `workspace::dock::RailsActive` gates the tool-window headers. Upstream crates key off these instead of depending on zenith crates.

- Work machine 2026-11-19 (plan 17, details `plan/build-log.md`): release bundle after `settings_content` + `editor` edits 162 m 14 s; after a `zenith_*`-only change 47 m 09 s. `crates/settings` RustEmbeds `assets/settings/*` and `assets/keymaps/*`, so editing `default.json` or `zenith.json` recompiles `settings` and ~everything above it in release (~2.5 h); `workspace`, `editor`, `ui`, `project*`, `theme` edits cost the same. Themes (`assets/themes`) go through the `assets` crate (`editor`, `zed`, `zenith_look`, …).
- sccache via `~/GithubRepos/.cargo/config.toml` (`rustc-wrapper`); caches third-party crates only. Its server idles out after 600 s mid-build: start it with `SCCACHE_IDLE_TIMEOUT=0 sccache --start-server`. Never put that in Cargo `[env]`: any `[env]`/profile/rustflags change invalidates every crate (cost one forced full rebuild).
- Stopping a bundle mid-crate leaves that crate dirty; the next run recompiles it fully.

## GPUI UI

- `ui::Button::full_width()` centers its label; for left-aligned nav drop it and let the column stretch.
- New `IconName` variant needs `assets/icons/<snake>.svg`; `icons` tests fail on a missing or dangling svg.
- Title bar (plan 34): upstream holds sections in `ArrayVec<_, 5>` (`crates/title_bar/src/title_bar.rs` ~257); a 6th push panics `CapacityError` when the onboarding banner shows. Add Zenith UI as ONE section (`zenith_title_bar::middle`).
- Picker: `render_header` draws only when there are matches, below the query editor. For chrome above the search box wrap the picker and build it with `.embedded()`; the wrapper is the `ModalView`.
- gpui keymap precedence (`crates/gpui/src/keymap.rs` ~216): deepest matching context first, then later-loaded binding. `"SearchEverywhere > Editor"` in `zenith.json` beats the picker's `tab: menu::SelectNext` and `editor::Tab`; a user keymap still overrides.
- `workspace::StatusItemView` needs `hide_setting` (return `None` when there is no setting). Status items read live state at render time instead of caching it, so settings changes show without a subscription.

- Never read an entity that is mid-update: `cx.entity().read(cx)` inside `observe_new` (startup panic, `zenith_todo` `1e536b0b39`), or calling `panel.icon()` / `enabled()` inside a `Workspace` action; the terminal panel's `icon` reads the workspace (every Search Everywhere shortcut quit the app, `792dfb4795`). Pass the value in, or `window.defer`. Test with a real workspace + a panel that reads it.
- Release panics don't reach `Zenith.log` and leave no crash report; the app exits. Run `"/Applications/Zenith Dev.app/Contents/MacOS/zed"` directly with stderr to a file and `RUST_BACKTRACE=1` to see the panic.
- Upstream `IconButton` sizes are fixed (`ButtonSize` 32/28/22/18/16 px); a 30 px rail button needs a custom element.

## Testing

- gpui tests: `cx.update_global::<T, _>` needs `use gpui::BorrowAppContext as _`.
- Welcome screen (plan 32): `workspace::welcome::WelcomeOverride` global (fn ptr → `Option<AnyView>`) replaces upstream page; `zenith::show_onboarding_view` swaps onboarding in `main.rs`/`open_listener.rs`. Tests need `editor::init`, `LoadThemes::All(Box::new(assets::Assets))`, `Client` + `Fs` globals, and `AppState::test` *before* re-init (it resets themes). Never `read` the Workspace inside its own update; read `fs` in the spawned task.
- Flaky upstream test: `agent_ui` `test_migrate_thread_remote_connections_backfills_from_workspace_db` failed once under parallel load, passed 5 reruns. Suspect the shared test KVP DB; not ours.
- Zed's buffer loading drops NUL bytes, so a test with NUL bytes in text cannot exercise "binary" paths (2026-11-22, plan 23 binary checkpoints).
- Agent sensitive-path tests (`edit_file_tool.rs` `expect_authorization().await`) **hang forever** instead of failing when the prompt doesn't fire; kill after a few minutes, a hang = fail.
- Fake LSP workspace symbols in a crate test: `language_registry.register_fake_lsp(..)` + `open_local_buffer_with_lsp` + `set_request_handler::<lsp::WorkspaceSymbolRequest,_,_>`; `LanguageConfig.matcher` needs `.into()` (Arc). Dev-deps: `language`/`lsp` test-support, `futures`.
- `zenith_title_bar` tests need `workspace` test-support in dev-deps (they failed to build on HEAD before `9bdf1df19b`: `RemoteConnectionOptions::Mock` non-exhaustive).
- Zed does not scan inside git-ignored folders (`vendor/`), so a FakeFs test with an ignored folder can't tell `include_ignored` true from false; use an ignored *file* in a scanned folder (`*.cache.php`).
- Crates depending on `project_panel` need `remote_connection` with `test-support` in dev-deps (`RemoteConnectionOptions::Mock` non-exhaustive, E0004).
- `SecurityModal::new` (and anything building `ui_input::InputField`) panics in `workspace` tests: the erased editor factory is set only when `editor` initialises. Test the logic as a free function instead (`security_modal.rs` `has_legacy_settings`).
- Dev/test builds read `assets/` from the checkout at runtime (`util::fs_embed!`), so swapping `default.json` changes test behaviour without a rebuild: handy to check whether a failure predates a defaults change.
- A crate used only as a dev-dependency (e.g. `menu` in `zenith_search`) compiles in tests and clippy but breaks the app build once non-test code uses it. Run `cargo check -p zenith` after every new `use` (2026-11-19, fixed `3ee50bf86b`).
- gpui tests: a view holding an `Editor` only by `WeakEntity` sees it dropped after the closure that made it; keep the editor in a root view (`zenith_look` indent test). `element.layout_as_root` outside a draw panics. `cx.set_global(SettingsStore::test(cx))` is a double borrow: bind the store first. `IconButton` has no `debug_selector`; wrap it in a `div`.
- A sabotage edit that stops the crate compiling proves nothing (2026-11-19: `let _ = (ix, line)` broke type inference). Check the sabotaged run prints `test result: FAILED`, not a compile error.

- `zenith_search`'s keymap test loads the real `zenith.json`; every action it binds must be registered in that test binary. Bindings to sibling crates (e.g. `zenith_todo::ToggleFocus`) need a stub `actions!` in the test module. Run `zenith_search` tests after any `zenith.json` edit.

## Search Everywhere (plan 34)

- Search Everywhere (`zenith_search`, plan 34 step 4): sources return results (`search_files/symbols/actions`), `update_matches` assembles per tab; All = classes, files, other symbols, actions (8 each) and publishes local results before the language server answers. Workspace symbols reuse `project_symbols`'s approach (server filter → fuzzy on `label.filter_text()` → shift positions by `filter_range.start`, in-project first).
- Picker replaces (drops) the previous `update_matches` task synchronously, so a timer at the *start* of the delegate's task is a debounce (symbols: 100 ms). gpui tests: `cx.simulate_input("word")` is one query change; type per key with `run_until_parked()` between, then `cx.executor().advance_clock(..)`.

## Inspections (plan 21)

- Diagnostics without a language server (`zenith_inspections`, plan 21): push through `LspStore::merge_lsp_diagnostics` with an `lsp::PublishDiagnosticsParams` under a reserved `LanguageServerId` (phpcs `usize::MAX-1`, phpstan `usize::MAX-2`), `DiagnosticSourceKind::Other`, `disk_based_sources` = the tool name, `version: None`. Safe with no registered server (adapter lookup falls back; `ensure!(is_local)` first). An empty list clears that id's entries for the file. **Trap:** `update_diagnostic_entries` is `#[cfg(feature = "test-support")]`; tests and `./script/clippy` (dev-deps enable test-support) pass while the app build fails. Check new non-test code with `cargo check -p zenith` (found 2026-11-18; fixed in `9efcff7fff`).
- PHPCS (WPCS 3.4.1): plain `--standard=PSR12` reports the same columns as `--tab-width=4` (col 7 vs 4 with `0`); `--tab-width=0` also changes which sniffs fire, so map columns back instead. PHP deprecation notices and PHPStan's "Note: Using configuration file" precede the JSON on stdout; PHPStan top-level `errors` can sit beside real `files` findings.

- New since branch (plan 21): `GIT_HARDENING` flags do not cover `filter.<name>.clean` / `process`; `worktree_trusted` in `base_branch` is the only guard, so every git call must start there. PHPStan `ignore.unmatched` messages are dropped (stale baseline entries). Details: `plan/21-project-inspections.md` "As built".

## PHP tooling and Zed extensions

- PHP symbol kinds (checked 2026-11-17 via workspace/symbol): Intelephense 1.18.5 trait = Module(2); PHPantom 0.11.1 trait = Class(5), names namespaced (`App\ZenTrait`); Intelephense + PHPantom: class 5, interface 11, enum 10, function 12. Phpactor 2026.10.07.0: class/interface/trait/enum all Class(5), namespaced, plus PHP stub symbols (zend_*) in results. Phpactor phar at `~/.local/bin/phpactor` (runs on PHP 8.5). Zed's PHP extension installs both under `~/Library/Application Support/Zed/extensions/work/php/`.
- Zed PHP extension: Phpactor is the default LS; Intelephense alternate; licence via `~/intelephense/licence.txt` or `lsp.intelephense.initialization_options.licenceKey`. Xdebug debug adapter built into the PHP extension.
- Zed extensions exist: `laravel-official` (Official Laravel LSP; plan 25 builds on it), `laravel` (community), `http` (.http highlighting only), `twig`, `codebook`, `harper`. No PHPStan/WordPress extension.
- Intelephense `stubs` setting replaces defaults; templates list defaults + `wordpress`.
- phpcbf exit codes: 0 none, 1 fixed, 2 fixed+remaining, 3 error (wrapper treats ≤2 as success).

- PHP servers: since `de9214e025` the fork default is PHPantom (`["phpantom","!intelephense","!phpactor","!phptools","..."]`) with `code_lens` "on" (global only; unverified in the app, plan 41). Before that the defaults turned off `phptools`/`phpantom`/`phpactor`, but a user `languages.PHP.language_servers` ending in `"..."` turns them back on. PHPantom 0.11.1 flags every WordPress function as `Function 'x' not found`; phpactor 2026.10.07.0 dies (`Class "Amp\Failure" not found`). LSP `workspace/configuration` returns `lsp.<server>.settings.<section>`, so Intelephense stubs go under `settings.intelephense.stubs`.

## Look and mockups

- Look sources live outside this repo: `~/GithubProjects/archipelago` (Driftwood theme + Archipelago Icons = Atom Material, MIT) and `~/GithubProjects/zed-config` (owner's default profile). Islands geometry (rounded, gapped docks) can't be a Zed theme: it needs `workspace` dock rendering (plan 14 risk). Zed icon themes match exact names/suffixes only (`blade.php`, `test.ts` ok; `*Test.php`, `*Controller.php` impossible).
- Mockup checks: headless Chrome (`--headless=new --screenshot` / `--dump-dom`) has a 500 px minimum window; click-test by injecting a script that clicks, then `--dump-dom` and grep PASS/FAIL. Repo mockups are full HTML docs; artifact copies omit doctype/head (the Artifact tool adds them).
- `ui::Icon::from_path`: a path starting `icons/` is an embedded asset drawn as a single-colour mask; any other path is an external image in full colour. Colour icon themes must load from files on disk (`zenith_look` writes the bundled theme to the data dir). Archipelago Icons is not in Zed's extension registry, so `auto_install_extensions` can't fetch it (2026-11-18).

- Mockup → code: `mockups/claude-design/*.dc.html` hold exact inline CSS. Flatten one to an indented `tag [style]` tree with Python `html.parser` to read sizes/colours (Main board: window 1568×930 r12, title 42 px, rails 40 px / 30 px buttons r7, islands gap 5 r10 border `#1e1f22`, tabs 36, breadcrumbs 28 / 12 px, editor 13.5 px / 24 px lines, status 26 / 12 px). Driftwood already matches most board colours.

## Other

- Plinth (`~/GithubRepos/plinth`, Next.js + Prisma + better-auth multi-tenant CMS) fits the Zenith website (`zenith.plinthsites.com`), not accounts: users are CMS editors, no blob/licence/registry (plan 33).

## Defaults, keys and rails (2026-11-19, home)

- A changed default breaks upstream tests that assumed the old one; pin the old value in each (done: `show_pinned_tabs_in_separate_row` → three `pane` tests call `set_pinned_tabs_separate_row(cx, false)`; `terminal.dock` → right needed no pins in `terminal_view`).
- Key precedence: Zed's `alt-cmd-left/right` and `cmd-shift-f` sit in the `Pane` context; a binding in `Workspace` loses to them. Put Zenith overrides in a `"context": "Pane"` block of `zenith.json` and prove it in `zenith_search` `test_jetbrains_keys_win_in_every_context` (resolve against Zed-only and merged keymaps).
- Rails: `PanelButtons` (vertical) buttons are draggable (`DraggedPanelButton`); `zenith_rails::drop_zone` docks the panel on drop (left top = Left, left foot = Bottom, right rail = Right). Right-click already offers Dock Left/Right/Bottom.
- Tool-window header and ⋮ menu live in `workspace/src/dock.rs` (`zenith_panel_menu`, `zenith_project_panel_menu`); settings writes use `settings::update_settings_file(<dyn fs::Fs>::global(cx), ...)`, current values read from `cx.global::<SettingsStore>().merged_settings()`.
- Row tints in `project_panel` (`zenith_row_tint`): green for test paths, brown for ignored; only when `RailsActive`.
- `zenith_splash`: shown from `zenith::show_splash` right after `release_channel::init`; closes via `observe_new::<Workspace>` after ≥ 1.5 s, hard stop 20 s.
- Bundle times on the home machine with sccache: 15–20 min even after `workspace`/`settings` edits.


## Editor look and features (2026-11-19)

- Code lens exists upstream (`settings_content/src/editor.rs:575-583`, `editor/src/code_lens.rs`, `default.json:467` was `"off"`; now `:471` `"on"`, see below). The default PHP language server is PHPantom (was Intelephense from `29ab1ddb12` to `de9214e025`; "Phpactor" here was stale), with inlay hints off by default (key names UNVERIFIED). Intelephense inlay hints (1.15.0) and code lens (1.12.0) are Premium only. The zed-config `language_servers` PHP setting is Zed-only, so Zenith runs Phpactor.
- Fold placeholder `⋯` is drawn at `editor.rs:2049` / `fold_map.rs:572` (`display_map.rs:3733` is a test). The fold chevron already shows on folded, cursor and hover rows (`fold.rs:57`). A chip restyle = 1 call site + an appended helper behind `RailsActive`.
- Inlay hint style is tunable only through theme `hint` / `hint.background` (`editor.rs:588-598`). Rounded UI-font chips would need `display_map`/element changes: rejected as high risk (upstream-PR candidate).
- Italic property: Driftwood `property` is already italic (`archipelago.json:1007-1010`). `@property` is also used by css/yaml/json/rust, so "no effect elsewhere" is impossible theme-only. PHP `property_element` capture vs `@variable` precedence is UNVERIFIED.
- The user's Zenith settings live in `~/.config/zenith/settings.json`. Until 2026-11-22 it and `~/.config/zed/settings.json` were symlinks to the same zed-config dotfile (same for `keymap.json`); now Zenith's point at `zed-config/config/zenith-settings.json` / `zenith-keymap.json`. Behavior-menu clicks do write there.
- Find in Files popup seeds the query from the selection, or the word at the caret (`zenith_search`).
- The Zenith Dev credentials provider writes plaintext JSON (`zed_credentials_provider.rs:46-60,130-147`). Use `cx.read/write/delete_credentials` for secrets (plans 15, 37).


## Local history and inspections (2026-11-20)

- `FakeFs` panics on non-UTF-8 roots, and APFS refuses non-UTF-8 file names, so a non-UTF-8 path test cannot run on either.
- UNCONFIRMED (security-engineer, 6/10): the single-file / invisible-worktree tool-trust path in `zenith_inspections` may run tools from `<parent>/vendor/bin`.
- UNCONFIRMED (7/10): upstream Zed git hardening does not cover `filter.<d>.clean` / `process`. `zenith_inspections` relies on the trust gate alone (`since_branch.rs` module doc).
- `"tab": null` does not unbind a global `menu::SelectNext`: keymap ranking is by context depth. Bind focus actions (`FocusNextControl` / `FocusPreviousControl`) in the view's own context instead (`zenith.json`, `LocalHistoryList || LocalHistoryView`).
- Under `cfg(test)` the text group interval is 0, so edits do not coalesce into one undo step. Call `set_group_interval` in tests that count undo steps.
- A test binary that loads `zenith.json` with `.expect` needs stub actions for actions defined in other crates, or it panics on the unknown name.
- `cargo sweep --maxsize 40000` reclaims the shared `target/`.

- Upstream-hook exceptions accepted by owner (beyond plan 02's 5 lines): `project_panel.rs` (9 hook lines + 475-line module), `picker` 12 lines, `ui/tab.rs` ~12 lines, External Libraries rework ~10 lines (+1 line for the section menu). Hover card lives in `zenith_card`; Find in Files may clip below ~620px window height.

- PHPantom pinned build (plan 42, M0 done 2026-11-22, work machine): `PHPantom-dev/phpantom_lsp` @ `b759b41da61efc31c66e823245cc0118ef5f87bb`, built with Rust 1.98.1 (`--locked --ignore-rust-version`; `main` wants 1.99). Installed at `~/.local/share/zenith/tools/phpantom/b759b41da6/phpantom_lsp`, symlink `current`; SHA-256 `2a5765bc0a7da37dfe46a13109611df06c9e2a6585c37001a99e4593073714d4` (checked with `shasum -a 256`). An earlier build of the same commit on the other machine hashed `1ee2899f…e23ff` (builds are not reproducible across machines). The hash is a record only: Zenith runs whatever `current` points to without checking it. Security review 0.11.1..`b759b41`: no new network, process-spawn or file-write sites. Stdio test: `add_action` resolved into WordPress `wp-includes/plugin.php:441`. Do not run `phpantom_lsp update`. `[stubs]` write dropped (cross-project poisoning); only `[indexing] include` is written. On `integrate/batch-b` (`4c4cf69555`) Zenith gives PHPantom its own `XDG_CONFIG_HOME`, so the config no longer touches Zed's. Rollback: delete the `current` symlink and `lsp.phpantom.binary`.

## Settings independence (2026-11-22, `integrate/batch-b`)

- `4c4cf69555`: `.zenith/settings.json` replaces `.zed/` (no longer merged), PHPantom gets a Zenith-only `XDG_CONFIG_HOME`, instance port base 47737 (Zed and Zenith can run side by side).
- `205d3c3827`: Zenith keeps its zed.dev sign-in in its own keychain entry, `credentials_url = https://zed.dev/zenith`.

## Batch B gate and sync (2026-11-22, home)

- zsh does not word-split `$VAR`: build `-p` lists as an array (`P=(${(f)"$(…)"})`, then `"${P[@]}"`), or cargo gets one package named ` zenith -p …`.
- A workspace holds two `ZenithWelcome` views: the tab and upstream's cached empty-pane `WelcomePage` (`workspace/src/pane.rs` `welcome_page`), which stays alive after a tab opens. A page request is now cleared by a deferred reset in `view::request_page`, not by the first view that sees it (`5e13493d92`).
- In a `VisualTestContext`, `cx.update(|window, cx| cx.windows())` leaves out the current window (leased during the update). Read windows through `cx.cx.update(|cx| …)`.
- `Editor::navigate_to_hover_links` jumps instead of opening a multibuffer when all locations fit in one excerpt (rows within 2 × `excerpt_context_lines`). The code-lens "Open in Tab" now calls `open_locations_in_multibuffer` itself (`6e2204e036`).
- `zenith_*` `init`s that read their `enabled` setting need a `SettingsStore` first: tests that call `crate::init` before `EditorLspTestContext::new_*` set `SettingsStore::test(cx)` themselves (`5d12e161da`).
- Upstream "remove dead code" PRs (#67199, #67200) delete accessors only Zenith calls. A sync that fails `cargo check -p zed` on a missing upstream fn: re-add it as a Zenith block at the end of the upstream file.
- `cargo sweep --maxsize 50GB` freed 46 GiB of `target/` (91 → ≈ 45 GiB) without a clean; check `pgrep -x cargo` first (`pgrep -f cargo` matches `.cargo/bin` in other processes' PATH).

## Scratches node, Deployment M1a, PHP config (2026-11-23, home)

- Invisible worktrees are NOT invisible everywhere: `workspace.rs:4170` counts any worktree for "is this window empty", and collab `worktree_store.rs:1293` shares invisible ones too. The scratches store worktree therefore breaks empty-window reuse (code-reviewer, merged over DO NOT MERGE as `5e71fb6096`; fix: hold it only while a visible worktree exists). Search, file finder, trust and git skip invisible worktrees (`project_search.rs:125`, `worktree_store.rs:517`, `trusted_worktrees.rs:440`, `worktree.rs:1375`).
- `add_entry` on a row of an invisible worktree focuses a hidden name editor: upstream inserts the new-entry placeholder row only for visible worktrees (`project_panel.rs` ≈ 4700).
- Root folders are safe from Trash/Delete/Duplicate/Cut: `disjoint_effective_entries_excluding_roots` (`project_panel.rs:4410`) uses `entry_is_worktree_root`, which covers invisible worktrees. F2 on a root is not: guard it in the glue (`394cda4ed0`).
- suppaftp 13.0.0: trusts the PASV reply IP by default (`set_passive_nat_workaround(true)` fixes it), logs `PASS <pw>` at trace (`control.rs:107`; `RUST_LOG`/`ZED_LOG`/user `log` setting can enable it, project settings cannot), does not re-export `futures_rustls` (direct dep needed), and FTPS needs a DNS-name host (raw IP fails closed). Its MLSD parser mistypes `unix.slink=` facts as files.
- System `sftp`: `get` of a remote symlink downloads the target; `!` batch lines run local shell commands; glob escaping does not round-trip, so paths with `* ? [ \` are refused.
- PHPantom has no interpreter key; language level is `[php] version` in `.phpantom.toml`.
- PHPantom config merge (verified 2026-11-23 with `phpantom_lsp analyze`, build `b759b41da6`; its help text agrees): the project `.phpantom.toml` overrides the global config key by key. Tables merge, arrays replace: a project `[indexing] include = [libB]` drops the global include list, and `include = []` empties it; a project file with only `[php] version` or `[indexing] exclude` keeps it. So Zenith's writer touches only `[php] version` and never writes `include` (`php_config.rs` `edit_language_level`); the PHP modal warns when a project file has its own `include`.
- Zenith's PHPantom reads only Zenith's own config dir (Zenith-only `XDG_CONFIG_HOME`), so `~/.config/phpantom_lsp` never applies. Deliberate (settings independence; owner kept it 2026-11-23).
- Adding `suppaftp` re-resolved Windows-only `Cargo.lock` edges (windows-sys → 0.61.2, heck, itertools); cause not established. Fixed on `feat/deploy-m1b` (`d9e9486fab` put upstream's choices back): against upstream `main` the lock now differs only by the new packages (suppaftp, futures-rustls, jiff*, lazy-regex*, zenith crates). Not checked with `cargo metadata --locked`. Re-check after the next upstream sync.

## Review round: scratches, deploy M1b, PHP modal, HTTP history (2026-11-23, work machine)

Opus reviews found and the fixes landed on `zenith` (tests/gate NOT run on the merged tree; owner skipped them to push):

- **Scratches store**: held only while the project has a visible folder, is local and not shared; every store worktree under the store dir is removed on share or dir change (`project_node.rs`). Metadata (id, name, abs_path) can still reach the collab server for a moment (ShareProject is built before `shared()` runs); entries and contents never do. Open scratch tabs lose their worktree on share. A scratch opened from the panel while shared becomes an invisible single-file worktree and is sent to guests like any outside file.
- **Invisible worktrees reach collab guests** (`worktree_store.rs:1293`): also true for the Deployment cached remote copies (`panel.rs`). A real fix needs an upstream hook; owner decided 2026-11-23: document only (works solo), no hook.
- **Deploy**: Keychain account is now `<len>:<user>|<len>:<host>|<port>|<ftp|ftps|sftp>` and the secret is returned only for the exact target; session passwords are bound the same way; Save awaits the Keychain (deletes, then writes) before updating the store. Existing entries (account = username only) no longer match: re-enter once. **Follow-ups done 2026-11-23 (home, `93d6f4d7c5`…`503fca5ea7`, 3 Opus rounds)**: tests for a damaged `servers.json`, server switching, a failing Keychain write, a failing disk write after Keychain writes, session-password order; error text counts real Keychain changes; a note before a saved password is removed; Esc no longer cancels a save (task detached, toast if it fails or clears a password after close); the dialog refuses OK when the saved list changed since it opened; one save at a time including the Keychain phase (an unanswered Keychain prompt blocks saves in every window). Limits: a refused dialog loses its unsaved edits.
- **PHP**: a symlinked `.phpantom.toml` that points outside the project is refused before it is read or written (`resolve_inside_project`; hard links pass, git never makes them). Status-bar PHP probe: 3 s, then one 10 s retry. `write_own_config` takes a lock and a ticket; the newest ATTEMPTED ticket per config path wins.
- **HTTP history masking** (`zenith_http/src/history.rs`): names are matched by segment (see `is_secret_name`); null/bool kept; URL fragments masked; user:pass@ stripped before the query is masked. **Fixed 2026-11-23 (home, `ac604bb44d` `e02f05c5f9`)**: a parsed URL is rebuilt via `Url` with username/password cleared (stored normalised: lowercase scheme, default port dropped); a `{{var}}` template is cut by hand first (any `/`/`\` run after the first colon, authority ends at `/ \ ? #`) so variables keep their spelling. Remaining edge: a scheme colon inside a variable (`{{proto}}//user:pw@host`) still stores the password. Other limits: values under names ending in url/uri/endpoint/length/type/min/max/required stay raw; plural/container names (`secrets`, `tokens`, `access`, `refresh`) and `otp`/`pin`/`cvv`/`ssn` are not masked yet (added 2026-11-23, HANDOFF §3.5; bare `access` stays unmasked). Over-masking accepted: the `Refresh` response header, numeric `tokens` usage counts, `pincode` postal codes (WooCommerce India), map `pin`s, and `*_account_key_id`-style names.
- **Settings**: `toolbar.breadcrumbs` is on again since 2026-12-26 (`zenith_navbar/src/crumbs.rs` draws the 28 px row); `zenith.navbar.enabled` (default true, restart to apply) turns the bottom bar off; the project-panel node is called "Scratches" (no console feature exists).
- **Process traps**: `cd X && git ...` makes the git-safety hook fail silently (use `git -C X`); SendMessage resumes an agent on its original model; the disk guard has to be in the same command as the cargo run; hand-backs quoting credential-shaped test values are dropped by the prompt-secret-guard (describe such values in words); `git stash drop` is blocked for the agent (owner runs it with `!`).
- **Process**: `cargo sweep --maxsize 40GB` freed 21–34 GiB each time; three parallel builds on one shared `CARGO_TARGET_DIR` dropped disk under 30 GiB twice. The Supercharger secret scanners flag reports that quote credential-shaped test values: tell reviewers to describe such values in words.
- **cargo audit** (installed 2026-11-23): 22 vulnerabilities, identical to upstream `main`'s lockfile (ammonia, crypto-bigint, h2, libsqlite3-sys, quick-xml x3, quinn-proto, quinn-udp, rsa, url). The suppaftp, futures-rustls, lazy-regex and jiff crates are clean. **2026-11-23 home (`e8ad13ff41`)**: bumped `url` 2.5.9, `quinn-proto` 0.11.19, `quinn-udp` 0.5.16, `ammonia` 4.1.9 → 17 vulnerabilities; the rest are shared with upstream (no compatible fix). Flaky under a full parallel nextest run, pass alone: `zenith_deploy sftp::tests::dropping_the_operation_kills_the_sftp_child`, `zenith_inspections tests::test_a_single_save_looks_up_the_base_beside_the_tools` ("tools never started").

- **Test-only action stubs** (`gpui::actions!(other_crate, [X])` in a test module) panic with "already registered" once the real crate is linked into the same test binary, e.g. through a feature such as `project_panel/scratches` in a workspace-wide nextest run. Use a dev-dependency on the real crate. `zenith_search` tests still stub `zenith_scratches`/`zenith_todo`/`zenith_problems` (latent).

## Session 2026-11-23/24 (home): gate, deploy rounds, plan 44 audit

Upstream facts verified @ fork `503fca5ea7` by two lead-engineer audits (plan 44):
- **Code lens indent bug (upstream):** `editor/src/code_lens.rs:625` uses `indent_size_for_line(row).len`, which counts bytes, so a tab counts as one column; plus `+ 0.5` em at `:733`. On tab-indented PHP the usages line sits ~1.5 em in instead of 4 em. Upstream-PR candidate (plan 44 #4a). Lens colour key `editor_code_lens_foreground` (`:651`) is unset in our themes.
- **Editor right-click hook needs no upstream line:** `Editor::set_custom_context_menu` (`editor.rs:3296`) is checked first (`mouse_context_menu.rs:171`). Upstream's own custom menus (agent message editor, channel notes, commit editor) are all on editors without a project, so a hook limited to full-mode editors with a project overwrites none; re-check with `rg set_custom_context_menu` on every sync.
- **Tab bar end:** `Pane::set_render_tab_bar_buttons` (`pane.rs:859`) is public; the default buttons (`pane.rs:4322`) and `pin_tab_at`/`unpin_tab_at` (`:2715/:2719`) are private.
- **Sticky headers exist upstream**, off by default (`assets/settings/default.json:828-831`, render `editor/src/element/header.rs:42-72`).
- **Italic preview tabs exist upstream** (`editor/src/items.rs:834`); single click opens a preview, `enable_preview_from_file_finder` is false.
- `default.json` code_lens is now `:471` `"on"` (the older note saying `:467 "off"` is stale).
- App menus: `zed/src/zed/app_menus.rs:9-341`, set at `main.rs:861` and `zed.rs:2343`; `MenuItem::checked` exists (`gpui/src/platform/app_menu.rs:174`).

Process:
- Deploy follow-ups needed 3 Opus review rounds; each found an ordering hole in "save while a Keychain prompt is open" that the implementer's tests missed (round 1 detached-save race, round 2 snapshot read at OK time, round 3 PASS). Test both orders of any two-save race.
- Reviewer subagents cannot run cargo (their read-only hook refused `df … && cargo nextest`); the main session runs the checks before merge.
- `target/debug/incremental` reached 57 GiB on the home machine; deleting it while nothing builds is safe and the next warm release bundle took ≈ 17 min.

## Session 2026-11-24 (work): plan 44 steps 1-5a built

Fork `zenith` @ `2af98edadc` (pushed). Gated per chunk; nothing seen in a running app yet.

Build env and disk:
- Every cargo run needs `DEVELOPER_DIR=/Applications/Xcode-27.2.0.app/Contents/Developer` (tests too, not only bundles), else `gpui_apple` fails with `unable to find utility "metal"` (looks like a shader or load failure).
- Agents' test runs regrow `target/debug/incremental` to 36-57 GiB and eat ~19 GiB per run; run with `CARGO_INCREMENTAL=0`. `cargo sweep --maxsize` is age-based and may free almost nothing; `rm -r target/debug/incremental` while nothing builds freed 57 GiB.
- A gate run while an implementer is still editing the same checkout reports half-finished states; run the gate only after the agent reports.

Upstream behaviour found:
- Sticky scroll panic (upstream bug, also on Zed main, hidden because it is off by default): `visible_sticky_header_count_for_point` (`editor/src/scroll/autoscroll.rs`) mixed multibuffer and buffer Points; an expanded deleted diff hunk makes rows differ, so `to_point` panicked in prepaint (agent in-buffer review expands hunks). Fixed by converting through anchors like `refresh_sticky_headers`; carried in the fork (~16 code lines, owner-approved exception), upstream PR candidate. Conflict risk at the next sync.
- `ui_font_size` is also the window rem size: 13 shrank the whole UI to 81% (DynamicSpacing scales by size/16). Kept 16; Inter is applied by family only.
- `agent_ui` re-shows `OpenZedPredictOnboarding` in the palette on every settings change, so hiding branded actions needs a `SettingsStore` observer, and must sit above the `look.enabled` gate (branding hiding is fork-wide).
- `observe_global` activates in a deferred effect; a settings change in the same `cx.update` as `init` is missed (tests use two updates).
- Linux/Windows `ApplicationMenu` (`title_bar/src/application_menu.rs`) drops a submenu nested in a submenu and rebuilds only on `disable_ai` change: keep menu depth to one level; check marks go stale there (deferred).
- `observe_new::<Editor>` runs after the creating update, so our `set_custom_context_menu` overwrites a custom menu set in the same update; no current caller is affected (their editors have no project).
- `ToggleFeature { feature: String }` has a required field, so it never shows in the command palette; keymap form `["zenith_menus::ToggleFeature", {"feature": "navbar"}]`.
- Inter v4.1 bundled from the official rsms/inter release (zip sha256 `9883fdd4a49d4fb66bd8177ba6625ef9a64aa45899767dde3d36aa425756b11e`), static Regular/Italic/Bold/BoldItalic only; SemiBold/Medium resolve to Bold/Regular (~36 call sites use them).

Process:
- Reviewer and planner subagents hit their turn caps (50-60) with no report three times; a message "deliver the report now" via SendMessage recovers it. Give a tool-call budget in the brief. A second SubagentHandback from the same agent is refused: wait for its completion notice before asking again.
- Supercharger blocks edits to files outside the session project root (the fork) until `.supercharger.json` in `~/GithubRepos/zenith` has `additionalRoots` (the file is gitignored).
- Editor right-click menu lost items on first build (Format, Run to Cursor, Evaluate Selection, previews); compare against upstream's default menu (`mouse_context_menu.rs` ~249-313) before replacing any upstream menu.

## Session 2026-11-24 (home): bundle check, tab menu 5b, PHP dialog #7

- **Bundle check (owner, 21:18):** Inter, 40 px title bar, tab padding, Z icons, sticky headers (class + function pinned), Tools menu (9 toggles + IDE Features ›), editor right-click menu, palette (no branding) all seen OK. Preview tab italics works (#12 settled). Usages line ("N references | N implementations") already shows from the LS code lens (#4: author part still unbuilt). Run/Debug is absent from the editor menu on a plain PHP file by design (`editor_menu.rs:164-167`, `:236`: debugger items need a handler).
- **Tab menu (#1) merged `zenith` @ `0c561d328a`, 4 Opus rounds.** Hook: 3 call-site lines in `pane.rs` + ~126-line appended block (`TabMenuTarget`, `set_tab_menu_builder`); menu in `zenith_menus/src/tab_menu.rs`; setting `zenith.tab_menu.enabled` read per click. Findings:
  - A menu handler runs inside `pane.update` (`window.handler_for`). Anything that reaches `pane.update` again (git history opener → `workspace.activate_item`) double-updates and panics: wrap in `window.defer`. `Window::dispatch_action` defers itself.
  - Never call `handle_pane_focused` / `set_active_pane` by hand: the tab menu also shows on terminal and debugger panes (workspace subscribes to centre panes only, `workspace.rs:1995`, `:5130`). `pane.activate_item(ix, true, ..)` already makes a centre pane active before a deferred dispatch runs.
  - Resolve the tab by `item_id` at click time, never by the `ix` captured at menu open. `git::*Permalink` actions have no handler outside the project panel: call `workspace::{copy,open}_file_permalink` directly. Reveal through `Project::reveal_path` (WSL path conversion).
  - Tests that call `run(..)` directly with a stub opener missed the panic twice: make stubs do what the real hook does.
- **PHP dialog (#7) merged `zenith` @ `f7e6572648`, 3 Opus rounds, 0 upstream lines.** `PhpModal` reworked in place: level + interpreter rows above one "Include Path" tab, staged edits, Cancel/Apply/OK. Findings:
  - `update_settings_file` only queues the write and logs a parse failure; use `update_settings_file_with_completion` and await it, or Apply reports success while nothing was saved.
  - The base keymap binds `tab → menu::SelectNext` with no context, so `tab_index` alone never works. Pattern: a context block in `assets/keymaps/zenith.json` mapping tab/shift-tab to two actions that call `window.focus_next/prev`, plus `.tab_group()` on the modal root and a `contains_focused` wrap guard (the window tab order is global).
  - Fork-wide gaps: `ListItem` has no `tab_index` (list rows only via arrows); no fork dialog (deploy included) had tab stops before this; Shift-Tab from the first control stays put (gpui cannot find the last stop).
  - Known unfixed: a probe/folder pick finishing during Apply is dropped with a notice that the Apply success clears; level + include change together restart PHPantom twice (`ponytail:` comment).
- **Env:** HOME machine needs no `DEVELOPER_DIR` (Xcode 27.2 is active); the WORK machine does. `cargo fmt --all` by an agent reformatted ~11 files (stashed, not dropped: `git stash drop` is guard-blocked).
- **Process:** a four-round loop per chunk is normal here (reviewers found a real bug in rounds 1-3 each time); the main-session gate never found them, because stubbed tests pass. Give implementers the "never update an entity inside its own update / resolve at click time / stubs must do what the real hook does" lessons up front.

## Session 2026-11-25 (home): tab-bar end #3/#6, Find in Files splitter #18

Merged `zenith` @ `217d6dfa88`, pushed. Not seen in the app.

- **Tab-bar end.** `zenith_rails::tab_bar_end(view, order, visible_fn, cx)` registers a view per toolbar entity id (cleanup via `cx.on_release`); `zenith_rails::init` installs `pane.set_render_tab_bar_buttons` on every centre pane (existing + `PaneAdded`), calls `default_render_tab_bar_buttons` (made `pub`, 1 upstream line) then appends visible views. Last caller of `set_render_tab_bar_buttons` wins; dock panes (terminal, debugger) are not in `workspace.panes()` and keep their own.
- **Hide/show must agree.** The toolbar item is Hidden only when `zenith_rails::draws_tab_bar_end(cx)` (rails && `tab_bar.show` && `show_tab_bar_buttons`). Opus round 1 found ⋮ and markdown buttons vanishing when the tab bar buttons were off; fallback keeps them in the toolbar row (markdown uses `PreviewToolbarSpacer`, observes `SettingsStore`).
- **Empty end slot.** `default_render_tab_bar_buttons` returns `(None, None)` for an unfocused pane; a registered view that renders zero-size still makes `TabBar` draw a bordered end slot. Each view needs a visibility predicate asked at draw time; none visible ⇒ return the stock tuple.
- **Upstream budget.** Plan said 2, real 3 source lines. Tests for upstream-file changes go in a fork file via `#[cfg(test)] #[path = "x_zenith_tests.rs"] mod zenith_tests;` (4 lines) instead of 100 appended lines.
- **Splitter.** Modal is anchored at the top (`modal_layer.rs:303-304`): growing a fixed-list popup moves the handle away from the pointer. Pin the measured body height into `PopupSizes.cards` on mouse-down so the sized path (handle follows pointer) applies. Pinning changes `preview_height`; read it BEFORE pin and write it back after, or short windows (< ~729 px) jump 29-104 px. Stored heights shared across windows must be clamped on read, not only on drag.
- **Test windows hide short-window bugs.** Default test window is 1536x1095; use `simulate_resize` for small-window paths. `cx.notify()` is not covered by gpui tests (harness repaints after every simulated event).
- Reviews: tab-bar end 2 Opus rounds + unreviewed round 3; splitter Opus ×2 NEEDS CHANGES, round 3 unreviewed. Gate-green again missed 4 real bugs.
- Open: Replace-mode row not counted in Find popup min height (36 px + 8 px gap, `find_in_files.rs:~1342`); splitter and ⋮ have no keyboard route; `update_location` notify-only-on-change untested; dock panes untested.
- Disk/bundle (home): `cargo sweep` must run inside the fork (`~/GithubProjects/zed`); in the docs repo it fails with "manifest path ... does not exist". After the 217d6dfa88 bundle, sweep + `target/debug/incremental` removal took free space 27 → 62 GiB (72 GiB at 2026-11-25 evening). The installed `Zenith.app` (bundled 2026-11-25 00:32) predates the work-machine commits up to `6ce6200365` (M4a, menus 2-3, lens, rebrand): rebundle before checking them.

## Session 2026-11-25 (work): inspection widget #11, splitter follow-ups #18

Merged locally on fork `zenith` @ `ecbee8f25d`. NOT pushed (owner pushes). Not seen in the app.

- **Inspection widget (#11)** (`3673357265`, `94eb037dfc`, `35168c7511`, `ecbee8f25d`). `zenith_problems/src/inspection_widget.rs` draws at the tab-bar end through `zenith_rails::tab_bar_end` (priority -1). Per-file errors / warnings / weak counts (weak excludes `is_unnecessary` hints; reuses `zenith_problems::collect`); green check when clean; ↑ ↓ call `Editor::go_to_prev_diagnostic` / `go_to_diagnostic`; counts open the Problems File tab. Shown only when the buffer has a running language server (remote: proven by a `DiagnosticsUpdated` per path). Setting `zenith.inspection_widget.enabled` (unset = on, live; `settings_content/src/zenith.rs`; Tools row in `zenith_menus/src/tools.rs`). 0 upstream source lines (Cargo.lock +3). Dependency `zenith_problems -> zenith_rails` (precedent `zenith_markdown`).
  - Dropped: editor overlay (needs an `editor/src/element.rs` hook), typo counter (no spell checker), toolbar-row fallback. Deferred: browser icons (plan 37 web path, security review then). Upstream bottom `DiagnosticIndicator` kept (right-click Hide).
  - Limits: arrows are `ButtonLike` (an `IconButton` would need `ui` changes for `aria_keyshortcuts`); a clean remote file stays hidden until its first diagnostics update; ~120 px of tab-bar end per pane; arrows also stop on hints the count excludes.
- **Splitter follow-ups (#18)** (`58b9002823`, `35706d614c`). A press without drag pins nothing. Splitter is focusable with aria value/min/max/step, Up/Down nudge, Home/End/Enter, VoiceOver increment/decrement. Key context `FindInFilesSplitter` in `assets/keymaps/zenith.json` (tab → `picker::ConfirmCompletion`, shift-tab → new `zenith_search::FocusPreviousField`). Replace row (44 px) now counted in preview room.
  - Limits: Shift-Tab from the text boxes still runs `Editor::Backtab`; keymap tie-break verified by reading `gpui/src/keymap.rs`, not in the app.
- **Gate pattern.** Sonnet build → main-session gate → Opus + accessibility review → 3 fix rounds. Reviews found a Tab trap (splitter), a stale widget after Save As / rename, and a remote tab-switch bug; tests and the gate missed all three.
- **Tooling.** `assets/keymaps/*.json` are JSONC: plain `json.load` fails on them.

## Session 2026-11-25 (work, later): M4a transport, screenshot fixes, review lessons

- **Reviews again found bugs after green gates.** A Tab trap (from an agent's unrequested Tab-cycle addition), a stale widget, and a 30 s timeout that truncated uploads.
- **Worktree.** Fork `.worktrees/shot` (branch `feat/plan44-screenshots`) shares `target` via `CARGO_TARGET_DIR`. The cargo lock serialises builds; run `cargo sweep` only when nothing builds.
- **`zenith_core` does not exist and will not be built** (owner 2026-12-05; plan 15 superseded). Shared UI lives in `zenith_ui`. The rebrand helper lives in the `zenith` crate (`brand.rs`).
- **Vega comparison** (MIT, iRemote-derived, GPL crates; we copy no code). Flaws found, now in plan 37 checklist: host starting with `-` not rejected, no `--`; names with `..` or `/` accepted; project config trusted for uploads. M4a decisions: `plan/37-deployment.md` § "M4a decisions".

## Session 2026-11-25 (work, evening): M4a built and merged, menus chunks 2-3, tooling lessons

Fork `zenith` @ `6ce6200365`, pushed. Gated per chunk, then the owner skipped the final gate (home session does it); only `cargo check -p zenith -p zed` ran on the combined tree. Nothing seen in a running app.

- **Remote Host editing (plan 37 M4a) is built.** Files open editable; a save uploads in place after a per-server, per-session confirmation. Core in `zenith_deploy/src/remote_edit.rs` (index of downloaded copies, gate, stat check, coalescing, Disconnect guard), UI in `panel.rs`, transport `stat`/`upload_file` in `transport.rs`/`ftp.rs`/`sftp.rs`. 0 upstream lines. Compare (C4) is NOT built (owner held it). Decisions and limits: `plan/37-deployment.md` "M4a decisions".
- **Review pattern.** C1 needed 1 fix round, C2 2, C3 3. Every round found real bugs the green gate and the agent's own sabotage runs missed: wrong buffer's text uploaded (two windows), forced overwrite lost when saves queue, cache-path case/NFC collisions on APFS, `set_should_serialize(false)` not inherited by `Editor::clone` (split pane wrote dirty `wp-config.php` text to the editor DB), a prompt flag stuck forever when a reset dropped the awaiting task (fix: guard struct that clears on Drop), downloads silently replacing a saved local copy after the tab closed, and a Tab trap on the Find splitter. Keep running Opus code + security (+ accessibility for UI) on every upload/credential path.
- **Known limits (also in the `remote_edit.rs` module header):** an agent `write_text_file` or autosave under "Always" uploads without a prompt (needs the M4b explicit-save distinction); no quit guard during an in-place upload (a truncated remote file is possible); SFTP stamps are minute-resolution, FTP MDTM second-resolution; servers older than OpenSSH 9.1 print `ls` longnames without the folder prefix (bare-name match added, untested on a real old server); `put` mode retention checked only on the local macOS sftp-server; FTPS `finish` untested against a real TLS server; `Keychain` read runs on after the 120 s wait ends (retries join one read).
- **Local history.** `zenith_local_history::is_viewable` now skips files under `paths::data_dir()/deployment` by FILE path (not worktree root, which a project opened above the data dir bypasses); scratches keep history. A test file named `wp-config.php` matches the private globs and is never recorded: use `index.php` in tests that must record.
- **Menus.** `zenith_menus` now has Code/Refactor/Git/Run bar items (`bar_items.rs`), Tools feature submenus with one unit action per feature (`zenith_features::*`, so toggles reach the palette; `ToggleFeature` kept for old keymaps), Hover Card disabled while Look is off, flattening of submenus off macOS (`flatten.rs`, "m: item" labels, removable when an upstream PR for nested client-menu submenus lands). The umbrella test `every_menu_action_name_resolves` (`crates/zenith/src/zenith.rs`) catches silent action-name typos. Not covered: `git::DiffBranch` (declared as `DeployBranchDiff`, name `DiffBranch`), `cli::InstallCliBinary` (pinned to the real action by a `zenith_menus` test; the action namespace is `cli`, not the crate name `install_cli`), the tab menu. L1: `title_bar/src/application_menu.rs` rebuilds when menus change (1 upstream line + appended block); on macOS test it with `ZED_USE_CROSS_PLATFORM_MENU` set at build time. Restart flags unchanged: WordPress, Laravel, Next.js, Deployment, External Libraries look live but stay restart until checked in the app.
- **Code lens (plan 44 #4).** `editor/src/code_lens.rs`: indent fix (visual width of leading whitespace; PR candidate) + 3 hook sites + appended `set_code_lens_style` registry; look in `zenith_look/src/code_lens.rs` (UI font, "N reference(s)" -> "N usage(s)", author via blame). `rebrand_text` (`crates/zenith/src/brand.rs`) wraps default settings, keymap, semantic-token rules and vim bindings in `zed.rs` (4 hooks) and the first-run files' comments were edited directly. `crates/zenith` had `test = false`, now removed: its tests run.
- **Tooling lessons.**
  - A fork `git worktree` shares `target` through `CARGO_TARGET_DIR`; the cargo file lock then serialises every agent's build (minutes under load average ~200). Only sweep (`rm -r target/debug/incremental`, `cargo sweep --maxsize 35GB`) when `pgrep -lx cargo|rustc|cargo-nextest|clippy-driver` is empty. Disk fell to 17 GiB once.
  - A formatter hook rewrites a file after an Edit: a "one-token" fix produced a ~110-line rustfmt diff. Check `git diff --stat` before committing.
  - `clippy::redundant_clone` in agent-written tests recurred after two rewrites: run clippy on every agent's final tree.
  - `cargo clippy -p title_bar --all-targets` fails with E0004 (upstream `match` misses `RemoteConnectionOptions::Mock`); run `cargo clippy -p title_bar` (lib only). Not verified on a clean tree.
  - Handoff hooks run the OTHER branch's `cargo test -p zenith_deploy` when an agent hands back: its red output is often another agent's half-built tree.
  - Agents cannot edit crates outside their brief when the permission classifier denies it; apply such one-liners yourself.
  - A global `sed` over a test file changed five unrelated tests; scope seds by line range and check `git diff` for removed lines.
  - `git stash drop` is blocked by a Supercharger hook (owner runs it with `!`); a stash left by a sabotage run is dropped by the owner.
  - An unknown agent or hook pushed `feat/plan37-m4a-edit-remote` to origin (never requested); deleted on 2026-11-25. Check the push-guard hook.

## Session 2026-11-26 (home): full gate, Deployment dialog overflow, Empty row, split button

Fork `zenith` @ `4eaacbb784`, pushed, bundled 2026-11-26 00:28 (not seen in the app).

- **Gate must include `-p zed`.** The work-session gate skipped it; two upstream tests failed. `test_action_namespaces` hard-coded the namespace list (now skips names starting `zenith`, `crates/zed/src/zed.rs`). `test_disabled_keymap_binding` expected JetBrains `cmd-6` = Problems; the fork's own `zenith.json` binds `secondary-6` to `zenith_problems::ToggleFocus` after the base keymap (intended), so the test now uses `cmd-7` (outline panel). Found by disabling the zenith keymap load for one run, no bisect needed. Full set: `cargo nextest run $(ls crates | grep '^zenith') -p workspace -p zed` = 1476 tests, ~38 s; in zsh word-split with `${=P}`, plain `$P` passes one argument and cargo rejects it.
- **Flex overflow.** A flex child has `min-width: auto`: text in a row flex is measured unwrapped (gpui `text.rs:626-633`), so one long non-wrapping Callout title made the Deployment form 130 px wider than the dialog. Fix `.min_w_0()` on the form; same wrap on footer status and panel status rows (icon `flex_none`, text in `div().min_w_0()`).
- **Modal width.** The modal layer shrink-wraps its content: `percent`, `relative(0.95)` and `max_w` all misplace or ignore the cap. Compute it: `rems(48.).to_pixels(window.rem_size()).min(window.viewport_size().width * 0.95)` in `render` (`dialog.rs`). Layout test measures right edges of form, rows, Callouts at three window sizes via `simulate_resize` (`the_form_stays_inside_the_dialog`).
- **Placeholder rows and selection.** The "<folder> is empty" row (`Row.placeholder`, `panel.rs`) must not depend on `loading`: hiding it while a folder re-lists changed the row count mid-refresh and moved the selection for good (Opus). The regression test needs `#[gpui::test(iterations = 20)]` and a held listing (`FakeRemote.list_gates`); the bug showed only when the scheduler ran the root listing first (seed 1). It can pass vacuously if scheduler ordering changes.
- **Hiding a stock tab-bar button.** `workspace` cannot depend on `zenith_rails`, so the fork's installed closure passes a `hide_split: bool` into `default_render_tab_bar_buttons` (pane.rs 7+/4-, over the 5-line budget, no cheaper form, owner accepted). `.children((!hide_split).then(|| ...))` avoids a reindent. Hide only when the active item `can_split`: `MarkdownSplitView` cannot, and ClonePane splits are dropped silently for it (`workspace.rs:~6552`).
- **Keychain prompt per rebuild.** Each ad hoc signed bundle is a new app to macOS, so Deploy's `zenith-deploy:<id>` read prompts again ("Always Allow" trusts only that binary). A denied or timed-out read shows "reading the password" in the Remote Host panel.
- **Disk.** `rm -rf` of `target/debug/incremental` is blocked by the Supercharger hook even for that path; `cargo sweep --maxsize 40GB` inside the fork freed 35.59 GiB (29 → 65 GiB). It fails with "manifest path ... does not exist" in the docs repo.
- Reviews: dialog 2 Opus rounds (PASS WITH NOTES, then notes fixed), Empty row 1 round NEEDS CHANGES (refresh bug), split hide PASS WITH NOTES; the two narrow follow-ups (refresh fix, can_split) merged without a further Opus pass.
- Open: dialog below ~475 px window width (Type buttons overflow, fields collapse), long server names in the 14 rem list, Empty row height/indent unseen, orphaned focus when switching tabs by keyboard with the Split menu open (55/100, unproven), markdown Editor+Preview tab shows two similar split icons again.


## Session 2026-11-26 late (home): truncated HTTP response leaked secrets into history
- **Bug (found by a blind readback review, `readback-e2`, replay case c18):** `zenith_http.rs` cuts a response at `MAX_RESPONSE_BYTES` (10 MiB), sets `truncated`, and `mark_truncated` appends a "[Response truncated…]" note, all before `HistoryDir::append`. `mask_secret_body` (serde_json parse) then failed on the cut body and `append` stored it unmasked. It was in `zenith` since the history masking commits (blame `104c8f3178`, unconfirmed).
- **Fix** (`db58d37b03` + comment `939b240ac7`, pushed): in `append`, a truncated body that `mask_secret_body` could not mask and that looks like JSON (content type has `json`, or first non-space char is `{`/`[`) is stored as `[body not stored: truncated, secrets could not be masked]`. Form and multipart are NOT widened: a secret's name precedes its value, so a cut prefix leaks nothing; dropping every unmasked truncated body would lose HTML/text and fix nothing (Opus).
- **Gate:** 1493/1493 (2 skipped), clippy, check on `db58d37b03`; sabotage (guard `None if false && …`) fails exactly the 2 new truncation tests.
- **Still open (pre-existing, not fixed):** a complete `application/x-ndjson` response with secrets is stored unmasked (not one JSON value); multipart with no `boundary=` is never masked; a truncated text log starting with `[` becomes the placeholder (accepted).
- **Agent worktrees:** the Agent tool's `isolation: "worktree"` made a worktree of the docs repo, not the fork. The implementer created `~/GithubProjects/zed-httpmask` with `git worktree add` and built with `CARGO_TARGET_DIR=~/GithubProjects/zed/target` (shares the cache, no second 14 GiB). Removed after the ff-only merge.
- **Replay kit:** `readback-e2` asked for 21 past Zenith fixes (escapes and review-caught) as replay cases; the list went to that session by message. Introducing commits were blame-only, unconfirmed.

## Session 2026-11-26 night (home): HTTP history masking, three review rounds
- **Scope:** owner "go, fix A1 A2 3 and 5" (list passed on by the readback session). Done: A1 (ndjson), A2 (multipart without `boundary=`), plus leaks found by Opus along the way. NOT done: item 3 (Recent Files stale `file_target`: `update_matches` returns from the `Tab::Recent` branch before `self.file_target = …`, ~`zenith_search.rs` 1478/1501, confirmed by reading, not run) and item 5 (`check_stat`, `remote_edit.rs` 287: both stamps `None` ⇒ size-only equal ⇒ `Proceed`; plan: `AskFirst`, UX cost = a prompt per save on FTP without MDTM). Items 4 and 6 were ruled out by reading (target re-checked every upload cycle; `pending_clear` + `buffer_released`).
- **Merged to `zenith` @ `5635f4bd51`, NOT pushed, NOT bundled** (`c532dac48e`, `eeb2356c32`, `5635f4bd51`, all `crates/zenith_http`, 0 upstream lines). Gate on each: 1498, 1502, 1508 tests, clippy, check green.
- **Review:** round 1 NEEDS CHANGES (regression: multi-line JSON under an ndjson type was masked at base, stored raw after the first fix), round 2 NEEDS CHANGES (json-seq multi-line record, pretty/concatenated values, BOM sniff, empty multipart boundary), round 3 NOT reviewed (owner stopped the reviewer and ordered the merge). Round 3 added: duplicate-key-aware parse (`{"token":"S","token":null}` really leaked: test failed unfixed), json-seq RS framing, `StreamDeserializer` with `byte_offset` span rewrite, per-record fallback.
- **Lesson:** each round was green on tests/clippy and still hid a leak class; the findings were all "same data, different representation" (pretty vs compact, framing, BOM, boundary, duplicate keys). The layered design grew ~640 lines. A smaller design ("JSON-ish type and cannot be fully masked ⇒ placeholder") was never evaluated; Opus was asked and stopped.
- **Unreviewed risk:** round 3 (visitor, span arithmetic on multibyte/CRLF/BOM, deep nesting past serde_json's 128 recursion limit, numbers outside f64 range falling to per-record masking) has no Opus pass.

## Session 2026-11-26 (work): masking rounds 4-8, item 5, item 3

- **Masking (`zenith_http/src/history.rs`, `zenith` @ `ddca7589b4`, pushed):** Opus review of round 3 found two leaks (JSON serde_json rejects stored raw; json-seq without RS). Five fix commits (`a1d9469843`..`ddca7589b4`), each fix round introduced the next bug: pairs branch before key scan, bare-key narrowing dropped header/YAML secrets, line-start check quadratic. Final: unparseable JSON-ish body naming a secret key => neutral marker `[not stored: secrets could not be masked]`; key scan capped at 256 bytes and linear (test with 2 MiB single line); a failed lines-type record with an unbalanced block drops the whole body. Known gaps: value-shaped secrets (Name/Value, bare JWT, `3|...`), UTF-16 bodies, multi-line `.env`/INI, `&amp;access_token=` in single-line HTML, comment between key and colon.
- **Item 5 (`zenith_deploy`, pushed @ `5fd2be6eb6`):** `check_stat` proceeds only when sizes match and both stamps are present and equal; same size with a missing stamp asks (`AskFirst`). FTP without MDTM takes the parent-listing date, MLSD mode only (LIST dates are minute-level => stays `None`/asks). Listing errors that break the channel (421, dropped data connection, I/O) fail the stat; refusals, oversized or too-many-entries listings stay `Ok(None)`. Follow-ups not done: 2 test rows (425 stays `None`, data reset before bytes is `Err`), drop the session when the post-upload verify stat errors, `.htaccess` hidden by listing filters prompts every save.
- **Item 3 (`zenith_search`, merged locally @ `d61f781aff`, unpushed):** `update_matches` resets `file_target` before the Hooks/Recent/Locations early returns. Known narrow window: Enter before new results land pairs the new target with the old rows (pre-existing).
- **Not seen in the app:** all of the above. Owner: bundle and check.

## Session 2026-11-26 (work, later): M4b core, PHP status panel, ligatures, switcher, open dialog

- **Shared `CARGO_TARGET_DIR` across git worktrees corrupts clippy.** Cargo reuses artifacts of same-named crates between worktrees. After switching worktrees, `cargo clippy -p zenith_welcome --all-targets` failed with 4 false errors (`no field open_project on settings::ZenithSettingsContent`, unresolved import) while tests, `check` and clippy of the lib alone passed. `cargo clean -p settings -p settings_content -p settings_json -p <crate>` fixed it (removed 2.8 GiB). Rule: after moving between worktrees, clean the crates that changed before trusting a red clippy.
- **Bundle cost:** `script/bundle-mac -i` took about 2 h 20 min with two other builds running (main 126 min, remote_server 8.5 min, then `cargo bundle` again). Disk fell to 10 GiB: sweep only after it ends. Result: ad-hoc signature, `io.github.wp-sigmadevs.Zenith`, version string still `1.31.0` (upstream), no DMG (known mv failure), installed to /Applications. To share: zip with `ditto -c -k --keepParent`, recipient runs `xattr -dr com.apple.quarantine`.
- **Terminal ligatures:** terminal text runs are shaped as one `shape_line` per same-style run, so ligatures form inside same-coloured tokens and break at colour changes; defaults now `{calt, liga}` for editor and terminal. `remote_connection.rs:140` still forces them off. Not seen rendered.
- **Open-project dialog:** `zenith_welcome::open_choice` (decide, apply, dialog, setting `zenith.open_project.window`, Tools row to forget it); File > Open and OpenFiles go through it via 2 lines in `zed.rs`; with the multi-project sidebar off 'This Window' replaces the project (prompts for unsaved buffers). Merged without its Opus reviews on the owner's 'just finish it'.
- **Switcher:** group rows resolve the last active workspace at click time; remote recent rows use upstream `open_remote_project`; keybinding `secondary-alt-shift-k` for `ToggleProjectSwitcher` (modal path).
- **Pending:** see HANDOFF §2 plan 44 row (the last 'PENDING' list).

## Session 2026-11-26/27 (home): deploy C1-C3

- Home build env: no `DEVELOPER_DIR` (the work-machine path `Xcode-27.2.0.app` does not exist here). A run that sets it poisons the running sccache server, so `webrtc-sys` keeps failing after the variable is unset; `sccache --stop-server` fixes it. Combined-tree gate on `ddac351b3f`: check 1 min, nextest 730/730 (1 skipped), clippy clean; bundle ~17 min.
- C1 (`zenith_deploy`, merged locally): `on_save::fingerprint` binds the skip answer and `reconfirmed` to target + anonymous + root + mappings (+ `excluded_local` since C2); `validate_mappings` / `validate_changed` run in `ServerStore::save`, in `resolve` and in the dialog BEFORE any Keychain write; `list_compat` = CWD into the folder, then bare MLSD/LIST (JetBrains meaning UNVERIFIED).
- C2 (merged locally): `list_compat` only with LIST (`ftp.rs` `use_list && list_compat`); `secrets::upload_target` (= `target_account` + anonymous) binds upload decisions and remote copies; Keychain and session-password sites keep `target_account`.
- Reviews found real bugs after green gates (again): a refused save had already rewritten the Keychain (validate before `begin_save`); anonymous login was missing from the fingerprint; C3 dialog tabs were keyboard-dead (Tab swallowed by `menu::SelectNext`, Enter on a tab saved and closed the dialog). See agent memory `gpui-deploy-dialog-tabs-facts.md` and the GPUI dialog keyboard note.
- Known gap carried to C6: `run_upload` checks `target_problem`, then awaits Keychain + connect, and does not re-check after the session opens (5/10, not exploitable, predates C1).
- `origin/zenith` moved to `1340bb4941` at 2026-11-27 00:33 (+0600) by a push nobody in the session claims (reflog "update by push").

## Session 2026-11-27 late (home): deploy C3-C6

- C3-C6 merged locally on fork `zenith` (@ `8e6011b521`; C7 in flight). Every chunk had review findings after a green gate: Tab swallowed + Enter saves + empty-list keyboard dead (C3), unconfirmed flag kept by the store (C4), server-text and password echo in status (C5), wait-list message loss + `Overwrite` intent uploads (C6).
- `SaveIntent::Overwrite` (vim `:w!`, `:wa!`, `:xa!`, `:wqa!`, `:exi!`) goes through `SaveAll`/`CloseAllItemsAndPanes` and `Pane::save_item` emits `UserSavedItem` for every item, clean ones too. `on_save::is_explicit` accepts only `Save | FormatAndSave | SaveWithoutFormat`; `Pane::autosave_item` never emits the event.
- "Discard Edits" in the save-conflict prompt reloads from disk (`pane.rs` ~2375) and still emits `UserSavedItem(Save)`: the reloaded disk text uploads. Known limit; fix is one upstream line (`return Ok(true);`), owner decision pending.
- `workspace::Event::UserSavedItem` can be subscribed from inside `observe_new` (precedent `git_ui/git_panel.rs:1517`); `cx.emit` only queues events, so "insert before/after the call" is unobservable in a handler.
- Persisted confirmation: `upload_on_save_fingerprint` per server, stamped only in `ServerStore::save`; `auto_upload_problem` and `run_upload` (twice: top of loop and after connect) require `confirmation_matches`; old files fail closed. The fingerprint is not secret (unkeyed JSON): protection is against edits that do not recompute it.
- suppaftp 13 `pwd()` returns the text between the first and last quote and does not unescape `""`; replies are capped at 256 KiB (`read_bounded_line`), so the memory-DoS worry is refuted. `validate_root` refuses `"`, invisible characters and whitespace other than a plain space; `redact_password` strips the typed password from FTP login errors (length ≥ 4).
- Remote folder Browse is an inline list (not a modal); only real directories (symlinks never followed); `connect_selected` is the only place the dialog starts a login (source test enforces one `(store.connect)(` and one `open_session(`).
- `origin/zenith` moved again: `1340bb4941` → `8e6011b521` at 2026-11-27 20:27 (+0600), "update by push", by nobody in the session (C1-C6 now on origin).
- C7 plan (Opus): PhpStorm's toolbar has "Select Opened File in Remote Host" (locate icon); JetBrains' ✕ is Close, not Disconnect; "Edit Local File" (remote → local) is a context-menu item, not built.

## Session 2026-11-27 (home): deploy C7

- A stale listing selects the sibling row: re-list the folder before selecting.
- Mapped entries come back from `copy_ref`.
- A disabled `ButtonLike` keeps focus, so an Enter handler needs an enabled guard.
- Role-less nodes are not exposed to VoiceOver.

## Plan vs code audit (2026-11-27, home; static: crates, tests, grep; nothing run in an app except the launch screenshots in plan/34)

Fork `zenith` @ `dc688c8b70`: 28 `zenith*` crates, 366 tests in `zenith_deploy` alone, 0 plans closed by an app check since 2026-11-24.

| Plans | State (crate, loc / tests) |
|---|---|
| 37 deploy | `zenith_deploy` 21405 / 366. C1-C7 merged and pushed; not seen in an app. Open: Edit Local File, global key for Select Opened, show-hidden, SFTP password auth (M2), sync (M3) |
| 14, 34 UI (title bar, search, rails, navbar, menus, look, splash) | `zenith_search` 8660 / 84, `zenith_title_bar` 2847 / 34, `zenith_menus` 3785 / 52, `zenith_navbar` 1017 / 11, `zenith_rails` 687 / 14, `zenith_look` 1272 / 14, `zenith_splash` 286 / 1. Live check: colours match the board; status bar, breadcrumbs, threads sidebar, tree tint differ (plan/34 table) |
| 05 local history | `zenith_local_history` 5819 / 105 |
| 08 HTTP client | `zenith_http` 5596 / 90 |
| 09 refactoring | `zenith_refactor` 2838 / 30 |
| 19 WordPress | `zenith_wordpress` 3119 / 41 (gutter hook icons and inline WP warning still not on screen) |
| 20 templates | `zenith_templates` 2709 / 35 |
| 21 inspections | `zenith_inspections` 4405 / 71 |
| 23 agent review | `zenith_agent_review` 2347 / 12 (M1 only) |
| 25 Laravel, 40 Next.js, 26 postfix | `zenith_laravel` 3205 / 46, `zenith_nextjs` 2797 / 41, `zenith_postfix` 1421 / 14 |
| 27 TODO, 04 scratches, 32 welcome, 39 external libraries | `zenith_todo` 2002 / 15, `zenith_scratches` 2049 / 21, `zenith_welcome` 2827 / 38, `zenith_external_libraries` 1077 / 15 |
| 35, 41, 42 PHP toolchain and language server | `zenith_php_tools` 6368 / 78 |
| 44 parity round 1 | `zenith_problems` 2019 / 19, `zenith_folds` 321 / 8, `zenith_markdown` 1558 / 16, `zenith_local_settings_trust` 231 / 4 |
| NOT BUILT (no `zenith_*` crate, grep finds nothing) | 06 IDE/MCP server, 07 test runner, 10 git merge/rebase, 11 Docker interpreters, 12 database tool, 15 `zenith_core` (superseded, never to be built; secrets stay in `zenith_deploy`), 22 agent worktrees, 24 package manager, 29 settings UI, 30 profiler/coverage, 36 notifications, 38 terminal |
| Not code | 33 accounts (brief only), 43 AI terminal (on hold, owner 2026-11-23), 01-03, 13, 16-18, 31 (process, config, docs; `zed-kit/` exists) |
| Unclear | 28 bookmarks: grep finds only upstream references; check upstream before planning |

Weak spots: only `zenith_splash` (1 test), `zenith_agent_review` (12 tests for 2347 loc) and `zenith_todo` (15 for 2002) are thin. `zenith_title_bar` and `zenith_local_settings_trust` are not in the umbrella's feature list but are wired directly (`crates/title_bar/Cargo.toml:66`, `crates/project/Cargo.toml:110`), so they always build.

## Session 2026-11-29 (round 2 review, upstream sync)

- Dev builds (`util::dev_repo_root`) read grammar/config/query files from the MAIN checkout, not the worktree: `cargo nextest` in a worktree never sees edits under `crates/grammars/src/**` or other assets. Prove such a change with a test binary copied into the worktree, or work in the main checkout.
- `-p` sets that include a crate depending on `title_bar` (`zenith`, `zenith_welcome`, `zenith_title_bar`, `zenith_agent_review`) together with crates that enable `test-support` make `recent_projects` fail to compile (`RemoteConnectionOptions::Mock` not covered). Run those crates in a separate invocation; `zenith_agent_review` tests do not compile even alone (not baselined).
- Upstream sync (2026-11-29): upstream deletes unused icons (#67229). Fork code that uses an upstream-only icon breaks at the next sync: own icons are `Zenith*` variants (`ZenithBookCopy` added) with their own `zenith_*.svg`.
- Toolchain bumped to 1.100.0 by upstream: new clippy lints can fail fork crates (`redundant_clone` in `zenith_inspections`).
- `git status` in a shell prompt runs repo-defined filter drivers (`filter.<x>.clean` in `.git/config` + `.gitattributes`): hardening flags (`fsmonitor`, `hooksPath`, `--no-optional-locks`) do not stop it. Terminal prompts must not run `git status` in untrusted folders.
- Removing `grammar = "bash"` from the Env language silently disables `.env` redaction (`redactions.scm` needs the grammar); to stop bash colouring delete `highlights.scm` instead.
- The 0 ms first-fetch debounce for semantic tokens breaks Go autoindent tests (`test_paste_after_closing_documentation_comment`) unless guarded by `cfg!(test)`, as code lens already is.

## Session 2026-11-29 (repo move, release workflow)

- GitHub registers a workflow only after a push that touches it reaches the DEFAULT branch: `gh workflow run` said "workflow not found on the default branch" until a comment-only commit was pushed after switching the default. The branch rename of the default branch needs admin; a pushed `main` to a repo whose default is `docs-archive` prints "branch main was renamed to docs-archive" (cosmetic).
- Cold `macos-15` build of the whole app: build step 112 min, job 115 min (first run 46251323997, started 10:14 UTC). A failed job saves no rust-cache (`cache-on-failure` false by default): set it true; timeout is now 240 min.
- `script/bundle-mac` without `-i` on a runner works; with `-i` the `.app` is moved to `/Applications` and the later DMG `mv` finds nothing (the "known" local DMG failure). It embeds Zed's Terms of Service into the DMG via `dmg-license` (skip with `ZENITH_SKIP_DMG_LICENSE=1`).
- macOS 15 removed Control-click Open for unnotarised apps: the release notes use Privacy & Security > Open Anyway, with the `xattr -dr com.apple.quarantine` fallback; authenticity is `gh attestation verify` (needs a public repo), the `.sha256` only detects corruption.
- Security audit lesson: `grep -q` in a pipeline under `set -o pipefail` fails open when the left side writes more than the pipe buffer (SIGPIPE, rc 141): use `[[ -z "$(find ... -print -quit)" ]]` or `grep -rIq`.
- Pinned third-party actions: verify each SHA with `gh api repos/<o>/<r>/commits/<sha>` and tag lookup; `dtolnay/rust-toolchain` pins are commits on its `stable` branch (no tag), `Swatinem/rust-cache` d1527c8f is an older master commit.


### 2026-11-30 (work machine)
- Branch flow: all work on `develop` (owner rule 2026-11-30); `main` only for releases. A `zenith-v*` tag on `main` runs `build-mac-dmg.yml` and makes a DRAFT release; a version with `-` or `0.` was marked pre-release until 0f730b22be (2026-12-09: CI now sets prerelease false, betas are normal releases). The owner publishes the draft.
- Supercharger blocks `git branch -f main ...` (moves a protected branch); the owner runs it with `!`.
- `cargo sweep --time 3` frees nothing when every artifact was touched in the last 3 days; `cargo sweep --maxsize 40GB .` removes the oldest first (freed 8 GiB). `target/debug/build` was 48 of 57 GiB.
- Mockups v3: boards g1-g9 have HTML as the source (their b*.py generators are stale); g10/g11 are generated by b*.py + lib.py/common.py. Headless Chrome renders the first animation frame, so motion edits need no re-render.
- A session rooted in `~/GithubRepos/zenith` (old docs checkout) cannot Write/Edit the zed repo: drafts go to the scratchpad and the owner copies them. Start sessions in `~/GithubRepos/zed`.

### 2026-11-30 evening (work machine)
- GitHub repo sidebar "Releases" shows only the Latest release. A pre-release is never Latest (`/releases/latest` returns 404), so with only pre-releases the sidebar shows "N tags". Fix used: `gh release edit <tag> --prerelease=false --latest`.
- `gh` keyring has two accounts: `smrafiz` (active, push, no admin) and `wp-sigmadevs` (owner). Repo settings (`gh repo edit`) return 404 under `smrafiz`; run them after `gh auth switch -u wp-sigmadevs`, then switch back.
- Telemetry: the settings window's usage-data switch sends events to Zed's servers (`crates/client/src/telemetry.rs:659`). Must be cut or redirected (plan 18 A8) before shipping opt-in UI.
- GPUI test patterns that look right but fail (from the UI-00/01 review): `cx.set_global(SettingsStore::test(cx))` is a double mutable borrow (create the store first); `simulate_keystrokes` sends KeyDown only and clicks fire on key-up (send `KeyUpEvent`); `group_active` needs an element id; `php_modal.rs` focus cycling wraps Shift-Tab wrong (use `zenith_deploy/src/dialog.rs:1511-1532`). Full list: `project-docs/plan/ui/ERRATA-UI-00-01.md`.
- Upstream already ships bookmarks (UI-17 builds on its store); upstream toasts are fixed 10 s bottom-centre (UI-18 Q4); upstream ActionLog cannot undo a Keep (UI-51).

### 2026-12-01 (work machine)
- **One `CARGO_TARGET_DIR` per checkout, never shared between two clones.** `~/GithubRepos/zenith` (a second clone, branch `ui/00-design-tokens`) built with `CARGO_TARGET_DIR=~/GithubRepos/zed/target` failed 4 `zenith_ui` tests with `ThemeNotFoundError("Zenith Dark")`: cargo reused the `assets` crate built from `~/GithubRepos/zed` (on `develop`, no `assets/themes/zenith`), and its embedded asset path points into that checkout. With `CARGO_TARGET_DIR=~/GithubRepos/zenith/target` the same tests passed 32/32. A cold `zenith_ui` test build there used about 7 GiB.
- Mockup audit (`impeccable detect`): 4 token pairs failed WCAG AA; fixed in `tokens.css`, the UI-00 plan and `zenith_ui` (accent text `#8fb6ff`, agent `#ff8b55`, ok `#7cbf92`, high-contrast line number `#9aa2b2`). About 85% of the detector's flags are IDE-density false positives (padding, nested panels, 11px caps, severity stripes).

### 2026-12-02 (home machine)
- **Find in Files from the Project panel.** One 3-line hook in upstream `new_search_in_directory` (`project_panel.rs:4302`) forwards to Zenith's popup while `zed_actions::zenith_search::Active` is set, so the folder menu AND every `NewSearchInDirectory` key (JetBrains ⌘⇧F, vim `/`, "Search Inside" entries) reach it. `zenith_search::ReplaceInDirectory` now carries `replace: bool`. `open()` goes through `toggle_modal` and closes an open popup, so the handler rescopes an already-open popup of the same mode instead. Known gaps: `project_panel::ReplaceInDirectory` from the palette does nothing when `zenith.search.enabled` is off.
- **`directory_target` counts visible worktrees only.** A root named like one of its subfolders (`app/app`) plus a hidden worktree (a file opened from outside the project) widened the scope to the whole root. gpui test trap: hidden worktrees are held weakly, so a test must keep the `Entity<Worktree>` alive and assert `worktrees().count()` vs `visible_worktrees().count()` or it passes with the bug.
- **Center Items are keyboard-dead by default** (same as dialogs, see memory `gpui-dialog-keyboard-traps`): base keymap `tab -> menu::SelectNext` has no handler; add `zenith.json` blocks for the view context and `<context> > Editor`. `zenith_ui::move_focus` failed `tab_leaves_the_search_field` in the welcome view (cause not isolated); `DialogFrame` and the deploy dialog use it, so verify in a real window. `ListItem` has no `tab_index`: wrap rows in an id'd div. Never hard-code key hints: ⌘O is Go to Class under the default JetBrains keymap.
- **Tests green, app red:** a `#[cfg(test)]` method (`FindInFilesModal::is_replace`) used from non-test code compiled in `cargo test` and clippy; only `cargo check -p zenith` failed.
- **Context menus:** `CONTEXT_MENU_MIN_WIDTH` is 260; `wide_submenu_opens_on_the_side_it_fits` anchors at `left: 340` so the menu's right edge stays at 600 (assertion untouched).
- **Tooling:** an after-edit formatter hook reformats whole crates (different config from `cargo fmt`); check `git status` after every builder. Supercharger blocks `git stash drop`. A Bash hook for `caveman-blocks` failed exit 127 until `caveman-blocks hooks install` copied its binary.
- **Dependabot alert #3** (`qs` 6.7.0-6.16.0, medium, DoS in `qs.stringify` arrayFormat comma): dev-only, `script/danger/pnpm-lock.yaml` (upstream Danger CI tooling). Not fixed, not dismissed; fix would be a `pnpm.overrides` entry for `qs >= 6.16.1`.

### 2026-12-03 (home machine): UI-08 Welcome built, UI-09 chunk 9.1 built
- **State:** `ui/00-design-tokens` @ `224f5a0a87` (pushed) holds UI-08 chunks 8.1-8.5 and UI-09 chunk 9.1; `ui/08-welcome`, `ui/09-trust-restricted` and `feat/bundle-phpantom-and-tools-prompt` were deleted after `rev-list --count` / `git cherry` proved nothing was outside. `develop` does not have this work yet. None of it has been seen in a running app.
- **Trust dialog = hook + fork renderer.** `SecurityModal::render` has a 3-line hook that calls `SecurityModalRenderer` (a global set by `zenith_trust::init`); an appended 104-line block in `crates/workspace/src/security_modal.rs` adds the `zenith_*` accessors (same module, so private fields are reachable) and, from 9.4b, the `ZenithRunGate` global and `zenith_run_gate`/`zenith_refuse` helpers (the block is now longer than 104 lines). Every trust path must end in `SecurityModal::zenith_trust`; Esc, the toggle shortcut and Stay end in `zenith_stay` (fail-closed).
- **Scope rule (security, found by three Opus rounds, all after green gates).** The "Trust all projects in ..." checkbox must name exactly the folders it trusts, and must not be offered for a broad scope: `/`, a drive root, `/Volumes/<x>`, `~`, any ancestor of home (`/Users`, `/home`, `C:\Users`), or the shared home roots by name (`/Users`, `/home`, `/var/home`, `X:\Users`). `PathStyle::parent("/")` is `None`, so a label fallback `parent.unwrap_or(project)` turns a project at `/` into scope `/`. A ticked box that later disappears must be unticked before trusting (`trust()` helper). Upstream's hidden `trust_path_input` was not refilled by `refresh_restricted_paths`; `zenith_set_trust_parents` refills it on tick (fixes the MUST in plan UI-09).
- **Open security gap:** the modal's own home folder for a REMOTE project is private, so an ancestor of a remote home with a non-standard name is not detected. Closing it needs one more upstream accessor (owner decision).
- **Dialog claims vs code (security review):** tasks/debug in `.zenith/`, language servers and project settings are gated while restricted (`project_settings.rs:1476-1496`, `lsp_store.rs:539-576`). NOT gated: external ACP agents (`agent_servers/src/acp.rs`, no trust check) and Format with a project's own Prettier (`prettier_store.rs:711-722`), so the dialog says "Zed Agent skills" and "Formatting can still run a project's own Prettier". Run/Debug buttons are gated by 9.4; 9.4b (uncommitted 2026-12-12) adds a last-line gate at upstream `tasks.rs` and `debugger_panel.rs` (`ZenithRunGate`, registered by `zenith_trust/src/run_gate.rs`), 8 upstream sites in all.
- **9.4b review round 1 (Opus code + security, 2026-12-12): no MUST, no exploitable bypass.** 16 tests (the open-dialog test was dropped: `SecurityModal::on_before_dismiss` returns `Dismiss(false)`, so a toggle-close guard was a no-op); nextest 671 pass, clippy and `cargo check -p zenith` exit 0. Owner 2026-12-12: (a) APPROVED and built: 9th upstream site, `crates/debugger_ui/src/session/running.rs` `rerun_session`, 3-line hook + appended block, gates before the scenario `take()` only when the scenario has a build task (`zenith_refuse`); a refusal keeps the scenario, so a rerun after re-trust rebuilds; `rerun_session_with_a_build_task_is_refused` extended and sabotage-proven; plain restart stays ungated. (b) ACCEPTED, not built: no re-check after the PID picker/save step (~1217-1225); not exploitable. Lower confidence, unconfirmed upstream: single-file auto-trust (`trusted_worktrees.rs` ~599-616) lets a file dragged into a trusted window offer that folder's `package.json` scripts / cargo `build.rs`; task context building (`cargo metadata`, `rust.rs` ~1230) runs before the gate. Plan: `project-docs/plan/ui/UI-09-trust-restricted.md`.
- **gpui gotchas:** `ZenithDialog` key context and `tab_group()` must sit on the FOCUSED root, not an inner container, or the first Tab never matches. Enter on a focused `ZButton` is handled by the button, so it never reaches the root's `menu::Confirm`. `use_keyed_state` works from a modal's render for a scroll handle. Plugin install state: `ExtensionStore` status goes `Installing` -> `Installed` or back to `NotInstalled` (= failed); keep `pending`/`failed` sets and drop a stale `failed` id once status is not `NotInstalled`. `shift-backspace` bound to remove-from-list shadows editor Backspace: with a non-empty query dispatch `editor::Backspace` instead (build the action by name, no `editor` dependency).
- **Keymap test pattern:** load the real `default-macos.json` and `zenith.json` (`bind_real_keymaps`), not hand-written `cx.bind_keys`; hand-bound keys pass with the keymap file untouched. A whole-file load check needs the dev build (other crates' actions are unregistered in a crate's tests).
- **Gate lessons:** the fmt hook did not format a builder's new crate files; `cargo fmt -p <crate> --check` is red until `cargo fmt -p <crate>` is run. `git restore` is blocked for agents; the owner runs it for the 7 `zenith_ui` files and `open_choice.rs` that the hook dirties.
- **Screenshots:** one pushed feedback screenshot showed an unreleased plugin changelog and was removed (still in history; rewriting needs a force-push and the owner's word). Client project names in screenshots 05/07/08/10 are the owner's call.

### 2026-12-01 afternoon (work machine, UI-00 rounds 1-2)
- **Duplicate action names panic.** A test-only stub `gpui::actions!(zenith_ui, [FocusNextControl, FocusPreviousControl])` in `zenith_search` was harmless until `zenith_search` depended on `zenith_ui`; then 60 tests failed with "Action with name `zenith_ui::FocusPreviousControl` already registered" (`crates/gpui/src/action.rs:295-297`). Never stub another crate's action namespace.
- **`PathMatcher` matches by raw `starts_with` or globset** (`crates/util/src/paths.rs:903-920`). Escaping glob characters in a directory (`app/[slug]` -> `app/[[]slug[]]`) breaks the `starts_with` path, so a mask-less directory glob must be `"{escaped}/**"`.
- **Floating panels and `on_mouse_down_out`.** Menus and pickers opened from a floating dock paint outside its bounds, so an outside press must be ignored while the focus path has a `menu` or `Picker` key context (a plain `Editor` context is a text field). A closed dock must get no floating wrapper: an empty `.absolute().occlude()` div with a width is an invisible click-blocking strip.
- **GPUI test focus:** `window.focus(child)` in a test is undone at the next draw when the panel re-renders; use `workspace.toggle_panel_focus::<P>` (pattern at `workspace.rs:15619`).
- **gpui has no disabled-state accessibility setter** (`crates/gpui/src/elements/div.rs`); disabled controls are only dimmed and removed from the tab order. Needs an upstream change.
- **`rustfmt <file>` also rewrites the module files that file declares** (`mod x;`): run it on leaf files and revert churn in upstream files.
- **Gate scripts:** zsh does not word-split `set -- $c`, so `cargo test -p "workspace zenith_float"` failed as an invalid package name; write gate loops as bash scripts (`bash gate.sh`; a fresh file without `chmod +x` exits 126).
- **App build and launch:** a debug `cargo build -p zed` on a warm test target took 9 min and dropped free disk 41 -> 28 GiB. First launch of the 1.2 GB binary shows macOS "Verifying zed..." for a minute or two. `screencapture` from the terminal fails ("could not create image from display") without Screen Recording permission, so screenshots come from the owner.
- Supercharger blocks `git stash drop` and removing folders named `.claude`; the owner runs those with `!`. Shells run inside `project-docs/**` leave `.claude/` hook state there (now in `.gitignore`).

### 2026-12-01 evening (UI-00 app check: floating dock, minimap)

- **Floating dock wrapper** (`zenith_float_dock`, `workspace.rs`): beside the editor the dock row stretches the dock container; inside the absolute floating wrapper nothing does, so the panel shrank to its header. The container needs `h_full()`. The test now compares the panel's height with the wrapper's (`debug_selector` `zenith-floating-dock-panel-*`).
- **Deferred elements draw over modals.** The floating dock is a `deferred(..).with_priority(1)` child; `ModalLayer` is not deferred, so dialogs opened from the dock appeared under it. Fix: while `modal_layer.has_active_modal()` the dock is laid out at 0×0 (still mounted). `ModalLayer::show_modal` notifies, so the workspace re-renders.
- **Panels put `menu` in their own key context** (`ProjectPanel menu`, `OutlinePanel`, `GitPanel` adds it too). `context.contains("menu")` cannot tell a context menu from a panel. Use the innermost context's `primary()` entry: a `ContextMenu` is just `menu`. A focused terminal/list/rename field is not a popup.
- **Minimap**: font family and size are consts in `Editor::initialize_new_minimap` and `MINIMAP_FONT_SIZE` (`editor.rs:325`). Every `.ttf` under `assets/fonts/**` is loaded at startup, so a bundled font needs no code. The gpui test text system lists no fonts: check a bundled font's family by its UTF-16BE name-table bytes. Width = `max_width_columns` × editor em width scaled to the minimap size, not the minimap font's advance.
- **JetBrains base keymap** (our default) binds `cmd-shift-f` in `ProjectPanel` to `project_panel::NewSearchInDirectory`, which opens upstream's Project Search tab, not `zenith_search::FindInFiles`. The folder menu's "Find in Files…" does the same. Open gap.
- **Stale builds from backups**: restoring a file with `cp file.bak file` (or `mv`) after a fail-first edit can leave it with an mtime cargo considers already built, so tests run the old code. Restore by rewriting the file (python/sed) or `touch` it afterwards.
- **`cargo sweep` frees nothing here**: `target/debug` now holds `build/<crate>/…` (new build-dir layout, no `deps/`), which sweep does not read ("Cleaned nothing" at 57 GiB). Disk fell 41 → 19 GiB over a day of workspace/editor test builds and 5 app builds.
- **The dev binary hands off to a running instance** ("zed is already running"), including the installed `/Applications/Zenith.app`. Before an app check, confirm with `ps -axo pid,lstart,comm | grep MacOS/zed\|debug/zed` that the running process is `target/debug/zed` and started after the build.

### 2026-12-03 (work machine): beta 0.2.0-beta.1, updater, light theme
- **Upstream updater, two layers.**
  - `.cargo/config.toml` `[env] ZED_UPDATE_EXPLANATION` (since `9359dfe882`) is compiled in via `option_env!`, so `auto_update::init` never starts polling. CI also sets it; a CI value wins, because `[env]` has no `force`.
  - `f0fe42798a` adds `zenith_updates_blocked()` (`!cfg!(test)`) guards in `check`, `poll`, `update`, `release_notes_url` and `auto_update_ui::view_release_notes_locally`, and hides the `auto_update` palette namespace.
  - Still open: remote dev's `get_release_asset` downloads Zed's remote server from Zed's cloud (UI-13 13.6). The edit-prediction "Update Zed" link (`zeta.rs` ~675).
- **Pre-existing hang:** `auto_update::tests::test_auto_update_downloads` spins forever, because the config `[env]` line stops polling, so status never leaves Idle. The owner approved `#[ignore]` with a reason (queued).
- **Code lens column:** upstream pads the lens with `cx.em_width` (ink width of `m`), but columns use the advance width. Use `em_advance` from the editor text style (`1f09ff9446`).
- **Light themes:** Zenith tokens without a theme key (`BG_FIELD`, `WARN_SOFT_2`, `ACTIVE_GHOST`) drew dark fields. Token fns now resolve from `cx.theme()` (`dedf4ee3b3`). Badge agent/err tones and Welcome amber are still fixed colours (unchecked contrast).
- **Search box clip:** `ButtonLike` defaults to 22 px, so a 28 px box overflowed the bar. Set `.height()` explicitly (`de4ce0350e`).
- **Splash setting:** `zenith::show_splash` runs before `settings::init` (`main.rs:497` vs `:502`), so `zenith_splash` reads `paths::settings_file()` itself with the lenient parser.
- **Disk:**
  - `target/debug/build/<crate>/<hash>/` keeps every old hash: 83 GiB, up to 30 hashes per crate.
  - Deleting all but the newest 2 hashes per crate (list: `for c in */; do ls -t "$c" | tail -n +3; done`) freed 67.5 GiB. Cargo rebuilt only what was needed.
  - `cargo sweep` does not see this layout.
- **Shells and gates:** zsh passes `$pk` as ONE argument (`-p "a -p b"`, invalid package name). Build `-p` lists as bash arrays in a script. `workspace pane::tests::property_test::single_pane_navigation` times out at 60 s under the full parallel gate and passes alone in 17 s.
- **Supercharger:** a git worktree outside the project root (`../zenith-<topic>`) is read-only for agents (abs-path guard). Parallel builders need `.supercharger.json` `additionalRoots` (owner, not set).
- **Repo:** `develop` tracks old `.claude/handoff-*.md` files, so an untracked handoff with the same name blocks `git checkout develop`. Merge develop into the working branch and fast-forward develop/main by push instead.

### 2026-12-04 (home): fonts, icons, rail, shadow
- **Bundled fonts never reach CoreText** (history: upstream's gpui handles this itself since the 2026-12-24 merge, and our patch is gone). `gpui_apple` `add_fonts` only fills font-kit's `memory_source`; a cascade entry built from a family name alone matched nothing, so terminal Nerd glyphs rendered as LastResort `[?]`. Fixed: `AppleTextSystemState::bundled_fallback_descriptor` (appended at end of `text_system.rs`) hands CoreText the in-memory font, picked by the primary's bold/italic traits (never `fonts().first()`: font-kit keeps insertion order, so that is the Bold face). Glyph coverage gate: `cargo nextest run -p zenith_ui bundled_` (macOS only; covers `bundled_nerd_font_has_the_prompt_glyphs`, `bundled_fallback_resolves_private_use_glyphs`, `bundled_fallback_face_follows_primary_weight` in `crates/zenith_ui/src/font_fallback_tests.rs`; run after any prompt/terminal glyph change).
- **Icon-theme file icons are raster images** (`Icon::from_path`, `crates/ui/src/components/icon.rs`); `.color()` does nothing for them, only for embedded `icons/` SVGs. Light themes get a popup-coloured chip behind them (`file_icon_chip`, `zenith_search.rs`).
- **Picker hover moves the pick** unless `select_on_hover()` returns false (`picker.rs:210`); Search Everywhere/Recent Files return false.
- **Right rail open item:** wash + focus border live in an appended helper block in `workspace/src/dock.rs`; `ButtonStyle::Transparent` removes the keyboard focus indicator (focus-visible paints the hover fill), so use `OutlinedCustom(transparent)` + `hover_background(transparent)`. Right-click is dead on the wash's 2/4 px padding strips (accepted).
- **Dialog shadow:** a wide blur (0 12 32) showed a rectangular ghost edge over the dimmed backdrop; the one shadow (`shadow_popup`) is now two tight layers (reach about 16 px). Cause of the edge unproven.
- **Disk:** after sweeping old build hashes again the tree sits at ≈44 GiB; a bundle needs ≈27 GiB.
- **Builders and disk (2026-12-05):** a private `CARGO_TARGET_DIR` per builder plus three parallel builders took free disk from 43 to 8.7 GiB. Builders use the shared `target/` (its lock serialises builds); with no cargo running `rm -rf target/debug` frees about 65 GiB.
- **Combined `cargo test -p zenith -p zenith_menus -p zenith_ui -p zenith_welcome`** fails to compile `recent_projects` (E0004, `RemoteConnectionOptions::Mock` only exists with `remote/test-support`, which feature unification turns on). Run per package.
- **Action names:** the install-CLI action is `cli::InstallCliBinary` (declared with `actions!(cli, …)` in `crates/install_cli`), not `install_cli::…`; `zenith_menus` pins it with a test against the real action. `install_cli` is not compiled on Windows.
- **Focus ring:** upstream `border.focused` is about 1.7:1 on the Driftwood page; Zenith overrides it (Driftwood `#538af9`, One Light `#4f56c9`) and `zenith_ui::focus::ring_accent` lifts any theme's ring to 3:1.
- **Debugger env leaks (upstream):** `CopyDebugAdapterArguments` copies the whole shell environment and `.env` values; a failed launch prints `configuration.env` to the Debug Console. Fixed by one redaction helper in the `dap` crate; check `git log` for the commit.
- **Recovering a blocked agent report:** parse `tasks/<agent-id>.output` (JSONL) and take the last assistant `text`/`SubagentHandback` blocks; do not pick "the longest text containing MUST" (that selects the injected CLAUDE.md context). `subagent-report.sh` only lists reports that were saved.
- **Debugger env redaction (2026-12-05):** `DebugAdapterBinary::redacted()` (in `dap/src/adapters.rs`) covers `envs` and `configuration["env"]` as object, array or string; the clipboard copy and launch-failure console line use it, Debug prints names only. Left on purpose: `dap/client.rs:135` debug-level request log and the `debugger_tools` RPC view still show `launch` env; `environment` name/value arrays (C#) are not redacted; `to_proto`/spawn keep real envs.
- **Install CLI (2026-12-06):** `app_menu.rs` DROP list contained `INSTALL_CLI`; it matched nothing while the constant held a wrong name, and removed the app-menu item once the name became `cli::InstallCliBinary`. The item now stays; Tools keeps "Create Command Line Launcher…". A test goes through `crate::app_menus` with the real action.
- **ZButton hint layout:** a button with `key_hint` is a ghost row (opacity 0, fixes the width) plus an absolute centred overlay; the `-hint` debug selector sits on the ghost, so use `HintOpacity` to see the drawn hint. A full-width dropdown trigger `text_center`s its content: label boxes need `text_left()`.
- **PHPantom stale path:** Zed spawns whatever `lsp.phpantom.binary.path` says when a PHP buffer opens, before any notice can run; `handle_missing` now clears a missing Zenith-written path and restarts, and shows the notice only for user-set paths. The first spawn in a session can still fail (needs an upstream hook).
- **Release traps:** an `until s=...; case ...; do` loop exits at once (case returns 0); macOS `sed -i` needs `''`; `touch` a file after restoring it with `cp` or cargo reuses sabotaged artifacts; the updater lists published releases only.


## IDE server consent (2026-12-06)

- **`ModalLayer::toggle_modal`:** the same modal type hides the open one; a modal that refuses dismissal blocks a new one (`modal_layer.rs:153-176`, `234-250`). The consent queue must not rely on toggling a second modal over the first.
- **Double lease:** never call `workspace.update` from inside a `register_action` handler; it panics (the workspace is already leased while the handler runs).
- **AlertDialog live region:** `AlertDialog` has no live-region API in gpui; re-announce a swapped prompt by focusing the dialog root, then the button on the next frame.
- **Untrusted client names:** client-reported names (`clientInfo.name`) are untrusted; consent keys bind the roots and the name only.

## IDE server diagnostics and openFile (2026-12-06)

- **Bare `open_buffer` sends no `didOpen`:** it applies stored diagnostics without `didOpen` (`lsp_store.rs` `initialize_buffer`), so `getDiagnostics` can read a file without waking its language server.
- **`FakeFs` cannot create FIFOs:** its metadata `is_fifo` is always false, so a FIFO guard has no test.

## Plan 06 engineering notes (2026-12-06, zenith_ide_server)
- `private_files` is an `ExtendingVec<String>`: project-local settings can add globs but never remove the user's or default ones (`settings_content.rs:1584`, merged in `settings_store.rs:1484`). Pinned by `project_cannot_remove_private_files`. `file_scan_exclusions` semantics (replace vs extend) were being checked when the session ended: verify before relying on it.
- futures `mpsc`: each sender has one guaranteed slot plus the shared buffer; a send past the buffer parks that sender. A connection loop must therefore never `await` a send to a shared queue inside a socket arm (use `try_send`, answer a -32000 "busy" error); the one exception is the single `Call::Hello` per connection.
- A connection that waits on a reply must keep servicing ping/Close: hold pending replies in a `FuturesUnordered` inside the `select_biased!`, never `answer.await` in an arm.
- Revocation must be sampled when consent is REQUESTED (before `Call::Hello` is sent), not when the answer is read: a client that stops reading (write backpressure) can delay the read arbitrarily. Check the generation at the top of every loop iteration and when the decision is read. Pinned by `forget_between_answer_and_read_serves_nothing`.
- `Workspace::test_new` leaks a strong ref, so a release test must also call `window.remove_window()`. gpui tests that use real sockets need `cx.executor().allow_parking()`; sleeping polls (5 ms) are the only real-time use.
- `Fs::canonicalize` is async; `FakeFs` follows symlinks but cannot create FIFOs (`is_fifo` is always false); `ProjectPath` is `Ord`; `Project::find_project_path` strips the prefix textually (never trust it for containment: canonicalise both sides).
- A consent decision id must never repeat across server restarts (a stale modal click would approve a different client): keep `next_id` on the long-lived entity.
- A modal that refuses dismissal blocks `toggle_modal` of any new modal; `toggle_modal` of the same type hides it. Never call `workspace.update` inside a `register_action` handler.
- `AlertDialog` has no live-region API in gpui; re-announce a swapped prompt by focusing the dialog root, then the button on the next frame.
- `Url::parse` normalises `%2e%2e`: decode the uri once and let `resolve` refuse `..` BEFORE any URL parsing.

## 2026-12-07 engineering findings (plan 06.7, UI-56 56.4)
- **Worktree bundles need their own `target/`:** `script/bundle-mac` uses a relative `target/`, so a worktree builds cold there (about 1 h 30 on this machine).
- **Prod bundle from a worktree:** `ZENITH_SKIP_REMOTE_SERVER=1 script/bundle-mac` produced `target/aarch64-apple-darwin/release/dmg/Zenith.app` and `Zenith-aarch64.dmg` (98 MB, ad-hoc signed). Version string was 1.32.0 because `ZENITH_VERSION` was unset.
- **Nextest limit:** two PBKDF2 envelope tests in `zenith_settings_sync` can hit nextest's 60 s limit under load; they pass with `cargo test`.
- **Secrets scanner:** the Supercharger scanner flags test fixtures with credential-bearing URLs (the `github.rs` allowlist tests). Expect a block; do not work around it.
- **56.4 gate lessons:** one shared `Arc<Transport>` per process (the `RateGate` lives in it; `Transport::new` is pub, the rule is only a comment); `CheckedGist` is consumed by value so an unchecked gist cannot be written; `RemoteChanged` means re-fetch and re-merge with bounded retries, never an unconditional write. Details: `plan/ui/feedback/2026-12-07-ui56-56.4-brief.md`.
- **06.7a/b:** a diff view's show/close callbacks run inside `IdeServer.update`; calling it again synchronously double-leases and panics. Details: `plan/ui/feedback/2026-12-07-plan06-06.7-brief.md`.

## Terminal restore (2026-12-07, plan 38)
- **Eager restore cost:** `TerminalPanel::load` -> `restore_serialized_state` -> `deserialize_terminal_panel` joins every saved terminal; each `TerminalView::deserialize` calls `create_terminal_shell`, so all shells start at launch even with the panel closed. Only the folder and the custom title are saved (`TerminalDb`), never the scrollback.
- **Display-only terminal:** `TerminalBuilder::new_display_only` makes a terminal with no process (`pid()` is `None`); `Terminal::write_output` prints into it, ANSI included.
- **`set_terminal` is the lazy pattern:** `TerminalView::set_terminal` swaps a live terminal into an existing tab (as task rerun does); a tab can start as a placeholder and get its shell on first focus. Call `focus_in` after it so the new terminal knows it is focused.
- **Restored item ids are new:** a restored view gets a new entity id, and `cleanup` deletes rows of old ids, so a placeholder must save folder and title under its new id or the next restart loses them (the `terminals` table has a foreign key to a saved workspace row).
- **`off` side effect:** with nothing restored, `cleanup` deletes every saved terminal row; switching to `when_opened` later starts without folders.
- **Default (2026-12-08):** unset `zenith.terminal.restore` is `when_opened` (was `off` for one day).
- **Test-support default:** an unset `zenith.terminal.restore` is `at_startup` under `test-support`. A production build that enabled `terminal_view/test-support` would silently default to `at_startup`.

## Run gate scope in Restricted Mode (owner decision 2026-12-08)
The title-bar Run, Debug and Rerun buttons, the Zenith menu items and `RunScratch` refuse in Restricted Mode and open the trust modal (commits 3e015e3380, 4b3b59f5f7). The upstream routes stay ungated by owner decision: ⌘⇧R `task::Spawn`, ⌘⌥R `task::Rerun`, F4 `debugger::Start`, F5 `debugger::Rerun`, the gutter run buttons, the tasks modal and the debug panel. Reason: a project's own `.zed/tasks.json` and `debug.json` are not loaded while the worktree is untrusted, so only global or language tasks the user starts themselves can run in a restricted folder. Release notes must say "Run is off in Restricted Mode" refers to the title-bar controls. Known low-risk gap: a scratch directory set inside a repo (`zenith.scratches.directory`) is not gated when `use_project_cwd` is off.

## 2026-12-08 engineering notes (UI-first day: rails, terminal, agent tab, settings rows, prod bundles)
- **Prod bundle worktree traps.** `script/bundle-mac` rewrites `Cargo.lock` inside `.worktrees/prod-build`; the next `git checkout --detach <sha>` there then ABORTS and the bundle silently rebuilds the OLD commit (cost one 30-minute build). Fix: restore the committed lockfile first (`git checkout -- Cargo.lock` in the worktree; the owner runs it, Supercharger blocks it for agents), then checkout. NEVER `rm Cargo.lock`: cargo re-resolves every dependency (2026-12-08: rust-embed 8.11 to 8.14 broke `settings`, bundle failed rc 101). Compare `git log --oneline -1` there with the intended commit BEFORE announcing a build. The app is `target/aarch64-apple-darwin/release/dmg/Zenith.app`; verify content with `strings -a .../Contents/MacOS/zed | rg -c -F "<new UI string>"`. `/Applications/Zenith.app` can hold a stale build (binary mtime shows it); all builds report version 1.32.0 until `ZENITH_VERSION` is set. Incremental bundle with a warm worktree target: 30-80 min.
- **User settings can hide a default change.** The owner's `~/.config/zenith/settings.json` links to `~/GithubRepos/zed-config/config/zenith-settings.json` and pinned `"theme": {"dark": "Driftwood"}`: a new default theme is invisible until that key is removed.
- **Disk.** Three parallel builders plus a release bundle took the disk from 99 to 4.7 GiB in hours. Safe prune only when NO cargo/rustc runs: `rm -r target/debug/incremental` (regrows to ~25 GB) and, for each `target/debug/build/<crate>/<hash>` dir, delete all but the 2 newest by mtime (frees 50-70 GB). Never prune the prod worktree's `release/dmg` (it holds the app the owner runs).
- **Terminal restore (plan 38).** Default is `when_opened`. With `off`, an OPEN terminal panel still starts one fresh shell (upstream `finish_restoration`/`set_active`), `cleanup` deletes saved terminal rows, and each editor-area terminal logs one ERROR. A stuck "Starting terminal…" overlay seen on `off` could not be reproduced in tests (likely a slow `zsh -l` environment capture, ~1 s per project, once 13 s): note whether it clears if it reappears.
- **Claude Code terminal title protocol (capture of v2.1.337, 33 OSC 0 titles + 1 OSC 7501 query, 34 BEL bytes all OSC terminators).** Initial `Claude Code`; idle `✳ <name>`; working `◐`/`◑` alternating (treat ◐◑◒◓ as working); session name generated after the first prompt; exit resets the title to the EMPTY string; Claude sends `ESC ] 7501 ; ? BEL` then DA1 `ESC [ c` and falls back to glyph titles when 7501 is unanswered; no real bells. Unverified: permission-prompt glyph, `/rename`, Codex/Gemini. Upstream shows OSC titles only in breadcrumbs (`UpdateBreadcrumbs`), off in Zenith, so the tab never showed them before `zenith_agent_tab.rs`.
- **`has_bell` is not just a dot.** Upstream `is_dirty` reads `has_bell`; a dirty terminal joins `Workspace::save_all_internal` `remaining_dirty_items`, so 2+ dirty terminal tabs trigger the "save all changes" prompt on Quit and Close All. The agent tab therefore keeps Waiting in its own `Tracked` map and never touches `has_bell` (test `waiting_agent_tab_is_not_dirty_and_never_prompts_on_close`). Focus tests: `contains_focused` ignores window activity, so also require `window.is_window_active()`.
- **Rails.** `workspace::dock::rail_width(cx)` is the single source (40 px with `zenith.rails.labels` off, 60 on); `RailLabels` is set at init before any window, so there is no startup flash. `zenith_float_dock` still subtracts rail width when rails are disabled (pre-existing).
- **Settings rows.** `render_settings_item_layout` in `settings_ui.rs` is now a one-statement delegation to `zenith_pages::item_layout` (upstream body deleted): port upstream edits into `item_layout`. Project badge stays amber (`Tone::Warn`): orange is reserved for agent work.
- **Settings dropdowns.** `components/dropdown.rs` is no longer used: `EnumVariantDropdown` comes from `zenith_pages/select.rs`. Port upstream fixes there. The same goes for `TreeViewItem` in the sidebar (`zenith_pages/nav.rs`) and the file buttons (`zenith_pages/header.rs`).
- **Agents and tooling.** Reviewers/builders often hit turn limits without a report: resume with SendMessage and demand the report. The permission classifier refuses a commit+push in one command; push as its own command on the owner's word. A command blocked by a hook can leave the shell on the wrong branch: check `git branch --show-current` (a WIP commit landed on the main branch once; fixed with `git branch wip/... HEAD` + `git reset --keep HEAD~1`). The Supercharger secrets scanner flags credential-bearing URLs in tests (`github.rs` allowlist cases); they are fixtures. Shared scratchpad files (`sab.py`) get clobbered by parallel agents: use per-agent subfolders.
- **gh defaults to upstream (2026-12-09).** In this checkout `gh workflow run` and `gh run list` target `zed-industries/zed` unless you pass `-R wp-sigmadevs/zenith`. A manual DMG check build is `gh workflow run build-mac-dmg.yml -R wp-sigmadevs/zenith --ref <branch> -f profile=release-dmg-test` (artifact only, no release).
- **A sabotage test must exercise the fix.** A regression row that passes with the fix removed proves nothing (the `//` comment on a `*` line row passed until the cursor sat inside the comment). Run the sabotage and read which test failed.
- **Terminal ZDOTDIR trap and gutter bypass (2026-12-09).** Zenith's private ZDOTDIR sends zsh history to Zenith's own dir via macOS `/etc/zshrc`; the p10k `*N` marker means stashes. `set_custom_context_menu` does not cover the editor gutter menu. Both: `project-docs/plan/ui/feedback/2026-12-09-owner-asks-plans.md` §2 and §4.
- **Quit guard coverage (2026-12-09).** `terminal_view/zenith_agent_tab/quit_guard.rs` + `workspace::ZenithCloseGuard` ask before Quit, Restart or Close when a terminal is busy, once per workspace (N busy workspaces in a window give N prompts; the asking workspace is activated first via `Event::Activate`). Not covered: terminals hosted by the agent panel (`agent_ui` TerminalView, `agent_panel.rs` ~:2212/7057/10125), because `agent_ui` depends on `terminal_view`; a future fix is a provider list that `agent_ui` registers. Since 2026-12-30 (`2b1ebb3383`) it reads the program fresh through `close_guard::busy_program`, the check of the tab question: tasks in the center, scripts run by a shell, sudo and full paths count too. Upstream's own save question skips terminals now, because they have no file to save. Whether an agent works still comes from its tab title, but a program that is no agent counts whatever the title says (`853f255532`). Moving a tab to another pane also emits `RemovedItem`, so code that listens for closed tabs must check that the tab is really gone; a shell whose start folder is missing starts elsewhere without an error (`chdir` failures are ignored).

### 2026-12-10 (work): Search Everywhere 14.3, Recent Files 16.1, menu bar B1/B2

- **Picker `List` recounts rows only when a search finishes.** The old "files first, symbols later" step showed nothing until the language server answered. `zenith_search` now caches LS symbols on the delegate (`symbol_cache`, `symbol_task`) and refreshes once when they arrive; `SYMBOL_WAIT_CAP` (2 s) ends the Enter wait for a slow server.
- **Worktrees do not read ignored folders.** "Include non-project items" cannot find `vendor/…`; a project root ignored by a parent repo's `.gitignore` marks every entry `is_ignored`, so in-project symbols need the `root_entry().is_ignored` fallback `search_files` already had.
- **`FindInFilesModal::set_query` is no longer `#[cfg(test)]`** (1-line change in `find_in_files.rs`, the only way to seed the query from the empty-state button).
- **Keymap tests must load the real bindings.** The base keymap binds context-less `tab: menu::SelectNext` / `shift-tab: menu::SelectPrevious`, which run BEFORE a key listener inside the Picker. A test with only `enter` bound passed while Tab was broken. A binding in a key context ties in depth with the context-less one and the later-loaded file wins (`gpui/src/keymap.rs:216-218, 274-280`; load order base, `zenith.json`, vim, overrides, user in `zed/src/zed.rs:2392-2417`). Fix pattern: wrap the control in a key context (`RecentFilesSwitch`) and bind in `zenith.json`.
- **A `track_focus` div focuses itself on ANY-button mouse-down** unless `window.prevent_default()` ran (`gpui/src/elements/div.rs:2876-2887`); use `.on_any_mouse_down`, not `MouseButton::Left`. Bubble order: children run first.
- **Menu action names from plan docs were wrong:** `workspace::ToggleFileFinder` is `file_finder::Toggle`, `workspace::DeploySearch` is `pane::DeploySearch`. `zenith::every_menu_action_name_resolves` now also covers `zenith_menus::alternate_action_names()`; run every new menu name through it.
- **Bangla/complex scripts break in the terminal** because runs are shaped with `force_width = cell_width` (`terminal_element.rs:168`, `line_layout.rs:737`). Queued: HANDOFF §4 `0e`.
- **`security_modal.rs` stays uncommitted** (owner's diff); a formatter hook may touch it when workspace files are edited: stage by path.

### 2026-12-11 (home): UI-16 16.2/16.3, UI-15 15.1-15.4 (zenith_search). Found by builders/Opus reviewers; not yet seen in the running app

- **An editable preview must never be a Tab stop.** Tab inside the Find preview editor indents the real file and closing the popup saves it (`on_before_dismiss` → `save_preview`). UI-15 D6 originally listed the preview in the Tab cycle; removed (`f8271e529a`). Same rule for any auto-saving editor in a popup.
- **Preview `Editor::for_buffer(buffer, None, ..)` (no project)** stops language-server `didOpen`/`didClose` while arrowing through closed files and makes `deploy_context_menu` return early (`editor/src/mouse_context_menu.rs:185`), so a right-click cannot move keyboard focus into a menu. Costs: no git gutter markers, inlay hints or semantic colours in the preview.
- **A fix that clears nothing but keeps old content under a new header is a bug:** the header is driven by `wanted`, the editor by `preview`. Clear `preview` at once when the target changes (16.2 R2).
- **`Workspace::persisted_recent_navigation_history` is private and re-adds files**, so `Pane::remove_navigation_history_paths` alone does not remove a file from Recent. 16.2 uses a session-only `HiddenRecent` global; a restart lists the file again. A real fix needs a public method in `crates/workspace/src/workspace.rs` (owner call).
- **Click vs keyboard selection in a `uniform_list`:** a click must not scroll (the list moves under the pointer and the second click of a double-click misses). Keep `select()` (scrolls, reveals the file header) for keys and a separate `pick()` for clicks (`c63b406d55`).
- **`uniform_list` rows must share one height:** group and hit rows are 26 px (board 24) because `ROW_HEIGHT`/`FOOTER_HEIGHT` are shared with `popup.rs` min-height maths and `usages.rs`. Footer stays 48 px (board 34).
- **Menu picks move focus** to the box they edit (mask editor after a history pick, query or directory field after a scope pick): a `ButtonLike` with `track_focus` keeps focus on itself after its popover closes (`popover_menu.rs` restores focus only while the menu still holds it).
- **Focus rings:** use `is_focused && window.last_input_was_keyboard()` (gpui sets the mode on KeyDown/MouseMove/MouseDown); a mouse press on the splitter never focuses it (`prevent_default`).
- **Search scopes:** Libraries = `SearchQuery::{text,regex}(.., include_ignored = true)`; Open Files and Changed also need `include_ignored = true` (the buffer-set search drops a buffer whose worktree entry `is_ignored`, `project/src/project_search.rs:680-686`). `DeploySearch` has no buffer set, so those two scopes cannot hand off to a Find tab; building `included_files` from paths hit three bugs (unbalanced `{` swallows later globs because `split_glob_patterns` counts braces inside `[...]`, `[!]`/`[^]` first-char classes are invalid, same-named worktree roots widen Replace All). Always send `included_files: Some("")` from a hand-off so a reused tab drops old includes; send `include_ignored: Some(false)` too.
- **Changed Files scope:** `repositories → cached_status → repo_path_to_project_path`, keep modified/new/conflicted, drop deleted/ignored, cap 200 (menu and pill show "200+"); `git status` runs with `--untracked-files=all` so an un-ignored build dir floods the list.
- **fancy_regex errors:** `SearchQuery::regex` reports fancy_regex text ("Parsing error at position N: Opening parenthesis without closing parenthesis"), not the `regex` crate's "unclosed".
- **gpui tests:** keyboard-driving a real `ContextMenu` does not work (test via the pick handlers); a 200-char file name wraps instead of overflowing in the test font (use 2000 chars and assert height); `shutil.copy2` restore keeps old mtimes so the next cargo run uses a sabotaged binary: always `touch` after restoring.
- **`cargo test -p zenith_agent_review` alone does not compile** (`recent_projects`, non-exhaustive `RemoteConnectionOptions::Mock`, pre-existing); add `-p zenith_title_bar`.
- **Agent tag source:** `zenith_search::agent_files::set_agent_buffers_source(fn(EntityId, &App) -> HashSet<BufferId>)` is filled in `SearchEverywhere::new`, so it is stale after a tab switch or Keep/Reject while the popup is open. `collections::HashSet` is `FxHashSet`; the delegate uses `std::collections::HashSet`.

### 2026-12-13 (work): Bangla in the terminal (`47d3486fee`, not yet seen rendered)

- **`force_width` breaks Indic scripts.** `BatchedTextRun::paint` shapes with `Some(cell_width)` and `apply_force_width_to_layout` (`gpui` `line_layout.rs:779-802`) places glyphs by glyph count, one per cell. Conjuncts merge cells, pre-base vowels are drawn before their consonant, and the fallback font is wider than a cell. Thai survives because it is about one glyph per cell (upstream tests it).
- **Fix:** `is_complex_script` (U+0900-0DFF, 1000-109F, 1780-17FF) in `terminal_element.rs`; `force_width_for` skips the force for such runs; the batch splits where the class changes, so Latin text such as `.txt` after a Bangla name stays on the grid. Thai/Lao/Arabic/CJK stay forced. `layout_grid` also feeds `repl/src/outputs/plain.rs`, so REPL output changes too.
- **Limits:** unforced runs use natural advances, so the cursor and selection can drift inside a long word and the block cursor probably shapes the lone char (cursor and IME call `shape_line` with `None`). The hook-1 call has no headless test: only a render checks the paint. Merge hot spot at the beta.4 sync. Upstream issue search done 2026-12-14: no upstream fix.
- **Owner DMG check 2026-12-14 (build of `2a0f30da16`):** conjuncts render joined, but a `.` right after a Bangla word is not seen (`printf 'আমার.txt'` shows "আমার txt"), and clicks and selection drift on Bangla text. Likely cause (Opus plan, not yet proven in a render): `unicode-width` 0.2 gives Grapheme_Extend vowel signs such as া (U+09BE) zero width, so `আমার` takes 3 grid cells (pinned by `layout_grid_splits_batches_for_bangla_text_followed_by_dot`, `2c73e494fd`: `[("আমার",0,3),(".txt",3,4)]`) while it is painted at its natural width (about 3.6 cells), so the last letter covers the dot. Probe: `printf 'আমার\e[31m.\e[0mtxt\n'` (a red dot over the last letter confirms it). Correction to the entry above: the test text system is not a no-op for layout (each BMP char is 0.6 × font size wide); only rasterizing is.
- **Plan (not built): per-cluster placement** in `terminal_view`: split batches per grapheme cluster (unicode-segmentation, already a dependency), shape each at its start column and shrink to fit its cells (minimum scale 0.7), one-cell cursor on complex-script chars; 5 upstream lines (today 6), helpers move to `terminal_element/zenith.rs`. Rounds R0 (test, done), R1 split (T2), R2 fit, R3 cursor, after the beta.4 sync. Double-click word select needs no code (alacritty semantic selection takes a whole Bangla token; it fails only because the click lands on the wrong cell). Click-to-move-cursor in the prompt (a Warp feature) is feasible (arrow keys by column delta, guarded) as a separate plan. The duplicated characters seen once on a zsh prompt line ("pripripri…") are probably zsh counting widths differently from the grid; probe `s=আমার; print ${(m)#s}` (3 agrees with the grid, 4 does not); no renderer fix.

### 2026-12-14 (home): menu bar B4 R3-R6, B5 R1, alert reachability

- **Plan-doc action names are unreliable; grep each one.** UI-07b had `workspace::GoBack/GoForward` (real: `pane::GoBack/GoForward`, declared in `actions!(pane, ..)` at `crates/workspace/src/pane.rs:281`; `workspace` only re-exports), and the B5 plan found `task::Spawn`, `debugger::*` (not `zed::`/`editor::`), `pane::CloseActiveItem`, `pane::Split*`, `zed::ShowWelcome`. A wrong name silently drops the row (`build_action` Err), so only `every_menu_action_name_resolves` and the `UNLINKED` list stand between a typo and a missing menu item. 16-19 names (zed binary, `debugger_ui`) are grep-verified only.
- **macOS greys handler-less menu rows itself; Linux/Windows do not.** `gpui_macos` validates each row with `is_action_available` (`platform.rs:432-454`, NSMenu autoenable stays on). `title_bar/src/application_menu.rs` only passes the stored `disabled` flag. So `bar_items::gate` sets `disabled` for `zenith_search::*` (search off) and `zenith::JumpToNavigationBar` (navbar off at startup, `NavbarAtStartup`; the handler registers only at init). A `disabled=true` row that has a handler still shows enabled on macOS. `flatten.rs` ORs the flag through. `claim()` runs after `gate()`, so a gated action that gains an upstream copy would lose its grey (latent).
- **A sabotage must fail at the assertion under test.** Disabling `claim()` entirely failed `bar_items_follow_phpstorm_order` at the File shape (`tests.rs:882`), long before the six-name `count_of` loop; a targeted claim skip failed at the View shape instead, which proved the fix. Check the failing line, not just red.
- **`rsa` 0.9.10 (Marvin) is not exploitable here:** the one private-key decrypt is `crates/rpc/src/auth.rs:75` (sign-in callback, fresh 2048-bit key per sign-in, one decrypt, `client.rs:1444,1526,1538`); `sqlx-mysql` (collab, not shipped) only encrypts. No 0.9-line patch; a 0.10 bump would not clear it (`sqlx-mysql 0.8.6` pins 0.9) and needs an upstream API port. `qs` 6.15.3 comes only from `script/danger` (`danger@13` -> `@gitbeaker`), never run in CI. Dismissal recommended, not done.
- **Upstream search:** no zed-industries/zed issue matches the Bangla terminal bug (`gh search issues`); nearest #46028, #62901.
- **B5 R1 fixture:** `full_upstream()` in `crates/zenith_menus/src/tests.rs` is a hand-kept mirror of `crates/zed/src/zed/app_menus.rs`; it drifts if upstream changes rows. `each_action_appears_once_outside_tools` passes at HEAD in all 8 (keep_zenith x ai_disabled x search_on) combos.

### 2026-12-14 (late): B6/B7 audits, Send to Claude Code (06.10)

- **A toast's autohide timer is detached and dismisses by id** (`crates/workspace/src/notifications.rs:177-187`, fixed 5000 ms, nothing cancels it). Showing a second toast under the same `NotificationId` does not cancel the first timer, so a short toast followed by a notice that should stay gets dismissed when the old timer fires. Notices that stay need their own id (`NotificationId::composite::<T>("stays")`) and the handler dismisses both ids before showing (`zenith_ide_server::server::mention_toast_id`, test `a_stale_autohide_timer_does_not_cut_a_later_long_notice_short`, `f7da4d798d`).
- **The upstream default toast is 5 s**, too short for a message that says what to do next; those messages drop `.autohide()` (`mention_autohide`). Toasts get a close button by default (`MessageNotification`, `show_close_button: true`).
- **Glyph audit `KNOWN` rows are keyed by menu path.** Renaming or nesting a row (B7 moved "Open Recent…" under an Open Recent submenu as "Manage Projects…") silently breaks `zed::zenith_glyph_audit::bar_shortcuts_run_the_action_they_sit_beside`; it was red from B7 (`94bf5d2376`) to `ec704821a7` because B7 ran only `zenith_menus` and `zenith` gates. After any menu row change also run `cargo nextest run -p zed zenith_glyph_audit`.
- **`DisableAiSettings::get_global(cx).disable_ai`** is the global switch (`project` crate); the menu bar and `send_mention` read the global only, a per-project `.zed/settings.json` value is not seen. The editor context menu uses the per-buffer `is_ai_disabled_for_buffer`; the two can disagree.
- **A menu row cannot know about a handler at build time.** The bar is built without a focus, so a row for an action only registered on local workspaces (`SendToClaudeCode`) is greyed natively on macOS but shows live on Linux/Windows in a remote workspace. The editor context menu does know (`window.is_action_available` in `state()`), so it hides the row. A real fix needs a global marker like `zed_actions::zenith_search::Active` (upstream-file touch).
- **Palette name of an action** is `humanize_action_name`: `actions!(zenith_ide_server, [ApproveConnection])` shows as "zenith ide server: approve connection". User-facing messages that name a palette command must use that string (test `the_pending_notice_names_the_palette_command`).
- **`cmd-alt-k` is bound only in `AcpThread > Editor`** (`agent::ToggleThinkingMode`, `default-macos.json:370`; Linux/Windows `ctrl-alt-k`). `secondary-alt-k` in `!AcpThread > Editor && mode == full` (zenith.json) does not overlap on any platform keymap. Windows AltGr layouts can read ctrl-alt-k as AltGr+K (same risk as `secondary-alt-f7`).
- **Claude Code IDE protocol facts still unverified** (owner probe pending): `at_mentioned` line base (code uses 0, `LINE_BASE` in `mention.rs`), whole-file form when nothing is selected (`EMPTY_SELECTION`), and how the CLI renders a filename with whitespace then `@`. The `/status` screenshot (Claude Code 2.1.346) did show "IDE: Connected to Zenith extension", so the handshake works.
- **gpui tests with real sockets** need `allow_parking()` and real-time waits; use a generous cap (30 s) so a loaded runner cannot flake (`wait_until`, `01931ce730`).
- **CI DMG can fail with "The job was not acquired by Runner of type hosted"** (macOS runner capacity, 15 min wait, no code fault); re-trigger with `gh -R wp-sigmadevs/zenith workflow run build-mac-dmg.yml --ref <branch>`. Run `49252265985` (head `c0a9184816`) took 1h18m30s green.

## 2026-12-15 — IDE server MCP over HTTP (06.8a-3)

- **Dropping a gpui/async-task `Task` does not close what the future owns at once.** The executor drops the future on a later turn (async-task `task.rs` ~314-333). A restart that drops the old run and binds the same fixed port in the same `sync` call gets `AddrInUse`. Fix in `server.rs`: `HttpPart` keeps a clone of the bound `smol::net::TcpListener` and the new run reuses it when `mcp_http` stays on with the same non-zero port. Test: `restart_on_the_same_fixed_port_keeps_http`.
- **Shared connection numbering, separate caps.** `ws::Conns` shares one counter (`last`) across WS and HTTP so a restart cannot reuse a number (diffs/waits are keyed by it); `Conns::split()` gives each listener its own 64-slot cap so an HTTP flood or consent-held POSTs cannot lock out Claude Code's WebSocket. `IdeServer.conn_floor` carries the last number across runs.
- **`applied` rule in `sync`:** always `Some(key)` while anything runs (unrelated settings saves must not restart a working run and drop sessions, approvals, diffs, or change a port-0 port); cleared when nothing runs (so fixing a broken `~/.claude/ide` and saving any setting recovers). "Always set" alone regressed recovery (R3 MUST); `a_lock_file_that_failed_alone_is_tried_again_after_the_fix` pins it.
- **HTTP token** (`HttpToken` Global + `users` counter + `TokenUse` claim per `HttpPart`): one token per app run, file `paths::data_dir()/ide_server/mcp_token` (0700 dir, 0600 file, owner == getuid, symlinks refused, removed only if content matches). Dropped when the last HTTP listener stops; kept only for a reused listener, so a port change gives a new token. With several windows the old token can still be reused on a port change (doc says "once no listener holds the old one").
- **Status text:** "IDE: N agent(s) connected"; "IDE: MCP off, <why>" (HttpError, Warning tone; "off" so a screen-reader user hears it failed); Error + HTTP running describes "MCP over HTTP is listening on port N". Priority Pending > Error > HttpError > Connected > Listening. gpui has no live-region API: whether VoiceOver announces status changes is UNVERIFIED (owner check).
- **Status text, superseded 2026-12-21:** labels now read "Agents: ready / approve {name} / MCP off / N connected / server error" with no port or reason; the port and the reason move to the tooltip (`status_tooltip`), and `status_hint` gives assistive technology tooltip + description. Why: the owner read the bare port as a meaningless number in the real app.
- **a11y tree is not built in tests** (`is_a11y_active` false), so `aria_description` wiring is pinned by a source-text test (same as `zenith_title_bar`).
- **Reviewer pitfalls seen:** editor diagnostics about `conns`/`ws_port`/`Conns::open`/`VisualContext as _` were stale or test-only; cargo was clean. Hook flagged `nc -l PORT` in a reviewer's manual steps as "reverse shell": it only occupies a port for a manual test.
- **Pulled config is judged on the migrated text (2026-12-15).** The app migrates settings and keymaps in memory before it parses them (`settings_store.rs` ~:831-844, `zed.rs` ~:2251), so every check on pulled config must run on that view. Strip-then-diff on the raw text hides a value that a migration moves onto a secret path (`m_2025_06_27`: `context_servers.*.command` env; `m_2026_04_01`: profile wrap, `profiles.<p>.terminal.env` becomes `profiles.<p>.settings.terminal.env`). The migrator errors on the one-line `context_servers.*.command{path,args,env}` shape ("key must be a string"), so such a file counts as invalid. Built in `zenith_settings_sync` (`validators::effective_text`, `engine.rs`); see UI-56 §4.4.
- **`diagnostics.inline.enabled: true` in a user file undoes Zenith's PhpStorm-style default** (`assets/settings/default.json` ~:1834 sets `false`: squiggle + hover only). A user who copied it from stock Zed config gets inline text back.
- **Per-crate builds lack chrono `clock` (2026-12-15).** The workspace `chrono` is `default-features = false, features = ["std","serde"]`; `chrono::Local`/`Utc::now()` compile in the full app only because other crates enable `clock` (feature unification). A crate that needs them (`zenith_settings_sync`) must say `chrono = { workspace = true, features = ["clock"] }`, else `cargo check/test/clippy -p <crate>` fail with E0433 while `cargo check -p zenith` passes.
- **GitHub account identity is the numeric user id, not the login (2026-12-15).** A rename keeps the id; a freed login can be claimed by another account. Settings sync stores `user_id` in `state.json` (UI-56 D18) and compares ids before reading the sync key. Real logins are 1-39 characters of letters, digits and `-`; managed company accounts (`name_shortcode`, with `_`) cannot create gists.
- **Keychain has no compare-and-delete (2026-12-15).** `delete_github_token_if` reads, compares a SHA-256 fingerprint, then deletes; atomic only inside one process (one task slot). A second process saving a token in between loses it. The 56.6 sign-in must save through the same task slot.
- **Sabotage runner pitfall (2026-12-15).** Restoring a backup with `shutil.copy2` keeps the old mtime, so cargo reuses the sabotaged build and shows false failures. Restore with `shutil.copy` and `touch` the file.

## 2026-12-20 engineering notes (56.7b extension runtime, terminal restore, screenshots, disk)

**Extension store events, verified in `crates/extension_host/src/extension_host.rs`:**
- `Event::ExtensionsUpdated` is emitted at :1588, as soon as the new index is assigned. That is BEFORE `reload_complete_senders.clear()` at :1694, which runs after the wasm loads.
- `extension::Event::ExtensionsInstalledChanged`, on the `ExtensionEvents` global, is emitted at :1743-1746, AFTER the clear. It is the real "store ready" signal.
- A reload that changes nothing clears the senders and returns early at :1322-1326, with no event and no notify. Code that waits for readiness must also re-check after its own work ends (56.7b `follow_up_when_ready`).
- `install_latest_extension` (:974) returns `()`, is a silent no-op for an id that is already busy (:873), and puts the id unchecked into the URL (:983) and into `installed_dir.join(id)` (:867). Callers must validate the id shape first.
- An upstream path does not check ids: dev-container manifests (`recent_projects/src/remote_servers.rs:2296`). Report it to Zed privately; do not patch it in the fork (owner, 2026-12-20).

**Terminal restore (`4d23b4e48b`):**
- A "shown" signal for a view is its own `render`. Pane draws only its active item, and a dock draws a panel only when it has a `visible_entry`.
- Do the start in `cx.defer_in`, never inside the draw.
- A global map keyed by EntityId, with `remove` as the take, gives exactly one start across focus and render.
- Caveat: a zoomed editor pane does not stop the bottom dock rendering under its overlay.

**Screenshots in tests:**
- The `VisualTestContext` and `#[gpui::test]` windows have no renderer (`platform/test/window.rs:726`).
- `HeadlessAppContext` with `gpui_platform::current_headless_renderer` needs `MacPlatform` on the main thread, which libtest does not provide.
- A `harness = false` test captured strip backgrounds but no glyphs.
- Upstream's working path is the `zed-visual-test-runner` binary (`crates/zed/src/visual_test_runner.rs`, feature `visual-tests`).
- Until a Zenith runner exists, use real-app `screencapture`.

**Disk:** cargo 1.100 uses `target/debug/build/<pkg>/<hash>/` and nothing else, so `cargo sweep` frees nothing. See the build-env notes for the prune that freed 62.5 GiB.

**Already failing:** `zenith_ide_server` `consent_tests::consent_modal_renders_light_and_dark` fails at :319 ("One Light: order"). The three consent buttons are not in one row; the suspected cause is the dialog footer `flex_wrap` (UI-56 e4b/e4c). It was not caught because those chunks' gates did not run this crate. Lesson: a change to shared `zenith_ui` widgets must run the tests of every crate that uses them.

## Masked fields and `-p zenith_ui` (2026-12-23)

- Masked text is one byte per char: `crates/editor/src/display_map/block_map.rs` `BULLETS` is `*` (`:33`). Centred dots therefore come from a font swap ("Zenith Mask", `script/zenith-mask-font`), not from a different char. The mask font must keep `m` and `0` (`em_width` is read from them and unwrapped).
- Bare `cargo test -p zenith_ui` builds since `54ca53bfd2` (`zenith_ui` turns on chrono's `clock`). Before that it failed in the upstream `ui` crate.
- Dot size (`29e9f5841b`): Inter's own U+25CF is 0.75 em wide and looked too big in the app. `script/zenith-mask-font` now has `DOT_WIDTH = 0.45` and `DOT_ADVANCE = 0.64` (em). Change those, rebuild, and run `cargo test -p zenith_ui mask_font`. The script needs fontTools and gives identical bytes on a rerun. Owner saw the new size in the app on 2026-12-24.

## Local DMG build, Keychain prompt, mockup canvas (2026-12-24, home)

**DMG on this Mac:** warm build 8 min (release compile 4 min 26 s), DMG 124,932,477 bytes. The tree must be clean. Same settings as CI:

```sh
unset DEVELOPER_DIR   # office Mac: check xcode-select -p first
export CARGO_INCREMENTAL=0 TERM=xterm ZENITH_CARGO_PROFILE=release ZENITH_SKIP_REMOTE_SERVER=1 ZENITH_SKIP_DMG_LICENSE=1
export ZENITH_VERSION="0.0.0-dev.g$(git rev-parse --short=7 HEAD)" ZED_UPDATE_EXPLANATION="Use Zenith > Check for Updates…"
export ZENITH_PHPANTOM_BIN=/path/to/phpantom_lsp   # copy it out of an installed Zenith.app/Contents/MacOS first
caffeinate -i ./script/bundle-mac aarch64-apple-darwin
./script/verify-zenith-dmg target/aarch64-apple-darwin/release/Zenith-aarch64.dmg "$ZENITH_VERSION" aarch64
```

- **An Xcode update can remove the Metal Toolchain.** Xcode 27.3 had it "uninstalled" although two older copies were on disk; the build died after 7 min in `gpui_apple`. Check first: `xcodebuild -showComponent MetalToolchain`. Fix: `xcodebuild -downloadComponent MetalToolchain` (839 MB).
- The day's `cargo check` and `cargo test` runs did not show it, probably because their shader build was cached.
- **Sync passphrase asked again after installing a build.** The app is ad-hoc signed, so its designated requirement is a `cdhash` that changes with every build (`codesign -d -r- /Applications/Zenith.app`). Likely cause, NOT proved: macOS then treats the new build as another app for the Keychain item. To settle it: quit and reopen the SAME build. No prompt = signing; prompt = a bug in `zenith_settings_sync`.
- **Mockup canvas:** the Claude Design runtime drops text that is only a non-breaking space or a newline, so `to-canvas.py` must not rely on them. After converting, compare source and result as pixels; the text alone does not show a shift.
- **Mockup shortcuts:** take them from the shipped keymaps (`assets/keymaps/macos/jetbrains.json`, `assets/keymaps/zenith.json`), not from PhpStorm habit: about a dozen first guesses were wrong.

### 2026-12-24 (home): behaviour changes in the external gpui (`ae352876`)
- **`ListState::scroll_to_reveal_item` puts the row at the very top when the rows above it are not measured**, which is always so right after `reset`. Search Everywhere lost its first group heading. `Picker::matches_updated` now stays at the top when the selected row is one of the first 8 (`459f243c2f`). Any other list that resets and then reveals has the same trap.
- **Do not rely on a detached task running before the next await.** `zenith_deploy` detached a disconnect, then connected again; on the new gpui the connect ran first and two sessions overlapped. Await the close, with a timeout (`db69bf0f18`).

### 2026-12-24 (home, night): engineering notes from the merge reviews
- **The first window copies the active window's size.** With no saved bounds, gpui's `default_bounds` cascades from the active window, and at startup that is the 640x400 splash card. `zenith_first_window` in `workspace.rs` passes the display's default bounds until a project window exists (`e414518d64`). SSH and call windows do not go through it.
- **A scrollbar must not sit on the element that scrolls**, or it moves away with the content. Put it on a wrapper that does not scroll (`6f1215755d`, `scrolling_body` in `zenith_trust`).
- **A long path in a flex row needs three things:** `min_w_0` on the column, `max_w_full` on the text, and a height cap if a fixed footer follows. Without the cap a very long folder pushed the trust buttons 69 px out of the dialog at 360x400 (`cb437b2d71`).
- **A fake that answers instantly hides ordering bugs.** The Deploy overlap test passed on the broken code until the fake server's disconnect could hang (`disconnect_hang`, `d39ecf9ec6`).
- **Test the hook, not only the helper.** A test that called `zenith_first_window` directly could not notice the hook line being removed; opening through `Workspace::new_local` does.
- **Adding a Zenith settings file or type means adding it to the edit prediction exclusions** in `assets/settings/default.json`. `test_default_settings_cover_zenith_settings_files` guards the known ones. A custom data folder is not covered.
- **App check without touching the installed app:** `target/debug/zed --user-data-dir <empty folder> <project>`. The menu bar then says "zed", because it is a bare binary and not a bundle.
- **Selection on opening:** Recent Files (⌘E) starts on the first file, the Switcher (⌃Tab) on the previous one.
- **Theme overrides change more than the listed key** (2026-12-26): `search.match_background` also sets the active match unless `search.active_match_background` is pinned; `element.hover` alone does not update the sticky-row hover (`panel.overlay_hover`).
- **gpui clips to rectangles** (2026-12-26): `overflow_hidden` on a rounded box does not round its children. Inset square content from the corner.
- **Diff tabs** all set `all_diff_hunks_expanded` on their buffer; a plain file has it only while its agent edits are under review. `SoloDiffView::act_as_type` hides its `SplittableEditor`, so don't test for that type.
- **`code_lens` tests fail in parallel** (seen 2026-12-26, a varying 4-9 of 20): `zenith_style_tests` sets the process-wide hooks in `editor/src/code_lens.rs` (`CODE_LENS_STYLE`, `CODE_LENS_HIDDEN`, `CODE_LENS_LOCATIONS`), which other tests then see. They pass with `cargo test -p editor --lib -- code_lens --test-threads=1`. Not fixed.
- **`extensions_ui` `test_suggestion_returns_after_failed_install` fails on a Mac that has run Zenith** (2026-12-26): the install makes a real temp folder in the user's `extensions/staging` (`extension_host.rs:928`, `tempfile::tempdir_in`), and unpacking there runs on real threads the test does not wait for. Without that folder the test takes the other branch and passes. Each failing run leaves an empty `.tmp*` folder in `staging`. Check: run the test binary with `HOME` set to an empty folder (passes; fails again once `staging` exists there).

### 2026-12-26 (home, night): remote projects, pickers, gates
- **Worktree ids are shared by the whole app**, and local settings are stored under them (`SettingsStore`, by `(WorktreeId, path)`). A remote project gets each id from the client with `AllocateWorktreeId`; new client handlers use `WorktreeStore::check_worktree_id` or look the worktree up in their own store. Collab guests use the host's ids.
- **Hidden remote folders keep their settings but add no context servers.** Nothing used them: context servers come from visible folders only.
- **Mock remote server in tests** (`crates/remote_server/src/zenith_client_state_tests.rs`): a hand-made server needs a `Ping` handler (`RPC request Ping failed: no handler registered for Ping`). A context server in test settings needs `"enabled": false`, or it starts a real process and the test stops with `Detected activity on thread Some("async-io")`.
- **Tests that build a real `Picker` need `editor::init`**; without it `picker/src/head.rs:23` unwraps a `None`.
- **A `Picker` does not close by itself.** `confirm` must emit `DismissEvent`; else it stays open and a held Enter confirms again on every repeat. Triggers open on key release (`Select`, `is_held`). `ui::Button` as a trigger has no such guard.
- **gpui on Linux X11 always sends `is_held: false`**, so guards for held keys do nothing there.
- **A gate script must fail when it skips a step.** With under 30 GiB free ours skipped all four and still returned 0. `grep` also treats a cargo test log as binary: use `grep -a`.
- **After `Cargo.lock` changes, `--offline` fails until `cargo fetch --locked` has run once** on that Mac.

### 2026-12-27 (office): board batch, shared builds
- **A plain `div` row or button moves the focus on mouse down; `ButtonLike` does not**, because it calls `prevent_default`. Replacing one with custom markup needs `on_mouse_down` with `window.prevent_default()`, or Escape afterwards no longer returns to the editor (found in the nav bar). It also loses the pressed state for screen readers: set `aria_toggled` again.
- **Buttons outside a dialog's own key context do not get Tab.** The switcher's footer needed `.key_context(DIALOG_CONTEXT)`; without it Tab stayed on the first button.
- **Keep the busy state of a list row by its identity** (worktree id and path), not by its position. In Recover, a search moved the spinner to another file.
- **A row with a name and a location:** the location must be able to shrink (`min_w_0`, `truncate`) with the line number in its own `flex_none` child. A location that cannot shrink takes the whole row in a narrow panel.
- **`bg_ring_for` is a background colour.** It equals the panel background in light themes and in some dark ones, so it cannot draw a separator. Use `border_variant`.
- **After changing a shared size, search for the values derived from it.** Preview 210 to 214 also changed 250, 260 and 545 in tests.
- **`Cargo.lock` lines belong to the commit of their `Cargo.toml`.** With several features in one tree, stage the lock file by hunk, or a `--locked` build of that commit fails.
- **Several agents, one `target/`:** cargo keeps a separate copy of a library for each set of features, and each `-p` list gives another set. Build one fixed crate set for everybody and run only the requested test binaries. To clean `target/` safely, hold only `target/debug/.cargo-build-lock`.
- **`git apply --cached <patch>` commits one reviewed feature** while other agents' work stays unstaged in the same checkout.

### 2026-12-28 (office): first look at the batch in the app
- **`LocalWorktree::scan_complete` waits for a moment with no scan at all.** Every small rescan makes `is_scanning` true again and a watch channel hands over only the newest value, so while files keep changing the wait can go on for ever. To wait for the FIRST scan use `completed_scan_id() == 0` and `wait_for_snapshot(1)`. Three FakeFs tests in `zenith_search` cover the indexing banner.
- **A reset slot belongs in every settings row.** Main rows keep 24 px for the reset button; sub rows had none, so their controls ended about 16 px further right.
- **`ZBanner` lines its parts up at the top.** An action smaller than the text line needs a box as high as that line.
- **A bare `target/debug/zed` cannot be granted to computer use** (no bundle id). An on-screen check needs a real app, such as the DMG artifact of a manual `build-mac-dmg.yml` run.
- **A test that sends focus back to a window must activate that window first**; gpui gives an inactive window no focus path.
- **A layout test must assert the edge that breaks.** The first large-font switcher test checked only the buttons and passed on the old code; the popup's bottom edge failed.

### 2026-12-29: focus actions, number fields, downloaded builds
- **A global `cx.on_action` stops the key even when it does nothing.** The empty handlers in `zenith_ui::init` ate Tab in every panel whose keymap block binds `FocusNextControl` without a handler, so the base keymap's `menu::SelectNext` never ran. A fallback must call `cx.propagate()`.
- **A keymap test that asks which binding wins does not prove that the key works.** `test_panel_keymap_blocks` was green while Tab was dead. Load `zenith.json`, call `init`, press the key with `simulate_keystrokes` and check the effect.
- **`window.use_state` closures run once.** What they capture (`on_change`, a theme colour) stays as it was at creation. In `number_field.rs` that saved to the previous settings file and left dark-theme text on a light background. Put what changes in an entity or set it on every render, and put the settings file in the row id.
- **On blur gpui draws the unfocused frame first and calls the focus-out handlers after it.** Code in `render` that syncs the text of an unfocused field therefore runs before focus-out can save what was typed.
- **Do not compare settings numbers for equality after a save.** The file keeps two decimals (`serialize_f32_with_two_decimal_places`), an `f32` step gives 0.90000004, and `Display` of `InactiveOpacity` and `MinimumContrast` shows one decimal, so 0.75 and 0.8 look the same. Test number fields with a one-decimal type and a limit, not only with integers.
- **`dispatch_action` in a test runs until everything is parked**, so a save always lands before the next key. For a late save use a small test view that holds the value and changes it when the test says so.
- **Project settings are in `.zenith/settings.json`.** Tests that seed or read `.zed` pass or fail for the wrong reason.
- **Never run the files in `Zenith.app/Contents/MacOS/` with a glob or `--help`.** `cli` treats arguments as paths and opens the default profile. Start a build with `open -g -n -a <app> --args --user-data-dir <empty folder> <project>`.
- **`Code Signature Invalid` when starting a copied app again:** a fresh copy from the DMG started. The cause is not known; `codesign --verify` passed on the bad copy.
- **`CARGO_INCREMENTAL=0` for one-off gate runs** saves disk: `incremental` was 14 GB of a 33 GB `target/debug` after one day.

## Testing on GitHub, and cached panels (2026-12-29)

- Dock panels are cached views (`crates/workspace/src/dock.rs`, `.cached()`). GPUI does not replay the accessibility nodes of a reused cached view, so a test that reads labels calls `window.refresh()` before it draws. Whether a screen reader loses a panel's labels in the running app is not reproduced.
- GPUI tests use a 14 px UI font; board sizes need 16 px set first.
- A focused test window makes the terminal repeat its own title, which clears a title the test has set. Run `cx.run_until_parked()` after adding the tab, before the first title.
- A shell group such as `(a; b)` runs in a fork that keeps the shell's own arguments. Only the missing "has called exec" flag tells it from an idle shell (`PROC_FLAG_EXEC` on macOS).
- `cargo test` stops at the first crate that does not compile, so `zenith-tests.yml` tests old and new parts in two steps. Tests enable features that hide a missing dependency; `cargo check -p zenith -p zed` shows it.
- A GitHub job with 0 steps and the result "cancelled" found no free Mac within 15 minutes. Rerun it with `gh run rerun <id> --failed`.
- Red proof on GitHub: put the fixes of one snapshot out, push it to the branch ending in `-red` and check that each new test fails on its own assertion. Tests of other parts must stay green. The workflow runs only the first crate list on `-red` branches, so list crates there when their tests are the point.
- One snapshot can carry several unfinished parts: copy the index, `git read-tree`, `git add`, `git write-tree`, `git commit-tree`, then push the commit to the test branch. The work branch and the real index stay as they are. After committing the parts, `git diff <snapshot> HEAD -- crates assets Cargo.lock` must be empty, or the test result does not count for the branch.
- The updater asks for the machine's processor, not the build's: an Intel build under Rosetta sees `sysctl.proc_translated` = 1 and gets the Apple Silicon file (`crates/zenith_about/src/feed.rs`). A saved check without `arch` means aarch64, because every release before the field was for Apple Silicon, and the file for aarch64 is still written without the field.
- Claude Code's `rust-analyzer-lsp` plugin starts `cargo check` on the whole workspace by itself. On a slow Mac turn it off for the project in `.claude/settings.local.json`; look for it with `pgrep -lx rust-analyzer`.
- The commit hook reads the command's text: `git commit -m "$m"` is refused even when the variable holds a valid message. Write the message out.

## Lost focus, agent detection, and removal proofs (2026-12-30)

- **Focus on a control that disappears.** `Workspace::on_focus_lost` gives the focus back to the panel only if an ancestor in the previous frame's focus path is still on screen. The command palette focuses the old control, closes and runs the action before the next draw, so the previous path is the palette's and the focus goes to the active pane. An action that hides a focused control moves the focus itself (`switch_tab` in `laravel_panel.rs`).
- **A removal that keeps every test green does not prove the code is redundant.** `switch_tab` was removed on that evidence and put back the same night: the case it handled had no test. Before deleting such code, list every way to reach it (key, palette, menu, mouse) and test each.
- **Check what a test sets just before the call under test.** The TODO test set `blaming = false`, then called `save`, which set it to true again, so it passed with the old condition. It now rebuilds the rows while the flag is false.
- **Agent detection.** A path segment `claude-code` is not proof of Claude; the npm package path is. A tab title is not proof either: `ssh` can carry one from another computer. The quit question looks at the program first.
- **Empty "save all" question.** Upstream counted terminals with a running task or a bell as unsaved. `save_all_internal` now skips items that can neither save nor save as; the review found no unsaved text that went through that path.

## Framework panels data, scratches and the writer gate (2026-12-30, evening)

- **`writer-gate.sh` runs cargo when a writer agent reports back.** On a machine that must not run Rust, create the untracked file `.claude/no-cargo.local`; only the cargo part is skipped. Do not create it where Rust may run.
- **PHPantom and WordPress functions.** The pinned build reads `stubs.path` (one folder) from `workspace/didChangeConfiguration`, per server. Version 0.11.1, which the PHP extension downloads, ignores it.
- **Scratches and outside files open as invisible worktrees.** Code that asks for a visible worktree refuses them. Their relative path hides the parent folders, so test names on the whole path, for the link and its target.
- **`last_editor` in the IDE server changes only on a new selection, not on a tab switch.** Compare it with the active item before you report it.
- **Laravel route groups.** A route's own `prefix` comes before the prefixes of its groups; `Route::resource` update answers to PUT and PATCH. A route whose group cannot be read is left out, never shown with a wrong address.
- **Subagent reports are not always saved under `scope/subagent-reports/`.** The full text is in the session's transcript.

## Indexes of untrusted files, and a background look at the app (2026-12-30, home)

- **Bound what a scanner keeps, not only what it reads.** A 622 KB WordPress file kept 40 MB, because each call on a line kept the rest of that line as its text. Test the sum of the kept bytes against the source length. The same fault was in the enclosing class name and in Laravel's group attributes.
- **A half-typed save is the normal case.** An index that replaces a file's entry with an empty one on a syntax error empties the panel and completion while the user types. Keep the last good entry, but only under the same address prefix, and mark an entry that came from a broken first read.
- **Cut a list after sorting it, by a stable key.** Taking the first 200 and then sorting made a saved file's row disappear, because saving moves its entries to the end.
- **"Not counted" is not 0.** When a work limit is reached, say so.
- **A file skipped for lack of room needs a way back.** The Next.js index marks its folder and lists it once after the queue has drained; the mark must not start an endless relisting.
- **PHP text around the code counts too:** `?> … <?php` holds apostrophes and brackets, and comments hold words like "Class" and "new class".
- **PHPantom keeps its stub folder** when a later settings message carries none (`src/server.rs:319-334` at `b759b41da6`).
- **Icon files need a name in `IconName`,** also when they are used by path: `test_no_dangling_icons` in `crates/icons` fails otherwise, and only that crate's tests show it.
- **Computer use in the background:** the window draws only at the next input, so a screenshot is one step behind. Click an empty part of the editor first. In-app menus did not open this way; set the test profile's `settings.json` instead.
- **Problems docks only at the bottom** (`set_position` does nothing); TODO also docks at the side, where its toolbar rows scroll out of sight.

## Panels on screen, focus in one frame, red proofs (2026-12-31, office)

- **Focus that the workspace rescues comes a frame late.** When a focused element disappears, the lost-focus handler (`crates/workspace/src/workspace.rs:2040`) moves the focus inside a draw and schedules no new frame. A panel that drops a focused button must move the focus itself in the same frame.
- **App notices are process-wide.** Tests that count them must take turns, or they fail only when they run in parallel.
- **`focus_ring` reaches 3 px past its element** (`crates/zenith_ui/src/focus.rs:58`), so a test click "beside" a chip can still hit it.
- **cargo prints test binaries as `target/debug/build/<crate>/…` now.** The red-proof workflow lost the crate names until its parsing followed.
- **A "clips when narrow" badge row reads as a bug on screen.** "PATT" and a missing PAGE passed every test, because the tests measured only the name's share. Assert that each badge is whole or absent.
- **Starting the app twice with one `--user-data-dir` does nothing:** the second start does not hand its folder to the first. Quit, then start with the next project; the earlier windows come back too.
- **A background window takes its first click only as activation.** Click twice, and grab a dock's edge on the panel's own first pixel.
- **Whole or absent, without measuring:** a wrapping flex row with the height of one badge, `overflow_hidden`, `content_start` and an empty zero-width first item. What does not fit wraps to a hidden second line. With `flex_row_reverse` and reversed children the rightmost items stay longest. Both items must be in one container: two shrinking siblings are cut together. gpui clips hover too, so a hidden badge shows no tooltip.
- **Which column gives way first** is a ratio of `flex_shrink` values (1 : 1,000 : 1,000,000 in the Laravel routes table).
- **`debug_bounds` also reports clipped children.** Compare with the container's bounds instead of testing for `None`.
- **A production build can run from a test branch** (`gh workflow run build-mac-dmg.yml --ref <branch>`) when its app code equals the reviewed commit. The branch must stay until the run ends.

## Narrow rows, tooltips and proofs (2026-12-31, home)

- **`flex_shrink` ranks siblings only.** A label inside a name box cannot give way before a badge box beside that name box.
- **Badges that form one fact are one unit.** Hidden one by one, GET, PATCH and DELETE became DELETE alone, which reads as a different route.
- **A tooltip built from project text needs `zenith_ui::visible_text` and a length limit.** `char::is_control` misses bidirectional and zero-width characters.
- **Do not claim an absence the index did not look for.** "No error boundary" was false whenever a parent folder had `error.tsx`.
- **A focus test must read the frame that drops the element** (`window.last_a11y_tree_update()`): one frame later the workspace rescue hides the fault, and the test cannot fail.
- **A sample inside `target/` is git-ignored, so the panels find nothing.** Run `git init` in the sample.
