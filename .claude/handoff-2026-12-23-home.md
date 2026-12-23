# Handoff: home session after mask font + title-bar border (2026-12-23)

Read first. It replaces the to-do part of `.claude/handoff-66274962-64b0-4926-a9b2-10a553875bb5.md`. The rules in that file and in `.claude/handoff-settings-sync-2026-12-17.md` still hold.

State: branch `ui/00-design-tokens`, HEAD `54ca53bfd2`, tree clean.
- Origin is at `76f17decff`. **One commit is NOT pushed:** `54ca53bfd2` (fix(zenith_ui): chrono `clock`). It needs the owner's "push".
- Tier T1 per chunk. Review rounds: M1 round 1/2 (no MUST). M2 round 1/2 (code and perf, no MUST). Border change: gates only, no review.

Plan: `project-docs/plan/ui/feedback/2026-12-23-mask-font-plan.md`. M1-M3 are done; M4 is pending. Its "As built" table lists the commits.

## Done today (all pushed, except the last row)
| Commit | What |
|---|---|
| `43950b0b87`, `3c722478cf`, `0175a132fd`, `e7a7e5fcb5` | UI-56 option C: C1, C2, fixes, D1 polish (Settings Sync dialog) |
| `bc8ee1dff3` | M1: "Zenith Mask" font `assets/fonts/zenith-mask/` and `script/zenith-mask-font`, with tests in `crates/zenith_ui/src/mask_font_tests.rs` |
| `5a3a7e9039` | editor tests compile again: `zenith_override` takes `&'static str` |
| `baa45bc3f7` | M2: one hook line in `crates/editor/src/element.rs` `request_layout` and an appended block; masked fields draw centred dots app-wide |
| `fd8b8de23a` | no line under the title bar in islands mode (`crates/workspace/src/workspace.rs:10426`, one line) |
| `5e651e082d`, `3e187f02b5`, `76f17decff` | agent memory notes and handoff; rustfmt of a toast test; M3 docs |
| `54ca53bfd2` (**unpushed**) | `zenith_ui` gets `chrono` with `clock`, so a bare `-p zenith_ui` builds |

Branches cleaned up: `sync/upstream-9c4be02` (local and origin) and `docs/ui-mockups` (origin) were deleted. Left: `main`, `develop`, `ui/00-design-tokens`, `docs-archive`.

## Gates (last runs, macOS, this machine)
- `cargo test -p zenith_ui -p zenith_settings_sync mask_font`: 5 passed, rc 0
- `cargo test -p editor zenith_mask`: 2 passed, rc 0. Sabotage check: with the hook removed, the test fails with `left: "Courier" right: "Zenith Mask"`.
- `cargo check -p zenith`: rc 0, after both the M2 and the border change
- `cargo check|test|clippy -p zenith_ui` (bare, after `54ca53bfd2`): rc 0, 88/88
- `cargo clippy -p editor --tests` and `cargo clippy -p workspace --tests` with `-D warnings`: rc 0
- `cargo fmt --check -p workspace`: **rc 1**. The cause is upstream code at `workspace.rs:10199` that was already unformatted; it is not from today's change.
- Full suite: NOT run since D1 (1501/1501 then).

Stuck on: none.

