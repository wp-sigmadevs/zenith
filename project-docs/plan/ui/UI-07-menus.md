# UI-07: Menus, context menus, app-menu branding

| | |
|---|---|
| Boards | v3 `g2-editor/21-context-menus.html` (+ `.png`): editor menu with Refactor submenu, project-tree menu, tab menu, menu spec card |
| Feature plan | project-docs/plan/14-ui-toolbar.md (🟨), plan 44 items 2 (editor menu), tab menu, round 2 tree menu; owner rule "nothing user-visible says Zed" (2026-11-16, exceptions About credit and "Zed Agent", 2026-11-20) |
| Depends on | none to start. Chunk 7.3 changes the same fork fn as round 2's coloured menu icons. |
| Tier | T1 |
| Size | S, 2 chunks (+2 gated), about 4 builder-hours |
| Upstream lines | 1 changed in `crates/ui/src/components/context_menu.rs` (min width); gated 7.3: colour values inside the Zenith fn `zenith_default_icon` (same file); gated 7.4: 2 lines in the Zenith block of `crates/project_panel/src/project_panel.rs` |
| Crates | `zenith` umbrella (menu-bar branding), `zenith_menus` (editor menu icons), upstream `ui` (1 line), `project_panel` (gated) |

Fork @ `e18075c028`, branch `develop`. Paths relative to `/Users/radiustheme/GithubRepos/zed`.

## 1. Target (what the board shows)

Board 21, three menus and a spec card:
- **Editor menu**: Show Context Actions ⌥↩, Generate… ⌘N, Cut/Copy/Paste, Refactor › (Refactor This ⌃T, Extract Method ⌥⌘M, Extract Variable ⌥⌘V, Change Signature ⌘F6, Move Class F6, Safe Delete ⌘⌫), Run ›, Debug ›, Open In ›, Local History ›, Git ›, Deployment ›.
- **Project-tree menu**: New ›, Cut, Copy, Copy Path / Reference… ›, Paste (greyed), Find in Files… ⌘⇧F, Replace in Files… ⌘⇧R, Rename… ⇧F6, Delete… ⌫, Reveal in Finder, Open In ›, Local History ›, Git ›, Compare With… ⌘D, Mark Directory as ›, Deployment ›, Reload from Disk.
- **Tab menu**: Close ⌘W, Close Other Tabs, Close All, Close Unmodified, Close All but Pinned, Close Tabs to the Left (greyed), Close Tabs to the Right, Pin Tab, Reopen Closed Tab ⌘⇧T, Copy Path / Reference… ›, Split Right, Split Down, Configure Editor Tabs…, Override File Type ›, Run ›, Debug ›, Open In ›, Local History ›, Git ›.
- **Spec**: row 28 px; menu padding 6; item padding 0 10; icon 16, gap 10; shortcut column right-aligned, min 44; radius `--r-popover` 10; 1 px ring `--bg-ring` + `--shadow-menu`; separators 1 px with 5 px margin; min width 260; flips near screen edges; icons monochrome `--text-2`; the icon column is always reserved.
- **Menu bar** (all boards): no label says "Zed" (owner rule).

## 2. Today (verified in code)

