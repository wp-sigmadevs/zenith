# 38 — Terminal Parity

Status: 🔨 Restore, old text, Resume Session, and closing and reopening tabs are built; the config part and the upstream PR are not started. Facts of the config part verified against fork @ b4130a774e.

## Goal

Close the JetBrains terminal gap with config first, upstream PR for what config cannot do.

## What exists

- 24-bit colour via alacritty.
- ANSI palette comes from the theme (`theme/src/styles/colors.rs:277`).
- Font settings: `settings_content/src/terminal.rs:125`.
- No OSC 133 anywhere: `TerminalBackendEvent` (`terminal.rs:725-739`) has no prompt event, and alacritty checkout `4c12966` lacks "133".

## Plan (config only)

- Audit Driftwood `terminal.ansi.*`.
- Add a Symbols Nerd Font asset (assets auto-load: `assets/src/assets.rs:49-62`). Check licence and size first. Put the font fallback in `zenith_look`, not `default.json`.
- Autosuggestions come from user shell plugins: zsh-autosuggestions, fzf, atuin; fish has it natively.
- OSC 133 shell scripts ship in `zed-kit`.
- Agent CLIs (Claude Code, Gemini CLI, Codex) run via Zed ACP agents + tasks + plan 06 + plan 22 M4.

## Restore (built 2026-12-07: chunks A and B)

Zed restores every saved terminal at launch, so every shell starts at once even with the panel closed; that makes startup laggy. Setting `zenith.terminal.restore` (code default `when_opened` since 2026-12-08; it was `off` from 2026-12-07 to 2026-12-08):

| Value | Behaviour |
|---|---|
| `off` | The saved layout is not read; editor-area terminals fail to deserialize and are dropped (one error log line each). Saved terminals are not restored. An open terminal panel still starts ONE fresh shell at launch (`finish_restoration` / `set_active` -> `add_terminal_shell`, as upstream); a closed panel starts none. |
| `when_opened` (default) | Tabs and splits come back at once as display-only placeholders showing one dim line ("Restored · shell starts when you open this tab · <folder>"). Since 2026-12-25 the tab each pane shows starts its shell at launch, also in a closed panel (`start_visible_tabs`), so it is ready when the panel opens (not in a project with an untrusted folder: there every tab waits); the first focus of any other tab starts its shell in the saved folder (`create_terminal_shell` then `TerminalView::set_terminal`, the task-rerun pattern); a failed spawn writes the error into the tab. An unopened tab saves its folder and title under its new item id, so it keeps them across the next restart. |
| `at_startup` | Zed's behaviour. |

Code: `crates/terminal_view/src/zenith_restore.rs` (logic and tests), hooks in the plan 02 table. Unset means `when_opened`, except under `cfg(test)` or the `test-support` feature, where it means `at_startup` so Zed's restore tests run unchanged (`mode_or`). Known limits: after a failed spawn, focusing the tab again never retries (close and reopen the tab); with `when_opened` the active editor-area terminal still starts at launch because it is focused (so does the active panel tab when the panel is open). Not built: chunk C. Rendered result unchecked until the owner runs the table in the handoff.

### Old text (2026-12-26, mockup `g5-panels/36b-restored-terminal-text`)

`zenith.terminal.restore_text` (default true): each tab shows its last 1,000 rows, a "Restored · date" line, then the new shell. "Restored" lines of earlier restarts are dropped. Commands never run again.

