# UI-02: Title bar

| | |
|---|---|
| Boards | orig `claude-design/Main.dc.html` (title bar row); v3 `g1-shell/12-empty-editor.html` (title bar chrome, BOARD-GUIDE rule 2), `g4-frameworks/31-language-server-states.html` (same chrome) |
| Feature plan | project-docs/plan/14-ui-toolbar.md (🟨), plan 34 step 2 (✅ built), plan 34 "Live check" 2026-11-27 |
| Depends on | UI-00 (0.1 `zenith_ui::tokens`, 0.2 Zenith Dark), UI-01 (1.1 `KeyCap`, `FocusRingExt`). UI-50 edits `agent_chip` in the same file: land UI-02 first or rebase. UI-06 builds the narrow title bar on top of this plan. UI-09 owns the Restricted Mode pill. |
| Tier | T1 (UI only; one upstream call-site line changes) |
| Size | M, 4 chunks (+1 optional), about 8 builder-hours |
| Upstream lines | 2 changed (1 in `title_bar.rs`, 1 in `assets/settings/default.json`); optional chunk 2.5 adds 2 more |
| Crates | `zenith_title_bar` (existing), hook in upstream `title_bar` (existing hook line) |

Fork @ `e18075c028` (branch `develop`). All paths are relative to `/Users/radiustheme/GithubRepos/zed`.

## 1. Target (what the board shows)

One row, `--h-titlebar` 42 px, background `--bg-window` (`c.title_bar_background`). Board CSS (`12-empty-editor.html` `.tb`): a three-column grid `1fr auto 1fr`, so the search box is centred on the window.

Left, after the traffic lights:
- Zenith mark, 22 px tile (`Main.dc.html`; board 12 and 31 draw it too).
- Project badge 20 px, radius `--r-badge` 5, fill `--badge-bg` #4a5b8c, initials 11 px (`--fs-pill`) bold white. Then the project name 13 px semibold `--text`, chevron ▾.
- Branch: branch icon, `main` (13 px `--text-2`), chevron ▾. Shown once.

Middle: search box 340 × 28, radius `--r-search` 7, fill `--bg-field` #31343a, 🔍 icon, placeholder "Search everywhere" 13 px `--text-2`, key cap `⇧⇧` (cap: h 18, min-w 18, px 6, radius 4, 1 px `--border`, fill `--bg-window`, 11 px 500 `--text-2`). Centred on the window.