| Element | Status | Where | Gap |
|---|---|---|---|
| Menu bar in PhpStorm order, Zenith app menu | BUILT | `crates/zenith_menus/src/app_menu.rs` (`BAR`, `DROP`, `rename_zed` `:178`); hooked at `crates/zed/src/main.rs:861` and `crates/zed/src/zed.rs:2351` via `zenith::app_menus` (`crates/zenith/src/zenith.rs:83`) | |
| "Zed" labels: app menu | BUILT | `rename_zed` turns "About Zed", "Hide Zed", "Quit Zed" into "Zenith" (`app_menu.rs:65`); test `crates/zenith_menus/src/tests.rs:283` | Only the app menu, top level, and a plain `replace` (would make "Zed Agent" "Zenith Agent"). |
| "Zed" labels: Help | BUILT | `DROP` removes `feedback::EmailZed`, `zed::OpenZedRepo`, `zed::OpenBrowser` (Zed Twitter, docs) | |
| "Zed" labels when `menus` feature is off | MISSING | `zenith.rs:89-91` returns `upstream(cx)` unchanged: "About Zed", "Hide Zed", "Quit Zed", "Zed Repository", "Zed Twitter" (`crates/zed/src/zed/app_menus.rs:71-327`) | Chunk 7.1. |
| "Zed" labels after a future upstream sync | MISSING | nothing checks labels outside the app menu | Chunk 7.1 rebrands every label with the tested `zenith::rebrand_text` (`crates/zenith/src/brand.rs:16`, keeps "Zed Agent"). |
| Editor menu | BUILT | `crates/zenith_menus/src/editor_menu.rs` (Show Context Actions … Refactor › with the 6 board items `:168-177`, Run / Debug › `:180`, Open In ›, Local History ›, Git ›) | Generate…: OUT (no Generate feature, `bar_items.rs:6`). Run › and Debug › as two menus: OUT (only 2 items exist; UI-48 owns run configurations). Deployment ›: UI-41. |
| Tree menu | BUILT | `crates/project_panel/src/project_panel.rs:1191-1354` (round 2 commit `7b1fe2739a`, PhpStorm order: New ›, Cut, Copy, Copy Path/Reference… ›, Paste, Find in Files…, Inspect Code…, Rename…, Delete…, Open In › (Finder, Terminal), Git ›, Local History…, Compare With…) | Replace in Files…: gated 7.4. Mark Directory as ›, Reload from Disk: OUT (no feature). Deployment ›: UI-41. Local History is an item, not a submenu: accepted. |
| Tab menu | BUILT | `crates/zenith_menus/src/tab_menu.rs:101-270` | "Close Others" vs board "Close Other Tabs"; Override File Type ›, Run ›, Debug ›: §10 Q3. |
| Menu min width | PARTIAL | `crates/ui/src/components/context_menu.rs:25` `CONTEXT_MENU_MIN_WIDTH = px(200.)` | Board 260. Chunk 7.2. |
| Menu radius, ring, shadow | PARTIAL | `elevation_2` (`crates/ui/src/traits/styled_ext.rs:8` `rounded_lg` = 8) | Board 10. UPSTREAM-HEAVY (all elevated surfaces): accepted. |
| Row height, padding, shortcut column | PARTIAL | upstream `ListItem` rows (`context_menu.rs:1644`) | UPSTREAM-HEAVY: accepted. |
| Icon colours | DIFFERS | coloured by label in `context_menu.rs:1524 zenith_default_icon` (Paste amber, Rename green, Delete red) and `editor_menu.rs:373 item_icon` | Board: monochrome. Gated 7.3 (owner Q1; round 2 chose colours). |
| Icon column reserved | BUILT | `context_menu.rs:1550 has_leading_icon` | |
| Flip near edges | BUILT (upstream) | `anchored()` snapping | |

## 3. Decisions

- **D1. Brand the whole menu bar in one place**, `zenith::app_menus`, after both branches, with the existing `brand::rebrand_text`. It walks every `Menu`, `Submenu` and `Action` label. Rejected: widening `rename_zed` inside `zenith_menus` (it cannot use `zenith::brand`: `zenith` depends on `zenith_menus`); `rename_zed` stays as is (its output contains no "Zed").
- **D2. Min width 260 for every context menu** by the one upstream constant. Rejected: a Zenith menu component (every upstream caller of `ContextMenu` would need changing).
- **D3. Leave row metrics, radius and shadow upstream.** They are shared by every popover; the visual difference is small. Recorded as accepted deviations.
- **D4. Monochrome icons only on the owner's word** (Q1), because round 2 chose coloured icons on purpose.

## 4. Design → code mapping

