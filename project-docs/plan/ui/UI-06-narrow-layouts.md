# UI-06: Narrow window layouts

| | |
|---|---|
| Boards | orig `claude-design/Narrow.dc.html` (900 px and 500 px); v3 `g9-system/55-narrow.html` (+ `.png`) |
| Feature plan | project-docs/plan/34-claude-design.md (Narrow board, Live check), plan 14 |
| Depends on | UI-02 chunk 2.2 (`middle(project, window, cx)` and `CENTRED_SEARCH_MIN_WIDTH`), UI-03 chunk 3.1 (`RAIL_WIDTH` 40), UI-01 chunk 1.x (`surface::dialog_width`, used by every dialog plan). |
| Tier | T1 (a viewport breakpoint, no input parsing) |
| Size | M, 3 chunks (+1 gated), about 7 builder-hours |
| Upstream lines | 1 changed in `crates/workspace/src/workspace.rs` (`:9151`) + a block appended at the end of it; `crates/title_bar/src/title_bar.rs`: the project-name child wrapped in `.when(..)` (`:358-364`, 1 line became 7 after rustfmt) and 1 changed call (`:383`, `middle(.., window, cx)`) |
| Crates | `workspace` (appended block), `zenith_title_bar`, `assets/keymaps/zenith.json` |

Fork @ `e18075c028`, branch `develop`. Paths relative to `/Users/radiustheme/GithubRepos/zed`.

## 1. Target (what the board shows)

Board 55, three widths:
- **1568 px (normal)**: docks sit beside the editor (UI-03).
- **900 px**: an open side tool window (TODO in the board) **floats over the editor**: 300 px wide (`--w-panel`), full height between title bar and status bar, `--shadow-float`, the editor stays full width under it. Caption: "⇧⎋ hides it". Title bar keeps the search box, but in the row (no room to centre it).
- **500 px**: the tool window **fills the width minus the rail**. Title bar shows icons only: mark, project badge, chevron, branch icon, search icon (no box), ▶, 🐞, the agent chip as its count badge only, ⚙. Status bar shortens (fewer items).
- **Dialogs**: 560 px at 900; window width − 32 at 500 (board: "dialogs shrink to fit").

Decoration only: the three frames side by side and their captions.

## 2. Today (verified in code)

| Element | Status | Where | Gap |
|---|---|---|---|
| Minimum window 360 × 240 | BUILT | `crates/zed/src/zed.rs:412` `window_min_size` | |
| Side dock at narrow widths | DIFFERS | `workspace.rs:9130-9142` the fixed-width dock shrinks (`flex_shrink = 1`) and squeezes the editor; Live check: "UNVERIFIED (no narrow-window test run yet)" | Board: floats over the editor below 900 px. Chunk 6.1. |
| ⇧⎋ hides the active tool window | MISSING | `workspace::CloseActiveDock` exists (`workspace.rs:422`, handler `:8633`, `close_active_dock` `:4817`), bound only to `ctrl-alt-w` (`default-macos.json:783`); `shift-escape` is `workspace::ToggleZoom` (`default-macos.json:30`) | Chunk 6.2 (owner Q1). |
| Search box in the row below 1100 px | PLANNED | UI-02 chunk 2.2 | |
| Icon-only title bar under 700 px (search icon, no run label, chip count only) | MISSING | `crates/zenith_title_bar/src/zenith_title_bar.rs` `middle`, `run.rs:505 run_controls`, `zenith_title_bar.rs:255 agent_chip` | Chunk 6.3. |
| Project name hidden under 700 px | MISSING, upstream | `crates/title_bar/src/title_bar.rs:358` `render_project_name` | Gated chunk 6.4 (1 upstream line). Branch as icon only: OUT (would need changes inside upstream `render_worktree_and_branch`). |
| Dialog width | PLANNED | UI-01 `surface::dialog_width` (560, or viewport − 32) | Each dialog plan uses `DialogFrame`. Nothing here. |
| Status bar shortening | BUILT (upstream) | status bar groups `overflow_x_hidden` (`status_bar.rs:214`) clip items | Board drops whole items; clipping is accepted (§10 Q3). |

