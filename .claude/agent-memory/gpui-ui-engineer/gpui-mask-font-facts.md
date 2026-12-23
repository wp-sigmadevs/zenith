---
name: gpui-mask-font-facts
description: Zenith Mask font build (M1): fontTools script traps, ttf-parser test, assets pickup, `cargo test -p zenith_ui` alone fails (chrono clock)
metadata:
  type: reference
---

- `cargo test|clippy -p zenith_ui` ALONE fails to build `ui` (chrono `clock` feature missing, format_distance.rs:250). Add a sibling that unifies features: `-p zenith_ui -p zenith_settings_sync` (rc=0, ~4 min cold).
- fontTools: `TTFont(src, recalcTimestamp=False)` is needed for byte-identical reruns (otherwise head.modified = now). Subset with `layout_features=[]`, `hinting=False`, drop GSUB/GPOS/GDEF/gasp; exclude U+002A from the subset and re-add the cmap entry to `circleblack`.
- Inter-Regular circleblack bbox y -23..1513 (centre 745) vs x-height/2 = 559: shifted down 186 units. Dot 1536 units tall, advance 1872 (upem 2048).
- Assets: `fs_embed!` include `fonts/**/*` (crates/assets/src/assets.rs:15) + `load_fonts` filters `.ttf` by prefix `fonts` (assets.rs:34-60), so a new subfolder needs no code.
- ttf-parser 0.25: `glyph_index(char)`, `glyph_bounding_box(id)`, `x_height()`, `names()` with `name_id::FAMILY`, `is_unicode()`, `to_string()`.
- Repo sha 0175a132fd-era (2026-12-23), zenith_ui M1.
