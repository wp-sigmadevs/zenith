# UI-04: Editor chrome: tabs, breadcrumbs, empty editor

| | |
|---|---|
| Boards | v3 `g1-shell/12-empty-editor.html` (+ `.png`); orig `claude-design/Main.dc.html` (tab bar, breadcrumb row); chrome rules `claude-design-v3/BOARD-GUIDE.md` rule 2 |
| Feature plan | project-docs/plan/14-ui-toolbar.md (🟨), project-docs/plan/44-phpstorm-parity-round1.md R1 (empty editor), items 15/16, R16 (pinned row); plan 34 Live check 2026-11-27 |
| Depends on | UI-00 (0.1 tokens, 0.2 Zenith Dark), UI-01 (1.1 `KeyCaps`, `keycaps::keystroke_glyphs`, `FocusRingExt`), UI-02 chunk 2.1 (`zenith_ui::LogoMark`). UI-03 chunk 3.2 adds `zenith_ui` to `crates/workspace/Cargo.toml`; if UI-03 has not landed, chunk 4.2 adds that line. |
| Tier | T1 |
| Size | M, 4 chunks (one gated), about 8 builder-hours |
| Upstream lines | 2 changed in `crates/ui/src/components/tab.rs` (`:80`, `:84`, each `+ zenith_tab_extra(cx)`) + a block appended there; 1 Zenith line changed in `pane.rs`; the Zenith empty-pane block in `pane.rs` shrinks from about 90 lines to about 15; gated chunk 4.4: 2 lines in `default.json` + 1 line and a 6-line appended block in `toolbar.rs` |
| Crates | `zenith_ui` (new module `empty_editor`), upstream `ui` (tab height), `workspace` (pane Zenith block, toolbar) |

Fork @ `e18075c028`, branch `develop`. Paths relative to `/Users/radiustheme/GithubRepos/zed`.

## 1. Target (what the board shows)

**Tab bar** (`.tabs`): 36 px (`--h-tab`). Tab: padding 0 14, gap 8, file icon, name 13 px `--text-2`. Active tab: fill `--tab-active` #233558, name `--text` 600, 2 px `--accent` #538af9 line at the bottom. Main board: × on the active tab, git colour on names (AssetsTest.php green), orange ● for agent-pending (Rest.php), "···" at the right end.

**Breadcrumb row** (`.crumb`, Main): 28 px (`--h-crumb`) under the tabs, fill `--bg-editor`, padding 0 12, gap 6, 12 px `--text-3`, separators ›, last segment `--text`: `lumen-gallery › includes › Core › Assets.php › Assets › enqueue()`.

**Empty editor** (board 12, `.empty`): centred column, gap 22, fill `--bg-editor`:
1. Logo 56 px gradient tile.
2. "No file is open", 16 px (`--fs-title`) 600 `--text`.
3. List 420 px wide, rows 2 px apart. Row (`.hrow`): 32 px, radius 6, padding 0 10, gap 12; icon 16 px `--text-2`; name 13 px `--text`, flex 1; key caps right (4 px apart). Rows: Search Everywhere `⇧ ⇧`, Go to File `⇧ ⌘ O`, Recent Files `⌘ E`, Open Project `⌘ O`.
4. Tip: ⓘ "Drop a file here to open it", 12 px `--text-3`.

States: hover (fill `--hover`, name 600); keyboard focus (2 px `--accent` ring, inset 1 px, plus the hover fill); every row is a button (Enter or click runs it), Tab order top to bottom; no project open ("No project open", Go to File hidden); compact empty pane after a split (pane under 360 px).

Decoration only: the sample project names, the "hover + :focus-visible" and "compact" labels on the cards, and the card note "Go to File is hidden until a project is open."

## 2. Today (verified in code)

