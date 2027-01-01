# WordPress panel: REST, Blocks and Enqueue tabs (WP-C)

Plan of 2027-01-01, made by reading at `b5680d0ee2`. Status: approved by the owner on 2027-01-01, all five questions of section 6 answered with yes. Question 2 replaces decision 4 of the 2026-12-30 plan for the WordPress REST tab only.

Short names, all in `crates/`:
- WPI = `zenith_wordpress/src/zenith_wordpress.rs`
- WPS = `zenith_wordpress/src/setup.rs`
- WPP = `zenith_wordpress/src/wp_hooks_panel.rs`
- LRS = `zenith_laravel/src/route_scan.rs`
- LAP = `zenith_laravel/src/laravel_panel.rs`

Board: `project-docs/mockups/claude-design-v3/g4-frameworks/27-wordpress.html` and `.png`.

`{…}` is the mark the Hooks tab already uses for a part of a name that is not known (WPI:1243).

## 1. What the owner will see

**All tabs.** A tab row sits under the title: Hooks, REST, Blocks, Enqueue, each with its count. The title becomes "WordPress · REST" and so on; for Hooks it stays "WordPress". The new tabs have the filter, the Re-index button and column heads, but no chips. Rows are 40 px with two lines. The Hooks tab itself does not change.

| | REST | Blocks | Enqueue |
|---|---|---|---|
| Filter text | Filter routes | Filter blocks | Filter handles |
| Column heads | VERB, ROUTE · CALLBACK | BLOCK · TITLE, RENDER | HANDLE · ASSET, CONTEXT |
| Row | 44 px badge (GET, POST, PUT, DEL), address, `Rest\Orders::index · permission: can_view_orders`, `Rest.php:48` | layers icon, name, `Product Grid · src/blocks/product-grid/block.json`, badge dynamic or static | badge JS or CSS, handle, `build/front.js · deps: wp-element, wp-i18n`, badge front, admin or editor |
| Warning row | orange badge with a warning mark, "No permission_callback registered" in place of the callback | none | none |
| Footer | 18 routes in 3 namespaces, ⏎ jump | 6 blocks · block.json, ⏎ open | 11 handles, ⏎ open file |

**States**
- **Loading:** the same bar and counts on every tab, "Indexing routes in wp-includes". Grey rows show until the first entry. A tab shows no number while nothing has been read.
- **Filter:** the filter looks in both lines of a row. The footer says "2 of 18 routes in 3 namespaces". With no match: `No routes match "x"`.
- **Files not read:** today's red card and the "Limit reached" and "N files unread" texts show on every tab. "Hooks from the other…" becomes "Routes from the other…".
- **Entries not readable:** the footer gets the warning mark and "2 not readable" in front. The tooltip says why, as in Laravel (LAP:1508-1521).

**Where the board is silent, or I differ from it.** I build this unless the owner says otherwise (question 5):
1. Empty tab: "No REST routes found / Routes are read from register_rest_route() calls.", "No blocks found / Blocks are read from block.json files.", "No scripts or styles found / Handles are read from wp_enqueue and wp_register calls.", each with a Re-index button.
2. `EDITABLE` is one row, PUT; the tooltip and the speech say "POST, PUT or PATCH". `ALLMETHODS` is ANY. A written list gives one row per method. An unknown method shows `?`.
3. Order: REST by file and line; Blocks and Enqueue by name, JS before CSS.
4. A function on two hooks shows two badges. A context that is not known shows no badge.
5. A handle that is only called by name says "registered elsewhere".
6. A block found in `src/` and again in `build/` or `dist/` is one row, the source.
7. Enter in Enqueue opens the PHP line that names the file, not the built file, which may not exist.
8. The footer check mark stays on all four tabs. The board has it on Hooks only, but the shared footer always draws it (`zenith_ui/src/tool_list.rs`).
9. The filter text stays when the tab changes, as in Laravel.

**Keyboard.** As on the board, Left and Right change the tab only while the keyboard is on the tab row. In the Hooks list they still fold. No new action and no keymap change.

## 2. Design

**Parsing**
- The hook scanner reads line by line and at most 8 lines per call (WPI:810). The board's own `wp_enqueue_script` example is longer than that.
- Laravel already has a real tokenizer that knows strings, comments, heredocs and HTML (LRS:212-402), plus bracket pairing (LRS:496-539, 563-589).
- I move those parts to `zenith_php_tools/src/php_lex.rs`, which both crates already use (question 1).
- The WordPress parser is one new file, `zenith_wordpress/src/registrations.rs`. It runs only on files that contain one of its function names or one of the three enqueue hook names. `scan_php_source` is not touched.
- PHP is never run.

