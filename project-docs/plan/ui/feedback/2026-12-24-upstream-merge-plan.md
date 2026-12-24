<!-- Written by the lead-engineer agent (Opus), 2026-12-24, read-only. Nothing compiled. -->

> **Owner approved 2026-12-24** (section 7, questions 1-4): drop our gpui changes and use upstream's pinned gpui; `Cmd+Shift+I` and the bulb row become "Add to Agent Thread" and the other "Inline Assist" rows go; clear `target/debug` once no build runs; no menu-glyph patch of our own (UI-07b Q5), wait for upstream. Question 5: not now. Starts after the rate-limit message and the menu fixes are committed.

# Upstream merge plan (to 61d40031a8)

This comes from reading only: no cargo ran and nothing was compiled. "Merged tree" means the dry-run tree `bafa7e9c4a`. Facts about the external gpui repo at `ae352876` come from web-page summaries, so the first compile must confirm them. HEAD is now `5a1d817fd2` (docs only since the dry run). Another agent has uncommitted edits in `zenith_about`, `zenith_menus` and `zenith_glyph_audit.rs`, and steps 1-3 touch those same files.

## 1. Decision: drop our gpui patches and use upstream's pinned gpui (option c)

| Our change | What it does, who uses it | After the merge |
|---|---|---|
| `gpui_apple/src/{open_type,text_system}.rs` (~145 lines) | Lets bundled fonts work as fallbacks (Nerd Font glyphs in the terminal prompt) | Upstream gpui now does this itself (`AddedFace` list in `gpui_platform_apple/src/open_type.rs`). Drop ours and keep our 3 tests as a guard |
| `App::set_test_assets`, `Window::painted_monochrome_sprites` | Test-only. Only 3 uses: `crates/zenith_rails/src/zenith_rails.rs:264, 408, 553` | Rewrite those tests. No equivalent found in gpui (part of `window.rs` was not read) |
| Possible `gpui_macos/src/platform.rs:351` menu-glyph edit | Not built | Do not build it. The pinned gpui still has the old `find_or_first` code, but gpui's newer release notes describe a fix, so it should arrive with a later bump |

| | (a) Own gpui fork, pinned | (b) gpui kept in-tree | **(c) No patch** |
|---|---|---|---|
| Work now | Owner creates a repo; one `[patch]` block in `Cargo.toml` | Vendor renamed crates; restore the workspace deps upstream dropped | Rewrite 3 test uses, move 3 font tests |
| Each later sync | Merge and re-pin the fork at every gpui bump (3 bumps after the move in this range alone) | Re-vendor by hand; upstream deleted 215k lines there | None |
| CI/DMG | One more public repo to fetch | No new fetch | Fetches the public gpui repo, no login |
| Contributor setup | None | None | None |
| Licence | Apache-2.0 | Apache-2.0 | Apache-2.0 |
| Build and disk | One full rebuild | One full rebuild | One full rebuild |
| What breaks | Fork falls behind | A second gpui copy in the graph is a build error (`links = "gpui"`) | The rails tests, until rewritten |

Keep (a) as the fallback if we ever need a real gpui patch. **It needs the owner, as does any upstream PR. Neither is needed now.**

## 2. Conflicts (28: 10 `.github` files stay deleted, 18 below)

