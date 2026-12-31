# Zenith — Handoff (work machine → home machine)

Short status. Old state rows, rebrand notes, the full next-steps list and the dated status sections 2026-11-30 to 2026-12-06 are in [HANDOFF-archive.md](HANDOFF-archive.md) (verbatim). Work machine repos: `~/GithubRepos/`; home machine: `~/GithubProjects/`. Read with `CLAUDE.md` and `plan/README.md`.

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
- `xcodebuild -downloadComponent MetalToolchain` is required; without it `gpui_apple` fails with "missing Metal Toolchain". An Xcode update can remove it (27.3 did): check `xcodebuild -showComponent MetalToolchain`.
- Need ≥ 80 GB free for Xcode plus Zed's `target/`.

## 2. State

**Update 2026-12-31 (home, evening):** build `93553af` was checked on screen (three framework panels, dark and light, narrow to wide, bottom dock, empty and error states). The faults found and the small fixes of the weekend list are built, reviewed (Opus, three rounds) and green at home; pushed on `ui/boards-batch-1` (`f83fefdadb`), production build 52993261843. A second batch (limit warnings, badge contrast, Laravel ACTION and footer) and a third (short tab names, nested WordPress folders) are reviewed, green and pushed. The first batch was seen in build `f83fefd` on 2027-01-01, dark only; the others are not seen yet. Open: the PAGE badge in narrow Next.js panels.

**Update 2026-12-31 (office):** framework panels part two, rounds 1 and 2, are reviewed, tested and red-proven on GitHub and pushed on `ui/boards-batch-1` (up to `e56670054d`). The WordPress, Laravel and Next.js panels were compared with boards 27, 28 and 29 in a production build (`917f338bef`), dark and light, wide and narrow: the eight differences found are fixed in `1bd3443d9d` and `cbaa9236af`. A production build with them was started (52945146344) and is not seen yet. Not seen: bottom dock, empty, loading and error states. The brief is the one `.claude/handoff-*.md`.

**Update 2026-12-30 (home, night):** round 1 of the framework panels and scratch sharing with Claude Code are tested at home and reviewed (Opus), with the fixes on `ui/boards-batch-1`. Open: the last WordPress review, one PHPantom fix (parent folder with WordPress and Laravel side by side) and the red proof. TODO and Problems were seen in a production build; seven UX fixes wait for the owner. Then round 2, the panels. The brief is the one `.claude/handoff-*.md`.

**Update 2026-12-30 (office, evening):** framework panels part two, round 1 (data for WordPress, Laravel and Next.js, WordPress functions for PHPantom, Welcome label, shared panel parts), and scratch sharing with Claude Code are on `ui/boards-batch-1` up to `a97ed705f8`. They compile and lint clean on GitHub (run 52747781253); tests, reviews and red proof are open. Next: those, then round 2, the panels.

**Update 2026-12-30 (office, afternoon):** TODO and Problems part two (run and stop per scope, Fix All with undo, quick fixes, since-branch banner), the window question in every recent list, the Laravel route parser and the empty page behind a starting terminal are reviewed, green on GitHub and pushed (`92b3311db4`). Intel Mac builds work. A production build of this commit was started (52725669043); nothing of it has been seen on screen yet.

**Update 2026-12-30 (office, morning):** the release workflow builds a DMG for Intel Macs too, behind `.github/publish-intel` (now `beta`); it has not run yet. Everything on `ui/boards-batch-1` is reviewed and green on GitHub (run 52678566439). Next, on the owner's yes: a trial Intel build, then a production build and the on-screen check.

**Update 2026-12-30 (home, night):** the red TODO test and all review findings are fixed, the fixes of Problems, TODO and the three panels have their red proof, and quitting asks by the same check as closing a terminal tab (`2b1ebb3383`). Reviewed (Opus, two rounds, SHIP), fixes in `853f255532`, `8d9eb8f442`, `f0c08ba071`; pushed on the owner's word. Nothing seen on screen yet.

**Update 2026-12-29 (office, evening):** the whole batch is committed and pushed on `ui/boards-batch-1` (code up to `8f4555ae26`): settings key, project switcher, terminal close warning, cmd-shift-t, Problems, TODO, the WordPress, Laravel and Next.js panels and the updater for Intel Macs. Clippy and the app check are green; one TODO test is red (Escape with the author menu open). Several parts still need their final review and nothing has been seen on screen. Decided: Intel Mac build in the next update, Windows as its own project. The table is in the one `.claude/handoff-*.md`.