**Finding a value.** The parser reads:
- a string, and strings joined with `.`;
- a class constant, `define`, or a file constant;
- `$this->x` and a local variable, if they are written once.

All of this is within the same file. Anything else becomes `{…}`.

**Stored data**
- The index gets one map, `extras: BTreeMap<PathBuf, FileExtras>` (WPI:274). Per file it holds routes, asset calls, hook links, block registrations with a render callback, and the block of a `block.json`.
- Hooks stay in their own maps.

**Life cycle**

| Event | What happens | Where |
|---|---|---|
| Listing and change events | `is_indexable` also accepts a file named exactly `block.json`. Listing, caps, events, `listed` and nested folders all go through it, so no other rule changes | WPS:785; callers :420, :507, :548, :796, :829 |
| Add, replace | `insert_scanned` as today, then `set_extras`, in the worker. No lock during parsing | WPS:890-908, WPI:389 |
| Half-typed save | a file whose brackets do not pair, or a broken `block.json`, keeps its last good entries, as in Laravel | `set_extras` |
| Remove | `remove_file` and `forget` drop the map entry too, so closed, left and nested folders work as they are | WPI:451, 482 |
| File cap | `block.json` counts in the 20,000 files per folder | WPS:848-862 |
| Entry cap | each route, handle call, link and block counts in the 500,000. A file that does not fit is left out and marked as today | WPI:399 |
| File count in the Hooks footer | stays PHP files only | WPI:435 |
| Publish | the lists are built in the same background step as the hooks and handed over just before `set_hooks`, so the panel still rebuilds once | WPS:635, 656 |

**Front, admin, editor**
- Each asset call keeps the full name of the function or method it is in. Each `add_action` on `wp_enqueue_scripts`, `admin_enqueue_scripts` or `enqueue_block_editor_assets` keeps the full name of its callback, with namespace and `use` worked out.
- The two are matched only when the lists are built. So it does not matter which file holds which part, and nothing has to be updated when one of them changes.
- A closure written in the `add_action` gets its context directly.
- No exact match means no badge.

**Blocks**
- "dynamic" = `render` in the file, or a readable `register_block_type(path, …)` with `render_callback`.
- If such a call has a path that cannot be read or matched, the blocks of that project folder without `render` show no badge.
- Paths from PHP are only compared with known files, never opened.

**Limits**

| What | Limit |
|---|---|
| Routes plus asset calls per file | 10,000 |
| Tokens per file | 500,000, checked while reading, not after |
| Text kept per file | 1 MiB |
| Bytes per shown value | 500 |
| Steps to find values, per file | 100,000, at most 4 levels deep |

What is cut is said: "not all routes read". The file read stays `read_regular` with 2 MiB.

**Panel**
- `Row` (WPP:97) gets one more case, `Section(index)`. Selection, scrolling, Enter and Escape then work unchanged.
- Tabs are `ZTab`, as in LAP:770.
- No new dependency and no new setting.

**Upstream lines: 1.** `ZenithLayers,` in `crates/icons/src/icons.rs` after line 330, for the board's layers icon. `test_no_dangling_icons` (icons.rs:363) goes red without it. Using the existing `Blocks` icon needs 0 lines (question 4).

## 3. Chunks

One commit each, in this order.

| | What | Files | Tier | Needs | Owner, reviewers |
|---|---|---|---|---|---|
| C1 | Move the tokenizer, same behaviour | LRS, `php_lex.rs` (new), `zenith_php_tools.rs` | T2 | question 1 | rust-core; code, security |
| C2 | Values, REST parser, storage, life cycle, caps | `registrations.rs` (new), WPI, WPS | T2 | C1 | rust-core; code, security |
| C3 | `block.json` and render callbacks | `registrations.rs`, WPI, WPS | T2 | C2 | rust-core; code, security |
| C4 | Scripts, styles, context | `registrations.rs`, WPI | T2 | C2 | rust-core; code, security, performance |
| C5 | Tab row, title, keys, REST list with filter, empty and footer | WPP, WPS:656 | T1 | C2 | gpui-ui; code, accessibility |
| C6 | Blocks and Enqueue lists, icon | WPP, `icons.rs`, svg, `LICENSE-LUCIDE-zenith.txt` | T1 | C3, C4, C5 | gpui-ui; code, accessibility |
| C7 | Loading words, warnings, narrow widths | WPP | T1 | C6 | gpui-ui; code, ux on screenshots |
| C8 | Docs: UI-26, HANDOFF §2, findings | docs | T0 | C7 | docs-editor |

