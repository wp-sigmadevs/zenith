---
name: terminal-program-and-tab-close-facts
description: How to tell a busy terminal from an idle shell, where the tab close hook sits, and what the reopen list keeps
metadata:
  type: project
---

- `Terminal::running_program(is_shell)` is the question to ask before closing: `None` for an idle shell, in a remote project, after the shell ended and for a display-only terminal. `foreground_program()` is only a name.
- A subshell `(a; b)` is a fork with the shell's own arguments. Only "forked and never ran exec" tells it apart: `PROC_FLAG_EXEC` (0x4000) in `pbi_flags` on macOS, `PF_FORKNOEXEC` (0x40) in `/proc/<pid>/stat` on Linux. The Linux side has never been run.
- A program can end between reading its pid and reading the process: `zenith_front_argv` reads twice and returns an empty list for "cannot be told". Empty means busy without a name, not idle.
- Tab close question: `workspace::ZenithTabCloseGuard`, called in `Pane::close_items`. `SaveIntent::Skip` never asks. Windows, quit and projects use the older `ZenithCloseGuard`; since 2026-12-30 it asks `close_guard::busy_program` too, so both questions share one rule.
- Reopen list (`zenith_reopen.rs`): memory only, 20 tabs, 1000 rows or 512 KiB each. It hears `pane::Event::RemovedItem` with `App::subscribe`, because the handler reads the pane that sent the event.
- At quit, first ask what the program is, then read the tab title. A title can belong to something else (`ssh` keeps the title of an agent on the other computer), so an idle title must not silence a program that is no agent.
- Recognise Claude by its npm package (`@anthropic-ai/claude-code`), never by a folder called `claude-code`: a project can have that name. npm renames its own process, so npx shows as `npm exec @anthropic-ai/claude-code` in ONE argument; not handled yet on 2026-12-30.
- `TestForeground` makes the name from the text after the last `/` and the arguments from the whole text. For rules about arguments, test `AgentKind::detect` directly.
- A local shell closed in a remote project is not remembered for reopening. "The project is remote" and "this terminal is remote" are two questions; check both.

**Why:** the reviews of 2026-12-29 found the subshell shown as idle and the local/remote mix-up; tests with simple commands were green. The review of 2026-12-30 found quit silent for a server started from a folder called `claude-code`.
**How to apply:** read before touching close, quit or restore of terminals. Plan: `project-docs/plan/ui/feedback/2026-12-29-terminal-close-reopen-plan.md`.
