---
name: menus-b3-edit-facts
description: zenith_menus B3 R2 Edit spec facts — claim behaviour, UNLINKED exact names, zsh PIPESTATUS trap
metadata:
  type: project
---

- `edit()` in `crates/zenith_menus/src/bar_items.rs` (after `file()`); claims keep upstream args (AddSelectionAbove/Below `skip_soft_wrap: true`, SelectNext `replace_newest: false`, `buffer_search::Deploy::find()`).
- Unlinked `zenith_search::ReplaceInFiles`/`ShowUsages` go in tests.rs `UNLINKED` as exact names (starts_with), so test-only `search_actions::FindInFiles` stays checked.
- `FindAllReferences` claim leaves upstream Navigate (Go) without "Find All References" until B4 decides.
- zsh: `${PIPESTATUS[0]}` is empty; use redirect to file + `$?` or `$pipestatus`.