**Update 2026-12-29 (home, night):** the first on-screen findings (settings rows, search indexing banner, settings saving to the wrong file) and the shared panel parts are reviewed and pushed on `ui/boards-batch-1` (`dd345ef9e2`). Production build `52291590410` was checked on screen; build `52368385759` with these fixes was started and is NOT SEEN yet. Number field saves are on hold on a local branch. Next: the on-screen check, then the Problems and TODO redesign.

**Update 2026-12-28 (office, evening):** batch 1 is reviewed and committed on `ui/boards-batch-1` up to `096c416d7d`. In progress there, not reviewed: the owner's first on-screen findings (settings row alignment, indexing banner) and the shared panel parts S0 + K0. Next: finish them, then a production build on GitHub and an on-screen check. The brief is the one `.claude/handoff-*.md`. Beta.5 is on hold.

**Update 2026-12-27 (office, evening):** board work now collects on `ui/boards-batch-1` and merges into `ui/00-design-tokens` on the owner's word. Search popups and the held Enter fix are committed; switcher, Recover, nav bar, settings dropdowns, six panels and the Open Project dialog are committed there as work in progress (not all reviewed, 3 tests fail). The brief is the one `.claude/handoff-*.md`. Beta.5 is on hold.

**Update 2026-12-27 (home, night, for the office):** `ui/00-design-tokens` is pushed up to `29bd34c8cd`: remote project fixes, library updates, dropdown and picker fixes, accent bar. The brief is `.claude/handoff-8f266f42-c9a1-49bb-aa3e-5b54d4cb7ecc.md`, the task list `.claude/office-tasks-2026-12-27.md`. Beta.5 is on hold.

**Update 2026-12-26 (home, evening):** Settings follows the design boards (last commit `99f5fc9cd2`), and What's New, the update fallback, the shared look and Resume Session for terminal tabs are in; all pushed to `ui/00-design-tokens`.

**Update 2026-12-24 (home, night):** the brief is `.claude/handoff-8f266f42-c9a1-49bb-aa3e-5b54d4cb7ecc.md`. The Zed merge to `61d40031a8` is finished on `sync/upstream-61d4003`: reviews have no open MUST, and the app check of a dev build found nothing broken by the merge (it covered Search Everywhere, Recent Files, menus, terminal glyphs, Bangla and the trust dialog). It is not in `ui/00-design-tokens` until the owner says so.

