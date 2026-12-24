<!-- Written by a general-purpose agent (Sonnet), 2026-12-24, read-only. Shortcuts are simulated from source, not seen on screen. -->**Headline**
- Menu text is identical except for a few missing rows.
- The order and separator differences are small, and the app (pinned by tests) is mostly right.
- The big gap is shortcuts. The boards were compared only with jetbrains and zenith.json, but macOS shows the **first** matching binding, and default-macos loads first.

`†` = the shown key runs a different action (listed in KNOWN). "B" = board, "A" = app. All app rows are in `crates/zenith_menus/src/`.

## 1. Differences

**Bar**

| Board (66, 76-78) | App | Kind | Right side |
|---|---|---|---|
| … Run, **Git, Tools**, Window … | … Run, **Tools, Git**, Window … (`app_menu.rs:7-10`) | order | App: plan 44 #14, UI-07b and PhpStorm agree |

**Zenith** (`bar_items.rs:353`)

| Row | B → A | Kind |
|---|---|---|
| Extensions… | none → ⇧⌘X | shortcut |

**File** (`bar_items.rs:404`)

| Row | B → A | Kind |
|---|---|---|
| Add Folder to Project… | none → ⇧⌘A † (binding belongs to the Recent Projects picker) | shortcut |
| Remote Development… | none → ⌃⌘O | shortcut |
| Save As… | none → ⇧⌘S | shortcut |
| New › File | none → ⌘N † | shortcut |
| New › From Template… | ⌘N → none | shortcut |
| Open Recent › Manage Projects… | none → ⌃R | shortcut |
| Local History › Show History | none → ⌥⇧H | shortcut |

**Edit** (`bar_items.rs:445`)

| Row | B → A | Kind |
|---|---|---|
| between Find › and Select All | no separator → separator | grouping |
| Find › Add Selection for Previous Occurrence | absent → present, ⌃⌘D | missing on board |
| Extend Selection | ⌥↑ → ⌃⌘→ | shortcut |
| Shrink Selection | ⌥↓ → ⌃⌘← | shortcut |
| Join Lines | ⌃⇧J → ⌃J | shortcut |
| Duplicate Line or Selection | ⌘D → ⌥⇧↓ † | shortcut |
| Find › Add Selection for Next Occurrence | ⌃G → ⌘D † | shortcut |
| Find › Unselect Occurrence | ⌃⇧G → ⌘U | shortcut |
| Find › Find Usages | ⌥F7 → ⌥⇧F12 | shortcut |

**View** (`bar_items.rs:155`)

