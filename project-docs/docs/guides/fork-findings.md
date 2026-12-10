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
- **Settings**: `toolbar.breadcrumbs` now defaults to false (the path is in the bottom navbar); `zenith.navbar.enabled` (default true, restart to apply) turns the bottom bar off; the project-panel node is called "Scratches" (no console feature exists).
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
- **Trust dialog = hook + fork renderer.** `SecurityModal::render` has a 3-line hook that calls `SecurityModalRenderer` (a global set by `zenith_trust::init`); an appended 104-line block in `crates/workspace/src/security_modal.rs` adds the `zenith_*` accessors (same module, so private fields are reachable). Every trust path must end in `SecurityModal::zenith_trust`; Esc, the toggle shortcut and Stay end in `zenith_stay` (fail-closed).
- **Scope rule (security, found by three Opus rounds, all after green gates).** The "Trust all projects in ..." checkbox must name exactly the folders it trusts, and must not be offered for a broad scope: `/`, a drive root, `/Volumes/<x>`, `~`, any ancestor of home (`/Users`, `/home`, `C:\Users`), or the shared home roots by name (`/Users`, `/home`, `/var/home`, `X:\Users`). `PathStyle::parent("/")` is `None`, so a label fallback `parent.unwrap_or(project)` turns a project at `/` into scope `/`. A ticked box that later disappears must be unticked before trusting (`trust()` helper). Upstream's hidden `trust_path_input` was not refilled by `refresh_restricted_paths`; `zenith_set_trust_parents` refills it on tick (fixes the MUST in plan UI-09).
- **Open security gap:** the modal's own home folder for a REMOTE project is private, so an ancestor of a remote home with a non-standard name is not detected. Closing it needs one more upstream accessor (owner decision).
- **Dialog claims vs code (security review):** tasks/debug in `.zenith/`, language servers and project settings are gated while restricted (`project_settings.rs:1476-1496`, `lsp_store.rs:539-576`). NOT gated: external ACP agents (`agent_servers/src/acp.rs`, no trust check) and Format with a project's own Prettier (`prettier_store.rs:711-722`), so the dialog says "Zed Agent skills" and "Formatting can still run a project's own Prettier". Run/Debug and package.json/composer scripts stay ungated until UI-09 chunk 9.4.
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
- **Bundled fonts never reach CoreText.** `gpui_apple` `add_fonts` only fills font-kit's `memory_source`; a cascade entry built from a family name alone matched nothing, so terminal Nerd glyphs rendered as LastResort `[?]`. Fixed: `AppleTextSystemState::bundled_fallback_descriptor` (appended at end of `text_system.rs`) hands CoreText the in-memory font, picked by the primary's bold/italic traits (never `fonts().first()`: font-kit keeps insertion order, so that is the Bold face). Test: `zenith_tests` in the same file. Glyph coverage gate (2026-12-10): `cargo nextest run -p gpui_apple --features font-kit bundled_` (needs font-kit; covers `bundled_nerd_font_has_the_prompt_glyphs`, `bundled_fallback_resolves_private_use_glyphs`, `bundled_fallback_face_follows_primary_weight` in `crates/gpui_apple/src/text_system.rs`; run after any prompt/terminal glyph change).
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
- **Nextest limit:** two Argon2 envelope tests in `zenith_settings_sync` can hit nextest's 60 s limit under load; they pass with `cargo test`.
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
- **Agents and tooling.** Reviewers/builders often hit turn limits without a report: resume with SendMessage and demand the report. The permission classifier refuses a commit+push in one command; push as its own command on the owner's word. A command blocked by a hook can leave the shell on the wrong branch: check `git branch --show-current` (a WIP commit landed on the main branch once; fixed with `git branch wip/... HEAD` + `git reset --keep HEAD~1`). The Supercharger secrets scanner flags credential-bearing URLs in tests (`github.rs` allowlist cases); they are fixtures. Shared scratchpad files (`sab.py`) get clobbered by parallel agents: use per-agent subfolders.
- **gh defaults to upstream (2026-12-09).** In this checkout `gh workflow run` and `gh run list` target `zed-industries/zed` unless you pass `-R wp-sigmadevs/zenith`. A manual DMG check build is `gh workflow run build-mac-dmg.yml -R wp-sigmadevs/zenith --ref <branch> -f profile=release-dmg-test` (artifact only, no release).
- **A sabotage test must exercise the fix.** A regression row that passes with the fix removed proves nothing (the `//` comment on a `*` line row passed until the cursor sat inside the comment). Run the sabotage and read which test failed.
- **Terminal ZDOTDIR trap and gutter bypass (2026-12-09).** Zenith's private ZDOTDIR sends zsh history to Zenith's own dir via macOS `/etc/zshrc`; the p10k `*N` marker means stashes. `set_custom_context_menu` does not cover the editor gutter menu. Both: `project-docs/plan/ui/feedback/2026-12-09-owner-asks-plans.md` §2 and §4.
- **Quit guard coverage (2026-12-09).** `terminal_view/zenith_agent_tab/quit_guard.rs` + `workspace::ZenithCloseGuard` ask before Quit, Restart or Close when a terminal is busy, once per workspace (N busy workspaces in a window give N prompts; the asking workspace is activated first via `Event::Activate`). Not covered: terminals hosted by the agent panel (`agent_ui` TerminalView, `agent_panel.rs` ~:2212/7057/10125), because `agent_ui` depends on `terminal_view`; a future fix is a provider list that `agent_ui` registers. Upstream's own terminal prompts cover only center task terminals and the bell (`is_dirty`). The foreground name is a cached read (`foreground_process_command_name`) and can miss a silent command.
