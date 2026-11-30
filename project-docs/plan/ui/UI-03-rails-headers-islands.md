# UI-03: Rails, tool-window headers, islands

| | |
|---|---|
| Boards | orig `claude-design/ToolWindows.dc.html`, `Main.dc.html`; v3 chrome rules in `claude-design-v3/BOARD-GUIDE.md` rule 2; v3 `g5-panels/32-problems-inspections.html` (bottom dock tab row `.dtabs`), `g5-panels/33-todo.html` (`.ph` header) |
| Feature plan | project-docs/plan/14-ui-toolbar.md (🟨), plan 34 steps 9a rails ✅, 10a islands ✅, Main board check, Live check 2026-11-27 |
| Depends on | UI-00 (0.1 `zenith_ui` + tokens, 0.2 Zenith Dark), UI-01 (1.1 `FocusRingExt`). Consumers: UI-26, UI-31, UI-32 and every panel plan use `ToolWindowHeader` from chunk 3.2. |
| Tier | T1 |
| Size | M, 5 chunks (+1 gated), about 10 builder-hours |
| Upstream lines | 1 new (`crates/workspace/Cargo.toml`); 4 fork lines changed inside existing Zenith blocks of `workspace.rs` / `dock.rs`; 1 changed in `project_panel.rs` only if Q2 = board |
| Crates | `zenith_ui` (new module `tool_window`), `zenith_rails` (existing), Zenith blocks in upstream `workspace` (`dock.rs`, `workspace.rs`) |

Fork @ `e18075c028`, branch `develop`. Paths relative to `/Users/radiustheme/GithubRepos/zed`.

## 1. Target (what the board shows)

- **Rails** (`--w-rail` 40 px) down both sides on `--bg-window`, no border. Buttons `--rail-btn` 30 × 30, radius `--r-rail` 7, 4 px apart, 2 px from the top. Icon 16 px `--text-2`. Active button: fill `--sel` #2a4371, icon `--text`. Left rail: left-dock panels at the top (Project, Commit, Local History), bottom-dock panels at the foot (TODO, Hooks, Terminal, Problems). Right rail: Agents (orange dot when an agent needs you), Database, HTTP. Tooltip on hover. Panels whose button is hidden open from an overflow ("Extra windows … open from the stripes' overflow", ToolWindows subtitle).
- **Tool-window header** (`.ph`): 36 px (`--h-panel-head`), padding 0 8 0 12, title 14 px (`--fs-head`) 600 `--text`, right side ⋮ and × as 24 × 24 icon buttons (radius 6, `--text-2`), 2 px apart. Board rule: "only a title, a ⋮ button and a × button".
- **Bottom dock tab row** (`.dtabs`, board 32): 34 px, padding 0 6 0 8, tabs 26 px, radius 6, px 10, gap 6, icon 14 px, text 13 px `--text-2`; active tab fill `--sel`, text `--text`; a count after the name ("Problems 10"); ⋮ and × at the right.
- **Islands**: editor, docks and bottom panel as separate rounded islands: gap `--gap-island` 5, radius `--r-island` 10, ring 1 px `--bg-ring`; panel islands `--bg-window`, editor island `--bg-editor`.
- **Project tree**: rows 24 px, root shows its path (`~/Sites/…`), no row tint (BOARD-GUIDE rule 2), "agent" tag on agent-edited files.

## 2. Today (verified in code)

