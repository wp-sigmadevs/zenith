# g3-php notes (boards 22-26)

Generator: `_src/lib.py` + `_src/b22..b26.py` (run `python3 b2N.py` in `_src`), shared styles `chrome.css`.

## 22-php-toolchain (plan 35)
Surface: install banner, status-bar PHP item, per-tool popover. States: offer (focus ring), 6 status-item states (ok/missing/installing/failed/no PHP/untrusted), popover mixes of Project/Zenith managed/System/Not found/Not in profile, installing 3/5, failed with Composer error + Retry, no PHP guide, copy-report, untrusted/never banners.
Assumptions: three buttons Install/Not now/Never (built banner has two); popover opens from status item; footer ⋮ holds Remove; the shortcut is a placeholder.

## 23-external-libraries-and-include-paths (plans 39, 44)
Surface: External Libraries node (collapsed/expanded/WP root/loading/context menu), read-only library file with soft-lock banner, Configure PHP Include Paths modal. States: staged edits, empty list, invalid path (Apply disabled), restarting, original two-tab layout (PHP tab).
Assumptions: "Edit anyway" action; shortcuts other than ⌘↓ are placeholders; vendor rows green + lock + text.

## 24-new-php-class (plan 20)
Surface: dialog with template list (built-in/user/project), form, live preview. States: Class (in window), Interface, Enum, Trait, project template with prompts, folder not PSR-4 mapped (warn), invalid name, file exists, focus ring.
Assumptions: enum backing type field, namespace read-only, Observer/Larkspur Service sample templates.

## 25-live-templates-and-postfix (plan 26)
Surface: completion popup with live template items + doc pane, postfix popups (PHP, TS), expanded tab stops 1/2/last, expanded postfix, surround-with menu, "not offered in string".
Assumptions: tab-stop HUD pill, dashed/filled stop styles, extra sample template names, ⌥⌘T placeholder.

## 26-refactoring (plan 09)
Surface: Rename preview modal (usage list with checkboxes + diff cards), Refactor This menu, Extract Method, Change Signature table, Safe Delete and Move Class with conflicts, loading/applied/no-references states.
Assumptions: Extract Method fields, duplicate replacement, PhpStorm default shortcuts.

## Tokens
Added to `../tokens.css`: `--g3-syn-ns/class/brace/paren/const`, `--g3-stop-bg`, `--g3-stop-line`, `--g3-lib-green`. Reused tokens from other groups (`--syn-*`, `--scrim`, `--shadow-pop`, `--err-bg`, `--ok-bg`, `--g5-*`).
