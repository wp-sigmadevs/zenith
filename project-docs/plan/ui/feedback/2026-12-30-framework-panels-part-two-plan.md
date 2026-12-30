# Framework panels part two: WordPress, Laravel, Next.js

Planned by reading only, on `ui/boards-batch-1` @ `f31a9effbc`. Nothing was built, run or rendered.

Boards: `project-docs/mockups/claude-design-v3/g4-frameworks/27-wordpress`, `28-laravel`, `29-nextjs`. Part one: `2026-12-27-wp-laravel-next-plan.md` (S0, W1, L1, N1 are built).

Short names:
- WPP = `crates/zenith_wordpress/src/wp_hooks_panel.rs`, WPI = `.../zenith_wordpress.rs`, WPS = `.../setup.rs`
- LAP = `crates/zenith_laravel/src/laravel_panel.rs`, LAI = `.../zenith_laravel.rs`, LAS = `.../setup.rs`
- NXP = `crates/zenith_nextjs/src/nextjs_panel.rs`, NXI = `.../zenith_nextjs.rs`, NXS = `.../setup.rs`
- PHP = `crates/zenith_php_tools/src/`, KIT = `crates/zenith_ui/src/`

## 1. Decisions

1. **Bucket: fork crates for the panels.** A language server or an extension cannot draw a tool window. The WordPress "not found" fix is a message to the existing language server.
2. **Upstream lines: 3 of 5, all in one optional commit (K2).** Every other chunk needs 0.
3. **No new third-party dependency and no download.** `serde_json` moves from dev-dependency to dependency in `zenith_welcome`.
4. **A route we cannot work out is left out,** never shown with a wrong address or name.
5. **Texts say what really happened.** The boards describe a hook server and an artisan run that do not exist yet. Until they do, the card keeps the board's look with a true text.
6. **Kept from part one, not asked again:** field 26 px, icon button 24 px, chip 20 px (tokens win over 28, 28, 24); fold with Left and Right; Laravel keeps Views; widths 460, 620, 480.
7. **Narrow panels wrap, they do not scroll,** as in Problems. (TODO still scrolls sideways: seen on screen 2026-12-30, the fix waits for the owner.)

## 2. Board against today

Sizes: S = under about 60 lines, M = up to about 250, L = more.

### 2.1 WordPress

Already as on the board: title, filter with cmd-F, Re-index, chips with counts and check mark, column heads, hook rows, definition rows, listener rows, footer keys, width (WPP:468-600, 754-882, 989, 1062, 1078).

| Board element or state | Today | Gap | Size, chunk |
|---|---|---|---|
| Options button (three dots) | none, WPP:1062 | missing | S, K2 + WP-B |
| `Assets::enqueue` | `$this->enqueue`, WPP:932-949, parser WPI:887 | class not known | S, WP-A |
| "pattern" badge, tooltip "Dynamic hook name, matched as a pattern" | none; `'save_post_' . $x` is stored as `save_post_`, WPI:780 | missing | M, WP-A + WP-B |
| Row tooltip "Jump to includes/Core/Assets.php:18" with Enter key | none | missing | S, WP-B |
| Footer "core 6.8" | `N hooks · N files`, WPP:503 | version not read | S, WP-A + WP-B |
| Call with the hook name on the next line | missed, WPI:693 | missing | S, WP-A |
| Loading: "Indexing hooks in wp-includes", "1,204 / 3,980 files", bar, nine grey rows, "Panel stays usable: results stream in" | none; the worker has no counters, WPS:298 | missing | M, WP-A + WP-B |
| Empty: text and two buttons | title and "Re-index" only, WPP:601-613 | text, "Index project only", "Set WordPress core path…" | S, WP-B; path button WP-D |
| Error: "Hook index stopped", old list marked stale | none; unreadable files are skipped silently | question 6 | S, WP-B |
| No match while only a chip filters | says `No hooks match ""`, WPP:615 | wrong text | S, WP-B |
| Sidebar icon: hook | `ZenithBookCopy`, WPP:998; `ZenithHook` exists | one line | S, WP-B |
| Tabs REST, Blocks, Enqueue | none | missing | L, WP-C |

Not in this plan: gutter bolts and the hover card (editor work, UI-26 chunk 26.5).

### 2.2 Laravel

Already as on the board: tabs with counts, field text, chips, four columns, method colours, `OrderController@index`, width (LAP:380, 529-546, 572-679, 764-828, 948).