| Element | Status | Where | Gap |
|---|---|---|---|
| Rails both sides, panels from docks, bottom-dock panels at the left foot | BUILT | `crates/zenith_rails/src/zenith_rails.rs:43-133` (`Rail`, reuses `PanelButtons::vertical`) | Live check: MATCHES. |
| Rail width | PARTIAL | `crates/workspace/src/workspace.rs:179` `RAIL_WIDTH = px(34.)` | Board 40. |
| Rail button size | PARTIAL | `crates/workspace/src/dock.rs:1577-1579` `.size(ButtonSize::Medium).width(px(28.))` (28 × 28) | Board 30 × 30. `ButtonSize::Medium` is 28 high (`crates/ui/src/components/button/button_like.rs:467`); 30 × 28 accepted. Radius: `ButtonLikeRounding` is crate-private (`button_like.rs:157`, `:578`), so upstream radius stays (accepted deviation). |
| Rail padding / gap | PARTIAL | `zenith_rails.rs:105-106` pt 4, pb 6; `dock.rs:1615` `gap_1` (4 px) | Top 4 → 2. |
| Active rail button | BUILT | `dock.rs:1575` `.toggle_state(is_active_button)` → selected fill = `ghost_element_selected` (= `--sel` in Zenith Dark, UI-00 §4.1) | |
| Drag a rail button to another dock | BUILT | `zenith_rails.rs:137-157 drop_zone` | |
| Rail overflow for hidden panels | MISSING | `dock.rs:1431` `entry.panel.icon(window, cx)?` skips panels whose button is hidden | New ⋯ button at the rail foot (chunk 3.4). |
| Agents dot on the right rail | OUT | count badge only when `icon_label` is a number (`dock.rs:1595-1600`) | UI-50 / plan 22. |
| Header on Project and Structure | PARTIAL | `dock.rs:1825-1876 zenith_panel_body`: `h_8` (32 px), `px_2`, title `LabelSize::Small` semibold; buttons: coloured ＋ ⤢ ⤡ (`dock.rs:1881-1914`), yellow ⋮ (`:1918`), yellow − "Hide" (`:1860`) | Board: 36 px, 12/8 padding, 14 px title, only ⋮ and ×, `--text-2` icons (§10 Q1 for the coloured buttons). |
| Header on other panels | PARTIAL | `dock.rs:2184 zenith_panel_title` maps only "Project Panel", "Outline Panel"; other panels draw their own (e.g. `crates/zenith_problems/src/zenith_problems.rs` `render_header`, `crates/zenith_wordpress/src/wp_hooks_panel.rs:531-551`) | No shared component. Chunk 3.2 adds `zenith_ui::ToolWindowHeader`; panel plans adopt it. |
| Bottom dock tab row | MISSING | bottom dock shows one panel; switching only from the rail | Chunk 3.3. |
| Islands geometry | BUILT | `workspace.rs:9104` / `:9312` `p(px(2.5))` (5 px gap), `:9325-9330` editor island r10 + `colors().border` ring, `dock.rs:1366-1367` dock island; window fill `title_bar_background` in islands mode `workspace.rs:10252-10256`; global `IslandsActive` set by `zenith_rails.rs:45` from `zenith.ui.islands` (default true, `assets/settings/default.json:3052`) | Live check "UNVERIFIED (looks off or subtle)": board and app both show only a 1 px ring because panels and window share `--bg-window`. Rounding needs a zoomed screenshot (§7). |
| Root path in tree | BUILT | `crates/project_panel/src/project_panel.rs:6898` | |
| Row tint (ignored / test paths) | DIFFERS | `project_panel.rs:6227-6232`, `zenith_row_tint` `:8589` | Board: none. Owner R2 (plan 44 line 166) still open → §10 Q2. |
| "agent" tag on agent-edited files | OUT | | UI-51 / plan 23. |

## 3. Decisions

- **D1. One header component, `zenith_ui::ToolWindowHeader`** (new module `crates/zenith_ui/src/tool_window.rs`). The dock's Zenith block draws it for Project/Structure; fork panels that draw their own title row switch to it in their own plans. Rejected: per-panel copies (UI-26 already sketches one: drift).
- **D2. `workspace` depends on `zenith_ui`** (1 line in `crates/workspace/Cargo.toml`). No cycle: `zenith_ui` depends on `gpui`, `ui`, `ui_input`, `theme`, `menu`, `settings` only (UI-00 D2, UI-01 D1); `ui_input` depends on `component`, `gpui`, `ui` (`crates/ui_input/Cargo.toml`). Rejected: literal sizes in `dock.rs` (two copies of the header).
- **D3. Bottom dock tab row lives in the same Zenith block** (`Dock::zenith_panel_body`, `dock.rs:1825`), drawn only when `RailsActive` is set and the dock position is Bottom. Tabs = the dock's panels whose `icon(..)` is `Some`; click = `Dock::activate_panel(ix)` (`dock.rs:941`). The single-panel title header is not drawn in the bottom dock (the tab row replaces it).
- **D4. Rail metrics by changing existing Zenith lines only:** `RAIL_WIDTH` 34 → 40 (`workspace.rs:179`), vertical button width 28 → 30 (`dock.rs:1578`), rail top padding 4 → 2 (`zenith_rails.rs:105`).
- **D5. Overflow menu in `zenith_rails`**: a ⋯ `IconButton` under the foot group of each rail, shown only when the rail's docks hold a panel with no button. Lists those panels by name; Enter / click dispatches `panel.toggle_action(..)`. Uses `Dock::zenith_panels()` (`dock.rs:1821`, already public). No upstream line.
- **D6. Islands: no code.** Verified equal to the tokens (UI-00 §2 row "Islands geometry"). Only §7 checks.
- **D7. Header buttons**: build the board's ⋮ + × by default; the coloured ＋ ⤢ ⤡ stay inside the ⋮ menu (they already are: `zenith_project_panel_menu` `dock.rs:2016`). If the owner answers Q1 "keep coloured", chunk 3.2 passes them as `buttons` and keeps their colours.