## Decided
- Centred dots come from a font swap (option C), because masked text is one byte per char (`block_map.rs:33`). Rejected: A, upstream `•` (40-80 lines across hot editor files); B, a zenith_ui overlay (dependency cycle); D, a baseline shift (no such API).
- Owner calls: dots in every masked field app-wide, and the large ● glyph.
- The title-bar line is removed only when `IslandsActive` (Zenith's default), so the upstream look stays when islands is off.
- The chrono fix lives in the fork crate `zenith_ui`, not in upstream `ui/Cargo.toml`.

## Home-session tasks, in order
1. **DMG.** Run `51320300342` builds `3e187f02b5`, which has all the code. Status at handoff: cancelled TWICE, "The job was not acquired by Runner of type hosted even after multiple attempts" (GitHub macOS capacity; nothing built). Check with `gh run view 51320300342 -R wp-sigmadevs/zenith`. If it was cancelled again, run `gh run rerun 51320300342 -R wp-sigmadevs/zenith`. Artifact: `Zenith-aarch64-dmg`.
2. **Owner installs it and takes screenshots.** The dialog closes when focus leaves Zenith, so the owner takes them. Shots needed:
   - the passphrase field with dots: centred? size OK? caret right after the last dot?
   - the title bar with no line under it
   - Settings Sync: light theme, the Off view, the passphrase step, a 368 px width and a short window
   - Never sign out or set up again on the owner's real install.
3. **ux-reviewer (Opus) on the screenshots.** Likely follow-ups:
   - dot too big: add a scale step to `script/zenith-mask-font`, rebuild the font, then rerun the `mask_font` tests
   - short window: scroll the focused control into view (`surface.rs` body scroll has no `track_scroll`)
4. **Push `54ca53bfd2`** on the owner's word. Fix the fork-findings line that says a bare `-p zenith_ui` fails, and the stale 2026-12-18 banner in HANDOFF §2.
5. **Beta.4.** Run the full suite unpiped and check rc, then open a PR into `develop` (`gh pr create -R wp-sigmadevs/zenith`) on the owner's word. The PR body holds the commit list, the gate results with rc, and the Issues list. The owner merges.

After beta.4, in this order (owner agreed 2026-12-23):
1. `text_for_range` (input.rs:2793-2813) hands real masked text to the macOS IME, Dictation and Look Up. Security, T2: Opus plan, build, Opus review.
2. dev_container/ssh exec-confirm items from the earlier handoff. Security, T2.
3. gist-choice, failed and Done steps move to the 420 px frame (still AlertDialog 440). UI chunk, then screenshots and ux-reviewer.
4. macOS Reduce Motion is not honoured; only the Zenith setting counts (`zed.rs:2116`). Small a11y fix.
5. `workspace.rs:10199` rustfmt, in its own chore commit.
6. Re-check the plan 02 line numbers at the next upstream sync.
7. Then read `project-docs/plan/README.md` and pick the next plan item with the owner.

Next: check the DMG run. Done when `gh run view 51320300342 -R wp-sigmadevs/zenith --json conclusion -q .conclusion` prints `success`.

## Issues
- BROKEN (pre-existing): `cargo fmt --check -p workspace` fails on `workspace.rs:10199`. Fix: not done.
- RISK: the dot is 1536 units tall, against an x-height of 1118; it may look heavy. Fix: judge it in the screenshot.
- RISK: the font is unhinted; it may look soft at small sizes. Not checked by eye.
- RISK: an empty masked field's placeholder also draws in the mask font. Letters are fine; other scripts fall back to the system font.
- RISK: the plan 02 rows for `element.rs:8745` and `workspace.rs:10426` give current line numbers, not the table's base commit. Re-check them after an upstream sync.
- RISK: disk was 35.7 GiB free at handoff, near the 30 GiB floor. Fix: prune old `target/debug/build` hash dirs, keeping the 4 newest per package, and only when no cargo process is running (see memory `zenith-build-env.md`).
- NOT DONE: M4 (DMG, screenshots, ux-reviewer); push of `54ca53bfd2`; full suite; beta.4 PR.
- UNKNOWN: how the dots and the border look on screen; whether the DMG run will get a runner.

Per-machine (work Mac, which may differ at home):
- fontTools venv at `/private/tmp/claude-501/s/368208804878/scratchpad/ftvenv`. It is temporary, so recreate it with `python3 -m venv … && pip install fonttools` if the script must be rerun.
- Build env: `export CARGO_INCREMENTAL=0; unset DEVELOPER_DIR`.
- Window screenshots: `screencapture -l <windowid>`; window-id Swift script at `/private/tmp/claude-501/s/368208804878/scratchpad/winid.swift` (temporary).
- The home machine needs `git pull` on `ui/00-design-tokens` first, and ≥ 30 GiB free before any cargo run.
