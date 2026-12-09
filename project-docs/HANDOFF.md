# Zenith — Handoff (work machine → home machine)

Last updated: 2026-11-22 for §1-§5b; newer status sections are at the end, through 2026-12-05 (work machine, repos under `~/GithubRepos/`; home machine uses `~/GithubProjects/`). Read with `CLAUDE.md` (project rules) and `plan/README.md` (roadmap).

## 1. Set up the home machine

```sh
# Tools
xcode-select -p || echo "install Xcode (see below)"
brew install gh cmake fswatch sccache
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh   # if no rustup
cargo install --locked cargo-nextest bacon cargo-sweep   # plan 17
# sccache for ~/GithubRepos (or ~/GithubProjects) only — not machine-wide:
mkdir -p ~/GithubRepos/.cargo && printf '[build]\nrustc-wrapper = "sccache"\n' > ~/GithubRepos/.cargo/config.toml
gh auth login            # smrafiz (daily) — add wp-sigmadevs too if you need admin tasks
gh auth switch -u smrafiz

# Repos
mkdir -p ~/GithubRepos && cd ~/GithubRepos
git clone https://github.com/wp-sigmadevs/zenith.git
git clone --filter=blob:none https://github.com/wp-sigmadevs/zed.git
git -C zed remote add upstream https://github.com/zed-industries/zed.git
git -C zed switch zenith

# Stock-Zed config layer (plan 03)
zenith/zed-kit/install.sh --dry-run && zenith/zed-kit/install.sh
```

Then merge `zenith/zed-kit/settings.global.jsonc` into `~/.config/zed/settings.json` by hand: PHP `language_servers: ["intelephense","phpactor","..."]`, the twig/dockerfile/make/http extensions, Tailwind `includeLanguages` for php/blade, and `telemetry` off. Claude's Supercharger hook blocks writes to `~/.config`, so you make that edit yourself.

Xcode notes from the work machine:
- The App Store Xcode needs macOS ≥ 26.6. On 26.5, use Xcodes.app (`brew install --cask xcodes`) → Xcode 26.5.0 → Make active.
- Run `sudo` in the real Terminal app, not Claude's `!` prompt (no password prompt there).
- `sudo xcode-select -s /Applications/Xcode-26.5.0.app/Contents/Developer && sudo xcodebuild -license accept`
- `xcodebuild -downloadComponent MetalToolchain` is required; without it `gpui_apple` fails with "missing Metal Toolchain".
- Need ≥ 80 GB free for Xcode plus Zed's `target/`.

## 2. State

