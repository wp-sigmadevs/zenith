//! Checks on the bundled "Zenith Mask" font (`assets/fonts/zenith-mask`).
//!
//! Masked editors show `*` per character; this font draws that `*` as a
//! centred dot. These tests read the font file itself, so a regenerated or
//! replaced font that loses the dot, centring or required glyphs fails here.

use ttf_parser::{Face, name_id};

const FONT: &[u8] = include_bytes!("../../../assets/fonts/zenith-mask/ZenithMask-Regular.ttf");

fn face() -> Face<'static> {
    Face::parse(FONT, 0).expect("the mask font parses")
}

#[test]
fn mask_font_asterisk_maps_to_the_dot_glyph() {
    let face = face();
    let asterisk = face.glyph_index('*');
    let dot = face.glyph_index('\u{25CF}');
    assert!(asterisk.is_some(), "no glyph for '*'");
    assert!(dot.is_some(), "no glyph for U+25CF");
    assert_eq!(asterisk, dot);
}

#[test]
fn mask_font_dot_is_centred_on_half_the_x_height() {
    let face = face();
    let glyph = face.glyph_index('*').expect("glyph for '*'");
    let bbox = face.glyph_bounding_box(glyph).expect("dot has an outline");
    let x_height = f32::from(face.x_height().expect("font has an x-height"));
    let em = f32::from(face.units_per_em());
    let centre = (f32::from(bbox.y_min) + f32::from(bbox.y_max)) / 2.0;
    let off_by = (centre - x_height / 2.0).abs();
    assert!(
        off_by <= em * 0.05,
        "dot centre {centre} is {off_by} units from x-height/2 ({}); limit {}",
        x_height / 2.0,
        em * 0.05
    );
}

#[test]
fn mask_font_dot_is_small_and_centred_in_its_advance() {
    // Inter's own black circle is 0.75 em wide, which looks heavy in a 14 px field.
    let face = face();
    let glyph = face.glyph_index('*').expect("glyph for '*'");
    let bbox = face.glyph_bounding_box(glyph).expect("dot has an outline");
    let em = f32::from(face.units_per_em());
    let width = f32::from(bbox.x_max - bbox.x_min) / em;
    let height = f32::from(bbox.y_max - bbox.y_min) / em;
    assert!((0.40..=0.50).contains(&width), "dot is {width} em wide");
    assert!(
        (width - height).abs() < 0.01,
        "dot is not round: {width} x {height}"
    );
    let advance = f32::from(face.glyph_hor_advance(glyph).expect("dot has an advance"));
    let left = f32::from(bbox.x_min);
    let right = advance - f32::from(bbox.x_max);
    assert!(left > 0.0 && right > 0.0, "dots touch: {left} / {right}");
    assert!((left - right).abs() <= 2.0, "uneven gap: {left} / {right}");
}

#[test]
fn mask_font_keeps_the_glyphs_the_editor_measures_with() {
    // The editor calls `em_width(..).unwrap()` and the text system errors on
    // a missing glyph, so `m` and `0` must stay.
    let face = face();
    assert!(face.glyph_index('m').is_some(), "missing 'm'");
    assert!(face.glyph_index('0').is_some(), "missing '0'");
}

#[test]
fn mask_font_keeps_inter_line_metrics_and_spaces() {
    // A masked field must keep the height and baseline of unmasked text in Inter.
    let inter = Face::parse(
        include_bytes!("../../../assets/fonts/inter/Inter-Regular.ttf"),
        0,
    )
    .expect("Inter parses");
    let face = face();
    assert_eq!(face.units_per_em(), inter.units_per_em());
    assert_eq!(face.ascender(), inter.ascender());
    assert_eq!(face.descender(), inter.descender());
    assert_eq!(face.line_gap(), inter.line_gap());
    assert!(face.glyph_index(' ').is_some(), "missing space");
    assert!(
        face.glyph_index('\u{A0}').is_some(),
        "missing no-break space"
    );
    let dot = face.glyph_index('*').expect("glyph for '*'");
    assert!(
        face.glyph_hor_advance(dot).unwrap_or(0) > 0,
        "dot has no advance"
    );
}

#[test]
fn mask_font_family_name_is_zenith_mask() {
    let face = face();
    let family = face
        .names()
        .into_iter()
        .find(|name| name.name_id == name_id::FAMILY && name.is_unicode())
        .and_then(|name| name.to_string());
    assert_eq!(family.as_deref(), Some("Zenith Mask"));
}
