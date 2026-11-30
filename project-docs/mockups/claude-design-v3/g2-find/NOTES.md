# g2-find notes

Generator: `lib.py` (shared chrome, icon sprite, CSS) + `b17..b21.py`; `python3 make.py bNN` writes the HTML, `./render.sh <name> <height>` writes the PNG. `ref/` is a scratch copy of Main for comparison, not part of the set.

## 17 Find in Files (plan 44 item 18 splitter, plan 34 editable preview, plan 39 External Libraries scope)
Popup over dimmed window: query with Aa / word / regex toggles, scope funnel, include-glob field with history button, results grouped by file with match-marked line previews, row-resize splitter, editable preview, footer. Numbered Tab focus order 1-8.
Cards: empty, no results, invalid regex, scope menu, mask history, splitter idle/hover/drag/clamp.
Assumptions: scope list (Project Files, Project and External Libraries, Open Files, Changed Files, Directory, custom scope), the ⌃⌘C/W/R keys (PhpStorm macOS defaults), the regex error state, the 120 px min / 70 % max clamp and the "Search is live" footer are mine; the plan only says "row-resize handle, session-stored height, clamped".

## 18 Recent Files (plan 44 R3)
Popup: filter, Opened / Edited segmented toggle (⌘E), left list of files plus tool windows with real names and keys (fixes the raw action ids in R3), right preview. Cards: filtered with match mark, edited list, no match, row states (hover, selected, focus, agent-pending, long path, tool-window row).
Assumptions: "Opened/Edited" toggle semantics, ⌥↵ split and ⌘⌫ remove-from-list hints, "Edited" showing time instead of path.

## 19 Bookmarks (plan 28)
Left tool window (rail Bookmarks active) with toolbar and list grouped by file, two-line rows with line previews; gutter glyphs (anonymous, digit, letter), mnemonic picker popover (⌥F3) with used keys struck through. Cards: add/edit dialog with conflict warning, empty, row states (hover, selected, focus, inline rename, unresolved), gutter legend with tooltip.
Assumptions: conflict behaviour (picking a used key moves it), the "unresolved" row (plan says re-resolve by line + content hash, no UI named), ⌃1..9 jump, F3 / ⌥F3 keys from the plan.

## 20 Notifications (plan 36)
Right tool window: header (title, more, close), Timeline row with unread pill and Clear all, groups by source with counts, cards with severity icon, title, time, message, action links, unread edge + dot. Toast in the status-bar corner (left of the right rail so the unread bell stays visible). Cards: empty, card states, four toasts, more menu, rail bell states.
Assumptions: grouping by source (asked for here, plan only lists cards), more-menu items (Mark All as Read, Group by Source, Settings), toast timings (8 s / 12 s / stays), group names.

## 21 Context menus (plan 44 items 1 and 2, plan 39 for Remove on libraries)
Editor menu at a right-click with the Refactor submenu open; project tree menu (folder target); tab menu (first tab); states and anatomy card (normal, hover, keyboard focus, disabled, submenu) plus icon-by-label table and spec.
Assumptions: item order follows the plan 44 lists; shortcuts are macOS PhpStorm defaults and must be checked against the Zenith keymap; which items are disabled (String Manipulation / Extract without selection, Paste with empty clipboard, Close Left on first tab) is illustrative. Tree menu for External Libraries nodes (Remove) not drawn.

## Tokens added to ../tokens.css
`--scrim`, `--shadow-pop`, `--match-bg`, `--text-dis`, `--syn-kw/str/var/fn/cm/num/cls`, `--info` (all under the comment "g2-find boards"). Reason: popup dim layer and shadow, search match fill, disabled text, editor syntax colours, info icon colour.
