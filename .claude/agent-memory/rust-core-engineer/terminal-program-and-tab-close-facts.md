---
name: terminal-program-and-tab-close-facts
description: How to tell a busy terminal from an idle shell, where the tab close hook sits, and what the reopen list keeps
metadata:
  type: project
---

- `Terminal::running_program(is_shell)` is the question to ask before closing: `None` for an idle shell, in a remote project, after the shell ended and for a display-only terminal. `foreground_program()` is only a name; the quit guard still uses it (chunk 4 of the close and reopen plan).
- A subshell `(a; b)` is a fork with the shell's own arguments. Only "forked and never ran exec" tells it apart: `PROC_FLAG_EXEC` (0x4000) in `pbi_flags` on macOS, `PF_FORKNOEXEC` (0x40) in `/proc/<pid>/stat` on Linux. The Linux side has never been run.
- A program can end between reading its pid and reading the process: `zenith_front_argv` reads twice and returns an empty list for "cannot be told". Empty means busy without a name, not idle.
- Tab close question: `workspace::ZenithTabCloseGuard`, called in `Pane::close_items`. `SaveIntent::Skip` never asks. Windows, quit and projects use the older `ZenithCloseGuard`.
- Reopen list (`zenith_reopen.rs`): memory only, 20 tabs, 1000 rows or 512 KiB each. It hears `pane::Event::RemovedItem` with `App::subscribe`, because the handler reads the pane that sent the event.
- Open on 2026-12-29: a local shell closed in a remote project reopens as a server shell. "The project is remote" and "this terminal is remote" are two questions; check both.

**Why:** the reviews of 2026-12-29 found the subshell shown as idle and the local/remote mix-up; tests with simple commands were green.
**How to apply:** read before touching close, quit or restore of terminals. Plan: `project-docs/plan/ui/feedback/2026-12-29-terminal-close-reopen-plan.md`.