| Board element | GPUI building block | Theme key / token | Size |
|---|---|---|---|
| Menu | upstream `ui::ContextMenu` | `elevation_2`: `c.elevated_surface_background`, `c.border_variant` | min w 260 |
| Icon | `ContextMenuEntry::icon` | `Color::Muted` (= `c.text_muted`, `--text-2`) after 7.3 | 16 |
| Menu-bar labels | `gpui::Menu`, `gpui::MenuItem` (`crates/gpui/src/platform/app_menu.rs:4`, `:76-95`) | | |

## 5. Build chunks

Gates (unpiped, check exit codes):
```
export CARGO_INCREMENTAL=0 DEVELOPER_DIR=/Applications/Xcode-27.2.0.app/Contents/Developer CARGO_TARGET_DIR=/Users/radiustheme/GithubRepos/zed/target
df -h ~            # stop if less than 30 GiB free
cargo check -p zenith
cargo nextest run -p <crates of the chunk>
cargo clippy -p <crates of the chunk> --tests -- -D warnings
```

### Chunk 7.1: No "Zed" in any menu-bar label

- Goal: every menu and item label in the menu bar is rebranded, with or without the `menus` feature, and after any upstream sync.
- Files: EDIT `crates/zenith/src/zenith.rs`, `crates/zenith/src/brand.rs`.
- Steps:
  1. `brand.rs`: add below `rebrand_text`:
     ```rust
     /// Rebrands every label of the menu bar: menu names, submenus and items.
     pub fn rebrand_menus(menus: Vec<gpui::Menu>) -> Vec<gpui::Menu> {
         menus.into_iter().map(rebrand_menu).collect()
     }

     fn rebrand_menu(menu: gpui::Menu) -> gpui::Menu {
         gpui::Menu {
             name: rebrand_text(Cow::Owned(menu.name.to_string())).into_owned().into(),
             items: menu.items.into_iter().map(rebrand_item).collect(),
             ..menu
         }
     }

     fn rebrand_item(item: gpui::MenuItem) -> gpui::MenuItem {
         match item {
             gpui::MenuItem::Action { name, action, os_action, checked, disabled } => gpui::MenuItem::Action {
                 name: rebrand_text(Cow::Owned(name.to_string())).into_owned().into(),
                 action,
                 os_action,
                 checked,
                 disabled,
             },
             gpui::MenuItem::Submenu(menu) => gpui::MenuItem::Submenu(rebrand_menu(menu)),
             other => other,
         }
     }
     ```
     Read the real `Menu` and `MenuItem::Action` field lists first (`crates/gpui/src/platform/app_menu.rs:4-14`, `:86-100`) and copy every field; if `Menu` has a field that is not `Clone`/movable with `..menu`, list it explicitly. If `MenuItem::Action` has more fields than the five above, add them (compile error tells you).
  2. `zenith.rs` `app_menus`: wrap both branches: `brand::rebrand_menus(zenith_menus::app_menus(upstream, cx))` and `brand::rebrand_menus(upstream(cx))`.
- Tests (in `brand.rs` `mod tests`):
  ```rust
  #[test]
  fn rebrands_every_menu_label() {
      use gpui::{Menu, MenuItem, NoAction};
      let menus = rebrand_menus(vec![Menu {
          name: "Zed".into(),
          items: vec![
              MenuItem::action("About Zed", NoAction),
              MenuItem::action("Zed Agent", NoAction),
              MenuItem::submenu(Menu {
                  name: "Zed Links".into(),
                  items: vec![MenuItem::action("Open Zed Docs", NoAction)],
                  disabled: false,
              }),
          ],
          disabled: false,
      }]);
      let labels = |items: &[MenuItem]| -> Vec<String> {
          items.iter().map(|item| match item {
              MenuItem::Action { name, .. } => name.to_string(),
              MenuItem::Submenu(menu) => menu.name.to_string(),
              _ => String::new(),
          }).collect()
      };
      assert_eq!(menus[0].name.as_ref(), "Zenith");
      assert_eq!(labels(&menus[0].items), ["About Zenith", "Zed Agent", "Zenith Links"]);
      let MenuItem::Submenu(sub) = &menus[0].items[2] else { panic!("submenu") };
      assert_eq!(labels(&sub.items), ["Open Zenith Docs"]);
  }
  ```
  `gpui::NoAction` is public (`crates/gpui/src/action.rs:4`). Build the `Menu` literals with the real field list (if `Menu` has more fields than `name`, `items`, `disabled`, use `Menu::new("Zed")` plus `.items(..)` if that builder exists: `rg -n "impl Menu" -A20 crates/gpui/src/platform/app_menu.rs`).