## 3. Decisions

- **D1. Floating dock is a wrapper around the dock's own container.** `render_dock` keeps building the container; its last line hands it to an appended `zenith_float_dock(position, container, self.dock_at_position(position), window, cx)` (`workspace.rs:9151`). Only while the dock is open with a visible panel (a closed dock keeps its container, so no invisible strip covers the editor), and under the breakpoint (viewport < 900 px, `IslandsActive`, Left or Right) it returns `div().id(..).absolute().top_0().bottom_0().left_0()` (or `right_0()`) with the container inside `gpui::deferred(..)` so it paints over the editor, plus `occlude()` and a float shadow; a flexible panel with no width floats at 300 px. A press outside closes it, except on the dock's own rail strip or while a `menu`/`Picker` opened from the panel owns focus (`zenith_float_closes_on_press`, `zenith_popup_owns_focus`). Otherwise it returns the container unchanged. Rejected: a separate overlay layer in `Workspace::render` (many upstream lines in the 4 `BottomDockLayout` branches, `workspace.rs:10349-10581`).
- **D2. Width under 600 px = viewport − 2 × `RAIL_WIDTH`** (the board's "fills the width minus the rail"; both rails stay).
- **D3. Breakpoints are constants in one place**: `zenith_ui::tokens` has no breakpoints, so `workspace` keeps `ZENITH_FLOAT_DOCK_BELOW = px(900.)`, `ZENITH_FILL_DOCK_BELOW = px(600.)` in its appended block, and `zenith_title_bar` keeps `COMPACT_TITLE_BELOW = px(700.)` next to UI-02's `CENTRED_SEARCH_MIN_WIDTH`. shortcut: fixed breakpoints, not measured content; upgrade if users report overlap at other widths.
- **D4. ⇧⎋ = `workspace::CloseActiveDock` inside the `Dock` key context only** (`dock.rs:1233` adds "Dock"), in `assets/keymaps/zenith.json`. The editor keeps upstream ⇧⎋ (ToggleZoom). This is PhpStorm's "Hide Active Tool Window" and works at every width.
- **D5. A click on the editor closes a floating dock** (`on_mouse_down_out` on the wrapper → `Dock::set_open(false)`), as PhpStorm's floating tool windows do. Only while floating.

## 4. Design → code mapping

| Board element | GPUI building block | Theme key / token | Size |
|---|---|---|---|
| Floating dock | `div().absolute()` + `gpui::deferred` (`crates/gpui/src/elements/deferred.rs`) around the dock container | `T::shadow_float()`; island ring stays `c.border` | w = panel size (300 default) or viewport − 80 |
| Compact search | `IconButton::new(.., IconName::MagnifyingGlass)` | `Color::Muted` | 24 |
| Compact run | `run_controls(.., compact = true)`: no configuration label | | |
| Compact chip | `agent_chip(.., compact = true)`: count pill only | `T::AGENT` (UI-50 moves the colour) | 16 |

## 5. Build chunks

Gates (unpiped, check exit codes):
```
export CARGO_INCREMENTAL=0 DEVELOPER_DIR=/Applications/Xcode-27.2.0.app/Contents/Developer CARGO_TARGET_DIR=/Users/radiustheme/GithubRepos/zed/target
df -h ~            # stop if less than 30 GiB free
cargo check -p zenith
cargo nextest run -p <crates of the chunk>
cargo clippy -p <crates of the chunk> --tests -- -D warnings
```

### Chunk 6.1: Side dock floats over the editor below 900 px

- Goal: at 900 px an open Project/TODO tool window floats over the editor; at 500 px it fills the width minus the rails.
- Files: EDIT `crates/workspace/src/workspace.rs` (1 line + appended block), `crates/workspace/Cargo.toml` (only if `zenith_ui` is not already a dependency from UI-03 3.2; needed for `T::shadow_float()`).
- Steps:
  1. In `fn render_dock` (`workspace.rs:9060`) the last statement is `        Some(container)` followed by `    }` and the doc comment `    /// Returns the currently-visible major window regions ("parts"), in a stable`. Change that `Some(container)` line (use the doc comment line below it as the unique anchor) to `        Some(zenith_float_dock(position, container, dock, window, cx))`.
  2. Append at the end of `workspace.rs`:
     ```rust
     // Zenith: narrow windows (design board 55). Below 900 px an open side dock floats over the
     // editor; below 600 px it fills the window between the rails.
     const ZENITH_FLOAT_DOCK_BELOW: Pixels = px(900.);
     const ZENITH_FILL_DOCK_BELOW: Pixels = px(600.);

     /// `None`: dock sits beside the editor. `Some(None)`: floats at its own width.
     /// `Some(Some(w))`: floats at width `w`.
     fn zenith_float_width(viewport: Pixels, islands: bool) -> Option<Option<Pixels>> {
         if !islands || viewport >= ZENITH_FLOAT_DOCK_BELOW {
             return None;
         }
         if viewport < ZENITH_FILL_DOCK_BELOW {
             return Some(Some(viewport - RAIL_WIDTH * 2.));
         }
         Some(None)
     }

     fn zenith_float_dock(
         position: DockPosition,
         container: Stateful<Div>,
         dock: &Entity<Dock>,
         window: &Window,
         cx: &App,
     ) -> Stateful<Div> {
         if position == DockPosition::Bottom {
             return container;
         }
         let Some(width) =
             zenith_float_width(window.viewport_size().width, cx.has_global::<IslandsActive>())
         else {
             return container;
         };
         let container = match width {
             Some(width) => container.w(width).max_w(width),
             None => container,
         };
         let dock = dock.downgrade();
         let wrapper = div()
             .id(match position {
                 DockPosition::Left => "zenith-floating-dock-left",
                 _ => "zenith-floating-dock-right",
             })
             .debug_selector(move || format!("zenith-floating-dock-{position:?}"))
             .absolute()
             .top_0()
             .bottom_0()
             .occlude()
             .on_mouse_down_out(move |_, window, cx| {
                 dock.update(cx, |dock, cx| dock.set_open(false, window, cx)).ok();
             })
             .child(gpui::deferred(container.shadow(zenith_ui::tokens::shadow_float())).with_priority(1));
         match position {
             DockPosition::Left => wrapper.left_0(),
             _ => wrapper.right_0(),
         }
     }
     ```
     Check before writing: `DockPosition` derives `Debug` (`rg -n "enum DockPosition" -B3 crates/workspace/src/dock.rs`); if not, use two literal strings. `deferred(..).with_priority(..)` (`crates/gpui/src/elements/deferred.rs`). `on_mouse_down_out` is an `InteractiveElement` method (`crates/gpui/src/elements/div.rs`); it fires for clicks anywhere outside, including the rail button that opened the dock: the rail's own toggle then reopens it, so guard with `if !window.default_prevented()` only if a test shows the toggle flicker (stop and report instead of guessing). `Pixels * f32` exists (`crates/gpui/src/geometry.rs:2798`). `IslandsActive`, `RAIL_WIDTH`, `Dock`, `DockPosition`, `Stateful`, `Div` are already in scope in `workspace.rs`.
  3. The parent row has `overflow_hidden()` and is the positioned parent of the absolute wrapper, so the floating dock covers the editor area only (not the title bar or status bar), which matches the board.
- Tests (append `#[cfg(test)] mod zenith_float_tests` at the end of `workspace.rs`):
  - `test_float_width_breakpoints` (pure): `zenith_float_width(px(1200.), true) == None`; `zenith_float_width(px(900.), true) == None`; `zenith_float_width(px(899.), true) == Some(None)`; `zenith_float_width(px(500.), true) == Some(Some(px(420.)))` (500 − 2 × 40, after UI-03 3.1; if `RAIL_WIDTH` is still 34 the value is 432: write the assert as `Some(Some(px(500.) - RAIL_WIDTH * 2.))` plus a literal comment); `zenith_float_width(px(800.), false) == None`.
  - `test_left_dock_floats_when_narrow` (gpui): copy the setup of `test_toggle_docks_and_panels` (`workspace.rs:15440`): `init_test(cx)`, `cx.set_global(IslandsActive)` inside `cx.update`, add `TestPanel::new(DockPosition::Left, 100, cx)` (`dock.rs:1672`), open the left dock; `cx.simulate_resize(size(px(800.), px(700.)))`; `cx.run_until_parked()`; assert `cx.debug_bounds("zenith-floating-dock-Left").is_some()` and the center island (`debug_bounds("zenith-center-island")`, `workspace.rs:9325`) starts at `x <= px(40.) + px(5.)` (the editor is not pushed right). Resize to 1300 × 800 → `debug_bounds("zenith-floating-dock-Left").is_none()`.
- Gates: `-p workspace`.
- Commit: `feat(workspace): side tool windows float over the editor in narrow windows`
- Done when: at 900 px wide the Project tool window opens over the editor with a shadow; clicking the editor hides it; at 1300 px it docks as before.

### Chunk 6.2: ⇧⎋ hides the active tool window

- Files: EDIT `assets/keymaps/zenith.json`.
- Steps: add a block (after the last block, keep the file's style):
  ```json
  {
    "context": "Dock",
    "bindings": {
      // Hide Active Tool Window, as in PhpStorm (⇧⎋). The editor keeps ⇧⎋ for zoom.
      "shift-escape": "workspace::CloseActiveDock"
    }
  }
  ```
  Check the terminal: `rg -n "shift-escape" assets/keymaps/default-macos.json` shows `ToggleZoom` (`:30`) and git's commit editor (`:1192`, a deeper context, still wins there). If the Terminal context binds `shift-escape` to send a key, the terminal panel keeps it (deeper context): note that in §7 instead of overriding it.
- Tests: the keymap loads in `zenith_rails` or the crate that already tests `zenith.json` (`rg -n "zenith.json" crates --include '*.rs' -l`); if a test parses `zenith.json`, run it. Else run `cargo nextest run -p zed -E 'test(keymap)'` (the upstream keymap validity tests).
- Commit: `feat(keymap): shift-escape hides the active tool window`
- Done when: with focus in the Project tool window, ⇧⎋ hides it and focus returns to the editor.

### Chunk 6.3: Compact title bar under 700 px

- Goal: board 500 px title bar: search icon, no run configuration label, agent chip as its count only.
- Files: EDIT `crates/zenith_title_bar/src/zenith_title_bar.rs`, `crates/zenith_title_bar/src/run.rs`.
- Steps:
  1. Next to `CENTRED_SEARCH_MIN_WIDTH` (UI-02 2.2) add:
     ```rust
     /// Board 55: below this width the title bar shows icons only.
     pub const COMPACT_TITLE_BELOW: Pixels = px(700.);

     pub fn compact(window: &Window) -> bool {
         window.viewport_size().width < COMPACT_TITLE_BELOW
     }
     ```
  2. In `middle`: `let compact = compact(window);`. When `compact`, the search child is
     ```rust
     div().debug_selector(|| "zenith-search-icon".into()).child(
         IconButton::new("zenith-search-everywhere-icon", IconName::MagnifyingGlass)
             .icon_size(IconSize::Small)
             .tab_index(0isize)
             .aria_label("Search Everywhere")
             .tooltip(action_tooltip("Search Everywhere", action.boxed_clone()))
             .on_click(dispatch(action)),
     )
     ```
     (reuse `action_tooltip` and `dispatch`, the helpers `middle` already uses for Settings). Pass `compact` to `run::run_controls(project, compact, cx)` and `agent_chip(project, compact, cx)`.
  3. `run.rs` `run_controls`: new parameter `compact: bool`; when `compact`, skip the configuration `PopoverMenu` child entirely (an empty-label button would be an unnamed control): `.when(!compact, |this| this.child(PopoverMenu::new("zenith-run-configuration-menu") ...))`. Run and Debug stay (the board keeps ▶ and 🐞). Update the other caller(s): `rg -n "run_controls\(" crates/zenith_title_bar`.
  4. `agent_chip`: new parameter `compact: bool`; when `compact`, drop the icon and the text child and keep only the badge (when there is no badge, keep the icon only). UI-50 also edits `agent_chip` (popover wrapper); whichever lands second rebases: keep both changes.
- Tests (`zenith_title_bar.rs` `mod tests`, reuse UI-02's `MiddleProbe` and window setup; settings per ERRATA 1):
  - `test_compact_title_bar_shows_search_icon`: resize to 600 × 600; assert `cx.debug_bounds("zenith-search-icon").is_some()` and `cx.debug_bounds("zenith-search-everywhere-box").is_none()`.
  - `test_compact_title_bar_hides_run_configuration`: at 600 px, `cx.debug_bounds("zenith-run-configuration").is_none()` (the wrapper selector from UI-02 2.3); at 1000 px it is some.
  - Unit: `compact` is false at 700 and true at 699 (build a window with `cx.simulate_resize` and read it inside `cx.update(|window, _| compact(window))`).
- Gates: `-p zenith_title_bar`.
- Commit: `feat(zenith_title_bar): icon-only title bar in narrow windows`
- Done when: at 500 px the title bar fits without clipping: badge, chevron, branch, 🔍, ▶, 🐞, chip count, ⚙.

### Chunk 6.4 (gated: owner Q2 = yes): Hide the project name under 700 px

- Files: EDIT `crates/title_bar/src/title_bar.rs` (1 changed line).
- Steps: anchor `                                        .child(self.render_project_name(project_name, window, cx))` → `                                        .when(!zenith_title_bar::compact(window), |t| t.child(self.render_project_name(project_name, window, cx)))`. The project badge (UI-02) stays and still names the project in its tooltip and aria label.
- Tests: `cargo nextest run -p title_bar -p zenith_title_bar`.
- Commit: `feat(title_bar): badge only in narrow windows`

## 6. Upstream hooks

| File | Anchor line | Inserted / changed | Why not in a zenith crate |
|---|---|---|---|
| `crates/workspace/src/workspace.rs` | `Some(container)` at the end of `render_dock` | → `Some(zenith_float_dock(position, container, dock, window, cx))` | the dock container is built inside `render_dock` |
| `crates/workspace/src/workspace.rs` end |: | appended block (~55 lines) + tests | |
| gated `crates/title_bar/src/title_bar.rs` | `.child(self.render_project_name(project_name, window, cx))` | wrapped in `.when(!zenith_title_bar::compact(window), ..)` | upstream renders the name |

New upstream lines (counted from `git diff main...HEAD`): 1 in `workspace.rs`, 2 in `title_bar.rs` (one is the 7-line wrapper), + appended block.

Owner decision (2026-12-01): the float/dock edge is `ZENITH_FLOAT_DOCK_BELOW` = 900 px (`workspace.rs:21623`). Below 900 px an open side dock floats; at 900 px and above it docks. Below 600 px it fills the window between the rails.

## 7. Visual acceptance

Resize the running app and compare with `55-narrow.png` and `Narrow.png`:
- [ ] 1300 px: Project docked beside the editor (as today).
- [ ] 900 px: open Project: it floats over the editor, 300 px, float shadow, editor width unchanged; click the editor: it hides.
- [ ] 500 px: the tool window spans from the left rail to the right rail.
- [ ] Focus the TODO tool window, press ⇧⎋: it hides; focus returns to the editor. In the editor ⇧⎋ still zooms.
- [ ] 900 px title bar: search box in the row, nothing overlaps.
- [ ] 600 px title bar: 🔍 icon (Tab reaches it, Enter opens Search Everywhere), ▶ 🐞 without the configuration name, chip shows only its count.
- [ ] Open the Deployment or any `DialogFrame` dialog at 500 px: 468 px wide (UI-01).
- [ ] Screen reader: the floating dock keeps its panel's role and name (VoiceOver reads the panel title).

## 8. Risks and pitfalls

- `render_dock` is upstream and hot; touch only its last line. Do not move the fixed-width/`flex_shrink` code.
- `deferred` paints after normal content: popovers opened from the floating dock must still paint above it. Use priority 1 (popovers use their own `deferred` with higher priority; check the ⋮ menu inside a floating Project window draws on top, §7).
- `on_mouse_down_out` + the rail toggle: one click could close then reopen. The test and §7 decide; do not add timing hacks.
- Zoomed panel overlay (`workspace.rs:10590-10636`) is separate; a zoomed dock skips `render_dock` (`:9067`), so no clash.
- Persisted dock sizes are not changed by the 500 px width override (only the element width).

## 9. Builder prompt (paste-ready)

```
You are a Rust/GPUI engineer on Zenith, a fork of the Zed editor.
Repo: /Users/radiustheme/GithubRepos/zed. Branch: create `ui/06-narrow` from `develop`.
Plan: /private/tmp/claude-501/-Users-radiustheme-GithubRepos-zenith/a39798fb-dce7-41b3-a77c-6b4f64884a39/scratchpad/ui-plans/UI-06-narrow-layouts.md. Do Chunk 6.1 now (then 6.2 and 6.3; 6.2 and 6.4 only with the owner's yes to Q1 and Q2). UI-02 2.2 and 2.3 and UI-03 3.1 must be merged first.
Fork rules:
- New code in crates/zenith_* only. Upstream files: only the lines and the appended block in plan §6.
- Any source edit: README.md must start with the `> [!IMPORTANT]` review line (add if missing, never remove).
- Nothing user-visible says "Zed". Keymaps only in assets/keymaps/zenith.json.
- New non-test fork code: `cargo check -p zenith` must pass.
- Conventional commits.
Gates (unpiped, report exit codes):
  export CARGO_INCREMENTAL=0 DEVELOPER_DIR=/Applications/Xcode-27.2.0.app/Contents/Developer CARGO_TARGET_DIR=/Users/radiustheme/GithubRepos/zed/target
  df -h ~   (stop if < 30 GiB free)
  cargo check -p zenith
  cargo nextest run -p <crates named in the chunk>
  cargo clippy -p <crates named in the chunk> --tests -- -D warnings
If an API in the plan does not compile, stop and report; do not guess.
Never push. Never delete, skip or weaken a test.
Report: files changed, gate commands with exit codes, §7 items for the owner's screenshot.
```

## 10. Open questions for the owner

1. **⇧⎋ in tool windows** hides the tool window (PhpStorm) instead of zooming it (upstream). Recommendation: yes, only inside tool windows.
2. **Hide the project name under 700 px** (1 upstream line; the badge stays). Recommendation: yes.
3. **Status bar at 500 px**: today items clip at the right; the board drops whole items. Recommendation: accept clipping for now.
4. **Click on the editor closes a floating tool window** (PhpStorm "float" mode does this). Recommendation: yes.

## 11. Known gaps (UI-00 round 2, 2026-12-01)

- The floating dock closes on an outside click when an unrecognised popup type is open and holds a text field. Popups are recognised by the `menu` key context or a `Picker` key context (`zenith_popup_owns_focus`, `crates/workspace/src/workspace.rs:21657`). Other popup types are not.
- Popup rule since the 2026-12-01 review: only a context whose primary entry is `menu` (a context menu) or any `Picker` keeps the floating dock open. Panels that add `menu` as a secondary entry (Project, Git, Outline) and focused panel content such as a terminal or a rename field do not.
- While a dialog is open the floating dock is hidden by laying it out at 0×0 (`zenith_float_dock`). A terminal inside it resizes and reflows once, and element-keyed state such as scroll can reset. A clipped wrapper that keeps the panel's size would avoid that; not done.
- Minimap (`editor.rs` `ZENITH_MINIMAP_FONT`, `ZENITH_MINIMAP_PX`): View → Minimap shows a check for `"auto"` even when no scrollbar, so no minimap, is drawn. Width is `max_width_columns` (60) × the editor's em width scaled to 3 px, not Flow Block's own advance, so 60 columns is approximate.
