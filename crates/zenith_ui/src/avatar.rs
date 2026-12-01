//! Project badge: letters and colour, one rule for the title bar, the project switcher
//! and the welcome screen so a project looks the same everywhere.

use gpui::Hsla;

/// Badge colours, FNV-1a indexed. White text on each has a WCAG contrast of at least 4.5.
const PALETTE: [u32; 8] = [
    0x4a5b8c, 0x2f7d6b, 0x8a4f9e, 0xb0573a, 0x3670a4, 0x66742a, 0xa8436b, 0x5f6b7a,
];

/// Words of a project name: split on anything that is not alphanumeric and on
/// lower-to-upper camelCase boundaries (`WooCommerce` is two words, `WPForms` one).
fn words(name: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut word = String::new();
    let mut prev_lower = false;
    for c in name.chars() {
        if !c.is_alphanumeric() {
            if !word.is_empty() {
                words.push(std::mem::take(&mut word));
            }
            prev_lower = false;
            continue;
        }
        if c.is_uppercase() && prev_lower {
            words.push(std::mem::take(&mut word));
        }
        prev_lower = c.is_lowercase();
        word.push(c);
    }
    if !word.is_empty() {
        words.push(word);
    }
    words
}

fn first_letter(word: &str) -> String {
    word.chars().take(1).flat_map(char::to_uppercase).collect()
}

/// Badge letters. One name: first letter of its first and last word (`easy-demo-importer`
/// is `EI`), one word gives one letter (`ocdi` is `O`). Several names (multi-root):
/// first letter of the first two names (`EE`). `None` when no name has a letter.
pub fn initials(names: &[&str]) -> Option<String> {
    let named: Vec<Vec<String>> = names
        .iter()
        .map(|name| words(name))
        .filter(|words| !words.is_empty())
        .collect();
    match named.as_slice() {
        [] => None,
        [only] => {
            let first = first_letter(&only[0]);
            Some(match only.len() {
                1 => first,
                n => first + &first_letter(&only[n - 1]),
            })
        }
        [first, second, ..] => Some(first_letter(&first[0]) + &first_letter(&second[0])),
    }
}

/// FNV-1a 32 over the lowercase bytes: stable across runs and versions, unlike `DefaultHasher`.
fn badge_index(name: &str) -> usize {
    let mut hash: u32 = 0x811c_9dc5;
    for byte in name.to_lowercase().bytes() {
        hash ^= u32::from(byte);
        hash = hash.wrapping_mul(0x0100_0193);
    }
    hash as usize % PALETTE.len()
}

pub fn badge_color(name: &str) -> Hsla {
    gpui::rgb(PALETTE[badge_index(name)]).into()
}

/// Letters and colour of a project's badge, from the same input everywhere (title bar
/// and switcher rows). `None` when no name has a letter or digit (emoji-only): no badge.
pub fn badge_for(names: &[&str]) -> Option<(String, Hsla)> {
    Some((initials(names)?, badge_color(&names.join(", "))))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_initials() {
        let one = |name| initials(&[name]);
        assert_eq!(one("easy-demo-importer").as_deref(), Some("EI"));
        assert_eq!(
            one("neon-product-designer-for-woocommerce").as_deref(),
            Some("NW")
        );
        assert_eq!(one("ocdi").as_deref(), Some("O"));
        assert_eq!(one("zenith").as_deref(), Some("Z"));
        assert_eq!(one("lumen-gallery").as_deref(), Some("LG"));
        assert_eq!(one("my_wp plugin").as_deref(), Some("MP"));
        assert_eq!(one("WooCommerce").as_deref(), Some("WC"));
        assert_eq!(one("ünïcode-tëst").as_deref(), Some("ÜT"));
        assert_eq!(
            initials(&["easy-demo-importer", "easy-export-settings"]).as_deref(),
            Some("EE")
        );
        assert_eq!(initials(&["--"]), None);
        assert_eq!(initials(&[]), None);
    }

    #[test]
    fn test_badge_color_is_stable_and_spread() {
        // FNV-1a 32 mod 8, case-insensitive.
        let pinned = [
            ("zenith", 5),
            ("easy-demo-importer", 6),
            ("ocdi", 0),
            ("radius", 3),
            ("api", 7),
        ];
        for (name, index) in pinned {
            assert_eq!(badge_index(name), index, "{name}");
            assert_eq!(
                badge_color(name),
                gpui::rgb(PALETTE[index]).into(),
                "{name}"
            );
        }
        assert_eq!(badge_index("ZENITH"), 5);
        let names = [
            "zenith",
            "easy-demo-importer",
            "ocdi",
            "lumen-gallery",
            "neon-product-designer-for-woocommerce",
            "my_wp plugin",
            "radius",
            "api",
        ];
        let distinct: std::collections::HashSet<_> = names.iter().map(|n| badge_index(n)).collect();
        assert!(distinct.len() >= 4, "{distinct:?}");
    }

    /// WCAG relative luminance contrast of white on `rgb`.
    fn white_contrast(rgb: u32) -> f64 {
        let linear = |shift: u32| {
            let c = f64::from((rgb >> shift) & 0xff) / 255.0;
            if c <= 0.03928 {
                c / 12.92
            } else {
                ((c + 0.055) / 1.055).powf(2.4)
            }
        };
        let luminance = 0.2126 * linear(16) + 0.7152 * linear(8) + 0.0722 * linear(0);
        1.05 / (luminance + 0.05)
    }

    #[test]
    fn test_white_text_reads_on_every_badge_colour() {
        for rgb in PALETTE {
            assert!(
                white_contrast(rgb) >= 4.5,
                "{rgb:06x}: {}",
                white_contrast(rgb)
            );
        }
    }

    #[test]
    fn test_badge_for_is_one_function_for_letters_and_colour() {
        let (letters, color) = badge_for(&["easy-demo-importer"]).expect("badge");
        assert_eq!(letters, "EI");
        assert_eq!(color, badge_color("easy-demo-importer"));
        // Multi-root: the colour comes from the names joined.
        let (letters, color) = badge_for(&["alpha", "beta"]).expect("badge");
        assert_eq!(letters, "AB");
        assert_eq!(color, badge_color("alpha, beta"));
        // Emoji-only: no empty coloured box.
        assert!(badge_for(&["🚀"]).is_none());
        assert!(badge_for(&[]).is_none());
    }
}
