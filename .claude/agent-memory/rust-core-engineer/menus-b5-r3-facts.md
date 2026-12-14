---
name: menus-b5-r3-facts
description: zenith_menus B5 R3 Window menu facts — real action names, unlinked zed:: names, sabotage script recipe
metadata:
  type: project
---

- Real names (verified in crates/workspace/src/{pane,workspace}.rs @ 5be8dc6d3f): `pane::` ActivateNextItem/ActivatePreviousItem/TogglePinTab/CloseActiveItem/CloseOtherItems/CloseAllItems/CloseCleanItems/ReopenClosedItem/JoinAll/Split{Left,Right,Up,Down}; `workspace::` ToggleZoom/ToggleEditorZoom/CloseActiveDock/ToggleAllDocks/ToggleLeftDock/ToggleRightDock/ToggleBottomDock/CloseWindow. `workspace::SplitUp` in upstream app_menus.rs is a glob re-export; the action name is `pane::SplitUp`.
- `zed::Minimize`/`zed::Zoom` live in crates/zed (binary): need `BINARY_ONLY` in crates/zenith/src/zenith.rs and exact entries in tests.rs `UNLINKED`.
- `ToggleZoom` = zoom active pane (fills window); `ToggleEditorZoom` = hide other splits, docks stay. Spec uses ToggleZoom for "Maximize Editor"; ToggleEditorZoom may fit better.
- Read/Bash output from this repo is sometimes shown with function bodies elided; `sed ... | cat -v` shows the real text.
- Sabotage script pattern: scratchpad sab.sh with cp .bak + trap restore + python replace(old,new,1) + `cargo nextest run -p zenith_menus --no-fail-fast`, cmp at the end.
