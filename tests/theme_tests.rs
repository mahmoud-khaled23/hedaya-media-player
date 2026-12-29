mod common;

use hedaya::database::{migrations, tracks};
use hedaya::ui::palette::{
    banner_text_color, contrast_ratio, palette_colors, palette_css_class, palette_for,
    palette_index, PALETTES, PALETTE_COUNT,
};
use hedaya::ui::theme::{self, ThemePreference, THEME_STATE_KEY};

#[test]
fn theme_preference_round_trips_through_app_state_without_schema_change() {
    let (_dir, db) = common::temp_db();
    db.with_conn(|conn| {
        let version_before = migrations::schema_version(conn)?;
        assert_eq!(theme::load_preference(conn), ThemePreference::System);

        for preference in [
            ThemePreference::Light,
            ThemePreference::Dark,
            ThemePreference::System,
            ThemePreference::Dark,
        ] {
            theme::save_preference(conn, preference)?;
            assert_eq!(theme::load_preference(conn), preference);
            assert_eq!(
                tracks::get_state(conn, THEME_STATE_KEY)?.as_deref(),
                Some(preference.as_str())
            );
        }

        let version_after = migrations::schema_version(conn)?;
        assert_eq!(version_before, version_after);
        assert_eq!(version_after, 2);
        Ok(())
    })
    .unwrap();
}

#[test]
fn missing_or_unknown_theme_preference_falls_back_to_system() {
    let (_dir, db) = common::temp_db();
    db.with_conn(|conn| {
        assert!(tracks::get_state(conn, THEME_STATE_KEY)?.is_none());
        assert_eq!(theme::load_preference(conn), ThemePreference::System);

        tracks::set_state(conn, THEME_STATE_KEY, "neon-high-contrast")?;
        assert_eq!(theme::load_preference(conn), ThemePreference::System);

        tracks::set_state(conn, THEME_STATE_KEY, "  DARK ")?;
        assert_eq!(theme::load_preference(conn), ThemePreference::Dark);
        Ok(())
    })
    .unwrap();
}

#[test]
fn palette_selection_is_deterministic_and_offline() {
    let seeds = [
        "album|Kind of Blue|Miles Davis",
        "album|Abbey Road|The Beatles",
        "artist|Hedaya Ensemble",
        "playlist|Late Night",
        "track|42|/music/song.flac",
        "",
        "non-ascii-🎵-seed",
    ];
    for seed in seeds {
        let first = palette_colors(seed);
        assert_eq!(first, palette_colors(seed));
        let index = palette_index(seed);
        assert!(index < PALETTE_COUNT);
        assert_eq!(palette_css_class(seed), format!("hd-pal-{index}"));
        let palette = palette_for(seed);
        assert_eq!(first, (palette.accent, palette.secondary, palette.deep));
        for _ in 0..32 {
            assert_eq!(palette_colors(seed), first);
            assert_eq!(palette_index(seed), index);
        }
    }

    let unique: std::collections::BTreeSet<(&str, &str, &str)> = PALETTES
        .iter()
        .map(|palette| (palette.accent, palette.secondary, palette.deep))
        .collect();
    assert_eq!(unique.len(), PALETTE_COUNT);
}

#[test]
fn every_palette_stop_meets_wcag_aa_for_white_banner_text() {
    assert_eq!(PALETTE_COUNT, 8);
    for palette in PALETTES {
        for stop in [palette.accent, palette.secondary, palette.deep] {
            let ratio = contrast_ratio("#ffffff", stop);
            assert!(
                ratio >= 4.5,
                "white text on {stop} only reaches {ratio:.2}:1, below WCAG AA"
            );
            assert_eq!(banner_text_color(stop), "#ffffff");
        }
    }
    assert!(contrast_ratio("#000000", "#ffffff") > 20.0);
}