## 4. Design → code mapping

| Board element | GPUI building block | Theme key / token | Size |
|---|---|---|---|
| Rail | `Rail` view `zenith_rails.rs:91` | `c.title_bar_background` (= `--bg-window`) | w `RAIL_WIDTH` 40 |
| Rail button | upstream `IconButton` in `PanelButtons` (`dock.rs:1572-1592`) | selected `c.ghost_element_selected` | 30 × 28 |
| Overflow ⋯ | `ui::PopoverMenu` + `ui::ContextMenu::build` (`crates/ui/src/components/popover_menu.rs:150`, `context_menu.rs:358`), trigger `IconButton::new(.., IconName::Ellipsis)` | `Color::Muted` | 30 × 28 |
| Header | `zenith_ui::ToolWindowHeader` (new) | title `c.text`; icons `Color::Muted` | h 36, pl 12, pr 8, title `T::FS_HEAD` semibold, buttons 24 |
| ⋮ menu | existing `zenith_panel_menu` (`dock.rs:1918`), icon colour → `Color::Muted` | | 24 |
| × | `IconButton::new(.., IconName::Close)` tooltip "Hide" | `Color::Muted` | 24 |
| Bottom tab row | `zenith_ui::ToolWindowTabs` (new) | active `c.element_selected`; text `c.text_muted` / `c.text` | h 34, tab 26, r `T::R_CTL`, px 10, gap 6 |
| Count | `Label` after the name | `c.text_muted` | `T::FS_BASE` |
| Islands | built | `c.border`, `c.editor_background`, `c.title_bar_background` | gap 5, r 10 |

## 5. Build chunks

Gates for every chunk (unpiped, check exit codes):
```
export CARGO_INCREMENTAL=0 DEVELOPER_DIR=/Applications/Xcode-27.2.0.app/Contents/Developer CARGO_TARGET_DIR=/Users/radiustheme/GithubRepos/zed/target
df -h ~            # stop if less than 30 GiB free
cargo check -p zenith
cargo nextest run -p <crates of the chunk>
cargo clippy -p <crates of the chunk> --tests -- -D warnings
```

### Chunk 3.1: Rail metrics

- Goal: 40 px rails, 30 px wide buttons, 2 px top padding.
- Files: EDIT `crates/workspace/src/workspace.rs`, `crates/workspace/src/dock.rs`, `crates/zenith_rails/src/zenith_rails.rs`.
- Steps:
  1. `workspace.rs` anchor `pub const RAIL_WIDTH: Pixels = px(34.);` → `pub const RAIL_WIDTH: Pixels = px(40.);` and its doc line above becomes `/// Zenith: width of the icon rails (board --w-rail).`
  2. `dock.rs` anchor `                                    this.size(ButtonSize::Medium).width(px(28.))` → `.width(px(30.))`.
  3. `zenith_rails.rs` anchor `            .pt(px(4.))` → `            .pt(px(2.))`; update the comment above (`// Board: rails sit on the window background, no border; 2 px top, 6 px bottom.`).
- Tests: in `zenith_rails.rs` `mod tests`, extend `test_rails_flank_the_workspace` (read it first, `zenith_rails.rs:193`): after the existing asserts add `let left = cx.debug_bounds("zenith-left-rail").unwrap(); assert_eq!(left.size.width, px(40.));` (the selector exists, `zenith_rails.rs:96-102`).
- Gates: crates `zenith_rails workspace` (nextest `-p zenith_rails -p workspace`; workspace tests are long, run them anyway: the const is used in the workspace layout).
- Commit: `feat(zenith_rails): 40 px rails with 30 px buttons`
- Done when: rails are 40 px; the editor island starts 40 px from the window edge.

### Chunk 3.2: `ToolWindowHeader` in `zenith_ui`, used by the dock

