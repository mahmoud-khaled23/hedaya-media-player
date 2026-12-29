//! Deterministic, offline color palette helper for Hedaya's Concept D UI.
//!
//! Every palette is curated so white banner text reaches WCAG AA contrast
//! (>= 4.5:1) on each of the three gradient stops. No network access, no random
//! state: the same seed always maps to the same palette.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Palette {
    pub accent: &'static str,
    pub secondary: &'static str,
    pub deep: &'static str,
}

pub const PALETTES: [Palette; 8] = [
    // cobalt
    Palette {
        accent: "#1f5bbf",
        secondary: "#2b4f9e",
        deep: "#12214a",
    },
    // teal
    Palette {
        accent: "#0d6e85",
        secondary: "#164e63",
        deep: "#0c2534",
    },
    // emerald
    Palette {
        accent: "#1e6e48",
        secondary: "#1c5540",
        deep: "#0d2a22",
    },
    // plum
    Palette {
        accent: "#9a4266",
        secondary: "#7b3357",
        deep: "#2d172a",
    },
    // vermilion
    Palette {
        accent: "#c82d25",
        secondary: "#b84a2c",
        deep: "#4a1a12",
    },
    // burnt saffron
    Palette {
        accent: "#8a4f08",
        secondary: "#4d2c05",
        deep: "#2b1803",
    },
    // indigo
    Palette {
        accent: "#4b3d9e",
        secondary: "#33296e",
        deep: "#17133a",
    },
    // magenta
    Palette {
        accent: "#a63d6f",
        secondary: "#7c2d54",
        deep: "#31162a",
    },
];

pub const PALETTE_COUNT: usize = PALETTES.len();

/// Stable FNV-1a 64-bit hash used to map any seed string onto a palette index.
pub fn palette_index(seed: &str) -> usize {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in seed.as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    (hash % PALETTES.len() as u64) as usize
}

pub fn palette_for(seed: &str) -> Palette {
    PALETTES[palette_index(seed)]
}

/// Returns `(accent_hex, secondary_hex, deep_hex)` for the given seed.
pub fn palette_colors(seed: &str) -> (&'static str, &'static str, &'static str) {
    let palette = palette_for(seed);
    (palette.accent, palette.secondary, palette.deep)
}

pub fn palette_css_class(seed: &str) -> String {
    format!("hd-pal-{}", palette_index(seed))
}

pub fn parse_hex(hex: &str) -> Option<(f64, f64, f64)> {
    let hex = hex.trim().strip_prefix('#')?;
    let (r, g, b) = match hex.len() {
        6 => (&hex[0..2], &hex[2..4], &hex[4..6]),
        3 => (&hex[0..1], &hex[1..2], &hex[2..3]),
        _ => return None,
    };
    let expand = |part: &str| -> Option<u8> {
        if part.len() == 1 {
            u8::from_str_radix(&format!("{part}{part}"), 16).ok()
        } else {
            u8::from_str_radix(part, 16).ok()
        }
    };
    Some((
        f64::from(expand(r)?) / 255.0,
        f64::from(expand(g)?) / 255.0,
        f64::from(expand(b)?) / 255.0,
    ))
}

/// WCAG relative luminance of a sRGB hex color.
pub fn relative_luminance(hex: &str) -> f64 {
    let Some((r, g, b)) = parse_hex(hex) else {
        return 0.0;
    };
    let channel = |value: f64| {
        if value <= 0.04045 {
            value / 12.92
        } else {
            ((value + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * channel(r) + 0.7152 * channel(g) + 0.0722 * channel(b)
}

/// WCAG contrast ratio between two hex colors.
pub fn contrast_ratio(a: &str, b: &str) -> f64 {
    let la = relative_luminance(a);
    let lb = relative_luminance(b);
    let (light, dark) = if la >= lb { (la, lb) } else { (lb, la) };
    (light + 0.05) / (dark + 0.05)
}

/// Picks the most legible text color (white or near-black) for a background.
pub fn banner_text_color(background_hex: &str) -> &'static str {
    if contrast_ratio("#ffffff", background_hex) >= contrast_ratio("#0b0d12", background_hex) {
        "#ffffff"
    } else {
        "#0b0d12"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn palette_hash_is_deterministic() {
        for seed in ["", "Album — Artist", "track-42", "Hedaya", "🎵"] {
            let first = palette_for(seed);
            for _ in 0..16 {
                assert_eq!(first, palette_for(seed));
            }
            assert!(palette_index(seed) < PALETTE_COUNT);
        }
    }

    #[test]
    fn every_palette_meets_wcag_aa_for_banner_text() {
        for palette in PALETTES {
            for color in [palette.accent, palette.secondary, palette.deep] {
                let text = banner_text_color(color);
                let ratio = contrast_ratio(text, color);
                assert!(
                    ratio >= 4.5,
                    "contrast {ratio:.2} for {text} on {color} is below WCAG AA"
                );
            }
        }
    }

    #[test]
    fn palette_colors_matches_palette_for() {
        let palette = palette_for("Example Album");
        assert_eq!(
            palette_colors("Example Album"),
            (palette.accent, palette.secondary, palette.deep)
        );
    }

    #[test]
    fn contrast_math_matches_wcag_reference() {
        assert!((contrast_ratio("#000000", "#ffffff") - 21.0).abs() < 0.01);
        assert!((contrast_ratio("#ffffff", "#ffffff") - 1.0).abs() < 0.01);
    }
}