| Area | State |
|---|---|
| Plan (35 docs) + GitHub (32 issues, 6 milestones; README, LICENSE, SECURITY, issue/PR templates) | ✅ `wp-sigmadevs/zenith`; plan 35 PHP toolchain = issue #32 (Phase 3, before 21) |
| Engineer agents (15) + hooks | ✅ `.claude/agents/`, `.claude/hooks/`; modernized, pushed (`81cba24`) |
| 03 config layer (`zed-kit`) | 🟨 installed on both machines (home 2026-11-17: install.sh, WPCS 3.4.1, Phpactor on in `zed-config` `98e70fb`); **not yet verified in a running Zed** |
| Fork | ✅ `wp-sigmadevs/zed` (smrafiz has write). Branches: `zenith` (`0cb9e7432e`: upstream main + rebrand + `.zenith` project dir) · `feat/branding` (`0214f9dbc5`: icon, full rebrand, logo, tagline; merged into `zenith` @ `76f912fa08`) · `feat/rebrand` (`8c4e083700`, now contained in feat/branding) |
| Plan 01 | ✅ run, tests, upstream merge; `script/bundle-mac -i` → `/Applications/Zenith Dev.app` opens (home machine, 2026-11-16) |
| Icon | ✅ `brand/zenith-icon.svg` (layers `background`/`glyph`) + 512/1024 PNGs; swapped into all 8 `crates/zed/resources/app-icon*.png` on `feat/branding` |
| Plan 02 rebrand | ✅ code done, compiled, tests pass, bundle opens; see §2b |
| Plan 32 welcome | 🟨 `feat/welcome` merged into fork `zenith` (`2800023217`, pushed 2026-11-17; check + welcome/palette tests green). In the home app (`feat/look` @ `65c87e35ba`, installed 2026-11-18 00:05). Owner: visual check, remove README notice |
| Plan 33 accounts | ⬜ brief only; Sign In hidden meanwhile |
| Plan 34 Claude Design | 🟨 merged into fork `zenith` (`feat/look` @ `0e96d21d1a` is an ancestor of `zenith`). Shortcut-crash fix `792dfb4795` and board sizes are in `zenith`; never yet installed on the work machine (no `Zenith Dev.app` in `/Applications` on 2026-11-22). Visual check notes: `plan/visual-check-2026-11-19.md`. Owner keeps fonts 16/17/1.8 |
| Home build 2026-11-19 (Xcode 27.2) | ✅ bundle of `feat/look` @ `7d94af7f01` built in 19 m 33 s and runs; Lucide icons (`2b63f7875f`) and `zenith_splash` startup card (`2b0776d98f`) added; upstream synced (`plan/sync-log.md`), `zenith` `a29abb9ed4`, `feat/look` `1f946e7e85`, all pushed. Splash + icons + sync not yet seen in an app until the next bundle. Still to do: Search Everywhere / Recent Files vs PhpStorm shots, title-bar centred search + ⌄, project panel selection style, status bar order |
| Plan 21 inspections | 🟨 fork `feat/look` @ `c52e3978da`: on save, changed files, folder, current file, project, PHPCBF fix, suppress (⌘.), settings (plan 21 §Progress); 33 tests. Home app = `9c2cf04a91` (no suppress, no file/project scope) |
| Fork branches 2026-11-20 (local, unpushed) | 🟨 `feat/local-history` @ `511c689f8e` (plan 05 C1–C5, from `8bcf87ad77`; unpushed unless pushed later) and `~/GithubProjects/zed-p21` `feat/inspections-baseline` @ `1323a2968a` (plan 21 B0–B2). Open: `cargo check -p zenith` and running-app checks for plan 05 C3–C5 and plan 21 B2; `test_zenith_panel_chrome` fails on `feat/look` from `8bcf87ad77` (action `zenith_templates::NewFromTemplate` not registered in the `project_panel` test binary); push/merge decision pending |
| External libraries merge 2026-11-21 | 🟨 fork `zenith` @ `7ef1dc7da2` (merge of `feat/external-libraries` @ `3ec7baecab`, pushed; `zed-extlib` worktree removed, branch kept). Reviewed (code + security, 2 rounds), fixes landed. Wired: only `zenith_external_libraries` (plan 39; setting `zenith.external_libraries.enabled`). UNWIRED workspace members (no init/umbrella feature): `zenith_http` (08), `zenith_refactor` (09), `zenith_postfix` (26), `zenith_wordpress` (19), `zenith_laravel` (25), `zenith_nextjs` (40). Not built: plan 39 M3, hook 5 (drag-and-drop). Not checked in a running app |
| Fork `zenith` 2026-11-22 | 🟨 `d58e761135` (pushed; working branch, checkout switched from `feat/look`). Since 11-20: plan 05 local history C1–C5, plan 21 inspections baseline, external libraries + rework, WordPress/Laravel/Next.js panels, `zenith_http`/`zenith_postfix`/`zenith_refactor` wired, PHPantom default + global config writer (plans 41/42; stubs write dropped in `d58e761135`), stable channel (`Zenith.app`), seeded default user settings. Not built or run on this machine; audit 2026-11-22 in `plan/audit-2026-11-22.md` |
| Fork 2026-11-22 (evening) | 🟨 `zenith` @ `8ef52d743d`: plan 23 M1 + review fixes, 3 External Libraries tests (owner kept 3 of 5), live template tab stops/variables (plan 26). `integrate/batch-b` @ `205d3c3827` (tests + `cargo check -p zenith` + clippy pass; not built into an app): route autocomplete (25/40), tab icon padding, HTTP gutter ▶ + session history + Basic/Bearer + `< file` + cURL import (08), single External Libraries node (39), Find in Files colours + editable preview, bottom navigation bar `zenith_navbar`, PhpStorm editor look (thin indent guides, literal-only parameter hint pills, amber 16 px bulb), settings independence (`.zenith/settings.json` replaces `.zed/`, Zenith-only PHPantom `XDG_CONFIG_HOME`, instance port base 47737), own keychain entry `credentials_url = https://zed.dev/zenith`. Snapshot: `plan/status-2026-11-22.md` |
| Fork 2026-11-22 (night, home) | ✅ batch B fixed + merged: 14 failing tests on `integrate/batch-b` `13c322d73f` (welcome page request, code-lens Open in Tab, usages test settings, stale inline-diagnostics test) fixed in `5e13493d92` `6e2204e036` `5d12e161da`; `zenith` ff + pushed. Upstream sync `d31d1074a0` (35 commits) merged `66bdccbd97`, pushed (`plan/sync-log.md`). Gate: `cargo check -p zed`, nextest zenith_* 672/672, clippy clean. `Zenith.app` bundled 23:10 (20 m 32 s) from `66bdccbd97`, launches; not yet checked by the owner |
| Fork 2026-11-23 (home) | ✅ `zenith` @ `16a24c9fa6`: plan 37 M1a (`zenith_deploy`), plan 39 scratches node, plan 39 PHP config M1 (the scratches/M1a review findings below are now fixed) |
| Fork 2026-11-23 (work, evening) | 🟨 pushed WITHOUT running tests or the gate (owner's call; only `cargo check -p zenith`). Merged: scratches fixes + "Scratches" label, deploy M1b (dialog + Remote Host panel, FTP/SFTP hardening, target-bound Keychain secrets), PHP modal + config fixes, HTTP history masking, `toolbar.breadcrumbs` default off, `zenith.navbar.enabled`. Opus-reviewed. Details and open items: `docs/guides/fork-findings.md` § "Review round (2026-11-23, work machine)". FIRST next session: run the full gate (`cargo nextest` on all `zenith_*` + clippy), then fix the HTTP history userinfo gap (`strip_url_userinfo`), then the open deploy items |
| Fork 2026-11-23 (home, night) | ✅ gate on merged tree: 976/976 zenith_* + project_panel/scratches, clippy -D warnings, `cargo check -p zenith`. Fixed: zenith_templates duplicate-action test panic (18 fails), HTTP history userinfo gap (every URL spelling; templates keep `{{var}}`), owner-approved masking names, `find_php` retry for all callers. Opus-reviewed. `zenith` @ `e02f05c5f9` (local, ahead 4) |
| Fork 2026-11-23 (home, late) | ✅ `zenith` @ `503fca5ea7` (local, ahead 4): cargo audit bumps (22 → 17), deploy follow-ups (8 items + race fixes, 3 Opus rounds, 84 tests). Plan 43 AI Terminal approved (offer-not-auto Supercharger, agy + gemini, tag + sha256 pin); plan 43 ON HOLD (owner) |
| Plan 44 (owner review 2026-11-23, 18 items; `plan/44-phpstorm-parity-round1.md`) 2026-11-24, work | 🟨 DONE, Opus-reviewed, gated, merged and pushed (`zenith` @ `2af98edadc`; branches deleted): #15 title bar 40 px, #16 tab padding (`Base12`), #13 navbar font, #8 "Scratches and Consoles", #10 Agent Review icon; 17b Z-logo icons, 17c Inter v4.1 (UI font size stays 16), 17d edit prediction provider none, 17e palette branding hidden (fork-wide, settings observer), #5 sticky headers ON by default with the upstream panic fixed in `autoscroll.rs` (anchor conversion, ~16 lines carried in the fork); #14 `zenith_menus` chunk 1 (PhpStorm menu order, Tools with 20 check-marked toggles, one submenu level, restart notice, Help bug-report/repo/email items dropped); #2 editor right-click menu (`zenith.editor_menu.enabled`). 2026-11-24 home: #1 tab menu merged `zenith` @ `0c561d328a` (4 Opus rounds; 3 `pane.rs` lines + appended block), #7 PHP dialog merged @ `f7e6572648` (3 rounds, 0 upstream lines), both pushed, neither seen in the app; owner bundle check of steps 1-5a passed (screenshots). 2026-11-25 home: #3 + #6 tab-bar end merged `zenith` @ `7f1980288a` (`zenith_rails::tab_bar_end` registry + visibility predicates, 3 upstream source lines + 4-line `#[path]` test hook; 3 rounds), #18 Find in Files splitter merged @ `217d6dfa88` (0 upstream lines; Opus ×2 NEEDS CHANGES, round 3 fix not re-reviewed), both pushed, neither seen in the app. 2026-11-25 work: #11 inspection widget (`zenith_problems`, tab-bar end, 0 upstream source lines) + #18 splitter follow-ups (keyboard/aria, Replace row) merged locally on fork `zenith` @ `ecbee8f25d`, unpushed, not seen in the app. 2026-11-25 work, fork worktree branch `feat/plan44-screenshots` (not merged, not pushed, not seen in the app): #4a tab-aware lens indent (PR candidate) + #4b usages style/author hooks; #17-R1 `rebrand_text` and bundled-text rebrand hooks; G1 pinned tabs one row; G2 end-of-line blame left alone. Plan 37 M4a C1 transport merged on `feat/plan37-m4a-edit-remote` @ `0cffe2ae20` (not on `zenith`); C2-C4 unbuilt. PENDING (unbuilt): #4 usages author part (built on the unmerged branch above), #9 Remote Host + Deployment is built through C7 on `zenith` (local, not pushed, not seen in the app; only Edit Local File, a global key for Select Opened File and show-hidden are open), #12 preview-tab italic is OK (settled), #17 rest of Zed-isms, menu chunks 2-3 (Code/Refactor/Git contents, live-vs-restart flags), Linux/Windows menu refresh. ROUND 2 (owner app check 2026-11-27 night, bundle `dc688c8b70`): 8 reports R1-R8 (empty editor state, PhpStorm look, raw action names in Recent Files, omz terminal theme, scratch autosave, External Library Remove, Include Path remove, PHPCS on a colleague's copy) are noted in plan/44 "Round 2", nothing built; owner adds more later. NOT SEEN IN THE APP: bundle postponed (owner); needs `DEVELOPER_DIR` (see fork-findings § Session 2026-11-24) 2026-11-25 work evening: pushed `zenith` @ `6ce6200365` (32 commits, final gate SKIPPED by owner, only `cargo check -p zenith -p zed` ran): #11 inspection widget + #18 splitter follow-ups, #4 code lens (indent fix, usages, author) + #17-R1 rebrand (`zenith::rebrand_text`, 4 `zed.rs` hooks, first-run files) + R2 keymap label + pinned tabs one row, menu chunks 2-3 (Code/Refactor/Git/Run, Tools submenus, unit toggle actions, flatten off macOS, L1 in-window rebuild, umbrella name test), plan 37 M4a Remote Host editable files (C1-C3, 6 review rounds, `remote_edit.rs`). NOT BUILT: C4 Compare (owner held), M4b/M2/M3, #9 layout. HOME SESSION: run the full gate (see fork-findings 'evening' section) and bundle; check M4a against a real FTP/SFTP host, the lens, menus (Linux/Windows flatten), Tools toggles, pinned-tab row, inspection widget, splitter keyboard. PENDING: #4 done except live look, #12 settled, #17 R3-R5 left as is (owner answers), Linux/Windows menus unverified. 2026-11-26 home: full gate on `6ce6200365` found 2 stale `zed` tests (fixed), then pushed + bundled `zenith` @ `4eaacbb784` (2026-11-26 00:28): Deployment dialog overflow + wrapped status lines, Remote Host "is empty" row, stock Split Pane hidden on markdown editor tabs; Opus-reviewed, NOT seen in the app. 2026-11-26 late: `zenith_http` truncated-response masking fix pushed (`zenith` @ `939b240ac7`), bundle not rebuilt; NDJSON and no-boundary multipart still unmasked. 2026-11-26 night: A1 ndjson + A2 multipart + repeated-key/json-seq masking merged locally (`zenith` @ `5635f4bd51`, not pushed, round 3 unreviewed); items 3 (Recent stale file_target) and 5 (no-stamp same-size upload) confirmed by reading, unbuilt. 2026-11-26 work: masking pushed `zenith` @ `ddca7589b4` (5 fix rounds, Opus + security reviewed); item 5 (`check_stat` needs both stamps; FTP listing date only in MLSD mode; listing channel errors fail the stat) pushed @ `5fd2be6eb6`; item 3 (`file_target` reset in `update_matches`) merged locally @ `d61f781aff`, unpushed. None seen in the app; bundle pending. 2026-11-26 work later: item 3 pushed @ `36432e8f01` with M4b core (`zenith_deploy` on_save.rs, `upload_mapped`, inert until the panel hookup), deploy C0 prerequisites, PHP tools status popover (replaces the toast), ligatures calt+liga default in editor and terminal; bundled `/Applications/Zenith.app` from `36432e8f01` (ad-hoc signed, DMG step failed as known). Then merged: project switcher (`zenith_title_bar`, 4/2 lines in `title_bar.rs`) and open-project dialog (`zenith_welcome::open_choice`, 2/2 lines in `zed.rs`). PENDING: Opus code + a11y review of the open-project dialog (merged on the owner's 'just finish it'), its checkbox tab order (drawn above the buttons, tabbed last), the open-choice seam in the switcher's `open_recent_paths`; switcher: double-press race of `ToggleProjectSwitcher`, multi-root badge mismatch, screen readers do not announce the selected row (needs a gpui change: active descendant while focus is on the search field), search field name and empty-state announcement; PHP panel: Shift-Tab wrap back to the more-actions button, a key test for that menu; deploy chunks C1-C6 of the #9/M2/M4b plan (list_compat, dialog tabs, Mappings and Excluded Paths, auto-upload checkbox + confirmation, Autodetect/remote browse, panel hookup with `UserSavedItem`, relayout + Locate) with the skip-answer root-path fix and `reconfirmed` fingerprint folded into C1/C3; masking gaps (value-shaped secrets, UTF-16, multi-line dotenv-style files); item 5 follow-ups (a hidden dotfile prompts on every save on servers without MDTM); NOT SEEN IN THE APP: everything since the 2026-11-24 bundle; 0.1 release waits for the plan 13 QA checklist and a full workspace gate. 2026-11-26 home night: combined-tree gate on `ddac351b3f` GREEN (`cargo check -p zenith -p zed`; nextest 9 crates 730 passed, 1 skipped; clippy -D warnings 6 crates all-targets + `title_bar` lib clean); `/Applications/Zenith.app` rebuilt from `ddac351b3f` (22:25, ad-hoc signed, DMG step fails as known) and now contains the switcher, open dialog, PHP status popover and ligatures; NOT yet seen in the app. Home build env: no `DEVELOPER_DIR` (xcode-select = `/Applications/Xcode.app`); a stale `DEVELOPER_DIR` in a running sccache server breaks `webrtc-sys` (`sccache --stop-server`). 2026-11-27 home: deploy C1 + C2 merged on fork `zenith` @ `1340bb4941` (Opus code + security reviewed; nextest 240; `origin/zenith` is already at that sha by a push nobody claims). C3 (dialog tabs, Mappings, Excluded Paths) built on `feat/deploy-c3` @ `f604937b9f` (250 tests, NOT merged): code review APPROVE after fixes, a11y review NEEDS CHANGES (Tab swallowed, Enter on a tab saves, controls not tab stops, errors not in the a11y tree); fix round briefed, stopped before any commit. C4-C7 planned (see handoff brief), unbuilt. Bundle in `/Applications/Zenith.app` (22:25) = `ddac351b3f`, has none of C1-C3. 2026-11-27 late: C3-C6 merged locally on `zenith` @ `8e6011b521` (all Opus-reviewed; nextest 344; C3 dialog tabs + keyboard/a11y, C4 upload-on-save checkbox + confirmation, C5 Autodetect + remote Browse, C6 persisted confirmation fingerprint + explicit-save hookup, autosave/agent writes/`Overwrite` do not upload). `origin/zenith` is at `8e6011b521` by a push nobody claims (third unexplained push). C7 (two-row toolbar, server line, `SelectOpenedFileInRemoteHost`, Tab/Shift-Tab in `RemoteHostPanel`) merged locally on `zenith` @ `dc688c8b70` (366 tests passed), not pushed, NOT seen in the app, needs a bundle check. Open: "Discard Edits" re-uploads reloaded disk text (needs one upstream line, owner decision); new bundle + app check for C1-C7. 2026-11-29 work: owner's `origin/fix/round2-fixes` (13 commits, R1-R3/R5-R8/R11-R14/R16 + extras) reviewed by 3 Opus reviewers and fixed in 3 rounds (`.env` redaction fail-open, terminal prompt git code-exec incl. filter drivers, CI hardening, scratch autosave, stale semantic highlights, skeleton, Type dropdown Enter, a11y); merged locally on fork `zenith` @ `fb7451fea3`, then upstream sync (108 commits, 3 conflicts, `ToolCopy`/`BookCopy` icons removed upstream) merged @ `74e7dc462a`; gate: 25 zenith crates 1200 + upstream crates 2693 + welcome/title_bar 72 passed, clippy clean; `zenith_agent_review` tests not compilable (not baselined). Pinned tabs separate row default `true` (owner). NOT PUSHED, NOT SEEN IN THE APP (skeleton, trust modal, hint rows, tab weight, `.env` colouring, Type dropdown). PENDING: bundle + app check; repo move (reuse `wp-sigmadevs/zenith` as the code repo: rename `main` to `docs-archive`, tag `docs-final`, push `zenith` as `main`, docs into `project-docs/`, prune upstream workflows) and release workflow (tag `zenith-v*`, checks, SHA-256, install notes; ad-hoc signed, no Apple account); hook-budget moves (~730 upstream lines); see plan 44 "Round 2 fix branch". |
| Fork branches in progress 2026-11-22 | ✅ all merged into `zenith` (checked 2026-11-23: `9d09c9e6dd` todo filters, `3da2b49dd3` welcome, `da0a6707c1` scratches run, `35648a90f2` run widget, `297f274e5e` templates M1); no Zenith branches left on origin |
| Plan 42 M0 | ✅ PHPantom `main` @ `b759b41da6` built (Rust 1.98.1, `--ignore-rust-version`), installed `~/.local/share/zenith/tools/phpantom/b759b41da6/phpantom_lsp` + `current`; SHA-256 in `docs/guides/fork-findings.md`. Security review: no new network/process/write sites. Stdio: `add_action` → `wp-includes/plugin.php:441` |
| Owner settings 2026-11-22 | `~/.config/zenith/{settings,keymap}.json` now point at `zed-config/config/zenith-settings.json` / `zenith-keymap.json` (were the same files as Zed's) |
| `.zenith` project dir | ✅ `feat/zenith-dir` merged into `zenith` (`0cb9e7432e`). New settings/tasks/debug go to `.zenith/`; `.zed/` still read (settings merged, `.zenith` wins). On `integrate/batch-b` (`4c4cf69555`) `.zenith/settings.json` replaces `.zed/`. Not yet checked in running app |
| UI mockups | ✅ `docs/ui-mockups` merged into `main` (`219d2e7`): `mockups/zenith-v1.html` (all features on one screen), `mockups/zenith-v2.html` = target look (Editing / Debugging / Agent review scenes, orange = agents only), Claude Design export (`5e0d712`); default Driftwood + Archipelago Icons (plan 14), being built in plan 34 |
| First build `cargo build -p zed` | ✅ on work machine (debug, after installing the Metal Toolchain; first build ≈ 1 h, incremental ≈ 2 min; target/ ≈ 25 GB) |
| `cargo test -p workspace` | ✅ 307 passed (work machine) |
| IDE server (plan 06) 2026-12-07 | 🔨 06.1-06.6 built; 06.7a (`f214e2dbd7`) and 06.7b (`a653b6bc80`) built and Opus-reviewed, tools not yet listed (06.7c lists them). First real app check FAILED: `/ide` printed "Couldn't connect to Zenith." while the server logged "client connected"; lead hypothesis: `mcp` WebSocket subprotocol not echoed (fix in progress, unverified). 06.8a/06.9 not built, blocked behind the `ws.rs` changes. Owner sign-offs pending |
| Settings sync (UI-56) 2026-12-07 | 🔨 56.1-56.3 and 56.4 A-D built and Opus-reviewed (`adff28b87e`, `65b59f564f`, `c559634685`); 56.5-56.7 planned, not built. Not seen in an app |
| Branch `ui/00-design-tokens` 2026-12-07 | HEAD `c559634685`, 11 commits unpushed. Resume brief: `.claude/handoff-2026-12-07-evening.md` |
| Toolchain | Rust 1.98.1 (pinned by repo), Xcode 26.5 (work machine now also `/Applications/Xcode-27.2.0.app`; `xcode-select` still points at CommandLineTools; set `DEVELOPER_DIR`, see fork-findings), cmake 4.5 |

Installed on **work** machine (home ran `zed-kit/install.sh` 2026-11-17: zed-php-fmt link + phpactor.json; WPCS 3.4.1 in global Composer (phpcs pinned to 3.13.6: WPCS has no PHPCS 4 support; Homebrew phpcs 4.0.4 also present, `~/.zshrc` puts `~/.composer/vendor/bin` first); no Xdebug; home Zed settings = symlink to `~/GithubProjects/zed-config`, Phpactor off via `"!phpactor"` since its first commit): `~/.local/bin/zed-php-fmt` → repo symlink; `~/.config/phpactor/phpactor.json`; Zed settings backups `~/.config/zed/settings.json.backup-20261115-*`.
Machine facts: PHP 8.5, Composer 2.10, Node 22, phpcs + WPCS in `~/.composer/vendor/bin`, Valet, fswatch; no Xdebug, no Intelephense licence. Home machine: Xcode 26.5 + Metal Toolchain, cmake.

Open issues (plan 03):

- Verify 03 in Zed: go-to-def/rename, Phpactor code action, PHPCS (WP) / PHPStan (Laravel) inline, Pint on save, no duplicate completions, per-project Intelephense stubs applied, Phpactor auto-download.
- Xdebug not loaded (`install.sh --with-xdebug` or Herd/Valet PHP).
- `install.sh --dry-run` labels real checks as `dry` too (cosmetic).

## 2b. Rebrand (plan 02): status

Owner decisions: **full rebrand** ("everything"), **telemetry/crash/auto-update off**, settings **copied once** (done).

`feat/branding` commits on top of the icon commit:
- `9359dfe882` core: `paths.rs` APP_NAME "Zenith" (+ removed main.rs bin-name assert), release_channel display_name + app_id → `io.github.wp-sigmadevs.Zenith*`, URL scheme `zenith://` / `zenith-cli://` (+ Cargo.toml osx_url_schemes), CLI → `/usr/local/bin/zenith`, auto-update off via `.cargo/config.toml` `ZED_UPDATE_EXPLANATION`, telemetry defaults off, DMG `Zenith-<arch>.dmg`, plist strings.
- `04f99cf8a4` + `7ab5ccdbaa`: user-visible "Zed" → "Zenith" (UI strings + settings doc comments). Rule: app/editor → Zenith; Zed's services/company (zed.dev account, Zed AI/Pro, Zed Agent, edit-prediction data, billing, extension registry, Zed Industries) stay "Zed". Kept on purpose: identifiers, `ZED_*` env, `.zed/`, `.zed_server`, zed.dev URLs, HTTP User-Agent, MCP/DAP client names, font/icon/theme names ("Zed Plex/Mono", "Zed Icons"), base keymap "Zed", internal `zed:///` mention URIs and `zed://schemas/` (persisted/internal), Windows-only code.
- `8c4e083700` fix: telemetry test compiled after importing `BorrowAppContext`.
- `057ee02022` logo: `assets/images/zed_logo.svg` + Zed half of `zed_x_copilot.svg` → monochrome Zenith glyph (peak + sun).
- `9e995fb586`, `0214f9dbc5` tagline "IDE depth. Editor speed." (onboarding, welcome, snap summary).

Verified (home machine): `cargo check -p zed` ✅; tests ✅ 785 passed / 0 failed (release_channel, paths, cli, workspace, client, agent_skills, terminal, context_server, zed, title_bar, oauth_callback_server); bundle opens with Zenith name/icon.

Left: Windows instance names still `Zed-Editor-*` (only matters on Windows). Fork README `> [!IMPORTANT]` notice: owner removes it by hand before merging into `zenith`.

Data: on the work machine `~/.config/zenith` and `~/Library/Application Support/Zenith` were copied from Zed (db via `sqlite3 .backup`). On the home machine Zenith was launched first, so it has a fresh data dir; copy Zed's db over it (Zenith quit) if history is wanted.

Name risk: pending USPTO "ZENITH" word mark (Zenith IOS Manager LLC, filed Jun 2025); goods/services unchecked. Check before any public release.

## 3. Owner decisions (2026-11-23, all approved)

1. ✅ Commit prefix `feat(<crate>):` (plans 02/16 updated).
2. ✅ `<example>` blocks dropped from agent descriptions.
3. ✅ Scratches kept (plan 04/39 node is built).
4. ✅ Plan 22 shrunk to tasks.json recipes + a guide (lead-engineer audit, no fork code).
5. ✅ (`ac604bb44d`) HTTP history masking: add `ssn`, `card_number`, `cvv`, `cvc`, `otp`, `totp`, `mfa_code`, `pin`, `secrets`, `tokens`, `refresh`, `signing_key`, `write_key`, `AccountKey`; not bare `access`..
6. Collab + invisible worktrees: document only (owner works solo); no upstream hook.
7. ✅ Deleted the 13 merged fork branches on origin (commits stay in `zenith`).
8. `settings_ui` entries for `zenith.*` flags: deferred, add as one batch later.
9. ✅ (`e9e8409070`) `find_php` 10 s retry moves into `find_php` itself (all callers).
10. `project_panel` 9 hook lines: accepted exception to plan 02's budget of 5.
11. "Scratches > Scratches" label: leave.
12. JetBrains settings import (plan 31): after the gate and bundle check.

## 4. Next steps (in order)

Owner decisions 2026-11-22: plan 42 approved; plans 14/34 fork-only parts; batch order A → B → E → C → D; editor look = PhpStorm; delete worktrees right after merge.

000. **2026-11-29 repo move + release (work machine).** One repo now: `wp-sigmadevs/zenith` `main` = the code (Zed history), docs under `project-docs/`, old docs on branch `docs-archive` + tag `docs-final`. Pushed on the owner's yes: `main` @ `46bda60ca9` (workflow-only `.github/`, project-docs, `.claude`); the fork checkout `~/GithubRepos/zed` is on `main` tracking `origin` = wp-sigmadevs/zenith (`fork` = old wp-sigmadevs/zed, `upstream` = zed-industries/zed, old `main` renamed `upstream-mirror`). Owner set the default branch in the UI. First manual dispatch of `build-mac-dmg.yml` (run 46251323997) built the app in 112 min cold and failed only on a typo in the rename step; fixed, second dispatch run 46260889325 started 2026-11-29 12:10 UTC (cache is cold again because a failed job saves none). PENDING: read that run (verifier + upload steps never ran yet), download the DMG artifact and do the app check list; owner-in-UI: tag ruleset on `zenith-v*`, Actions read-only default; rewrite the two-repo prose in `.claude/agents/*` and this file; delete 9 merged local branches (owner); first public tag `zenith-v0.1.0` only after the app check; app shows version 1.32.0 (bump `crates/zed/Cargo.toml` if wanted). The `~/GithubRepos/zenith` docs checkout now tracks the code repo's `main` (ahead 191/behind 41678): do not pull/push there.
00. ✅ Batch B merged + upstream synced + bundled (home, 2026-11-22 night). Owner: quit the old Zenith, relaunch, check ⇧⇧/⌘E/⌘⇧6/⌘⇧F, welcome Projects/New Project, lens Open in Tab. Then batch E → C → D from the in-progress branches above; remove each worktree right after its merge.
0. **Only when the owner asks:** `cargo check -p zed` + zenith crate tests, then bundle current `zenith` (stable channel ⇒ `Zenith.app`; ~2.5 h without warm sccache; keep ≥ 30 GiB free, 56 GiB late 2026-11-22). Then: confirm ⇧⇧/⌘O/⌘E/⌘⇧E no longer quit; screenshot vs `mockups/claude-design/Main.dc.html`, then tool windows + Search Everywhere (not yet checked). Remaining gaps + owner's settings edit (PHP servers, WP stubs): `plan/visual-check-2026-11-19.md`. Do not restore the backup app (owner).
0b. ✅ `feat/look` is in `zenith`. Owner: remove the fork README notice.
0c. Plan 27 TODO window ✅ in code (`294b4c570a`, plan 27 §Progress; not seen in the app). Done in fork (unpushed): plan 21 B0–B2, plan 05 C1–C3. Next: plan 05 C4/C5, plan 21 B3, running-app checks. Board gaps waiting on plans: plan 34 "Main board check" table.
0d. ✅ 2026-11-21 wired `zenith_http`, `zenith_refactor`, `zenith_postfix`, `zenith_wordpress`, `zenith_laravel`, `zenith_nextjs` (`zenith_nextjs` merged as in-progress/unreviewed, `d94951dfb3`). Still open from the merge review: `project_panel` 9 hook lines + 475-line module: owner accepted (§3.10). Known gaps: plan 39 M3 and hook 5 not built; `apply_to_disk` not transactional; `read_regular` duplicated in laravel/nextjs (unify with the shared fn in `zenith_php_tools`); `zenith_row_kind` per-frame cost; redirect check misses hostnames resolving to loopback; wordpress scans only the first 4 KiB of a line; `zenith_menu` hook untested; fish quoting untested (fish not installed); a future wordpress caller must use a bounded read before `index_source`.
0a. Owner to decide: JetBrains settings import first slice (plan 31) on the welcome Customize page: detect `~/Library/Application Support/JetBrains/<Product><ver>`, import keymap base + editor font/size/tabs/soft wrap/theme; hide or redirect "get merch"/"open docs".
1. ✅ 2026-11-16: notice removed, `feat/branding` merged into `zenith` (`76f912fa08`), pushed.
2. ✅ Commit prefix `feat(<crate>):` decided 2026-11-23 (§3.1); close plan 02.
3. ✅ Plan 17 (2026-11-19): sccache, nextest, bacon, cargo-sweep, line-tables-only; `plan/build-log.md`.
4. lead-engineer re-checks the agents' Zed API facts against the real fork source (8 items still marked *verify*).
5. Verify plan 03 in Zed (checklist in `zed-kit/README.md`) → mark ✅, close its issue.
6. Plan 15 superseded (no `zenith_core`) → Phase 1 (04 scratches?, 14 toolbar, 05 local history…).

## 5. Gotchas

- Commits must be conventional (`docs:`, `feat(x):`, `fix:`, `chore:`); a hook rejects others.
- Claude's auto-mode may block `git push` to a public repo unless you ask for it explicitly in chat.
- Supercharger blocks writes under `~/.config/` and creating `.claude/hooks/` from Claude; do those yourself.
- Project agents load only in sessions started inside `~/GithubRepos/zenith`. Start Claude there, or symlink `.claude/agents` and `.claude/hooks` into the fork.
- Admin on a personal-account repo can't be granted to collaborators; do admin tasks as `wp-sigmadevs` (`gh auth switch -u wp-sigmadevs`).
- 2026-11-29: both `smrafiz` and `wp-sigmadevs` are logged in with gh (active: `smrafiz`, push but no admin on `wp-sigmadevs/zenith`). Branch rename, default branch, rulesets and Actions settings need `gh auth switch -u wp-sigmadevs` (ask the owner first) or the web UI. A workflow added only on a non-default branch is not registered until a commit touching it lands on the default branch.

## 5b. Resume prompt for Claude

```
cd ~/GithubProjects/zenith && claude   # work machine: ~/GithubRepos/zenith
> Read HANDOFF.md, CLAUDE.md and .claude/handoff-ee04072a-19df-4d7b-bb79-bad11f0f03cb.md (the current brief). Never build/bundle unless the owner says so in that message; ask about §4 step 0.
```

## 2026-11-30 status (work machine)
- Branches: `develop` is the working branch (pushed, @ `68c5a98bd8`); `main` @ `1fc71e9552` is release-only.
- Alpha: tag `zenith-v0.1.0-alpha.1` on `main` @ `1fc71e9552` pushed; release run 46390900973 builds a draft pre-release. Next: check the draft (DMG, `.sha256`, attestation, notes), owner publishes.
- Smoke test of run-3 DMG (same commit): bundled PHPantom works (inlay hints, code lens), git blame, status bar fine.
- Mockups v3: 52 boards in 11 groups (`project-docs/mockups/claude-design-v3/`, boards 12-63), passes done: a11y (contrast, 11px minimum), taste (Larkspur, no dashes, tokens), motion (`MOTION.md`), Apple (tracking, tabular nums, increase-contrast, undo over confirm), new boards 56-63, UX (focus rings, 24px icon buttons), type scale 11/12/13/14/16/20 with button tokens 24/32, radius/shadow/4px spacing tokens.
- Disk: 32 GiB free after removing the phpantom-fix worktree and sweeping `target` to 40 GB.
- Upstream: `develop` 16 commits behind (base 2026-11-29); next weekly sync about 2026-12-06.
- Next: C10 (menu "Zed" strings via zenith_menus), then C0 (tokens.css into the Zenith theme and UI defaults), C1-C5 chrome; each Opus plan, Sonnet build, gates, Opus review, owner screenshot vs board.
- Open: sc-de-ai pass on docs/READMEs (needs a session rooted in `~/GithubRepos/zed`); `docs-final` tag deletion (owner undecided); default branch to `develop` (owner, GitHub settings); tag ruleset and Actions read-only before 0.1.0; stale branches `fix/phpantom-bundle-review`, `origin/feat/bundle-phpantom-and-tools-prompt`, merged local branches.

## 2026-11-30 evening status (work machine)
- `develop` @ `7f1e2fa3c6` pushed. Alpha `zenith-v0.1.0-alpha.1` published as Latest (not pre-release); DMG checksum and attestation verified.
- UI build plans in `project-docs/plan/ui/` (58 plans today, UI-00 to UI-56 plus UI-07b; start at its README). UI-00/01 reviewed; UI-02..54 need a `lead-engineer` review before building. Builders: agy / opencode, one chunk at a time.
- De-AI pass done on project docs and README.
- Next: build UI-00 chunk 0.1, then UI-01, then UI-02..07.
- Open: telemetry switch sends to Zed servers (plan 18 A8); `0.*` releases marked pre-release by CI (fixed 2026-12-09, 0f730b22be); `docs-final` tag; `zenith_core::ui` → `zenith_ui` done 2026-12-05.

## 2026-12-02 status (home machine)
- `develop` @ `27ebf309be` pushed. Merged: UI-07 Chunk 7.2 (`CONTEXT_MENU_MIN_WIDTH` 260, test anchor left 340), 12-01 fixes (floating dock fills height and hides while a dialog is open; popup stays open only for a context menu or Picker; skeleton minimap + View → Minimap), Find in Files from the Project panel (`NewSearchInDirectory` hook forwards to the Zenith popup; pinned popup rescoped; hidden worktrees ignored).
- UI-08 (welcome) planned on branch `ui/08-welcome`: six chunks (8.1, 8.2a, 8.2b, 8.3, 8.4, 8.5), nothing built. Plan: `project-docs/plan/ui/UI-08-welcome.md` (§11 review).
- A debug app build was started on the home machine.
- Unverified on screen: dock, minimap, Find in Files, 260 px menus.
- UI session state: `project-docs/plan/ui/HANDOFF.md`.

## 2026-12-03 status (home machine)
- `ui/00-design-tokens` @ `224f5a0a87`, pushed: UI-08 Welcome complete (8.1-8.5) and UI-09 chunk 9.1 (board trust dialog via `zenith_trust`, security-reviewed over 3 Opus rounds). `ui/08-welcome`, `ui/09-trust-restricted` and the phpantom branch are deleted. `develop` is behind (no UI-08/09).
- Next: owner running-app check of UI-08 and the 9.1 modal; then UI-09 chunks 9.2 (banner + status), 9.3 (title-bar badge + popover), 9.4 (Run gating), UI-10. Open decisions: 8.3 Trust sub-label wording, remote-home trust gap accessor, deferred feedback items (`project-docs/plan/ui/feedback/2026-12-02*.md`).
- Details: `fork-findings.md` 2026-12-03; plan status in `UI-08-welcome.md` §12-§16 and `UI-09-trust-restricted.md`.

## 2026-12-03 status (work machine)
- **Released `zenith-v0.2.0-beta.1`**: `main` = `develop` = `ui/00-design-tokens` = `8e762bfe4a`, pushed. CI run `47091202291` builds the DMG as a draft release; the owner publishes it. The beta shows version 1.32.0 (owner accepted; About window 13.1 not built). Release-notes line to add: remote dev over SSH downloads Zed's remote server.
- Built today, from owner app checks:
  - Welcome: one-line names, list scroll, full-width table, narrow rows.
  - Trust: shield icon and sub-label.
  - Title-bar click keeps focus.
  - Lens: none on PHP call statements, and aligned to the code column.
  - Empty-pane hints setting; splash setting.
  - Light-theme tokens; search box inside the bar.
  - Dark title bar REMOVED (owner).
  - Upstream Zed updater neutralised (Opus security review: ship).
  - CI stamps `ZENITH_VERSION` and `ZED_UPDATE_EXPLANATION`.
- Plans verified or written today: UI-07b, UI-09 9.2-9.4 (9.3b "Trusted via" needs a 6th upstream site + restart, owner Qs open), UI-13 (GitHub Releases updates, owner answers recorded), UI-55, UI-56 (security review: 5 MUST fixed in plan), plan 06 / UI-54 IDE server (owner Qs open).
- Queue: `project-docs/plan/ui/feedback/2026-12-03.md` (terminal Nerd Font fallback, UI-13 13.1/13.2, light-theme pass 2, 13.6 remote server asset, "Update" label, ignore hanging upstream test, then UI-55 → UI-07b → UI-56).
- Details: `fork-findings.md` 2026-12-03 (work machine). Next two home days: `project-docs/plan/ui/feedback/2026-12-04-home-next-steps.md`.

## 2026-12-06 status (home machine)
- **IDE server (plan 06):** 06.1 DONE (`746ad83529`), 06.2 DONE (`2cbf61972b`, fix `43794b97aa`, Opus R2 clean), 06.3a DONE (`0a55d5e14e`, Opus R1 clean), 06.3b DONE (`56d4c71a62`; fixes `dad620ecd2`, `928b7c5900`; Opus R2 clean), 06.3c DONE (`9c9d589b24`; tests `de8f086852`; Opus R1: no MUST). A project cannot remove the user's `private_files` (upstream `ExtendingVec` extends; pinned by tests, `4e50cc1d60`). Pending: manual `/ide` gate. gpui tests with real sockets need `cx.executor().allow_parking()`; `Workspace::test_new` leaks a ref, so also call `window.remove_window()`.
- **06.4 DONE** (`c1003311b6`, fix `f6a52e2c6e`); 06.5a DONE (`1056fdffa2`, fix `7905361418`); 06.5b DONE (`dcc28e06d2`, fix `eef1b4f6d7`); 06.5c DONE (`d5632269c3`, fixes `bfcd9315fd`, `8bff0e1609`, pin `eb8837243d`; Opus R3 ship); 06.6a `getDiagnostics` DONE (`1a673270bb`, fix `691eb1c4be`; Opus R1: no MUST); 06.6b `openFile` DONE (`ca1a55f05e`, fix `9f1fe87977`; Opus R1: no MUST/SHOULD). Scan-excluded paths (`.git/**` etc.) private for all tools (owner 2026-12-06): DONE `4a34ab4f0f` (Opus R1 ship). UI-56 O4 DONE 2026-12-07: GitHub OAuth App registered (client id in UI-56 §10 Q2; confirm "Expire user access tokens" is off). 06.7 plan written 2026-12-07 (`project-docs/plan/ui/feedback/2026-12-07-plan06-06.7-brief.md`; owner sign-offs pending); 06.8a and 06.9 briefs in the same folder (`...-06.8-brief.md`, `...-06.9-brief.md`). Default `private_files` gained `auth.json`, `.npmrc`, `.netrc`, `.htpasswd`, `id_rsa`, `id_ed25519` (`d2c88e01b8`). Owner manual gate pending for 06.1-06.6: nothing has run against real Claude Code; recommend the app check before 06.7b (plan 06 §0.4, §06.6).
- **Release `zenith-v0.2.0-beta.2` started**: `main` = `develop` = `ui/00-design-tokens` = `29ce52c5f5`, tag pushed, CI run `47553866305` builds the DMG as a DRAFT (beta.1 took 2h42m). Owner publishes after a look; publishing is what lets the in-app updater see it. beta.1 has no updater (About window landed later), so beta.1 users download beta.2 by hand once. Release notes: manual update this once; remote dev over SSH downloads Zed's remote server; DMG ad-hoc signed, not notarised.
- Built from the alpha.10 app look (all committed): plain licences link, matching radii (`ZTooltip`, well frame), Enter hint follows focus, button labels centred without the hint, rail press tile gone + 4 px gap, ping-pong install bar, PHP dialog on `AlertDialog::extra_wide()` (768 px, ellipsised paths), Install CLI back in the app menu, phpstan only expected when used, stale Zenith-written PHPantom path cleared silently. Debugger env redaction (`DebugAdapterBinary::redacted()`) pushed.
- Not seen in the running app: everything after alpha.10 (owner wants no more test bundles; the draft is the look). Open: link role for the licences link, `zenith_look` prompt hint defect, tooltips elsewhere keep the old radius, phpstan detection misses packages that only pull phpstan in, `handle_missing` stats the disk on the main thread, redaction gaps (client.rs:135 debug log, RPC view, C# `environment`).

## 2026-12-05 status (home machine)
- Branch `ui/00-design-tokens`: pushed by the owner's word: `origin` = local HEAD `d0fd84579c` (a11y `0917177ee0`, security `d0fd84579c`).
- Built since 2026-12-03: UI-13 13.1-13.5, UI-55 55.1-55.4 and 55.6 (Open Project dialog), UI-56 56.1-56.3, menu fix + Check for Updates, one popup shadow `shadow_popup`, rail hover pill, PHP tools toasts, PHPantom not-installed notice. Per-chunk commits: `project-docs/plan/ui/README.md` build status.
- Security: spawn errors no longer print env values (`util::command::Command`, `LanguageServerBinary`, extension/context-server/agent-server commands print env names only). Debugger leaks fixed and Opus-reviewed (`DebugAdapterBinary::redacted()`, Debug names only, `CopyDebugAdapterArguments`, launch-failure console print, `shell_env.rs` errors lengths only). Known gaps left: `dap/client.rs:135` debug-level request log, `debugger_tools` DAP RPC view, C#-style `environment` array, no test pins the two call sites; ~132 upstream lines in 4 files (over the hook budget, accepted as a security fix). Owner still has to rotate the Gemini/OpenAI/NVIDIA keys and scrub `~/Library/Logs/Zenith/Zenith.log`.
- Accessibility pass (focus ring 3:1 via `border.focused` overrides in `assets/settings/default.json`, link and About muted-text contrast, toast/notice roles and labels, Open Project button descriptions) built, Opus-reviewed, committed and pushed.
- Not seen in the running app: everything above since the owner's second look. The stamped bundle (alpha.9) is at `/Applications/Zenith.app`.
- Decided 2026-12-05 (owner): `zenith_core` is not built; shared UI lives in `zenith_ui`, other helpers in their feature crate (plan 15 superseded, `CLAUDE.md` updated). Hot exit stays upstream behaviour. `choice_picker` duplicate stays drift until a third user. 32 px tone tile stays.
- Current state, failures and reproduce commands: the single `.claude/handoff-*.md` brief.