| Row | B → A | Kind |
|---|---|---|
| before Active Editor › | no separator → separator | grouping |
| Quick Documentation | ⌘J → none (first binding is a two-key chord) | shortcut |
| Parameter Info | ⌘P → ⌘I | shortcut |
| Tool Windows › Debug | ⌘5 → ⇧⌘D | shortcut |
| Tool Windows › Structure | ⌘7 → ⇧⌘B † | shortcut |
| Tool Windows › Git | ⌘0 → ⌃⇧G † | shortcut |
| Tool Windows › Terminal | ⌥F12 → ⌃` | shortcut |
| Tool Windows › Agent / Agent Review | none → ⌘? / ⇧⌘0 | shortcut |
| Tool Windows › Laravel / Next.js | none → ⇧⌘8 / ⇧⌘9 | shortcut |
| Tool Windows › TODO / WordPress Hooks | none → ⇧⌘6 / ⇧⌘7 | shortcut |
| Appearance › Zoom In / Out / Reset | none → ⌘= / ⌘- † / ⌘0 † | shortcut |

**Navigate** (`bar_items.rs:233`)

| Row | B → A | Kind |
|---|---|---|
| before Bookmarks › | no separator → separator | grouping |
| Declaration (`:272`) | absent → present, ⌃F12 | missing on board |
| between Type Declaration and File Structure | no separator → separator | grouping |
| Back / Forward | ⌘[ / ⌘] → ⌃- / ⌃_ | shortcut |
| Last / Next Edit Location | none → ⇧⌘⌫ / ⌥⇧⌘⌫ | shortcut |
| Search Everywhere | ⇧⇧ → none (two keystrokes are never drawn) | shortcut |
| Line/Column… | ⌘L → ⌘G | shortcut |
| Select in Project View | none → ⇧⌘E † | shortcut |
| Declaration or Usages | ⌘B → F12 | shortcut |
| Implementations | ⌥⌘B → ⇧F12 | shortcut |
| Type Declaration | ⇧⌘B → ⌘F12 † | shortcut |
| File Structure | ⌘F12 → ⇧⌘O † | shortcut |
| Next / Previous Highlighted Error | F2 / ⇧F2 → F8 / ⇧F8 † | shortcut |

**Code** (`bar_items.rs:30`)

| Row | B → A | Kind |
|---|---|---|
| Separators at the top | Completion, Context Actions, Surround, Template, sep, Folding → Completion, Context Actions, **sep**, Surround, Template, Folding (no sep) | grouping. App right |
| before Move Line Up | no separator → separator | grouping |
| Show Context Actions | ⌥⏎ → ⌘. | shortcut |
| Surround With… / Insert Live Template… | none → ⌥⇧⌘T / ⌥⇧⌘J | shortcut |
| Optimize Imports | none → ⌥⇧O | shortcut |
| Move Line Up / Down | none → ⌥↑ / ⌥↓ † | shortcut |
| Send to Claude Code | none → ⌥⌘K | shortcut |

**Refactor**

| Row | B → A | Kind |
|---|---|---|
| Rename… | ⇧F6 → F2 † | shortcut |

**Run** (`bar_items.rs:293`)

| Row | B → A | Kind | Right side |
|---|---|---|---|
| after Debug… | no separator → separator (`:301`) | grouping | app (uncertain) |
| Rerun Last / Stop | Rerun, Stop → **Stop, Rerun** (`:302-303`) | order | **Board**: matches the UI-07b table and, from memory, PhpStorm. Test `RUN_SHAPE` pins the app order |
| between Edit Configurations and Debugging Actions | separator → none | grouping | app |
| Run Selected / Debug Selected | none → ⌃⇧R / ⌃⇧D | shortcut | |
| Debug… | none → F4 | shortcut | |
| Rerun Last / Stop | none → ⌃⇧F5 / ⌃⇧F2 | shortcut | |
| Run Scratch File / Run HTTP Request | none → ⌃R † / ⌃⏎ † | shortcut | |
| Debugging Actions › Resume / Pause / Stop | none → F9 / F6 / ⌃F2 | shortcut | |
| Breakpoints › Toggle Line Breakpoint | ⌃F8 → F9 † | shortcut | |
| Breakpoints › Edit Breakpoint… | none → ⇧F9 † | shortcut | |

**Tools** (`tools.rs:437-445`)

| Row | B → A | Kind | Right side |
|---|---|---|---|
| separator, then Confirm Window to Open Project In | absent → present | missing on board | app |
| Create Command Line Launcher… | absent → present | missing on board | app |

**Git** (`bar_items.rs:107`)

| Row | B → A | Kind |
|---|---|---|
| between Branches › and Uncommitted Changes › | no separator → separator | grouping |
| before Generate Commit Message | separator → none | grouping |
| Current File › after Rollback… and after Previous Change | two separators → none | grouping (board looks nicer) |
| Commit… | ⌘K → ⌘⏎ † | shortcut |
| Amend Commit | none → ⇧⌘⏎ † | shortcut |
| Generate Commit Message | none → ⌥⇥ † | shortcut |
| Current File › Rollback… | none → ⌫ † | shortcut |
| Current File › Next / Previous Change | none → ⌃⌥⇧↓ / ⌃⌥⇧↑ | shortcut |

**Window** (`bar_items.rs:516`)

| Row | B → A | Kind |
|---|---|---|
| Next / Previous Project Window | none → ⌥⌘` / ⌥⇧⌘` | shortcut |
| Close Window | none → ⇧⌘W | shortcut |
| Editor Tabs › Select Next / Previous Tab | none → ⌥⌘→ / ⌥⌘← † | shortcut |
| Editor Tabs › Close Tab | ⌘W → **none**: the menu action has `close_pinned: true` and the ⌘W bindings have `false` | shortcut |
| Editor Tabs › Close Other Tabs | none → ⌥⌘T | shortcut |
| Editor Tabs › Split Right | none → ⌘\ † | shortcut |

**Help**

| Row | B → A | Kind |
|---|---|---|
| Find Action… | ⇧⌘A → ⇧⌘P | shortcut |

Board 66 also has no Help separators in the app's two places (after Welcome Screen and after Diagnostic Tools). That is a grouping difference, and the app is right.

## 2. Counts (rows on the boards plus app-only rows in drawn submenus; separators excluded)

| Menu | Match | Differ |
|---|---|---|
| Zenith | 10 | 1 |
| File | 11 | 7 |
| Edit | 20 | 8 |
| View | 21 | 15 |
| Navigate | 13 | 14 |
| Code | 8 | 7 |
| Refactor | 7 | 1 |
| Run | 15 | 12 |
| Tools | 15 | 2 |
| Git | 13 | 6 |
| Window | 14 | 8 |
| Help | 3 | 1 |

These are hand tallies, so treat them as approximate.

## 3. Recommendations

**App, small changes**
1. Swap Stop and Rerun Last at `bar_items.rs:302-303`, and update `RUN_SHAPE` in `tests.rs`. This changes a test expectation, so it needs the owner's OK.
2. Optional: add `SEP` after Rollback… and after Previous Change in Git › Current File.
3. Optional: give Close Tab a ⌘W glyph by building it with `close_pinned: false`. That changes behaviour (the menu would no longer close pinned tabs), so it is an owner call.

**Shortcuts: not a zenith_menus or zenith.json fix**
- Added zenith.json bindings load later, so they never win the glyph.
- This is UI-07b Q5, still an open owner decision: one upstream line at `platform.rs:351` to prefer the **last** matching binding.
- I simulated that rule. It fixes Rename, Structure, Git, Debug tool window, Terminal, Declaration or Usages, Implementations, Type Declaration, File Structure, errors, Extend/Shrink, Join, Unselect and Toggle Breakpoint.
- It also has bad results:
  - Find Action shows nothing (`shift shift` wins).
  - Run… shows ⇧F10 and Debug… shows ⌥⇧F9.
  - Back shows ⌥⌘←.
  - Next Occurrence shows ⌥D.
  - Find Usages shows ⌥⌘F7.
  - Split Right becomes a chord.
  - Zoom In shows ⌘+.
- It would also need the KNOWN list updated. It is not a clean one-liner win.

**Boards to update (outdated)**
- Bar order (Tools before Git).
- Add the Previous Occurrence, Declaration, Confirm Window and Command Line Launcher rows.
- Fix the separators listed above, except Current File if you take change 2.
- Set every shortcut to the app value, but only after Q5 is decided, since that changes them again.

## 4. Not settled from source
- macOS may add its own items: Enter Full Screen (View), Dictation and Emoji (Edit), window and tab rows (Window, since `setWindowsMenu` is called), and the Help search field. Needs the rendered app.
- Key glyph drawing for `_`, `?` and `+` (for example ⌃_ against ⌃⇧-) may look different on screen.
- State-dependent rows are not counted as differences: greyed rows, check marks, Open Recent project names, the AI-off rows (Agent, Generate Commit Message, Send to Claude Code), the dev-only GPUI Inspector, and Tools groups with features switched off.
- Submenus no board draws were not compared: Settings Files, Copy Path/Reference, Multiple Carets, Code Completion, Folding, Inspect Code, Active Editor, Call Hierarchy, Edit Configurations, Branches, Uncommitted Changes, Active Tool Window, Diagnostic Tools and the Tools groups.
- UI-07b plans a Git › GitHub › submenu that is not in the code or on the boards.
- The working tree has uncommitted changes in `crates/zenith_about` (not touched, unrelated to menus).

## Issues
- **BROKEN:** many menu rows show a key that runs something else (the `†` rows). This is already tracked in KNOWN. Fix: not done, awaiting Q5.
- **BROKEN:** Close Tab shows no shortcut. Fix: not done.
- **UNKNOWN:** nothing was checked on a rendered menu and no tests were run.