| Board element or state | Today | Gap | Size, chunk |
|---|---|---|---|
| Options button | none, LAP:1035 | missing | S, K2 + LA-B |
| Routes without a name, shown as "–" | left out, LAI:366-532 | missing | M, LA-A + LA-B |
| `Closure`, `DashboardController` | "–", LAP:806-826 | action not read | S, LA-A |
| Routes in groups | listed with the **wrong** address and name; the editor's route-name list offers the wrong names too | wrong data | M, LA-A |
| `Route::resource`, `apiResource` | ignored | missing | M, LA-A |
| `/api/v1/…` for `routes/api.php` | address as written | question 4 | S, LA-A |
| Order: as in the files | by name, LAI:181 | question 3 | S, LA-B |
| Footer "42 routes · …" | "N named routes · routes/*.php", LAP:854-866 | drop "named" | S, LA-B |
| Empty: "No routes found", "Add routes to routes/web.php or routes/api.php.", Refresh with icon | "No named routes found", no icon, LAP:682-713 | text, icon | S, LA-B |
| Loading: spinner, line, grey rows | none | missing | S, LA-B |
| Error: "artisan exited with code 1", last good list | none | only with LA-C | M, LA-C |
| Sidebar and empty icon: route | `Server`, LAP:690, 952 | new icon | S, K2 + LA-B |
| "route:list 0.9 s", "open action" | "routes/*.php", "open route" | needs artisan | L, LA-C |
| Artisan tab | none | missing | L, LA-D |
| Keys tab | parsers exist but nothing calls them, LAI:534, 590 | missing | L, LA-E |
| Completion list with method badges | names only | missing | M, LA-F |

### 2.3 Next.js

Already as on the board: field, Re-scan, chips, tree, badges for page, layout, loading, error, methods and API, group names, two section heads, width (NXP:436-450, 911-980).

| Board element or state | Today | Gap | Size, chunk |
|---|---|---|---|
| Options button | none, NXP:1083 | missing | S, K2 + NX-B |
| Column "RUNS ON", SERVER and CLIENT badges with icon | none; `detect_component_boundary` NXI:280 is not used by the panel | missing | M, NX-A + NX-B |
| Badge "⚠ 1" (client hook in a Server Component) | `analyze_component_safety` NXI:308 has no caller | missing | M, NX-C |
| Section "PAGES/ · PAGES ROUTER" | none | missing | M, NX-A + NX-B |
| Section "SERVER ACTIONS · 4" | none | missing | M, NX-A + NX-B |
| "used in 2 files", "unused" | none | needs a search over the whole project; left out | none |
| `/shop/*`, `/shop{/*}` | `/shop/*{slug}`, `/shop/*{slug}?` | display text only | S, NX-B |
| Footer "next 15.1 · 31 routes" | "N routes" | version not read | S, NX-A + NX-B |
| Empty: "No app/ or pages/ folder", text, two buttons | one grey line, NXP:893-908 | card and buttons | S, NX-B; create button NX-D |
| Loading: "Scanning app/ and pages/" | none | missing | S, NX-B |
| Error: "Could not read 2 route files", "PARTIAL RESULTS" | dropped silently, NXS:452 | missing | S, NX-A + NX-B |
| Fold arrows on layout rows | none | question 11 | S |
| Apps in subfolders | only `app/` and `src/app/` at the root, NXI:74, 109 | missing | M, NX-A + NX-B |
| Sidebar icon: N in a circle | `Code`, NXP:984 | question 10 | S |

"1 routes" is already fixed in both panels (NXP:911-917 with a test; LAP `footer_text` with a test). Remove it from the open lists.

### 2.4 Shared by the three panels

- The chip rows do not wrap at 240 px (WPP:560, LAP:624, NXP chips row). Add `flex_wrap` with a 6 px row gap.
- In the bottom dock the panel's own title appears under the dock's tab row. Hide it there, as in Problems and TODO.
- Laravel and Next.js copy and sort their lists on the main thread while holding the lock (LAP:154, NXP:238). WordPress already builds in the background (WPS:298-365).

## 3. Data: input and expected output

### 3.1 Laravel routes (LA-A)

New file `crates/zenith_laravel/src/route_scan.rs`: one pass over the text with a stack of open groups, aware of strings, comments and brackets. `parse_route_file` stays and returns only named routes, so completion keeps its source. A new list holds all routes. The name becomes optional there.

