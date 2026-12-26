# g5-panels notes (boards 32-36)

Generator: `lib.py` (shared chrome) + `b32.py`..`b36.py`; rerun `python3 bNN.py` to rebuild HTML and PNG.

## 32 Problems and inspections (plan 21)
Bottom-dock Problems, scope "Since branch", baseline banner, grouped by file then severity, quick-fix and suppress menu on a fixable row. States: scope and analyzer menus, running with per-analyzer progress, empty, PHPStan failure, untrusted-project fallback.
Assumptions: Group by default is File; text filter field, "Preview changes" item and the retry-with-memory-limit action are inferred from the plan's quick-fix preview (plan 09) and PHPStan flags. No keybinding for the toggle (plan says none). Project is larkspur-shop (WordPress plugin).

## 33 TODO (plan 27)
Bottom-dock TODO grouped by file, pattern switches with counts, Author and Age filters (git blame), commit warning banner, editor highlight per pattern. States: filter menus, empty by filters, first-scan progress, Commit panel warning.
Assumptions: author names are invented; age menu values (7, 30, 90 days, 1 year) are assumed; the plan marks filters and commit warning as "later", the banner placement (panel and Commit panel) is a design proposal. Stale = older than 90 days is an assumption.

## 34 Scratches (plans 04, 39)
Scratches node in the project tree grouped by language, context menu, runnable scratch with Run output (project cwd). States: New Scratch language picker (dimmed backdrop), inline rename, trash confirm, running, failed, empty node, no runner.
Assumptions: trash confirmation dialog and "stays in Trash" wording; node count badge; "Reveal in Finder" and Rename have no shortcut shown (none specified).

## 35 Local History (plan 05)
Center item for one file: revision list (labels, size delta, source icon, external marker), side-by-side diff against current, Revert and Copy content, retention footer. States: reverted with Undo toast and "Before revert" revision, Recover Deleted Files picker, empty history, not-recorded file (wp-config.php), source legend.
Assumptions: Revert Hunk (milestone 2) is not drawn; the All/Labeled/External segmented filter is inferred; Undo is shown as the editor's undo (one undoable edit, per plan C4).

## 36 Terminal (plans 38, 43)
Bottom-dock Terminal: session tabs, split (2 panes), prompt with directory, git branch (changed and ahead as text) and PHP version segments, profile menu with AI sessions, AI session tab. States: AI session waiting for approval, Agents status menu (waiting, running, done, error), tab states, exited process.
Assumptions: plan 43 is ON HOLD and plan 38 not started, so this is a target design. Prompt segments need a Nerd Font or the shipped glyph fallback (drawn with SVG icons here). "Guards on" and "IDE linked" chips are proposals from plan 43 decisions 3, 4 and M1. No split or new-terminal shortcut shown (upstream default is not confirmed).

## 36b Restored terminal text (plan 38; approved 2026-12-26)
What a terminal tab shows after a restart: old text, "Restored" line, new shell; a tab whose shell is starting; a tab with nothing saved; the two rows in Settings, Terminal.

## 36c Resume session (plan 38; approved 2026-12-26)
A bar at the bottom of a terminal tab where Claude Code was running at the last quit: resume that session, choose one when it is not known, the tab after resuming, a narrow split.

## Tokens added to ../tokens.css (block "g5-panels")
--g5-syn-comment, --g5-lang-php/js/sh/http/ts (scratch language marks), --g5-tl-red/yellow/green (window lights), --g5-term-bg (terminal surface), --g5-on-primary (text on --primary, 4.3:1 vs 3.3:1 for --text). Reused from g6/g4: --syn-*, --diff-*, --scrim, --shadow-pop, --g4-warn-text, --g4-hl-line.

## Accessibility note
--text-3 (#8c8f96) is 4.27:1 on --bg-window, under 4.5:1; these boards use --text-2 for all functional secondary text. Consider lightening --text-3.
