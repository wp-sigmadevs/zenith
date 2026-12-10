---
name: gpui-terminal-agent-tab-facts
description: Verified terminal_view tab hook / test facts for the agent tab (zenith_agent_tab C2, 2026-12-08, fork HEAD 78d38901e9)
metadata:
  type: project
---

- `Terminal::breadcrumb_text` is pub (terminal.rs:1636); `foreground_process_command_name()` pub returns only the normalised name, NO argv (ProcessInfo is pub(crate)), so `AgentKind::detect(name, &[])` cannot see the npm `claude-code/cli.js` case (name "cli" => Unknown => "agent"). `Terminal::task()` pub; `working_directory()` pub (None when remote).
- `TerminalView` re-emits the terminal title event as `ItemEvent::UpdateBreadcrumbs`; `cx.subscribe_self::<ItemEvent>` on the view survives `set_terminal` swaps. `Event::Wakeup` already emits `ItemEvent::UpdateTab` per output batch upstream; `set_custom_title` emits UpdateTab too (count after setup in tests).
- Tests: `crate::tests::init_test` (pub inside private `mod tests`) is reachable from a sibling child module. Real shell and `create_terminal_task(SpawnInTerminal{command: Some("true")})` work in tests. Terminal fields are private to the terminal crate, so tests set `breadcrumb_text` and `cx.emit(terminal::Event::BreadcrumbsChanged)`; a foreground command needs a `#[cfg(test)] Global` seam.
- Drawing `Item::tab_content` outside a view panics (`current_view` unwrap): render it inside a `Probe` view via `cx.add_window_view` + `run_until_parked`, and assert a flag set in render.
- `zenith_ui::Badge` has no icon: the Running tag is hand-built (`tokens::PRIMARY`/`ON_PRIMARY`, `Role::Status` + `aria_label`, `ZTooltip::text`). `Color::Custom(Hsla)` and `tokens::agent_for(theme)` exist. `cargo fmt -p terminal_view` works (unlike zenith_look).