- Gates: `-p zenith -p zenith_menus`; plus `cargo check -p zenith --no-default-features` (the `not(feature = "menus")` branch must compile).
- Commit: `fix(zenith): no "Zed" in any menu-bar label`
- Done when: tests pass; Help and app menus show no "Zed" with or without the `menus` feature.

### Chunk 7.2: Context menus at least 260 px wide

- Files: EDIT `crates/ui/src/components/context_menu.rs` (1 line).
- Steps: anchor `const CONTEXT_MENU_MIN_WIDTH: Pixels = px(200.);` → `const CONTEXT_MENU_MIN_WIDTH: Pixels = px(260.); // Zenith: design board 21`.
- Tests: `cargo nextest run -p ui -p zenith_menus -p project_panel -p workspace` (menu snapshot or width tests, if any, show up here; if one asserts 200, stop and report).
- Commit: `feat(ui): 260 px minimum context menu width`
- Done when: the tree menu is 260 px wide or wider.

### Chunk 7.3 (gated: owner Q1 = board): Monochrome menu icons

- Files: EDIT `crates/ui/src/components/context_menu.rs` (inside the Zenith fn only), `crates/zenith_menus/src/editor_menu.rs`.
- Steps: in `fn zenith_default_icon` (`context_menu.rs:1524`) change `Color::Warning`, `Color::Success`, `Color::Error` to `Color::Muted` (3 values). In `editor_menu.rs` `fn item_icon` (`:373`) change `Color::Warning` and `Color::Success` to `Color::Muted`. Keep the icons.
- Tests: `rg -n "Color::Warning|Color::Success|Color::Error" crates/zenith_menus crates/ui/src/components/context_menu.rs` must show no hits in these two fns; if a test asserts a colour, it encodes the round 2 decision: stop and ask before changing it. Run `-p ui -p zenith_menus`.
- Commit: `feat(menus): monochrome menu icons (board 21)`

### Chunk 7.4 (gated: owner Q2 = yes): Replace in Files… in the tree menu

- Files: EDIT `crates/project_panel/src/project_panel.rs` (round 2 Zenith block only).
- Steps:
  1. Anchor `            let has_pasteable_content = self.has_pasteable_content(cx);` (in `deploy_context_menu`): add after it `            let zenith_replace = cx.build_action("zenith_search::ReplaceInFiles", None).ok();` (by name: `project_panel` must not depend on `zenith_search`; the item is left out when the action is not registered).
  2. Anchor `                                .action("Find in Files…", Box::new(NewSearchInDirectory))`: add after it `                                .when_some(zenith_replace, |menu, action| menu.action("Replace in Files…", action))`.
  3. `ContextMenu::build` takes `FnOnce` (`context_menu.rs:358-361`), so moving `zenith_replace` into the closure compiles.
- Tests: `cargo nextest run -p project_panel`. Add no test that needs `zenith_search` (not a dependency); the by-name lookup is covered in §7.
- Commit: `feat(project_panel): Replace in Files in the folder menu`
- Done when: right-click a folder: "Replace in Files…" under "Find in Files…" opens the Replace in Files dialog (whole project scope: §10 Q2).

## 6. Upstream hooks

