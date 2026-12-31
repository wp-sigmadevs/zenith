# 19 — WordPress Tools (F1)

> **Status (2026-12-31):** 🟨 wired (`crates/zenith/src/zenith.rs:68`, `zenith_wordpress::init`). Framework panels part two (rounds 1 and 2 of [the plan](ui/feedback/2026-12-30-framework-panels-part-two-plan.md)): built, on-screen check against the boards still open.

## Goal

WordPress plugin/theme tooling that goes beyond PhpStorm's WP support.

## Parity checklist

- [ ] Go to hook definition: from `add_action('init', …)` / `add_filter` → all `do_action('init')` / `apply_filters` sites (incl. WP core in `wp-includes`) (must)
- [ ] Reverse: from `do_action('x')` → all listeners (must)
- [ ] Hook name completion (core + project + installed plugins) (must)
- [ ] Hover on hook: docblock, params, since-version, source (must)
- [ ] Callback resolution: string callbacks `'my_fn'`, `[$this, 'method']`, `[Class::class, 'm']`, closures → go-to callback (must)
- [ ] Hooks panel: tree of hooks in project, listeners per hook, priority/args shown (must)
- [ ] Template hierarchy navigation: from `single-product.php` show fallback chain; `get_template_part('a','b')` → file (must)
- [ ] `wp_enqueue_script/style` handle navigation + asset file go-to (later)
- [ ] Shortcode / block (`block.json`) navigation (later)
- [ ] WPCS + PHPCompatibility via inspections (21) (must)
- [ ] `wp-cli` command runner via tasks / panel (later)
- [ ] Plugin/theme scaffolds via templates (20) (must)

## Architecture (extension-first, see 16)

- **`wp-hooks-ls`**: language server (Rust, reuse tree-sitter-php), also usable in stock Zed:
  - Indexes `add_action|add_filter|remove_*|do_action|do_action_ref_array|apply_filters|apply_filters_ref_array|has_action|has_filter` calls with literal or simple-concatenated names (dynamic names `"save_post_{$type}"` → pattern match).
  - Index scope: project + configured WP core path (`wp_core_path` setting or detected from `ABSPATH`/`wp-config.php` / composer `johnpbloch/wordpress`) + `wp-content/plugins/*` optionally.
  - LSP features: `textDocument/definition` & `references` on hook string, completion inside hook-name string, hover with docblock.
  - Core hook docs: parse `@since`, `@param` docblocks above `do_action` (WP core is well documented).
  - Persistent index cache (`~/.cache/wp-hooks-ls/<hash>`).
- **Zenith `zenith_wordpress` crate**: Hooks panel + template hierarchy view; queries the LS via custom LSP requests (`wpHooks/list`, `wpHooks/listeners`).
- Template hierarchy: rules table from WP template hierarchy docs encoded as data; resolve against active theme + parent theme (`Template:` header in `style.css`).

## Settings

```json
"zenith": { "wordpress": { "enabled": true, "dock": "right" } }
```

`dock` is `"left"`, `"bottom"` or `"right"`. Planned, not built: `core_path`, `index_plugins`, `index_vendor`.

## Progress (crate `zenith_wordpress`)

| Step | State | Commit |
|---|---|---|
| M1 Hook Indexer & Core Specs | ✅ Streaming PHP parser, `do_action`/`apply_filters` definitions with docblocks & `@since`/`@param`, `add_action`/`add_filter` listeners with string, array (`$this`, `::class`), and closure callbacks, priority, accepted args; built-in WordPress core hooks registry; prefix completion & hover docs; incremental file removal/indexing; clippy clean; sabotage tested. | `d2529b4dfc` |
| M2 Hooks Panel UI | ✅ Dock panel (`WpHooksPanel`) implementing `Panel`, `Focusable`, `EventEmitter`; All / Actions / Filters tabs; search filter; expandable hook rows with chevrons and listener counts; callback descriptions, priority badges, and definition lines; click-to-jump to file and line via `workspace.open_abs_path`; action `ToggleWpHooksPanel`; tested with `gpui::test`. | `f7cf0730e6` |
| Panel as on board 27, Hooks tab (UI-26 chunks 26.1 to 26.3) | ✅ Built and reviewed; seen on screen 2026-12-31 in build `93553af`, dark and light, 268 to 620 px, bottom dock, loading. REST, Blocks and Enqueue tabs, core path, gutter marks and hover card are not built. | `a2ad6dc426`, `1bd3443d9d` |
| M3 Template Hierarchy | ⬜ | — |

## Implemented in

`crates/zenith_wordpress` (Hooks tool window); `crates/zenith_php_tools/src/wordpress_stubs.rs` (sends `stubs.path` to PHPantom for WordPress projects that do not bring WordPress or its stubs).

- Built: chips All / Actions / Filters with counts, pattern hooks, `Class::method` listeners, calls over several lines, indexing progress for more than 500 files, empty, no-match and "Could not read N files" states, `core <version>` in the footer, options menu, hook icon.
- Deviations: no language server (`wp-hooks-ls` is not built); the panel has its own indexer.
- Known gaps: REST, Blocks and Enqueue tabs; core path setting; gutter marks and hook hover; template hierarchy. PHPantom stubs do not cover WooCommerce or other plugins.

## Milestones

1. LS: index + definition/references for literal hook names (project only).
2. WP core indexing + hover docs + completion.
3. Callback resolution.
4. Hooks panel.
5. Template hierarchy + `get_template_part`.
6. Dynamic hook names, enqueue handles, blocks.

## Tests

Fixture plugin + slice of WP core; golden tests for definitions/references; perf test: index full WP core < 5 s (target).

## Risks

- Dynamic hook names can't be fully resolved: show "pattern match" results with marker.
- Large `wp-content/plugins`: opt-in indexing.

## Effort

2–3 weeks.