Right, right-aligned, 2 px apart:
- Run configuration: icon (▷ outline when none, the config's icon otherwise) + label 13 px `--text-2` ("Run configuration" on board 12, "AssetsTest" on Main, "artisan serve" on 31) + ▾.
- ▶ Run (green `--ok`), 🐞 Debug (green outline). Each `.ib` 28 × 28, radius 6.
- 8 px gap, agent chip 26 px pill, `--agent-bg` fill, `--agent` text 12 px 500, e.g. "1 running · review" + count badge 16 px.
- 4 px gap, ⚙ Settings 28 × 28.

States on the boards: idle (board 12: "Agents", "Run configuration"), busy (Main: "1 running · review 2", "AssetsTest"). Restricted Mode pill (board 14) belongs to UI-09.

Decoration only: traffic lights (macOS draws them), the window shadow.

Not on the board but in the running app (plan 34 Live check 2026-11-27): an upstream threads sidebar with "Search threads…", a second `main` button, a "2" badge, a refresh button after 🐞.

## 2. Today (verified in code)

| Element | Status | Where | Gap |
|---|---|---|---|
| Title bar = upstream `TitleBar` + Zenith section | BUILT | `crates/title_bar/src/title_bar.rs:254` `ArrayVec<_, 5>`; Zenith section `:377` `zenith_title_bar::middle(&self.project, cx)` | One section only (a 6th panics). |
| Height | PARTIAL | `crates/ui/src/utils/constants.rs:17-19` `(1.75 * rem).max(px(42.))` = 42 px | BUILT 2026-12-07 (chunk 2.5, owner "42"; traffic light y 13). Was 40 (D1). |
| Zenith mark | PARTIAL | `crates/zenith_title_bar/src/zenith_title_bar.rs:54` mark = `Vector::square(VectorName::ZedLogo, 22 px)` (the vector is the Zenith glyph since `057ee02022`); hidden by `show_mark` `:99-101` whenever rails or islands are on (= always in the default build) | Board shows it. Live check: "no Zenith mark". |
| Project badge | PARTIAL | `zenith_title_bar.rs:46 project_badge`, `:83 badge` (20 px, r5, 9.5 px bold, colour from `switcher_rows::badge_for` palette by name hash `switcher_rows.rs:78-86`) | Text 9.5 → 11 px. Fill: board `--badge-bg` for every project (§10 Q2). |
| Project name + chevron | BUILT | `title_bar.rs:818 render_project_name`, chevron `zenith_title_bar.rs:74 chevron` | Upstream label is `LabelSize::Small`, normal weight. Board 13 px semibold: accepted deviation (upstream code). |
| Branch shown twice (`main` `main`) | PARTIAL | `title_bar.rs:1022` worktree button (default label "main", `:1000`) + branch picker `:1059`; setting `title_bar.show_worktree_name` true `assets/settings/default.json:647` | Default `show_worktree_name` false removes the first `main`. |
| Threads sidebar "Search threads…" left of the rail | DECIDED 2026-12-07 (2.6 built: `auto_open` false, upstream test updated) | `agent.threads_sidebar.auto_open` was true `assets/settings/default.json:1231`; opened at `crates/workspace/src/workspace.rs:11925` | Not on the board. Owner decision §10 Q1 (upstream test `crates/agent_settings/src/agent_settings.rs:1181,1194` asserts the default). |
| "2" badge | UNKNOWN | not found in `title_bar.rs` or `zenith_title_bar`; seen only while the threads sidebar was open | Chunk 2.1 step 4 re-checks it with the sidebar closed. |
| Search box | PARTIAL | `zenith_title_bar.rs:135 search_box`: 340 × 28, r7, `element_background`, 12.5 px `text_placeholder`, cap `⇧⇧` 11 px | Not centred (sits in the `justify_between` row, `crates/platform_title_bar/src/platform_title_bar.rs:344`). Fill → `T::BG_FIELD`, text 13 px `text_muted`. No `tab_index`. |
| Run configuration | PARTIAL | `crates/zenith_title_bar/src/run.rs:505 run_controls`, label `NO_CONFIGURATION` "Add Configuration…" `run.rs:34` | No leading icon. Stop and Rerun always shown (board: only while running; "refresh" in the Live check is Rerun). Label text §10 Q4. |
| ▶ Run, 🐞 Debug | PARTIAL | `run.rs:543-555` | Debug icon not green. |
| Agent chip | BUILT | `zenith_title_bar.rs:255 agent_chip` (26 px pill, orange 14 %, badge 16 px) | Counts come from plan 22 / UI-50. |
| Settings ⚙ | BUILT | `zenith_title_bar.rs:122-130` | Add `tab_index`. |
| Keyboard reach | PARTIAL | upstream buttons use `.tab_index(0isize)` (`title_bar.rs:883`); Zenith buttons have none | Add `tab_index(0isize)` to search, run config, run, debug, chip, settings. |

## 3. Decisions

- **D1. Centre the search box with `gpui::anchored()` at a window position.** `anchored()` lays its child out as `Position::Absolute` (`crates/gpui/src/elements/anchored.rs:131-137`) and places it at a point in window coordinates (`position` `:59`, default `AnchoredPositionMode::Window` `:45`). x = `viewport_width / 2 - 170 px`, y = `(title_bar_height - 28 px) / 2`. It takes no space in the row, so the run controls stay right-aligned. Rejected: (a) a 3-column grid, because the row is upstream `PlatformTitleBar` with `justify_between` (`platform_title_bar.rs:339-347`); (b) a `flex_1` spacer, which centres between the left group and the right section, about 150 px off; (c) an absolute overlay div, because an absolute child is placed relative to its own parent (the Zenith section), not the row.
- **D2. `middle()` gets `window: &Window`.** It needs `window.viewport_size()` and `ui::utils::platform_title_bar_height(window)` (`crates/ui/src/utils/constants.rs:17`). The upstream hook line `title_bar.rs:377` changes in place: 1 changed line, no new line.
- **D3. Search box stays centred only while it fits.** Above 1100 px viewport width it is anchored; below, it is drawn in the row (UI-06 makes it narrower or icon-only). Reason: the left group (traffic lights 71 + mark + badge + name + branch) is about 330-400 px; at 1100 px the box starts at 380 px. Shortcut noted in code.
- **D4. Show the Zenith mark** (board). `show_mark` is deleted; the mark follows `zenith.title_bar.enabled` like the badge. Rejected: keep it hidden ("JetBrains' title bar has no logo", `zenith_title_bar.rs:98`), because every board draws it. §10 Q5 lets the owner revert.
- **D5. `show_worktree_name` default false.** The worktree name button repeats the branch for normal checkouts. Agent worktrees still show their name in the branch picker's tooltip and in the switcher.
- **D6. Run widget idle look:** Stop and Rerun drawn only while `RunModel::is_running()` (`run.rs:169`). A leading icon on the configuration button: `IconName::PlayOutlined` muted when no configuration, `IconName::Debug` for debug configs, `IconName::PlayOutlined` otherwise. Running look is UI-48's.
- **D7. No new crate; one new kit component.** UI-01 has no logo, so chunk 2.1 adds `zenith_ui::LogoMark` (gradient tile + white glyph; UI-04 reuses it at 56 px). Everything else is in `zenith_title_bar`; UI-01 `KeyCap` draws the ⇧⇧ cap.

## 4. Design → code mapping

| Board element | GPUI building block | Theme key / token | Size |
|---|---|---|---|
| Mark | `zenith_ui::LogoMark::new(22.)` (new, chunk 2.1) = gradient `div` + `ui::Vector::square(VectorName::ZedLogo, ..)` (`crates/ui/src/components/image.rs:61`) | gradient `T::LOGO_DEEP` → `T::AGENT`, glyph white | 22 px, radius 4.6 |
| Badge | existing `badge()` `zenith_title_bar.rs:83` | fill `switcher_rows::badge_color` (or `T::rgb(T::BADGE_BG)` if Q2 = yes), text `gpui::white()` | 20 px, r `T::R_BADGE`, text `T::FS_PILL` bold |
| Search box | `ButtonLike` (`crates/ui/src/components/button/button_like.rs`) inside `gpui::anchored()` | fill `T::rgb(T::BG_FIELD)`, icon `Color::Placeholder`, text `c.text_muted` | 340 × 28, r `T::R_SEARCH`, text `T::FS_BASE` |
| ⇧⇧ cap | `zenith_ui::KeyCap::new("⇧⇧")` | `c.border_variant`, `c.background`, `Color::Muted` | h 18 |
| Run config | `ui::Button` + `.start_icon(..)` (`crates/ui/src/components/button/button.rs:196`) | `Color::Muted` | label `LabelSize::Small` (12 px; upstream title bar style, accepted) |
| ▶ / 🐞 | `IconButton` `run.rs:563 run_button` | `Color::Success` | 28 × 28 default |
| Chip | existing `agent_chip` | `AGENT_ORANGE` (= `T::AGENT`) | 26 px |
| Settings | `IconButton` | `Color::Muted` | 28 × 28 |

GPUI sizes: this crate uses `px()` for chrome sizes (see `zenith_title_bar.rs:58-176`); keep `px()` here, tokens are `Rems` from `zenith_ui::tokens` (`T::R_*` are `Pixels`).

## 5. Build chunks

Gate commands for every chunk (run unpiped, check the exit code):
```
export CARGO_INCREMENTAL=0 DEVELOPER_DIR=/Applications/Xcode-27.2.0.app/Contents/Developer CARGO_TARGET_DIR=/Users/radiustheme/GithubRepos/zed/target
df -h ~            # stop if less than 30 GiB free
cargo check -p zenith
cargo nextest run -p zenith_title_bar -p title_bar      # chunk 2.1 also: -p zenith_ui
cargo clippy -p zenith_title_bar -p title_bar --tests -- -D warnings   # chunk 2.1 also: -p zenith_ui
```

### Chunk 2.1: One branch button, mark back

- Goal: the title bar shows `main` once and the Zenith mark as the board's gradient tile.
- Files: EDIT `assets/settings/default.json`, EDIT `crates/zenith_title_bar/src/zenith_title_bar.rs`, EDIT `crates/zenith_title_bar/Cargo.toml`, NEW `crates/zenith_ui/src/logo.rs`, EDIT `crates/zenith_ui/src/zenith_ui.rs`.
- Steps:
  1. `assets/settings/default.json`, anchor (unique): `    // Whether to show the worktree name button in the titlebar.` The next line `    "show_worktree_name": true,` becomes `    "show_worktree_name": false,`. Above the anchor comment add nothing (the comment stays true).
  2. NEW `crates/zenith_ui/src/logo.rs` (UI-01 has no logo component; UI-04 reuses this one at 56 px):
     ```rust
     //! The Zenith mark: white glyph on the brand gradient tile (boards Main, 12).

     use ui::{Vector, VectorName, prelude::*};

     use crate::tokens as T;

     #[derive(IntoElement)]
     pub struct LogoMark {
         size: f32,
     }

     impl LogoMark {
         /// `size` in px: 22 in the title bar, 56 on the empty editor.
         pub fn new(size: f32) -> Self {
             Self { size }
         }
     }

     impl RenderOnce for LogoMark {
         fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
             div()
                 .flex_none()
                 .size(px(self.size))
                 // Board: rx 5 on a 24 px tile.
                 .rounded(px(self.size * 5. / 24.))
                 .flex()
                 .items_center()
                 .justify_center()
                 .bg(gpui::linear_gradient(
                     180.,
                     gpui::linear_color_stop(T::rgb(T::LOGO_DEEP), 0.),
                     gpui::linear_color_stop(T::rgb(T::AGENT), 1.),
                 ))
                 .child(
                     Vector::square(VectorName::ZedLogo, rems_from_px(self.size * 0.7))
                         .color(Color::Custom(gpui::white())),
                 )
         }
     }
     ```
     APIs: `gpui::linear_gradient` `crates/gpui/src/color.rs:865`, `linear_color_stop` `:893` (two stops only, as the splash does at `crates/zenith_splash/src/zenith_splash.rs:105-109`); `Vector::color` `crates/ui/src/components/image.rs:66`; `VectorName::ZedLogo` is the Zenith glyph (`assets/images/zed_logo.svg`, commit `057ee02022`). In `zenith_ui.rs` add `pub mod logo;` and `pub use logo::LogoMark;`.
  3. `crates/zenith_title_bar/Cargo.toml` `[dependencies]`: after `zenith_welcome.workspace = true` add `zenith_ui.workspace = true`.
  4. `zenith_title_bar.rs`: delete `fn show_mark` (lines 98-101) and its two tests `test_mark_hidden_under_islands_or_rails` and `test_mark_hidden_under_rails` (lines 327-338; they test the removed rule, so they go with it; this is not a weakened test, the behaviour is reversed on purpose by D4). In `project_badge` replace `let mark = show_mark(cx).then(|| Vector::square(VectorName::ZedLogo, rems_from_px(22_f32)));` with `let mark = zenith_ui::LogoMark::new(22.);` and `.children(mark)` with `.child(mark)`. Remove `Vector, VectorName` from the `ui::{..}` import if now unused, and `show_mark` from the `use super::{...}` list in the test module.
  5. Add the test (in `mod tests`):
     ```rust
     #[gpui::test]
     fn test_badge_comes_with_the_mark_under_rails(cx: &mut TestAppContext) {
         cx.update(|cx| {
             let store = settings::SettingsStore::test(cx);
             cx.set_global(store);
             cx.set_global(workspace::dock::RailsActive);
             cx.set_global(workspace::IslandsActive);
             // The mark is part of the badge group: no badge without it, none without the setting.
             assert!(super::project_badge("lumen-gallery", cx).is_some());
         });
     }
     ```
  6. Manual check (needs the app): close the threads sidebar (command palette: the action bound to `ToggleWorkspaceSidebar`, `crates/workspace/src/status_bar.rs`), then look at the title bar. Report whether a "2" badge is still there; do not fix it in this chunk.
- Tests: `test_setting_off_drops_the_badge` (existing, still passes), new test above. The existing title_bar tests run because `default.json` changed.
- Commit: `feat(zenith_title_bar): show the Zenith mark and one branch button`
- Done when: the running app shows mark + badge + name + one `main`.

### Chunk 2.2: Search box centred on the window

- Goal: the search box is window-centred above 1100 px and looks like the board.
- Files: EDIT `crates/zenith_title_bar/src/zenith_title_bar.rs`, EDIT `crates/title_bar/src/title_bar.rs` (1 changed line).
- Steps:
  1. (`zenith_ui` dependency already added in 2.1.)
  2. `title_bar.rs`, anchor (unique): `        children.push(zenith_title_bar::middle(&self.project, cx).into_any_element());` → `        children.push(zenith_title_bar::middle(&self.project, window, cx).into_any_element());` (`window` is the `&mut Window` parameter of `render`, `title_bar.rs:234`).
  3. `zenith_title_bar.rs`: imports: add `use gpui::{MouseButton, anchored, point};` (`anchored` `crates/gpui/src/elements/anchored.rs:39`), `use ui::utils::platform_title_bar_height;` (`crates/ui/src/utils/constants.rs:17`), `use zenith_ui::{KeyCap, tokens as T};`.
  4. Add constants above `middle`:
     ```rust
     /// Board: 340 × 28 search box (`--r-search` 7).
     const SEARCH_WIDTH: Pixels = px(340.);
     const SEARCH_HEIGHT: Pixels = px(28.);
     /// shortcut: fixed breakpoint, not the measured left group; below it the box is drawn in the row.
     pub const CENTRED_SEARCH_MIN_WIDTH: Pixels = px(1100.);
     ```
     (`Pixels` and `px` come from `ui::prelude::*`.)
  5. Replace `middle`:
     ```rust
     pub fn middle(project: &Entity<Project>, window: &Window, cx: &App) -> AnyElement {
         if !ZenithTitleBarSettings::get_global(cx).enabled {
             return Empty.into_any_element();
         }
         let search = cx
             .build_action("zenith_search::Toggle", None)
             .ok()
             .map(|action| search_box(action, cx));
         let viewport = window.viewport_size().width;
         let centred = viewport >= CENTRED_SEARCH_MIN_WIDTH;
         h_flex()
             .gap(px(2.))
             // Like upstream's left group (title_bar.rs:372): a click here must not start a window drag.
             .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
             .when_some(search, |this, search| {
                 if centred {
                     let top = (platform_title_bar_height(window) - SEARCH_HEIGHT) * 0.5;
                     this.child(
                         anchored()
                             .position(point((viewport - SEARCH_WIDTH) * 0.5, top))
                             .child(search),
                     )
                 } else {
                     this.child(search).child(div().w(px(10.)))
                 }
             })
             .child(run::run_controls(project, cx))
             .child(div().w(px(8.)))
             .child(agent_chip(project, cx))
             .child(div().w(px(4.)))
             .child(
                 IconButton::new("zenith-settings", IconName::Settings)
                     .icon_size(IconSize::Small)
                     .tab_index(0isize)
                     .tooltip(action_tooltip("Settings", Box::new(zed_actions::OpenSettings)))
                     .on_click(dispatch(Box::new(zed_actions::OpenSettings))),
             )
             .into_any_element()
     }
     ```
     Use `* 0.5`, not `/ 2.`: `Pixels / Pixels` returns `f32` (`crates/gpui/src/geometry.rs:2770`), `Mul<f32> for Pixels` is at `:2798`.
  6. In `search_box`: add `.tab_index(0isize)` on the `ButtonLike` (the anchored child is inside `middle`'s mouse-down guard, so it needs no guard of its own). Change: `.w(px(340.))` → `.w(SEARCH_WIDTH)`, `.h(px(28.))` → `.h(SEARCH_HEIGHT)`, `.rounded(px(7.))` → `.rounded(T::R_SEARCH)`, `.bg(colors.element_background)` → `.bg(T::rgb(T::BG_FIELD))`, placeholder `.text_size(px(12.5))` → `.text_size(rems(13. / 16.))` and `.text_color(colors.text_placeholder)` → `.text_color(colors.text_muted)`. Replace the whole hand-made cap `div()` (the child with `.child("⇧⇧")`) with `.child(KeyCap::new("⇧⇧"))`.
  7. Grep for other callers: `rg -n "zenith_title_bar::middle|middle\(" crates/title_bar crates/zenith_title_bar` must show only `title_bar.rs:377` and the definition.
- Tests (in `mod tests`, use `VisualTestContext`; copy the window setup of `run.rs` tests `async fn setup` at `run.rs:637`):
  - `test_search_box_is_window_centred`: open a 1600 × 900 window (`cx.add_window_view`, then `cx.simulate_resize(size(px(1600.), px(900.)))`, `crates/gpui/src/app/test_context.rs`), render a probe view `struct MiddleProbe(Entity<Project>)` whose `render` returns `middle(&self.0, window, cx)` (open it with `cx.add_window_view(|_, _| MiddleProbe(project.clone()))`; `zenith_search::Toggle` resolves because `zed_actions` declares it, `crates/zed_actions/src/lib.rs:1021-1034`), `cx.run_until_parked()`, read `cx.debug_bounds("zenith-search-everywhere-box")` (`crates/gpui/src/app/test_context.rs:1045`; add `.debug_selector(|| "zenith-search-everywhere-box".into())` to the inner `h_flex` in step 6: `debug_selector` is an `InteractiveElement` method, `crates/gpui/src/elements/div.rs:909`, so it goes on a `div`/`h_flex`, never on `Button`); assert `bounds.origin.x == px(630.)` and `bounds.size.width == px(340.)`.
  - `test_search_box_in_the_row_below_breakpoint`: same at 1000 × 700; assert `bounds.origin.x != px(330.)` (window centre − 170) and the box is left of the run configuration button (chunk 2.3 wraps that button in `div().debug_selector(|| "zenith-run-configuration".into())`; if 2.3 is not in yet, add that wrapper here); assert `search.right() <= run.left()`.
- Commit: `feat(zenith_title_bar): centre Search Everywhere on the window`
- Done when: at full width the box is centred on the window; resizing below 1100 px moves it into the row with no overlap.

### Chunk 2.3: Run widget idle look and keyboard reach

- Goal: board idle run widget; every Zenith title-bar control is in the Tab order.
- Files: EDIT `crates/zenith_title_bar/src/run.rs`, EDIT `crates/zenith_title_bar/src/zenith_title_bar.rs`.
- Steps:
  1. `run.rs` `run_controls`: read `let (label, running, is_debug, has_config)`: `has_config = model.selected_config().is_some()` (`run.rs:149`), `is_debug = model.selected_config().is_some_and(RunConfig::is_debug)` (`run.rs:51`).
  2. Wrap the `PopoverMenu` in `div().debug_selector(|| "zenith-run-configuration".into()).child(..)`. Configuration `Button`: add `.tab_index(0isize)` and `.start_icon(Icon::new(if is_debug { IconName::Debug } else { IconName::PlayOutlined }).size(IconSize::XSmall).color(Color::Muted))` (`start_icon` `crates/ui/src/components/button/button.rs:196`).
  3. Debug button: `.icon_color(Color::Success)`.
  4. Stop and Rerun: draw them only `when(running, ..)`: replace the two `.child(run_button("zenith-stop", ..))` and `.child(run_button("zenith-rerun", ..))` calls with one `.when(running, |this| this.child(..stop..).child(..rerun..))`. Keep the actions registered (`StopRun`, `RerunLast` stay reachable from the palette and keymap).
  5. `run_button`: add `.tab_index(0isize)`.
  6. `zenith_title_bar.rs` `agent_chip`: add `.tab_index(0isize)` to the `ButtonLike`.
- Tests: update `test_widget_shows_the_running_state` (`run.rs:755`) only if it asserted the Stop button while idle (read it first; if it does, add a new assertion instead of deleting: idle → `cx.debug_bounds("zenith-stop")` is `None`, running → `Some`). Wrap the stop button in `div().debug_selector(|| "zenith-stop".into()).child(..)` and the rerun button in `div().debug_selector(|| "zenith-rerun".into()).child(..)`. New test `test_stop_and_rerun_only_while_running`: model idle → no `zenith-stop`, no `zenith-rerun`; after `started(..)` (use the existing helper in `test_stop_is_enabled_only_while_something_runs`, `run.rs:719`) → both present.
- Commit: `feat(zenith_title_bar): idle run widget as the board, title bar controls in Tab order`
- Done when: idle shows `▷ Add Configuration… ▾  ▶ 🐞`; a running task adds ■ and ↻; Tab from the project name reaches search, configuration, ▶, 🐞, chip, ⚙.

### Chunk 2.4: Badge text size (and colour if Q2 = yes)

- Goal: badge letters 11 px; with Q2 = yes, one fill for every project.
- Files: EDIT `crates/zenith_title_bar/src/zenith_title_bar.rs`.
- Steps: in `badge`: `.text_size(rems_from_px(9.5_f32))` → `.text_size(rems_from_px(11.))`. Only if the owner answered Q2 "yes": in `project_badge` replace `let (initials, color) = switcher_rows::badge_for(&[badge_name(project_name)])?;` with `let initials = switcher_rows::initials(&[badge_name(project_name)])?; let color = zenith_ui::tokens::rgb(zenith_ui::tokens::BADGE_BG);` (the switcher keeps its colours).
- Tests: existing badge tests pass unchanged.
- Commit: `feat(zenith_title_bar): badge letters at 11 px`
- Done when: "LG" reads at the board size.

### Chunk 2.5 (BUILT 2026-12-07, owner chose 42): 42 px title bar

- Files: EDIT `crates/ui/src/utils/constants.rs` (1 line), EDIT `crates/zed/src/zed.rs` (1 line).
- Steps: `constants.rs` anchor `    (1.75 * window.rem_size()).max(px(40.))` → `    (1.75 * window.rem_size()).max(px(42.))`. `zed.rs` anchor `            traffic_light_position: Some(point(px(9.0), px(12.0))),` → `px(13.0)` for y (lights stay centred: (42 − 16) / 2).
- Tests: `cargo nextest run -p ui -p title_bar -p workspace`.
- Commit: `feat(ui): 42 px title bar as the design board`

## 6. Upstream hooks

| File | Anchor line | Inserted / changed | Why not in a zenith crate |
|---|---|---|---|
| `crates/title_bar/src/title_bar.rs` | `children.push(zenith_title_bar::middle(&self.project, cx).into_any_element());` | same line with `window, ` added | existing hook; `middle` needs the viewport width |
| `assets/settings/default.json` | `"show_worktree_name": true,` | `false` | upstream default |
| optional `crates/ui/src/utils/constants.rs` | `.max(px(40.))` | `.max(px(42.))` | height is computed upstream |
| optional `crates/zed/src/zed.rs` | `traffic_light_position: Some(point(px(9.0), px(12.0))),` | `px(13.0)` | window options are upstream |

Total: 2 (4 with 2.5).

## 7. Visual acceptance

Screenshot of the running app at 1568 × 930 next to `Main.png` (render: see PLAN-GUIDE) and `12-empty-editor.png`:
- [ ] Mark 22 px, then badge 20 px (letters 11 px bold white), name, ▾. No "Search threads…" box (if Q1 = hide).
- [ ] Branch `main` once, with ▾.
- [ ] Search box 340 × 28, fill #31343a, placeholder #b4b7be 13 px, cap `⇧⇧`; its centre within 2 px of the window centre (at 1568 px: box from 614 to 954).
- [ ] Idle: `▷ Add Configuration… ▾`, green ▶, green 🐞, no ■ or ↻.
- [ ] Chip "Agents" (orange 14 % pill, 26 px), 8 px after 🐞; ⚙ 4 px after the chip.
- [ ] Window drag still works on empty title-bar space; clicking the search box does not drag.
- [ ] Keyboard walk: click the project name, then Tab: branch → (Restricted Mode pill if shown) → search → configuration → ▶ → 🐞 → chip → ⚙. Each shows a focus indication; Enter on search opens Search Everywhere; Enter on ▶ runs.
- [ ] Resize to 1050 px: the box moves into the row, nothing overlaps.

## 8. Risks and pitfalls

- A 6th title-bar section panics (`ArrayVec<_, 5>`, `title_bar.rs:254`). Do not push a new child in `title_bar.rs`; everything goes inside `middle`.
- `anchored()` without `.position(..)` places the child where it is rendered (`Placement::InPlace`); you must call `.position`.
- Do not wrap the anchored search in `deferred(..)`: it would paint over popovers (the branch picker opens below it).
- Window drag: without the `on_mouse_down` stop, a click on the search box can start a window move on macOS (`platform_title_bar.rs:259-270`).
- `default.json` changed: run `-p title_bar` tests; if an upstream title_bar test assumed the worktree button, stop and report (do not edit it).
- Fullscreen on macOS: the row loses the 71 px traffic-light padding, the anchored box stays window-centred (correct).
- `UI-50` adds a popover around `agent_chip`; if it landed first, keep its wrapper and add `.tab_index(0isize)` to the inner `ButtonLike`.

## 9. Builder prompt (paste-ready)

```
You are a Rust/GPUI engineer on Zenith, a fork of the Zed editor.
Repo: /Users/radiustheme/GithubRepos/zed. Branch: create `ui/02-title-bar` from `develop`.
Plan: /private/tmp/claude-501/-Users-radiustheme-GithubRepos-zenith/a39798fb-dce7-41b3-a77c-6b4f64884a39/scratchpad/ui-plans/UI-02-title-bar.md. Do Chunk 2.1 now (repeat this prompt for chunk 2.2, 2.3, 2.4; 2.5 only if the owner said "42").
Fork rules:
- New code goes in crates/zenith_* only. Upstream files: only the lines listed in plan §6, nothing else.
- Any source edit: README.md must start with the `> [!IMPORTANT]` review line (add it if missing; never remove it).
- Nothing user-visible says "Zed" (except About credit and "Zed Agent").
- Title bar: Zenith UI is ONE section; never push another child in title_bar.rs.
- Keymaps only in assets/keymaps/zenith.json. default.json changed => run the touched crates' tests.
- Conventional commits (`feat(zenith_title_bar): ...`).
Gates (run unpiped, report each exit code):
  export CARGO_INCREMENTAL=0 DEVELOPER_DIR=/Applications/Xcode-27.2.0.app/Contents/Developer CARGO_TARGET_DIR=/Users/radiustheme/GithubRepos/zed/target
  df -h ~   (stop if < 30 GiB free)
  cargo check -p zenith
  cargo nextest run -p zenith_title_bar -p title_bar
  cargo clippy -p zenith_title_bar -p title_bar --tests -- -D warnings
If an API in the plan does not compile, stop and report the error; do not guess another API.
Never push. Never edit upstream files beyond plan §6. Never delete, skip or weaken a test (the two show_mark tests removed in 2.1 are the only planned removals).
Report: files changed, each gate command with exit code, which §7 items need a screenshot from the owner.
```

## 10. Open questions for the owner

1. **Threads sidebar** (DECIDED 2026-12-07: `auto_open` false, built as 2.6) ("Search threads…" left of the rail, opens by itself when a folder opens). Hide it by default (`agent.threads_sidebar.auto_open` false; costs 1 line in `default.json` and 2 expected values in the upstream test `agent_settings.rs:1181,1194`) or keep upstream's behaviour? Recommendation: auto_open false; the sidebar stays one shortcut away.
2. **Badge colour.** Boards use one fill (`--badge-bg` #4a5b8c) for every project; the code colours by project name (helps tell windows apart, as PhpStorm does). Recommendation: keep per-project colours.
3. **Height 42 vs 40.** DECIDED 2026-12-07: 42 (chunk 2.5 built).
4. **Empty run widget label**: "Add Configuration…" (PhpStorm, today) or "Run configuration" (board 12)? Recommendation: keep "Add Configuration…".
5. **Zenith mark** back in the title bar (D4, boards) while rails are on? Recommendation: yes.
6. **User menu / avatar** (upstream, right end): not on the board. Hide with `title_bar.show_user_menu` false? Recommendation: keep; it is the only sign-in entry for Zed Agent.