| Input | Expected |
|---|---|
| `Route::resource('orders', OrderController::class);` on line 5 | 7 routes, all line 5 (table below) |
| `Route::apiResource('orders', OrderController::class);` | the same without create and edit: 5 |
| `…resource('orders', C::class)->only(['index','show']);` | `orders.index`, `orders.show` |
| `…->except('destroy');` | 6 routes |
| `Route::resource('photos.comments', C::class);` | show = `/photos/{photo}/comments/{comment}`, `photos.comments.show` |
| `Route::resource('categories', C::class);` | show = `/categories/{category}` |
| a resource followed by `->shallow()`, `->parameters(…)`, or `->names([…])` with a list | the resource is left out |
| `Route::prefix('admin')->name('admin.')->group(function () { Route::get('/a','C@a')->name('a'); });` | GET `/admin/a`, `admin.a` |
| the same with an inner `Route::prefix('b')->name('b.')->group(…)` | `/admin/b/a`, `admin.b.a` |
| `Route::group(['prefix'=>'admin','as'=>'admin.'], function () {…});` | as the first group row |
| `Route::controller(OrderController::class)->group(function () { Route::get('/orders/{id}','show'); });` | `OrderController@show` |
| `Route::prefix('admin')->get('/a','C@a')->name('a');` | `/admin/a`, `a` |
| `Route::name('admin.')->get('/c','C@c')->name('c');` | `/c`, `admin.c` |
| `Route::prefix($x)->group(…)` or `prefix(config('a'))` | every route inside is left out |
| `Route::get('/up', fn () => 'ok');` | no name, action `Closure` |
| `Route::get('/dashboard', DashboardController::class)->name('dashboard');` | action `DashboardController` |
| a route after the group's `});` | without the group's prefix |

Resource table for `orders`:

| Method | Address | Name | Action |
|---|---|---|---|
| GET | /orders | orders.index | index |
| GET | /orders/create | orders.create | create |
| POST | /orders | orders.store | store |
| GET | /orders/{order} | orders.show | show |
| GET | /orders/{order}/edit | orders.edit | edit |
| PUT | /orders/{order} | orders.update | update |
| DELETE | /orders/{order} | orders.destroy | destroy |

- The board shows PUT for update. The row also says "PUT or PATCH" in its tooltip and spoken text.
- Singular form of the parameter: `ies` → `y`; `sses`, `shes`, `ches`, `xes`, `zes` lose `es`; `ss` stays; otherwise a final `s` goes; `-` → `_`. Rare words can be off until route:list is used.
- With a group prefix the address is joined with single slashes. Without one it stays as written. The panel adds a missing first `/` for display only.
- Checked in Laravel's docs (13.x): group prefix and name are added up, controller groups, `api:` with `apiPrefix:` in `bootstrap/app.php`. From memory, for the builder to check: the seven names, dotted names, singular rules.
- For `/api` (question 4): `bootstrap/app.php` has `api:` and no `apiPrefix:` → `/api`. `apiPrefix: 'api/admin'` → `/api/admin`. File missing or neither present → as written.

### 3.2 Next.js (NX-A)

| Input | Expected |
|---|---|
| `apps/web/package.json` with `{"dependencies":{"next":"15.1.0"}}` and `apps/web/app/page.tsx` | app `apps/web`, page `/` |
| `apps/web/next.config.ts` and `apps/web/src/app/a/page.tsx` | app `apps/web`, page `/a` |
| `lib/app/page.tsx`, no such package.json or config in `lib` | nothing |
| `node_modules/x/package.json` with `next` | nothing |
| `{"name":"next"}` alone in package.json | not a Next.js project (today it is) |
| `pages/legacy/faq.tsx` | `/legacy/faq`, PAGE, CLIENT |
| `pages/index.tsx` | `/` |
| `pages/api/health.ts` | `/api/health`, API, no method badge, no runs-on badge |
| `pages/_app.tsx`, `_document.tsx`, `_error.tsx` | nothing |
| `// note` then `"use client"` then imports | CLIENT |
| `/* note */ "use client";` | CLIENT |
| `"use client"; // why` | CLIENT (today SERVER) |
| `import x from 'x'` then `"use client"` | SERVER (today CLIENT; the docs require the directive before any import) |
| `actions/cart.ts`: `'use server'` first, line 8 `export async function addToCart(` | action `addToCart`, `actions/cart.ts:8` |
| the same with `export const placeOrder = async (` | action `placeOrder` |
| `'use server'` inside a function | not listed |
| version `"^15.1.0"`, `"15.1"`, `"~15.1.3"` | "next 15.1" |
| version `"latest"`, `"workspace:*"`, `"catalog:"`, a git address | no version in the footer |
| two apps with different versions | no version in the footer |
| a route handler that cannot be opened or is over 1 MiB | counted, first path kept for the banner |

