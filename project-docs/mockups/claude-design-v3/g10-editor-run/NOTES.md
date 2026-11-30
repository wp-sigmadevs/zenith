# g10-editor-run notes

## 56-editor-assists (plan 05/14/44 editor parity, plan 19 hooks)
- States: completion popup (type + source columns, docs panel, deprecated item, selected row), parameter info (first/second arg, overloads), quick documentation, WordPress hook hover card, quick-fix menu from bulb, find and replace (match count, case/regex/word toggles, regex error, no results, hover and focus ring), completion empty/loading/error.
- Assumptions: replace-all shortcut shown as ⌥⌘↵ and hook callback list contents are illustrative; hook hover content follows plan 19.
- Tokens added: none.

## 57-navigation (plan 05/14/21/44)
- States: Search Everywhere over dimmed window (tabs All/Classes/Files/Symbols/Hooks/Actions), Hooks tab, recent (empty query), no results, loading plus index error; Go to Class/File/Symbol popups with include-non-project toggle; Structure tool window (sort/filter toggles, inherited dimmed, visibility glyphs, speed search no-match and matches).
- Assumptions: "Open in split" ⌥↵ and "new tab" ⌘↵ shortcuts are placeholders; Actions group omitted from the All results because nothing matches the query.
- Tokens added: none.

## 58-run-debug (plan 07, 44)
- States: Xdebug session paused (frames, variables tree, watches incl. an evaluation error, step toolbar, gutter breakpoints: regular, conditional, disabled, logpoint, paused line), Run/Debug Configurations dialog (PHPUnit form with class validation error, disabled Apply/Run/Debug), PHP Script/Pest/npm forms, Run tool window running/exit 0/exit 1, waiting for connection, connection timed out checklist, breakpoints list.
- Assumptions: Xdebug port 9003, docker path mapping, shortcut glyphs follow the PhpStorm keymap mapping; Pest/npm forms are compact, not full dialogs.
- Tokens added: none.

## 59-extensions (plan 16, security notes for binaries)
- States: marketplace (search focus ring, categories, list with install/installed states) with detail pane (readme, version, permissions), installed tab with updates, install progress, install failed (checksum) and offline, trust prompt for a downloaded binary (safe choice focused, no sandbox warning), empty search, loading skeleton, uninstall with undo toast, permissions tab.
- Assumptions: marketplace, verified badge, permission declarations and trust scopes are design proposals; plan 16 only defines extension-first strategy. Publisher and URLs are fictional (Larkspur Labs, example.com).
- Tokens added: none.

Board HTML sizes are 65 to 79 KB (over the 60 KB guide, same as other v3 boards). Generators: lib.py, common.py, b56..b59.py.
