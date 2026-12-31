---
name: gpui-icon-and-focus-test-facts
description: How to test which icon an element draws, and why a lost-focus test must read the frame's a11y tree (2026-12-31)
metadata:
  type: reference
---

- `ICON-<Name>` debug selectors come from `IconButton` only (`crates/ui/src/components/button/icon_button.rs:49`), not `Icon`. A dock button can satisfy the selector for a card's icon.
- To see which icon is drawn: `gpui::HeadlessAppContext::with_asset_source(Arc::new(gpui::NoopTextSystem), recorder)` and record `AssetSource::load` paths (`IconName::path()`). See `the_empty_card_has_the_next_js_mark`.
- Lost focus: after `window.draw`, `is_focused` already shows the workspace's rescue. Read `window.last_a11y_tree_update()` of that one frame instead.
- Verified at HEAD 4774c003ff, gpui rev ae35287.