- Limits: package.json at most 5 folders deep, 500 read, 50 apps, the existing size cap. For pages and layouts only the first 16 KiB are read. For server actions the first 512 bytes decide, then the whole file up to 1 MiB, 500 actions per file.
- `classify` and `calculate_route_path` keep their results, because tests pin them. Add `classify_in(app, path)` and `pages_route_path` beside them.
- Next.js ignores `src/app` when `app` exists beside it. We list both today and a test expects it. Not changed.

### 3.3 Welcome label (D), `crates/zenith_welcome/src/detect.rs:71-87`

Read `package.json` with `load_head` (256 KiB), parse it, look for the key `next` in `dependencies` or `devDependencies`.

| package.json (no next.config file) | Label |
|---|---|
| `{"dependencies":{"next":"15.1.0"}}` | Next.js |
| `{"devDependencies":{"next":"15"}}` | Next.js |
| `{"name":"next"}`, `{"dependencies":{"next-auth":"5"}}`, `{}`, broken JSON | Node |
| with an `artisan` file beside it | Laravel |

### 3.4 WordPress (WP-A)

| Input | Expected |
|---|---|
| `class Assets {` … `add_action('wp_enqueue_scripts', [ $this, 'enqueue' ]);` | `Assets::enqueue` |
| `[ self::class, 'x' ]`, `[ static::class, 'x' ]`, `[ __CLASS__, 'x' ]` in it | `Assets::x` |
| `[ $this, 'x' ]` with no class above, or in `new class {` | as today |
| `add_action(` line end `'init', 'boot' );` | hook `init`, listener `boot`, line of `add_action` |
| `do_action("save_post_{$post->post_type}", …)` | that name as written, pattern |
| `do_action('save_post_' . $type)` | `save_post_{…}`, pattern |
| `add_action('save_post_product', 'f')` with either line above | `f` is also listed under the pattern; its own hook row stays |
| `do_action("{$hook}")` | pattern badge, nothing matched |
| `do_action('init')`, `do_action("init")` | no badge |
| `wp-includes/version.php`: `$wp_version = '6.8.1';` | "core 6.8.1" |
| no such file, or a value that is not a version | no "core" part |

- The class is the nearest `class` or `trait` line above.
- A pattern matches on its fixed start (4 letters or more) and fixed end. Use a sorted list and a range lookup, never every name against every pattern.
- A call may run over 8 lines and 4 KiB.
- Progress: files done, files queued, and the top folder of the round's first file. Waiting files move to a sorted map (`BTreeMap`) so folders come in order.

## 4. WordPress functions shown as "not found" (chunk P)

**Cause.** PHPantom knows no WordPress functions unless a stub package is in the project's `vendor/`. Zenith gives it none: `write_own_config` (PHP`phpantom.rs:282`) writes only library folders. An earlier try used the key `stubs.paths` in the editor options; the pinned version reads `stubs.path`, one folder.

**What is there already.**
- Detection of a theme (`style.css` with `Theme Name:`) or plugin (`Plugin Name:`): PHP`zenith_php_tools.rs:54, 75`.
- The stub file, once the user has installed Zenith's WordPress tools: `php-stubs/wordpress-stubs` v7.1.2, pinned in `crates/zenith_php_tools/profiles/wordpress/composer.lock:107`, 5,956,981 bytes unpacked. It has `add_action`, `add_filter`, `wp_enqueue_style` and `get_stylesheet_uri`.

**Recommended: tell PHPantom where that folder is, per project.** After it starts, Zenith sends `{"stubs":{"path":"<folder>"}}` as `workspace/didChangeConfiguration`.

Send only if all of these hold:
1. the folder is a WordPress theme, plugin or site by today's rule;
2. it has no `wp-includes/`;
3. it has no `vendor/php-stubs/wordpress-stubs`;
4. no external library folder contains `wp-includes`;
5. the stub folder exists.