| File | Both sides | Resolution | Risk |
|---|---|---|---|
| `Cargo.toml` (2) | We added `futures-rustls`, `suppaftp`; upstream dropped `futures-concurrency`, `swash` | Keep our two, drop theirs. No zenith crate uses the dropped deps | Low |
| `Cargo.lock` | Both changed | Take upstream's file, let cargo add our crates. No `cargo update` | Medium |
| `README.md` | Upstream added a Zed screenshot | Keep ours. Also delete `assets/readme/screenshot.png`, which merges in silently | Trademark |
| `gpui/src/{app,window}.rs`, `gpui_apple/src/{open_type,text_system}.rs` | Ours vs deleted | Accept the deletion | See 1 |
| `editor/src/editor.rs` (~9038) | Our minimap font constant vs `"Lilex"` | Keep ours | Low |
| `explorer_command_injector` | Our name vs crate replaced | Accept the deletion; put "Open with Zenith" in `crates/explorer_command/src/explorer_command.rs` | Windows only |
| `language/src/language_settings.rs:581`, `settings_content/src/agent.rs:1047` | Doc comments | Upstream text, with Zenith and `.zenith`/`.zed` names, without Mercury | Low |
| `terminal_view/src/terminal_panel.rs:164` | Our rails guard vs button removed | Take the removal; keep our `terminal-zoom-toggle` | Low |
| `util/src/command.rs:166` | Our redacting `Debug` vs a new Linux test module | Keep both | **Security, T2** |
| `util/src/command/darwin.rs:64` | We removed `#[derive(Debug)]`; upstream added `SignalMask` | Add `SignalMask`. **Do not restore the derive on `Command`**: it would print environment secrets to logs | **Security, T2** |
| `windows_resources.rs:46` | Our names vs new signature | Upstream signature, our names | Windows only |
| `workspace/src/security_modal.rs:210, 224` | Our text vs new dev-container text | Keep ours, add `.devcontainer` and the "Dev containers from starting" bullet. Mirror it in `zenith_trust/src/modal.rs` `bullets()` (~:223), the dialog users see | Trust text, T2 |
| `zed/src/zed.rs:10952` (tests) | Our recursive helper vs `MenuItem` | Keep ours, rename `OwnedMenuItem` to `MenuItem` | Low |
| `zed/src/zed/quick_action_bar.rs:155, 715` | Our rails filters vs assist button removed | Drop the button and our "Inline Assist" row (merged tree :867-868); keep the `!rails` filters | Medium |

## 3. Silent breakage (merges cleanly)

**Compile errors**
- **S1 fuzzy search** (`605464ec86`): `match_strings_async` now takes `Arc<Vec<_>>` and `match_path_sets` takes owned sets. Fix `zenith_search.rs:1520, 1610, 1666, 1746, 1760, 1837`, plus the owned cancel flag at `:1843`.
- **S2 `ui::text_for_action` removed**: `zenith_search.rs:2070, 2141, 2881`. Replace it with a small local helper: `window.highest_precedence_binding_for_action`, then `ui::text_for_keybinding_keystrokes` (still public).
- **S3 `ImageFormat::Png` is now `PNG`**: `zenith_about/src/window.rs:140`.
- **S4 menu types** (`6bc3a7c384`): our block at `title_bar/src/application_menu.rs:378-420` and tests `:622, :650`. `zenith_menus/src/tests.rs` and `zenith/src/zenith.rs:240-265` only warn, but that fails clippy.
- **S5 Inline Assistant removed** (`d68056de83`): `zenith_look/src/bulb.rs:58` no longer compiles.

**Breaks at runtime**
- **S6 the app panics at startup.** `assets/keymaps/zenith.json:272` binds `assistant::InlineAssist`. `KeymapFile::load_asset` returns an error for an unknown action, and `load_default_keymap` calls `.unwrap()` on it (merged `zed.rs:2422-2428`).
- Also remove the name from `zenith_menus/src/editor_menu.rs:182, 343, 696`, and refresh `zenith_glyph_audit.rs:82, 94, 177, 185, 200`.
- **S7 SECURITY: the agent sandbox leaves `.zed` writable** (`e3fce01cb7`). `agent/src/sandboxing.rs:sandbox_protected_paths` protects only `local_settings_folder_name()`, which is `.zenith` for us. We still read `.zed/settings.json` when there is no `.zenith` file, so a sandboxed command could plant one.
  - Fix: one extra push of `paths::legacy_local_settings_folder_name()`.
  - Upstream's test `protected_paths_include_each_worktree_settings_and_skills` checks `.zed`, so it should fail until this is fixed. Add a `.zenith` row.
  - Name both folders in `SANDBOX_WRITE_EXCEPTIONS`, `system_prompt.hbs` and the settings docs.

**Tests that fail until edited**
- `zed/src/zed/open_listener.rs` (merged :1851, 1869, 1905, 1922) uses `zed://`; our scheme is `zenith://`. The last two are the security rows for git refs starting with a dash.
- Rails tests:
  - Bounds: use `debug_bounds("ICON-…")`. Only `IconButton` sets that selector, so add one to our rail icon if needed.
  - Colour: move the check to a unit test of the colour function.
- Font tests: move to `zenith_ui`, using `gpui_platform::current_text_system()` with feature `text-system`, as upstream's `mermaid_render` does. They read private font names today, so compare font ids instead.

**Behaviour changes**
- New default `search.focus_results_on_confirm: true`; Mercury edit prediction retired; the Helix keymap loads after vim.
- Link trust and dev-container trust (`329ef48754`, `002a87ba09`) now open the trust dialog that we draw.

