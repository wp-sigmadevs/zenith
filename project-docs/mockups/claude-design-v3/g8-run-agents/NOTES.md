# g8-run-agents notes

## 47-test-runner (plan 07)
Tests tool window after a PHPUnit run: tree with pass/fail/skip + durations, failed test detail (message, expected/actual diff, clickable stack frames, vendor frames dimmed), Rerun failed (focused), Failed-only filter, Sort, Stop (disabled), Coverage toggle (editor gutter marks on), run-config dropdown open. Strip: live running (TeamCity), no framework detected, report missing/parse error.
Assumed: shortcut ⇧⌘R for Rerun failed, ⌘. for Stop, ⌃⇧R for coverage run (plan only names ctrl-shift-r for run at cursor and cmd-r for rerun). "Coverage" is out of scope in plan 07 but listed in the request; ties to board 48.

## 48-profiler-coverage (plan 30)
A: cachegrind Item with flame graph (hover tooltip, selected bar), call tree, callers/callees, path-map note, hot-spot note. B (800 px window, deviates from 930): coverage gutter (covered solid, uncovered solid+tint, partial striped) and coverage summary table sorted by lines. Strip: profile parsing, truncated-file error, coverage empty.
Assumed: flame graph is "later" in the plan; "Run with profiler" button marked later; categories coloured AND labelled in a legend. Tokens added: flame-core/plugin/vendor/internal.

## 49-agent-worktrees (plan 22)
Plan 22 builds no panel (upstream Threads Sidebar + tasks.json recipes), so this is a Zenith view over upstream data: list with agent, branch, status (Running / Needs review / Done / Error / Setting up), +/- lines, row actions (terminal, review, delete), detail pane (Review changes, Squash into base recipe, setup hook log, activity). Strip: delete confirmation (archives to refs/archived-worktrees), empty, setup failed.
Assumed: Delete never merges or commits; "Needs review" = upstream "Waiting"; no elapsed time (plan: accepted gap).

## 50-accounts-and-mcp (plans 33, 06)
A: Accounts settings (signed in): profile, sync with per-file checkboxes and conflict rule, licence, plugin store, privacy/delete. B: IDE Server page: status, 127.0.0.1 port (0 = auto), masked token, lockfile, connected agents (Claude Code, Codex, Gemini CLI), per-tool Allow/Ask/Off permissions (run_task and terminal off by default), recent calls. Strip: signed out, browser hand-off waiting, server error (port in use).
Assumed (plan 33 is a brief only): licence tier "Free", 7-day offline grace, "newest wins", plugin store rows. Gemini CLI setup command not shown (syntax unverified); button copies it.

## 51-migration (plan 31)
Wizard dialog over dimmed window: step 2 Choose settings (large), plus Detect, Preview (diff, merge/new, backups), Report (imported/skipped/unsupported), and nothing found / permission denied. 
Assumed: target paths in the preview use `.zed/` as written in plan 31; rename if Zenith changes the folder. Secrets never imported.

Tokens added to ../tokens.css: shadow-window, scrim, on-primary, err-text, err-bg, ok-bg, warn-text, flame-core/plugin/vendor/internal.
Build: `python3 build.py` (lib.py + bNN.py generators) in this folder.