| Element | Status | Where | Gap |
|---|---|---|---|
| Tab bar height | PARTIAL | `crates/ui/src/components/tab.rs:79-85` `content_height` = Base32 − 1, `container_height` = Base32 (32 px); used by `crates/ui/src/components/tab_bar.rs:100`, `crates/workspace/src/pane.rs:3729` | Board 36. |
| Active tab fill | BUILT | `tab.rs:118-122` `tab_active_background` (= `--tab-active`, UI-00 §4.1) | |
| Active tab line | PARTIAL | `pane.rs:2937-2940` (islands only), `zenith_active_tab_line` `pane.rs:10109-10117` colour `text_accent` (#71a1fe) | Board `--accent` = `border_focused` / `icon_accent` (#538af9). |
| Active tab name 600 | OUT | label comes from each item's `tab_content` | Accepted deviation (would touch every item type). |
| Tab left padding 12 px, empty start slot | BUILT | `tab.rs:128-150` (Zenith lines) | Board 14: accepted (plan 44 item 16 chose 12). |
| File icons, git colours | BUILT | `assets/settings/default.json:1537-1544` `tabs.git_status`, `file_icons` | |
| Close button | PARTIAL | `default.json:1553` `"show_close_button": "hover"` | Live check: "no tab close buttons shown". Main shows × on the active tab; board 21 on all tabs. §10 Q2. |
| Agent-pending ● | OUT | UI-51 / plan 23 | |
| "···" and extras at the tab bar end | BUILT | `crates/zenith_rails/src/tab_bar_end.rs` | |
| Pinned tabs in a separate row | BUILT | owner 2026-11-29, `tab_bar.show_pinned_tabs_in_separate_row` true | |
| Tab bar fill | DIFFERS (UI-00) | UI-00 maps `tab_bar.background` → `--bg-editor` | Board `.tabs` uses `--bg-window`. UI-00's mapping wins; §10 Q4. |
| Breadcrumb row | MISSING by choice | `default.json:617-618` `toolbar.breadcrumbs` false: "the path lives in the bottom navigation bar" (`crates/zenith_navbar`, plan 14) | Board wants the row. Owner §10 Q1 (Live check: "owner decides breadcrumbs placement"). |
| Breadcrumb look | PARTIAL | `crates/editor/src/element.rs:7209 render_breadcrumb_text` (muted text, `›` in `Color::Placeholder` at `:7262`); toolbar padding `crates/workspace/src/toolbar.rs:122` `py(Base06)` (row ≈ 34 px) | 28 px needs a toolbar padding hook (gated chunk 4.4). |
| Empty editor hints | PARTIAL | inline Zenith block in `pane.rs:4651-4732` (commit `60cd0d790a`): 4 rows, `Label` + shortcut text from `keystroke_text_for`, `role(Button)` + `aria_label`, hover fill, `w(rems(19.))` | No logo, no title, no icons, no key caps, no tip, rows not in the Tab order (no `tab_index`), no focus ring, no Enter handling. |
| No project open | DIFFERS | `pane.rs:4734-4742` shows upstream `WelcomePage` when the project has no worktrees | UI-08 owns the welcome page. §10 Q3. |
| Compact pane under 360 px | OUT | GPUI has no container query; the pane does not know its width during render | §10 Q5. |

## 3. Decisions

- **D1. Move the empty editor into `zenith_ui::EmptyEditor`.** The pane keeps one Zenith call that builds the rows (actions are known only in `workspace`). This shrinks the upstream diff in `pane.rs` and lets `zenith_ui` test it. Rejected: keep growing the inline block (90 lines of fork code inside upstream `Pane::render`, merge pain).
- **D2. Rows are focusable buttons**: `tab_index(0)`, `FocusRingExt::focus_ring_inset`, click and `menu::Confirm` both dispatch the row's action (UI-01 D5 pattern). `Role::Button`, label "Search Everywhere, Double Shift" as today (`spoken_shortcut`, `pane.rs:10087`).
- **D3. Key caps from the real binding**, all keystrokes of it (so `shift shift` shows ⇧ ⇧), glyphs from UI-01 `keycaps::keystroke_glyphs`; fallback glyphs when unbound (as today's fallbacks `pane.rs:4660-4705`).
- **D4. Tab height 36 px only while islands are on (32 px otherwise).** `ui` cannot see Zenith globals, so `Tab` reads a `ui::TallTabs` global (`crates/ui/src/components/tab.rs`, appended block at `:248`). `zenith_rails` sets it with the islands layout (`crates/zenith_rails/src/zenith_rails.rs:49`). The two upstream lines in `Tab` (`:80`, `:84`) add `+ zenith_tab_extra(cx)`, which is 4 px with the global and 0 without. Terminal and debugger tab bars share `Tab`, so they follow the same switch. Owner decision (2026-12-01). Rejected: unconditional 36 px (breaks the non-islands layout); a Zenith wrapper around `Tab` (every caller in `pane.rs` would change).
- **D5. Active line colour = `border_focused`** (`--accent` per UI-00-01-NAMES).
- **D6. Breadcrumb row only after the owner says yes (Q1).** The navbar (status bar) and the breadcrumb row show the same path; the chunk turns on the row and turns the navbar off by default, both reversible in settings.
- **D7. No project open keeps the welcome page** until UI-08 decides; `EmptyEditor` already supports `no_project` (title "No project open", Go to File left out) so UI-08 can switch to it with one argument.

## 4. Design → code mapping

| Board element | GPUI building block | Theme key / token | Size |
|---|---|---|---|
| Tab bar | upstream `TabBar` / `Tab` | `c.tab_bar_background` (UI-00) | `Tab::container_height` 36 |
| Active line | `zenith_active_tab_line` (`pane.rs:10109`) | `c.border_focused` | 2 px |
| Breadcrumbs | upstream toolbar + `Breadcrumbs` | `c.toolbar_background` (= `--bg-editor`) | 28 (gated) |
| Logo | `zenith_ui::LogoMark::new(56.)` (UI-02 2.1) | gradient `T::LOGO_DEEP` → `T::AGENT` | 56 |
| Title | `Label` `LabelSize::Custom(T::FS_TITLE)` semibold | `c.text` | 16 |
| Row | `h_flex().id(..)` + `FocusRingExt::focus_ring_inset` | hover `c.element_hover`; icon `Color::Muted`; name `c.text` | h 32, r `T::R_CTL`, px 10, gap 12 |
| Key caps | `zenith_ui::KeyCaps::new(glyphs)` | UI-01 | h 18 |
| Tip | `Icon::new(IconName::Info)` + `Label` `T::FS_SMALL` | `Color::Placeholder` | 12 |

## 5. Build chunks

Gates (unpiped, check exit codes):
```
export CARGO_INCREMENTAL=0 DEVELOPER_DIR=/Applications/Xcode-27.2.0.app/Contents/Developer CARGO_TARGET_DIR=/Users/radiustheme/GithubRepos/zed/target
df -h ~            # stop if less than 30 GiB free
cargo check -p zenith
cargo nextest run -p <crates of the chunk>
cargo clippy -p <crates of the chunk> --tests -- -D warnings
```

### Chunk 4.1: 36 px tabs, accent line

- Goal: tab bar 36 px; active line in `--accent`.
- Files: EDIT `crates/ui/src/components/tab.rs`, `crates/workspace/src/pane.rs` (Zenith lines only).
- Steps:
  1. `tab.rs` anchor `        DynamicSpacing::Base32.px(cx) - px(1.)` → `        DynamicSpacing::Base32.px(cx) + px(3.)` (content 35). Anchor (the next fn body) `        DynamicSpacing::Base32.px(cx)` inside `pub fn container_height` → `        DynamicSpacing::Base32.px(cx) + px(4.)` (36). Add above `content_height` the comment line `    // Zenith: 36 px tab bar (design board --h-tab).` only if you can do it inside the same hunk; otherwise skip the comment.
  2. `pane.rs` in `fn zenith_active_tab_line` (`pane.rs:10109`): `.bg(cx.theme().colors().text_accent)` → `.bg(cx.theme().colors().border_focused)`.
- Tests: `pane.rs` `mod zenith_tests` (`pane.rs:10247`), add:
  ```rust
  #[gpui::test]
  fn test_tab_bar_is_36_px(cx: &mut TestAppContext) {
      cx.update(|cx| {
          let store = SettingsStore::test(cx);
          cx.set_global(store);
          theme_settings::init(theme::LoadThemes::JustBase, cx);
          assert_eq!(ui::Tab::container_height(cx), gpui::px(36.));
      });
  }
  ```
- Gates: `cargo nextest run -p ui -p workspace -p zenith_rails` (tab bar end tests measure the end slot; if one fails on a height, stop and report).
- Commit: `feat(ui): 36 px editor tabs, accent line under the active tab`
- Done when: tab bar is 36 px; the active line is #538af9.

### Chunk 4.2: `zenith_ui::EmptyEditor`

- Goal: the board's empty editor as a kit component, tested in isolation.
- Files: NEW `crates/zenith_ui/src/empty_editor.rs`; EDIT `crates/zenith_ui/src/zenith_ui.rs`.
- Steps:
  1. `zenith_ui.rs`: `pub mod empty_editor;` and `pub use empty_editor::{EmptyEditor, HintRow};`.
  2. `empty_editor.rs`:
     ```rust
     //! Empty editor pane (board 12, plan 44 R1): logo, title, hint rows, drop tip.

     use std::rc::Rc;

     use gpui::{Action, ElementId, FontWeight, SharedString};
     use ui::{Icon, IconName, IconSize, prelude::*};

     use crate::{FocusRingExt, KeyCaps, keycaps::keystroke_glyphs, tokens as T};

     pub struct HintRow {
         pub label: SharedString,
         pub icon: IconName,
         pub action: Box<dyn Action>,
         /// Glyphs shown when the action has no binding, e.g. `["⇧", "⇧"]`.
         pub fallback: Vec<SharedString>,
         /// What a screen reader says after the label, e.g. "Double Shift".
         pub spoken: SharedString,
     }

     #[derive(IntoElement)]
     pub struct EmptyEditor {
         no_project: bool,
         rows: Vec<HintRow>,
     }

     impl EmptyEditor {
         pub fn new(rows: Vec<HintRow>) -> Self { Self { no_project: false, rows } }
         /// "No project open"; the caller leaves Go to File out of `rows`.
         pub fn no_project(mut self, no_project: bool) -> Self { self.no_project = no_project; self }
     }

     /// Every keystroke of the action's binding as glyphs (`shift shift` → ⇧ ⇧).
     pub fn binding_glyphs(action: &dyn Action, window: &Window) -> Option<Vec<SharedString>> {
         let binding = window.highest_precedence_binding_for_action(action)?;
         Some(binding.keystrokes().iter().flat_map(keystroke_glyphs).collect())
     }
     ```
     `RenderOnce::render(self, window, cx)`:
     ```rust
     let colors = cx.theme().colors();
     v_flex()
         .size_full()
         .items_center()
         .justify_center()
         .gap(px(22.))
         .child(crate::LogoMark::new(56.))
         .child(
             Label::new(if self.no_project { "No project open" } else { "No file is open" })
                 .size(LabelSize::Custom(T::FS_TITLE))
                 .weight(FontWeight::SEMIBOLD),
         )
         .child(
             v_flex().w(px(420.)).gap(px(2.)).role(gpui::Role::List).children(
                 self.rows.into_iter().enumerate().map(|(ix, row)| {
                     let keys = binding_glyphs(row.action.as_ref(), window).unwrap_or(row.fallback);
                     let action: Rc<dyn Action> = Rc::from(row.action);
                     let on_click = { let a = action.clone(); move |_: &gpui::ClickEvent, w: &mut Window, cx: &mut App| w.dispatch_action(a.boxed_clone(), cx) };
                     let on_confirm = { let a = action.clone(); move |_: &menu::Confirm, w: &mut Window, cx: &mut App| w.dispatch_action(a.boxed_clone(), cx) };
                     h_flex()
                         .id(ElementId::from(("zenith-empty-hint", ix)))
                         .debug_selector(move || format!("zenith-empty-hint-{ix}"))
                         .role(gpui::Role::Button)
                         .aria_label(format!("{}, {}", row.label, row.spoken))
                         .tab_index(0isize)
                         .focus_ring_inset(cx)
                         .h(px(32.))
                         .px(px(10.))
                         .gap(px(12.))
                         .rounded(T::R_CTL)
                         .cursor_pointer()
                         .hover(|s| s.bg(colors.element_hover))
                         .group(format!("zenith-empty-hint-{ix}"))
                         .child(Icon::new(row.icon).size(IconSize::Small).color(Color::Muted))
                         .child(div().flex_1().child(Label::new(row.label).size(LabelSize::Custom(T::FS_BASE))))
                         .child(KeyCaps::new(keys))
                         .on_click(on_click)
                         .on_action(on_confirm)
                 }),
             ),
         )
         .child(
             h_flex()
                 .gap(px(6.))
                 .child(Icon::new(IconName::Info).size(IconSize::XSmall).color(Color::Placeholder))
                 .child(Label::new("Drop a file here to open it").size(LabelSize::Custom(T::FS_SMALL)).color(Color::Placeholder)),
         )
     ```
     Notes: `debug_selector` must come after `id` on an `InteractiveElement` (`crates/gpui/src/elements/div.rs:909`). `Rc<dyn Action>` from `Box<dyn Action>`: `Rc::from(box)` works for unsized types. `boxed_clone` is on `dyn Action` (`gpui` `Action` trait). The semibold-on-hover name (board) is skipped: GPUI `Label` has no group-hover weight; accepted. If `focus_ring_inset` needs the element to have `track_focus`, follow UI-01's `ZButton` (chunk 1.2) exactly for the focusable outer element. Check `keystroke_glyphs` takes `&KeybindingKeystroke` and `binding.keystrokes()` yields `&KeybindingKeystroke` (`crates/gpui/src/keymap/binding.rs:127`); if not, stop and report.
- Tests (`empty_editor.rs` `#[cfg(test)] mod tests`; settings init per ERRATA 1; bind `enter` to `menu::Confirm` with `cx.bind_keys([KeyBinding::new("enter", menu::Confirm, None)])` as UI-01 does):
  - `test_rows_render_in_order`: four rows with test actions (declare `gpui::actions!(empty_editor_test, [A, B, C, D]);`); assert `cx.debug_bounds("zenith-empty-hint-0..3")` exist and their `origin.y` increase by 34 (32 + 2).
  - `test_click_dispatches_the_row_action`: a root view with `.on_action(|_: &B, ..| counter += 1)` around `EmptyEditor`; `cx.simulate_click(bounds_of_row_1.center(), Modifiers::default())` → counter == 1.
  - `test_enter_on_focused_row_dispatches_once`: focus row 2 via `window.focus_next(cx)` three times from a focusable sibling before the editor (ERRATA 4: focus tests need a sibling); `cx.simulate_keystrokes("enter")` then `cx.simulate_event(gpui::KeyUpEvent { keystroke: gpui::Keystroke::parse("enter").unwrap() })` (ERRATA 3) → counter for C == 1 (not 2).
  - `test_no_project_title`: `EmptyEditor::new(vec![]).no_project(true)` renders "No project open" (assert via `cx.debug_bounds` on a `debug_selector("zenith-empty-title")` you put on the title wrapper `div`).
  - `test_binding_glyphs_double_shift`: bind `KeyBinding::new("shift shift", A, None)`; `binding_glyphs(&A, window) == Some(vec!["⇧".into(), "⇧".into()])`.
- Gates: `-p zenith_ui`.
- Commit: `feat(zenith_ui): empty editor component`
- Done when: tests pass; nothing is wired yet.

### Chunk 4.3: Pane uses `EmptyEditor`

- Goal: the running app shows board 12's empty pane.
- Files: EDIT `crates/workspace/src/pane.rs` (Zenith block only), `crates/workspace/Cargo.toml` (only if UI-03 3.2 has not added `zenith_ui.workspace = true`).
- Steps:
  1. `pane.rs`, inside `} else if has_worktrees {` (`pane.rs:4651`): replace everything from `let shortcut_for = |action: &dyn Action, fallback: &'static str| {` down to the end of `placeholder.items_center().child(v_flex().w(rems(19.)) ... )` (the expression that ends just before `} else {` at `pane.rs:4733`) with:
     ```rust
     let mac = cfg!(target_os = "macos");
     let glyphs = |keys: &[&'static str]| keys.iter().map(|k| SharedString::from(*k)).collect::<Vec<_>>();
     let row = |label: &'static str, icon, action: Box<dyn Action>, mac_keys: &[&'static str], other_keys: &[&'static str], spoken: &'static str| zenith_ui::HintRow {
         label: label.into(),
         icon,
         action,
         fallback: glyphs(if mac { mac_keys } else { other_keys }),
         spoken: spoken.into(),
     };
     placeholder.child(zenith_ui::EmptyEditor::new(vec![
         row("Search Everywhere", IconName::MagnifyingGlass, Box::new(zed_actions::zenith_search::Toggle), &["⇧", "⇧"], &["Shift", "Shift"], "Double Shift"),
         row("Go to File", IconName::File, Box::new(zed_actions::zenith_search::GoToFile), &["⇧", "⌘", "O"], &["Ctrl", "Shift", "N"], "Shift Command O"),
         row("Recent Files", IconName::HistoryRerun, Box::new(zed_actions::zenith_search::RecentFiles), &["⌘", "E"], &["Ctrl", "E"], "Command E"),
         row("Open Project", IconName::Folder, Box::new(crate::Open::default()), &["⌘", "O"], &["Ctrl", "O"], "Command O"),
     ]))
     ```
     Icon names must exist in `crates/icons/src/icons.rs`: `MagnifyingGlass`, `File`, `Folder` exist; for Recent Files use the first that exists of `HistoryRerun`, `Clock`, `ZenithClock` (`rg -n "    HistoryRerun,|    Clock," crates/icons/src/icons.rs`); write the one you found, do not add an icon.
  2. `spoken_shortcut` (`pane.rs:10087`) and its test (`pane.rs:5220-5226`) become unused: keep both (removing a test needs the owner); add `#[allow(dead_code)]` above `fn spoken_shortcut` only if clippy fails with `dead_code`. Better: use it: build `spoken` for the bound case as `spoken_shortcut(&keys.join(""))` is not needed; keep the fixed strings above.
  3. If `crates/workspace/Cargo.toml` has no `zenith_ui.workspace = true`, add it after `zed_actions.workspace = true`.
- Tests: in `pane.rs` `mod zenith_tests` add `test_empty_pane_shows_hints`: as `active_tab_line` setup but with a project that has a worktree (`FakeFs` with `fs.insert_tree("/root", json!({"a.php": ""}))` and `Project::test(fs, ["/root".as_ref()], cx)`) and no item; `cx.run_until_parked()`; assert `cx.debug_bounds("zenith-empty-hint-0").is_some()` and `"zenith-empty-hint-3"` is some, `"zenith-empty-hint-4"` is none.
- Gates: `-p workspace -p zenith_ui`.
- Commit: `feat(workspace): empty editor from zenith_ui (board 12)`
- Done when: a project with no open file shows the logo, "No file is open", four rows with key caps, the drop tip; Tab moves through the rows with a ring; Enter runs the row.

### Chunk 4.4 (gated: only if the owner answers Q1 "board"): Breadcrumb row instead of the status-bar navbar

> Replaced 2026-12-26 by S4 in `feedback/2026-12-24-shared-look-plan.md` (built). Do not run the steps below.

- Files: EDIT `assets/settings/default.json` (2 lines), `crates/workspace/src/toolbar.rs` (1 line + appended block).
- Steps:
  1. `default.json` anchor `    // Whether to show breadcrumbs. Off by default in Zenith: the path lives in the bottom navigation bar.` → `    // Whether to show breadcrumbs (Zenith: the row under the tabs, as the design board).`; next line `    "breadcrumbs": false,` → `    "breadcrumbs": true,`. In the `"navbar": {` block of `"zenith"` (`default.json:3072`): `      "enabled": true,` → `      "enabled": false,` (the navbar stays available in settings and the Tools menu).
  2. `toolbar.rs` anchor `            .py(DynamicSpacing::Base06.rems(cx))` → `            .py(zenith_toolbar_py(cx))`. Append at the end of the file:
     ```rust
     // Zenith: 28 px breadcrumb row (design board --h-crumb) under islands.
     fn zenith_toolbar_py(cx: &App) -> gpui::DefiniteLength {
         if cx.has_global::<crate::IslandsActive>() {
             px(3.).into()
         } else {
             DynamicSpacing::Base06.rems(cx).into()
         }
     }
     ```
     (`App` and `px` are in scope through `ui::prelude::*` in `toolbar.rs`; check the file's imports and add `use gpui::App;` only if the compiler asks.)
- Tests: `default.json` changed → `cargo nextest run -p workspace -p breadcrumbs -p editor -p zenith_navbar -p search`. If an upstream test asserts `toolbar.breadcrumbs` false/true, stop and report.
- Commit: `feat(workspace): breadcrumb row under the tabs by default (board)`
- Done when: a 28 px row with `project › folder › file › Class › method` sits under the tabs; the status bar no longer shows the path.

## 6. Upstream hooks

| File | Anchor line | Inserted / changed | Why not in a zenith crate |
|---|---|---|---|
| `crates/ui/src/components/tab.rs` | `DynamicSpacing::Base32.px(cx) - px(1.)` | `+ zenith_tab_extra(cx)` (4 px only with `TallTabs`) | tab height is upstream's `Tab` |
| `crates/ui/src/components/tab.rs` | `DynamicSpacing::Base32.px(cx)` in `container_height` | `+ zenith_tab_extra(cx)` | same |
| `crates/workspace/src/pane.rs` (Zenith fn) | `.bg(cx.theme().colors().text_accent)` | `border_focused` | existing Zenith fn |
| `crates/workspace/src/pane.rs` (Zenith block) | `let shortcut_for = |action: &dyn Action, fallback: &'static str| {` … | replaced by the `EmptyEditor` call (about −75 lines) | existing Zenith block; actions live in `workspace` |
| gated `assets/settings/default.json` | `"breadcrumbs": false,` / navbar `"enabled": true,` | `true` / `false` | upstream defaults |
| gated `crates/workspace/src/toolbar.rs` | `.py(DynamicSpacing::Base06.rems(cx))` | `.py(zenith_toolbar_py(cx))` + appended fn | toolbar padding is upstream |

New upstream lines: 2 (4.1) + 0 net in 4.3; gated 4.4: 3 + appended block.

## 7. Visual acceptance

Against `12-empty-editor.png` and `Main.png`, app at 1568 × 930:
- [ ] Tab bar 36 px; active tab fill #233558 with a 2 px #538af9 line; file icons; git colours.
- [ ] Open a project, close all tabs: logo 56 px gradient tile, "No file is open" 16 px semibold, 4 rows 420 px wide × 32 px, 2 px apart, icons left, key caps right (`⇧ ⇧`, `⇧ ⌘ O`, `⌘ E`, `⌘ O`), "ⓘ Drop a file here to open it" below.
- [ ] Hover a row: #ffffff14 fill. Click Go to File: Search Everywhere opens on Files.
- [ ] Keyboard: focus the pane, Tab: Search Everywhere → Go to File → Recent Files → Open Project, each with a 2 px inset ring; Enter runs the focused row once.
- [ ] Drag a file from Finder onto the empty pane: it opens.
- [ ] (4.4 only) 28 px breadcrumb row under the tabs; status bar shows no path.

## 8. Risks and pitfalls

- `Tab::container_height` is used by `pane.rs:3729` and `tab_bar.rs:100`; terminal and debugger tab bars also grow to 36. Run `-p workspace -p zenith_rails -p terminal_view` if a test there measures tab bars.
- Do not move `EmptyEditor` into `workspace`; `workspace` only builds the rows. Do not make `zenith_ui` depend on `workspace` or `zed_actions` (cycle risk, UI-01 D1).
- Enter double-fire: GPUI fires a click on Enter key-up and the base keymap sends `menu::Confirm` on key-down (UI-01 R2). The test `test_enter_on_focused_row_dispatches_once` decides; if it counts 2, drop the `on_click` key-up path the way UI-01 chunk 1.2 resolves it (copy that solution, do not invent one).
- `default.json` (4.4) changes need the touched crates' tests; navbar off changes the status bar for every user (owner decision).
- The pane is re-rendered often; `EmptyEditor` allocates 4 rows per frame only when no item is open: fine.

## 9. Builder prompt (paste-ready)

```
You are a Rust/GPUI engineer on Zenith, a fork of the Zed editor.
Repo: /Users/radiustheme/GithubRepos/zed. Branch: create `ui/04-editor-chrome` from `develop`.
Plan: /private/tmp/claude-501/-Users-radiustheme-GithubRepos-zenith/a39798fb-dce7-41b3-a77c-6b4f64884a39/scratchpad/ui-plans/UI-04-editor-chrome.md. Do Chunk 4.1 now (repeat for 4.2, 4.3; 4.4 only if the owner said "board" to Q1). UI-00 0.1, UI-01 1.1 and UI-02 2.1 (LogoMark) must be merged first.
Fork rules:
- New code in crates/zenith_* only. Upstream files: only the lines and Zenith blocks in plan §6.
- Any source edit: README.md must start with the `> [!IMPORTANT]` review line (add if missing, never remove).
- Nothing user-visible says "Zed".
- Keymaps only in assets/keymaps/zenith.json. default.json changed => run the touched crates' tests.
- New non-test fork code: `cargo check -p zenith` must pass.
- Conventional commits.
Gates (unpiped, report exit codes):
  export CARGO_INCREMENTAL=0 DEVELOPER_DIR=/Applications/Xcode-27.2.0.app/Contents/Developer CARGO_TARGET_DIR=/Users/radiustheme/GithubRepos/zed/target
  df -h ~   (stop if < 30 GiB free)
  cargo check -p zenith
  cargo nextest run -p <crates named in the chunk>
  cargo clippy -p <crates named in the chunk> --tests -- -D warnings
If an API in the plan does not compile, stop and report; do not guess.
Never push. Never edit upstream code beyond plan §6. Never delete, skip or weaken a test.
Report: files changed, gate commands with exit codes, §7 items that need the owner's screenshot.
```

## 10. Open questions for the owner

1. **Breadcrumbs placement.** Board: a 28 px row under the tabs. Today: the path is in the status-bar navbar (plan 14, PhpStorm New UI default). Recommendation: keep the navbar (your plan 14 choice) and skip chunk 4.4, unless you want the board look; 4.4 is ready either way.
2. **Tab close buttons**: hover only (today), always (board 21), or only the active tab (Main)? Recommendation: `"show_close_button": "always"` is one default line; PhpStorm shows × on every tab. Say which.
3. **No project open**: board 12 draws an empty state ("No project open"); today the pane shows upstream's welcome page. Recommendation: let UI-08 (welcome) decide; `EmptyEditor::no_project` is ready.
4. **Tab bar fill**: UI-00 maps `tab_bar.background` to `--bg-editor`; board 12 uses `--bg-window`. Recommendation: keep UI-00's mapping (tabs blend into the editor island).
5. **Compact empty pane under 360 px**: needs the pane's width (measure with a `canvas` and re-render). Recommendation: skip for now.
