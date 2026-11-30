# g4-frameworks notes (boards 27-31)

Shared code: common.py (chrome, CSS, icon sprite), helpers.py (cards, tabs, chips), b27..b31.py (one per board). Rebuild: `python3 bNN.py && ./shot.sh NN-name <height>`.

## 27-wordpress (plan 19)
WordPress rail-foot button active; Hooks index with expanded hook (definition row + 4 listeners, priority and arg count), jump-to-line tooltip and tinted target line in Assets.php. Extra cards: REST, Blocks, Enqueue tabs; empty, indexing (loading), error with stale results, row states (default, hover, selected, focus ring, dynamic pattern).
Assumptions: REST/Blocks/Enqueue are plan "later" items, so their layouts are designed here; "core 6.8" and the "wp-env" interpreter are sample data; source column (core/project/plugin) is invented.

## 28-laravel (plan 25)
Routes table (method badge, URI, name, action), route-name completion popup inside to_route('orders.') with details and hint bar, bottom island showing route:list --json output. Cards: Artisan runner (list, args form, command preview, Run/Stop), config and env key lists (secrets masked), empty, loading, error (artisan exit 1, stale list), command running.
Assumptions: Keys tab (config/lang/env) layout, Tinker tab and the Stop shortcut are mine; plan lists them only as features.

## 29-nextjs (plan 40)
App Router tree with PAGE/API/LAYOUT/LOADING/ERROR badges, SERVER/CLIENT badges (icon + text), HTTP method badges, Pages Router and Server Actions sections; router.push path completion; client-hook warning in the Problems island. Cards: Link href completion, squiggle + tooltip, Server Actions list, empty, loading, error (partial results), legend and row states.
Assumptions: warning count on a route row and Problems quick fixes are my reading of the "safety rule"; the Server Actions section placement is mine.

## 30-composer-npm (plan 24)
Packages panel: Composer/npm switch, filter, Require, Check outdated, Update all, Audit; lockfile warning banner (also in status bar); scripts with run buttons; dependency table with outdated badge (icon + version) and advisory badge; row actions; update running in the output console with Stop. Cards: Require dialog with registry search, confirm Update, confirm Remove (all show the exact command), npm/pnpm view with audit finding, empty, loading, error (offline).
Assumptions: advisory text and package versions are sample data.

## 31-language-server-states (plans 41/42)
Main window: code lens ("N references", "N implementation") above methods and a hover card (signature, docblock, source path, shortcuts), PHPantom ready item in the status bar. Below: five status bar states (starting, indexing with progress, ready, error with Restart, restarting), item menu, lens states (hover, focus, zero, loading), hover variants (signature only, resolving, server still indexing).
Assumptions: lens wording, menu entries and "Stop server" are not in plans 41/42; hover keyboard trigger not specified.

## tokens added to ../tokens.css (block "g4-frameworks")
--g4-syn-text/kw/str/num/fn/var/cls/ns/meth/cmt (code colours from Main; other groups redefine --syn-*), --g4-warn-text (#ffb257, warning text on tinted rows), --g4-client-bg (client badge fill), --g4-hl-line (current line tint). Everything else reuses existing tokens (--err-text, --err-bg, --ok-bg, --info-bg, --shadow-pop, --g5-* lang colours, traffic lights, terminal bg).