The reason for 2 to 4: this package wins over real code, and "go to definition" would then land in the stub.

| Way | Good | Bad |
|---|---|---|
| **Message per project** | no upstream line, no download, nothing in the project, works offline once installed | needs the WordPress tools |
| Also ship the file in the app | works for everyone, offline | about 6 MB, changes the build scripts, needs a yes (question 1) |
| Own download | works without Composer | new download code |
| Write it into Zenith's global PHPantom file | simple | Laravel projects would get WordPress functions too |
| Write `.phpantom.toml` in the project | simple | puts a machine path in the user's repository |
| The user runs Composer | works by itself | changes the user's project |

- **Licence:** the lock file and the package's LICENSE say MIT. To check before shipping it in the app: whether its texts, taken from WordPress (GPL), need a further notice.
- **Offline:** yes, after the first install. **Trust:** PHPantom starts only in a trusted folder; the message adds no new start.
- **Code:** new file `crates/zenith_php_tools/src/wordpress_stubs.rs`, one new branch in the subscription at `zenith_php_tools.rs:907`. Send again after an install ends (`Installing`, :916). A restart gives a new server and so a new message.
- **To check in the app:** that open files lose their marks without a restart, and PHPantom's memory and start time with the stubs.
- **Not covered:** WooCommerce and other plugins' functions; older PHPantom versions ignore the message.

## 5. Chunks

One commit each. Chunks in the same round share no files.

**Round 1**

| Chunk | Files | Tier | Upstream |
|---|---|---|---|
| **P** stubs message | PHP`wordpress_stubs.rs` (new), PHP`zenith_php_tools.rs` | T2 | 0 |
| **D** Welcome label | `crates/zenith_welcome/src/detect.rs`, its `Cargo.toml` | T2 | 0 |
| **K1** shared parts | KIT`surface.rs`, KIT`progress.rs`, KIT`zenith_ui.rs` | T1 | 0 |
| **K2** icon and menu | below | T1 | 3 |
| **WP-A** index | WPI, WPS | T2 | 0 |
| **LA-A** routes | `route_scan.rs` (new), LAI, LAS | T2 | 0 |
| **NX-A** index | NXI, NXS, new `apps.rs`, `actions.rs` | T2 | 0 |

- **K1:** `EmptyState::tool()` with the boards' values: 44 px box, window radius, gap 8, padding 24 and 28, title and text at base size, no width limit of its own. `ZBanner::below()`: buttons under the text, 6 px above them. `tool_skeleton(id, widths)`: rows of 18 × 14, name × 10, 22 × 10, gap 14, padding 8 and 14. Existing looks do not change.
- **K2, the three upstream lines,** each named:
  1. `crates/icons/src/icons.rs`: `ZenithRoute,` (with `assets/icons/zenith_route.svg` from Lucide and its name in `LICENSE-LUCIDE-zenith.txt`). Later, beyond the three: `ZenithCircleCheck,` and `ZenithWindow,` (`cb4203396c`), because `test_no_dangling_icons` was red for two older files.
  2. `crates/workspace/src/dock.rs:1947`: `fn zenith_panel_menu` becomes `pub fn`. This is Zenith's own block at the end of the file.
  3. The same function: `.aria_label("Options")`. The button has no name today, in any tool window.

  Without K2 everything else still works; the options button and the route icon are missing.

