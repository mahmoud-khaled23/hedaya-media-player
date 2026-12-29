//! Theme preference persistence and the single embedded Concept D stylesheet.
//!
//! The preference is stored in the existing `app_state` table under
//! `theme_mode` (`system`, `light`, or `dark`). Applying it drives
//! `AdwStyleManager` and keeps the root `.hedaya-light` / `.hedaya-dark`
//! class in sync so every CSS token follows the resolved appearance without
//! any global inversion hacks.

use gtk::gdk;
use gtk::prelude::*;
use libadwaita as adw;
use rusqlite::Connection;

use crate::database::tracks;

pub const THEME_STATE_KEY: &str = "theme_mode";
pub const ROOT_LIGHT_CLASS: &str = "hedaya-light";
pub const ROOT_DARK_CLASS: &str = "hedaya-dark";
pub const STYLES: &str = include_str!("styles.css");

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ThemePreference {
    #[default]
    System,
    Light,
    Dark,
}

impl ThemePreference {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::System => "system",
            Self::Light => "light",
            Self::Dark => "dark",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "system" | "default" | "auto" => Some(Self::System),
            "light" => Some(Self::Light),
            "dark" => Some(Self::Dark),
            _ => None,
        }
    }

    /// Reads a stored value, falling back to System for missing or unknown input.
    pub fn from_stored(value: Option<&str>) -> Self {
        value.and_then(Self::parse).unwrap_or_default()
    }

    pub fn cycle(self) -> Self {
        match self {
            Self::System => Self::Light,
            Self::Light => Self::Dark,
            Self::Dark => Self::System,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::System => "System theme",
            Self::Light => "Light theme",
            Self::Dark => "Dark theme",
        }
    }

    pub fn icon_name(self) -> &'static str {
        match self {
            Self::System => "display-brightness-symbolic",
            Self::Light => "weather-clear-symbolic",
            Self::Dark => "weather-clear-night-symbolic",
        }
    }

    pub fn color_scheme(self) -> adw::ColorScheme {
        match self {
            Self::System => adw::ColorScheme::Default,
            Self::Light => adw::ColorScheme::ForceLight,
            Self::Dark => adw::ColorScheme::ForceDark,
        }
    }
}

pub fn load_preference(conn: &Connection) -> ThemePreference {
    let stored = tracks::get_state(conn, THEME_STATE_KEY).ok().flatten();
    ThemePreference::from_stored(stored.as_deref())
}

pub fn save_preference(conn: &Connection, preference: ThemePreference) -> anyhow::Result<()> {
    tracks::set_state(conn, THEME_STATE_KEY, preference.as_str())
}

/// Installs the embedded stylesheet once per display.
pub fn install_css() {
    let provider = gtk::CssProvider::new();
    provider.load_from_string(STYLES);
    if let Some(display) = gdk::Display::default() {
        gtk::style_context_add_provider_for_display(
            &display,
            &provider,
            gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
        );
    }
}

/// Drives AdwStyleManager and synchronizes the root theme class.
pub fn apply_preference(window: &adw::ApplicationWindow, preference: ThemePreference) {
    let manager = adw::StyleManager::default();
    manager.set_color_scheme(preference.color_scheme());
    sync_root_class(window);
}

/// Syncs `.hedaya-light` / `.hedaya-dark` from the resolved AdwStyleManager state.
pub fn sync_root_class(window: &adw::ApplicationWindow) {
    apply_root_class(window.upcast_ref::<gtk::Widget>());
}

/// Tags a separate surface (popover, dialog, shortcuts window) with the
/// resolved root class so token rules apply even outside the main window tree.
pub fn tag_surface(widget: &impl IsA<gtk::Widget>) {
    apply_root_class(widget.upcast_ref::<gtk::Widget>());
}

fn apply_root_class(widget: &gtk::Widget) {
    let dark = adw::StyleManager::default().is_dark();
    if dark {
        widget.remove_css_class(ROOT_LIGHT_CLASS);
        widget.add_css_class(ROOT_DARK_CLASS);
    } else {
        widget.remove_css_class(ROOT_DARK_CLASS);
        widget.add_css_class(ROOT_LIGHT_CLASS);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_accepts_canonical_and_aliases() {
        assert_eq!(
            ThemePreference::parse("system"),
            Some(ThemePreference::System)
        );
        assert_eq!(
            ThemePreference::parse(" Light "),
            Some(ThemePreference::Light)
        );
        assert_eq!(ThemePreference::parse("DARK"), Some(ThemePreference::Dark));
        assert_eq!(
            ThemePreference::parse("auto"),
            Some(ThemePreference::System)
        );
        assert_eq!(ThemePreference::parse("sepia"), None);
    }

    #[test]
    fn stored_value_falls_back_to_system() {
        assert_eq!(ThemePreference::from_stored(None), ThemePreference::System);
        assert_eq!(
            ThemePreference::from_stored(Some("nonsense")),
            ThemePreference::System
        );
        assert_eq!(
            ThemePreference::from_stored(Some("dark")),
            ThemePreference::Dark
        );
    }

    #[test]
    fn cycle_visits_all_preferences() {
        let start = ThemePreference::System;
        let mut current = start;
        let mut seen = Vec::new();
        for _ in 0..3 {
            seen.push(current);
            current = current.cycle();
        }
        assert_eq!(
            seen,
            vec![
                ThemePreference::System,
                ThemePreference::Light,
                ThemePreference::Dark
            ]
        );
        assert_eq!(current, start);
    }

    #[test]
    fn labels_icons_and_round_trip_strings_are_stable() {
        for preference in [
            ThemePreference::System,
            ThemePreference::Light,
            ThemePreference::Dark,
        ] {
            assert_eq!(
                ThemePreference::parse(preference.as_str()),
                Some(preference)
            );
            assert!(!preference.label().is_empty());
            assert!(!preference.icon_name().is_empty());
        }
    }
}