- Goal: one 36 px header component; Project and Structure use it with ⋮ and ×.
- Files: NEW `crates/zenith_ui/src/tool_window.rs`; EDIT `crates/zenith_ui/src/zenith_ui.rs` (module + re-export), `crates/workspace/Cargo.toml`, `crates/workspace/src/dock.rs` (Zenith block only).
- Steps:
  1. `crates/zenith_ui/src/zenith_ui.rs`: add `pub mod tool_window;` and `pub use tool_window::{ToolWindowHeader, ToolWindowTabs, ToolWindowTab};` next to the other modules (UI-00/UI-01 layout).
  2. NEW `tool_window.rs`:
     ```rust
     //! Tool-window chrome shared by the dock and fork panels (UI-03).

     use std::rc::Rc;

     use gpui::{AnyElement, ClickEvent, ElementId, FontWeight, SharedString};
     use ui::{IconButton, IconName, IconSize, Tooltip, prelude::*};

     use crate::tokens as T;

     type OnClick = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

     /// Board `.ph`: 36 px, title 14 px semibold, then optional buttons, the ⋮ menu and ×.
     #[derive(IntoElement)]
     pub struct ToolWindowHeader {
         id: ElementId,
         title: SharedString,
         buttons: Vec<AnyElement>,
         menu: Option<AnyElement>,
         on_hide: Option<OnClick>,
     }

     impl ToolWindowHeader {
         pub fn new(id: impl Into<ElementId>, title: impl Into<SharedString>) -> Self {
             Self { id: id.into(), title: title.into(), buttons: Vec::new(), menu: None, on_hide: None }
         }
         /// Extra 24 px buttons before the ⋮ menu.
         pub fn button(mut self, button: impl IntoElement) -> Self {
             self.buttons.push(button.into_any_element());
             self
         }
         /// The ⋮ trigger, usually a `ui::PopoverMenu`.
         pub fn menu(mut self, menu: impl IntoElement) -> Self {
             self.menu = Some(menu.into_any_element());
             self
         }
         pub fn on_hide(mut self, f: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
             self.on_hide = Some(Rc::new(f));
             self
         }
     }

     impl RenderOnce for ToolWindowHeader {
         fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
             h_flex()
                 .id(self.id)
                 .flex_none()
                 .h(rems(36. / 16.)) // --h-panel-head (T::H_PANEL_HEAD)
                 .pl(px(12.))
                 .pr(px(8.))
                 .justify_between()
                 .child(
                     Label::new(self.title)
                         .size(LabelSize::Custom(T::FS_HEAD))
                         .weight(FontWeight::SEMIBOLD),
                 )
                 .child(
                     h_flex()
                         .gap(px(2.))
                         .children(self.buttons)
                         .children(self.menu)
                         .when_some(self.on_hide, |this, on_hide| {
                             this.child(
                                 IconButton::new("tool-window-hide", IconName::Close)
                                     .icon_size(IconSize::Small)
                                     .icon_color(Color::Muted)
                                     .tab_index(0isize)
                                     .aria_label("Hide")
                                     .tooltip(Tooltip::text("Hide"))
                                     .on_click(move |e, w, cx| on_hide(e, w, cx)),
                             )
                         }),
                 )
         }
     }
     ```
     Use `T::H_PANEL_HEAD` instead of `rems(36. / 16.)` if UI-00 0.1 defines it as `Rems` (UI-00-01-NAMES: sizes are `Rems`): write `.h(T::H_PANEL_HEAD)`. `IconButton` is 24 px by default size (`ButtonSize::Default` 22 + padding; accepted). `FontWeight` is not in any prelude (ERRATA 5): import from `gpui`.
  3. `crates/workspace/Cargo.toml` `[dependencies]`: after `zed_actions.workspace = true` add `zenith_ui.workspace = true`.
  4. `dock.rs` Zenith block `zenith_panel_body` (`dock.rs:1825-1876`): replace the `h_flex()` header (from `h_flex()` with `.debug_selector(|| "zenith-panel-header".into())` down to the end of its `.child(h_flex()...)`) with:
     ```rust
     div()
         .debug_selector(|| "zenith-panel-header".into())
         .child(
             zenith_ui::ToolWindowHeader::new("zenith-panel-header", title)
                 .menu(zenith_panel_menu(panel.clone(), cx.entity().downgrade()))
                 .on_hide(cx.listener(|dock, _, window, cx| dock.set_open(false, window, cx))),
         )
     ```
     Delete the now unused `zenith_header_buttons` call (keep the fn only if Q1 = keep coloured; then add `.button(..)` per element of `zenith_header_buttons(panel, cx)`). In `zenith_panel_menu` change `.icon_color(Color::Custom(gpui::rgb(HEADER_YELLOW).into()))` → `.icon_color(Color::Muted)` and add `.tab_index(0isize)` on the trigger `IconButton`. Remove the now unused `HEADER_YELLOW` const if nothing else uses it (`rg -n HEADER_YELLOW crates/workspace`).
  5. If `zenith_header_buttons` / `zenith_header_icon` / `HEADER_TEAL` / `HEADER_PINK` become unused, delete them and the test that iterates them (`dock.rs:2203-2211`, `zenith_header_icon` asserts) only when Q1 = board. If Q1 = keep, nothing is deleted.
