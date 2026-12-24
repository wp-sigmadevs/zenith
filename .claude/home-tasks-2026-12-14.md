# Home session task list — Zenith — written 2026-12-14, refreshed 2026-12-15

Start: `git pull origin ui/00-design-tokens` (origin head `76a65367bb` on 2026-12-15). Read `.claude/handoff-ae9f32b2-58ae-4890-a838-30c6e73dcd3a.md` first. Rules: push only on the owner's word; Sonnet builds, Opus reviews T2, never Fable; gates unpiped + rc; sabotage every new test; `df -h ~` >= 30 GiB before cargo; env `export CARGO_INCREMENTAL=0 DEVELOPER_DIR=<Xcode path on that machine>`.

## 0. Owner steps (only the owner can do them; do first)
1. Pull the DMG from CI run `49277188999` (`gh -R wp-sigmadevs/zenith run list --workflow build-mac-dmg.yml --limit 1`; re-trigger with `gh -R wp-sigmadevs/zenith workflow run build-mac-dmg.yml --ref ui/00-design-tokens` if "job was not acquired").
2. Claude Code probe: `mkdir -p ~/zprobe`, `python3 <scratchpad>/ide_probe.py ~/zprobe` (the script and README live in the old machine's scratchpad; if gone, ask the session to rewrite it), in another terminal `cd ~/zprobe && claude`, `/ide`, pick "Probe". Record: line base (`#L9-14` or `#L8-13`), single line, file-only mention, file outside workspace, reversed selection, mid-turn, filename `a @/tmp/canary.txt`.
3. DMG check: Bangla `printf 'আমার\e[31m.\e[0mtxt\n'` (red dot over last letter = overlap confirmed); Open Recent (open a project, quit, relaunch, click an entry; AI off + dirty buffer expects a save prompt); menu bar, Run labels, F3 bookmarks, ctrl-shift Run keys; Search Everywhere / Recent Files / Find in Files; Send to Claude Code + the six VoiceOver steps in `project-docs/plan/06-ide-mcp-server.md` chunk 06.10; the 12 VoiceOver steps in UI-07b.

## 1. After the probe (T2 for input parsing; Opus plan first)
- Set `LINE_BASE` and `EMPTY_SELECTION` in `crates/zenith_ide_server/src/mention.rs` from the probe; update tests and the plan 06 §0.1 row (remove UNVERIFIED).
- Filename refusal if the probe shows an injected second attachment: refuse Cc/Cf chars, U+2028/2029, whitespace followed by `@` (`mention.rs` `utf8_path` area).

## 2. Small, no owner input (T1)
- `selection_changed` sends `filePath` lossily (`selection.rs:130`): reuse `utf8_path`.
- Tests for the `picked.deleted` post-guard branch (`mention.rs:98`) and the `MENTION_OFF` re-check (`server.rs`).
- Optional: have `broadcast` return a delivered count so "Sent" is not shown for a dropped note.
- Copy `ide_probe.py` and its README into the repo if the owner wants it kept.

## 3. Owner decisions needed
- 81 glyph mismatches (`crates/zed/src/zed/zenith_glyph_audit.rs` `KNOWN`): per row relabel / rebind / drop; or one-line `gpui_macos` hook.
- Per-project `disable_ai` for the menus and `send_mention` (today global only).
- Code menu row greying on Linux/Windows remote workspaces (needs an upstream `zed_actions` marker, upstream-file touch).

## 4. beta.4 merge (T2 sync; `project-docs/plan/13-maintenance.md`)
- `sync/upstream-9c4be02` + 33 newer upstream commits. Re-check upstream hooks: `terminal_element.rs` (6 upstream lines vs budget 5), `zed.rs` (+3 test lines and the `has_view_item` test edits), `zenith.json` keymap, `full_upstream()` fixture vs `crates/zed/src/zed/app_menus.rs`.
- Gates: full `-p zed` nextest (one load-sensitive timeout test is known), `-p zenith_menus`, `-p zenith_ide_server`, `cargo check -p zenith`, glyph audit.

## 5. After the merge + DMG check
- Bangla R1–R3 (per-cluster placement in `terminal_view/src/terminal_element/zenith.rs`: R1 split T2, R2 fit shrink min 0.7, R3 one-cell cursor); plan in `project-docs/docs/guides/fork-findings.md` and `project-docs/plan/16-upstream-and-extensions.md`.
- Click-to-move cursor in the terminal prompt (own plan, setting to disable) and double-click word selection check.
- Gemini/Codex/agy IDE protocols (not researched).

## 6. Housekeeping
- Local branch `worktree-agent-a8caac8c51a6ef136` (3 commits not patch-equivalent): compare diffs, delete only on the owner's word.
- `.claude/agent-memory` files: committed on the owner's word 2026-12-15 (`76a65367bb`); otherwise leave them out.
- Update `project-docs/HANDOFF.md` §2 and `project-docs/plan/ui/README.md` status counts after each built chunk.

## 7. Settings sync (UI-56), state 2026-12-15
- Built and pushed: 56.5a, 56.5b-1 (session core), 56.5b-2 (account identity by user id, sign-out). `cargo nextest run -p zenith_settings_sync` 384/384. Nothing has run in the app, a real Keychain or GitHub.
- Next: 56.5c-1 local IO (Opus plan first; paste its rows into `project-docs/plan/ui/UI-56-settings-sync.md` §7), then 56.5c-2, 56.5d, 56.5e (wire into `zenith::init`), 56.5f; 56.6 UI, 56.7 extensions.
- Parked: `sign_out_failed` is memory only; `StateError::Fs` on sign-out not retryable; gist owner check by login not id; 56.6 sign-in must go through the task slot.
- phpcs: chunk D needs the owner's C0 result (delete line 30 of `~/.config/zenith/settings.json`, test `"zenith": {"inspections": {"phpcs": false}}`); chunk A (per-folder switch) open.
- Read `.claude/handoff-ae9f32b2-58ae-4890-a838-30c6e73dcd3a.md` for rules and measurements.