**Checked, no impact found**
- Scoped tasks, screen capture (#68151), service URLs (#68374), gradient order (#68387; our stops already ascend), and `SearchQuery` (accepts our existing arguments).
- Timers in `select`, the keychain code (by summary), and guest MCP filtering in the merged `project_settings.rs:1707`.
- Our `auto_update: false` and `metrics: false` defaults survive. `app_menus.rs` is not in the upstream diff.

## 4. Strings, network, dependencies, security

- **"Zed" strings:** beyond the conflicts, "Open with Zed" and the Windows updater texts (Windows only), plus the README screenshot. "Zed's hosted models" already ships today.
- **Telemetry and network:** one new event, "Edit Prediction Menu Action" (`configure_providers`); metrics are off by default for us. No new server. Builds now fetch the gpui git repo.
- **New `.github` files arrive silently; delete all 4:** `CODEOWNERS`, `corgi-windows-installer.yml`, `windows-release-build.yml`, `windows-release-parity.yml`. None would build here (manual or call-only triggers, tied to upstream's repo).
- **Dependencies:** gpui (Apache-2.0), ACP 5.10.0, usvg 0.51, new tree-sitter and livekit revs, `async-process` fork 2.6. If that last patch stops matching, cargo drops it silently (upstream hit this in `954db7a35d`), so there is a gate for it.
- **New crates:** `screen_capture`, `sandbox_linux_test`, `explorer_command`. The licence generator was not run.
- **Security fixes we lack until we merge:**
  - `b43872e6e7` SSH upload paths
  - `58c721ddd0`, `3d441af761` git refs starting with a dash
  - `7adfdaddfe` grep through symlinks
  - `db0cc69ec8` deeplink prompts
  - `329ef48754`, `002a87ba09` link and dev-container trust
  - `729ff577c8` guest MCP servers
  - `b30d01564e`, `1d956f3a7b` RPC limits and token padding
  - `6e9772bc26` http_proxy blocked IPs (our only change there is a string at `connection.rs:785`)
  - `e3fce01cb7` sandbox folders (needs S7)

## 5. Steps

Work on a new branch, `sync/upstream-61d4003`. Sonnet builds. Agents never push. Every cargo run is prefixed with `DEVELOPER_DIR=/Applications/Xcode-27.2.0.app/Contents/Developer CARGO_INCREMENTAL=0`.

**Step 0, prepare (T0).**
- The other agent commits its work and its build finishes. `pgrep -lx cargo` prints nothing.
- **Disk:** 38.4 GiB free; `target/debug` holds 50.6 GiB. Nearly every crate rebuilds because gpui sits under all of them. I expect about 45-65 GiB, estimated from past `target/` sizes in fork-findings, not measured. That does not fit above the 30 GiB floor.
- Clear `target/debug` first (owner's word). That gives about 89 GiB free.
- Rollback point: `git branch pre-sync-61d4003`. Nothing is pushed until the gates pass, so rollback means dropping the sync branch.

**Step 1, merge (T2, because of `util/command` and the trust text).**
- `git merge --no-ff 61d40031a8`, never squash or rebase. Resolve per section 2 and delete the 4 `.github` files and the screenshot.
- Check: `git diff --check`; `git ls-files .github` lists our 7 files only; no `#[derive(Debug)]` directly above `Command` in `util/src/command.rs` or `command/darwin.rs`.

**Step 2, compile fixes (T1).** S1-S4, the rails, font and deeplink tests.

**Step 3, Inline Assist removal (T1).** S5, S6, and the glyph audit rows. **Do not launch the app before this step.**

**Step 4, sandbox (T2).** S7, in its own commit.

**Step 5, gates.** Unpiped, with exit codes:
```
cargo check -p zenith -p zed
cargo check --locked -p zenith -p zed
cargo tree --locked -i async-process     # must show the zed-industries git fork
cargo tree --locked -i gpui              # exactly one gpui
cargo nextest run --locked --no-fail-fast -p 'zenith*'
cargo nextest run --locked --no-fail-fast -p zed -p agent -p agent_ui -p acp_thread -p http_proxy -p util -p project -p project_panel -p settings -p settings_content -p settings_ui -p workspace -p title_bar -p terminal -p terminal_view -p editor -p ui -p markdown -p markdown_preview -p client -p auto_update -p fuzzy_nucleo
./script/clippy -p zenith -p zed         # then each zenith_* crate changed
./script/generate-licenses
```
- If nextest rejects the `zenith*` glob, list the crates. A hang in the agent path tests counts as a failure. Check `df -k ~` between runs.
- The repo rule also wants the full suite at merge.

**Step 6, reviews.**
- Steps 1 and 4: Opus R1 on the full diff, R2 on the fix diff only, cap 3. `git show --remerge-diff <merge>` shows only our resolutions. Add the security reviewer.
- Steps 2-3: one fresh Sonnet review. Accessibility review for the new trust bullet.

**Step 7, on screen (real app).**
- App starts with the macOS default and JetBrains keymaps.
- Terminal prompt glyphs and Bangla text.
- Menu bar, check marks and shortcuts; bulb menu; editor right-click menu; ⋮ menu.
- Trust dialog with the new bullet; a Markdown preview link in an untrusted project.
- Search Everywhere and Find in Files; rails; splash and logo; About; Settings > Software Update.
- Then one manual CI run with `release-dmg-test`. Expect a cold build (last one: 112 min).

**Step 8, docs (T0).**
- `plan/02`: remove the gpui hooks, add the one `sandboxing.rs` line.
- `plan/13`, `sync-log.md`, and the fork-findings font entry (:500).
- `HANDOFF.md:64` says "~2000 lines" of gpui changes; the real figure is about 160. Also update :99 and :118.
- UI-07b Q5, UI-51 (Inline Assist gone), and agent files that name `crates/gpui/`.

## 6. How far to merge

**One merge, straight to the tip.** Only two commits precede `2b464f8cac` (`c6e642ca02`, `5e63e6da9f`), so a "before" merge brings nothing useful. Stopping in between lands on an interim gpui version that needs its own fixes and a second full rebuild. It would also miss `e3fce01cb7` or `6e9772bc26`. gpui's migration page lists many more breaking changes after this pin, so waiting makes it harder.

## 7. Questions for the owner

1. **Drop our gpui changes and use upstream's version?** Recommend yes. Upstream fixed the font problem itself, and no new repository is needed.
2. **Upstream removed the Inline Assistant (the prompt box inside the editor). What replaces our entries?** Recommend pointing the bulb row and Cmd+Shift+I at "Add to Agent Thread", and deleting the duplicate "Inline Assist" rows from the right-click and ⋮ menus. Keeping the old feature would mean maintaining over 7,000 lines ourselves.
3. **May we clear `target/debug` (about 50 GiB) first?** Recommend yes. It is only build cache, and most of it becomes useless after this merge.
4. **Drop the planned menu-shortcut patch in gpui (UI-07b Q5)?** Recommend yes; wait for upstream's fix.
5. **Offer our two test helpers to the gpui project?** Recommend later, or not at all.

No stop-and-ask limit is hit: one new upstream hook line (`sandboxing.rs`), and the gpui hooks go away.

## Issues

- **BROKEN** (after merge, before step 3): startup panic from `zenith.json:272`. Fix: step 3.
- **BROKEN** (after merge): S1-S5 compile errors, 4 deeplink tests, 3 rails tests. Fix: steps 2-3.
- **RISK** (security): `.zed` stays writable in the agent sandbox. Fix: step 4.
- **RISK** (security): restoring `derive(Debug)` in `darwin.rs` would leak environment values to logs. Fix: step 1 check.
- **RISK**: not enough disk without clearing `target/debug`. Fix: step 0, owner's word.
- **RISK**: user keymaps that bind `assistant::InlineAssist` will probably show an error. Fix: release note.
- **RISK**: the merge commit alone will not compile, which leaves a gap for `git bisect`. Fix: not done, accepted for reviewability.
- **NOT DONE**: Windows icons still come from upstream and change in this merge. We do not ship Windows. Fix: not done.
- **UNKNOWN**: the gpui font fix with our Nerd Font. Nothing was compiled or rendered; the moved font tests and step 7 decide it.
- **UNKNOWN**: any gpui API that only our crates use and that changed. `cargo check` will show it.
- **UNKNOWN**: whether the licence generator accepts the new git crates. Fix: step 5.
- **UNKNOWN**: whether every `zenith_*` test passes today, so take a baseline before step 1. `zenith_agent_review` tests did not compile in the 2026-11-29 sync.
- **UNKNOWN**: large diffs (`thread_view.rs`, `git_store.rs`, `remote`, `worktree`) were searched for API changes, not read line by line.