Gate per chunk, on GitHub: tests and clippy for `zenith_wordpress` (C1 also `zenith_laravel` and `zenith_php_tools`), then `cargo check --locked -p zenith`, then the red proof.

## 4. Tests

**Existing tests that must change:** none found by reading. The builder stops and asks if one goes red. Three to watch:
- WPS:1252, two rebuilds
- WPS:958, `is_indexable`
- WPP:3233, tab order around the card

### REST (C2)

`…` stands for a full endpoint. "Red when" names the rule that is taken out.

| # | Input | Expected | Red when |
|---|---|---|---|
| R1 | `register_rest_route('shop/v1','/orders',['methods'=>'GET','callback'=>[Orders::class,'index'],'permission_callback'=>'can_view']);` | GET `/shop/v1/orders`, `Orders::index · permission: can_view` | parser |
| R2 | `WP_REST_Server::READABLE`, `CREATABLE`, `EDITABLE`, `DELETABLE`, `ALLMETHODS`, also with a leading `\` | GET, POST, PUT, DEL, ANY | constant table |
| R3 | no `methods` | GET (WordPress's default, checked) | default |
| R4 | `['GET','POST']`, `'get, post'` | two rows, GET and POST | list split |
| R5 | `'methods'=>$m` | **unknown:** `?` | unknown case |
| R6 | `[ ['methods'=>'GET',…], ['methods'=>'POST',…], 'schema'=>'s' ]`, endpoints on lines 3 and 4 | GET line 3, POST line 4, nothing for `schema` | several endpoints |
| R7 | `['permission_callback'=>'p', ['methods'=>'GET','callback'=>'a']]` | warning: WordPress does not pass it down (checked) | no inheritance |
| R8 | no `permission_callback`, or `=>null` | "No permission_callback registered" | missing check |
| R9 | `...$common` in the endpoint | **unknown:** "permission: not known", no warning | spread check |
| R10 | third argument `$args` or `array_merge(…)` | **unknown:** `?`, "callback not known", no warning | unknown case |
| R11 | `'__return_true'` | `permission: __return_true`, no warning | name kept |
| R12 | `[$this,'index']`, `[self::class,'index']` in `class Orders`; `function () {}`; `static fn () => 1` | `Orders::index` twice, `{closure}` twice | reuse of the hook callback rules (WPI:1412) |
| R13 | `self::NS` with `const NS='shop/v1'`; `SHOP_NS` with `define`; `$this->namespace` with a default; `'/'.$this->rest_base` set once in the constructor; local `$ns='shop/v1'` | `/shop/v1/orders` each | that source |
| R14 | `$this->namespace` not set in the file; `sprintf(…)`; `"{$ns}/v1"`; a variable written twice | **unknown:** `/{…}/orders` | write-once rule |
| R15 | `register_rest_route($a,$b,…)` | no row, "1 not readable" | counter |
| R16 | `'shop/v1/','orders/'` | `/shop/v1/orders` | slash trim |
| R17 | `'/orders/(?P<id>\d+)'` and `"/orders/(?P<id>\\d+)"` | `/shop/v1/orders/(?P<id>\d+)` | unescape |
| R18 | the call in a comment, string or heredoc; `$this->register_rest_route(`; `function register_rest_route(` | nothing | tokenizer, guard |
| R19 | a call over 30 lines | read | tokenizer |
| R20 | a route string with a line break | **unknown:** `{…}` | newline check |

### Blocks (C3)

| # | Input | Expected | Red when |
|---|---|---|---|
| B1 | `src/blocks/cart/block.json`: `{"name":"shop/cart","title":"Cart","render":"file:./render.php"}` | `shop/cart`, `Cart · src/blocks/cart/block.json`, dynamic | parser |
| B2 | the same with `viewScript` and no `render` | static | render rule |
| B3 | no `title` | only the path | title optional |
| B4 | `{"name":"shop/ca` or `{"name":5}` on the first read | no row, "1 not readable" | counter |
| B5 | B1, then saved as B4 | the old row stays | keep last good |
| B6 | `{"title":"x"}` | nothing, not counted | name check |
| B7 | 10,000 nested `[` | ends, counted | test only: `serde_json`'s depth limit |
| B8 | `register_block_type(__DIR__.'/build/cart',['render_callback'=>'r'])`; also `plugin_dir_path(__FILE__)`, `dirname(__DIR__)`, `…/block.json` | dynamic | link |
| B9 | `foreach(…) register_block_type(__DIR__."/build/$b",['render_callback'=>'r'])` | **unknown:** no badge on blocks without `render` | unmatched flag |
| B10 | `register_block_type('shop/old',['render_callback'=>'r'])` | no row | name is not a path |
| B11 | `wp_register_block_metadata_collection(__DIR__.'/build', __DIR__.'/build/blocks-manifest.php')` with `build/cart/block.json` | one row, from `block.json` | test only |
| B12 | the same name in `src/` and `build/` | one row, `src/` | merge |
| B13 | `vendor/x/block.json`, `node_modules/x/block.json`, `myblock.json` | nothing | `is_indexable` |

### Enqueue (C4)

| # | Input | Expected | Red when |
|---|---|---|---|
| E1 | the board's `class Assets`, with its hook, `self::HANDLE` and a 9-line call | JS and CSS `larkspur-shop-front`; `build/front.js · deps: wp-element, wp-i18n`; `build/front.css · deps: none`; both front | constants, merge |
| E2 | functions hooked to `admin_enqueue_scripts`, `enqueue_block_editor_assets` | admin, editor | hook table |
| E3 | `Plugin.php`: `use Acme\Assets;` and `add_action('wp_enqueue_scripts',[Assets::class,'enqueue'])`; `Assets.php`: `namespace Acme; class Assets` | front | cross-file link |
| E4 | E3 without the `use` | **unknown:** no badge | full-name match |
| E5 | a closure, or `fn () => wp_enqueue_script('x','x.js')`, in the `add_action` | front | closure scope |
| E6 | inside a front function: `add_action('wp_footer', function(){ wp_enqueue_script('x','x.js'); })` | **unknown:** no badge | inner hook wins |
| E7 | one function on the front and the admin hook | front, admin | union |
| E8 | on `init`; at file level; in a helper that a hooked function calls; `$loader->add_action('wp_enqueue_scripts',$o,'f')` | **unknown:** no badge | test only |
| E9 | registered on `init`, enqueued by name in a front function | one row, file from the registration, front | merge |
| E10 | registered, never enqueued | row without a badge | enqueue only |
| E11 | `wp_enqueue_script('jquery')` alone | "registered elsewhere" | that case |
| E12 | `get_template_directory_uri().'/js/a.js'`; `$u.'js/a'.$min.'.js'`; `plugins_url('a.js',__FILE__)`; `false`; `$src` | `js/a.js`; `js/a{…}.js`; `a.js`; "no file"; **unknown:** "file not known" | file rules |
| E13 | dependencies missing or `[]`; `array('jquery')`; `$asset['dependencies']`; `['jquery',X]` | none; jquery; **unknown:** "deps: not known"; `jquery, {…}` | dependency rules |
| E14 | `wp_enqueue_style($this->plugin_name, plugin_dir_url(__FILE__).'css/p.css')`, name from a constructor argument | **unknown:** title `{…}`, `css/p.css · deps: none` | keep half-known |
| E15 | `if (is_admin()) { …('x','a.js') } else { …('x','b.js') }` | two rows `x` | one row per file |

### Limits, life cycle and panel

| # | Input, action | Expected | Red when |
|---|---|---|---|
| L1 | 30 constants, each twice the next (C2) | ends within 3 s, `{…}` | step limit |
| L2 | `register_rest_route(` and then 2 MiB of `(` (C2) | ends within 3 s, "not all routes read" | token limit |
| L3 | 10,000 calls with one 500-byte constant (C2) | at most 1 MiB kept | text limit |
| I1 | change `/orders` to `/carts`, save; then delete the file (C2) | one row `/carts`; then none | replace; remove |
| I2 | remove the `add_action` in `Plugin.php` of E3, save (C4) | the badge goes; `Assets.php` is not read again | link made at publish |
| I3 | R1 saved without its last `)` | the row stays | keep last good |
| I4 | site and theme inside it, each with a route and a `block.json`; close either, in both orders (C3) | exactly what the open one covers | `forget` |
| I5 | a folder that left WordPress: a new `block.json`, and a change to a known one (C3) | new one ignored, known one followed | `is_indexable` in `listed` |
| I6 | `max_files` 1, two `block.json` (C3) | one row, one in `capped` | file cap |
| I7 | entry cap 2, a file with 3 routes (C2) | left out, marked over the cap | counting extras |
| I8 | `block.json` as a link to `/dev/zero`, and one over 2 MiB (C3) | ends, 2 files unread | bounded read |
| I9 | a file under `wp-includes` with a route (C2) | not in the tab | core filter (question 3) |
| I10 | 1,201 files (C5) | still 2 rebuilds | one hand-over |
| P1 | 20 hooks, 2 routes (C5) | tabs "Hooks, 20", "REST, 2"; title "WordPress · REST" | tab row, title |
| P2 | tab row focused, Right (C5) | REST is active and has the keyboard | arrow rule |
| P3 | Hooks list focused, Right (C5) | the hook unfolds, no tab change | focus check |
| P4 | keyboard on the tab row, change to an empty tab (C5) | the keyboard stays on the tab row | exception in WPP:1612 |
| P5 | filter `permission_callback` (C5) | only routes without one | search in the second line |
| P6 | filter `xyz`; no routes (C5) | `No routes match "xyz"`; "No REST routes found" | texts |
| P7 | 1 and 18 routes (C5) | "1 route in 1 namespace", "18 routes in 3 namespaces" | singular |
| P8 | text size 16 (C5) | rows 40 px, Hooks rows still 24 px | row height |
| P9 | row R1; row R8 (C5) | "GET /shop/v1/orders, Orders::index, permission can_view, at Rest.php:2"; the second says "no permission_callback registered" | spoken text |
| P10 | Enter on a route, a block, a handle (C5, C6) | the file opens at line 2; `block.json` opens; the PHP line opens | Enter |
| P11 | a new line above the selected route (C5) | the selection stays on it | nearest line |
| P12 | a U+202E character in a route (C5) | shown as an escape | `visible_text` |
| P13 | progress 1,204 of 3,980 on REST (C7) | "Indexing routes in wp-includes", grey rows | words per tab |
| P14 | one route not readable (C7) | "1 not readable · …" with the warning mark; the Hooks footer is unchanged | per-tab warning |
| P15 | 240 px (C7) | tabs wrap, every tab is inside the panel, verb and `:48` stay whole | wrapping |

## 5. Limits, risks, left out

- **Not followed:** values set in a parent class or another file, helper functions, and hook loader classes. Those show `{…}` or no badge.
- **Not seen, the first value is shown:** a property set by a computed name through another variable (`$i->$k = $v`), and a variable that a called function changes by reference.
- **Empty `permission_callback`** (`false`, `''`, `null`, `[]`): WordPress checks nothing then, so the row has the warning too. C5 shows each text through `visible_text`.
- **Least certain part:** the context badge. It is exact or missing, so some plugins will show few badges.
- **More work per file:** files with these calls are parsed twice. Aim: building the lists for 10,000 entries stays under 50 ms in the background. To be measured.
- **When a folder closes** the lists are built on the main thread, as the hooks are today (WPP:247, 313).
- **Merge risk:** C1 touches the Laravel crate. Do not run it beside other Laravel work.
- **Left out:**
  - blocks registered only in PHP (the board says "block.json blocks")
  - script modules
  - scripts named inside `block.json`
  - remembering the last tab
  - the name "WordPress Hooks" in the menus and on the sidebar button (`zenith_menus/src/bar_items.rs:175`, WPP:1585), which will fit less well

## 6. Questions for the owner

1. **Move Laravel's PHP tokenizer to the shared PHP crate?** Recommended: yes. About 200 lines move and nothing changes for Laravel. It is the one step outside the WordPress crate, apart from the icon. If no, the lines are copied and must be fixed twice later.
2. **Show a route with a partly unknown address as `/{…}/orders`?** Recommended: yes. The plan of 30 December (decision 4) leaves such routes out. In plugins built with classes that could hide most of them. If no, they are only counted in the footer.
3. **Leave WordPress's own files out of the three tabs?** Recommended: yes. In a full site, core's own blocks and routes would bury yours. Installed plugins stay listed.
4. **Add one upstream line for the board's layers icon?** Recommended: yes. If no, the existing `Blocks` icon is used and the count stays 0.
5. **Build the nine silent points in section 1 as listed?** Recommended: yes.

### Issues
- RISK: `icons.rs` already has more Zenith lines than K2 named (`ZenithCircleCheck`, `ZenithWindow`, `ZenithNext`), so `ZenithLayers` may pass the limit of 5. Fix: count them against `develop` before C6.
- UNKNOWN: that Left and Right can move the keyboard between two `ZTab`s with `focus_next` and `focus_prev`. Fix: C5 tries this first; otherwise `ZTab` gets a small addition in `zenith_ui`.
- UNKNOWN: that one list part can switch between 24 and 40 px rows. Fix: one list id and scroll handle per tab if not.
- UNKNOWN: `render` in `block.json` and the meaning of the three enqueue hooks are from memory. The REST rules, method values, `register_block_type` and `wp_register_script` were checked in WordPress's docs today. Fix: the builder checks these two.
- RISK: `zenith-tests.yml` does not name `zenith_php_tools`. Fix: the tokenizer's tests stay in the Laravel crate, and C1 runs `zenith_php_tools` from a `test/**` branch.