**Update 2026-12-24 (office):** `zenith-v0.2.0-beta.4` is published (`7317626055` on `main`, PRs #33 and #34). One colleague updated from beta.3 inside the app; another got the GitHub rate-limit message. Next: the beta.5 list in §4.

**Update 2026-12-24 (home):** everything through `5bc2a0636f` is pushed. A local DMG of that commit is built and installed on the home Mac. Next: full test suite, then the beta.4 PR into `develop` on the owner's word. The task list is in the one `.claude/handoff-*.md` brief.

One line per area; full rows and shas in the archive (§2). Code wins over this file.

| Area | State |
|---|---|
| Plans, GitHub repo `wp-sigmadevs/zenith`, 15 agents + hooks | ✅ one repo: `main` = code, docs in `project-docs/`, old docs on `docs-archive` + tag `docs-final` |
| Rebrand (plan 02), icon, `.zenith` dir, Plan 01 build, Plan 42 PHPantom | ✅ done (archive §2, §2b) |
| Wired fork crates (welcome, look, inspections, local history, external libraries, http, refactor, postfix, wordpress, laravel, nextjs, deploy, menus, title bar, navbar, trust, updater) | ✅ merged; most NOT SEEN IN THE APP, see below |
| 03 config layer (`zed-kit`) | 🟨 installed; PENDING verify in a running Zed (go-to-def/rename, Phpactor action, PHPCS/PHPStan inline, Pint on save, no duplicate completions, stubs, Phpactor download); Xdebug not loaded |
| Plan 33 accounts | ⬜ brief only; Sign In hidden |
| Plan 43 AI Terminal | ON HOLD (owner) |
| Plan 37 deploy / Remote Host (#9) | 🟨 C1-C7 built; PENDING app check; "Discard Edits" re-uploads reloaded text (needs 1 upstream line, owner decision); masking gaps (value-shaped secrets, UTF-16, multi-line dotenv); hidden dotfile prompts on every save without MDTM |
| Plan 44 round 1-2, menus, switcher, open-project dialog | 🟨 merged; PENDING Opus a11y review of open-project dialog (checkbox tab order, `open_recent_paths` seam); switcher: double-press race, multi-root badge, no screen-reader announce of selected row (needs gpui active-descendant), empty-state announce; PHP panel Shift-Tab wrap; Linux/Windows menus unverified |
| UI-00..UI-13, UI-55 (pushed) | ✅ built. NOT SEEN IN THE APP: dock, minimap, Find in Files popup, 260 px menus, everything after alpha.10 |
| Releases | alpha.1, `zenith-v0.2.0-beta.1`, `zenith-v0.2.0-beta.2` (draft, CI `47553866305`; owner publishes). Shows version 1.32.0. DMG ad-hoc signed. Notes: manual update once; remote dev downloads Zed's remote server. Name risk: pending USPTO "ZENITH" mark (Zenith IOS Manager LLC); check before any public release |
| Security follow-ups | PENDING owner: rotate Gemini/OpenAI/NVIDIA keys, scrub `~/Library/Logs/Zenith/Zenith.log`. Redaction gaps: `dap/client.rs:135` log, `debugger_tools` RPC view, C# `environment`; ~132 upstream lines in 4 files accepted; telemetry switch sends to Zed servers (plan 18 A8) |
| Known gaps | plan 39 M3 + hook 5; `apply_to_disk` not transactional; `read_regular` duplicated (laravel/nextjs); redirect check misses loopback hostnames; wordpress scans 4 KiB per line; fish quoting untested; stale `test_zenith_panel_chrome`; `zenith_agent_review` tests not compilable; licences link role; `zenith_look` prompt-hint defect; old tooltips keep old radius; phpstan detection misses transitive packages; `handle_missing` stats disk on main thread |
| IDE server (plan 06) 2026-12-07 | 🔨 06.1-06.6 built, 06.7a/b built + Opus-reviewed. First app check FAILED: `/ide` "Couldn't connect to Zenith." (lead hypothesis: `mcp` WebSocket subprotocol not echoed, fix unverified). 06.8a-1..3 built 2026-12-14/15 (see next row); 06.8a-4 docs, 06.8b Gemini, 06.9 not built. Owner sign-offs pending; manual `/ide` gate for 06.1-06.6 pending |
| IDE server 06.8a MCP over HTTP (2026-12-15) | 🔨 `7e21b61977` (06.8a-1), `a1ea15f42b` + `d6e53583ad` (06.8a-2), `d7369729af` (06.8a-3: `mcp_http` setting default off, token file in `paths::data_dir()/ide_server/mcp_token`, one connection numbering + a cap per listener, listener handover on same-port restart, status "IDE: N agent(s) connected" / "IDE: MCP off, <why>"). Pushed to `ui/00-design-tokens` (`d7369729af` is on origin). nextest `zenith_ide_server` 340, clippy, `cargo check -p zenith` rc=0. T2: 3 review rounds (security R1/R2 ship; code R3 MUST fixed); last fix (`applied` cleared when nothing runs) had NO 4th Opus pass (cap), sabotage-proved by the main session. NOT run against a real HTTP client (Codex/Gemini); not seen in an app. Open: should "Send to Claude Code" toast for an HTTP-only agent; DELETE/eviction leaves a running call uninterrupted (owner decision) |
| IDE server 06.10 Send to Claude Code (2026-12-14) | 🔨 built locally, not pushed: `da6e53834b` (06.10a), `711d86e3a8` (R2), `01931ce730` (R3), `29259687cc` (06.10b menu rows + ⌥⌘K), `ca1e8b1c27` (06.10c messages, AI-off gate), `ec704821a7` (glyph-audit label). Reviews: Opus R1+R2 of 06.10a no MUST; T1 reviews of 06.10b no MUST, a11y SHOULDs fixed. UNVERIFIED: `at_mentioned` wire format against Claude Code 2.1.346 (owner probe first), every rendered check, the VoiceOver steps. Steps and texts: `project-docs/plan/06-ide-mcp-server.md` chunk 06.10 |
| IDE server non-UTF-8 paths (2026-12-14) | ✅ `f4464257b2`: `selection_changed`/getCurrentSelection refuse a non-UTF-8 path via `utf8_path`. 2 new tests (mention deleted after the guard passes; server stops during the path check), sabotage-proved. No end-to-end non-UTF-8 test: `FakeFs` panics on non-UTF-8 names (`fs.rs:1903`). PENDING owner: Claude Code probe results (`LINE_BASE`, `EMPTY_SELECTION`, filename refusal). Opus plan: refuse Cc/Cf, U+2028/2029, whitespace followed by `@`; recommend exempting ZWJ/ZWNJ; recommend building the refusal even if the probe shows no injection |
| Upstream sync beta.4 prep (2026-12-14, home) | 🟨 local scratch branch `sync/beta4-local` = HEAD + merge of `origin/sync/upstream-9c4be02` (1 conflict, `editor_tests.rs`, kept both). Gates: `cargo check -p zenith -p zed` ok; nextest `zenith_*` crates (32, minus `zenith_agent_review`) 2533 passed 1 skipped; `-p zed` 153 passed 1 skipped; clippy `-D warnings` on the 32 crates clean. NOT pushed; `develop` and the ui branches do not have it. `upstream/main` (`b30d01564e`, +48) NOT merged: upstream `2b464f8cac` moves GPUI to a separate repo (16 conflicts, incl. our about 160 lines in `gpui/src/{app,window}.rs` and `gpui_apple`). Decided 2026-12-24: no gpui patches. Sync log row written (`project-docs/plan/sync-log.md`) |
| Glyph audit (2026-12-14) | 🟨 `shadowed()` in `zenith_glyph_audit.rs` now skips chords (macOS draws no glyph for them); `zenith.json` has unbind blocks for Zenith-overridden keys (`cmd-shift-n`, `cmd-o`, `alt-cmd-o`, `cmd-shift-e` in Workspace; `cmd-shift-i` in Editor; `cmd-shift-r` in `Workspace && !Terminal`); KNOWN shrinks from 81 (7 chord rows + 10 unbound rows, `f7945a837b`). Remaining JetBrains-only rows (New File, zoom, docks, Split Right) cannot be unbound in `zenith.json` without breaking the macOS default keys. PENDING owner: `gpui_macos` glyph hook (`find` instead of `find_or_first` plus mode=full, optionally prefer-last). DMG render checks pending (CI run `49277188999` succeeded) |
| PHP inspections M1c / M3c (2026-12-15) | 🔨 M1c phpcs underline covers the whole token: `0b7841b115`, local, not pushed. M3c Alt+Enter "PHPCBF: fix the whole file": in progress (`phpcbf_action.rs` uncommitted), not built. Plan 21 |
| Settings sync (UI-56) | 🔨 56.1-56.4, 56.5a-1/2a/2b (+ fixes), 56.5b-1 session core (`961c5054dd`, pushed) and 56.5b-2 account (`7b2b7b7818`: one login rule, identity by user id, fingerprint 401 delete, sign_out; local, not pushed) built; 56.5c-1 onward, 56.6, 56.7 not built. Runtime not wired into the app until 56.5e (D13). Not seen in an app or against a real Keychain/GitHub. The 56.4 brief records the owner's decision: OAuth App "Expire user access tokens" OFF; not re-checked on github.com. Next: 56.5c-1 local IO (UI-56 §7; owner decisions D11-D22). Later work, pushed 2026-12-18 (head `47d1ea08d9`): 56.6e-4b exec confirm list view (`6874f5178f`) and 56.6e-4c full-value view (`2cab894c5d`, `60b420ba69`, `9c53831fcc`); not seen in the app. 56.6e-5a/b/c built 2026-12-18 and pushed (head `47d1ea08d9`): rollback runtime and model (`a8fa67a3a0`), rollback step with the accept bound to the copy shown (`9f19daf016`), kind checkboxes and Open gist (`47d1ea08d9`); not seen in the app (VoiceOver, 2x text, short window owed by the owner; bundle build on hold). 56.6e-5d Keep this Mac's copy built 2026-12-18, local, NOT pushed (head `c9dd29898c`): runtime `d90a1ea4f9`, UI `c9dd29898c` (Opus reviews, no MUST); not seen in the app (owner: VoiceOver, 2x text, short window, wrapped 4-button footer at 440 px, IDE-server consent modal footer after the `flex_wrap` change). Open items: UI-56 §7 56.6e-5 open. Next: e6a/e6b (UI-56 §7). Dialog option C built 2026-12-21..23, local: C1 `43950b0b87` (420 px frame, Off/signed-out/signed-in views, Signed out toast, Click copy), C2 `3c722478cf` (passphrase steps in the frame); code/choice/failed/Done steps still 440; not seen in the app |
| Mask font + islands border (2026-12-23) | ✅ masked fields draw centred dots app-wide; smaller dots `29e9f5841b`, SEEN IN THE APP by the owner 2026-12-24 (passphrase step, dark). `fd8b8de23a`: no line under the title bar in islands mode, NOT SEEN. ux-reviewer not run. Plan: `project-docs/plan/ui/feedback/2026-12-23-mask-font-plan.md` |
| Mockups, Claude Design (2026-12-24) | ✅ 102 boards on 15 pages: `project-docs/mockups/claude-design/` (canvas files) and `claude-design-v3/` (HTML sources, PNGs). Some boards are a proposed look, see the NOTES.md in `g12-as-built/` and `g13-full-screens/`. No light theme, Collaboration panel or gutter-menu board |
| Toolchain | Rust 1.98.1 (repo pin), Xcode 26.5 (work machine also 27.2; set `DEVELOPER_DIR`, see fork-findings), cmake 4.5. Machine facts: PHP 8.5, Composer 2.10, Node 22, phpcs + WPCS (phpcs pinned 3.13.6) in `~/.composer/vendor/bin`, Valet, fswatch; no Xdebug, no Intelephense licence |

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

Full list with shas: archive §4. Open items:

1. Owner: rebundle, check UI-09 §7 + VoiceOver steps, then everything marked NOT SEEN IN THE APP above. Build/bundle only when the owner asks (`cargo check -p zed` + zenith crate tests first; keep ≥ 30 GiB free).
2. Repo move leftovers (owner): tag ruleset on `zenith-v*`, Actions read-only default, rewrite two-repo prose in `.claude/agents/*`, delete 9 merged local branches, stale branches `fix/phpantom-bundle-review` and `origin/feat/bundle-phpantom-and-tools-prompt`, `docs-final` tag decision, sc-de-ai pass on docs (session rooted in `~/GithubRepos/zed`), bump `crates/zed/Cargo.toml` version if wanted. Never pull/push in the `~/GithubRepos/zenith` docs checkout (tracks code `main`).
3. Owner decisions open: 8.3 Trust sub-label wording; remote-home trust gap accessor; deferred feedback in `project-docs/plan/ui/feedback/2026-12-02*.md`; JetBrains settings import first slice (plan 31, welcome Customize page); UI-09 9.3b owner Qs; plan 06 / UI-54 owner Qs.
4. Queue `project-docs/plan/ui/feedback/2026-12-03.md`: terminal Nerd Font fallback, UI-13 13.1/13.2, light-theme pass 2, 13.6 remote server asset, "Update" label, ignore hanging upstream test, then UI-55 → UI-07b → UI-56. Home days: `.../2026-12-04-home-next-steps.md`.
5. BUILT 2026-12-13 (`47d3486fee`, pushed), NOT seen rendered: skip `force_width` for complex-script runs and split batches at the script change (2 hooks + appended block in `terminal_element.rs`; owner checks Bangla in the real app, see fork-findings 2026-12-13). Was: Bangla text in the terminal renders broken. `crates/terminal_view/src/terminal_element.rs:168` shapes runs with `force_width = Some(cell_width)` (`gpui` `line_layout.rs:737`). Plan A: skip `force_width` for runs with complex-script chars, place the run at its start cell. Needs a rendered check; ask whether the editor renders Bangla fine.
6. Plan 37: M4b/M2/M3, C4 Compare (owner held), #9 layout; plan 44 menu chunks, #17 R3-R5 left as is; plan 44 round 2 R1-R8 in plan/44.
7. lead-engineer re-checks agents' Zed API facts (8 items marked *verify*); verify plan 03 in Zed (checklist `zed-kit/README.md`), close its issue; plan 13 QA checklist + full workspace gate before 0.1 release.
8. Upstream sync weekly (`plan/sync-log.md`); UI-09 9.4 verify, 9.5 optional.
9. **Decided 2026-12-24: use upstream's gpui, no patches of ours; plan `project-docs/plan/ui/feedback/2026-12-24-upstream-merge-plan.md`.** Earlier note: Owner (2026-12-14): decide GPUI after upstream `2b464f8cac` (keep GPUI in-tree and merge selectively, or a separate gpui fork repo) before merging `upstream/main`; (`sync/beta4-local` was merged into `ui/00-design-tokens` and pushed 2026-12-15, branch deleted); the `gpui_macos` glyph hook is closed (no gpui patches); run the Claude Code probe (`LINE_BASE`, `EMPTY_SELECTION`, filename refusal), then build the `at_mentioned` path refusal; DMG render checks.

**Beta.5 list (owner, 2026-12-24):**

**On hold (owner, 2026-12-24): no beta.5 release until more work and features are in.** Building continues; the owner says when to release.

- Settings > General > Software Update: Automatic Updates and Beta Updates switches, in place of the dead "Auto Update" row. Built 2026-12-24, not seen in the app.
- Updater, rate limit (T1): the message says when to try again, and a blocked request gets its own words. Built 2026-12-24, not seen in the app. See UI-13, "Beta.5 follow-ups".
- Updater, fallback (T2, Opus plan first): when the GitHub API refuses, find the version through the public release page. See UI-13.
- What's New notice and page (owner, 2026-12-24), after the upstream merge: `project-docs/plan/ui/feedback/2026-12-24-whats-new-plan.md`.
- Mockup chunks, in the order of `project-docs/plan/ui/feedback/2026-12-24-mockup-gap-audit.md` §4, starting with S1.

## 5. Gotchas

- Commits must be conventional (`docs:`, `feat(x):`, `fix:`, `chore:`); a hook rejects others.
- Claude's auto-mode may block `git push` to a public repo unless you ask for it explicitly in chat.
- Supercharger blocks writes under `~/.config/` and creating `.claude/hooks/` from Claude; do those yourself.
- Project agents load only in sessions started inside `~/GithubRepos/zenith`. Start Claude there, or symlink `.claude/agents` and `.claude/hooks` into the fork.
- Admin on a personal-account repo can't be granted to collaborators; do admin tasks as `wp-sigmadevs` (`gh auth switch -u wp-sigmadevs`).
- 2026-11-29: both `smrafiz` and `wp-sigmadevs` are logged in with gh (active: `smrafiz`, push but no admin on `wp-sigmadevs/zenith`). Branch rename, default branch, rulesets and Actions settings need `gh auth switch -u wp-sigmadevs` (ask the owner first) or the web UI. A workflow added only on a non-default branch is not registered until a commit touching it lands on the default branch.
- Terminal prompt / Nerd glyph change ⇒ run `cargo nextest run -p zenith_ui bundled_` (macOS only; covers `bundled_nerd_font_has_the_prompt_glyphs`, `bundled_fallback_resolves_private_use_glyphs`, `bundled_fallback_face_follows_primary_weight` in `crates/zenith_ui/src/font_fallback_tests.rs`; run after any prompt/terminal glyph change) (details: fork-findings 2026-12-04).

## 5b. Resume prompt for Claude

```
cd ~/GithubProjects/zenith && claude   # work machine: ~/GithubRepos/zenith
> Read HANDOFF.md, CLAUDE.md and the one .claude/handoff-*.md (the current brief). Never build/bundle unless the owner says so in that message; ask about §4 step 0.
```

## 2026-12-12 status (home machine): Trust 9.2-9.3 built
- `ui/00-design-tokens`: 9.2 banner + status badge (`zenith_trust`), 9.3a Restricted badge/popover/Trusted chip, 9.3b `trusted_via`/`revoke` (`project`, appended block), Revoke-and-restart flow (`zenith_revoke_trust` in `security_modal.rs`, `zenith_title_bar/src/trusted_via.rs`), "Trusted via ~/X" chip + `RevokeTrustedVia` action. Pushed to `ebeda224c9`; Later commits are local, unpushed. All Opus code/security/a11y rounds ship with no open MUST. Upstream hook sites used: 6 (9 with 9.4b).
- NOT SEEN IN THE APP: everything from 9.2 on; installed `/Applications/Zenith.app` predates 9.2. Owner: rebundle, run UI-09 §7 and the VoiceOver steps in the 9.3a/9.3b sections.
- 9.4 built `3e015e3380`; 9.4b (task + debug run gate, upstream sites 7-9 = 9 total, `zenith_trust/src/run_gate.rs`) built, not seen in the app. Opus r1: no MUST; nextest 671, clippy, `cargo check -p zenith` exit 0. Owner 2026-12-12: (a) APPROVED and built: site 9 `debugger_ui/src/session/running.rs` `rerun_session`, 3-line hook + appended block, gates before the scenario `take()` (build-task scenarios only); a refusal keeps the scenario, so a rerun after re-trust rebuilds. (b) ACCEPTED, not built: no re-check after the PID picker/save step (not exploitable). See UI-09 §9.4b.
- Next: 9.4b commit + app check, 9.5 (optional upstream-diff shrink). Details: `UI-09-trust-restricted.md`; review lessons in `.claude/agent-memory/{gpui-ui-engineer,rust-core-engineer}/gpui-trust-*-facts.md`, `trust-revoke-facts.md`.