- Tests:
  - `crates/zenith_ui/src/tool_window.rs` `#[cfg(test)] mod tests`: `test_header_is_36_px`: `cx.add_window_view` with a probe that renders `div().debug_selector(|| "probe".into()).child(ToolWindowHeader::new("h", "Project").on_hide(|_, _, _| {}))`; `assert_eq!(cx.debug_bounds("probe").unwrap().size.height, px(36.))`. Settings init per ERRATA 1 (`let store = SettingsStore::test(cx); cx.set_global(store);` then `theme::init(theme::LoadThemes::JustBase, cx)`; copy the init of UI-01's kit tests).
  - `test_hide_button_runs_on_hide`: the header with a counter in `on_hide`; `cx.simulate_click(..)` on the close button bounds (`IconButton` id `tool-window-hide`; wrap it via a `debug_selector` on a parent `div` if you need bounds) → counter 1.
  - workspace: the existing dock tests still pass; add in `dock.rs` `mod zenith_tests` nothing new (logic unchanged).
- Gates: `-p zenith_ui -p workspace -p zenith_rails`.
- Commit: `feat(zenith_ui): tool-window header; dock headers use it`
- Done when: Project header is 36 px, "Project" 14 px semibold, ⋮ and × in muted grey; × hides the dock.

### Chunk 3.3: Bottom dock tab row

- Goal: the bottom dock shows its panels as tabs (board 32).
- Files: EDIT `crates/zenith_ui/src/tool_window.rs`, `crates/workspace/src/dock.rs` (Zenith block).
- Steps:
  1. `tool_window.rs`: add
     ```rust
     pub struct ToolWindowTab {
         pub label: SharedString,
         pub icon: IconName,
         pub count: Option<SharedString>,
         pub selected: bool,
         pub on_click: OnClick,
     }

     /// Board `.dtabs`: 34 px row of 26 px tabs, then the ⋮ menu and ×.
     #[derive(IntoElement)]
     pub struct ToolWindowTabs {
         id: ElementId,
         tabs: Vec<ToolWindowTab>,
         menu: Option<AnyElement>,
         on_hide: Option<OnClick>,
     }
     ```
     with `new(id)`, `tab(ToolWindowTab)`, `menu(..)`, `on_hide(..)` like the header. Render: `h_flex().id(self.id).flex_none().h(px(34.)).pl(px(8.)).pr(px(6.)).justify_between()` → left `h_flex().gap(px(2.)).role(gpui::Role::TabList).aria_label("Bottom tool windows")` with one tab per entry: `h_flex().id(("tool-window-tab", ix)).h(px(26.)).px(px(10.)).gap(px(6.)).rounded(T::R_CTL).role(gpui::Role::Tab).aria_selected(tab.selected).tab_index(0isize).focus_ring_inset(cx)` (UI-01 `FocusRingExt`) `.when(tab.selected, |t| t.bg(cx.theme().colors().element_selected))` `.hover(|s| s.bg(cx.theme().colors().element_hover))` children `Icon::new(tab.icon).size(IconSize::Small).color(if selected { Color::Default } else { Color::Muted })`, `Label::new(tab.label).size(LabelSize::Custom(T::FS_BASE)).color(..same..)`, then the count `Label` muted when `Some`; `.on_click(move |e, w, cx| (tab.on_click)(e, w, cx))` and `.on_action(move |_: &menu::Confirm, w, cx| ..)` (UI-01 D5: kit controls handle `menu::Confirm` themselves). Right side as the header (menu + ×). `RenderOnce::render` needs `cx: &mut App` for colours: write `fn render(self, _: &mut Window, cx: &mut App)`.
     `aria_selected` exists on `Div` (`crates/gpui/src/elements/div.rs:1441`, per UI-01). `id(..)` must come before `on_click`/`tab_index` (ERRATA 2).
  2. `dock.rs` `zenith_panel_body`: before computing `title`, add a branch:
     ```rust
     if self.position == DockPosition::Bottom && cx.has_global::<RailsActive>() {
         return self.zenith_bottom_tabs(panel, cx);
     }
     ```
     and a new method in the same Zenith `impl Dock` block:
     ```rust
     fn zenith_bottom_tabs(&self, panel: &Arc<dyn PanelHandle>, cx: &mut Context<Self>) -> gpui::AnyElement
     ```
     It needs `window` for `icon(window, cx)`: change `zenith_panel_body`'s signature to take `window: &mut Window` and the call site `dock.rs:1285` to `self.zenith_panel_body(&entry.panel.clone(), window, cx)` and rename `_window` to `window` in `render` (`dock.rs:1282`). That call line is already a Zenith line. Body: iterate `self.panel_entries.iter().enumerate()`, skip entries whose `entry.panel.icon(window, cx)` is `None`; label = `zenith_panel_title(entry.panel.persistent_name()).or(entry.panel.icon_tooltip(window, cx)).unwrap_or(entry.panel.persistent_name())`; count = `entry.panel.icon_label(window, cx)`; selected = `Some(ix) == self.active_panel_index`; on_click = `cx.listener(move |dock, _, window, cx| dock.activate_panel(ix, window, cx))` wrapped in `Rc`. Menu = `zenith_panel_menu(panel.clone(), cx.entity().downgrade())`; hide = `set_open(false, ..)`. Then `v_flex().size_full().child(tabs).child(div().flex_1().min_h_0().child(body))` as the header branch does.
  3. Extend `zenith_panel_title` with the bottom panels' board names: `"TerminalPanel" => Some("Terminal")`, `"DebugPanel" => Some("Debug")`, `"Problems Panel" => Some("Problems")`, `"TODO Panel" => Some("TODO")`. Because `zenith_panel_title` also decides which left/right panels get a header (`dock.rs:1832-1835`), these names only matter in the bottom dock: if a user moves the terminal to the left dock it gets a header "Terminal" (intended, PhpStorm does the same).
- Tests (`dock.rs` `mod zenith_tests`): `test_bottom_panel_titles` asserts the 4 new mappings with literal strings; existing `test_panel_titles` stays. A render test: use the existing dock test panel `TestPanel` (`dock.rs:1729`) in a workspace with `RailsActive` set: add two `TestPanel`s at Bottom (copy the setup of the nearest existing dock test in `crates/workspace/src/workspace.rs` that adds `TestPanel`), open the bottom dock, `cx.run_until_parked()`, assert `cx.debug_bounds("zenith-bottom-tabs").is_some()` (add `.debug_selector(|| "zenith-bottom-tabs".into())` on a wrapper div in `zenith_bottom_tabs`) and that clicking the second tab makes `dock.active_panel_index() == Some(1)`.
- Gates: `-p zenith_ui -p workspace`.
- Commit: `feat(workspace): bottom dock tab row under Zenith rails`
- Done when: with Terminal and Problems in the bottom dock, a 34 px row shows "Terminal" and "Problems N"; clicking switches; × hides the dock.

### Chunk 3.4: Rail overflow menu

- Goal: panels whose rail button is hidden open from a ⋯ menu at the rail foot.
- Files: EDIT `crates/zenith_rails/src/zenith_rails.rs`, `crates/zenith_rails/Cargo.toml` (add `menu.workspace = true` only if the compiler asks).
- Steps:
  1. In `Rail` keep the docks: add `docks: Vec<Entity<workspace::dock::Dock>>` to `struct Rail` (`zenith_rails.rs:85`), filled in `init`: left = `[left dock, bottom dock]`, right = `[right dock]` (`workspace.dock_at_position(position).clone()`, as `buttons` does at `zenith_rails.rs:56`).
  2. In `Render for Rail`, after the foot group (left) or after `top` (right), add `.children(overflow_button(&self.docks, window, cx))` where
     ```rust
     fn overflow_button(docks: &[Entity<Dock>], window: &Window, cx: &App) -> Option<AnyElement> {
         let hidden: Vec<(SharedString, Box<dyn gpui::Action>)> = docks
             .iter()
             .flat_map(|dock| dock.read(cx).zenith_panels().cloned().collect::<Vec<_>>())
             .filter(|panel| panel.enabled(cx) && panel.icon(window, cx).is_none())
             .map(|panel| {
                 let name = workspace::dock::zenith_panel_title(panel.persistent_name())
                     .map(SharedString::from)
                     .unwrap_or_else(|| panel.persistent_name().into());
                 (name, panel.toggle_action(window, cx))
             })
             .collect();
         if hidden.is_empty() {
             return None;
         }
         Some(
             PopoverMenu::new("zenith-rail-overflow")
                 .trigger_with_tooltip(
                     IconButton::new("zenith-rail-overflow-button", IconName::Ellipsis)
                         .icon_size(IconSize::Small)
                         .size(ButtonSize::Medium)
                         .width(px(30.))
                         .tab_index(0isize)
                         .aria_label("More tool windows"),
                     Tooltip::text("More Tool Windows"),
                 )
                 .menu(move |window, cx| {
                     let hidden = hidden.clone();
                     Some(ContextMenu::build(window, cx, move |mut menu, _, _| {
                         for (name, action) in hidden {
                             menu = menu.action(name, action);
                         }
                         menu
                     }))
                 })
                 .into_any_element(),
         )
     }
     ```
     APIs: `Dock::zenith_panels` `dock.rs:1821`; `PanelHandle::enabled` `dock.rs:131`, `icon` `:122`, `toggle_action` `:124`; `zenith_panel_title` `dock.rs:2184` (pub); `PopoverMenu::trigger_with_tooltip` (used at `crates/zenith_title_bar/src/run.rs:530`); `ContextMenu::action` (used at `crates/workspace/src/dock.rs` panel menu). `Box<dyn Action>` is not `Clone`: store `(SharedString, Box<dyn Action>)` and clone with `action.boxed_clone()` inside the loop (`menu.action(name.clone(), action.boxed_clone())`), and make `hidden` a `Rc<Vec<..>>` for the `Fn` closure. `Rail::render` must take `window` (rename `_` in `fn render(&mut self, _: &mut Window, ..)`), and observe each dock so the menu updates: in `init`, `cx.observe(&dock, |_, _, cx| cx.notify()).detach()` inside the `cx.new(|cx| Rail {..})` closure.
- Tests (`zenith_rails.rs` tests): `test_overflow_lists_hidden_panels`: open a window with rails (`open_window(cx, true)`, `zenith_rails.rs:167`), add a test panel to the left dock whose `icon` returns `None` (copy `add_probe` `:275` style; if the probe panel always has an icon, add a field `hidden: bool` to the probe used only by this test), draw, assert `cx.debug_bounds("zenith-rail-overflow").is_some()` (wrap the PopoverMenu in `div().debug_selector(..)`); with no hidden panel → `None`.
- Gates: `-p zenith_rails`.
- Commit: `feat(zenith_rails): overflow menu for tool windows without a rail button`
- Done when: right-click a rail button → Hide Button; a ⋯ appears at the rail foot and lists that tool window; choosing it opens the panel.

### Chunk 3.5 (gated: only if the owner answers Q2 "board"): No row tint in the project tree

- Files: EDIT `crates/project_panel/src/project_panel.rs` (Zenith lines only).
- Steps: anchor `        let zenith_tint = (!is_sticky && cx.has_global::<workspace::dock::RailsActive>())` → change the condition to `false &&` is not allowed (dead code). Instead delete the `zenith_tint` binding, the `else if let Some(tint) = zenith_tint { .. }` branch (`project_panel.rs:6232`), `zenith_row_tint`, both tint consts and `test_row_tint` together (the feature is removed by the owner's decision).
- Tests: `cargo nextest run -p project_panel`.
- Commit: `feat(project_panel): drop the Zenith row tint (board has none)`

## 6. Upstream hooks

| File | Anchor line | Inserted / changed | Why not in a zenith crate |
|---|---|---|---|
| `crates/workspace/Cargo.toml` | `zed_actions.workspace = true` | + `zenith_ui.workspace = true` | the dock header is drawn by `Dock` |
| `crates/workspace/src/workspace.rs` (Zenith line) | `pub const RAIL_WIDTH: Pixels = px(34.);` | `px(40.)` | existing Zenith constant |
| `crates/workspace/src/dock.rs` (Zenith line) | `this.size(ButtonSize::Medium).width(px(28.))` | `px(30.)` | rail buttons are `PanelButtons` |
| `crates/workspace/src/dock.rs` (Zenith lines) | `let panel_body = self.zenith_panel_body(&entry.panel.clone(), cx);` and `fn render(&mut self, _window: &mut Window` | pass `window` | existing hook |
| `crates/workspace/src/dock.rs` Zenith block `impl Dock` (`:1818-2190`) |: | header via `ToolWindowHeader`, `zenith_bottom_tabs` | already a fork block |

New upstream lines: 1. Changed fork lines in upstream files: 4. Fork block grows by about 60 lines.

## 7. Visual acceptance

Screenshot of the running app at 1568 × 930 beside `Main.png` and `ToolWindows.png` (render as PLAN-GUIDE) and board 32:
- [ ] Rails 40 px; buttons 30 wide, 4 px apart, first one 2 px below the title bar; active button fill #2a4371.
- [ ] Hover a rail button: tooltip with the panel name and its shortcut.
- [ ] Project header 36 px: "Project" 14 px semibold at x = 12 inside the island; ⋮ and × grey, 24 px, 2 px apart.
- [ ] × hides the Project tool window; the rail button turns inactive.
- [ ] Bottom dock (Terminal + Problems): 34 px tab row, active tab #2a4371, "Problems 3" count, ⋮ and ×.
- [ ] Islands: zoom a screenshot to 400 %: 10 px rounded corners on the editor and each dock, 5 px window-coloured gap, 1 px #1e1f22 ring.
- [ ] Hide a rail button (right-click → Hide Button): ⋯ appears at the rail foot; its menu opens that tool window.
- [ ] Keyboard: focus a rail button (click it, then Tab): Tab walks the rail buttons; Enter toggles the panel; in the bottom tab row Tab reaches each tab, Enter selects it; focus ring visible (inset in the tab row).

## 8. Risks and pitfalls

- `dock.rs` and `workspace.rs` are hot upstream files. Only touch the Zenith lines and the Zenith `impl Dock` block listed in §6. Do not reformat surrounding upstream code.
- Changing `RAIL_WIDTH` moves the editor; upstream workspace tests with fixed pixel positions could change. Run `cargo nextest run -p workspace`; if a test fails on a pixel value, stop and report (do not edit upstream tests).
- `zenith_panel_body` runs in `Dock::render` (every frame of the dock): no allocation-heavy work; the tab list is a handful of panels.
- Entity re-entrancy: `cx.listener(|dock, ..| dock.activate_panel(..))` inside `Dock`'s own render is fine (it runs later, on click). Never call `dock.update` from inside `Dock::render`.
- `Box<dyn Action>` is not `Clone`; use `boxed_clone()` (chunk 3.4).
- Panels that draw their own title row (Problems, TODO, WordPress, Laravel, Next.js, Scratches, Remote Host, Agent Review) still show it after this plan. Their plans swap to `ToolWindowHeader` (UI-26, UI-31, UI-32, …). In the bottom dock, the new tab row plus a panel's own title row is a double header until that panel's plan lands: Problems is the visible case (UI-31 removes its title).

## 9. Builder prompt (paste-ready)

```
You are a Rust/GPUI engineer on Zenith, a fork of the Zed editor.
Repo: /Users/radiustheme/GithubRepos/zed. Branch: create `ui/03-rails-headers` from `develop`.
Plan: /private/tmp/claude-501/-Users-radiustheme-GithubRepos-zenith/a39798fb-dce7-41b3-a77c-6b4f64884a39/scratchpad/ui-plans/UI-03-rails-headers-islands.md. Do Chunk 3.1 now (repeat for 3.2, 3.3, 3.4; 3.5 only if the owner said "board" to Q2). UI-00 chunk 0.1 and UI-01 chunk 1.1 must be merged first (zenith_ui exists).
Fork rules:
- New code in crates/zenith_* only. Upstream files: only the lines and the Zenith blocks listed in plan §6.
- Any source edit: README.md must start with the `> [!IMPORTANT]` review line (add if missing, never remove).
- Nothing user-visible says "Zed".
- Keymaps only in assets/keymaps/zenith.json.
- New non-test fork code: `cargo check -p zenith` must pass.
- Conventional commits.
Gates (unpiped, report exit codes):
  export CARGO_INCREMENTAL=0 DEVELOPER_DIR=/Applications/Xcode-27.2.0.app/Contents/Developer CARGO_TARGET_DIR=/Users/radiustheme/GithubRepos/zed/target
  df -h ~   (stop if < 30 GiB free)
  cargo check -p zenith
  cargo nextest run -p <crates named in the chunk>
  cargo clippy -p <crates named in the chunk> --tests -- -D warnings
If an API in the plan does not compile, stop and report; do not invent another API.
Never push. Never edit upstream code beyond plan §6. Never delete, skip or weaken a test (except the removals the plan names for an owner-decided chunk).
Report: files changed, gate commands with exit codes, which §7 items need the owner's screenshot.
```

## 10. Open questions for the owner

1. **Header buttons.** Today Project shows coloured ＋ ⤢ ⤡, yellow ⋮ and a yellow − (PhpStorm colours, built in round 2). The boards show only a grey ⋮ and ×. Recommendation: board (the actions stay in ⋮).
2. **Project tree row tint** (orange ignored, green tests). Boards: none. Recommendation: remove (chunk 3.5); git colours on file names stay.
3. **Rail radius 7** needs a fork of upstream `ButtonLike` rounding (crate-private). Recommendation: accept upstream's radius.
4. **Agents dot on the right rail** (orange when an agent needs you): belongs to plan 22 / UI-50. Recommendation: leave to UI-50.