| File | Anchor line | Inserted / changed | Why not in a zenith crate |
|---|---|---|---|
| `crates/ui/src/components/context_menu.rs` | `const CONTEXT_MENU_MIN_WIDTH: Pixels = px(200.);` | `px(260.)` | upstream constant |
| gated `crates/ui/src/components/context_menu.rs` (Zenith fn) | `fn zenith_default_icon` | 3 colour values | existing fork fn |
| gated `crates/project_panel/src/project_panel.rs` (Zenith block) | `let has_pasteable_content = …` and `.action("Find in Files…", …)` | +2 lines | the tree menu is built inside `deploy_context_menu` |

New upstream lines: 1; gated: +2 (and 3 changed values in a fork fn).

## 7. Visual acceptance

Against `21-context-menus.png`:
- [ ] Build with `--no-default-features --features <all but menus>` once (or read the test): Help and app menu show no "Zed".
- [ ] Default build: open each menu-bar menu; search for "Zed": only "Zed Agent" (if present) and the About window credit.
- [ ] Right-click a folder in the tree: menu at least 260 px wide; New ›, Cut, Copy, Copy Path / Reference… ›, Paste, Find in Files…, (Replace in Files…), Rename…, Delete…, Open In ›, Git ›, Local History…, Compare With….
- [ ] Right-click in the editor: Refactor › lists the 6 board items with their shortcuts.
- [ ] (7.3) All menu icons grey.
- [ ] Keyboard: open the editor menu with the Menu key or ⇧F10; arrows move, → opens a submenu, Esc closes; VoiceOver reads each item and its shortcut.

## 8. Risks and pitfalls

- `rebrand_text` keeps "Zed Agent", "Zed Industries" and font names; a future upstream label like "Zed Pro" becomes "Zenith Pro". That is intended by the owner rule; read the menu after each upstream sync (plan 13 checklist).
- 260 px min width also widens upstream pickers that use `ContextMenu` (branch picker menu, ⋮ menus). Check the title bar menus fit at 900 px (UI-06).
- `project_panel.rs` and `context_menu.rs` are upstream files: change only the lines named in §6.

## 9. Builder prompt (paste-ready)

```
You are a Rust/GPUI engineer on Zenith, a fork of the Zed editor.
Repo: /Users/radiustheme/GithubRepos/zed. Branch: create `ui/07-menus` from `develop`.
Plan: /private/tmp/claude-501/-Users-radiustheme-GithubRepos-zenith/a39798fb-dce7-41b3-a77c-6b4f64884a39/scratchpad/ui-plans/UI-07-menus.md. Do Chunk 7.1 now (then 7.2; 7.3 and 7.4 only with the owner's yes to Q1 and Q2).
Fork rules:
- New code in crates/zenith_* only. Upstream files: only the lines in plan §6.
- Any source edit: README.md must start with the `> [!IMPORTANT]` review line (add if missing, never remove).
- Nothing user-visible says "Zed" (except "Zed Agent" and the About credit).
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

1. **Menu icon colours.** Round 2 made Paste amber, Rename green, Delete red; board 21 is monochrome. Recommendation: board (chunk 7.3).
2. **Replace in Files… in the folder menu** opens the dialog for the whole project (the action takes no folder yet; UI-15's scope menu could add it). Recommendation: yes now, folder scope later with UI-15.
3. **Tab menu extras** (Override File Type, Run ›, Debug ›) and **"Close Others" → "Close Other Tabs"**: Override File Type would act on the active tab, not the right-clicked one, until the tab menu activates the tab first. Recommendation: rename "Close Others" (one string, plus its test strings in `tab_menu.rs`), skip the rest until UI-48 (run configurations) lands.
4. **Generate… ⌘N, Mark Directory as ›, Reload from Disk** need features Zenith does not have. Recommendation: leave out; list them in plan 44 as future parity items.

## 11. Owner decision and gap (2026-12-01)

- "Replace in Files…" is hidden from the folder menu while `zenith.search` is off (`crates/project_panel/src/project_panel.rs:1195`, `:1255-1257`; gated on `zed_actions::zenith_search::Active`, set at `crates/zenith_search/src/zenith_search.rs:134`). Its action has no handler otherwise.
