# Masked fields: centred dots via a "Zenith Mask" font (2026-12-23)

Owner report: the Settings Sync passphrase field shows `*************` sitting high in the field; dots should be centred (macOS look). Planned by lead-engineer (Opus) from code at `0175a132fd`, read-only. Tier T1 (upstream hook) per chunk.

## Decision: option C, font swap
- While an editor is masked, its text style uses a bundled font "Zenith Mask": Inter (OFL, no reserved font name) subset to Latin + Latin-1, with `*` (U+002A) mapped to a filled centred dot (U+25CF look), family renamed.
- The display text stays `*` (block_map.rs:2750-2758, one byte per char), so caret, selection, mouse hits, autoscroll and IME use the same shaped line and line up by construction. If the font is missing, the field shows asterisks again but stays masked.
- Precedent: the minimap's Flow Block font (editor.rs:13492 `ZENITH_MINIMAP_FONT`; assets.rs:49-63 loads every .ttf under assets/fonts).

## Rejected
- A, upstream draws `•`: 3 bytes vs a one-bit-per-byte chunk mask (block_map.rs:33, :2753-2756); display columns index the masked line in element.rs (:1241, :4020, :5091, :6781/:6793, :11121/:11139/:11187) and display_map.rs:2081/:2091. About 40-80 lines across 3 hot editor files. Good upstream PR candidate.
- B, overlay drawn by zenith_ui: dependency cycle (editor → workspace → zenith_ui); `ErasedEditor` exposes no scroll offset or text origin.
- D, baseline shift or other glyph: gpui `TextRun` has no baseline offset; no single-byte ASCII glyph is a filled centred dot.

## Upstream cost: 1 line + appended block
- `crates/editor/src/element.rs` `request_layout` (~:8745, before `window.with_rem_size`): `zenith_mask_style(&mut self.style, &self.editor, cx);`
- Appended before `#[cfg(test)] mod tests`: `const ZENITH_MASK_FONT`, `fn zenith_mask_style` (sets `style.text.font_family` when `display_map.masked`), `mod zenith_mask_tests`.
- New files: `assets/fonts/zenith-mask/ZenithMask-Regular.ttf`, `OFL.txt`, `script/zenith-mask-font` (fontTools).
- Plan 02 table gets a row.

## Hard constraint
The font must keep `m` and `0`: element.rs:8864-8865 and editor.rs:11269-11270 call `em_width(..).unwrap()`, and text_system.rs:393-396 errors on a missing glyph. A font missing them would crash the app.

## Tests
1. editor `zenith_mask_tests`: masked single-line editor → `style.text.font_family == "Zenith Mask"`; unmasked → the UI font family. Fails without the hook.
2. Same test, invariants: display text `"*************"` (13), caret at column 13, select-all `0..13`.
3. zenith_ui font test (dev-dep `ttf-parser`): `glyph_index('*') == glyph_index('●')`; glyph bbox centre within 5% of em of x-height/2; `m` and `0` present; name table "Zenith Mask". Fails on plain Inter.
4. Real-app screenshot: dots centred, caret right after the last dot.

## Security
Only the glyph changes. Display text, copy/cut capture (steps.rs ~594-603), `Role::PasswordInput` with no value (field.rs:125-136) and fresh editors without undo history (steps.rs:419) are unchanged; no logging added.

## Chunks
| Chunk | Content | Check |
|---|---|---|
| M1 | font script, asset, zenith_ui font test | `cargo test -p zenith_ui mask_font` |
| M2 | hook, appended block, editor tests | `cargo test -p editor zenith_mask`, `cargo check -p zenith` |
| M3 | docs: plan 02 row, fork-findings | docs-editor |
| M4 | bundle, owner screenshot, ux-reviewer | — |

Reviews: code-reviewer; performance (one extra font at startup, two entity reads per frame).

## Risks
- "Zenith Mask" appears in font pickers (as Flow Block does).
- With a non-Inter UI font, an empty masked field's placeholder renders in Inter (Settings Sync placeholder is "").
- Dot size and spacing need tuning by eye.
- Existing, unchanged: `text_for_range` (input.rs:2793-2813) hands the real masked text to the macOS input client (IME, Dictation, Look Up). Separate security item after beta.4.

## Owner calls (2026-12-23)
- Q1 dots in every masked field app-wide (SSH password, git askpass, API key fields, context server modal, repl, zenith_deploy): yes.
- Q2 large dot ● (U+25CF): yes.
- Q3 fontTools as a one-off dev tool + `ttf-parser` dev-dep in zenith_ui: yes.
- Build after D1.

## As built (2026-12-23, all pushed)
| Chunk | Commit | Note |
|---|---|---|
| M1 | `bc8ee1dff3` | `assets/fonts/zenith-mask/ZenithMask-Regular.ttf` + `OFL.txt`; `script/zenith-mask-font` (fontTools; `python -I script/zenith-mask-font [in] [out]`, deterministic) from Inter-Regular; Latin, Latin-1, U+25CF; `*` is the ● glyph centred on x-height/2; Inter line metrics kept. Tests: `crates/zenith_ui/src/mask_font_tests.rs`, `cargo test -p zenith_ui -p zenith_settings_sync mask_font` |
| M2 | `5a3a7e9039`, `baa45bc3f7` | `5a3a7e9039`: editor_tests.rs `zenith_override` takes `Option<&'static str>` (editor tests did not compile since `7bc22511ac`). `baa45bc3f7`: one line in `EditorElement::request_layout` plus the appended block; `cargo test -p editor zenith_mask` |
| M3 | docs commit after `fd8b8de23a` | plan 02 rows, fork-findings |
| M4 | `29e9f5841b` | owner found the dots too big; now 0.45 em in a 0.64 em advance (Q2's large glyph is superseded). Seen in the app 2026-12-24. ux-reviewer not run |