**Round 2** (after K1 and the crate's round 1 chunk)

| Chunk | Files | Tier |
|---|---|---|
| **WP-B** | WPP, and in WPS only the calls that hand over progress and unread files | T1 |
| **LA-B** | LAP, and in LAS the background build of the list | T1 |
| **NX-B** | NXP, and in NXS the background build of the list | T1 |

Fixed values for round 2:
- Options button: `zenith_panel_menu` with the panel and its dock from `Workspace::dock_at_position`. Own header hidden when the panel is in the bottom dock and `RailsActive` is set.
- WordPress loading shows only when more than 500 files (one round) are queued, so a save never flashes it. Padding 12, 12, 4, gap 10, name of the folder in code font, count at the right, 4 px bar. Rows replace the grey rows as soon as there are any; bar and footer text stay until the end.
- Laravel and Next.js loading shows until the first list arrives: 15 px spinner, base size text, gap 8, padding 12. Laravel says "Reading routes/*.php" until LA-C.
- WordPress empty text: "This folder has a plugin header but the index is empty." For a theme: "a theme header". For a site: "No PHP files were found." The core sentence and button come with WP-D.
- Next.js error card: "Could not read 2 route files", then "app/x/route.ts could not be opened or is too large. Routes from the other 29 files are shown.", buttons "Open file" and "Re-scan", then the head "PARTIAL RESULTS". One file: "Could not read 1 route file".
- "Open next.config.mjs" uses the real file name and shows only when the file exists.
- Several apps: one head per app, `APPS/WEB/APP/ · APP ROUTER`. Row and fold keys are app plus address.
- Numbers with `ui::utils::format_number_with_commas`.

**Round 3** (each needs the owner's yes)

| Chunk | What | Tier |
|---|---|---|
| **WP-C** | tabs REST, Blocks, Enqueue; title "WordPress · REST" | T2 |
| **WP-D** | setting `zenith.wordpress.core_path` in `crates/settings_content/src/zenith.rs` (Zenith's own file) and the button | T2 |
| **LA-C** | `php artisan route:list --json`: UI-27 chunk 27.3, decisions D4 and D5 | T2 |
| **LA-D** | Artisan tab, runs in a terminal tab: UI-27 27.4 | T2 |
| **LA-E** | Keys tab, Config and Lang first, Env last: UI-27 27.5, D7 | T2 |
| **LA-F** | completion with method and address: UI-27 27.6 (after P) | T1 |
| **NX-C** | "⚠ 1" and the matching problem and quick fix: UI-28 D5, D6 | T2 |
| **NX-D** | "Create app/page.tsx" | T2 |
| **P2** | ship the stub file in the app | T2 |

WP-C data, input and expected:

| Input | Expected |
|---|---|
| `register_rest_route('shop/v1','/orders',['methods'=>'GET','callback'=>[Orders::class,'index'],'permission_callback'=>'can_view']);` | GET `/shop/v1/orders`, `Orders::index · permission: can_view` |
| `'methods' => WP_REST_Server::CREATABLE` | POST |
| no `permission_callback` | the board's warning badge and text |
| `block.json` with `name`, `title`, `render` | row with badge dynamic; without `render`: static |
| `wp_enqueue_script('front', …'build/front.js'…, ['wp-element','wp-i18n'])` in a function hooked to `wp_enqueue_scripts` | JS, `front`, "deps: wp-element, wp-i18n", badge front |
| the same with `admin_enqueue_scripts`, `enqueue_block_editor_assets` | admin, editor |
| a function hooked to nothing we know | no context badge |

Files that more than one round 3 chunk touches: `assets/keymaps/zenith.json`, `crates/settings_content/src/zenith.rs`. Do those chunks one after another.

**Last: docs (T0).** Plans 19, 25, 40, 41, 42, UI-26, UI-27, UI-28, HANDOFF §2, fork-findings.

**Gate, on GitHub, never on the office Mac:** tests and clippy with `--all-targets -- -D warnings` for the touched crates, then `cargo check --locked -p zenith`, then the red proof. `zenith-tests.yml:28-29` does not list `zenith_php_tools` or `zenith_welcome`; run those two from a `test/**` branch.

## 6. Tests

| Chunk | Input | Action | Expected | Fails without |
|---|---|---|---|---|
| P | theme folder, stub folder present | decide | the stub folder | the new function |
| P | the same plus `wp-includes/` | decide | none | rule 2 |
| P | the same plus `vendor/php-stubs/wordpress-stubs` | decide | none | rule 3 |
| P | library list with `/x/wp-includes` | decide | none | rule 4 |
| P | Laravel folder | decide | none | rule 1 |
| P | theme, fake server named `phpantom` | open a PHP file | one message `{"stubs":{"path":"…/wordpress-stubs"}}` | the subscription |
| P | theme, fake server with another name | open a PHP file | no such message | the name check |
| P | stub folder appears, install ends | wait | the message is sent | the second send |
| D | each row of 3.3 | detect | the label | reading package.json |
| K1 | `EmptyState::tool()` | draw | mark 44 px | the new look |
| K1 | `ZBanner::below()`, 240 px wide | draw | button top is under text bottom | the new look |
| K2 | any tool window | read the accessibility tree | a button named "Options" | the third line |
| WP-A | each row of 3.4 | index | as listed | its rule |
| WP-A | 100,000 names, 1,000 patterns | build the list | ends within the time of the existing linear tests | the range lookup |
| WP-A | 1,200 files | index | done goes 500, 1,000, 1,200 of 1,200 | the counters |
| WP-A | a file under `wp-includes` in the round | index | folder `wp-includes` | the sorted map |
| WP-B | progress 1,204 of 3,980, no hooks | draw | "Indexing hooks in wp-includes", "1,204 / 3,980 files", grey rows | the loading state |
| WP-B | the same with one hook | draw | the row and the bar, no grey rows | the switch |
| WP-B | one file saved | wait | no loading state | the 500 limit |
| WP-B | empty index in a theme | draw | "This folder has a theme header but the index is empty." | the text |
| WP-B | chip Filters, no text, no filters | draw | "No filters found" | the text fix |
| WP-B | focus on "Index project only", hooks arrive | wait | focus in the list | moving the focus |
| WP-B | pattern hook | read the row | contains "pattern" | the spoken text |
| WP-B | bottom dock with `RailsActive` | draw | no `zenith-wp-header` | the hide rule |
| WP-B | 240 px, counts of 5 digits | draw | every chip ends inside the panel | wrapping |
| LA-A | each row of 3.1 | parse | as listed | its rule |
| LA-A | a prefix in a comment or string | parse | not used | the scanner |
| LA-A | 100,000 open `group(` calls | parse | ends quickly, at most 64 levels kept | the depth limit |
| LA-A | a named and an unnamed route | completion | only the name | the filter |
| LA-B | `Route::get('/up', fn () => 'ok')` | draw | "–" and "Closure", spoken "no name" | the row |
| LA-B | 1 and 42 routes | footer | "1 route · routes/*.php", "42 routes · routes/*.php" | the text |
| LA-B | index changes | wait | list built in the background, once per change round | the background build |
| LA-B | 300 and 240 px | draw | chips inside the panel | wrapping |
| NX-A | each row of 3.2 | scan | as listed | its rule |
| NX-A | 600 package.json files | scan | at most 500 read | the limit |
| NX-A | `apps/web/package.json` gains `next` | save | the panel lists `apps/web` | the change event |
| NX-B | two apps, both with `/` | draw | two heads, two rows, folding one leaves the other | the row key |
| NX-B | `app/shop/[...slug]/page.tsx` | draw | `/shop/*` | the display text |
| NX-B | `app/shop/[[...slug]]/page.tsx` | draw | `/shop{/*}` | the display text |
| NX-B | client page | read the row | contains "Client Component" | the spoken text |
| NX-B | 2 unread, 29 read | draw | the error card and "PARTIAL RESULTS" | the state |
| NX-B | `next` in package.json, no folders | draw | "No app/ or pages/ folder" | the card |

### Existing tests that change: the owner's yes is needed

| Test | Today | New |
|---|---|---|
| LAI:765 `test_a_verb_after_other_calls_is_read` | two routes | also `admin.c`, GET, `/c`, line 6 |
| LAI:795 `test_an_as_prefix_before_the_verb_leaves_the_route_out` | nothing | `admin.c`, GET, `/c`, line 2 (new name for the test) |
| LAI:802 `test_a_name_after_a_semicolon_is_not_the_earlier_routes` | nothing | `b`, `/b`, line 2 and `d`, `/d`, line 4 |
| LAI:823 `test_a_uri_prefix_before_the_verb_leaves_the_route_out` | nothing | `a`, `/admin/a`, line 2 and `b`, `/admin/b`, line 3 (new name) |
| LAP `tabs_and_footer_say_the_counts` (:1747, :1754) | "2 named routes", "1 of 2 named routes" | without "named" |
| LAP `a_chip_is_pressed_by_keyboard_and_the_texts_follow` (:1873) | "0 of 2 named routes" | without "named" |
| LAP `test_footer_text_counts_one_in_the_singular` (:1987, :1991) | "1 named route", "42 named routes" | without "named" |
| LAP `no_named_route_offers_the_web_routes_file` (:1771) | "No named routes found" | "No routes found" |

- With question 3 (order as in the files) the order tests may change too: LAP:1132, :1256, :1410. If a fixture holds an unnamed route its count changes; check LAS:998.
- The builder lists every further change and stops for a yes.
- No existing WordPress, Next.js, Welcome or `zenith_ui` test should change.

## 7. Accessibility

- Every new button has a name: "Options", "Open file", "Re-scan", "Index project only".
- Badges are spoken as words: "pattern", "Server Component", "Client Component", "API route", "PUT or PATCH". Colour is never the only sign; SERVER and CLIENT have an icon and text.
- The filter keeps speaking the selected row through `set_aria_description`, with the new words.
- When a focused button disappears (empty card, error card), the panel moves the focus to the list itself.
- Tab order: section tabs, field, re-index, chips, error buttons, list. Up and Down stay in the list, Left and Right as today.
- The bar has a name and a value (`Progress::new`). Grey rows are not in the accessibility tree.
- The pinned gpui has no live regions. Status texts are status nodes, never announced per batch. Whether VoiceOver speaks a change is unverified.
- Tooltips repeat what the row already says, because a keyboard user does not get them.

## 8. Limits

| What | Limit |
|---|---|
| Files | WordPress 20,000 per folder; Next.js 20,000 per folder, 100,000 in all; Laravel as today |
| Panel updates while indexing | at most one per 500 ms (WordPress today); the same for Laravel and Next.js |
| Main thread | no parsing, sorting or file reading; only the rows in view are built |
| Lock | held only to insert, remove or copy |
| Row rebuild for 20,000 hooks | aim under 8 ms; to be measured |
| New reads | the bounded reader each crate already uses |

Look at each panel in the production build, light and dark, at 240, 300, 360 px and the default width:
- chips wrap, buttons stay inside, URL and method name stay readable (existing width tests stay green);
- light theme: grey rows visible on the panel, SERVER and CLIENT text at 4.5:1, icons at 3:1;
- in a narrow Next.js row the kind badges give way before the address, and SERVER or CLIENT stays.

## 9. Risks

- **Groups are the hardest part.** A wrong prefix is worse than a missing route. The scanner leaves out what it cannot read.
- **More lookups in the editor.** Route-name completion will offer corrected names. People used to the old, wrong ones will notice.
- **More Next.js files are read** than today (every page and layout, and the head of every script). The limits above hold the cost.
- **PHPantom reads a 6 MB stub file** per WordPress project. Cost unknown.
- **The stubs are WordPress 7.1.** A function removed or added in another version is judged by 7.1.
- **Merge hot spots:** `icons.rs` and `dock.rs` in K2, `zenith.json` in round 3.

## 10. Questions for the owner

**Needs a yes**

1. Ship the WordPress function list inside the app too (about 6 MB), so it works without installing the PHP tools? **Yes, as a second step (P2),** after the licence check.
2. List routes without a name, join group prefixes, and change the eight tests above? **Yes.**
3. Show Laravel routes in the order of the files, as on the board, not by name? **Yes.** Related routes stay together.
4. Put `/api` before the routes of `routes/api.php`, read from `bootstrap/app.php`? **Yes.** If the file does not say so, the address stays as written.
5. Run `php artisan route:list` in trusted projects, then the Artisan tab and the Keys tab? **Yes, one after another, after round 2.** In Keys, Config and Lang first, `.env` last.
6. The WordPress error card talks about a hook server that Zenith does not have. Show "Could not read N files" in the same style? **Yes,** and no "Hook index stopped".
7. Build the REST, Blocks and Enqueue tabs? **Yes, after round 2.**
8. Add a setting for a WordPress core folder, with the button "Set WordPress core path…"? **Yes, own chunk.** Until then the button is not shown.
9. May "Create app/page.tsx" write a small page file? **Yes,** only on a click and never over an existing file.
10. The Next.js icon on the board is an N in a circle, close to the Next.js logo. Use it? **No, keep today's icon.** I cannot judge the trademark side. The hook and route icons: **yes.**

**The boards are silent or disagree; without an answer the recommendation is built**

11. Layout rows have a fold arrow on the board but nothing to fold. **No arrow.**
12. "31 routes" counts four server actions as routes. **Follow the board** in the chip and the footer.
13. Several Next.js apps in one folder: **one section per app.**
14. What the options menu holds: **the same menu as every other tool window** (Move to, Resize, Hide).
15. "0 args" on every listener. WordPress passes one by default, and Zenith shows the number only when it is not one. **Keep.**
16. The board's listener row says line 18, its editor marks 16. **Keep the line where the hook is registered.**
17. A Pages Router API shows GET on the board, but its file does not declare a method. **Show only API.**
18. More than 20,000 PHP files: today the rest is silently left out. **Add a line in the footer area, as TODO does.**
19. Four tabs in a 240 px WordPress panel: **they wrap to a second line.**
