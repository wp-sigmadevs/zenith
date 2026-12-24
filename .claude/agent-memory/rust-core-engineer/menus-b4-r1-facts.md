---
name: menus-b4-r1-facts
description: zenith_menus B4 R1 View > Tool Windows facts — what built, sabotage limits, name checks
metadata:
  type: project
---

- `view()` in bar_items.rs (after git()); `AI_ONLY=[COMMIT_MESSAGE, AGENT_PANEL]` filters in `build`. `agent::ToggleFocus` is the real name of `assistant::ToggleFocus` (deprecated alias in zed_actions).
- The View extras entry and the minimap/sticky entry both target "View"; `arrange` front-loads each, so Minimap/Sticky lead Tool Windows until R2.
- Sabotage: `"terminal_panel" => cfg!(feature="terminal_agent_tabs")` in `crates/zenith/src/zenith.rs linked()` cannot be sabotaged with default features (feature on = same as `_ => true`).
- Sabotage UNLINKED entries inside the `const UNLINKED` block only (zenith_todo:: also in UNLINKED_TOOLS).
- Tests under `cargo nextest run -p zenith_menus` are fast (~1s) once built; a full rebuild was not needed (target warm).