- **Files:** `<data dir>/terminal_text/<workspace>-<item id>.txt`, folder 0700, files 0600. Read back through `clean_saved_text`: only text, line breaks and colours reach the terminal.
- **Saved:** 5 s after a change, when the window closes, at quit. Not saved: a shell that got no command since it started (its old file stays, so restarts without work add nothing), tasks, agent panel terminals, the prompt line at the end, a full-screen program (the text from before it stays).
- **Deleted:** closing or clearing the tab; "Clear saved terminal text" (all projects; tabs open at that moment stay out until they are cleared); turning the setting or `restore` off; files older than 30 days, at launch.
- **How:** `Terminal::put_text_above` rewrites the new shell's few rows below the old text, so Zed's way of starting shells is unchanged.
- **Known limits:** clearing while a full-screen program is open leaves the text under it, which is saved again after the program ends; a prompt of several lines leaves its first lines in the text; a Python environment that is activated at start clears the screen, and the old text with it; a command run by the shell's own key binding, without Enter, is not noticed.

Code: `crates/terminal/src/zenith_saved_text.rs`, `crates/terminal_view/src/{zenith_restore_text,zenith_restored_line}.rs`.

### Resume session (2026-12-26, mockup `g5-panels/36c-resume-session`)

A tab where Claude Code was in front at the last quit offers to continue that session. Nothing resumes by itself, and options from last time are not repeated. Follows `restore_text`.

- **Button:** "Resume Session" runs `claude --resume <id>` in the tab; without an id, "Choose Session…" runs `claude --resume`, which shows Claude Code's list. Commands: `zenith_terminal::ResumeSession`, `DismissSession`.
- **The id** comes from `<Claude config>/sessions/<pid>.json` of the process in front. That file is not documented; if it is missing or different, the id is unknown. Only a UUID gets into the command. No offer when nothing was asked in the session, because Claude Code cannot resume it: the record has no `promptedAt` and there is no `<Claude config>/projects/*/<id>.jsonl` (seen with 2.1.358; both must be missing).
- **Saved** as `<workspace>-<item id>.session` next to the old text, with the same rules and permissions. Deleted when the offer is answered: resumed, dismissed, or another command run in the tab.
- **Known limits:** text that was typed and then erased counts as a command; Codex and Gemini are not covered; the buttons cannot be reached with Tab, which goes to the shell: use the commands.

Code: `crates/terminal_view/src/zenith_resume.rs`, `TypedLine` in `crates/terminal/src/zenith_saved_text.rs`.

## Closing and reopening tabs (2026-12-29 and 2026-12-30, not seen in the app)

Plan and test table: `ui/feedback/2026-12-29-terminal-close-reopen-plan.md`. Setting for both questions: `zenith.terminal.confirm_quit_with_running` (default true).

- **Closing a tab** asks once per request when a program or a task runs in it ("npm is still running. Close and stop it?"; Enter = Cancel). An idle Claude or Codex asks too, because closing ends the session.
- **Quit, restart, closing a window or project** use the same check (`busy_program`), with their own question (Enter = Quit). Difference: an agent asks only while it works.
- **Never ask:** an idle shell, `tmux screen less more man top htop`, a shell in a remote project.
- **cmd-shift-t in a terminal** reopens the last closed terminal: same pane, name, folder and old text, with a new shell. Kept in memory only, until quit: 20 tabs in the whole app at most, 1,000 rows and 512 KiB each. In the editor the key still reopens files.
- **Known limits:** background and suspended jobs are not seen; terminals of the agent panel are not covered by the quit question; after the only terminal closes, the focus is in the editor, so the next cmd-shift-t reopens a file.

Code: `crates/terminal_view/src/zenith_agent_tab/{close_guard,quit_guard}.rs`, `crates/terminal_view/src/zenith_reopen.rs`, `Terminal::running_program` in `crates/terminal/src/zenith_saved_text.rs`.

## Upstream PR (human-owned, uncertain)

Command blocks and jump-to-prompt: alacritty `osc_dispatch` → `TerminalBackendEvent::PromptMark` → `ScrollToPrevPrompt` / `ScrollToNextPrompt`. Listed in plan 16 A2.

## Not building

Terminal completion menu; command-block copy-output.

## Owner decisions pending

- OSC 133: upstream-only, or a fork patch?
- Autosuggest from shell plugins only?

## Effort

Config part: days. PR part: not estimated.
